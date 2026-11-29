//! Android platform bridge: soft keyboard IME, safe display insets, native JNI clipboard,
//! and native Android `Intent.ACTION_VIEW` launcher.
//!
//! On non-Android platforms every function compiles to a lightweight no-op so desktop code
//! can call this module uniformly without scattered `#[cfg]` blocks.

#[cfg(target_os = "android")]
mod imp {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering};

    use jni::objects::{JObject, JValue};
    use jni::{JavaVM, jni_sig, jni_str};
    use winit::platform::android::activity::AndroidApp;

    static ANDROID_APP: OnceLock<AndroidApp> = OnceLock::new();
    static KEYBOARD_SHOWN: AtomicBool = AtomicBool::new(false);

    pub fn init(app: AndroidApp) {
        let _ = ANDROID_APP.set(app);
    }

    pub fn sync_soft_keyboard(wants_keyboard: bool) {
        let Some(app) = ANDROID_APP.get() else {
            return;
        };
        let was_shown = KEYBOARD_SHOWN.load(Ordering::Relaxed);
        if wants_keyboard && !was_shown {
            KEYBOARD_SHOWN.store(true, Ordering::Relaxed);
            app.show_soft_input(true);
        } else if !wants_keyboard && was_shown {
            KEYBOARD_SHOWN.store(false, Ordering::Relaxed);
            app.hide_soft_input(false);
        }
    }

    /// Returns `(top_dp, bottom_dp)` safe-area padding so the Android status bar,
    /// camera cutout, and bottom gesture navigation bar never cover the app UI.
    pub fn safe_insets_dp(pixels_per_point: f32) -> (f32, f32) {
        let ppp = pixels_per_point.max(1.0);
        let Some(app) = ANDROID_APP.get() else {
            return (28.0, 16.0);
        };
        let rect = app.content_rect();
        let top_px = rect.top.max(0) as f32;
        let top_dp = if top_px > 0.0 {
            (top_px / ppp).clamp(24.0, 64.0)
        } else {
            28.0
        };
        (top_dp, 16.0)
    }

    /// Copies `text` directly into the Android system clipboard using `ClipboardManager`.
    pub fn copy_to_clipboard(text: &str) -> bool {
        let Some(app) = ANDROID_APP.get() else {
            return false;
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
        if vm_ptr.is_null() || act_ptr.is_null() {
            return false;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let res = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            // Ensure this thread has a Looper before calling getSystemService("clipboard")
            let looper_cls = env.find_class(jni_str!("android/os/Looper"))?;
            let my_looper = env
                .call_static_method(
                    &looper_cls,
                    jni_str!("myLooper"),
                    jni_sig!("()Landroid/os/Looper;"),
                    &[],
                )?
                .l()?;
            if my_looper.is_null() {
                let _ = env.call_static_method(
                    &looper_cls,
                    jni_str!("prepare"),
                    jni_sig!("()V"),
                    &[],
                );
            }

            let activity = unsafe { JObject::from_raw(env, act_ptr) };
            let service_name = env.new_string("clipboard")?;
            let clipboard = env
                .call_method(
                    &activity,
                    jni_str!("getSystemService"),
                    jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
                    &[JValue::Object(&service_name)],
                )?
                .l()?;
            if clipboard.is_null() {
                std::mem::forget(activity);
                return Ok(());
            }

            let label = env.new_string("Obsidian Chat")?;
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
            std::mem::forget(activity);
            Ok(())
        });
        res.is_ok()
    }

    /// Launches `url` in the appropriate Android app or system browser via `Intent.ACTION_VIEW`.
    pub fn open_url(url: &str) -> bool {
        let Some(app) = ANDROID_APP.get() else {
            return false;
        };
        let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
        let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
        if vm_ptr.is_null() || act_ptr.is_null() {
            return false;
        }
        let vm = unsafe { JavaVM::from_raw(vm_ptr) };
        let res = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity = unsafe { JObject::from_raw(env, act_ptr) };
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

            let intent_cls = env.find_class(jni_str!("android/content/Intent"))?;
            let action_view = env.new_string("android.intent.action.VIEW")?;
            let intent = env.new_object(
                &intent_cls,
                jni_sig!("(Ljava/lang/String;Landroid/net/Uri;)V"),
                &[JValue::Object(&action_view), JValue::Object(&uri)],
            )?;
            // Intent.FLAG_ACTIVITY_NEW_TASK = 0x10000000
            let _ = env.call_method(
                &intent,
                jni_str!("addFlags"),
                jni_sig!("(I)Landroid/content/Intent;"),
                &[JValue::Int(0x1000_0000_u32 as i32)],
            )?;
            env.call_method(
                &activity,
                jni_str!("startActivity"),
                jni_sig!("(Landroid/content/Intent;)V"),
                &[JValue::Object(&intent)],
            )?;
            std::mem::forget(activity);
            Ok(())
        });
        res.is_ok()
    }
}

#[cfg(not(target_os = "android"))]
mod imp {
    pub fn sync_soft_keyboard(_wants_keyboard: bool) {}
    pub fn safe_insets_dp(_pixels_per_point: f32) -> (f32, f32) {
        (0.0, 0.0)
    }
    pub fn copy_to_clipboard(_text: &str) -> bool {
        false
    }
    pub fn open_url(_url: &str) -> bool {
        false
    }
}

#[cfg(target_os = "android")]
pub use imp::init;
pub use imp::{copy_to_clipboard, open_url, safe_insets_dp, sync_soft_keyboard};
