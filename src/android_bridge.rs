//! Android platform bridge: soft keyboard IME, safe display insets, native JNI clipboard,
//! direct app/URL launcher, partial pairing wake lock, and in-app embedded Android WebView.
//!
//! On non-Android platforms every function compiles to a lightweight no-op so desktop code
//! can call this module uniformly without scattered `#[cfg]` blocks.

#[derive(Clone, Debug)]
pub enum AndroidWebNav {
    Back,
    Forward,
    Reload,
    LoadUrl(String),
    Close,
}

#[cfg(any(target_os = "android", test))]
fn decode_ime_event(kind: i32, arg1: i32, arg2: i32, text: String) -> Option<egui::Event> {
    const KIND_PREEDIT: i32 = 1;
    const KIND_COMMIT: i32 = 2;
    const KIND_DELETE_SURROUNDING: i32 = 3;
    const KIND_KEY: i32 = 4;

    match kind {
        KIND_PREEDIT => Some(egui::Event::Ime(egui::ImeEvent::Preedit {
            text,
            active_range_chars: None,
        })),
        KIND_COMMIT => Some(egui::Event::Ime(egui::ImeEvent::Commit(text))),
        KIND_DELETE_SURROUNDING => {
            if arg1 > 0 || arg2 > 0 {
                Some(egui::Event::Ime(egui::ImeEvent::DeleteSurrounding {
                    before_chars: arg1.max(0) as usize,
                    after_chars: arg2.max(0) as usize,
                }))
            } else {
                None
            }
        }
        KIND_KEY => {
            let key = match arg1 {
                1 => egui::Key::Backspace,
                2 => egui::Key::Delete,
                3 => egui::Key::Enter,
                4 => egui::Key::Tab,
                5 => egui::Key::ArrowLeft,
                6 => egui::Key::ArrowRight,
                7 => egui::Key::ArrowUp,
                8 => egui::Key::ArrowDown,
                9 => egui::Key::Home,
                10 => egui::Key::End,
                _ => return None,
            };
            Some(egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            })
        }
        _ => None,
    }
}

#[cfg(any(target_os = "android", test))]
fn parse_rgba_blob(bytes: &[u8]) -> Option<egui::ColorImage> {
    if bytes.len() < 8 {
        return None;
    }
    let w = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let h = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    if w == 0 || h == 0 || w > 512 || h > 512 {
        return None;
    }
    let expected = 8usize.checked_add(w.checked_mul(h)?.checked_mul(4)?)?;
    if bytes.len() != expected {
        return None;
    }
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [w, h],
        &bytes[8..],
    ))
}

#[cfg(target_os = "android")]
mod imp {
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::{Duration, Instant};

    use jni::objects::{Global, JByteArray, JClass, JObject, JString, JValue};
    use jni::{EnvUnowned, JavaVM, NativeMethod, jni_sig, jni_str};
    use winit::platform::android::activity::AndroidApp;

    use super::{AndroidWebNav, decode_ime_event, parse_rgba_blob};

    static ANDROID_APP: OnceLock<AndroidApp> = OnceLock::new();
    static EGUI_CTX: OnceLock<egui::Context> = OnceLock::new();
    static KEYBOARD_SHOWN: AtomicBool = AtomicBool::new(false);
    static WEBVIEW_VISIBLE: AtomicBool = AtomicBool::new(false);
    static IME_VIEW: OnceLock<Mutex<Option<Global<JObject<'static>>>>> = OnceLock::new();
    static EMOJI_RENDERER_CLS: OnceLock<Mutex<Option<Global<JClass<'static>>>>> = OnceLock::new();
    static WEBVIEW_HOST_CLS: OnceLock<Mutex<Option<Global<JClass<'static>>>>> = OnceLock::new();
    static IME_QUEUE: OnceLock<Mutex<Vec<egui::Event>>> = OnceLock::new();
    static IME_NATIVE_REGISTERED: AtomicBool = AtomicBool::new(false);
    static IME_VIEW_READY: AtomicBool = AtomicBool::new(false);
    static LAST_FOCUSED_ID: AtomicU64 = AtomicU64::new(0);
    static INSETS_TYPE_MASK: AtomicI32 = AtomicI32::new(0);
    static INSETS_CACHE: OnceLock<Mutex<(Instant, f32, (f32, f32))>> = OnceLock::new();
    static INSETS_FAST_UNTIL: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    static PAIRING_WAKELOCK: OnceLock<Mutex<Option<Global<JObject<'static>>>>> = OnceLock::new();
    static WEBVIEW_ACTIVE: OnceLock<Mutex<std::collections::HashSet<u64>>> = OnceLock::new();
    static WEBVIEW_LAST_STATE: OnceLock<Mutex<Option<(u64, u64, i32, i32, i32, i32)>>> =
        OnceLock::new();
    static ANDROID_MEDIA_PLAYER: OnceLock<Mutex<Option<Global<JObject<'static>>>>> =
        OnceLock::new();
    static ANDROID_MEDIA_RECORDER: OnceLock<Mutex<Option<Global<JObject<'static>>>>> =
        OnceLock::new();
    static NOTIF_SEQ: AtomicU32 = AtomicU32::new(2000);

    pub fn init(app: AndroidApp) {
        let _ = ANDROID_APP.set(app.clone());
        configure_system_bars(&app);
    }

    pub fn register_egui_ctx(ctx: egui::Context) {
        let _ = EGUI_CTX.set(ctx);
    }

    pub fn install_android_system_fonts(ctx: &egui::Context) {
        const MAX_FONT_BYTES: u64 = 4 * 1024 * 1024;
        const FALLBACK_FONTS: &[(&str, &str)] = &[
            ("android_roboto", "/system/fonts/Roboto-Regular.ttf"),
            (
                "android_arabic",
                "/system/fonts/NotoNaskhArabic-Regular.ttf",
            ),
            ("android_hebrew", "/system/fonts/NotoSansHebrew-Regular.ttf"),
            (
                "android_devanagari",
                "/system/fonts/NotoSansDevanagari-Regular.ttf",
            ),
            ("android_thai", "/system/fonts/NotoSansThai-Regular.ttf"),
            (
                "android_georgian",
                "/system/fonts/NotoSansGeorgian-Regular.ttf",
            ),
            (
                "android_armenian",
                "/system/fonts/NotoSansArmenian-Regular.ttf",
            ),
            (
                "android_bengali",
                "/system/fonts/NotoSansBengali-Regular.ttf",
            ),
            ("android_tamil", "/system/fonts/NotoSansTamil-Regular.ttf"),
        ];

        let mut fonts = egui::FontDefinitions::default();
        let mut loaded_any = false;
        for (name, path) in FALLBACK_FONTS {
            let Ok(meta) = std::fs::metadata(path) else {
                continue;
            };
            if meta.len() == 0 || meta.len() > MAX_FONT_BYTES {
                continue;
            }
            let Ok(bytes) = std::fs::read(path) else {
                continue;
            };
            fonts.font_data.insert(
                (*name).to_owned(),
                Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .push((*name).to_owned());
            if *name == "android_roboto" {
                fonts
                    .families
                    .entry(egui::FontFamily::Monospace)
                    .or_default()
                    .push((*name).to_owned());
            }
            loaded_any = true;
        }
        if loaded_any {
            ctx.set_fonts(fonts);
        }
    }

    fn ime_view_slot() -> &'static Mutex<Option<Global<JObject<'static>>>> {
        IME_VIEW.get_or_init(|| Mutex::new(None))
    }

    fn ime_queue() -> &'static Mutex<Vec<egui::Event>> {
        IME_QUEUE.get_or_init(|| Mutex::new(Vec::new()))
    }

    extern "system" fn android_ime_on_event<'local>(
        mut unowned_env: EnvUnowned<'local>,
        _class: JClass<'local>,
        kind: jni::sys::jint,
        arg1: jni::sys::jint,
        arg2: jni::sys::jint,
        text: JString<'local>,
    ) {
        let outcome = unowned_env.with_env(|env| -> jni::errors::Result<()> {
            let text_str = if text.is_null() {
                String::new()
            } else {
                text.try_to_string(env).unwrap_or_default()
            };
            if let Some(ev) = decode_ime_event(kind, arg1, arg2, text_str) {
                ime_queue()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(ev);
                if let Some(ctx) = EGUI_CTX.get() {
                    ctx.request_repaint();
                }
            }
            Ok(())
        });
        outcome.resolve::<jni::errors::ThrowRuntimeExAndDefault>();
    }

    fn ensure_ime_view(env: &mut jni::Env<'_>, activity: &JObject<'_>) -> bool {
        if ime_view_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
        {
            return true;
        }
        let res = (|| -> jni::errors::Result<bool> {
            let loader = env
                .call_method(
                    activity,
                    jni_str!("getClassLoader"),
                    jni_sig!("()Ljava/lang/ClassLoader;"),
                    &[],
                )?
                .l()?;
            if loader.is_null() {
                return Ok(false);
            }
            let cls_name = env.new_string("org.obsidianchat.app.OnyxImeView")?;
            let cls_obj = env
                .call_method(
                    &loader,
                    jni_str!("loadClass"),
                    jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"),
                    &[JValue::Object(&cls_name)],
                )?
                .l()?;
            if cls_obj.is_null() {
                return Ok(false);
            }
            let ime_cls = env.cast_local::<JClass>(cls_obj)?;

            if !IME_NATIVE_REGISTERED.load(Ordering::Acquire) {
                let methods = [unsafe {
                    NativeMethod::from_raw_parts(
                        jni_str!("nativeOnImeEvent"),
                        jni_str!("(IIILjava/lang/String;)V"),
                        android_ime_on_event as *mut std::ffi::c_void,
                    )
                }];
                unsafe {
                    env.register_native_methods(&ime_cls, &methods)?;
                }
                IME_NATIVE_REGISTERED.store(true, Ordering::Release);
            }

            let ime_view = env.new_object(
                &ime_cls,
                jni_sig!("(Landroid/content/Context;)V"),
                &[JValue::Object(activity)],
            )?;
            if ime_view.is_null() {
                return Ok(false);
            }

            let window = env
                .call_method(
                    activity,
                    jni_str!("getWindow"),
                    jni_sig!("()Landroid/view/Window;"),
                    &[],
                )?
                .l()?;
            let decor = env
                .call_method(
                    &window,
                    jni_str!("getDecorView"),
                    jni_sig!("()Landroid/view/View;"),
                    &[],
                )?
                .l()?;
            // android.R.id.content = 0x01020002
            let content = env
                .call_method(
                    &decor,
                    jni_str!("findViewById"),
                    jni_sig!("(I)Landroid/view/View;"),
                    &[JValue::Int(0x0102_0002)],
                )?
                .l()?;
            if content.is_null() {
                return Ok(false);
            }

            let lp = env.new_object(
                jni_str!("android/widget/FrameLayout$LayoutParams"),
                jni_sig!("(II)V"),
                &[JValue::Int(1), JValue::Int(1)],
            )?;
            let _ = env.set_field(&lp, jni_str!("gravity"), jni_sig!("I"), JValue::Int(0x33));
            let _ = env.call_method(
                &content,
                jni_str!("addView"),
                jni_sig!("(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V"),
                &[JValue::Object(&ime_view), JValue::Object(&lp)],
            );

            let global_view = env.new_global_ref(&ime_view)?;
            *ime_view_slot().lock().unwrap_or_else(|e| e.into_inner()) = Some(global_view);
            IME_VIEW_READY.store(true, Ordering::Release);
            Ok(true)
        })();
        match res {
            Ok(ok) => ok,
            Err(_) => {
                clear_if_exception(env);
                false
            }
        }
    }

    pub(crate) fn clear_ime_view_focus_on_env(env: &mut jni::Env<'_>) {
        if let Some(view) = ime_view_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            let _ = env.call_method(
                view.as_ref(),
                jni_str!("clearFocusOnly"),
                jni_sig!("()V"),
                &[],
            );
            clear_if_exception(env);
        }
    }

    fn configure_system_bars(app: &AndroidApp) {
        let app_clone = app.clone();
        app.run_on_java_main_thread(Box::new(move || {
            let vm_ptr = app_clone.vm_as_ptr() as *mut jni::sys::JavaVM;
            let act_ptr = app_clone.activity_as_ptr() as jni::sys::jobject;
            if vm_ptr.is_null() || act_ptr.is_null() {
                return;
            }
            let vm = unsafe { JavaVM::from_raw(vm_ptr) };
            let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
                let activity = unsafe { JObject::from_raw(env, act_ptr) };
                let res = (|| -> jni::errors::Result<()> {
                    let window = env
                        .call_method(
                            &activity,
                            jni_str!("getWindow"),
                            jni_sig!("()Landroid/view/Window;"),
                            &[],
                        )?
                        .l()?;
                    if window.is_null() {
                        return Ok(());
                    }
                    // FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS = 0x80000000
                    let _ = env.call_method(
                        &window,
                        jni_str!("addFlags"),
                        jni_sig!("(I)V"),
                        &[JValue::Int(0x8000_0000_u32 as i32)],
                    );
                    // Clear FLAG_TRANSLUCENT_STATUS | FLAG_TRANSLUCENT_NAVIGATION | FLAG_FULLSCREEN
                    let _ = env.call_method(
                        &window,
                        jni_str!("clearFlags"),
                        jni_sig!("(I)V"),
                        &[JValue::Int(
                            (0x0400_0000 | 0x0800_0000 | 0x0000_0400) as i32,
                        )],
                    );
                    let _ = env.call_method(
                        &window,
                        jni_str!("setStatusBarColor"),
                        jni_sig!("(I)V"),
                        &[JValue::Int(0)],
                    );
                    let _ = env.call_method(
                        &window,
                        jni_str!("setNavigationBarColor"),
                        jni_sig!("(I)V"),
                        &[JValue::Int(0)],
                    );
                    if AndroidApp::sdk_version() >= 30 {
                        let _ = env.call_method(
                            &window,
                            jni_str!("setDecorFitsSystemWindows"),
                            jni_sig!("(Z)V"),
                            &[JValue::Bool(false)],
                        );
                        if let Ok(ctrl_val) = env.call_method(
                            &window,
                            jni_str!("getInsetsController"),
                            jni_sig!("()Landroid/view/WindowInsetsController;"),
                            &[],
                        ) {
                            if let Ok(ctrl) = ctrl_val.l() {
                                if !ctrl.is_null() {
                                    // Clear LIGHT_STATUS_BARS (0x08) & LIGHT_NAVIGATION_BARS (0x10)
                                    let _ = env.call_method(
                                        &ctrl,
                                        jni_str!("setSystemBarsAppearance"),
                                        jni_sig!("(II)V"),
                                        &[JValue::Int(0), JValue::Int(0x08 | 0x10)],
                                    );
                                }
                            }
                        }
                    } else if let Ok(decor_val) = env.call_method(
                        &window,
                        jni_str!("getDecorView"),
                        jni_sig!("()Landroid/view/View;"),
                        &[],
                    ) {
                        if let Ok(decor) = decor_val.l() {
                            if !decor.is_null() {
                                // SYSTEM_UI_FLAG_LAYOUT_STABLE | LAYOUT_HIDE_NAVIGATION | LAYOUT_FULLSCREEN
                                let _ = env.call_method(
                                    &decor,
                                    jni_str!("setSystemUiVisibility"),
                                    jni_sig!("(I)V"),
                                    &[JValue::Int(0x0100 | 0x0200 | 0x0400)],
                                );
                            }
                        }
                    }
                    Ok(())
                })();
                std::mem::forget(activity);
                res
            });
        }));
    }

    pub fn acquire_pairing_wake_lock() {
        let Some(app) = ANDROID_APP.get() else {
            return;
        };
        let slot = PAIRING_WAKELOCK.get_or_init(|| Mutex::new(None));
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
        if vm_ptr.is_null() || act_ptr.is_null() {
            return;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { JObject::from_raw(env, act_ptr) };
            let res = (|| -> jni::errors::Result<()> {
                let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
                if guard.is_none() {
                    let svc = env.new_string("power")?;
                    let pm = env
                        .call_method(
                            &activity,
                            jni_str!("getSystemService"),
                            jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
                            &[JValue::Object(&svc)],
                        )?
                        .l()?;
                    if !pm.is_null() {
                        let tag = env.new_string("ObsidianChat:Pairing")?;
                        // PARTIAL_WAKE_LOCK = 1
                        let wl = env
                            .call_method(
                                &pm,
                                jni_str!("newWakeLock"),
                                jni_sig!("(ILjava/lang/String;)Landroid/os/PowerManager$WakeLock;"),
                                &[JValue::Int(1), JValue::Object(&tag)],
                            )?
                            .l()?;
                        if !wl.is_null() {
                            *guard = env.new_global_ref(&wl).ok();
                        }
                    }
                }
                if let Some(wl) = guard.as_ref() {
                    let held = env
                        .call_method(wl.as_ref(), jni_str!("isHeld"), jni_sig!("()Z"), &[])?
                        .z()
                        .unwrap_or(false);
                    if !held {
                        // Auto-timeout after 3 minutes so it never stays stuck on crash
                        let _ = env.call_method(
                            wl.as_ref(),
                            jni_str!("acquire"),
                            jni_sig!("(J)V"),
                            &[JValue::Long(180_000)],
                        );
                    }
                }
                Ok(())
            })();
            std::mem::forget(activity);
            res
        });
    }

    pub fn release_pairing_wake_lock() {
        let Some(app) = ANDROID_APP.get() else {
            return;
        };
        let Some(slot) = PAIRING_WAKELOCK.get() else {
            return;
        };
        let Ok(mut guard) = slot.lock() else {
            return;
        };
        let Some(wl) = guard.take() else {
            return;
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        if vm_ptr.is_null() {
            return;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            if env
                .call_method(wl.as_ref(), jni_str!("isHeld"), jni_sig!("()Z"), &[])
                .and_then(|v| v.z())
                .unwrap_or(false)
            {
                let _ = env.call_method(wl.as_ref(), jni_str!("release"), jni_sig!("()V"), &[]);
            }
            Ok(())
        });
    }

    pub fn sync_soft_keyboard(wants_keyboard: bool) {
        sync_soft_keyboard_focus(wants_keyboard, None);
    }

    pub fn sync_soft_keyboard_focus(wants_keyboard: bool, focused_id: Option<u64>) {
        // When an embedded Android WebView is visible, let Android's WebView manage the IME
        // so tapping text fields inside Microsoft Teams / Slack never gets closed by egui.
        if WEBVIEW_VISIBLE.load(Ordering::Relaxed) && !wants_keyboard {
            if KEYBOARD_SHOWN.swap(false, Ordering::Relaxed) {
                LAST_FOCUSED_ID.store(0, Ordering::Relaxed);
                run_on_activity_main_thread(|env, _activity| {
                    clear_ime_view_focus_on_env(env);
                });
            }
            return;
        }

        let was_shown = KEYBOARD_SHOWN.load(Ordering::Relaxed);
        let focus_val = focused_id.unwrap_or(0);
        let prev_focus = LAST_FOCUSED_ID.load(Ordering::Relaxed);

        if wants_keyboard && !was_shown {
            KEYBOARD_SHOWN.store(true, Ordering::Relaxed);
            LAST_FOCUSED_ID.store(focus_val, Ordering::Relaxed);
            bump_insets_refresh_window();
            run_on_activity_main_thread(|env, activity| {
                if ensure_ime_view(env, activity) {
                    if let Some(view) = ime_view_slot()
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .as_ref()
                    {
                        let _ = env.call_method(
                            view.as_ref(),
                            jni_str!("showKeyboard"),
                            jni_sig!("()V"),
                            &[],
                        );
                        clear_if_exception(env);
                        return;
                    }
                }
                if let Some(app) = ANDROID_APP.get() {
                    app.show_soft_input(true);
                }
            });
        } else if wants_keyboard && was_shown && focus_val != 0 && focus_val != prev_focus {
            LAST_FOCUSED_ID.store(focus_val, Ordering::Relaxed);
            run_on_activity_main_thread(|env, _activity| {
                if let Some(view) = ime_view_slot()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                {
                    let _ = env.call_method(
                        view.as_ref(),
                        jni_str!("resetInput"),
                        jni_sig!("()V"),
                        &[],
                    );
                    clear_if_exception(env);
                }
            });
        } else if !wants_keyboard && was_shown {
            KEYBOARD_SHOWN.store(false, Ordering::Relaxed);
            LAST_FOCUSED_ID.store(0, Ordering::Relaxed);
            bump_insets_refresh_window();
            ime_queue()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clear();
            run_on_activity_main_thread(|env, _activity| {
                if let Some(view) = ime_view_slot()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                {
                    let _ = env.call_method(
                        view.as_ref(),
                        jni_str!("hideKeyboard"),
                        jni_sig!("()V"),
                        &[],
                    );
                    clear_if_exception(env);
                    return;
                }
                if let Some(app) = ANDROID_APP.get() {
                    app.hide_soft_input(false);
                }
            });
        }
    }

    pub fn sync_ime_text(text: &str, cursor_utf16: usize) {
        let text_owned = text.to_owned();
        let cursor = cursor_utf16.min(i32::MAX as usize) as i32;
        run_on_activity_main_thread(move |env, activity| {
            if !ensure_ime_view(env, activity) {
                return;
            }
            let view_local = {
                let guard = ime_view_slot().lock().unwrap_or_else(|e| e.into_inner());
                guard
                    .as_ref()
                    .and_then(|v| env.new_local_ref(v.as_ref()).ok())
            };
            let Some(view) = view_local else {
                clear_if_exception(env);
                return;
            };
            if let Ok(j_text) = env.new_string(&text_owned) {
                let _ = env.call_method(
                    &view,
                    jni_str!("setTextFromApp"),
                    jni_sig!("(Ljava/lang/String;I)V"),
                    &[JValue::Object(&j_text), JValue::Int(cursor)],
                );
            }
            clear_if_exception(env);
        });
    }

    pub fn ensure_keyboard_visible() {
        if WEBVIEW_VISIBLE.load(Ordering::Relaxed) {
            return;
        }
        KEYBOARD_SHOWN.store(true, Ordering::Relaxed);
        bump_insets_refresh_window();
        run_on_activity_main_thread(|env, activity| {
            if !ensure_ime_view(env, activity) {
                return;
            }
            let view_local = {
                let guard = ime_view_slot().lock().unwrap_or_else(|e| e.into_inner());
                guard
                    .as_ref()
                    .and_then(|v| env.new_local_ref(v.as_ref()).ok())
            };
            let Some(view) = view_local else {
                clear_if_exception(env);
                return;
            };
            let _ = env.call_method(
                &view,
                jni_str!("ensureKeyboardVisible"),
                jni_sig!("()V"),
                &[],
            );
            clear_if_exception(env);
        });
    }

    pub fn drain_ime_events(raw_input: &mut egui::RawInput) {
        if IME_VIEW_READY.load(Ordering::Acquire) && KEYBOARD_SHOWN.load(Ordering::Relaxed) {
            raw_input
                .events
                .retain(|ev| !matches!(ev, egui::Event::Text(_)));
        }
        let mut drained = {
            let mut q = ime_queue().lock().unwrap_or_else(|e| e.into_inner());
            if q.is_empty() {
                return;
            }
            std::mem::take(&mut *q)
        };
        raw_input.events.append(&mut drained);
    }

    fn query_real_window_insets_px(app: &AndroidApp) -> Option<(f32, f32)> {
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
        if vm_ptr.is_null() || act_ptr.is_null() {
            return None;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let mut out: Option<(f32, f32)> = None;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { JObject::from_raw(env, act_ptr) };
            let res = (|| -> jni::errors::Result<()> {
                let window = env
                    .call_method(
                        &activity,
                        jni_str!("getWindow"),
                        jni_sig!("()Landroid/view/Window;"),
                        &[],
                    )?
                    .l()?;
                if window.is_null() {
                    return Ok(());
                }
                let decor = env
                    .call_method(
                        &window,
                        jni_str!("getDecorView"),
                        jni_sig!("()Landroid/view/View;"),
                        &[],
                    )?
                    .l()?;
                if decor.is_null() {
                    return Ok(());
                }
                let root_insets = env
                    .call_method(
                        &decor,
                        jni_str!("getRootWindowInsets"),
                        jni_sig!("()Landroid/view/WindowInsets;"),
                        &[],
                    )?
                    .l()?;
                if root_insets.is_null() {
                    return Ok(());
                }
                if AndroidApp::sdk_version() >= 30 {
                    let mut mask = INSETS_TYPE_MASK.load(Ordering::Relaxed);
                    if mask == 0 {
                        let type_cls =
                            env.find_class(jni_str!("android/view/WindowInsets$Type"))?;
                        let sb = env
                            .call_static_method(
                                &type_cls,
                                jni_str!("statusBars"),
                                jni_sig!("()I"),
                                &[],
                            )?
                            .i()?;
                        let nb = env
                            .call_static_method(
                                &type_cls,
                                jni_str!("navigationBars"),
                                jni_sig!("()I"),
                                &[],
                            )?
                            .i()?;
                        let dc = env
                            .call_static_method(
                                &type_cls,
                                jni_str!("displayCutout"),
                                jni_sig!("()I"),
                                &[],
                            )?
                            .i()?;
                        let ime = env
                            .call_static_method(&type_cls, jni_str!("ime"), jni_sig!("()I"), &[])?
                            .i()?;
                        mask = sb | nb | dc | ime;
                        INSETS_TYPE_MASK.store(mask, Ordering::Relaxed);
                    }
                    let insets = env
                        .call_method(
                            &root_insets,
                            jni_str!("getInsets"),
                            jni_sig!("(I)Landroid/graphics/Insets;"),
                            &[JValue::Int(mask)],
                        )?
                        .l()?;
                    if !insets.is_null() {
                        let top = env
                            .get_field(&insets, jni_str!("top"), jni_sig!("I"))?
                            .i()?;
                        let bottom = env
                            .get_field(&insets, jni_str!("bottom"), jni_sig!("I"))?
                            .i()?;
                        out = Some((top.max(0) as f32, bottom.max(0) as f32));
                    }
                } else {
                    let top = env
                        .call_method(
                            &root_insets,
                            jni_str!("getSystemWindowInsetTop"),
                            jni_sig!("()I"),
                            &[],
                        )?
                        .i()?;
                    let bottom = env
                        .call_method(
                            &root_insets,
                            jni_str!("getSystemWindowInsetBottom"),
                            jni_sig!("()I"),
                            &[],
                        )?
                        .i()?;
                    out = Some((top.max(0) as f32, bottom.max(0) as f32));
                }
                Ok(())
            })();
            std::mem::forget(activity);
            res
        });
        out
    }

    fn bump_insets_refresh_window() {
        if let Ok(mut until) = INSETS_FAST_UNTIL.get_or_init(|| Mutex::new(None)).lock() {
            *until = Some(Instant::now() + Duration::from_millis(1500));
        }
        if let Some(cache) = INSETS_CACHE.get() {
            if let Ok(mut guard) = cache.lock() {
                guard.0 = Instant::now()
                    .checked_sub(Duration::from_secs(10))
                    .unwrap_or_else(Instant::now);
            }
        }
    }

    /// Returns `(top_dp, bottom_dp)` safe-area padding so the Android status bar,
    /// camera cutout, and 3-button / gesture navigation bar never cover the app UI.
    pub fn safe_insets_dp(pixels_per_point: f32) -> (f32, f32) {
        let ppp = pixels_per_point.max(1.0);
        let Some(app) = ANDROID_APP.get() else {
            return (32.0, 48.0);
        };
        let ttl = {
            let fast = INSETS_FAST_UNTIL
                .get_or_init(|| Mutex::new(None))
                .lock()
                .ok()
                .and_then(|g| *g)
                .is_some_and(|deadline| Instant::now() < deadline);
            if fast {
                Duration::from_millis(150)
            } else {
                Duration::from_millis(2500)
            }
        };
        let cache = INSETS_CACHE.get_or_init(|| {
            Mutex::new((
                Instant::now()
                    .checked_sub(Duration::from_secs(10))
                    .unwrap_or_else(Instant::now),
                0.0,
                (32.0, 48.0),
            ))
        });
        if let Ok(guard) = cache.lock() {
            if (guard.1 - ppp).abs() < 0.01 && guard.0.elapsed() < ttl {
                return guard.2;
            }
        }

        let computed = if let Some((top_px, bot_px)) =
            query_real_window_insets_px(app).filter(|(t, b)| *t > 0.0 || *b > 0.0)
        {
            (
                (top_px / ppp).clamp(24.0, 80.0),
                (bot_px / ppp).clamp(16.0, 420.0),
            )
        } else {
            let rect = app.content_rect();
            let top_dp = if rect.top > 0 {
                (rect.top as f32 / ppp).clamp(24.0, 72.0)
            } else {
                32.0
            };
            let win_h = app.native_window().map(|w| w.height()).unwrap_or(0);
            let bot_dp = if win_h > rect.bottom && rect.bottom > 0 {
                ((win_h - rect.bottom) as f32 / ppp).clamp(16.0, 120.0)
            } else {
                48.0
            };
            (top_dp, bot_dp)
        };

        if let Ok(mut guard) = cache.lock() {
            *guard = (Instant::now(), ppp, computed);
        }
        computed
    }

    fn clear_if_exception(env: &mut jni::Env<'_>) {
        if env.exception_check() {
            env.exception_clear();
        }
    }

    fn run_on_activity_main_thread(
        f: impl FnOnce(&mut jni::Env<'_>, &JObject<'_>) + Send + 'static,
    ) -> bool {
        let Some(app) = ANDROID_APP.get() else {
            return false;
        };
        let app_clone = app.clone();
        app.run_on_java_main_thread(Box::new(move || {
            let vm_ptr = app_clone.vm_as_ptr() as *mut jni::sys::JavaVM;
            let act_ptr = app_clone.activity_as_ptr() as jni::sys::jobject;
            if vm_ptr.is_null() || act_ptr.is_null() {
                return;
            }
            let vm = unsafe { JavaVM::from_raw(vm_ptr) };
            let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
                let activity = unsafe { JObject::from_raw(env, act_ptr) };
                f(env, &activity);
                clear_if_exception(env);
                std::mem::forget(activity);
                Ok(())
            });
        }));
        true
    }

    fn copy_to_clipboard_on_env(
        env: &mut jni::Env<'_>,
        activity: &JObject<'_>,
        text: &str,
    ) -> bool {
        let res = (|| -> jni::errors::Result<()> {
            let service_name = env.new_string("clipboard")?;
            let clipboard = env
                .call_method(
                    activity,
                    jni_str!("getSystemService"),
                    jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
                    &[JValue::Object(&service_name)],
                )?
                .l()?;
            if clipboard.is_null() {
                return Err(jni::errors::Error::NullPtr("clipboard service"));
            }

            let label = env.new_string("OnyxHub")?;
            let content = env.new_string(text)?;
            let clip_cls = env.find_class(jni_str!("android/content/ClipData"))?;
            let clip = env
                .call_static_method(
                    &clip_cls,
                    jni_str!("newPlainText"),
                    jni_sig!(
                        "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;"
                    ),
                    &[JValue::Object(&label), JValue::Object(&content)],
                )?
                .l()?;
            env.call_method(
                &clipboard,
                jni_str!("setPrimaryClip"),
                jni_sig!("(Landroid/content/ClipData;)V"),
                &[JValue::Object(&clip)],
            )?;
            Ok(())
        })();
        if res.is_err() {
            clear_if_exception(env);
            false
        } else {
            true
        }
    }

    fn try_start_activity(
        env: &mut jni::Env<'_>,
        activity: &JObject<'_>,
        intent: &JObject<'_>,
    ) -> bool {
        let res = (|| -> jni::errors::Result<()> {
            let _ = env.call_method(
                intent,
                jni_str!("addFlags"),
                jni_sig!("(I)Landroid/content/Intent;"),
                &[JValue::Int(0x1000_0000_u32 as i32)],
            )?;
            env.call_method(
                activity,
                jni_str!("startActivity"),
                jni_sig!("(Landroid/content/Intent;)V"),
                &[JValue::Object(intent)],
            )?;
            Ok(())
        })();
        if res.is_err() {
            clear_if_exception(env);
            false
        } else {
            true
        }
    }

    fn open_url_on_env(env: &mut jni::Env<'_>, activity: &JObject<'_>, url: &str) -> bool {
        let res = (|| -> jni::errors::Result<bool> {
            let uri_cls = env.find_class(jni_str!("android/net/Uri"))?;
            let j_url = env.new_string(url)?;
            let uri = env
                .call_static_method(
                    &uri_cls,
                    jni_str!("parse"),
                    jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
                    &[JValue::Object(&j_url)],
                )?
                .l()?;
            if uri.is_null() {
                return Ok(false);
            }

            let intent_cls = env.find_class(jni_str!("android/content/Intent"))?;
            let action_view = env.new_string("android.intent.action.VIEW")?;
            let intent = env.new_object(
                &intent_cls,
                jni_sig!("(Ljava/lang/String;Landroid/net/Uri;)V"),
                &[JValue::Object(&action_view), JValue::Object(&uri)],
            )?;
            Ok(try_start_activity(env, activity, &intent))
        })();
        match res {
            Ok(started) => started,
            Err(_) => {
                clear_if_exception(env);
                false
            }
        }
    }

    fn open_whatsapp_on_env(env: &mut jni::Env<'_>, activity: &JObject<'_>) -> bool {
        // 1. PackageManager.getLaunchIntentForPackage for WhatsApp and WhatsApp Business
        let pm_res = (|| -> jni::errors::Result<bool> {
            let pm = env
                .call_method(
                    activity,
                    jni_str!("getPackageManager"),
                    jni_sig!("()Landroid/content/pm/PackageManager;"),
                    &[],
                )?
                .l()?;
            if pm.is_null() {
                return Ok(false);
            }
            for pkg in ["com.whatsapp", "com.whatsapp.w4b"] {
                let j_pkg = env.new_string(pkg)?;
                let intent = env
                    .call_method(
                        &pm,
                        jni_str!("getLaunchIntentForPackage"),
                        jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;"),
                        &[JValue::Object(&j_pkg)],
                    )?
                    .l()?;
                if !intent.is_null() && try_start_activity(env, activity, &intent) {
                    return Ok(true);
                }
            }
            Ok(false)
        })();
        match pm_res {
            Ok(true) => return true,
            Err(_) => clear_if_exception(env),
            Ok(false) => {}
        }

        // 2. Explicit MAIN/LAUNCHER Intent with setPackage
        for pkg in ["com.whatsapp", "com.whatsapp.w4b"] {
            let res = (|| -> jni::errors::Result<bool> {
                let intent_cls = env.find_class(jni_str!("android/content/Intent"))?;
                let action_main = env.new_string("android.intent.action.MAIN")?;
                let cat_launcher = env.new_string("android.intent.category.LAUNCHER")?;
                let j_pkg = env.new_string(pkg)?;
                let intent = env.new_object(
                    &intent_cls,
                    jni_sig!("(Ljava/lang/String;)V"),
                    &[JValue::Object(&action_main)],
                )?;
                let _ = env.call_method(
                    &intent,
                    jni_str!("addCategory"),
                    jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;"),
                    &[JValue::Object(&cat_launcher)],
                )?;
                let _ = env.call_method(
                    &intent,
                    jni_str!("setPackage"),
                    jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;"),
                    &[JValue::Object(&j_pkg)],
                )?;
                Ok(try_start_activity(env, activity, &intent))
            })();
            match res {
                Ok(true) => return true,
                Err(_) => clear_if_exception(env),
                Ok(false) => {}
            }
        }

        // 3. Deep link scheme (also resolves Dual Messenger / cloned WhatsApp) then wa.me web link
        open_url_on_env(env, activity, "whatsapp://app")
            || open_url_on_env(env, activity, "https://wa.me/")
    }

    fn build_keepalive_service_intent<'local>(
        env: &mut jni::Env<'local>,
        activity: &JObject<'_>,
    ) -> jni::errors::Result<JObject<'local>> {
        let intent_cls = env.find_class(jni_str!("android/content/Intent"))?;
        let intent = env.new_object(&intent_cls, jni_sig!("()V"), &[])?;
        let svc_name = env.new_string("org.obsidianchat.app.PairingKeepAliveService")?;
        let _ = env.call_method(
            &intent,
            jni_str!("setClassName"),
            jni_sig!("(Landroid/content/Context;Ljava/lang/String;)Landroid/content/Intent;"),
            &[JValue::Object(activity), JValue::Object(&svc_name)],
        )?;
        Ok(intent)
    }

    fn start_pairing_keepalive_on_env(env: &mut jni::Env<'_>, activity: &JObject<'_>) -> bool {
        let res = (|| -> jni::errors::Result<()> {
            let intent = build_keepalive_service_intent(env, activity)?;
            if AndroidApp::sdk_version() >= 26 {
                let _ = env.call_method(
                    activity,
                    jni_str!("startForegroundService"),
                    jni_sig!("(Landroid/content/Intent;)Landroid/content/ComponentName;"),
                    &[JValue::Object(&intent)],
                )?;
            } else {
                let _ = env.call_method(
                    activity,
                    jni_str!("startService"),
                    jni_sig!("(Landroid/content/Intent;)Landroid/content/ComponentName;"),
                    &[JValue::Object(&intent)],
                )?;
            }
            Ok(())
        })();
        if res.is_err() {
            clear_if_exception(env);
            false
        } else {
            true
        }
    }

    fn stop_pairing_keepalive_on_env(env: &mut jni::Env<'_>, activity: &JObject<'_>) {
        let res = (|| -> jni::errors::Result<()> {
            let intent = build_keepalive_service_intent(env, activity)?;
            let _ = env.call_method(
                activity,
                jni_str!("stopService"),
                jni_sig!("(Landroid/content/Intent;)Z"),
                &[JValue::Object(&intent)],
            )?;
            Ok(())
        })();
        if res.is_err() {
            clear_if_exception(env);
        }
    }

    /// Starts both the native partial wake lock and the foreground keep-alive service
    /// so Android 12–15 does not freeze the background socket while switching to WhatsApp.
    pub fn start_pairing_keepalive() {
        acquire_pairing_wake_lock();
        let _ = run_on_activity_main_thread(|env, activity| {
            let _ = start_pairing_keepalive_on_env(env, activity);
        });
    }

    /// Stops the foreground keep-alive service and releases the pairing wake lock.
    pub fn stop_pairing_keepalive() {
        release_pairing_wake_lock();
        let _ = run_on_activity_main_thread(|env, activity| {
            stop_pairing_keepalive_on_env(env, activity);
        });
    }

    /// Copies `text` directly into the Android system clipboard using the Java main thread.
    pub fn copy_to_clipboard(text: &str) -> bool {
        let text = text.to_owned();
        run_on_activity_main_thread(move |env, activity| {
            let _ = copy_to_clipboard_on_env(env, activity, &text);
        })
    }

    /// Starts the keep-alive foreground service, copies `code` while focused, then opens WhatsApp.
    pub fn copy_and_open_whatsapp(code: &str) -> bool {
        acquire_pairing_wake_lock();
        let code = code.to_owned();
        run_on_activity_main_thread(move |env, activity| {
            let _ = start_pairing_keepalive_on_env(env, activity);
            let _ = copy_to_clipboard_on_env(env, activity, &code);
            let _ = open_whatsapp_on_env(env, activity);
        })
    }

    /// Launches the local WhatsApp / WhatsApp Business app directly on the Java main thread.
    pub fn open_whatsapp_directly() -> bool {
        acquire_pairing_wake_lock();
        run_on_activity_main_thread(|env, activity| {
            let _ = start_pairing_keepalive_on_env(env, activity);
            let _ = open_whatsapp_on_env(env, activity);
        })
    }

    /// Launches `url` in the appropriate Android app or system browser via `Intent.ACTION_VIEW`.
    pub fn open_url(url: &str) -> bool {
        let url = url.to_owned();
        run_on_activity_main_thread(move |env, activity| {
            let _ = open_url_on_env(env, activity, &url);
        })
    }

    // ---------- Built-in Native Android WebView Engine ----------

    fn load_app_class<'local>(
        env: &mut jni::Env<'local>,
        activity: &JObject<'_>,
        slot: &OnceLock<Mutex<Option<Global<JClass<'static>>>>>,
        class_name: &str,
    ) -> jni::errors::Result<Option<JClass<'local>>> {
        let lock = slot.get_or_init(|| Mutex::new(None));
        {
            let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(global_cls) = guard.as_ref() {
                let cls_ref: &JClass<'_> = global_cls.as_ref();
                return Ok(Some(env.new_local_ref(cls_ref)?));
            }
        }
        let loader = env
            .call_method(
                activity,
                jni_str!("getClassLoader"),
                jni_sig!("()Ljava/lang/ClassLoader;"),
                &[],
            )?
            .l()?;
        if loader.is_null() {
            return Ok(None);
        }
        let j_name = env.new_string(class_name)?;
        let cls_obj = env
            .call_method(
                &loader,
                jni_str!("loadClass"),
                jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"),
                &[JValue::Object(&j_name)],
            )?
            .l()?;
        if cls_obj.is_null() {
            return Ok(None);
        }
        let loaded_cls = env.cast_local::<JClass>(cls_obj)?;
        let global_cls = env.new_global_ref(&loaded_cls)?;
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = Some(global_cls);
        Ok(Some(loaded_cls))
    }

    fn webview_active_set() -> &'static Mutex<std::collections::HashSet<u64>> {
        WEBVIEW_ACTIVE.get_or_init(|| Mutex::new(std::collections::HashSet::new()))
    }

    fn webview_last_state() -> &'static Mutex<Option<(u64, u64, i32, i32, i32, i32)>> {
        WEBVIEW_LAST_STATE.get_or_init(|| Mutex::new(None))
    }

    fn fnv1a_url_hash(url: &str) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325_u64;
        for &b in url.as_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h
    }

    pub fn android_webview_is_running(account_id: u64) -> bool {
        webview_active_set()
            .lock()
            .map(|s| s.contains(&account_id))
            .unwrap_or(false)
    }

    pub fn android_webview_sync(desired: Option<(u64, String, i32, i32, i32, i32)>) {
        if ANDROID_APP.get().is_none() {
            return;
        }
        let next_key = desired
            .as_ref()
            .map(|(id, url, x, y, w, h)| (*id, fnv1a_url_hash(url), *x, *y, *w, *h));
        {
            let mut last = webview_last_state()
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if *last == next_key {
                return;
            }
            *last = next_key;
        }
        if let Some((id, _, _, _, _, _)) = &desired {
            WEBVIEW_VISIBLE.store(true, Ordering::Relaxed);
            webview_active_set()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(*id);
        } else {
            WEBVIEW_VISIBLE.store(false, Ordering::Relaxed);
        }

        run_on_activity_main_thread(move |env, activity| {
            let res = (|| -> jni::errors::Result<()> {
                let Some(cls) = load_app_class(
                    env,
                    activity,
                    &WEBVIEW_HOST_CLS,
                    "org.obsidianchat.app.OnyxWebViewHost",
                )?
                else {
                    return Ok(());
                };
                if let Some((account_id, url, x, y, w, h)) = desired {
                    clear_ime_view_focus_on_env(env);
                    let j_url = env.new_string(&url)?;
                    let _ = env.call_static_method(
                        &cls,
                        jni_str!("sync"),
                        jni_sig!("(Landroid/app/Activity;JLjava/lang/String;IIII)V"),
                        &[
                            JValue::Object(activity),
                            JValue::Long(account_id as i64),
                            JValue::Object(&j_url),
                            JValue::Int(x),
                            JValue::Int(y),
                            JValue::Int(w),
                            JValue::Int(h),
                        ],
                    )?;
                } else {
                    let _ = env.call_static_method(
                        &cls,
                        jni_str!("hideAll"),
                        jni_sig!("(Landroid/app/Activity;)V"),
                        &[JValue::Object(activity)],
                    )?;
                }
                Ok(())
            })();
            if res.is_err() {
                clear_if_exception(env);
            }
        });
    }

    pub fn android_webview_nav(account_id: u64, action: AndroidWebNav) {
        if ANDROID_APP.get().is_none() {
            return;
        }
        if matches!(action, AndroidWebNav::Close) {
            webview_active_set()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&account_id);
            *webview_last_state()
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
        }
        let (code, url_str) = match action {
            AndroidWebNav::Back => (0i32, String::new()),
            AndroidWebNav::Forward => (1i32, String::new()),
            AndroidWebNav::Reload => (2i32, String::new()),
            AndroidWebNav::LoadUrl(url) => (3i32, url),
            AndroidWebNav::Close => (4i32, String::new()),
        };
        run_on_activity_main_thread(move |env, activity| {
            let res = (|| -> jni::errors::Result<()> {
                let Some(cls) = load_app_class(
                    env,
                    activity,
                    &WEBVIEW_HOST_CLS,
                    "org.obsidianchat.app.OnyxWebViewHost",
                )?
                else {
                    return Ok(());
                };
                let j_url = env.new_string(&url_str)?;
                let _ = env.call_static_method(
                    &cls,
                    jni_str!("navigate"),
                    jni_sig!("(Landroid/app/Activity;JILjava/lang/String;)V"),
                    &[
                        JValue::Object(activity),
                        JValue::Long(account_id as i64),
                        JValue::Int(code),
                        JValue::Object(&j_url),
                    ],
                )?;
                Ok(())
            })();
            if res.is_err() {
                clear_if_exception(env);
            }
        });
    }

    pub fn android_webview_close_all() {
        if ANDROID_APP.get().is_none() {
            return;
        }
        WEBVIEW_VISIBLE.store(false, Ordering::Relaxed);
        webview_active_set()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        *webview_last_state()
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
        run_on_activity_main_thread(|env, activity| {
            let res = (|| -> jni::errors::Result<()> {
                let Some(cls) = load_app_class(
                    env,
                    activity,
                    &WEBVIEW_HOST_CLS,
                    "org.obsidianchat.app.OnyxWebViewHost",
                )?
                else {
                    return Ok(());
                };
                let _ = env.call_static_method(
                    &cls,
                    jni_str!("closeAll"),
                    jni_sig!("(Landroid/app/Activity;)V"),
                    &[JValue::Object(activity)],
                )?;
                Ok(())
            })();
            if res.is_err() {
                clear_if_exception(env);
            }
        });
    }

    // ---------- Native Android Audio Playback, Mic Recording & Push Notifications ----------

    fn release_media_player_locked(
        env: &mut jni::Env<'_>,
        guard: &mut Option<Global<JObject<'static>>>,
    ) {
        if let Some(mp) = guard.take() {
            let _ = env.call_method(mp.as_ref(), jni_str!("stop"), jni_sig!("()V"), &[]);
            clear_if_exception(env);
            let _ = env.call_method(mp.as_ref(), jni_str!("release"), jni_sig!("()V"), &[]);
            clear_if_exception(env);
        }
    }

    pub fn android_audio_play(path: &str, start_secs: f32, speed: f32) -> bool {
        let Some(app) = ANDROID_APP.get() else {
            return false;
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        if vm_ptr.is_null() {
            return false;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let slot = ANDROID_MEDIA_PLAYER.get_or_init(|| Mutex::new(None));
        let mut played = false;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
            release_media_player_locked(env, &mut guard);
            let res = (|| -> jni::errors::Result<()> {
                let mp =
                    env.new_object(jni_str!("android/media/MediaPlayer"), jni_sig!("()V"), &[])?;
                let setup = (|| -> jni::errors::Result<()> {
                    let j_path = env.new_string(path)?;
                    env.call_method(
                        &mp,
                        jni_str!("setDataSource"),
                        jni_sig!("(Ljava/lang/String;)V"),
                        &[JValue::Object(&j_path)],
                    )?;
                    env.call_method(&mp, jni_str!("prepare"), jni_sig!("()V"), &[])?;
                    if start_secs > 0.05 {
                        let ms = (start_secs * 1000.0).round() as i32;
                        let _ = env.call_method(
                            &mp,
                            jni_str!("seekTo"),
                            jni_sig!("(I)V"),
                            &[JValue::Int(ms)],
                        );
                        clear_if_exception(env);
                    }
                    if AndroidApp::sdk_version() >= 23 && (speed - 1.0).abs() > 0.01 {
                        if let Ok(params_val) = env.call_method(
                            &mp,
                            jni_str!("getPlaybackParams"),
                            jni_sig!("()Landroid/media/PlaybackParams;"),
                            &[],
                        ) {
                            if let Ok(params) = params_val.l() {
                                if !params.is_null() {
                                    let _ = env.call_method(
                                        &params,
                                        jni_str!("setSpeed"),
                                        jni_sig!("(F)Landroid/media/PlaybackParams;"),
                                        &[JValue::Float(speed.clamp(0.5, 2.5))],
                                    );
                                    let _ = env.call_method(
                                        &mp,
                                        jni_str!("setPlaybackParams"),
                                        jni_sig!("(Landroid/media/PlaybackParams;)V"),
                                        &[JValue::Object(&params)],
                                    );
                                }
                            }
                        }
                        clear_if_exception(env);
                    }
                    env.call_method(&mp, jni_str!("start"), jni_sig!("()V"), &[])?;
                    Ok(())
                })();
                if let Err(e) = setup {
                    clear_if_exception(env);
                    let _ = env.call_method(&mp, jni_str!("release"), jni_sig!("()V"), &[]);
                    clear_if_exception(env);
                    return Err(e);
                }
                *guard = env.new_global_ref(&mp).ok();
                played = true;
                Ok(())
            })();
            if res.is_err() {
                clear_if_exception(env);
            }
            Ok(())
        });
        played
    }

    pub fn android_audio_is_playing() -> bool {
        let Some(app) = ANDROID_APP.get() else {
            return false;
        };
        let Some(slot) = ANDROID_MEDIA_PLAYER.get() else {
            return false;
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        if vm_ptr.is_null() {
            return false;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let mut playing = false;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let guard = slot.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(mp) = guard.as_ref() {
                if let Ok(v) =
                    env.call_method(mp.as_ref(), jni_str!("isPlaying"), jni_sig!("()Z"), &[])
                {
                    if let Ok(b) = v.z() {
                        playing = b;
                    }
                }
                clear_if_exception(env);
            }
            Ok(())
        });
        playing
    }

    pub fn android_audio_stop() {
        let Some(app) = ANDROID_APP.get() else {
            return;
        };
        let Some(slot) = ANDROID_MEDIA_PLAYER.get() else {
            return;
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        if vm_ptr.is_null() {
            return;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
            release_media_player_locked(env, &mut guard);
            Ok(())
        });
    }

    fn release_media_recorder_locked(
        env: &mut jni::Env<'_>,
        guard: &mut Option<Global<JObject<'static>>>,
        try_stop: bool,
    ) -> bool {
        let Some(mr) = guard.take() else {
            return false;
        };
        let mut stopped_ok = true;
        if try_stop {
            if env
                .call_method(mr.as_ref(), jni_str!("stop"), jni_sig!("()V"), &[])
                .is_err()
            {
                clear_if_exception(env);
                stopped_ok = false;
            }
        }
        let _ = env.call_method(mr.as_ref(), jni_str!("reset"), jni_sig!("()V"), &[]);
        clear_if_exception(env);
        let _ = env.call_method(mr.as_ref(), jni_str!("release"), jni_sig!("()V"), &[]);
        clear_if_exception(env);
        stopped_ok
    }

    pub fn android_record_start(out_path: &str) -> Result<(), String> {
        let Some(app) = ANDROID_APP.get() else {
            return Err("Android runtime not initialized.".to_owned());
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
        if vm_ptr.is_null() || act_ptr.is_null() {
            return Err("Android Activity unavailable.".to_owned());
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let mut has_perm = true;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { JObject::from_raw(env, act_ptr) };
            if AndroidApp::sdk_version() >= 23 {
                if let Ok(perm) = env.new_string("android.permission.RECORD_AUDIO") {
                    if let Ok(v) = env.call_method(
                        &activity,
                        jni_str!("checkSelfPermission"),
                        jni_sig!("(Ljava/lang/String;)I"),
                        &[JValue::Object(&perm)],
                    ) {
                        if let Ok(code) = v.i() {
                            has_perm = code == 0;
                        }
                    }
                }
                clear_if_exception(env);
            }
            std::mem::forget(activity);
            Ok(())
        });

        if !has_perm {
            let _ = run_on_activity_main_thread(|env, activity| {
                if AndroidApp::sdk_version() >= 23 {
                    if let (Ok(str_cls), Ok(perm)) = (
                        env.find_class(jni_str!("java/lang/String")),
                        env.new_string("android.permission.RECORD_AUDIO"),
                    ) {
                        if let Ok(arr) = env.new_object_array(1, &str_cls, &perm) {
                            let _ = env.call_method(
                                activity,
                                jni_str!("requestPermissions"),
                                jni_sig!("([Ljava/lang/String;I)V"),
                                &[JValue::Object(&arr), JValue::Int(2001)],
                            );
                        }
                    }
                    clear_if_exception(env);
                }
            });
            return Err(
                "Allow microphone permission in the prompt, then tap mic again.".to_owned(),
            );
        }

        let slot = ANDROID_MEDIA_RECORDER.get_or_init(|| Mutex::new(None));
        let mut start_err: Option<String> = None;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
            let _ = release_media_recorder_locked(env, &mut guard, false);
            let res = (|| -> jni::errors::Result<()> {
                let mr = env.new_object(
                    jni_str!("android/media/MediaRecorder"),
                    jni_sig!("()V"),
                    &[],
                )?;
                let setup = (|| -> jni::errors::Result<()> {
                    env.call_method(
                        &mr,
                        jni_str!("setAudioSource"),
                        jni_sig!("(I)V"),
                        &[JValue::Int(1)], // MIC
                    )?;
                    env.call_method(
                        &mr,
                        jni_str!("setOutputFormat"),
                        jni_sig!("(I)V"),
                        &[JValue::Int(2)], // MPEG_4
                    )?;
                    env.call_method(
                        &mr,
                        jni_str!("setAudioEncoder"),
                        jni_sig!("(I)V"),
                        &[JValue::Int(3)], // AAC
                    )?;
                    let _ = env.call_method(
                        &mr,
                        jni_str!("setAudioSamplingRate"),
                        jni_sig!("(I)V"),
                        &[JValue::Int(16000)],
                    );
                    let _ = env.call_method(
                        &mr,
                        jni_str!("setAudioEncodingBitRate"),
                        jni_sig!("(I)V"),
                        &[JValue::Int(32000)],
                    );
                    let j_out = env.new_string(out_path)?;
                    env.call_method(
                        &mr,
                        jni_str!("setOutputFile"),
                        jni_sig!("(Ljava/lang/String;)V"),
                        &[JValue::Object(&j_out)],
                    )?;
                    env.call_method(&mr, jni_str!("prepare"), jni_sig!("()V"), &[])?;
                    env.call_method(&mr, jni_str!("start"), jni_sig!("()V"), &[])?;
                    Ok(())
                })();
                if let Err(e) = setup {
                    clear_if_exception(env);
                    let _ = env.call_method(&mr, jni_str!("reset"), jni_sig!("()V"), &[]);
                    clear_if_exception(env);
                    let _ = env.call_method(&mr, jni_str!("release"), jni_sig!("()V"), &[]);
                    clear_if_exception(env);
                    return Err(e);
                }
                *guard = env.new_global_ref(&mr).ok();
                Ok(())
            })();
            if let Err(e) = res {
                clear_if_exception(env);
                start_err = Some(format!("Android microphone error: {e}"));
            }
            Ok(())
        });

        if let Some(err) = start_err {
            Err(err)
        } else {
            Ok(())
        }
    }

    pub fn android_record_stop() -> bool {
        let Some(app) = ANDROID_APP.get() else {
            return false;
        };
        let Some(slot) = ANDROID_MEDIA_RECORDER.get() else {
            return false;
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        if vm_ptr.is_null() {
            return false;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let mut ok = false;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
            ok = release_media_recorder_locked(env, &mut guard, true);
            Ok(())
        });
        ok
    }

    pub fn android_record_cancel() {
        let Some(app) = ANDROID_APP.get() else {
            return;
        };
        let Some(slot) = ANDROID_MEDIA_RECORDER.get() else {
            return;
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        if vm_ptr.is_null() {
            return;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
            let _ = release_media_recorder_locked(env, &mut guard, false);
            Ok(())
        });
    }

    pub fn android_notify_message(title: &str, body: &str) {
        let title = title.to_owned();
        let body = body.to_owned();
        let _ = run_on_activity_main_thread(move |env, activity| {
            let _ = (|| -> jni::errors::Result<()> {
                let svc = env.new_string("notification")?;
                let nm = env
                    .call_method(
                        activity,
                        jni_str!("getSystemService"),
                        jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
                        &[JValue::Object(&svc)],
                    )?
                    .l()?;
                if nm.is_null() {
                    return Ok(());
                }
                let channel_id = env.new_string("obsidian_messages")?;
                if AndroidApp::sdk_version() >= 26 {
                    let existing = env
                        .call_method(
                            &nm,
                            jni_str!("getNotificationChannel"),
                            jni_sig!("(Ljava/lang/String;)Landroid/app/NotificationChannel;"),
                            &[JValue::Object(&channel_id)],
                        )?
                        .l()?;
                    if existing.is_null() {
                        let ch_name = env.new_string("Messages")?;
                        let ch = env.new_object(
                            jni_str!("android/app/NotificationChannel"),
                            jni_sig!("(Ljava/lang/String;Ljava/lang/CharSequence;I)V"),
                            &[
                                JValue::Object(&channel_id),
                                JValue::Object(&ch_name),
                                JValue::Int(3), // IMPORTANCE_DEFAULT
                            ],
                        )?;
                        let _ = env.call_method(
                            &nm,
                            jni_str!("createNotificationChannel"),
                            jni_sig!("(Landroid/app/NotificationChannel;)V"),
                            &[JValue::Object(&ch)],
                        );
                    }
                }
                let builder = if AndroidApp::sdk_version() >= 26 {
                    env.new_object(
                        jni_str!("android/app/Notification$Builder"),
                        jni_sig!("(Landroid/content/Context;Ljava/lang/String;)V"),
                        &[JValue::Object(activity), JValue::Object(&channel_id)],
                    )?
                } else {
                    env.new_object(
                        jni_str!("android/app/Notification$Builder"),
                        jni_sig!("(Landroid/content/Context;)V"),
                        &[JValue::Object(activity)],
                    )?
                };
                // android.R.drawable.stat_notify_chat = 17301623
                let _ = env.call_method(
                    &builder,
                    jni_str!("setSmallIcon"),
                    jni_sig!("(I)Landroid/app/Notification$Builder;"),
                    &[JValue::Int(17301623)],
                );
                let j_title = env.new_string(&title)?;
                let j_body = env.new_string(&body)?;
                let _ = env.call_method(
                    &builder,
                    jni_str!("setContentTitle"),
                    jni_sig!("(Ljava/lang/CharSequence;)Landroid/app/Notification$Builder;"),
                    &[JValue::Object(&j_title)],
                );
                let _ = env.call_method(
                    &builder,
                    jni_str!("setContentText"),
                    jni_sig!("(Ljava/lang/CharSequence;)Landroid/app/Notification$Builder;"),
                    &[JValue::Object(&j_body)],
                );
                let _ = env.call_method(
                    &builder,
                    jni_str!("setAutoCancel"),
                    jni_sig!("(Z)Landroid/app/Notification$Builder;"),
                    &[JValue::Bool(true)],
                );
                if let Ok(pm) = env
                    .call_method(
                        activity,
                        jni_str!("getPackageManager"),
                        jni_sig!("()Landroid/content/pm/PackageManager;"),
                        &[],
                    )
                    .and_then(|v| v.l())
                {
                    if !pm.is_null() {
                        if let Ok(pkg) = env
                            .call_method(
                                activity,
                                jni_str!("getPackageName"),
                                jni_sig!("()Ljava/lang/String;"),
                                &[],
                            )
                            .and_then(|v| v.l())
                        {
                            if let Ok(launch) = env
                                .call_method(
                                    &pm,
                                    jni_str!("getLaunchIntentForPackage"),
                                    jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;"),
                                    &[JValue::Object(&pkg)],
                                )
                                .and_then(|v| v.l())
                            {
                                if !launch.is_null() {
                                    let flags = if AndroidApp::sdk_version() >= 23 {
                                        0x0400_0000 | 0x0800_0000
                                    } else {
                                        0x0800_0000
                                    };
                                    let pi_cls =
                                        env.find_class(jni_str!("android/app/PendingIntent"))?;
                                    if let Ok(pi) = env
                                        .call_static_method(
                                            &pi_cls,
                                            jni_str!("getActivity"),
                                            jni_sig!("(Landroid/content/Context;ILandroid/content/Intent;I)Landroid/app/PendingIntent;"),
                                            &[
                                                JValue::Object(activity),
                                                JValue::Int(0),
                                                JValue::Object(&launch),
                                                JValue::Int(flags),
                                            ],
                                        )
                                        .and_then(|v| v.l())
                                    {
                                        let _ = env.call_method(
                                            &builder,
                                            jni_str!("setContentIntent"),
                                            jni_sig!("(Landroid/app/PendingIntent;)Landroid/app/Notification$Builder;"),
                                            &[JValue::Object(&pi)],
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
                let notif = env
                    .call_method(
                        &builder,
                        jni_str!("build"),
                        jni_sig!("()Landroid/app/Notification;"),
                        &[],
                    )?
                    .l()?;
                let nid = NOTIF_SEQ.fetch_add(1, Ordering::Relaxed) as i32;
                let _ = env.call_method(
                    &nm,
                    jni_str!("notify"),
                    jni_sig!("(ILandroid/app/Notification;)V"),
                    &[JValue::Int(nid), JValue::Object(&notif)],
                );
                Ok(())
            })();
            clear_if_exception(env);
        });
    }

    pub fn render_emoji_rgba(cluster: &str, size_px: u32) -> Option<egui::ColorImage> {
        let app = ANDROID_APP.get()?;
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
        if vm_ptr.is_null() || act_ptr.is_null() {
            return None;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let mut decoded: Option<egui::ColorImage> = None;
        let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { JObject::from_raw(env, act_ptr) };
            let res = (|| -> jni::errors::Result<Option<egui::ColorImage>> {
                let Some(cls) = load_app_class(
                    env,
                    &activity,
                    &EMOJI_RENDERER_CLS,
                    "org.obsidianchat.app.OnyxEmojiRenderer",
                )?
                else {
                    return Ok(None);
                };
                let j_cluster = env.new_string(cluster)?;
                let arr_obj = env
                    .call_static_method(
                        &cls,
                        jni_str!("renderEmojiRgba"),
                        jni_sig!("(Ljava/lang/String;I)[B"),
                        &[JValue::Object(&j_cluster), JValue::Int(size_px as i32)],
                    )?
                    .l()?;
                if arr_obj.is_null() {
                    return Ok(None);
                }
                let arr = env.cast_local::<JByteArray>(arr_obj)?;
                let bytes = env.convert_byte_array(&arr)?;
                Ok(parse_rgba_blob(&bytes))
            })();
            match res {
                Ok(img) => decoded = img,
                Err(_) => clear_if_exception(env),
            }
            std::mem::forget(activity);
            Ok(())
        });
        decoded
    }
}

#[cfg(not(target_os = "android"))]
mod imp {
    use super::AndroidWebNav;

    pub fn register_egui_ctx(_ctx: egui::Context) {}
    pub fn install_android_system_fonts(_ctx: &egui::Context) {}
    pub fn drain_ime_events(_raw_input: &mut egui::RawInput) {}
    pub fn sync_soft_keyboard(_wants_keyboard: bool) {}
    pub fn sync_soft_keyboard_focus(_wants_keyboard: bool, _focused_id: Option<u64>) {}
    pub fn sync_ime_text(_text: &str, _cursor_utf16: usize) {}
    pub fn ensure_keyboard_visible() {}
    pub fn render_emoji_rgba(_cluster: &str, _size_px: u32) -> Option<egui::ColorImage> {
        None
    }
    pub fn safe_insets_dp(_pixels_per_point: f32) -> (f32, f32) {
        (0.0, 0.0)
    }
    pub fn copy_to_clipboard(_text: &str) -> bool {
        false
    }
    pub fn copy_and_open_whatsapp(_code: &str) -> bool {
        false
    }
    pub fn open_url(_url: &str) -> bool {
        false
    }
    pub fn open_whatsapp_directly() -> bool {
        false
    }
    pub fn acquire_pairing_wake_lock() {}
    pub fn release_pairing_wake_lock() {}
    pub fn start_pairing_keepalive() {}
    pub fn stop_pairing_keepalive() {}
    pub fn android_audio_play(_path: &str, _start_secs: f32, _speed: f32) -> bool {
        false
    }
    pub fn android_audio_is_playing() -> bool {
        false
    }

    pub fn android_audio_stop() {}
    pub fn android_record_start(_out_path: &str) -> Result<(), String> {
        Err("Not running on Android.".to_owned())
    }
    pub fn android_record_stop() -> bool {
        false
    }
    pub fn android_record_cancel() {}
    pub fn android_notify_message(_title: &str, _body: &str) {}
    pub fn android_webview_is_running(_account_id: u64) -> bool {
        false
    }
    pub fn android_webview_sync(_desired: Option<(u64, String, i32, i32, i32, i32)>) {}
    pub fn android_webview_nav(_account_id: u64, _action: AndroidWebNav) {}
    pub fn android_webview_close_all() {}
}

#[cfg(target_os = "android")]
pub use imp::init;
pub use imp::{
    acquire_pairing_wake_lock, android_audio_is_playing, android_audio_play, android_audio_stop,
    android_notify_message, android_record_cancel, android_record_start, android_record_stop,
    android_webview_close_all, android_webview_is_running, android_webview_nav,
    android_webview_sync, copy_and_open_whatsapp, copy_to_clipboard, drain_ime_events,
    ensure_keyboard_visible, install_android_system_fonts, open_url, open_whatsapp_directly,
    register_egui_ctx, release_pairing_wake_lock, render_emoji_rgba, safe_insets_dp,
    start_pairing_keepalive, stop_pairing_keepalive, sync_ime_text, sync_soft_keyboard,
    sync_soft_keyboard_focus,
};

#[cfg(test)]
mod tests {
    use super::{decode_ime_event, parse_rgba_blob};

    #[test]
    fn parses_android_emoji_rgba_blob() {
        let mut blob = Vec::new();
        blob.extend_from_slice(&2u32.to_be_bytes());
        blob.extend_from_slice(&1u32.to_be_bytes());
        blob.extend_from_slice(&[255, 128, 0, 255, 10, 20, 30, 200]);

        let img = parse_rgba_blob(&blob).expect("valid RGBA blob should decode");
        assert_eq!(img.size, [2, 1]);
        assert_eq!(
            img.pixels[0],
            egui::Color32::from_rgba_unmultiplied(255, 128, 0, 255)
        );
        assert_eq!(
            img.pixels[1],
            egui::Color32::from_rgba_unmultiplied(10, 20, 30, 200)
        );

        assert!(parse_rgba_blob(&[0, 0, 0, 1]).is_none());
        assert!(parse_rgba_blob(&[0, 0, 0, 0, 0, 0, 0, 1]).is_none());
        assert!(parse_rgba_blob(&blob[..blob.len() - 1]).is_none());
    }

    #[test]
    fn decodes_turkish_and_multilingual_ime_events() {
        let turkish = "çğıİöşüÇĞIİÖŞÜ — Merhaba!";
        assert_eq!(
            decode_ime_event(1, 0, 0, "şğ".to_owned()),
            Some(egui::Event::Ime(egui::ImeEvent::Preedit {
                text: "şğ".to_owned(),
                active_range_chars: None,
            }))
        );
        assert_eq!(
            decode_ime_event(2, 0, 0, turkish.to_owned()),
            Some(egui::Event::Ime(egui::ImeEvent::Commit(turkish.to_owned())))
        );
        assert_eq!(
            decode_ime_event(3, 2, 1, String::new()),
            Some(egui::Event::Ime(egui::ImeEvent::DeleteSurrounding {
                before_chars: 2,
                after_chars: 1,
            }))
        );
        assert_eq!(decode_ime_event(3, 0, 0, String::new()), None);
        assert_eq!(
            decode_ime_event(4, 1, 0, String::new()),
            Some(egui::Event::Key {
                key: egui::Key::Backspace,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            })
        );
        assert_eq!(
            decode_ime_event(4, 3, 0, String::new()),
            Some(egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            })
        );
    }
}
