//! Cross-platform desktop services:
//! - Native OS notifications & subtle notification sound
//! - Real voice-note audio playback (`AudioPlayer`)
//! - Native OS file picker & clipboard image reading
//! - Automatic GitHub Releases update checker
//! - System Tray icon (Linux `ksni` StatusNotifierItem + Windows/macOS `tray-icon`)

use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};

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

#[derive(Clone, Debug)]
pub enum NotificationReplyEvent {
    InlineReply {
        account_id: u64,
        chat_id: u64,
        text: String,
    },
    OpenChat {
        account_id: u64,
        chat_id: u64,
    },
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
struct DesktopNotifyReq {
    title: String,
    body: String,
    reply_target: Option<(u64, u64)>,
    reply_placeholder: String,
}

/// Interactive desktop notification hub.
/// On Linux (KDE Plasma / GNOME / freedesktop.org), sends notifications over D-Bus
/// `org.freedesktop.Notifications` with native `inline-reply` and `default` open actions
/// so the user can type and send replies directly from OS notification popups!
pub struct DesktopNotificationHub {
    req_tx: mpsc::Sender<DesktopNotifyReq>,
    evt_rx: mpsc::Receiver<NotificationReplyEvent>,
}

impl DesktopNotificationHub {
    pub fn spawn(waker: Option<Arc<dyn Fn() + Send + Sync>>) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<DesktopNotifyReq>();
        let (evt_tx, evt_rx) = mpsc::channel::<NotificationReplyEvent>();

        #[cfg(target_os = "linux")]
        {
            let _ = std::thread::Builder::new()
                .name("obsidian-dbus-notify".to_owned())
                .spawn(move || {
                    run_linux_dbus_notify_loop(req_rx, evt_tx, waker);
                });
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (evt_tx, waker);
            let _ = std::thread::Builder::new()
                .name("obsidian-notify-fwd".to_owned())
                .spawn(move || {
                    while let Ok(req) = req_rx.recv() {
                        send_os_notification(req.title, req.body);
                    }
                });
        }

        Self { req_tx, evt_rx }
    }

    pub fn notify(
        &self,
        title: String,
        body: String,
        reply_target: Option<(u64, u64)>,
        reply_placeholder: String,
    ) {
        let _ = self.req_tx.send(DesktopNotifyReq {
            title,
            body,
            reply_target,
            reply_placeholder,
        });
    }

    pub fn poll_events(&self) -> Vec<NotificationReplyEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.evt_rx.try_recv() {
            out.push(ev);
        }
        out
    }
}

#[cfg(target_os = "linux")]
fn run_linux_dbus_notify_loop(
    req_rx: mpsc::Receiver<DesktopNotifyReq>,
    evt_tx: mpsc::Sender<NotificationReplyEvent>,
    waker: Option<Arc<dyn Fn() + Send + Sync>>,
) {
    use dbus::arg::{RefArg, Variant};
    use dbus::blocking::Connection;
    use dbus::message::MatchRule;
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::Duration;

    let Ok(conn) = Connection::new_session() else {
        while let Ok(req) = req_rx.recv() {
            send_os_notification(req.title, req.body);
        }
        return;
    };

    let targets: Arc<Mutex<HashMap<u32, (u64, u64)>>> = Arc::new(Mutex::new(HashMap::new()));

    // Listen for KDE / freedesktop.org inline replies (`NotificationReplied(u32, String)`)
    let mut reply_rule = MatchRule::new_signal("org.freedesktop.Notifications", "NotificationReplied");
    reply_rule.path = Some("/org/freedesktop/Notifications".into());
    {
        let targets_c = Arc::clone(&targets);
        let tx_c = evt_tx.clone();
        let waker_c = waker.clone();
        let _ = conn.add_match(reply_rule, move |_: (), _conn, msg| {
            if let (Some(nid), Some(text)) = msg.get2::<u32, String>() {
                let target = targets_c.lock().ok().and_then(|mut m| m.remove(&nid));
                let trimmed = text.trim().to_owned();
                if let Some((account_id, chat_id)) = target {
                    if !trimmed.is_empty() {
                        let _ = tx_c.send(NotificationReplyEvent::InlineReply {
                            account_id,
                            chat_id,
                            text: trimmed,
                        });
                        if let Some(w) = &waker_c {
                            w();
                        }
                    }
                }
            }
            true
        });
    }

    // Listen for notification click / "default" open action (`ActionInvoked(u32, String)`)
    let mut action_rule = MatchRule::new_signal("org.freedesktop.Notifications", "ActionInvoked");
    action_rule.path = Some("/org/freedesktop/Notifications".into());
    {
        let targets_c = Arc::clone(&targets);
        let tx_c = evt_tx.clone();
        let waker_c = waker.clone();
        let _ = conn.add_match(action_rule, move |_: (), _conn, msg| {
            if let (Some(nid), Some(action)) = msg.get2::<u32, String>() {
                if action == "default" {
                    let target = targets_c.lock().ok().and_then(|m| m.get(&nid).copied());
                    if let Some((account_id, chat_id)) = target {
                        let _ = tx_c.send(NotificationReplyEvent::OpenChat {
                            account_id,
                            chat_id,
                        });
                        if let Some(w) = &waker_c {
                            w();
                        }
                    }
                }
            }
            true
        });
    }

    // Clean up closed notification IDs
    let mut closed_rule = MatchRule::new_signal("org.freedesktop.Notifications", "NotificationClosed");
    closed_rule.path = Some("/org/freedesktop/Notifications".into());
    {
        let targets_c = Arc::clone(&targets);
        let _ = conn.add_match(closed_rule, move |_: (), _conn, msg| {
            if let Some(nid) = msg.get1::<u32>() {
                if let Ok(mut map) = targets_c.lock() {
                    map.remove(&nid);
                }
            }
            true
        });
    }

    let icon_str = linux_desktop_icon_png_path()
        .filter(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "obsidian-chat".to_owned());

    loop {
        let mut disconnected = false;
        loop {
            match req_rx.try_recv() {
                Ok(req) => {
                    let proxy = conn.with_proxy(
                        "org.freedesktop.Notifications",
                        "/org/freedesktop/Notifications",
                        Duration::from_millis(1200),
                    );
                    let actions: Vec<&str> = if req.reply_target.is_some() {
                        vec!["default", "Open", "inline-reply", "Reply"]
                    } else {
                        vec!["default", "Open"]
                    };
                    let mut hints: HashMap<&str, Variant<Box<dyn RefArg>>> = HashMap::new();
                    hints.insert(
                        "desktop-entry",
                        Variant(Box::new("obsidian-chat".to_owned())),
                    );
                    hints.insert("category", Variant(Box::new("im.received".to_owned())));
                    if req.reply_target.is_some() {
                        hints.insert(
                            "x-kde-reply-placeholder-text",
                            Variant(Box::new(req.reply_placeholder.clone())),
                        );
                    }
                    let res: Result<(u32,), dbus::Error> = proxy.method_call(
                        "org.freedesktop.Notifications",
                        "Notify",
                        (
                            "Obsidian Chat",
                            0u32,
                            icon_str.as_str(),
                            req.title.as_str(),
                            req.body.as_str(),
                            actions,
                            hints,
                            6000i32,
                        ),
                    );
                    match res {
                        Ok((nid,)) => {
                            if let Some(target) = req.reply_target {
                                if let Ok(mut map) = targets.lock() {
                                    if map.len() > 64 {
                                        map.clear();
                                    }
                                    map.insert(nid, target);
                                }
                            }
                        }
                        Err(_) => {
                            send_os_notification(req.title, req.body);
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if disconnected {
            break;
        }
        let _ = conn.process(Duration::from_millis(90));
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

/// Plays a selectable per-account notification sound tone on a background thread.
pub fn play_notification_tone(tone: crate::model::NotificationTone) {
    use crate::model::NotificationTone;
    if matches!(tone, NotificationTone::Silent) {
        return;
    }
    #[cfg(target_os = "android")]
    {
        let _ = tone;
        return;
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = std::thread::Builder::new()
            .name("obsidian-os-sound".to_owned())
            .spawn(move || {
                #[cfg(target_os = "linux")]
                {
                    let sounds: &[&str] = match tone {
                        NotificationTone::Default => &[
                            "/usr/share/sounds/freedesktop/stereo/message-new-instant.oga",
                            "/usr/share/sounds/freedesktop/stereo/message.oga",
                            "/usr/share/sounds/ocean/stereo/message-new-instant.oga",
                        ],
                        NotificationTone::Chime => &[
                            "/usr/share/sounds/freedesktop/stereo/complete.oga",
                            "/usr/share/sounds/ocean/stereo/outcome-success.oga",
                            "/usr/share/sounds/freedesktop/stereo/bell.oga",
                        ],
                        NotificationTone::Ping => &[
                            "/usr/share/sounds/freedesktop/stereo/bell.oga",
                            "/usr/share/sounds/ocean/stereo/bell.oga",
                            "/usr/share/sounds/freedesktop/stereo/dialog-information.oga",
                        ],
                        NotificationTone::Soft => &[
                            "/usr/share/sounds/freedesktop/stereo/message.oga",
                            "/usr/share/sounds/freedesktop/stereo/dialog-information.oga",
                            "/usr/share/sounds/ocean/stereo/message-new-instant.oga",
                        ],
                        NotificationTone::Silent => return,
                    };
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
                    let event_id = match tone {
                        NotificationTone::Chime => "complete",
                        NotificationTone::Ping => "bell",
                        NotificationTone::Soft => "dialog-information",
                        _ => "message-new-instant",
                    };
                    let _ = std::process::Command::new("canberra-gtk-play")
                        .args(["-i", event_id])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
                #[cfg(target_os = "macos")]
                {
                    let sound_file = match tone {
                        NotificationTone::Chime => "/System/Library/Sounds/Hero.aiff",
                        NotificationTone::Ping => "/System/Library/Sounds/Ping.aiff",
                        NotificationTone::Soft => "/System/Library/Sounds/Pop.aiff",
                        _ => "/System/Library/Sounds/Glass.aiff",
                    };
                    let _ = std::process::Command::new("afplay")
                        .arg(sound_file)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
                #[cfg(target_os = "windows")]
                {
                    let sys_snd = match tone {
                        NotificationTone::Chime => "Exclamation",
                        NotificationTone::Ping => "Beep",
                        NotificationTone::Soft => "Question",
                        _ => "Asterisk",
                    };
                    let cmd = format!("[System.Media.SystemSounds]::{sys_snd}.Play()");
                    let _ = std::process::Command::new("powershell")
                        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &cmd])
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

/// Records real microphone voice messages as WhatsApp-native OGG Opus files.
#[derive(Default)]
pub struct VoiceRecorder {
    #[cfg(not(target_os = "android"))]
    child: Option<std::process::Child>,
    #[cfg(not(target_os = "android"))]
    output_path: Option<PathBuf>,
    started_at: Option<std::time::Instant>,
}

impl VoiceRecorder {
    pub fn is_recording(&self) -> bool {
        self.started_at.is_some()
    }

    pub fn elapsed_secs(&self) -> u32 {
        self.started_at
            .map(|t| t.elapsed().as_secs() as u32)
            .unwrap_or(0)
    }

    /// Generates smooth animated waveform bars while recording.
    pub fn live_bars(&self) -> Vec<u8> {
        let elapsed_ms = self
            .started_at
            .map(|t| t.elapsed().as_millis() as u64)
            .unwrap_or(0);
        let phase = (elapsed_ms / 110) as usize;
        (0..28)
            .map(|i| {
                let v = (((i + phase) * 37) % 100) as f32 * 0.0628;
                let amp = (v.sin().abs() * 0.65 + (v * 2.1).cos().abs() * 0.35).clamp(0.18, 0.96);
                (amp * 92.0) as u8
            })
            .collect()
    }

    pub fn start(&mut self) -> Result<(), String> {
        self.cancel();
        #[cfg(target_os = "android")]
        {
            Err("Microphone recording is available on desktop builds.".to_owned())
        }
        #[cfg(not(target_os = "android"))]
        {
            let dir = crate::model::app_data_dir().join("voice_recordings");
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("Could not prepare recordings folder: {e}"))?;
            let ts = chrono::Utc::now().timestamp_millis();
            let out_path = dir.join(format!("voice_{ts}.ogg"));
            let out_str = out_path.to_string_lossy().to_string();

            #[cfg(target_os = "linux")]
            let attempts: &[(&str, Vec<String>)] = &[
                (
                    "ffmpeg",
                    vec![
                        "-y".into(),
                        "-loglevel".into(),
                        "error".into(),
                        "-f".into(),
                        "pulse".into(),
                        "-i".into(),
                        "default".into(),
                        "-ac".into(),
                        "1".into(),
                        "-ar".into(),
                        "16000".into(),
                        "-c:a".into(),
                        "libopus".into(),
                        "-b:a".into(),
                        "24k".into(),
                        out_str.clone(),
                    ],
                ),
                (
                    "ffmpeg",
                    vec![
                        "-y".into(),
                        "-loglevel".into(),
                        "error".into(),
                        "-f".into(),
                        "alsa".into(),
                        "-i".into(),
                        "default".into(),
                        "-ac".into(),
                        "1".into(),
                        "-ar".into(),
                        "16000".into(),
                        "-c:a".into(),
                        "libopus".into(),
                        "-b:a".into(),
                        "24k".into(),
                        out_str.clone(),
                    ],
                ),
            ];
            #[cfg(target_os = "macos")]
            let attempts: &[(&str, Vec<String>)] = &[(
                "ffmpeg",
                vec![
                    "-y".into(),
                    "-loglevel".into(),
                    "error".into(),
                    "-f".into(),
                    "avfoundation".into(),
                    "-i".into(),
                    ":0".into(),
                    "-ac".into(),
                    "1".into(),
                    "-ar".into(),
                    "16000".into(),
                    "-c:a".into(),
                    "libopus".into(),
                    "-b:a".into(),
                    "24k".into(),
                    out_str.clone(),
                ],
            )];
            #[cfg(target_os = "windows")]
            let attempts: &[(&str, Vec<String>)] = &[(
                "ffmpeg",
                vec![
                    "-y".into(),
                    "-loglevel".into(),
                    "error".into(),
                    "-f".into(),
                    "dshow".into(),
                    "-i".into(),
                    "audio=default".into(),
                    "-ac".into(),
                    "1".into(),
                    "-ar".into(),
                    "16000".into(),
                    "-c:a".into(),
                    "libopus".into(),
                    "-b:a".into(),
                    "24k".into(),
                    out_str.clone(),
                ],
            )];

            for (bin, args) in attempts {
                let mut cmd = std::process::Command::new(bin);
                cmd.args(args)
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null());
                if let Ok(mut child) = cmd.spawn() {
                    // Verify ffmpeg didn't immediately fail (e.g. bad input device)
                    std::thread::sleep(std::time::Duration::from_millis(90));
                    if matches!(child.try_wait(), Ok(None)) {
                        self.child = Some(child);
                        self.output_path = Some(out_path);
                        self.started_at = Some(std::time::Instant::now());
                        return Ok(());
                    }
                    let _ = child.wait();
                }
            }
            let _ = std::fs::remove_file(&out_path);
            Err("Could not start microphone recording (make sure ffmpeg and a microphone are available).".to_owned())
        }
    }

    /// Gracefully stops recording so OGG Opus headers flush cleanly, returning `(path, duration_secs, bars)`.
    pub fn stop(&mut self) -> Option<(PathBuf, u32, Vec<u8>)> {
        let dur = self.elapsed_secs().max(1);
        let bars = self.live_bars();
        self.started_at = None;
        #[cfg(target_os = "android")]
        {
            let _ = (dur, bars);
            None
        }
        #[cfg(not(target_os = "android"))]
        {
            if let Some(mut ch) = self.child.take() {
                if let Some(mut stdin) = ch.stdin.take() {
                    use std::io::Write;
                    let _ = stdin.write_all(b"q\n");
                    let _ = stdin.flush();
                }
                for _ in 0..24 {
                    if matches!(ch.try_wait(), Ok(Some(_))) {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(35));
                }
                if matches!(ch.try_wait(), Ok(None)) {
                    let _ = ch.kill();
                    let _ = ch.wait();
                }
            }
            let path = self.output_path.take()?;
            let ok = std::fs::metadata(&path)
                .map(|m| m.len() > 128)
                .unwrap_or(false);
            if ok {
                Some((path, dur, bars))
            } else {
                let _ = std::fs::remove_file(&path);
                None
            }
        }
    }

    pub fn cancel(&mut self) {
        self.started_at = None;
        #[cfg(not(target_os = "android"))]
        {
            if let Some(mut ch) = self.child.take() {
                let _ = ch.kill();
                let _ = ch.wait();
            }
            if let Some(path) = self.output_path.take() {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

impl Drop for VoiceRecorder {
    fn drop(&mut self) {
        self.cancel();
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

#[derive(Clone, Debug)]
pub struct LinkPreview {
    pub url: String,
    pub domain: String,
    pub title: String,
    pub description: Option<String>,
}

fn extract_domain(url: &str) -> String {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    host.strip_prefix("www.").unwrap_or(host).to_owned()
}

fn decode_html_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

fn extract_meta_content(html: &str, key: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let needle = key.to_ascii_lowercase();
    let mut search_from = 0usize;
    while let Some(rel) = lower[search_from..].find("<meta") {
        let tag_start = search_from + rel;
        let Some(tag_end_rel) = lower[tag_start..].find('>') else {
            break;
        };
        let tag_end = tag_start + tag_end_rel + 1;
        let tag_l = &lower[tag_start..tag_end];
        let tag_orig = &html[tag_start..tag_end];
        if tag_l.contains(&needle) {
            if let Some(c_pos) = tag_l.find("content=") {
                let after = &tag_orig[c_pos + 8..];
                let quote = after.chars().next()?;
                if quote == '"' || quote == '\'' {
                    let inner = &after[1..];
                    if let Some(end_q) = inner.find(quote) {
                        let val = decode_html_entities(inner[..end_q].trim());
                        if !val.is_empty() {
                            return Some(val);
                        }
                    }
                }
            }
        }
        search_from = tag_end;
    }
    None
}

fn extract_html_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let open_end = lower[start..].find('>')? + start + 1;
    let close = lower[open_end..].find("</title>")? + open_end;
    let raw = html[open_end..close].trim();
    let cleaned = decode_html_entities(&raw.split_whitespace().collect::<Vec<_>>().join(" "));
    (!cleaned.is_empty()).then_some(cleaned)
}

/// Fetches a lightweight OpenGraph / HTML title preview for a shared URL (safe 3s timeout, 96KB cap).
pub fn fetch_link_preview_sync(url: &str) -> Option<LinkPreview> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return None;
    }
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(3)))
        .build();
    let agent: ureq::Agent = config.into();
    let mut resp = agent
        .get(url)
        .header("User-Agent", "Mozilla/5.0 (compatible; ObsidianChat/1.3)")
        .header("Accept", "text/html,application/xhtml+xml")
        .call()
        .ok()?;
    let ctype = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !ctype.is_empty() && !ctype.to_ascii_lowercase().contains("html") {
        return None;
    }
    use std::io::Read;
    let mut buf = Vec::with_capacity(16384);
    let _ = resp.body_mut().as_reader().take(96 * 1024).read_to_end(&mut buf);
    let html = String::from_utf8_lossy(&buf);
    let title = extract_meta_content(&html, "og:title")
        .or_else(|| extract_meta_content(&html, "twitter:title"))
        .or_else(|| extract_html_title(&html))?;
    let description = extract_meta_content(&html, "og:description")
        .or_else(|| extract_meta_content(&html, "name=\"description\""))
        .or_else(|| extract_meta_content(&html, "name='description'"))
        .map(|d| d.chars().take(140).collect());
    Some(LinkPreview {
        url: url.to_owned(),
        domain: extract_domain(url),
        title: title.chars().take(90).collect(),
        description,
    })
}

#[cfg(test)]
mod link_preview_tests {
    use super::*;

    #[test]
    fn extracts_og_and_title() {
        let html = r#"<html><head>
            <meta property="og:title" content="Obsidian Chat &amp; Notes">
            <meta property="og:description" content="Fast native messaging.">
            <title>Fallback</title>
        </head></html>"#;
        assert_eq!(
            extract_meta_content(html, "og:title").as_deref(),
            Some("Obsidian Chat & Notes")
        );
        assert_eq!(
            extract_meta_content(html, "og:description").as_deref(),
            Some("Fast native messaging.")
        );
        assert_eq!(extract_html_title(html).as_deref(), Some("Fallback"));
        assert_eq!(extract_domain("https://www.github.com/org/repo"), "github.com");
    }
}
