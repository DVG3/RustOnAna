//! Android soft-keyboard (IME) bridge.
//!
//! winit 0.30's Android backend only forwards hardware key events and shows
//! the soft keyboard on the decor view without an `InputConnection`, so
//! composing keyboards (Vietnamese Telex/VNI, etc.) never deliver text.
//!
//! `RustOnAnaActivity` hosts an off-screen `EditText` with a real Android
//! `InputConnection`. Its composing/commit/delete calls are forwarded to Rust
//! through JNI, queued here and injected into egui as `Event::Ime` events.
//! Desktop builds compile no-op stubs.

#[cfg(not(target_os = "android"))]
use eframe::egui;

#[cfg(not(target_os = "android"))]
pub fn init(_ctx: &egui::Context) {}

#[cfg(not(target_os = "android"))]
pub fn frame_begin(_ctx: &egui::Context) {}

#[cfg(not(target_os = "android"))]
pub fn note_focus(_ctx: &egui::Context, _resp: &egui::Response, _text: &str) {}

#[cfg(not(target_os = "android"))]
pub fn frame_end(_ctx: &egui::Context) {}

#[cfg(target_os = "android")]
mod imp {
    use std::collections::VecDeque;
    use std::sync::{Mutex, OnceLock};

    use eframe::egui;
    use jni::objects::{JClass, JObject, JString};
    use jni::sys::jint;
    use jni::{EnvUnowned, JValue, JavaVM, jni_sig, jni_str};

    enum BridgeEvent {
        Preedit(String),
        Commit(String),
        Delete { before: usize, after: usize },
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
        if !events.is_empty() {
            ctx.input_mut(|input| {
                for event in events {
                    match event {
                        BridgeEvent::Preedit(text) => {
                            log::debug!("android ime -> preedit len={}", text.len());
                            input.events.push(egui::Event::Ime(egui::ImeEvent::Preedit {
                                text,
                                active_range_chars: None,
                            }));
                        }
                        BridgeEvent::Commit(text) => {
                            log::debug!("android ime -> commit len={}", text.len());
                            input.events.push(egui::Event::Ime(egui::ImeEvent::Commit(text)));
                        }
                        BridgeEvent::Delete { before, after } => {
                            log::debug!("android ime -> delete before={before} after={after}");
                            input.events.push(egui::Event::Ime(
                                egui::ImeEvent::DeleteSurrounding {
                                    before_chars: before,
                                    after_chars: after,
                                },
                            ));
                        }
                        BridgeEvent::Key(key) => {
                            log::debug!("android ime -> key {key:?}");
                            input.events.push(egui::Event::Key {
                                key,
                                physical_key: None,
                                pressed: true,
                                repeat: false,
                                modifiers: egui::Modifiers::NONE,
                            });
                        }
                    }
                }
            });
        }
        if let Ok(mut focus) = FOCUS.lock() {
            *focus = None;
        }
    }

    pub fn note_focus(ctx: &egui::Context, resp: &egui::Response, text: &str) {
        if !resp.has_focus() {
            return;
        }
        let (primary_char, secondary_char) =
            match egui::text_edit::TextEditState::load(ctx, resp.id) {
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
            };
        if let Ok(mut focus) = FOCUS.lock() {
            *focus = Some(FocusedText {
                focus_id: resp.id.value(),
                text: text.to_owned(),
                primary_char,
                secondary_char,
            });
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

    pub fn frame_end(ctx: &egui::Context) {
        let active = ctx.egui_wants_keyboard_input();
        let focused = if active {
            FOCUS.lock().ok().and_then(|mut focus| focus.take())
        } else {
            if let Ok(mut focus) = FOCUS.lock() {
                *focus = None;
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
            let text_changed = focus_changed
                || last.text != text
                || last.sel_start != sel_start
                || last.sel_end != sel_end;
            if text_changed {
                let first_show = !last.active;
                let reset = focus_changed;
                last.active = true;
                last.focus_id = focused.focus_id;
                last.text = text.clone();
                last.sel_start = sel_start;
                last.sel_end = sel_end;
                log::debug!("frame_end sync text={:?} sel={}..{} reset={} show={}", text, sel_start, sel_end, reset, first_show || reset);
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
    pub extern "system" fn Java_com_rustonana_app_RustOnAnaActivity_nativeImePreedit<'caller>(
        mut unowned_env: EnvUnowned<'caller>,
        _class: JClass<'caller>,
        text: JString<'caller>,
    ) {
        let outcome = unowned_env.with_env(|env| -> jni::errors::Result<()> {
            let text = text.try_to_string(env)?;
            log::debug!("java ime preedit text={:?} len={}", text, text.len());
            enqueue(BridgeEvent::Preedit(text));
            Ok(())
        });
        let _ = outcome.resolve::<jni::errors::ThrowRuntimeExAndDefault>();
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_rustonana_app_RustOnAnaActivity_nativeImeCommit<'caller>(
        mut unowned_env: EnvUnowned<'caller>,
        _class: JClass<'caller>,
        text: JString<'caller>,
    ) {
        let outcome = unowned_env.with_env(|env| -> jni::errors::Result<()> {
            let text = text.try_to_string(env)?;
            log::debug!("java ime commit text={:?} len={}", text, text.len());
            enqueue(BridgeEvent::Commit(text));
            Ok(())
        });
        let _ = outcome.resolve::<jni::errors::ThrowRuntimeExAndDefault>();
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_rustonana_app_RustOnAnaActivity_nativeImeDelete<'caller>(
        mut unowned_env: EnvUnowned<'caller>,
        _class: JClass<'caller>,
        before: jint,
        after: jint,
    ) {
        let outcome = unowned_env.with_env(|_env| -> jni::errors::Result<()> {
            let before = before.max(0) as usize;
            let after = after.max(0) as usize;
            if before > 0 || after > 0 {
                enqueue(BridgeEvent::Delete { before, after });
            }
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