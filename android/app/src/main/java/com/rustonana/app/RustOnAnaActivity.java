package com.rustonana.app;

import android.app.NativeActivity;
import android.content.Context;
import android.graphics.Color;
import android.os.Bundle;
import android.text.Editable;
import android.text.Selection;
import android.text.InputType;
import android.util.Log;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputConnectionWrapper;
import android.view.inputmethod.InputMethodManager;
import android.widget.EditText;
import android.widget.FrameLayout;

/**
 * NativeActivity host that also provides an InputConnection for editable egui
 * text fields.
 *
 * winit's Android backend only forwards hardware key events and shows the soft
 * keyboard on the decor view; it never implements InputConnection or emits IME
 * events. An off-screen 1x1 EditText owns the real Android editor state so
 * composing IMEs (Vietnamese Telex/VNI, etc.) work, while composing/committing
 * calls are mirrored into egui through the native bridge.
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
    private boolean composing;
    private String composingText = "";
    private boolean restartAfterBackspace = false;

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
        imeView.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE);
        imeView.setImeOptions(
            EditorInfo.IME_FLAG_NO_EXTRACT_UI
                | EditorInfo.IME_FLAG_NO_FULLSCREEN
                | EditorInfo.IME_ACTION_NONE
        );
        imeView.setFocusable(true);
        imeView.setFocusableInTouchMode(true);
        imeView.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(1, 1);
        lp.gravity = Gravity.TOP | Gravity.START;
        addContentView(imeView, lp);
    }

    @Override
    protected void onDestroy() {
        composing = false;
        composingText = "";
        restartAfterBackspace = false;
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
        composing = false;
        composingText = "";
        restartAfterBackspace = false;
        Log.i(TAG, "ime hide requested");
    }

    /** Mirror focused egui field text/selection into the off-screen editor. */
    public void syncImeText(String text, int selStart, int selEnd) {
        if (imeView == null || composing) {
            return;
        }
        if (text == null) {
            text = "";
        }
        if (!imeView.getText().toString().equals(text)) {
            imeView.setText(text);
        }
        int len = imeView.getText().length();
        int s = Math.max(0, Math.min(selStart, len));
        int e = Math.max(0, Math.min(selEnd, len));
        if (imeView.getSelectionStart() != s || imeView.getSelectionEnd() != e) {
            imeView.setSelection(s, e);
        }
    }

    public void clearImeText() {
        composing = false;
        composingText = "";
        restartAfterBackspace = false;
        if (imeView != null) {
            imeView.setText("");
            imeView.setSelection(0);
        }
    }

    boolean isComposing() {
        return composing;
    }

    /** After a backspace restart Gboard commits the unchanged preedit once
     * before sending the next full-word composition; swallow that echo so it
     * does not end egui's composition or duplicate the word. */
    boolean swallowRestartCommit(CharSequence text) {
        if (restartAfterBackspace && composing && text != null
            && text.toString().equals(composingText)) {
            Log.d(TAG, "Ime swallow restart commit len=" + text.length());
            return true;
        }
        return false;
    }

    /** Swallow the restart echo of finishComposingText as well. */
    boolean swallowRestartFinish() {
        if (restartAfterBackspace && composing) {
            Log.d(TAG, "Ime swallow restart finish len=" + composingText.length());
            return true;
        }
        return false;
    }

    /**
     * Re-read the shadow editor's composing span after a backspace was applied
     * through the real InputConnection, then mirror the shorter preedit into
     * egui. This keeps Android's selection/composing notifications intact so
     * the IME does not resurrect the deleted character on the next key.
     */
    void afterComposingBackspace() {
        if (imeView == null) {
            return;
        }
        Editable editable = imeView.getText();
        int selStart = Selection.getSelectionStart(editable);
        int selEnd = Selection.getSelectionEnd(editable);
        int start = Math.min(selStart, selEnd);
        int end = Math.max(selStart, selEnd);
        int beforeLen = editable.length();
        if (start != end) {
            editable.delete(start, end);
        } else if (end > 0) {
            int cp = Character.codePointBefore(editable, end);
            int prev = end - Character.charCount(cp);
            editable.delete(prev, end);
        }
        int cs = BaseInputConnection.getComposingSpanStart(editable);
        int ce = BaseInputConnection.getComposingSpanEnd(editable);
        String next = "";
        if (cs >= 0 && ce > cs && ce <= editable.length()) {
            next = editable.subSequence(cs, ce).toString();
        }
        int newSel = Selection.getSelectionStart(editable);
        Log.d(TAG, "Ime backspace composing focus=" + imeView.isFocused() + " shadow " + beforeLen + "->" + editable.length()
            + " sel=" + selStart + ".." + selEnd + " newSel=" + newSel + " composing len=" + next.length()
            + " span=" + cs + ".." + ce);
        // Tell the IME to restart input from the updated editor text so it
        // resyncs its composing buffer; otherwise Gboard re-sends the deleted
        // suffix together with the next key. Keep the composing span in the
        // shadow editor so the next setComposingText replaces it instead of
        // appending a duplicated word.
        composing = true;
        composingText = next;
        nativeImePreedit(next);
        restartAfterBackspace = true;
        if (imm != null) {
            imm.restartInput(imeView);
        }
    }

    // ---- callbacks from the InputConnection wrapper ------------------------

    void onImePreedit(String text) {
        if (text == null) {
            text = "";
        }
        composing = true;
        composingText = text;
        Log.d(TAG, "Ime preedit len=" + text.length());
        nativeImePreedit(text);
    }

    void onImeCommit(String text) {
        if (text == null) {
            text = "";
        }
        composing = false;
        composingText = "";
        Log.d(TAG, "Ime commit len=" + text.length());
        if ("\n".equals(text) || "\r".equals(text) || "\r\n".equals(text)) {
            nativeImeKey(KEY_ENTER);
        } else {
            nativeImeCommit(text);
        }
    }

    void onImeFinishComposing() {
        if (composing) {
            String text = composingText == null ? "" : composingText;
            composing = false;
            composingText = "";
            Log.d(TAG, "Ime finish composing len=" + text.length());
            if (!text.isEmpty()) {
                nativeImeCommit(text);
            }
        }
    }

    void onImeDelete(int before, int after) {
        if (before < 0) before = 0;
        if (after < 0) after = 0;
        if (before == 0 && after == 0) {
            return;
        }
        Log.d(TAG, "Ime delete before=" + before + " after=" + after);
        nativeImeDelete(before, after);
    }

    void onImeEditorAction() {
        Log.d(TAG, "Ime editor action");
        nativeImeKey(KEY_ENTER);
    }

    void onImeKeyEvent(KeyEvent event) {
        if (event == null) {
            return;
        }
        int action = event.getAction();
        if (action != KeyEvent.ACTION_DOWN && action != KeyEvent.ACTION_MULTIPLE) {
            return;
        }
        int keyCode = event.getKeyCode();
        switch (keyCode) {
            case KeyEvent.KEYCODE_ENTER:
            case KeyEvent.KEYCODE_NUMPAD_ENTER:
                nativeImeKey(KEY_ENTER);
                return;
            case KeyEvent.KEYCODE_DEL:
                nativeImeKey(KEY_BACKSPACE);
                return;
            case KeyEvent.KEYCODE_FORWARD_DEL:
                nativeImeKey(KEY_DELETE);
                return;
            case KeyEvent.KEYCODE_DPAD_LEFT:
                nativeImeKey(KEY_LEFT);
                return;
            case KeyEvent.KEYCODE_DPAD_RIGHT:
                nativeImeKey(KEY_RIGHT);
                return;
            case KeyEvent.KEYCODE_DPAD_UP:
                nativeImeKey(KEY_UP);
                return;
            case KeyEvent.KEYCODE_DPAD_DOWN:
                nativeImeKey(KEY_DOWN);
                return;
            case KeyEvent.KEYCODE_TAB:
                nativeImeKey(KEY_TAB);
                return;
            default:
                break;
        }
        int unicode = event.getUnicodeChar(event.getMetaState());
        if (unicode >= 32 && unicode != 127) {
            String text = new String(Character.toChars(unicode));
            nativeImeCommit(text);
        }
    }

    private static native void nativeImePreedit(String text);
    private static native void nativeImeCommit(String text);
    private static native void nativeImeDelete(int before, int after);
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
        public boolean onKeyDown(int keyCode, KeyEvent event) {
            activity.onImeKeyEvent(event);
            return true;
        }
    }

    private static final class BridgeInputConnection extends InputConnectionWrapper {
        private final RustOnAnaActivity activity;

        BridgeInputConnection(InputConnection target, RustOnAnaActivity activity) {
            super(target, true);
            this.activity = activity;
        }

        @Override
        public boolean setComposingText(CharSequence text, int newCursorPosition) {
            boolean result = super.setComposingText(text, newCursorPosition);
            activity.restartAfterBackspace = false;
            activity.onImePreedit(text == null ? "" : text.toString());
            return result;
        }

        @Override
        public boolean commitText(CharSequence text, int newCursorPosition) {
            if (activity.swallowRestartCommit(text)) {
                return true;
            }
            boolean result = super.commitText(text, newCursorPosition);
            activity.onImeCommit(text == null ? "" : text.toString());
            return result;
        }

        @Override
        public boolean finishComposingText() {
            if (activity.swallowRestartFinish()) {
                return true;
            }
            boolean result = super.finishComposingText();
            activity.onImeFinishComposing();
            return result;
        }

        @Override
        public boolean deleteSurroundingText(int beforeLength, int afterLength) {
            boolean result = super.deleteSurroundingText(beforeLength, afterLength);
            activity.onImeDelete(beforeLength, afterLength);
            return result;
        }

        @Override
        public boolean deleteSurroundingTextInCodePoints(int beforeLength, int afterLength) {
            boolean result = super.deleteSurroundingTextInCodePoints(beforeLength, afterLength);
            activity.onImeDelete(beforeLength, afterLength);
            return result;
        }

        @Override
        public boolean replaceText(
            int start,
            int end,
            CharSequence text,
            int newCursorPosition,
            android.view.inputmethod.TextAttribute textAttribute
        ) {
            boolean result = super.replaceText(start, end, text, newCursorPosition, textAttribute);
            activity.onImeCommit(text == null ? "" : text.toString());
            return result;
        }

        @Override
        public boolean sendKeyEvent(KeyEvent event) {
            if (event != null
                && event.getAction() == KeyEvent.ACTION_DOWN
                && event.getKeyCode() == KeyEvent.KEYCODE_DEL
                && activity.isComposing()) {
                activity.afterComposingBackspace();
                return true;
            }
            activity.onImeKeyEvent(event);
            return true;
        }

        @Override
        public boolean performEditorAction(int editorAction) {
            activity.onImeEditorAction();
            return true;
        }
    }
}