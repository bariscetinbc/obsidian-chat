#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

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
    let mobile_preview = std::env::args().any(|a| a == "--mobile");
    let start_background = std::env::args().any(|a| a == "--background");

    // On Linux, when X11 / XWayland (`DISPLAY`) is available, run via X11 + GDK_BACKEND=x11:
    // 1. Enables native embedded in-window child WebViews (`wry::build_as_child`) for Teams,
    //    Telegram, Discord, Slack, Messenger, Instagram, Google Messages, and custom web apps
    //    directly inside Obsidian Chat (no external popup windows!).
    // 2. Ensures `--screenshot` renders reliably without stealing focus.
    // 3. Enables native window/taskbar icons and true minimize-to-tray hiding.
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty()) {
        // SAFETY: Called at startup in `main` before any other threads exist.
        unsafe {
            std::env::remove_var("WAYLAND_DISPLAY");
            std::env::set_var("GDK_BACKEND", "x11");
        }
    }

    if screenshot_path.is_none() {
        obsidian_chat::desktop_services::ensure_linux_desktop_icon();
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("OnyxHub")
        .with_app_id(obsidian_chat::desktop_services::LINUX_APP_ID)
        .with_icon(obsidian_chat::theme::window_icon_data())
        .with_inner_size(if mobile_preview {
            [412.0, 860.0]
        } else {
            [1180.0, 760.0]
        })
        .with_min_inner_size(if mobile_preview {
            [360.0, 640.0]
        } else {
            [760.0, 520.0]
        });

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
        "OnyxHub",
        options,
        Box::new(move |_cc| {
            Ok(Box::new(ObsidianApp::new_with_options(
                screenshot_path,
                start_background,
            )))
        }),
    )
}
