pub mod android_bridge;
pub mod app;
pub mod desktop_services;
pub mod emoji;
pub mod live;
pub mod model;
pub mod teams;
pub mod theme;
pub mod ui;

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(android_app: winit::platform::android::activity::AndroidApp) {
    if let Some(dir) = android_app.internal_data_path() {
        model::set_android_data_dir(dir);
    }
    android_bridge::init(android_app.clone());
    let options = eframe::NativeOptions {
        android_app: Some(android_app),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "Obsidian Chat",
        options,
        Box::new(|_cc| Ok(Box::new(app::ObsidianApp::new(None)))),
    );
}
