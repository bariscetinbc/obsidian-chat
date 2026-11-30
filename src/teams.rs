use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::model::default_teams_url;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TeamsStatus {
    NotSignedIn,
    SignedInSaved,
    Running { engine: String },
    Error(String),
}

impl TeamsStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::NotSignedIn => "Ready",
            Self::SignedInSaved => "Session saved",
            Self::Running { .. } => "In-App",
            Self::Error(_) => "Error",
        }
    }

    pub fn is_running(&self) -> bool {
        matches!(self, Self::Running { .. })
    }

    pub fn is_signed_in(&self) -> bool {
        matches!(self, Self::Running { .. } | Self::SignedInSaved)
    }
}

pub fn teams_profile_dir(account_id: u64) -> PathBuf {
    crate::model::app_data_dir()
        .join("webview_profiles")
        .join(format!("account_{account_id}"))
}

pub fn has_saved_teams_session(account_id: u64) -> bool {
    let dir = teams_profile_dir(account_id);
    if !dir.is_dir() {
        return false;
    }
    std::fs::read_dir(&dir)
        .ok()
        .is_some_and(|mut it| it.next().is_some())
}

pub fn normalize_teams_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return default_teams_url();
    }
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        trimmed.to_owned()
    } else {
        format!("https://{trimmed}")
    }
}

#[cfg(target_os = "linux")]
fn linux_modern_user_agent() -> &'static str {
    static UA: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    UA.get_or_init(|| {
        // Match the PC's installed Chrome major version when available (fallback 158)
        // so strict sites like Slack and Teams never show an outdated-browser block.
        let mut major = 158u32;
        for bin in [
            "google-chrome-stable",
            "google-chrome",
            "chromium",
            "microsoft-edge-stable",
            "brave-browser",
        ] {
            if let Ok(out) = std::process::Command::new(bin).arg("--version").output() {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout);
                    for tok in s.split_whitespace() {
                        if let Some(first) = tok.split('.').next() {
                            if let Ok(v) = first.parse::<u32>() {
                                if v >= 140 {
                                    major = v;
                                    break;
                                }
                            }
                        }
                    }
                    break;
                }
            }
        }
        format!(
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{major}.0.0.0 Safari/537.36"
        )
    })
}

#[cfg(not(target_os = "android"))]
const DARK_INIT_JS: &str = r#"
(function() {
  try {
    document.documentElement.style.colorScheme = 'dark';
    var style = document.createElement('style');
    style.textContent = '::-webkit-scrollbar { width: 8px; height: 8px; } ::-webkit-scrollbar-track { background: #060b0e; } ::-webkit-scrollbar-thumb { background: #1e2d37; border-radius: 4px; }';
    (document.head || document.documentElement).appendChild(style);
  } catch (_) {}
})();
"#;

#[cfg(not(any(target_os = "android", target_os = "macos")))]
fn parse_proxy_config(raw_setting: &str) -> Option<wry::ProxyConfig> {
    let raw = raw_setting.trim();
    let candidate = if !raw.is_empty() {
        raw.to_owned()
    } else {
        std::env::var("ALL_PROXY")
            .or_else(|_| std::env::var("HTTPS_PROXY"))
            .or_else(|_| std::env::var("https_proxy"))
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())?
    };
    let lower = candidate.to_ascii_lowercase();
    let (is_socks5, rest) = if let Some(r) = lower.strip_prefix("socks5://") {
        (true, &candidate[candidate.len() - r.len()..])
    } else if let Some(r) = lower.strip_prefix("socks5h://") {
        (true, &candidate[candidate.len() - r.len()..])
    } else if let Some(r) = lower.strip_prefix("http://") {
        (false, &candidate[candidate.len() - r.len()..])
    } else if let Some(r) = lower.strip_prefix("https://") {
        (false, &candidate[candidate.len() - r.len()..])
    } else {
        (false, candidate.as_str())
    };
    let host_port = rest.split('/').next()?.trim();
    let host_port = host_port.rsplit('@').next().unwrap_or(host_port);
    let (host, port) = host_port.rsplit_once(':')?;
    if host.is_empty() || port.is_empty() || !port.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let endpoint = wry::ProxyEndpoint {
        host: host.trim_matches(['[', ']']).to_owned(),
        port: port.to_owned(),
    };
    Some(if is_socks5 {
        wry::ProxyConfig::Socks5(endpoint)
    } else {
        wry::ProxyConfig::Http(endpoint)
    })
}

#[cfg(not(target_os = "android"))]
struct EmbeddedSlot {
    webview: wry::WebView,
    _context: wry::WebContext,
    last_bounds: Option<(i32, i32, u32, u32)>,
    visible: bool,
    current_url: String,
}

#[cfg(not(target_os = "android"))]
fn embedded_engine_name() -> &'static str {
    #[cfg(target_os = "linux")]
    {
        "In-App"
    }
    #[cfg(target_os = "windows")]
    {
        "WebView2"
    }
    #[cfg(target_os = "macos")]
    {
        "WKWebView"
    }
}

pub struct TeamsManager {
    #[cfg(not(target_os = "android"))]
    embedded: HashMap<u64, EmbeddedSlot>,
    #[cfg(not(target_os = "android"))]
    pending_nav_tx: std::sync::mpsc::Sender<(u64, String)>,
    #[cfg(not(target_os = "android"))]
    pending_nav_rx: std::sync::mpsc::Receiver<(u64, String)>,
    last_error: HashMap<u64, String>,
    saved_cache: RefCell<HashMap<u64, (bool, Instant)>>,
    active_visible_id: Option<u64>,
}

impl Default for TeamsManager {
    fn default() -> Self {
        Self::new()
    }
}

impl TeamsManager {
    pub fn new() -> Self {
        #[cfg(not(target_os = "android"))]
        let (pending_nav_tx, pending_nav_rx) = std::sync::mpsc::channel();
        Self {
            #[cfg(not(target_os = "android"))]
            embedded: HashMap::new(),
            #[cfg(not(target_os = "android"))]
            pending_nav_tx,
            #[cfg(not(target_os = "android"))]
            pending_nav_rx,
            last_error: HashMap::new(),
            saved_cache: RefCell::new(HashMap::new()),
            active_visible_id: None,
        }
    }

    pub fn poll(&mut self) {
        #[cfg(target_os = "linux")]
        {
            if gtk::is_initialized() {
                while gtk::events_pending() {
                    gtk::main_iteration_do(false);
                }
            }
        }
    }

    pub fn is_any_visible(&self) -> bool {
        self.active_visible_id.is_some()
    }

    pub fn status(&self, account_id: u64) -> TeamsStatus {
        #[cfg(not(target_os = "android"))]
        if self.embedded.contains_key(&account_id) {
            return TeamsStatus::Running {
                engine: embedded_engine_name().to_owned(),
            };
        }
        if let Some(err) = self.last_error.get(&account_id) {
            return TeamsStatus::Error(err.clone());
        }
        let now = Instant::now();
        {
            let cache = self.saved_cache.borrow();
            if let Some(&(saved, ts)) = cache.get(&account_id) {
                if now.duration_since(ts) < Duration::from_secs(5) {
                    return if saved {
                        TeamsStatus::SignedInSaved
                    } else {
                        TeamsStatus::NotSignedIn
                    };
                }
            }
        }
        let saved = has_saved_teams_session(account_id);
        self.saved_cache.borrow_mut().insert(account_id, (saved, now));
        if saved {
            TeamsStatus::SignedInSaved
        } else {
            TeamsStatus::NotSignedIn
        }
    }

    pub fn current_url(&self, account_id: u64) -> Option<String> {
        #[cfg(not(target_os = "android"))]
        if let Some(slot) = self.embedded.get(&account_id) {
            return slot
                .webview
                .url()
                .ok()
                .filter(|u| !u.is_empty())
                .or_else(|| Some(slot.current_url.clone()));
        }
        let _ = account_id;
        None
    }

    /// Synchronizes pure built-in in-window WebViews with the active egui canvas rect.
    /// Every web app opens directly inside Obsidian Chat — zero separate popup windows!
    pub fn sync_embedded(
        &mut self,
        frame: &eframe::Frame,
        ctx: &egui::Context,
        target: Option<(u64, String, egui::Rect)>,
        proxy_url: &str,
    ) {
        #[cfg(target_os = "android")]
        {
            let _ = (frame, ctx, target, proxy_url);
            return;
        }

        #[cfg(not(target_os = "android"))]
        {
            #[cfg(target_os = "macos")]
            let _ = proxy_url;

            while let Ok((acc_id, nav_url)) = self.pending_nav_rx.try_recv() {
                if let Some(slot) = self.embedded.get_mut(&acc_id) {
                    if slot.webview.load_url(&nav_url).is_ok() {
                        slot.current_url = nav_url;
                    }
                }
            }

            let Some((account_id, raw_url, egui_rect)) = target else {
                self.hide_all();
                self.poll();
                return;
            };

            if egui_rect.width() < 24.0 || egui_rect.height() < 24.0 {
                self.hide_all();
                self.poll();
                return;
            }

            // Hide any other account's embedded WebView (keeps its live session warm in memory!)
            for (&other_id, slot) in &mut self.embedded {
                if other_id != account_id && slot.visible {
                    let _ = slot.webview.set_visible(false);
                    slot.visible = false;
                }
            }

            let ppp = ctx.pixels_per_point();
            let x = (egui_rect.left() * ppp).round() as i32;
            let y = (egui_rect.top() * ppp).round() as i32;
            let w = (egui_rect.width() * ppp).round().max(1.0) as u32;
            let h = (egui_rect.height() * ppp).round().max(1.0) as u32;
            let wry_rect = wry::Rect {
                position: wry::dpi::PhysicalPosition::new(x, y).into(),
                size: wry::dpi::PhysicalSize::new(w, h).into(),
            };

            if let Some(slot) = self.embedded.get_mut(&account_id) {
                if slot.last_bounds != Some((x, y, w, h)) {
                    let _ = slot.webview.set_bounds(wry_rect);
                    slot.last_bounds = Some((x, y, w, h));
                }
                if !slot.visible {
                    let _ = slot.webview.set_visible(true);
                    slot.visible = true;
                }
                self.active_visible_id = Some(account_id);
                self.poll();
                return;
            }

            if self.last_error.contains_key(&account_id) {
                self.active_visible_id = None;
                return;
            }

            let url = normalize_teams_url(&raw_url);
            let profile_dir = teams_profile_dir(account_id);
            if let Err(e) = std::fs::create_dir_all(&profile_dir) {
                self.last_error.insert(
                    account_id,
                    format!("Could not prepare isolated app profile folder: {e}"),
                );
                return;
            }

            #[cfg(target_os = "linux")]
            if !gtk::is_initialized() && gtk::init().is_err() {
                self.last_error.insert(
                    account_id,
                    "Could not initialize GTK for embedded web apps.".to_owned(),
                );
                return;
            }

            let mut web_ctx = wry::WebContext::new(Some(profile_dir));
            let nav_tx = self.pending_nav_tx.clone();
            let mut builder = wry::WebViewBuilder::new_with_web_context(&mut web_ctx)
                .with_bounds(wry_rect)
                .with_visible(true)
                .with_autoplay(true)
                .with_clipboard(true)
                .with_background_color((6, 11, 14, 255))
                .with_initialization_script(DARK_INIT_JS)
                .with_new_window_req_handler(move |popup_url, _features| {
                    if popup_url.starts_with("http://") || popup_url.starts_with("https://") {
                        let _ = nav_tx.send((account_id, popup_url));
                    }
                    wry::NewWindowResponse::Deny
                });

            #[cfg(not(target_os = "linux"))]
            {
                builder = builder.with_url(&url);
            }

            #[cfg(target_os = "linux")]
            {
                builder = builder.with_user_agent(linux_modern_user_agent());
            }

            #[cfg(not(target_os = "macos"))]
            if let Some(proxy_cfg) = parse_proxy_config(proxy_url) {
                builder = builder.with_proxy_config(proxy_cfg);
            }

            match builder.build_as_child(frame) {
                Ok(webview) => {
                    // Enable WebRTC, MediaStream, MediaCapabilities, WebAudio/WebGL, and
                    // mic/camera/device-info/notification permissions on Linux WebKitGTK BEFORE
                    // navigating so Microsoft Teams calling initializes cleanly.
                    #[cfg(target_os = "linux")]
                    {
                        use webkit2gtk::{PermissionRequestExt, SettingsExt, WebViewExt};
                        use wry::WebViewExtUnix;

                        let wk = webview.webview();
                        if let Some(settings) = wk.settings() {
                            settings.set_enable_webrtc(true);
                            settings.set_enable_media_stream(true);
                            settings.set_enable_media_capabilities(true);
                            settings.set_enable_media(true);
                            settings.set_enable_mediasource(true);
                            settings.set_enable_encrypted_media(true);
                            settings.set_enable_webaudio(true);
                            settings.set_enable_webgl(true);
                            settings.set_media_playback_allows_inline(true);
                            settings.set_media_playback_requires_user_gesture(false);
                        }
                        wk.connect_permission_request(|_, req| {
                            req.allow();
                            true
                        });
                        let _ = webview.load_url(&url);
                    }

                    self.last_error.remove(&account_id);
                    self.saved_cache.borrow_mut().remove(&account_id);
                    self.embedded.insert(
                        account_id,
                        EmbeddedSlot {
                            webview,
                            _context: web_ctx,
                            last_bounds: Some((x, y, w, h)),
                            visible: true,
                            current_url: url,
                        },
                    );
                    self.active_visible_id = Some(account_id);
                    self.poll();
                }
                Err(err) => {
                    self.last_error.insert(
                        account_id,
                        format!("Could not embed web view inside Obsidian Chat: {err}"),
                    );
                    self.active_visible_id = None;
                }
            }
        }
    }

    pub fn navigate(&mut self, account_id: u64, raw_url: &str) {
        let url = normalize_teams_url(raw_url);
        self.last_error.remove(&account_id);
        #[cfg(not(target_os = "android"))]
        if let Some(slot) = self.embedded.get_mut(&account_id) {
            if slot.webview.load_url(&url).is_ok() {
                slot.current_url = url;
            }
        }
        #[cfg(target_os = "android")]
        {
            let _ = url;
        }
    }

    pub fn go_back(&mut self, account_id: u64) {
        #[cfg(not(target_os = "android"))]
        if let Some(slot) = self.embedded.get(&account_id) {
            let _ = slot.webview.evaluate_script("window.history.back();");
        }
        #[cfg(target_os = "android")]
        let _ = account_id;
    }

    pub fn go_forward(&mut self, account_id: u64) {
        #[cfg(not(target_os = "android"))]
        if let Some(slot) = self.embedded.get(&account_id) {
            let _ = slot.webview.evaluate_script("window.history.forward();");
        }
        #[cfg(target_os = "android")]
        let _ = account_id;
    }

    pub fn reload_embedded(&mut self, account_id: u64) {
        self.last_error.remove(&account_id);
        #[cfg(not(target_os = "android"))]
        if let Some(slot) = self.embedded.get(&account_id) {
            let _ = slot.webview.reload();
        }
    }

    pub fn hide_all(&mut self) {
        #[cfg(not(target_os = "android"))]
        for slot in self.embedded.values_mut() {
            if slot.visible {
                let _ = slot.webview.set_visible(false);
                slot.visible = false;
            }
        }
        self.active_visible_id = None;
    }

    pub fn close_all(&mut self) {
        self.hide_all();
        #[cfg(not(target_os = "android"))]
        self.embedded.clear();
    }

    pub fn stop(&mut self, account_id: u64) {
        self.saved_cache.borrow_mut().remove(&account_id);
        self.last_error.remove(&account_id);
        #[cfg(not(target_os = "android"))]
        if let Some(slot) = self.embedded.remove(&account_id) {
            let _ = slot.webview.set_visible(false);
        }
        if self.active_visible_id == Some(account_id) {
            self.active_visible_id = None;
        }
    }

    pub fn logout_and_wipe(&mut self, account_id: u64) {
        self.stop(account_id);
        for folder in ["webview_profiles", "chrome_profiles", "teams_profiles"] {
            let dir = crate::model::app_data_dir()
                .join(folder)
                .join(format!("account_{account_id}"));
            if dir.exists() {
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
        self.saved_cache
            .borrow_mut()
            .insert(account_id, (false, Instant::now()));
    }

    /// Opens an explicit external web link (such as the GitHub release page) in the OS browser.
    pub fn open_in_system_browser(&self, raw_url: &str) -> Result<(), String> {
        let url = normalize_teams_url(raw_url);
        #[cfg(target_os = "android")]
        {
            return if crate::android_bridge::open_url(&url) {
                Ok(())
            } else {
                Err(format!("Could not open {url} on Android"))
            };
        }
        #[cfg(not(target_os = "android"))]
        {
            use std::process::{Command, Stdio};
            let res = {
                #[cfg(target_os = "windows")]
                {
                    Command::new("cmd")
                        .args(["/C", "start", "", &url])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                }
                #[cfg(target_os = "macos")]
                {
                    Command::new("open")
                        .arg(&url)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                }
                #[cfg(not(any(target_os = "windows", target_os = "macos")))]
                {
                    Command::new("xdg-open")
                        .arg(&url)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                }
            };
            res.map(|_| ()).map_err(|e| format!("Could not open {url}: {e}"))
        }
    }
}

impl Drop for TeamsManager {
    fn drop(&mut self) {
        self.close_all();
    }
}
