use std::collections::HashMap;

use chrono::Local;
use egui::Color32;
use serde::{Deserialize, Serialize};

use crate::theme::{BubbleStyle, ThemeMode};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MainView {
    #[default]
    Chats,
    Calls,
    AccountsGrid,
    Settings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChatFilter {
    #[default]
    All,
    Unread,
    Private,
    Favorites,
    Groups,
    Starred,
    Archived,
}

impl ChatFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Unread => "Unread",
            Self::Private => "Private",
            Self::Favorites => "Favorites",
            Self::Groups => "Groups",
            Self::Starred => "Starred",
            Self::Archived => "Archived",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsSection {
    #[default]
    Accounts,
    Appearance,
    Notifications,
    SystemStartup,
    LanguageDownloads,
    NetworkPrivacy,
    Permissions,
    Customizations,
    Performance,
    DiagnosticsAbout,
}

impl SettingsSection {
    pub fn all() -> &'static [Self] {
        &[
            Self::Accounts,
            Self::Appearance,
            Self::Notifications,
            Self::SystemStartup,
            Self::LanguageDownloads,
            Self::NetworkPrivacy,
            Self::Permissions,
            Self::Customizations,
            Self::Performance,
            Self::DiagnosticsAbout,
        ]
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Accounts => "Accounts",
            Self::Appearance => "Appearance",
            Self::Notifications => "Notifications",
            Self::SystemStartup => "System & Startup",
            Self::LanguageDownloads => "Language & Downloads",
            Self::NetworkPrivacy => "Network & Privacy",
            Self::Permissions => "Permissions",
            Self::Customizations => "Customizations",
            Self::Performance => "Performance",
            Self::DiagnosticsAbout => "Diagnostics & About",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Accounts => "Manage isolated profiles, colors, mute state, and active sessions.",
            Self::Appearance => "Obsidian dark depth, bubbles, sidebar, zoom, and floating monitor.",
            Self::Notifications => "Desktop alerts, previews, sound, and quiet hours.",
            Self::SystemStartup => "Autostart, system tray behavior, and background execution.",
            Self::LanguageDownloads => "Interface locale, spell checker, custom dictionary, and downloads.",
            Self::NetworkPrivacy => "Proxy routing, app lock passcode, and privacy controls.",
            Self::Permissions => "Control camera, microphone, clipboard, and media access.",
            Self::Customizations => "Inject custom CSS, JavaScript snippets, and user-agent rules.",
            Self::Performance => "Hardware acceleration, auto-suspend, and profile resource monitor.",
            Self::DiagnosticsAbout => "Environment summary, activity logs, crash reports, and updates.",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FloatingPanelMode {
    #[default]
    Always,
    WhenHidden,
    OnDemand,
}

impl FloatingPanelMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Always => "Always visible",
            Self::WhenHidden => "When main window is hidden",
            Self::OnDemand => "On demand only",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrayIconStyle {
    #[default]
    Default,
    SymbolicLight,
    SymbolicDark,
}

impl TrayIconStyle {
    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Color badge",
            Self::SymbolicLight => "Symbolic light",
            Self::SymbolicDark => "Symbolic dark",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownloadBehavior {
    #[default]
    AutoSave,
    AskWhereToSave,
}

impl DownloadBehavior {
    pub fn label(self) -> &'static str {
        match self {
            Self::AutoSave => "Save directly to folder",
            Self::AskWhereToSave => "Ask where to save each file",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProxyType {
    #[default]
    None,
    Http,
    Socks5,
}

impl ProxyType {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "No proxy (direct)",
            Self::Http => "HTTP / HTTPS proxy",
            Self::Socks5 => "SOCKS5 proxy",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppSettings {
    // Appearance
    pub theme: ThemeMode,
    pub darkness_depth: f32,
    pub bubble_style: BubbleStyle,
    pub show_account_rail: bool,
    pub show_chat_sidebar: bool,
    pub show_menu_bar: bool,
    pub integrated_account_selector: bool,
    pub zoom_percent: u16,
    pub show_composer_hints: bool,

    // Floating Monitoring Panel (ZapZap)
    pub floating_panel_enabled: bool,
    pub floating_panel_mode: FloatingPanelMode,
    pub floating_panel_on_top: bool,
    pub floating_panel_lock_pos: bool,

    // Notifications (ZapZap)
    pub notifications_enabled: bool,
    pub notify_show_photo: bool,
    pub notify_show_name: bool,
    pub notify_show_preview: bool,
    pub notify_hide_when_locked: bool,
    pub notification_sound: bool,
    pub global_mute: bool,
    pub quiet_hours_enabled: bool,
    pub quiet_hours_start: String,
    pub quiet_hours_end: String,

    // System & Startup (ZapZap)
    pub start_with_system: bool,
    pub start_minimized: bool,
    pub keep_in_background: bool,
    pub show_tray_icon: bool,
    pub tray_icon_style: TrayIconStyle,

    // Language & Downloads (ZapZap)
    pub language: String,
    pub spellcheck_enabled: bool,
    pub spellcheck_languages: Vec<String>,
    pub custom_dictionary: Vec<String>,
    pub download_folder: String,
    pub download_behavior: DownloadBehavior,

    // Network & Privacy (ZapZap)
    pub proxy_type: ProxyType,
    pub proxy_host: String,
    pub proxy_port: String,
    pub proxy_user: String,
    pub proxy_pass: String,
    pub app_lock_enabled: bool,
    pub app_lock_pin: String,
    pub send_read_receipts: bool,
    pub show_typing_indicator: bool,
    pub blur_when_unfocused: bool,

    // Permissions (ZapZap)
    pub perm_camera: bool,
    pub perm_microphone: bool,
    pub perm_notifications: bool,
    pub perm_geolocation: bool,
    pub perm_clipboard: bool,
    pub perm_autoplay: bool,

    // Advanced Customizations (ZapZap)
    pub custom_css_enabled: bool,
    pub global_custom_css: String,
    pub custom_js_enabled: bool,
    pub global_custom_js: String,
    pub custom_user_agent: String,

    // Performance & Experimental (ZapZap)
    pub hardware_acceleration: bool,
    pub auto_suspend_enabled: bool,
    pub auto_suspend_minutes: u32,
    pub crash_prompts_enabled: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Obsidian,
            darkness_depth: 0.72,
            bubble_style: BubbleStyle::Classic,
            show_account_rail: true,
            show_chat_sidebar: true,
            show_menu_bar: false,
            integrated_account_selector: false,
            zoom_percent: 100,
            show_composer_hints: true,

            floating_panel_enabled: true,
            floating_panel_mode: FloatingPanelMode::OnDemand,
            floating_panel_on_top: true,
            floating_panel_lock_pos: false,

            notifications_enabled: true,
            notify_show_photo: true,
            notify_show_name: true,
            notify_show_preview: true,
            notify_hide_when_locked: true,
            notification_sound: true,
            global_mute: false,
            quiet_hours_enabled: false,
            quiet_hours_start: "23:00".to_owned(),
            quiet_hours_end: "07:30".to_owned(),

            start_with_system: false,
            start_minimized: false,
            keep_in_background: true,
            show_tray_icon: true,
            tray_icon_style: TrayIconStyle::Default,

            language: "English (US)".to_owned(),
            spellcheck_enabled: true,
            spellcheck_languages: vec!["en_US".to_owned()],
            custom_dictionary: vec![
                "obsidian".to_owned(),
                "zapfast".to_owned(),
                "zapzap".to_owned(),
                "wayland".to_owned(),
                "flatpak".to_owned(),
            ],
            download_folder: "~/Downloads/ObsidianChat".to_owned(),
            download_behavior: DownloadBehavior::AutoSave,

            proxy_type: ProxyType::None,
            proxy_host: "127.0.0.1".to_owned(),
            proxy_port: "8080".to_owned(),
            proxy_user: String::new(),
            proxy_pass: String::new(),
            app_lock_enabled: false,
            app_lock_pin: "1234".to_owned(),
            send_read_receipts: true,
            show_typing_indicator: true,
            blur_when_unfocused: false,

            perm_camera: true,
            perm_microphone: true,
            perm_notifications: true,
            perm_geolocation: false,
            perm_clipboard: true,
            perm_autoplay: true,

            custom_css_enabled: false,
            global_custom_css: "/* Applied to message surfaces */\n.chat-canvas { background: #040709; }\n.bubble-out { background: #003b30; }".to_owned(),
            custom_js_enabled: false,
            global_custom_js: "// Executed on profile session start\nconsole.info('Obsidian session active');".to_owned(),
            custom_user_agent: concat!("ObsidianChat/", env!("CARGO_PKG_VERSION"), " (Native)").to_owned(),

            hardware_acceleration: true,
            auto_suspend_enabled: true,
            auto_suspend_minutes: 20,
            crash_prompts_enabled: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeliveryStatus {
    Sent,
    Delivered,
    Read,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DocAttachment {
    pub filename: String,
    pub meta: String,
    pub size_bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoiceNote {
    pub duration_secs: u32,
    pub bars: Vec<u8>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QuotedReply {
    pub author: String,
    pub preview: String,
    pub accent_seed: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LinkPreview {
    pub domain: String,
    pub title: String,
    pub description: String,
    pub url: String,
    pub accent_rgb: [u8; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Message {
    pub id: u64,
    #[serde(default)]
    pub wa_id: Option<String>,
    pub sender: String,
    pub outgoing: bool,
    #[serde(default)]
    pub timestamp_secs: i64,
    pub timestamp: String,
    #[serde(default)]
    pub date_header: Option<String>,
    pub body: String,
    pub status: DeliveryStatus,
    pub edited: bool,
    pub starred: bool,
    pub reply_to: Option<QuotedReply>,
    pub attachment: Option<DocAttachment>,
    pub voice_note: Option<VoiceNote>,
    pub link_preview: Option<LinkPreview>,
    #[serde(default)]
    pub media_caption: Option<String>,
    pub reactions: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Chat {
    pub id: u64,
    #[serde(default)]
    pub wa_jid: Option<String>,
    #[serde(default)]
    pub alt_jid: Option<String>,
    pub name: String,
    pub initials: String,
    pub phone: String,
    pub subtitle: String,
    #[serde(default)]
    pub about: Option<String>,
    #[serde(default)]
    pub presence_text: Option<String>,
    #[serde(default)]
    pub participant_count: Option<u32>,
    #[serde(default)]
    pub participants: Vec<String>,
    #[serde(default)]
    pub avatar_path: Option<String>,
    #[serde(default)]
    pub is_business: bool,
    pub is_group: bool,
    pub pinned: bool,
    pub muted: bool,
    pub archived: bool,
    pub favorite: bool,
    pub unread_count: usize,
    pub typing_text: Option<String>,
    pub avatar_seed: u32,
    #[serde(default)]
    pub last_timestamp_secs: i64,
    pub last_time: String,
    pub messages: Vec<Message>,
    pub draft: String,
}

impl Chat {
    pub fn last_preview(&self) -> String {
        if let Some(t) = &self.typing_text {
            return t.clone();
        }
        match self.messages.last() {
            Some(m) => {
                if !m.body.is_empty() {
                    if self.is_group && !m.outgoing {
                        format!("{}: {}", m.sender, m.body)
                    } else {
                        m.body.clone()
                    }
                } else if let Some(att) = &m.attachment {
                    format!("File: {}", att.filename)
                } else if let Some(vn) = &m.voice_note {
                    format!("Voice message ({}:{:02})", vn.duration_secs / 60, vn.duration_secs % 60)
                } else {
                    String::new()
                }
            }
            None => "Start a conversation".to_owned(),
        }
    }

    pub fn last_outgoing_status(&self) -> Option<DeliveryStatus> {
        self.messages
            .last()
            .filter(|m| m.outgoing)
            .map(|m| m.status)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccountProvider {
    #[default]
    WhatsApp,
    Teams,
    Telegram,
    Discord,
    Slack,
    Messenger,
    Instagram,
    GoogleMessages,
    AppleMessages,
    CustomWeb,
}

impl AccountProvider {
    pub fn all() -> &'static [Self] {
        &[
            Self::WhatsApp,
            Self::Teams,
            Self::Telegram,
            Self::Discord,
            Self::Slack,
            Self::Messenger,
            Self::Instagram,
            Self::GoogleMessages,
            Self::AppleMessages,
            Self::CustomWeb,
        ]
    }

    pub fn is_web_app(self) -> bool {
        !matches!(self, Self::WhatsApp)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::WhatsApp => "WhatsApp",
            Self::Teams => "Microsoft Teams",
            Self::Telegram => "Telegram",
            Self::Discord => "Discord",
            Self::Slack => "Slack",
            Self::Messenger => "Messenger",
            Self::Instagram => "Instagram DMs",
            Self::GoogleMessages => "Google Messages",
            Self::AppleMessages => "Apple Messages",
            Self::CustomWeb => "Custom Web App",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::WhatsApp => "WhatsApp",
            Self::Teams => "Teams",
            Self::Telegram => "Telegram",
            Self::Discord => "Discord",
            Self::Slack => "Slack",
            Self::Messenger => "Messenger",
            Self::Instagram => "Instagram",
            Self::GoogleMessages => "Messages",
            Self::AppleMessages => "iMessage",
            Self::CustomWeb => "Web App",
        }
    }

    pub fn tagline(self) -> &'static str {
        match self {
            Self::WhatsApp => "Native live client",
            Self::Teams => "Work chat & meetings",
            Self::Telegram => "Fast cloud chats",
            Self::Discord => "Servers & voice",
            Self::Slack => "Team channels",
            Self::Messenger => "Facebook chats",
            Self::Instagram => "Direct inbox",
            Self::GoogleMessages => "Phone SMS & RCS",
            Self::AppleMessages => "iMessage via Mac bridge",
            Self::CustomWeb => "Any web messenger",
        }
    }

    pub fn default_url(self) -> &'static str {
        match self {
            Self::WhatsApp => "",
            Self::Teams => "https://teams.cloud.microsoft/",
            Self::Telegram => "https://web.telegram.org/a/",
            Self::Discord => "https://discord.com/app",
            Self::Slack => "https://app.slack.com/client",
            Self::Messenger => "https://www.messenger.com/",
            Self::Instagram => "https://www.instagram.com/direct/inbox/",
            Self::GoogleMessages => "https://messages.google.com/web",
            Self::AppleMessages => "https://chat.beeper.com/",
            Self::CustomWeb => "https://",
        }
    }

    pub fn default_host(self) -> &'static str {
        match self {
            Self::WhatsApp => "Not linked",
            Self::Teams => "teams.cloud.microsoft",
            Self::Telegram => "web.telegram.org",
            Self::Discord => "discord.com",
            Self::Slack => "app.slack.com",
            Self::Messenger => "messenger.com",
            Self::Instagram => "instagram.com",
            Self::GoogleMessages => "messages.google.com",
            Self::AppleMessages => "BlueBubbles / Beeper bridge",
            Self::CustomWeb => "Custom web app",
        }
    }

    pub fn brand_rgb(self) -> [u8; 3] {
        match self {
            Self::WhatsApp => [0x22, 0xc5, 0x5e],
            Self::Teams => [0x62, 0x64, 0xa7],
            Self::Telegram => [0x29, 0xa9, 0xeb],
            Self::Discord => [0x58, 0x65, 0xf2],
            Self::Slack => [0x61, 0x1f, 0x69],
            Self::Messenger => [0x00, 0x84, 0xff],
            Self::Instagram => [0xe1, 0x30, 0x6c],
            Self::GoogleMessages => [0x1a, 0x73, 0xe8],
            Self::AppleMessages => [0x34, 0xc7, 0x59],
            Self::CustomWeb => [0x00, 0xa8, 0x84],
        }
    }

    pub fn name_hint(self) -> &'static str {
        match self {
            Self::WhatsApp => "e.g., Personal, Work, Support",
            Self::Teams => "e.g., Work Teams, School Teams",
            Self::Telegram => "e.g., Personal Telegram, Dev Group",
            Self::Discord => "e.g., Gaming, Community",
            Self::Slack => "e.g., Acme Corp, Engineering",
            Self::Messenger => "e.g., Family Messenger",
            Self::Instagram => "e.g., Brand Inbox, Personal IG",
            Self::GoogleMessages => "e.g., Pixel SMS",
            Self::AppleMessages => "e.g., iMessage (Mac Bridge)",
            Self::CustomWeb => "e.g., Matrix, Mattermost, Google Chat",
        }
    }
}

pub fn default_teams_url() -> String {
    "https://teams.cloud.microsoft/".to_owned()
}

static ANDROID_DATA_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

#[allow(dead_code)]
pub fn set_android_data_dir(dir: std::path::PathBuf) {
    let _ = ANDROID_DATA_DIR.set(dir);
}

/// Cross-platform user config directory (`obsidian-chat` subfolder).
/// - Android: `AndroidApp::internal_data_path()/obsidian-chat`
/// - Linux/BSD: `$XDG_CONFIG_HOME/obsidian-chat` or `$HOME/.config/obsidian-chat`
/// - macOS: `$HOME/Library/Application Support/obsidian-chat`
/// - Windows: `%APPDATA%\obsidian-chat` or `%LOCALAPPDATA%\obsidian-chat`
pub fn app_data_dir() -> std::path::PathBuf {
    if let Some(android_dir) = ANDROID_DATA_DIR.get() {
        return android_dir.join("obsidian-chat");
    }

    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("LOCALAPPDATA"))
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."));

    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(|h| std::path::PathBuf::from(h).join("Library").join("Application Support"))
        .unwrap_or_else(|| std::path::PathBuf::from("."));

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| std::path::PathBuf::from("."));

    base.join("obsidian-chat")
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Account {
    pub id: u64,
    #[serde(default)]
    pub provider: AccountProvider,
    pub name: String,
    pub initials: String,
    pub phone: String,
    #[serde(default = "default_teams_url")]
    pub teams_url: String,
    #[serde(default)]
    pub teams_auto_launch: bool,
    pub color_rgb: [u8; 3],
    pub enabled: bool,
    pub muted: bool,
    pub suspended: bool,
    #[serde(default)]
    pub live_synced: bool,
    #[serde(default)]
    pub contact_names: HashMap<String, String>,
    #[serde(default)]
    pub lid_pn_map: HashMap<String, String>,
    pub custom_css: String,
    pub custom_js: String,
    pub chats: Vec<Chat>,
    pub active_chat_id: Option<u64>,
}

impl Account {
    pub fn color(&self) -> Color32 {
        Color32::from_rgb(self.color_rgb[0], self.color_rgb[1], self.color_rgb[2])
    }

    pub fn unread_total(&self) -> usize {
        if !self.enabled {
            return 0;
        }
        self.chats
            .iter()
            .filter(|c| !c.archived)
            .map(|c| c.unread_count)
            .sum()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DownloadItem {
    pub id: u64,
    pub filename: String,
    pub size_label: String,
    pub account_name: String,
    pub saved_path: String,
    pub timestamp: String,
    pub completed: bool,
}

#[derive(Clone, Debug)]
pub struct ToastNotification {
    pub title: String,
    pub body: String,
    pub account_name: String,
    pub created_at: f64,
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub time: String,
    pub level: &'static str,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PersistedState {
    pub settings: AppSettings,
    pub accounts: Vec<Account>,
    pub active_account_id: u64,
    pub downloads: Vec<DownloadItem>,
}

pub fn now_hhmm() -> String {
    Local::now().format("%H:%M").to_string()
}

pub fn initial_state() -> PersistedState {
    let accounts = vec![
        Account {
            id: 1,
            provider: AccountProvider::WhatsApp,
            name: "Personal".to_owned(),
            initials: "P".to_owned(),
            phone: "Not linked".to_owned(),
            teams_url: default_teams_url(),
            teams_auto_launch: false,
            color_rgb: [0x22, 0xc5, 0x5e],
            enabled: true,
            muted: false,
            suspended: false,
            live_synced: false,
            contact_names: HashMap::new(),
            lid_pn_map: HashMap::new(),
            custom_css: String::new(),
            custom_js: String::new(),
            chats: Vec::new(),
            active_chat_id: None,
        },
        Account {
            id: 2,
            provider: AccountProvider::WhatsApp,
            name: "Work".to_owned(),
            initials: "W".to_owned(),
            phone: "Not linked".to_owned(),
            teams_url: default_teams_url(),
            teams_auto_launch: false,
            color_rgb: [0x58, 0x45, 0xd8],
            enabled: true,
            muted: false,
            suspended: false,
            live_synced: false,
            contact_names: HashMap::new(),
            lid_pn_map: HashMap::new(),
            custom_css: String::new(),
            custom_js: String::new(),
            chats: Vec::new(),
            active_chat_id: None,
        },
        Account {
            id: 3,
            provider: AccountProvider::Teams,
            name: "Teams".to_owned(),
            initials: "T".to_owned(),
            phone: "teams.cloud.microsoft".to_owned(),
            teams_url: default_teams_url(),
            teams_auto_launch: false,
            color_rgb: [0x62, 0x64, 0xa7],
            enabled: true,
            muted: false,
            suspended: false,
            live_synced: false,
            contact_names: HashMap::new(),
            lid_pn_map: HashMap::new(),
            custom_css: String::new(),
            custom_js: String::new(),
            chats: Vec::new(),
            active_chat_id: None,
        },
    ];

    PersistedState {
        settings: AppSettings::default(),
        accounts,
        active_account_id: 1,
        downloads: Vec::new(),
    }
}
