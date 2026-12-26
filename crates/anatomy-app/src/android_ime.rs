//! Android soft-keyboard (IME) bridge.
//!
//! winit 0.30's Android backend only forwards hardware key events and shows
//! the soft keyboard on the decor view without an `InputConnection`, so
//! composing keyboards (Vietnamese Telex/VNI, etc.) never deliver text.
//!
//! `RustOnAnaActivity` hosts an off-screen `EditText` as the single source of
//! truth for text, composing spans, selection, and backspace. Every change is
//! mirrored here as a `(text, sel_start, sel_end)` UTF-16 snapshot and applied
//! directly to the focused `egui::TextEdit` buffer and cursor state.
//! Desktop builds compile no-op stubs.

#[cfg(not(target_os = "android"))]
use eframe::egui;

#[cfg(not(target_os = "android"))]
pub fn init(_ctx: &egui::Context) {}

#[cfg(not(target_os = "android"))]
pub fn frame_begin(_ctx: &egui::Context) {}

#[cfg(not(target_os = "android"))]
pub fn note_focus(_ctx: &egui::Context, _resp: &egui::Response, _text: &mut String) -> bool {
    false
}

#[cfg(not(target_os = "android"))]
pub fn frame_end(_ctx: &egui::Context) {}

#[cfg(target_os = "android")]
mod imp {
    use std::collections::VecDeque;
    use std::sync::{Mutex, OnceLock};

    use eframe::egui;
    use egui::text::{CCursor, CCursorRange};
    use jni::objects::{JClass, JObject, JString};
    use jni::sys::jint;
    use jni::{EnvUnowned, JValue, JavaVM, jni_sig, jni_str};

    struct SyncSnapshot {
        text: String,
        sel_start: i32,
        sel_end: i32,
    }

    enum BridgeEvent {
        Sync(SyncSnapshot),
        Key(egui::Key),
    }

    struct FocusedText {
        focus_id: u64,
        text: String,
        primary_char: usize,
        secondary_char: usize,
    }

    #[derive(Default)]
    struct LastState {
        active: bool,
        focus_id: u64,
        text: String,
        sel_start: i32,
        sel_end: i32,
    }

    enum JavaCmd {
        Update {
            text: String,
            sel_start: i32,
            sel_end: i32,
            reset: bool,
            show: bool,
        },
        Hide,
    }

    static QUEUE: Mutex<VecDeque<BridgeEvent>> = Mutex::new(VecDeque::new());
    static PENDING_SYNC: Mutex<Option<SyncSnapshot>> = Mutex::new(None);
    static CTX: OnceLock<egui::Context> = OnceLock::new();
    static FOCUS: Mutex<Option<FocusedText>> = Mutex::new(None);
    static LAST: Mutex<LastState> = Mutex::new(LastState {
        active: false,
        focus_id: 0,
        text: String::new(),
        sel_start: 0,
        sel_end: 0,
    });

    pub fn init(ctx: &egui::Context) {
        let _ = CTX.set(ctx.clone());
    }

    fn enqueue(event: BridgeEvent) {
        if let Ok(mut queue) = QUEUE.lock() {
            queue.push_back(event);
        }
        if let Some(ctx) = CTX.get() {
            ctx.request_repaint();
        }
    }

    pub fn frame_begin(ctx: &egui::Context) {
        let events: Vec<BridgeEvent> = match QUEUE.lock() {
            Ok(mut queue) => queue.drain(..).collect(),
            Err(_) => Vec::new(),
        };
        let mut latest_sync: Option<SyncSnapshot> = None;
        let mut keys: Vec<egui::Key> = Vec::new();
        for event in events {
            match event {
                BridgeEvent::Sync(snap) => {
                    latest_sync = Some(snap);
                }
                BridgeEvent::Key(key) => {
                    keys.push(key);
                }
            }
        }
        if let Some(snap) = latest_sync {
            if let Ok(mut pending) = PENDING_SYNC.lock() {
                *pending = Some(snap);
            }
        }
        if !keys.is_empty() {
            ctx.input_mut(|input| {
                for key in keys {
                    log::debug!("android ime -> key {key:?}");
                    input.events.push(egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            });
        }
        if let Ok(mut focus) = FOCUS.lock() {
            *focus = None;
        }
    }

    fn char_to_utf16(text: &str, char_index: usize) -> i32 {
        let mut utf16 = 0usize;
        for (i, ch) in text.chars().enumerate() {
            if i >= char_index {
                break;
            }
            utf16 += ch.len_utf16();
        }
        utf16 as i32
    }

    fn utf16_to_char(text: &str, utf16_index: i32) -> usize {
        if utf16_index <= 0 {
            return 0;
        }
        let target = utf16_index as usize;
        let mut seen = 0usize;
        for (i, ch) in text.chars().enumerate() {
            if seen >= target {
                return i;
            }
            seen += ch.len_utf16();
        }
        text.chars().count()
    }

    /// Register the focused text field and apply any pending snapshot from the
    /// off-screen Android `EditText`. Returns `true` if `text` was changed.
    pub fn note_focus(ctx: &egui::Context, resp: &egui::Response, text: &mut String) -> bool {
        if !resp.has_focus() {
            return false;
        }

        let mut text_changed = false;
        let mut synced_sel: Option<(usize, usize)> = None;
        let same_focus = LAST
            .lock()
            .map(|last| last.active && last.focus_id == resp.id.value())
            .unwrap_or(false);

        if same_focus {
            let pending = PENDING_SYNC.lock().ok().and_then(|mut p| p.take());
            if let Some(snap) = pending {
                let c_start = utf16_to_char(&snap.text, snap.sel_start);
                let c_end = utf16_to_char(&snap.text, snap.sel_end);
                if *text != snap.text {
                    *text = snap.text.clone();
                    text_changed = true;
                }
                let mut state = egui::text_edit::TextEditState::load(ctx, resp.id).unwrap_or_default();
                state
                    .cursor
                    .set_char_range(Some(CCursorRange::two(CCursor::new(c_start), CCursor::new(c_end))));
                state.store(ctx, resp.id);
                synced_sel = Some((c_end, c_start));

                if let Ok(mut last) = LAST.lock() {
                    last.text = snap.text;
                    last.sel_start = snap.sel_start;
                    last.sel_end = snap.sel_end;
                }
                if text_changed {
                    ctx.request_repaint();
                }
            }
        }

        let (primary_char, secondary_char) = match synced_sel {
            Some(pair) => pair,
            None => match egui::text_edit::TextEditState::load(ctx, resp.id) {
                Some(state) => match state.cursor.char_range() {
                    Some(range) => (range.primary.index.0, range.secondary.index.0),
                    None => {
                        let end = text.chars().count();
                        (end, end)
                    }
                },
                None => {
                    let end = text.chars().count();
                    (end, end)
                }
            },
        };
        if let Ok(mut focus) = FOCUS.lock() {
            *focus = Some(FocusedText {
                focus_id: resp.id.value(),
                text: text.clone(),
                primary_char,
                secondary_char,
            });
        }
        text_changed
    }

    pub fn frame_end(ctx: &egui::Context) {
        let active = ctx.egui_wants_keyboard_input();
        let focused = if active {
            FOCUS.lock().ok().and_then(|mut focus| focus.take())
        } else {
            if let Ok(mut focus) = FOCUS.lock() {
                *focus = None;
            }
            if let Ok(mut pending) = PENDING_SYNC.lock() {
                *pending = None;
            }
            None
        };

        let mut last = match LAST.lock() {
            Ok(last) => last,
            Err(_) => return,
        };

        if let Some(focused) = focused {
            let text = focused.text;
            let p = char_to_utf16(&text, focused.primary_char);
            let s = char_to_utf16(&text, focused.secondary_char);
            let sel_start = p.min(s);
            let sel_end = p.max(s);
            let focus_changed = !last.active || last.focus_id != focused.focus_id;
            let state_changed = focus_changed
                || last.text != text
                || last.sel_start != sel_start
                || last.sel_end != sel_end;
            if state_changed {
                if focus_changed {
                    if let Ok(mut pending) = PENDING_SYNC.lock() {
                        *pending = None;
                    }
                }
                let first_show = !last.active;
                let reset = focus_changed;
                last.active = true;
                last.focus_id = focused.focus_id;
                last.text = text.clone();
                last.sel_start = sel_start;
                last.sel_end = sel_end;
                log::debug!(
                    "frame_end sync text_len={} sel={}..{} reset={} show={}",
                    text.len(),
                    sel_start,
                    sel_end,
                    reset,
                    first_show || reset
                );
                drop(last);
                schedule_java(JavaCmd::Update {
                    text,
                    sel_start,
                    sel_end,
                    reset,
                    show: first_show || reset,
                });
            }
        } else if last.active {
            last.active = false;
            last.focus_id = 0;
            last.text.clear();
            last.sel_start = 0;
            last.sel_end = 0;
            drop(last);
            schedule_java(JavaCmd::Hide);
        }
    }

    fn schedule_java(cmd: JavaCmd) {
        let Some(app) = crate::platform::android_app() else {
            return;
        };
        let app_for_java = app.clone();
        app.run_on_java_main_thread(Box::new(move || {
            let vm = unsafe { JavaVM::from_raw(app_for_java.vm_as_ptr().cast()) };
            let result = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
                let raw = app_for_java.activity_as_ptr() as jni::sys::jobject;
                let activity = unsafe { env.as_cast_raw::<JObject>(&raw)? };
                match &cmd {
                    JavaCmd::Update {
                        text,
                        sel_start,
                        sel_end,
                        reset,
                        show,
                    } => {
                        if *reset {
                            env.call_method(
                                activity.as_ref(),
                                jni_str!("clearImeText"),
                                jni_sig!("()V"),
                                &[],
                            )?;
                        }
                        let jtext = env.new_string(text)?;
                        env.call_method(
                            activity.as_ref(),
                            jni_str!("syncImeText"),
                            jni_sig!("(Ljava/lang/String;II)V"),
                            &[
                                JValue::Object(jtext.as_ref()),
                                JValue::Int(*sel_start),
                                JValue::Int(*sel_end),
                            ],
                        )?;
                        if *show {
                            env.call_method(
                                activity.as_ref(),
                                jni_str!("showIme"),
                                jni_sig!("()V"),
                                &[],
                            )?;
                        }
                    }
                    JavaCmd::Hide => {
                        env.call_method(
                            activity.as_ref(),
                            jni_str!("hideIme"),
                            jni_sig!("()V"),
                            &[],
                        )?;
                    }
                }
                Ok(())
            });
            if let Err(err) = result {
                log::warn!("android ime JNI call failed: {err:?}");
            }
        }));
    }

    fn native_key_to_egui(key: jint) -> Option<egui::Key> {
        match key {
            1 => Some(egui::Key::Enter),
            2 => Some(egui::Key::Backspace),
            3 => Some(egui::Key::ArrowLeft),
            4 => Some(egui::Key::ArrowRight),
            5 => Some(egui::Key::ArrowUp),
            6 => Some(egui::Key::ArrowDown),
            7 => Some(egui::Key::Tab),
            8 => Some(egui::Key::Delete),
            _ => None,
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_rustonana_app_RustOnAnaActivity_nativeImeSync<'caller>(
        mut unowned_env: EnvUnowned<'caller>,
        _class: JClass<'caller>,
        text: JString<'caller>,
        sel_start: jint,
        sel_end: jint,
    ) {
        let outcome = unowned_env.with_env(|env| -> jni::errors::Result<()> {
            let text = text.try_to_string(env)?;
            enqueue(BridgeEvent::Sync(SyncSnapshot {
                text,
                sel_start,
                sel_end,
            }));
            Ok(())
        });
        let _ = outcome.resolve::<jni::errors::ThrowRuntimeExAndDefault>();
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_rustonana_app_RustOnAnaActivity_nativeImeKey<'caller>(
        mut unowned_env: EnvUnowned<'caller>,
        _class: JClass<'caller>,
        key: jint,
    ) {
        let outcome = unowned_env.with_env(|_env| -> jni::errors::Result<()> {
            if let Some(key) = native_key_to_egui(key) {
                enqueue(BridgeEvent::Key(key));
            }
            Ok(())
        });
        let _ = outcome.resolve::<jni::errors::ThrowRuntimeExAndDefault>();
    }
}

#[cfg(target_os = "android")]
pub use imp::{frame_begin, frame_end, init, note_focus};
