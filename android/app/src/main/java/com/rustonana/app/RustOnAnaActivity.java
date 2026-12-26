package com.rustonana.app;

import android.app.NativeActivity;
import android.content.Context;
import android.graphics.Color;
import android.os.Bundle;
import android.text.Editable;
import android.text.InputType;
import android.text.Selection;
import android.text.TextWatcher;
import android.util.Log;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputConnectionWrapper;
import android.view.inputmethod.InputMethodManager;
import android.widget.EditText;
import android.widget.FrameLayout;

/**
 * NativeActivity host that provides a real EditText + InputConnection for
 * editable egui text fields.
 *
 * winit's Android backend only forwards hardware key events and never implements
 * InputConnection or emits IME events. An off-screen 1x1 EditText acts as the
 * single source of truth for text editing, composing spans, selection, and
 * backspace across all Android IMEs (Samsung Keyboard, Gboard, Laban Key,
 * Telex/VNI, etc.). Every change is mirrored as a (text, selStart, selEnd)
 * snapshot into egui through JNI, avoiding fragile per-event delta replay and
 * restartInput workarounds.
 */
public class RustOnAnaActivity extends NativeActivity {
    static {
        // NativeActivity loads the cdylib against the framework class loader;
        // load it again from this class so JNI lookups from the app class
        // loader can resolve the native IME callbacks below.
        System.loadLibrary("anatomy_app_android");
    }

    private static final String TAG = "RustOnAna";

    private static final int KEY_ENTER = 1;
    private static final int KEY_BACKSPACE = 2;
    private static final int KEY_LEFT = 3;
    private static final int KEY_RIGHT = 4;
    private static final int KEY_UP = 5;
    private static final int KEY_DOWN = 6;
    private static final int KEY_TAB = 7;
    private static final int KEY_DELETE = 8;

    private BridgeEditText imeView;
    private InputMethodManager imm;
    private boolean suppressWatcher = false;
    private String lastSentText = "";
    private int lastSentSelStart = 0;
    private int lastSentSelEnd = 0;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        imm = (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);

        imeView = new BridgeEditText(this);
        imeView.setBackgroundColor(Color.TRANSPARENT);
        imeView.setTextColor(Color.TRANSPARENT);
        imeView.setHighlightColor(Color.TRANSPARENT);
        imeView.setCursorVisible(false);
        imeView.setAlpha(0.01f);
        imeView.setSingleLine(false);
        imeView.setInputType(
            InputType.TYPE_CLASS_TEXT
                | InputType.TYPE_TEXT_FLAG_MULTI_LINE
                | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        );
        imeView.setImeOptions(
            EditorInfo.IME_FLAG_NO_EXTRACT_UI
                | EditorInfo.IME_FLAG_NO_FULLSCREEN
                | EditorInfo.IME_ACTION_NONE
        );
        imeView.setFocusable(true);
        imeView.setFocusableInTouchMode(true);
        imeView.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        imeView.addTextChangedListener(new TextWatcher() {
            @Override
            public void beforeTextChanged(CharSequence s, int start, int count, int after) {}

            @Override
            public void onTextChanged(CharSequence s, int start, int before, int count) {}

            @Override
            public void afterTextChanged(Editable s) {
                if (suppressWatcher || imeView == null) {
                    return;
                }
                pushEditorState("textChanged");
            }
        });

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(1, 1);
        lp.gravity = Gravity.TOP | Gravity.START;
        addContentView(imeView, lp);
    }

    @Override
    protected void onDestroy() {
        lastSentText = "";
        lastSentSelStart = 0;
        lastSentSelEnd = 0;
        super.onDestroy();
    }

    // ---- called from Rust via JNI (always on the Java main thread) --------

    @SuppressWarnings("deprecation")
    public void showIme() {
        if (imeView == null || imm == null) {
            return;
        }
        boolean focused = imeView.requestFocus();
        boolean shown = imm.showSoftInput(imeView, 0);
        Log.i(TAG, "ime show requested focus=" + focused + " isFocused=" + imeView.isFocused() + " shown=" + shown);
    }

    public void hideIme() {
        if (imeView == null || imm == null) {
            return;
        }
        imm.hideSoftInputFromWindow(imeView.getWindowToken(), 0);
        imeView.clearFocus();
        Log.i(TAG, "ime hide requested");
    }

    /** Mirror an external egui change (focus switch, clear button, cursor click)
     * into the off-screen editor. Never echoes back through TextWatcher. */
    public void syncImeText(String text, int selStart, int selEnd) {
        if (imeView == null) {
            return;
        }
        if (text == null) {
            text = "";
        }
        boolean textChanged = false;
        suppressWatcher = true;
        try {
            if (!imeView.getText().toString().equals(text)) {
                imeView.setText(text);
                textChanged = true;
            }
            int len = imeView.getText().length();
            int s = Math.max(0, Math.min(selStart, len));
            int e = Math.max(0, Math.min(selEnd, len));
            if (imeView.getSelectionStart() != s || imeView.getSelectionEnd() != e) {
                imeView.setSelection(s, e);
            }
            lastSentText = text;
            lastSentSelStart = s;
            lastSentSelEnd = e;
        } finally {
            suppressWatcher = false;
        }
        if (textChanged && imm != null && imeView.isFocused()) {
            Log.d(TAG, "ime external sync restartInput len=" + text.length());
            imm.restartInput(imeView);
        }
    }

    public void clearImeText() {
        if (imeView == null) {
            return;
        }
        suppressWatcher = true;
        try {
            imeView.setText("");
            imeView.setSelection(0);
            lastSentText = "";
            lastSentSelStart = 0;
            lastSentSelEnd = 0;
        } finally {
            suppressWatcher = false;
        }
    }

    // ---- editor -> Rust snapshot push -------------------------------------

    void pushEditorState(String reason) {
        if (suppressWatcher || imeView == null) {
            return;
        }
        Editable editable = imeView.getText();
        String text = editable == null ? "" : editable.toString();
        int len = text.length();
        int selStart = Math.max(0, Math.min(Selection.getSelectionStart(editable), len));
        int selEnd = Math.max(0, Math.min(Selection.getSelectionEnd(editable), len));
        if (text.equals(lastSentText)
            && selStart == lastSentSelStart
            && selEnd == lastSentSelEnd) {
            return;
        }
        lastSentText = text;
        lastSentSelStart = selStart;
        lastSentSelEnd = selEnd;
        Log.d(TAG, "ime sync (" + reason + ") len=" + len + " sel=" + selStart + ".." + selEnd);
        nativeImeSync(text, selStart, selEnd);
    }

    void onImeEditorAction() {
        Log.d(TAG, "ime editor action");
        nativeImeKey(KEY_ENTER);
    }

    boolean handleNavigationKey(KeyEvent event) {
        if (event == null) {
            return false;
        }
        int keyCode = event.getKeyCode();
        int mapped;
        switch (keyCode) {
            case KeyEvent.KEYCODE_ENTER:
            case KeyEvent.KEYCODE_NUMPAD_ENTER:
                mapped = KEY_ENTER;
                break;
            case KeyEvent.KEYCODE_TAB:
                mapped = KEY_TAB;
                break;
            case KeyEvent.KEYCODE_DPAD_LEFT:
                mapped = KEY_LEFT;
                break;
            case KeyEvent.KEYCODE_DPAD_RIGHT:
                mapped = KEY_RIGHT;
                break;
            case KeyEvent.KEYCODE_DPAD_UP:
                mapped = KEY_UP;
                break;
            case KeyEvent.KEYCODE_DPAD_DOWN:
                mapped = KEY_DOWN;
                break;
            default:
                return false;
        }
        int action = event.getAction();
        if (action == KeyEvent.ACTION_DOWN || action == KeyEvent.ACTION_MULTIPLE) {
            nativeImeKey(mapped);
        }
        return true;
    }

    private static native void nativeImeSync(String text, int selStart, int selEnd);
    private static native void nativeImeKey(int key);

    // ---- off-screen editor + InputConnection wrapper -----------------------

    private static final class BridgeEditText extends EditText {
        private final RustOnAnaActivity activity;

        BridgeEditText(RustOnAnaActivity activity) {
            super(activity);
            this.activity = activity;
        }

        @Override
        public InputConnection onCreateInputConnection(EditorInfo outAttrs) {
            InputConnection base = super.onCreateInputConnection(outAttrs);
            if (base == null) {
                return null;
            }
            return new BridgeInputConnection(base, activity);
        }

        @Override
        protected void onSelectionChanged(int selStart, int selEnd) {
            super.onSelectionChanged(selStart, selEnd);
            if (activity != null) {
                activity.pushEditorState("selection");
            }
        }

        @Override
        public boolean onKeyDown(int keyCode, KeyEvent event) {
            if (activity != null && activity.handleNavigationKey(event)) {
                return true;
            }
            // Let EditText handle DEL, FORWARD_DEL, and printable keys natively
            // so the real Editable stays authoritative and TextWatcher syncs egui.
            return super.onKeyDown(keyCode, event);
        }
    }

    private static final class BridgeInputConnection extends InputConnectionWrapper {
        private final RustOnAnaActivity activity;

        BridgeInputConnection(InputConnection target, RustOnAnaActivity activity) {
            super(target, true);
            this.activity = activity;
        }

        @Override
        public boolean commitText(CharSequence text, int newCursorPosition) {
            if (text != null && ("\n".equals(text.toString()) || "\r".equals(text.toString()) || "\r\n".equals(text.toString()))) {
                activity.nativeImeKey(KEY_ENTER);
                return true;
            }
            return super.commitText(text, newCursorPosition);
        }

        @Override
        public boolean sendKeyEvent(KeyEvent event) {
            if (activity.handleNavigationKey(event)) {
                return true;
            }
            return super.sendKeyEvent(event);
        }

        @Override
        public boolean performEditorAction(int editorAction) {
            activity.onImeEditorAction();
            return true;
        }
    }
}
