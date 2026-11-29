use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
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
            Self::NotSignedIn => "Not signed in",
            Self::SignedInSaved => "Session saved",
            Self::Running { .. } => "Running",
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
        .join("teams_profiles")
        .join(format!("account_{account_id}"))
}

pub fn has_saved_teams_session(account_id: u64) -> bool {
    let dir = teams_profile_dir(account_id);
    if !dir.is_dir() {
        return false;
    }
    let candidates = [
        dir.join("Default").join("Cookies"),
        dir.join("Default").join("Network").join("Cookies"),
        dir.join("Default").join("Local Storage"),
        dir.join("Default").join("IndexedDB"),
        dir.join("Local State"),
    ];
    candidates.iter().any(|p| p.exists())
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

pub fn detect_webapp_browser() -> Option<(&'static str, PathBuf)> {
    #[cfg(target_os = "windows")]
    {
        let roots: Vec<PathBuf> = [
            std::env::var_os("PROGRAMFILES"),
            std::env::var_os("PROGRAMFILES(X86)"),
            std::env::var_os("LOCALAPPDATA"),
        ]
        .into_iter()
        .flatten()
        .map(PathBuf::from)
        .collect();
        let rels: &[(&str, &str)] = &[
            ("Google Chrome", r"Google\Chrome\Application\chrome.exe"),
            ("Microsoft Edge", r"Microsoft\Edge\Application\msedge.exe"),
            ("Brave", r"BraveSoftware\Brave-Browser\Application\brave.exe"),
            ("Vivaldi", r"Vivaldi\Application\vivaldi.exe"),
        ];
        for (label, rel) in rels {
            for root in &roots {
                let full = root.join(rel);
                if full.is_file() {
                    return Some((label, full));
                }
            }
        }
        return None;
    }

    #[cfg(target_os = "macos")]
    {
        let apps: &[(&str, &str)] = &[
            ("Google Chrome", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
            ("Microsoft Edge", "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"),
            ("Brave", "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser"),
            ("Chromium", "/Applications/Chromium.app/Contents/MacOS/Chromium"),
            ("Vivaldi", "/Applications/Vivaldi.app/Contents/MacOS/Vivaldi"),
        ];
        for (label, path) in apps {
            let p = PathBuf::from(path);
            if p.is_file() {
                return Some((label, p));
            }
        }
        return None;
    }

    #[cfg(target_os = "android")]
    {
        return None;
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "android")))]
    {
        let candidates: &[(&str, &str)] = &[
            ("Google Chrome", "google-chrome-stable"),
            ("Google Chrome", "google-chrome"),
            ("Chromium", "chromium"),
            ("Chromium", "chromium-browser"),
            ("Microsoft Edge", "microsoft-edge-stable"),
            ("Microsoft Edge", "microsoft-edge"),
            ("Brave", "brave-browser"),
            ("Vivaldi", "vivaldi-stable"),
            ("Vivaldi", "vivaldi"),
        ];

        let path_var = std::env::var_os("PATH").unwrap_or_default();
        let dirs: Vec<PathBuf> = std::env::split_paths(&path_var).collect();

        for (label, bin) in candidates {
            for dir in &dirs {
                let full = dir.join(bin);
                if full.is_file() {
                    return Some((label, full));
                }
            }
            let usr_bin = PathBuf::from("/usr/bin").join(bin);
            if usr_bin.is_file() {
                return Some((label, usr_bin));
            }
        }
        None
    }
}

#[derive(Default)]
pub struct TeamsManager {
    children: HashMap<u64, (Child, String)>,
    last_error: HashMap<u64, String>,
    saved_cache: RefCell<HashMap<u64, (bool, Instant)>>,
}

impl TeamsManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn poll(&mut self) {
        let mut exited = Vec::new();
        for (&account_id, (child, _)) in &mut self.children {
            match child.try_wait() {
                Ok(Some(_)) | Err(_) => exited.push(account_id),
                Ok(None) => {}
            }
        }
        for id in exited {
            self.children.remove(&id);
            self.saved_cache.borrow_mut().remove(&id);
        }
    }

    pub fn status(&self, account_id: u64) -> TeamsStatus {
        if let Some((_, engine)) = self.children.get(&account_id) {
            return TeamsStatus::Running {
                engine: engine.clone(),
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

    pub fn launch(
        &mut self,
        account_id: u64,
        raw_url: &str,
        dark_mode: bool,
    ) -> Result<String, String> {
        let url = normalize_teams_url(raw_url);
        let profile_dir = teams_profile_dir(account_id);
        if let Err(e) = std::fs::create_dir_all(&profile_dir) {
            let msg = format!("Could not prepare Teams profile folder: {e}");
            self.last_error.insert(account_id, msg.clone());
            return Err(msg);
        }

        if let Some((engine_label, bin_path)) = detect_webapp_browser() {
            let mut cmd = Command::new(&bin_path);
            cmd.arg(format!("--app={url}"))
                .arg(format!("--user-data-dir={}", profile_dir.display()))
                .arg(format!("--class=obsidian-teams-{account_id}"))
                .arg("--no-first-run")
                .arg("--no-default-browser-check")
                .arg("--disable-features=Translate")
                .arg("--window-size=1180,760");

            // On Linux Wayland desktops (e.g., KDE Plasma 6) where XWayland (`DISPLAY`) is active,
            // Chromium's native Wayland Ozone backend can break Ctrl+V / clipboard paste into
            // isolated `--app` password fields. Using X11/XWayland ensures KDE Klipper and
            // password managers paste cleanly with Ctrl+V and right-click Paste.
            #[cfg(target_os = "linux")]
            if std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty()) {
                cmd.arg("--ozone-platform=x11");
            }

            if dark_mode {
                cmd.arg("--force-dark-mode")
                    .arg("--enable-features=WebUIDarkMode");
            }

            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());

            match cmd.spawn() {
                Ok(child) => {
                    self.last_error.remove(&account_id);
                    let engine = format!("{engine_label} App Mode");
                    self.children.insert(account_id, (child, engine.clone()));
                    return Ok(engine);
                }
                Err(e) => {
                    let msg = format!("Could not launch {engine_label}: {e}");
                    self.last_error.insert(account_id, msg.clone());
                    return Err(msg);
                }
            }
        }

        #[cfg(target_os = "android")]
        {
            if crate::android_bridge::open_url(&url) {
                self.last_error.remove(&account_id);
                return Ok("Android Browser".to_owned());
            }
            let msg = format!("Could not open {url} on Android");
            self.last_error.insert(account_id, msg.clone());
            return Err(msg);
        }

        #[cfg(not(target_os = "android"))]
        let spawn_res = {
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
        #[cfg(not(target_os = "android"))]
        match spawn_res {
            Ok(child) => {
                self.last_error.remove(&account_id);
                let engine = "System Browser".to_owned();
                self.children.insert(account_id, (child, engine.clone()));
                Ok(engine)
            }
            Err(e) => {
                let msg = format!("Could not open {url}: {e}");
                self.last_error.insert(account_id, msg.clone());
                Err(msg)
            }
        }
    }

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

    pub fn stop(&mut self, account_id: u64) {
        self.saved_cache.borrow_mut().remove(&account_id);
        if let Some((mut child, _)) = self.children.remove(&account_id) {
            let _ = child.kill();
            let _ = child.wait();
        }
        #[cfg(target_os = "linux")]
        {
            let marker = format!("teams_profiles/account_{account_id}");
            let _ = Command::new("pkill")
                .arg("-f")
                .arg(&marker)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }

    pub fn reload(
        &mut self,
        account_id: u64,
        raw_url: &str,
        dark_mode: bool,
    ) -> Result<String, String> {
        self.stop(account_id);
        self.launch(account_id, raw_url, dark_mode)
    }

    pub fn logout_and_wipe(&mut self, account_id: u64) {
        self.stop(account_id);
        self.last_error.remove(&account_id);
        let dir = teams_profile_dir(account_id);
        if dir.exists() {
            let _ = std::fs::remove_dir_all(&dir);
        }
        self.saved_cache
            .borrow_mut()
            .insert(account_id, (false, Instant::now()));
    }
}
