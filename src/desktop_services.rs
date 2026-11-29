//! Cross-platform desktop services:
//! - Native OS notifications & subtle notification sound
//! - Real voice-note audio playback (`AudioPlayer`)
//! - Native OS file picker & clipboard image reading
//! - Automatic GitHub Releases update checker
//! - System Tray icon (Linux `ksni` StatusNotifierItem + Windows/macOS `tray-icon`)

use std::path::{Path, PathBuf};
use std::sync::mpsc;

/// Canonical FreeDesktop / Wayland `app_id` so KDE Plasma, GNOME, and other Linux taskbars
/// always resolve the exact Obsidian Messages crystal icon (matching the status-bar tray icon).
pub const LINUX_APP_ID: &str = "com.obsidianchat.app";

#[cfg(target_os = "linux")]
fn linux_user_data_dir() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            return Some(PathBuf::from(xdg));
        }
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))
}

#[cfg(target_os = "linux")]
fn linux_desktop_icon_png_path() -> Option<PathBuf> {
    linux_user_data_dir().map(|d| d.join(format!("icons/hicolor/128x128/apps/{LINUX_APP_ID}.png")))
}

/// Ensures the user's XDG icon & Wayland `.desktop` entry match the exact Obsidian Messages
/// crystal gem icon so the Linux taskbar, Alt+Tab switcher, and notifications match the
/// status-bar tray icon identically (even on Wayland compositors that ignore `with_icon`).
pub fn ensure_linux_desktop_icon() {
    #[cfg(target_os = "linux")]
    {
        let Some(data_dir) = linux_user_data_dir() else {
            return;
        };
        let png_path = data_dir.join(format!("icons/hicolor/128x128/apps/{LINUX_APP_ID}.png"));
        let svg_path = data_dir.join(format!("icons/hicolor/scalable/apps/{LINUX_APP_ID}.svg"));
        let desktop_path = data_dir.join(format!("applications/{LINUX_APP_ID}.desktop"));

        if let Some(parent) = png_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Some(parent) = svg_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Some(parent) = desktop_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        let rgba = crate::theme::render_obsidian_gem_rgba(128, false);
        if let Some(img) = image::RgbaImage::from_raw(128, 128, rgba) {
            let _ = img.save_with_format(&png_path, image::ImageFormat::Png);
        }
        let _ = std::fs::write(&svg_path, include_str!("../packaging/obsidian-chat.svg"));

        let exe_str = std::env::current_exe()
            .ok()
            .map(|p| {
                let s = p.to_string_lossy().into_owned();
                if s.contains(' ') {
                    format!("\"{s}\"")
                } else {
                    s
                }
            })
            .unwrap_or_else(|| "obsidian-chat".to_owned());
        let icon_value = if png_path.is_file() {
            png_path.to_string_lossy().into_owned()
        } else {
            LINUX_APP_ID.to_owned()
        };
        let desktop_entry = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=Obsidian Chat\n\
             Comment=Obsidian Messages — darker native multi-account messaging client\n\
             Exec={exe_str}\n\
             Icon={icon_value}\n\
             Categories=Network;InstantMessaging;Chat;\n\
             Terminal=false\n\
             NoDisplay=true\n\
             StartupWMClass={LINUX_APP_ID}\n"
        );
        let _ = std::fs::write(&desktop_path, desktop_entry);
    }
}

#[derive(Clone, Debug)]
pub enum UpdateCheckState {
    Idle,
    Checking,
    UpToDate {
        latest_tag: String,
    },
    UpdateAvailable {
        latest_tag: String,
        release_url: String,
        notes: String,
    },
    Error(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    ShowWindow,
    ToggleDnd,
    Quit,
}

/// Formats the native OS window title with total unread message count.
pub fn format_window_title(unread_total: usize) -> String {
    if unread_total > 0 {
        format!("({unread_total}) Obsidian Chat")
    } else {
        "Obsidian Chat".to_owned()
    }
}

/// Fires a native OS notification in a background thread so the UI never blocks.
pub fn send_os_notification(title: String, body: String) {
    #[cfg(target_os = "android")]
    {
        let _ = (title, body);
        return;
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = std::thread::Builder::new()
            .name("obsidian-os-notify".to_owned())
            .spawn(move || {
                #[cfg(target_os = "linux")]
                {
                    let mut cmd = std::process::Command::new("notify-send");
                    cmd.args(["--app-name=Obsidian Chat", "--urgency=normal"]);
                    if let Some(icon_p) = linux_desktop_icon_png_path().filter(|p| p.is_file()) {
                        cmd.arg(format!("--icon={}", icon_p.to_string_lossy()));
                    }
                    let _ = cmd
                        .args([&title, &body])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
                #[cfg(target_os = "macos")]
                {
                    let t = title.replace('\\', "\\\\").replace('"', "\\\"");
                    let b = body.replace('\\', "\\\\").replace('"', "\\\"");
                    let script = format!("display notification \"{b}\" with title \"{t}\"");
                    let _ = std::process::Command::new("osascript")
                        .args(["-e", &script])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
                #[cfg(target_os = "windows")]
                {
                    let t = title.replace('\'', "''");
                    let b = body.replace('\'', "''");
                    let ps = format!(
                        "Add-Type -AssemblyName System.Windows.Forms; \
                         $n = New-Object System.Windows.Forms.NotifyIcon; \
                         $n.Icon = [System.Drawing.SystemIcons]::Information; \
                         $n.BalloonTipTitle = '{t}'; \
                         $n.BalloonTipText = '{b}'; \
                         $n.Visible = $true; \
                         $n.ShowBalloonTip(4000); \
                         Start-Sleep -Milliseconds 4200; \
                         $n.Dispose()"
                    );
                    let _ = std::process::Command::new("powershell")
                        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
            });
    }
}

/// Plays a subtle native OS message chime on a background thread.
pub fn play_notification_sound() {
    #[cfg(target_os = "android")]
    return;
    #[cfg(not(target_os = "android"))]
    {
        let _ = std::thread::Builder::new()
            .name("obsidian-os-sound".to_owned())
            .spawn(|| {
                #[cfg(target_os = "linux")]
                {
                    let sounds = [
                        "/usr/share/sounds/freedesktop/stereo/message-new-instant.oga",
                        "/usr/share/sounds/freedesktop/stereo/message.oga",
                        "/usr/share/sounds/freedesktop/stereo/bell.oga",
                        "/usr/share/sounds/ocean/stereo/message-new-instant.oga",
                        "/usr/share/sounds/Oxygen-Im-New-Mail.ogg",
                    ];
                    if let Some(path) = sounds.iter().find(|p| Path::new(p).is_file()) {
                        for player in ["paplay", "pw-play"] {
                            if std::process::Command::new(player)
                                .arg(path)
                                .stdin(std::process::Stdio::null())
                                .stdout(std::process::Stdio::null())
                                .stderr(std::process::Stdio::null())
                                .status()
                                .map(|s| s.success())
                                .unwrap_or(false)
                            {
                                return;
                            }
                        }
                    }
                    let _ = std::process::Command::new("canberra-gtk-play")
                        .args(["-i", "message-new-instant"])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
                #[cfg(target_os = "macos")]
                {
                    let _ = std::process::Command::new("afplay")
                        .arg("/System/Library/Sounds/Glass.aiff")
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
                #[cfg(target_os = "windows")]
                {
                    let _ = std::process::Command::new("powershell")
                        .args([
                            "-NoProfile",
                            "-WindowStyle",
                            "Hidden",
                            "-Command",
                            "[System.Media.SystemSounds]::Asterisk.Play()",
                        ])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
            });
    }
}

/// Manages real local audio playback for received WhatsApp voice notes.
#[derive(Default)]
pub struct AudioPlayer {
    #[cfg(not(target_os = "android"))]
    child: Option<std::process::Child>,
}

impl AudioPlayer {
    pub fn play(&mut self, path: &Path) -> bool {
        self.stop();
        #[cfg(target_os = "android")]
        {
            let _ = path;
            return false;
        }
        #[cfg(not(target_os = "android"))]
        {
            let path_str = path.to_string_lossy().to_string();
            #[cfg(target_os = "linux")]
            {
                let attempts: &[(&str, &[&str])] = &[
                    ("ffplay", &["-nodisp", "-autoexit", "-loglevel", "quiet"]),
                    ("mpv", &["--no-video", "--really-quiet"]),
                    ("paplay", &[]),
                    ("pw-play", &[]),
                ];
                for (bin, args) in attempts {
                    let mut cmd = std::process::Command::new(bin);
                    cmd.args(*args)
                        .arg(&path_str)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null());
                    if let Ok(child) = cmd.spawn() {
                        self.child = Some(child);
                        return true;
                    }
                }
                false
            }
            #[cfg(target_os = "macos")]
            {
                if let Ok(child) = std::process::Command::new("afplay")
                    .arg(&path_str)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                {
                    self.child = Some(child);
                    return true;
                }
                false
            }
            #[cfg(target_os = "windows")]
            {
                let escaped = path_str.replace('\'', "''");
                let ps = format!(
                    "Add-Type -AssemblyName presentationCore; \
                     $p = New-Object System.Windows.Media.MediaPlayer; \
                     $p.Open([uri]'{escaped}'); \
                     $p.Play(); \
                     Start-Sleep -Seconds 30"
                );
                if let Ok(child) = std::process::Command::new("powershell")
                    .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                {
                    self.child = Some(child);
                    return true;
                }
                false
            }
        }
    }

    pub fn stop(&mut self) {
        #[cfg(not(target_os = "android"))]
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    pub fn is_finished(&mut self) -> bool {
        #[cfg(not(target_os = "android"))]
        if let Some(c) = &mut self.child {
            if let Ok(Some(_)) = c.try_wait() {
                self.child = None;
                return true;
            }
            return false;
        }
        true
    }
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Opens a native OS file picker on a background thread and returns the selected path.
pub fn pick_file_async() -> mpsc::Receiver<Option<PathBuf>> {
    let (tx, rx) = mpsc::channel();
    #[cfg(target_os = "android")]
    {
        let _ = tx.send(None);
        return rx;
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = std::thread::Builder::new()
            .name("obsidian-file-picker".to_owned())
            .spawn(move || {
                let picked = run_native_file_picker();
                let _ = tx.send(picked);
            });
        rx
    }
}

#[cfg(not(target_os = "android"))]
fn run_native_file_picker() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        // Prefer kdialog on KDE, zenity on GTK/GNOME
        let is_kde = std::env::var("XDG_CURRENT_DESKTOP")
            .map(|d| d.to_ascii_lowercase().contains("kde"))
            .unwrap_or(false);
        let order: &[(&str, &[&str])] = if is_kde {
            &[
                ("kdialog", &["--getopenfilename", ".", "All files (*)"]),
                ("zenity", &["--file-selection", "--title=Attach photo or file"]),
            ]
        } else {
            &[
                ("zenity", &["--file-selection", "--title=Attach photo or file"]),
                ("kdialog", &["--getopenfilename", ".", "All files (*)"]),
            ]
        };
        for (bin, args) in order {
            if let Ok(out) = std::process::Command::new(bin).args(*args).output() {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                    if !s.is_empty() {
                        return Some(PathBuf::from(s));
                    }
                }
                return None;
            }
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("osascript")
            .args(["-e", "POSIX path of (choose file with prompt \"Attach photo or file\")"])
            .output()
            .ok()?;
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if !s.is_empty() {
                return Some(PathBuf::from(s));
            }
        }
        None
    }
    #[cfg(target_os = "windows")]
    {
        let ps = "Add-Type -AssemblyName System.Windows.Forms; \
                  $f = New-Object System.Windows.Forms.OpenFileDialog; \
                  $f.Title = 'Attach photo or file'; \
                  if ($f.ShowDialog() -eq 'OK') { Write-Output $f.FileName }";
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", ps])
            .output()
            .ok()?;
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if !s.is_empty() {
                return Some(PathBuf::from(s));
            }
        }
        None
    }
}

/// Attempts to read an image (screenshot or copied picture) from the desktop clipboard
/// and encode it to PNG bytes.
pub fn read_clipboard_image_png() -> Option<Vec<u8>> {
    #[cfg(target_os = "android")]
    {
        None
    }
    #[cfg(not(target_os = "android"))]
    {
        let mut cb = arboard::Clipboard::new().ok()?;
        let img = cb.get_image().ok()?;
        if img.width == 0 || img.height == 0 {
            return None;
        }
        let rgba = image::RgbaImage::from_raw(
            img.width as u32,
            img.height as u32,
            img.bytes.into_owned(),
        )?;
        let mut buf = std::io::Cursor::new(Vec::new());
        rgba.write_to(&mut buf, image::ImageFormat::Png).ok()?;
        Some(buf.into_inner())
    }
}

/// Opens a local file or folder in the operating system's default viewer.
pub fn open_local_file(path: &Path) {
    #[cfg(target_os = "android")]
    {
        let _ = path;
    }
    #[cfg(not(target_os = "android"))]
    {
        let p = path.to_string_lossy().to_string();
        #[cfg(target_os = "linux")]
        let _ = std::process::Command::new("xdg-open")
            .arg(&p)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("open")
            .arg(&p)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        #[cfg(target_os = "windows")]
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", &p])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}

/// Guesses MIME type and whether a file path is a supported raster image.
pub fn classify_file(path: &Path) -> (String, bool) {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" => ("image/png".to_owned(), true),
        "jpg" | "jpeg" => ("image/jpeg".to_owned(), true),
        "webp" => ("image/webp".to_owned(), true),
        "pdf" => ("application/pdf".to_owned(), false),
        "txt" | "md" | "log" => ("text/plain".to_owned(), false),
        "zip" => ("application/zip".to_owned(), false),
        "mp4" => ("video/mp4".to_owned(), false),
        "mp3" => ("audio/mpeg".to_owned(), false),
        "ogg" | "opus" => ("audio/ogg".to_owned(), false),
        "doc" | "docx" => (
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document".to_owned(),
            false,
        ),
        "xls" | "xlsx" => (
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_owned(),
            false,
        ),
        _ => ("application/octet-stream".to_owned(), false),
    }
}

/// Checks GitHub Releases (`bariscetinbc/obsidian-chat`) for a newer version in a background thread.
pub fn check_github_updates_async(current_version: &'static str) -> mpsc::Receiver<UpdateCheckState> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("obsidian-update-check".to_owned())
        .spawn(move || {
            let state = fetch_latest_github_release(current_version);
            let _ = tx.send(state);
        });
    rx
}

fn fetch_latest_github_release(current_version: &str) -> UpdateCheckState {
    let url = "https://api.github.com/repos/bariscetinbc/obsidian-chat/releases/latest";
    let resp = ureq::get(url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", &format!("ObsidianChat/{current_version}"))
        .call();
    let mut response = match resp {
        Ok(r) => r,
        Err(e) => return UpdateCheckState::Error(format!("Could not reach GitHub: {e}")),
    };
    let text = match response.body_mut().read_to_string() {
        Ok(t) => t,
        Err(e) => return UpdateCheckState::Error(format!("Invalid response: {e}")),
    };
    let json: serde_json::Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => return UpdateCheckState::Error(format!("Could not parse release info: {e}")),
    };
    let latest_tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_owned();
    if latest_tag.is_empty() {
        return UpdateCheckState::Error("No releases found on GitHub.".to_owned());
    }
    let release_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("https://github.com/bariscetinbc/obsidian-chat/releases")
        .to_owned();
    let notes = json
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_owned();

    if parse_semver(&latest_tag) > parse_semver(current_version) {
        UpdateCheckState::UpdateAvailable {
            latest_tag,
            release_url,
            notes,
        }
    } else {
        UpdateCheckState::UpToDate { latest_tag }
    }
}

fn parse_semver(raw: &str) -> (u32, u32, u32) {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let mut parts = clean
        .split(['.', '-'])
        .filter_map(|s| s.parse::<u32>().ok());
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

/// Builds a crisp 32x32 RGBA faceted Obsidian Chat crystal gem icon (with optional unread dot).
#[cfg(not(target_os = "android"))]
fn build_tray_rgba(size: u32, has_unread: bool) -> Vec<u8> {
    crate::theme::render_obsidian_gem_rgba(size, has_unread)
}

// ---------- System Tray Implementation ----------

#[cfg(target_os = "linux")]
mod tray_imp {
    use super::{TrayAction, build_tray_rgba};
    use std::sync::mpsc;

    struct ObsidianLinuxTray {
        tx: mpsc::Sender<TrayAction>,
        unread: usize,
        dnd: bool,
    }

    impl ksni::Tray for ObsidianLinuxTray {
        fn id(&self) -> String {
            "obsidian-chat".to_owned()
        }

        fn title(&self) -> String {
            if self.unread > 0 {
                format!("Obsidian Chat ({} unread)", self.unread)
            } else {
                "Obsidian Chat".to_owned()
            }
        }

        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            let mut icons = Vec::with_capacity(2);
            for size in [32u32, 64u32] {
                let rgba = build_tray_rgba(size, self.unread > 0);
                // ksni expects ARGB32 in network byte order (A, R, G, B)
                let mut argb = Vec::with_capacity(rgba.len());
                for px in rgba.chunks_exact(4) {
                    argb.push(px[3]);
                    argb.push(px[0]);
                    argb.push(px[1]);
                    argb.push(px[2]);
                }
                icons.push(ksni::Icon {
                    width: size as i32,
                    height: size as i32,
                    data: argb,
                });
            }
            icons
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            let _ = self.tx.send(TrayAction::ShowWindow);
        }

        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            use ksni::menu::*;
            vec![
                StandardItem {
                    label: "Show Obsidian Chat".to_owned(),
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.tx.send(TrayAction::ShowWindow);
                    }),
                    ..Default::default()
                }
                .into(),
                CheckmarkItem {
                    label: "Do Not Disturb".to_owned(),
                    checked: self.dnd,
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.tx.send(TrayAction::ToggleDnd);
                    }),
                    ..Default::default()
                }
                .into(),
                ksni::MenuItem::Separator,
                StandardItem {
                    label: "Quit Obsidian Chat".to_owned(),
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.tx.send(TrayAction::Quit);
                    }),
                    ..Default::default()
                }
                .into(),
            ]
        }
    }

    pub struct TrayManager {
        handle: ksni::Handle<ObsidianLinuxTray>,
        rx: mpsc::Receiver<TrayAction>,
        last_unread: usize,
        last_dnd: bool,
    }

    impl TrayManager {
        pub fn start() -> Self {
            let (tx, rx) = mpsc::channel();
            let tray = ObsidianLinuxTray {
                tx,
                unread: 0,
                dnd: false,
            };
            let service = ksni::TrayService::new(tray);
            let handle = service.handle();
            service.spawn();
            Self {
                handle,
                rx,
                last_unread: 0,
                last_dnd: false,
            }
        }

        pub fn update(&mut self, unread: usize, dnd: bool) {
            if unread == self.last_unread && dnd == self.last_dnd {
                return;
            }
            self.last_unread = unread;
            self.last_dnd = dnd;
            self.handle.update(move |t| {
                t.unread = unread;
                t.dnd = dnd;
            });
        }

        pub fn poll(&self) -> Vec<TrayAction> {
            let mut out = Vec::new();
            while let Ok(a) = self.rx.try_recv() {
                out.push(a);
            }
            out
        }
    }

    impl Drop for TrayManager {
        fn drop(&mut self) {
            self.handle.shutdown();
        }
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
mod tray_imp {
    use super::{TrayAction, build_tray_rgba};
    use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
    use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

    pub struct TrayManager {
        tray: Option<TrayIcon>,
        show_id: MenuId,
        dnd_id: MenuId,
        quit_id: MenuId,
        last_unread: usize,
    }

    impl TrayManager {
        pub fn start() -> Self {
            let menu = Menu::new();
            let show_item = MenuItem::new("Show Obsidian Chat", true, None);
            let dnd_item = MenuItem::new("Toggle Do Not Disturb", true, None);
            let quit_item = MenuItem::new("Quit Obsidian Chat", true, None);
            let show_id = show_item.id().clone();
            let dnd_id = dnd_item.id().clone();
            let quit_id = quit_item.id().clone();
            let _ = menu.append(&show_item);
            let _ = menu.append(&dnd_item);
            let _ = menu.append(&quit_item);

            let rgba = build_tray_rgba(32, false);
            let tray = Icon::from_rgba(rgba, 32, 32).ok().and_then(|icon| {
                TrayIconBuilder::new()
                    .with_tooltip("Obsidian Chat")
                    .with_menu(Box::new(menu))
                    .with_icon(icon)
                    .build()
                    .ok()
            });
            Self {
                tray,
                show_id,
                dnd_id,
                quit_id,
                last_unread: 0,
            }
        }

        pub fn update(&mut self, unread: usize, _dnd: bool) {
            if unread == self.last_unread {
                return;
            }
            self.last_unread = unread;
            if let Some(t) = &self.tray {
                let tip = if unread > 0 {
                    format!("Obsidian Chat ({unread} unread)")
                } else {
                    "Obsidian Chat".to_owned()
                };
                let _ = t.set_tooltip(Some(&tip));
                let rgba = build_tray_rgba(32, unread > 0);
                if let Ok(icon) = Icon::from_rgba(rgba, 32, 32) {
                    let _ = t.set_icon(Some(icon));
                }
            }
        }

        pub fn poll(&self) -> Vec<TrayAction> {
            let mut out = Vec::new();
            while let Ok(ev) = MenuEvent::receiver().try_recv() {
                if ev.id == self.show_id {
                    out.push(TrayAction::ShowWindow);
                } else if ev.id == self.dnd_id {
                    out.push(TrayAction::ToggleDnd);
                } else if ev.id == self.quit_id {
                    out.push(TrayAction::Quit);
                }
            }
            while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
                if matches!(ev, TrayIconEvent::Click { .. } | TrayIconEvent::DoubleClick { .. }) {
                    out.push(TrayAction::ShowWindow);
                }
            }
            out
        }
    }
}

#[cfg(target_os = "android")]
mod tray_imp {
    use super::TrayAction;

    pub struct TrayManager;

    impl TrayManager {
        pub fn start() -> Self {
            Self
        }
        pub fn update(&mut self, _unread: usize, _dnd: bool) {}
        pub fn poll(&self) -> Vec<TrayAction> {
            Vec::new()
        }
    }
}

pub use tray_imp::TrayManager;
