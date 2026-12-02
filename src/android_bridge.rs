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

#[cfg(target_os = "android")]
mod imp {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    use jni::objects::{Global, JObject, JValue};
    use jni::{JavaVM, jni_sig, jni_str};
    use winit::platform::android::activity::AndroidApp;

    use super::AndroidWebNav;

    static ANDROID_APP: OnceLock<AndroidApp> = OnceLock::new();
    static KEYBOARD_SHOWN: AtomicBool = AtomicBool::new(false);
    static WEBVIEW_VISIBLE: AtomicBool = AtomicBool::new(false);
    static INSETS_CACHE: OnceLock<Mutex<(Instant, (f32, f32))>> = OnceLock::new();
    static PAIRING_WAKELOCK: OnceLock<Mutex<Option<Global<JObject<'static>>>>> = OnceLock::new();
    static WEBVIEWS: OnceLock<Mutex<HashMap<u64, Global<JObject<'static>>>>> = OnceLock::new();
    static WEBVIEW_ACTIVE: OnceLock<Mutex<std::collections::HashSet<u64>>> = OnceLock::new();
    static WEBVIEW_LAST_STATE: OnceLock<Mutex<Option<(u64, i32, i32, i32, i32)>>> = OnceLock::new();
    static ANDROID_MEDIA_PLAYER: OnceLock<Mutex<Option<Global<JObject<'static>>>>> =
        OnceLock::new();
    static ANDROID_MEDIA_RECORDER: OnceLock<Mutex<Option<Global<JObject<'static>>>>> =
        OnceLock::new();
    static NOTIF_SEQ: AtomicU32 = AtomicU32::new(2000);

    pub fn init(app: AndroidApp) {
        let _ = ANDROID_APP.set(app.clone());
        configure_system_bars(&app);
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
        let Some(app) = ANDROID_APP.get() else {
            return;
        };
        // When an embedded Android WebView is visible, let Android's WebView manage the IME
        // so tapping text fields inside Microsoft Teams / Slack never gets closed by egui.
        if WEBVIEW_VISIBLE.load(Ordering::Relaxed) && !wants_keyboard {
            KEYBOARD_SHOWN.store(false, Ordering::Relaxed);
            return;
        }
        let was_shown = KEYBOARD_SHOWN.load(Ordering::Relaxed);
        if wants_keyboard && !was_shown {
            KEYBOARD_SHOWN.store(true, Ordering::Relaxed);
            app.show_soft_input(true);
        } else if !wants_keyboard && was_shown {
            KEYBOARD_SHOWN.store(false, Ordering::Relaxed);
            app.hide_soft_input(false);
        }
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
                    let type_cls = env.find_class(jni_str!("android/view/WindowInsets$Type"))?;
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
                    let insets = env
                        .call_method(
                            &root_insets,
                            jni_str!("getInsets"),
                            jni_sig!("(I)Landroid/graphics/Insets;"),
                            &[JValue::Int(sb | nb | dc | ime)],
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

    /// Returns `(top_dp, bottom_dp)` safe-area padding so the Android status bar,
    /// camera cutout, and 3-button / gesture navigation bar never cover the app UI.
    pub fn safe_insets_dp(pixels_per_point: f32) -> (f32, f32) {
        let ppp = pixels_per_point.max(1.0);
        let Some(app) = ANDROID_APP.get() else {
            return (32.0, 48.0);
        };
        let cache = INSETS_CACHE.get_or_init(|| {
            Mutex::new((
                Instant::now()
                    .checked_sub(Duration::from_secs(5))
                    .unwrap_or_else(Instant::now),
                (32.0, 48.0),
            ))
        });
        if let Ok(guard) = cache.lock() {
            if guard.0.elapsed() < Duration::from_millis(150) {
                return guard.1;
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
            *guard = (Instant::now(), computed);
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

    fn webviews_map() -> &'static Mutex<HashMap<u64, Global<JObject<'static>>>> {
        WEBVIEWS.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn webview_active_set() -> &'static Mutex<std::collections::HashSet<u64>> {
        WEBVIEW_ACTIVE.get_or_init(|| Mutex::new(std::collections::HashSet::new()))
    }

    fn webview_last_state() -> &'static Mutex<Option<(u64, i32, i32, i32, i32)>> {
        WEBVIEW_LAST_STATE.get_or_init(|| Mutex::new(None))
    }

    pub fn android_webview_is_running(account_id: u64) -> bool {
        webview_active_set()
            .lock()
            .map(|s| s.contains(&account_id))
            .unwrap_or(false)
    }

    pub fn android_webview_sync(desired: Option<(u64, String, i32, i32, i32, i32)>) {
        let Some(app) = ANDROID_APP.get() else {
            return;
        };
        let next_key = desired
            .as_ref()
            .map(|(id, _, x, y, w, h)| (*id, *x, *y, *w, *h));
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
                    let mut map = webviews_map().lock().unwrap_or_else(|e| e.into_inner());
                    let target_id = desired.as_ref().map(|d| d.0);

                    // Hide all inactive WebViews
                    for (&id, wv) in map.iter() {
                        if target_id != Some(id) {
                            let _ = env.call_method(
                                wv.as_ref(),
                                jni_str!("setVisibility"),
                                jni_sig!("(I)V"),
                                &[JValue::Int(8)], // View.GONE
                            );
                        }
                    }

                    let Some((account_id, url, x, y, w, h)) = desired else {
                        if let Ok(cm_cls) = env.find_class(jni_str!("android/webkit/CookieManager")) {
                            if let Ok(cm_val) = env.call_static_method(
                                &cm_cls,
                                jni_str!("getInstance"),
                                jni_sig!("()Landroid/webkit/CookieManager;"),
                                &[],
                            ) {
                                if let Ok(cm) = cm_val.l() {
                                    if !cm.is_null() {
                                        let _ = env.call_method(&cm, jni_str!("flush"), jni_sig!("()V"), &[]);
                                    }
                                }
                            }
                        }
                        return Ok(());
                    };

                    if !map.contains_key(&account_id) {
                        let window = env
                            .call_method(
                                &activity,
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
                            return Ok(());
                        }

                        let wv = env.new_object(
                            jni_str!("android/webkit/WebView"),
                            jni_sig!("(Landroid/content/Context;)V"),
                            &[JValue::Object(&activity)],
                        )?;
                        let _ = env.call_method(
                            &wv,
                            jni_str!("setBackgroundColor"),
                            jni_sig!("(I)V"),
                            &[JValue::Int(0xFF0A_0C0F_u32 as i32)],
                        );

                        if let Ok(ws_val) = env.call_method(
                            &wv,
                            jni_str!("getSettings"),
                            jni_sig!("()Landroid/webkit/WebSettings;"),
                            &[],
                        ) {
                            if let Ok(ws) = ws_val.l() {
                                if !ws.is_null() {
                                    for (m, b) in [
                                        (jni_str!("setJavaScriptEnabled"), true),
                                        (jni_str!("setDomStorageEnabled"), true),
                                        (jni_str!("setDatabaseEnabled"), true),
                                        (jni_str!("setJavaScriptCanOpenWindowsAutomatically"), true),
                                        (jni_str!("setSupportMultipleWindows"), false),
                                        (jni_str!("setMediaPlaybackRequiresUserGesture"), false),
                                        (jni_str!("setLoadWithOverviewMode"), true),
                                        (jni_str!("setUseWideViewPort"), true),
                                    ] {
                                        let _ = env.call_method(&ws, m, jni_sig!("(Z)V"), &[JValue::Bool(b)]);
                                    }
                                    if let Ok(ua) = env.new_string(
                                        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36",
                                    ) {
                                        let _ = env.call_method(
                                            &ws,
                                            jni_str!("setUserAgentString"),
                                            jni_sig!("(Ljava/lang/String;)V"),
                                            &[JValue::Object(&ua)],
                                        );
                                    }
                                }
                            }
                        }

                        if let Ok(wvc) = env.new_object(
                            jni_str!("android/webkit/WebViewClient"),
                            jni_sig!("()V"),
                            &[],
                        ) {
                            let _ = env.call_method(
                                &wv,
                                jni_str!("setWebViewClient"),
                                jni_sig!("(Landroid/webkit/WebViewClient;)V"),
                                &[JValue::Object(&wvc)],
                            );
                        }
                        if let Ok(wcc) = env.new_object(
                            jni_str!("android/webkit/WebChromeClient"),
                            jni_sig!("()V"),
                            &[],
                        ) {
                            let _ = env.call_method(
                                &wv,
                                jni_str!("setWebChromeClient"),
                                jni_sig!("(Landroid/webkit/WebChromeClient;)V"),
                                &[JValue::Object(&wcc)],
                            );
                        }
                        if let Ok(cm_cls) = env.find_class(jni_str!("android/webkit/CookieManager")) {
                            if let Ok(cm_val) = env.call_static_method(
                                &cm_cls,
                                jni_str!("getInstance"),
                                jni_sig!("()Landroid/webkit/CookieManager;"),
                                &[],
                            ) {
                                if let Ok(cm) = cm_val.l() {
                                    if !cm.is_null() {
                                        let _ = env.call_method(
                                            &cm,
                                            jni_str!("setAcceptCookie"),
                                            jni_sig!("(Z)V"),
                                            &[JValue::Bool(true)],
                                        );
                                        let _ = env.call_method(
                                            &cm,
                                            jni_str!("setAcceptThirdPartyCookies"),
                                            jni_sig!("(Landroid/webkit/WebView;Z)V"),
                                            &[JValue::Object(&wv), JValue::Bool(true)],
                                        );
                                    }
                                }
                            }
                        }

                        let lp = env.new_object(
                            jni_str!("android/widget/FrameLayout$LayoutParams"),
                            jni_sig!("(II)V"),
                            &[JValue::Int(w.max(1)), JValue::Int(h.max(1))],
                        )?;
                        let _ = env.set_field(&lp, jni_str!("leftMargin"), jni_sig!("I"), JValue::Int(x.max(0)));
                        let _ = env.set_field(&lp, jni_str!("topMargin"), jni_sig!("I"), JValue::Int(y.max(0)));
                        let _ = env.set_field(&lp, jni_str!("gravity"), jni_sig!("I"), JValue::Int(0x33));
                        let _ = env.call_method(
                            &content,
                            jni_str!("addView"),
                            jni_sig!("(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V"),
                            &[JValue::Object(&wv), JValue::Object(&lp)],
                        );

                        let j_url = env.new_string(&url)?;
                        let _ = env.call_method(
                            &wv,
                            jni_str!("loadUrl"),
                            jni_sig!("(Ljava/lang/String;)V"),
                            &[JValue::Object(&j_url)],
                        );
                        if let Ok(global_wv) = env.new_global_ref(&wv) {
                            map.insert(account_id, global_wv);
                        }
                    }

                    if let Some(wv) = map.get(&account_id) {
                        let lp = env.new_object(
                            jni_str!("android/widget/FrameLayout$LayoutParams"),
                            jni_sig!("(II)V"),
                            &[JValue::Int(w.max(1)), JValue::Int(h.max(1))],
                        )?;
                        let _ = env.set_field(&lp, jni_str!("leftMargin"), jni_sig!("I"), JValue::Int(x.max(0)));
                        let _ = env.set_field(&lp, jni_str!("topMargin"), jni_sig!("I"), JValue::Int(y.max(0)));
                        let _ = env.set_field(&lp, jni_str!("gravity"), jni_sig!("I"), JValue::Int(0x33));
                        let _ = env.call_method(
                            wv.as_ref(),
                            jni_str!("setLayoutParams"),
                            jni_sig!("(Landroid/view/ViewGroup$LayoutParams;)V"),
                            &[JValue::Object(&lp)],
                        );
                        let _ = env.call_method(
                            wv.as_ref(),
                            jni_str!("setVisibility"),
                            jni_sig!("(I)V"),
                            &[JValue::Int(0)], // View.VISIBLE
                        );
                    }
                    Ok(())
                })();
                std::mem::forget(activity);
                res
            });
        }));
    }

    pub fn android_webview_nav(account_id: u64, action: AndroidWebNav) {
        let Some(app) = ANDROID_APP.get() else {
            return;
        };
        if matches!(action, AndroidWebNav::Close) {
            webview_active_set()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&account_id);
            *webview_last_state()
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
        }
        let app_clone = app.clone();
        app.run_on_java_main_thread(Box::new(move || {
            let vm_ptr = app_clone.vm_as_ptr() as *mut jni::sys::JavaVM;
            if vm_ptr.is_null() {
                return;
            }
            let vm = unsafe { JavaVM::from_raw(vm_ptr) };
            let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
                let mut map = webviews_map().lock().unwrap_or_else(|e| e.into_inner());
                match action {
                    AndroidWebNav::Back => {
                        if let Some(wv) = map.get(&account_id) {
                            let can = env
                                .call_method(
                                    wv.as_ref(),
                                    jni_str!("canGoBack"),
                                    jni_sig!("()Z"),
                                    &[],
                                )?
                                .z()
                                .unwrap_or(false);
                            if can {
                                let _ = env.call_method(
                                    wv.as_ref(),
                                    jni_str!("goBack"),
                                    jni_sig!("()V"),
                                    &[],
                                );
                            }
                        }
                    }
                    AndroidWebNav::Forward => {
                        if let Some(wv) = map.get(&account_id) {
                            let can = env
                                .call_method(
                                    wv.as_ref(),
                                    jni_str!("canGoForward"),
                                    jni_sig!("()Z"),
                                    &[],
                                )?
                                .z()
                                .unwrap_or(false);
                            if can {
                                let _ = env.call_method(
                                    wv.as_ref(),
                                    jni_str!("goForward"),
                                    jni_sig!("()V"),
                                    &[],
                                );
                            }
                        }
                    }
                    AndroidWebNav::Reload => {
                        if let Some(wv) = map.get(&account_id) {
                            let _ = env.call_method(
                                wv.as_ref(),
                                jni_str!("reload"),
                                jni_sig!("()V"),
                                &[],
                            );
                        }
                    }
                    AndroidWebNav::LoadUrl(url) => {
                        if let Some(wv) = map.get(&account_id) {
                            let j_url = env.new_string(&url)?;
                            let _ = env.call_method(
                                wv.as_ref(),
                                jni_str!("loadUrl"),
                                jni_sig!("(Ljava/lang/String;)V"),
                                &[JValue::Object(&j_url)],
                            );
                        }
                    }
                    AndroidWebNav::Close => {
                        if let Some(wv) = map.remove(&account_id) {
                            if let Ok(p_val) = env.call_method(
                                wv.as_ref(),
                                jni_str!("getParent"),
                                jni_sig!("()Landroid/view/ViewParent;"),
                                &[],
                            ) {
                                if let Ok(parent) = p_val.l() {
                                    if !parent.is_null() {
                                        let _ = env.call_method(
                                            &parent,
                                            jni_str!("removeView"),
                                            jni_sig!("(Landroid/view/View;)V"),
                                            &[JValue::Object(wv.as_ref())],
                                        );
                                    }
                                }
                            }
                            let _ = env.call_method(
                                wv.as_ref(),
                                jni_str!("destroy"),
                                jni_sig!("()V"),
                                &[],
                            );
                        }
                    }
                }
                Ok(())
            });
        }));
    }

    pub fn android_webview_close_all() {
        let Some(app) = ANDROID_APP.get() else {
            return;
        };
        WEBVIEW_VISIBLE.store(false, Ordering::Relaxed);
        webview_active_set()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        *webview_last_state()
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
        let app_clone = app.clone();
        app.run_on_java_main_thread(Box::new(move || {
            let vm_ptr = app_clone.vm_as_ptr() as *mut jni::sys::JavaVM;
            if vm_ptr.is_null() {
                return;
            }
            let vm = unsafe { JavaVM::from_raw(vm_ptr) };
            let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
                let mut map = webviews_map().lock().unwrap_or_else(|e| e.into_inner());
                for (_, wv) in map.drain() {
                    if let Ok(p_val) = env.call_method(
                        wv.as_ref(),
                        jni_str!("getParent"),
                        jni_sig!("()Landroid/view/ViewParent;"),
                        &[],
                    ) {
                        if let Ok(parent) = p_val.l() {
                            if !parent.is_null() {
                                let _ = env.call_method(
                                    &parent,
                                    jni_str!("removeView"),
                                    jni_sig!("(Landroid/view/View;)V"),
                                    &[JValue::Object(wv.as_ref())],
                                );
                            }
                        }
                    }
                    let _ = env.call_method(wv.as_ref(), jni_str!("destroy"), jni_sig!("()V"), &[]);
                }
                Ok(())
            });
        }));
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
}

#[cfg(not(target_os = "android"))]
mod imp {
    use super::AndroidWebNav;

    pub fn sync_soft_keyboard(_wants_keyboard: bool) {}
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
    android_webview_sync, copy_and_open_whatsapp, copy_to_clipboard, open_url,
    open_whatsapp_directly, release_pairing_wake_lock, safe_insets_dp, start_pairing_keepalive,
    stop_pairing_keepalive, sync_soft_keyboard,
};
