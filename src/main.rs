#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

use std::path::PathBuf;

use obsidian_chat::app::ObsidianApp;
use obsidian_chat::live;

fn parse_screenshot_arg() -> Option<PathBuf> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--screenshot" {
            return args.next().map(PathBuf::from);
        }
        if let Some(rest) = arg.strip_prefix("--screenshot=") {
            if !rest.is_empty() {
                return Some(PathBuf::from(rest));
            }
        }
    }
    None
}

fn main() -> eframe::Result {
    if std::env::args().any(|a| a == "--test-live-qr") {
        match live::self_test_live_qr() {
            Ok(code) => {
                println!("LIVE_QR_OK len={}", code.len());
                std::process::exit(0);
            }
            Err(err) => {
                eprintln!("LIVE_QR_ERR: {err}");
                std::process::exit(1);
            }
        }
    }

    let screenshot_path = parse_screenshot_arg();

    // On Linux with Wayland, occluded/unfocused windows stop receiving
    // `wl_surface::frame` callbacks and eframe 0.37 falls back to logic-only
    // passes without painting. When X11/XWayland (`DISPLAY`) is available in
    // `--screenshot` mode, use X11 so unfocused/covered windows keep painting
    // all 120 frames reliably without stealing focus.
    #[cfg(target_os = "linux")]
    if screenshot_path.is_some()
        && std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty())
    {
        // SAFETY: Called at startup in `main` before any other threads exist.
        unsafe {
            std::env::remove_var("WAYLAND_DISPLAY");
        }
    }

    if screenshot_path.is_none() {
        obsidian_chat::desktop_services::ensure_linux_desktop_icon();
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Obsidian Chat")
        .with_app_id(obsidian_chat::desktop_services::LINUX_APP_ID)
        .with_icon(obsidian_chat::theme::window_icon_data())
        .with_inner_size([1180.0, 760.0])
        .with_min_inner_size([760.0, 520.0]);

    if screenshot_path.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }

    let mut options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    if screenshot_path.is_some() {
        options.glow_options.vsync = false;
    }

    #[cfg(target_os = "macos")]
    if screenshot_path.is_some() {
        options.event_loop_builder = Some(Box::new(|builder| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            builder.with_activate_ignoring_other_apps(false);
        }));
    }

    eframe::run_native(
        "Obsidian Chat",
        options,
        Box::new(move |_cc| Ok(Box::new(ObsidianApp::new(screenshot_path)))),
    )
}
