use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::live::{
    LiveChatSync, LiveCommand, LiveEvent, LiveLinkStatus, LiveManager, LiveMessageData,
    has_saved_session, purge_account_local_files, session_db_path,
};
use crate::model::{
    Account, AccountProvider, AppSettings, Chat, ChatFilter, DeliveryStatus, DownloadItem,
    LogEntry, MainView, Message, PersistedState, QuotedReply, SettingsSection, ToastNotification,
    default_teams_url, initial_state, now_hhmm,
};
use crate::teams::{TeamsManager, TeamsStatus, normalize_teams_url};
use crate::theme::Palette;

#[derive(Clone, Debug, Default)]
pub struct AccountForm {
    pub open: bool,
    pub editing_id: Option<u64>,
    pub provider: AccountProvider,
    pub name: String,
    pub phone: String,
    pub teams_url: String,
    pub color_idx: usize,
    pub enabled: bool,
    pub muted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct PhoneDialogState {
    pub open: bool,
    pub country_code: String,
    pub phone_number: String,
    pub initial_message: String,
}

pub const ACCOUNT_SWATCHES: &[[u8; 3]] = &[
    [0x22, 0xc5, 0x5e], // WhatsApp green
    [0x62, 0x64, 0xa7], // Teams indigo
    [0x29, 0xa9, 0xeb], // Telegram sky
    [0x58, 0x65, 0xf2], // Discord blurple
    [0x61, 0x1f, 0x69], // Slack aubergine
    [0x00, 0x84, 0xff], // Messenger / Google blue
    [0xe1, 0x30, 0x6c], // Instagram rose
    [0x00, 0xa8, 0x84], // Obsidian emerald
    [0xf5, 0x9e, 0x0b], // Amber
    [0xef, 0x44, 0x44], // Crimson
];

pub struct ObsidianApp {
    pub settings: AppSettings,
    pub accounts: Vec<Account>,
    pub active_account_id: u64,
    pub downloads: Vec<DownloadItem>,

    pub view: MainView,
    pub settings_section: SettingsSection,
    pub chat_filter: ChatFilter,
    pub chat_search: String,
    pub conv_search_open: bool,
    pub conv_search_query: String,

    // Composer & interactive conversation state
    pub replying_to: Option<QuotedReply>,
    pub editing_message_id: Option<u64>,
    pub emoji_picker_open: bool,
    pub attach_menu_open: bool,
    pub playing_voice_id: Option<u64>,
    pub voice_progress: f32,
    pub voice_speed: f32,

    // Live WhatsApp engine (ZapFast native whatsapp-rust protocol, per-account isolated sessions)
    pub live: Option<LiveManager>,
    pub link_statuses: HashMap<u64, LiveLinkStatus>,
    pub sync_progress: HashMap<u64, u32>,
    pub link_modal_account_id: Option<u64>,
    pub pair_phone_input: String,
    pub pair_use_phone_mode: bool,
    pub pending_pair_phone: HashMap<u64, String>,
    pub mobile_show_conversation: bool,
    pub dragging_account_id: Option<u64>,
    pub dragging_account_start_y: f32,

    // Microsoft Teams isolated web-app engine (https://teams.cloud.microsoft/)
    pub teams: TeamsManager,

    // ZapZap panels & modals
    pub phone_dialog: PhoneDialogState,
    pub account_form: AccountForm,
    pub downloads_open: bool,
    pub shortcuts_open: bool,
    pub floating_monitor_open: bool,
    pub custom_scope_account_id: Option<u64>,
    pub new_dict_word: String,

    // App lock
    pub locked: bool,
    pub lock_pin_input: String,
    pub lock_error: Option<String>,

    // View & menu animation timestamps (seconds from egui input time)
    pub view_anim_start: f64,
    pub settings_anim_start: f64,
    pub account_anim_start: f64,
    pub chat_anim_start: f64,
    pub chat_slide_dir: f32,
    pub contact_info_open: bool,
    pub avatar_textures: HashMap<String, Option<egui::TextureHandle>>,

    // Toasts & Diagnostics
    pub toasts: Vec<ToastNotification>,
    pub logs: Vec<LogEntry>,
    pub next_id: u64,
    pub last_time_sec: f64,

    // Persistence & screenshot automation
    pub state_path: Option<PathBuf>,
    pub screenshot_path: Option<PathBuf>,
    pub screenshot_started: std::time::Instant,
    pub frames_drawn: u32,
    pub logic_ticks: u32,
    pub screenshot_requested: bool,
    pub screenshot_saved: Arc<AtomicBool>,
    pub dirty: bool,
}

impl ObsidianApp {
    pub fn new(screenshot_path: Option<PathBuf>) -> Self {
        let is_screenshot = screenshot_path.is_some();
        let state_path = if is_screenshot {
            None
        } else {
            default_state_path()
        };

        let mut persisted = state_path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|raw| serde_json::from_str::<PersistedState>(&raw).ok())
            .unwrap_or_else(initial_state);

        // Ensure logged-out or unlinked WhatsApp accounts never keep stale chats on disk/screen
        for acc in &mut persisted.accounts {
            if acc.provider == AccountProvider::WhatsApp {
                if !has_saved_session(acc.id) {
                    acc.chats.clear();
                    acc.active_chat_id = None;
                    acc.contact_names.clear();
                    acc.lid_pn_map.clear();
                    acc.live_synced = false;
                    acc.phone = "Not linked".to_owned();
                } else if !acc.live_synced {
                    acc.chats.retain(|c| c.wa_jid.is_some());
                    if acc
                        .active_chat_id
                        .is_some_and(|id| !acc.chats.iter().any(|c| c.id == id))
                    {
                        acc.active_chat_id = acc.chats.first().map(|c| c.id);
                    }
                }
            }
        }
        persisted.downloads.retain(|d| {
            !matches!(
                d.filename.as_str(),
                "Courier_Manifest.pdf" | "Release_Checklist_v2.pdf" | "Obsidian_UI_Specs.pdf"
            )
        });

        let floating_open = persisted.settings.floating_panel_enabled
            && matches!(
                persisted.settings.floating_panel_mode,
                crate::model::FloatingPanelMode::Always
            );

        let locked = persisted.settings.app_lock_enabled && !is_screenshot;
        let live = if is_screenshot {
            None
        } else {
            Some(LiveManager::spawn())
        };

        let mut app = Self {
            settings: persisted.settings,
            accounts: persisted.accounts,
            active_account_id: persisted.active_account_id,
            downloads: persisted.downloads,

            view: MainView::Chats,
            settings_section: SettingsSection::Appearance,
            chat_filter: ChatFilter::All,
            chat_search: String::new(),
            conv_search_open: false,
            conv_search_query: String::new(),

            replying_to: None,
            editing_message_id: None,
            emoji_picker_open: false,
            attach_menu_open: false,
            playing_voice_id: None,
            voice_progress: 0.0,
            voice_speed: 1.0,

            live,
            link_statuses: HashMap::new(),
            sync_progress: HashMap::new(),
            link_modal_account_id: None,
            pair_phone_input: String::new(),
            pair_use_phone_mode: cfg!(target_os = "android"),
            pending_pair_phone: HashMap::new(),
            mobile_show_conversation: false,
            dragging_account_id: None,
            dragging_account_start_y: 0.0,

            teams: TeamsManager::new(),

            phone_dialog: PhoneDialogState {
                open: false,
                country_code: "+1".to_owned(),
                phone_number: String::new(),
                initial_message: String::new(),
            },
            account_form: AccountForm::default(),
            downloads_open: false,
            shortcuts_open: false,
            floating_monitor_open: floating_open,
            custom_scope_account_id: None,
            new_dict_word: String::new(),

            locked,
            lock_pin_input: String::new(),
            lock_error: None,

            view_anim_start: -10.0,
            settings_anim_start: -10.0,
            account_anim_start: -10.0,
            chat_anim_start: -10.0,
            chat_slide_dir: 1.0,
            contact_info_open: false,
            avatar_textures: HashMap::new(),

            toasts: Vec::new(),
            logs: vec![
                LogEntry {
                    time: now_hhmm(),
                    level: "INFO",
                    message: "Obsidian Chat initialized with native live WhatsApp engine.".to_owned(),
                },
                LogEntry {
                    time: now_hhmm(),
                    level: "INFO",
                    message: "Isolated multi-account SQLite sessions ready.".to_owned(),
                },
            ],
            next_id: 10_000,
            last_time_sec: 0.0,

            state_path,
            screenshot_path,
            screenshot_started: std::time::Instant::now(),
            frames_drawn: 0,
            logic_ticks: 0,
            screenshot_requested: false,
            screenshot_saved: Arc::new(AtomicBool::new(false)),
            dirty: false,
        };

        // Only seed default accounts on brand-new launch (no saved state.json yet).
        // If the user explicitly deleted all accounts, allow staying at 0 accounts cleanly.
        if app.state_path.as_ref().is_none_or(|p| !p.exists()) && app.accounts.is_empty() {
            let fallback = initial_state();
            app.accounts = fallback.accounts;
            app.active_account_id = fallback.active_account_id;
        }

        // Auto-go-live on normal launch (skipped during automated `--screenshot`):
        // - Every enabled WhatsApp account with a saved session reconnects silently.
        // - If the active WhatsApp account is not linked yet, start connecting immediately so
        //   its live QR code renders directly inside the main workspace pane.
        if !is_screenshot && !app.accounts.is_empty() {
            let saved_ids: Vec<u64> = app
                .accounts
                .iter()
                .filter(|a| {
                    a.provider == AccountProvider::WhatsApp
                        && a.enabled
                        && has_saved_session(a.id)
                })
                .map(|a| a.id)
                .collect();
            for id in &saved_ids {
                app.start_live_connect(*id, false);
            }
            let active_id = app.active_account_id;
            let active_is_wa = app
                .accounts
                .iter()
                .any(|a| a.id == active_id && a.provider == AccountProvider::WhatsApp && a.enabled);
            if active_is_wa && !saved_ids.contains(&active_id) {
                app.start_live_connect(active_id, false);
            }
        }

        app
    }

    pub fn link_status(&self, account_id: u64) -> LiveLinkStatus {
        self.link_statuses
            .get(&account_id)
            .cloned()
            .unwrap_or(LiveLinkStatus::Offline)
    }

    pub fn start_live_connect(&mut self, account_id: u64, open_modal: bool) {
        if open_modal {
            self.link_modal_account_id = Some(account_id);
        }
        let Some(live) = &self.live else {
            return;
        };
        let db_path = session_db_path(account_id);
        self.link_statuses
            .insert(account_id, LiveLinkStatus::Connecting);
        live.send(LiveCommand::Connect {
            account_id,
            db_path,
        });
        self.log(
            "INFO",
            format!("Connecting account #{account_id} to WhatsApp…"),
        );
    }

    pub fn request_pair_code(&mut self, account_id: u64, phone: String) {
        let digits: String = phone.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() < 7 {
            self.push_toast(
                "Invalid Phone Number",
                "Include country code (e.g. +90 555 123 4567).",
                "WhatsApp Pairing",
            );
            return;
        }
        let status = self.link_status(account_id);
        if matches!(
            status,
            LiveLinkStatus::Offline | LiveLinkStatus::LoggedOut | LiveLinkStatus::Error(_)
        ) {
            // Connect automatically and fire PairWithPhone as soon as the session is ready
            self.pending_pair_phone.insert(account_id, digits);
            self.start_live_connect(account_id, false);
            return;
        }
        if matches!(status, LiveLinkStatus::Connecting) {
            self.pending_pair_phone.insert(account_id, digits);
            return;
        }
        if let Some(live) = &self.live {
            live.send(LiveCommand::PairWithPhone {
                account_id,
                phone: digits,
            });
        }
    }

    pub fn open_whatsapp_app(&self) {
        #[cfg(target_os = "android")]
        {
            let _ = std::process::Command::new("am")
                .args(["start", "-a", "android.intent.action.VIEW", "-d", "https://wa.me/"])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = self.teams.open_in_system_browser("https://wa.me/");
        }
    }

    pub fn disconnect_live(&mut self, account_id: u64) {
        if let Some(live) = &self.live {
            live.send(LiveCommand::Disconnect { account_id });
        }
        self.link_statuses.insert(account_id, LiveLinkStatus::Offline);
        self.sync_progress.remove(&account_id);
    }

    /// Completely clears all chats, contacts, avatars, and local session state for an account
    /// so nothing remains visible or persisted after logging out.
    pub fn clear_account_session_data(&mut self, account_id: u64) {
        let avatar_prefix = format!("acc_{account_id}_");
        self.avatar_textures.retain(|k, _| !k.contains(&avatar_prefix));
        purge_account_local_files(account_id);

        if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
            acc.chats.clear();
            acc.active_chat_id = None;
            acc.contact_names.clear();
            acc.lid_pn_map.clear();
            acc.live_synced = false;
            acc.phone = match acc.provider {
                AccountProvider::WhatsApp => "Not linked".to_owned(),
                _ => "Not signed in".to_owned(),
            };
        }

        if self.active_account_id == account_id {
            self.replying_to = None;
            self.editing_message_id = None;
            self.playing_voice_id = None;
            self.contact_info_open = false;
            self.conv_search_open = false;
            self.conv_search_query.clear();
            self.chat_search.clear();
        }
        self.sync_progress.remove(&account_id);
        self.dirty = true;
        self.save_if_dirty();
    }

    pub fn logout_live(&mut self, account_id: u64) {
        let acc_name = self
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .map(|a| a.name.clone())
            .unwrap_or_else(|| format!("Account #{account_id}"));
        if let Some(live) = &self.live {
            live.send(LiveCommand::Logout {
                account_id,
                db_path: session_db_path(account_id),
            });
        }
        self.link_statuses
            .insert(account_id, LiveLinkStatus::LoggedOut);
        self.clear_account_session_data(account_id);
        self.log("INFO", format!("Logged out '{acc_name}' and cleared all local chats."));
        self.push_toast(
            "Logged Out",
            "All local chats and session data were cleared.",
            acc_name,
        );
    }

    pub fn teams_status(&self, account_id: u64) -> TeamsStatus {
        self.teams.status(account_id)
    }

    pub fn launch_teams(&mut self, account_id: u64, url_override: Option<&str>) {
        let Some(acc) = self.accounts.iter().find(|a| a.id == account_id) else {
            return;
        };
        let acc_name = acc.name.clone();
        let provider = acc.provider;
        let prov_label = provider.label();
        let default_for_prov = if acc.teams_url.trim().is_empty() {
            provider.default_url()
        } else {
            acc.teams_url.as_str()
        };
        let target_url = url_override
            .map(|u| u.to_owned())
            .unwrap_or_else(|| normalize_teams_url(default_for_prov));
        let dark = !matches!(self.settings.theme, crate::theme::ThemeMode::Light);
        match self.teams.launch(account_id, &target_url, dark) {
            Ok(engine) => {
                if let Some(a) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                    a.phone = provider.default_host().to_owned();
                }
                self.dirty = true;
                self.log("INFO", format!("Opened {prov_label} '{acc_name}' ({engine})."));
                self.push_toast(
                    format!("{prov_label} Opened"),
                    format!("Isolated dark web app running via {engine}."),
                    acc_name,
                );
            }
            Err(err) => {
                self.log(
                    "ERROR",
                    format!("{prov_label} launch failed for '{acc_name}': {err}"),
                );
                self.push_toast(format!("{prov_label} Launch Error"), err, acc_name);
            }
        }
    }

    pub fn reload_teams(&mut self, account_id: u64) {
        let Some(acc) = self.accounts.iter().find(|a| a.id == account_id) else {
            return;
        };
        let acc_name = acc.name.clone();
        let prov_label = acc.provider.label();
        let url = normalize_teams_url(if acc.teams_url.trim().is_empty() {
            acc.provider.default_url()
        } else {
            acc.teams_url.as_str()
        });
        let dark = !matches!(self.settings.theme, crate::theme::ThemeMode::Light);
        match self.teams.reload(account_id, &url, dark) {
            Ok(engine) => {
                self.log("INFO", format!("Reloaded {prov_label} '{acc_name}' ({engine})."));
            }
            Err(err) => {
                self.push_toast(format!("{prov_label} Reload Error"), err, acc_name);
            }
        }
    }

    pub fn stop_teams(&mut self, account_id: u64) {
        self.teams.stop(account_id);
        self.log("INFO", format!("Closed web app window for account #{account_id}."));
    }

    pub fn logout_teams(&mut self, account_id: u64) {
        let (acc_name, prov_label) = self
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .map(|a| (a.name.clone(), a.provider.label()))
            .unwrap_or_else(|| (format!("Account #{account_id}"), "Web App"));
        self.teams.logout_and_wipe(account_id);
        self.clear_account_session_data(account_id);
        self.log(
            "INFO",
            format!("Logged out {prov_label} '{acc_name}' and wiped isolated profile."),
        );
        self.push_toast(
            format!("{prov_label} Logged Out"),
            "Signed out and wiped all cookies, cache, and local session data.",
            acc_name,
        );
    }

    pub fn logout_account(&mut self, account_id: u64) {
        let provider = self
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .map(|a| a.provider)
            .unwrap_or(AccountProvider::WhatsApp);
        if provider.is_web_app() {
            self.logout_teams(account_id);
        } else {
            self.logout_live(account_id);
        }
    }

    pub fn poll_live_events(&mut self, ctx: &egui::Context) {
        self.teams.poll();
        let events = if let Some(live) = &self.live {
            live.waker.set_ctx(ctx.clone());
            live.drain_events()
        } else {
            return;
        };

        for ev in events {
            match ev {
                LiveEvent::LinkStatus { account_id, status } => {
                    let was_connected = self.link_status(account_id).is_connected();
                    if matches!(status, LiveLinkStatus::QrCode(_)) {
                        if let Some(pending_phone) = self.pending_pair_phone.remove(&account_id) {
                            if let Some(live) = &self.live {
                                live.send(LiveCommand::PairWithPhone {
                                    account_id,
                                    phone: pending_phone,
                                });
                            }
                        }
                    }
                    if let LiveLinkStatus::Paired { jid } | LiveLinkStatus::Connected { jid } =
                        &status
                    {
                        if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                            if let Some(j) = jid {
                                let phone = crate::live::friendly_jid_name(j);
                                if !phone.is_empty() {
                                    acc.phone = phone;
                                }
                            }
                        }
                    }
                    if let LiveLinkStatus::Connected { .. } = &status {
                        if !was_connected {
                            let name = self
                                .accounts
                                .iter()
                                .find(|a| a.id == account_id)
                                .map(|a| a.name.clone())
                                .unwrap_or_else(|| format!("Account #{account_id}"));
                            self.push_toast(
                                "WhatsApp Linked",
                                "Connected live — syncing contacts & conversations…",
                                name,
                            );
                            if self.link_modal_account_id == Some(account_id) {
                                self.link_modal_account_id = None;
                            }
                            if let Some(live) = &self.live {
                                live.send(LiveCommand::SyncContactsAndGroups { account_id });
                                // Also enrich any already-persisted chats on reconnect
                                let targets: Vec<(String, Option<String>, bool)> = self
                                    .accounts
                                    .iter()
                                    .find(|a| a.id == account_id)
                                    .map(|a| {
                                        a.chats
                                            .iter()
                                            .take(30)
                                            .filter_map(|c| {
                                                c.wa_jid
                                                    .clone()
                                                    .map(|j| (j, c.alt_jid.clone(), c.is_group))
                                            })
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                if !targets.is_empty() {
                                    live.send(LiveCommand::EnrichChats {
                                        account_id,
                                        targets,
                                    });
                                }
                            }
                        }
                    }
                    let is_logged_out = matches!(status, LiveLinkStatus::LoggedOut);
                    self.log(
                        "INFO",
                        format!("Account #{account_id} link status: {}", status.label()),
                    );
                    self.link_statuses.insert(account_id, status);
                    if is_logged_out {
                        self.clear_account_session_data(account_id);
                    }
                }
                LiveEvent::HistoryBatch {
                    account_id,
                    chats,
                    pushnames,
                    progress,
                } => {
                    if matches!(
                        self.link_status(account_id),
                        LiveLinkStatus::LoggedOut | LiveLinkStatus::Offline
                    ) {
                        continue;
                    }
                    if let Some(p) = progress {
                        if p >= 100 {
                            self.sync_progress.remove(&account_id);
                        } else {
                            self.sync_progress.insert(account_id, p);
                        }
                    }
                    let enrich_targets: Vec<(String, Option<String>, bool)> = chats
                        .iter()
                        .take(30)
                        .map(|c| (c.jid.clone(), c.alt_jid.clone(), c.is_group))
                        .collect();
                    self.ingest_history_batch(account_id, chats, pushnames);
                    if !enrich_targets.is_empty() {
                        if let Some(live) = &self.live {
                            live.send(LiveCommand::EnrichChats {
                                account_id,
                                targets: enrich_targets,
                            });
                        }
                    }
                }
                LiveEvent::ContactName {
                    account_id,
                    jid,
                    alt_jid,
                    full_name,
                    first_name,
                } => {
                    let best = full_name.or(first_name);
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if let Some(alt) = &alt_jid {
                            acc.lid_pn_map.insert(jid.clone(), alt.clone());
                            acc.lid_pn_map.insert(alt.clone(), jid.clone());
                        }
                        if let Some(name) = best {
                            acc.contact_names.insert(jid.clone(), name.clone());
                            if let Some(alt) = &alt_jid {
                                acc.contact_names.insert(alt.clone(), name.clone());
                            }
                            for chat in &mut acc.chats {
                                if !chat.is_group
                                    && chat_matches_jid(chat, &jid, alt_jid.as_deref(), &acc.lid_pn_map)
                                {
                                    chat.name = name.clone();
                                    chat.initials = make_initials(&name);
                                    if chat.alt_jid.is_none() {
                                        chat.alt_jid = alt_jid.clone();
                                    }
                                    if let Some(pn) = best_phone_from_jids(
                                        chat.wa_jid.as_deref(),
                                        chat.alt_jid.as_deref(),
                                    ) {
                                        chat.phone = pn;
                                    }
                                }
                            }
                            self.dirty = true;
                        }
                    }
                }
                LiveEvent::ContactDetails {
                    account_id,
                    jid,
                    pn_jid,
                    lid_jid,
                    display_name,
                    about,
                    is_business,
                    participant_count,
                    participants,
                } => {
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if let (Some(pn), Some(lid)) = (&pn_jid, &lid_jid) {
                            acc.lid_pn_map.insert(pn.clone(), lid.clone());
                            acc.lid_pn_map.insert(lid.clone(), pn.clone());
                            merge_duplicate_chats(acc);
                        }
                        let alt = pn_jid.as_deref().or(lid_jid.as_deref());
                        for chat in &mut acc.chats {
                            if chat_matches_jid(chat, &jid, alt, &acc.lid_pn_map) {
                                if let Some(pn) = &pn_jid {
                                    if chat.wa_jid.as_deref() != Some(pn.as_str()) {
                                        chat.alt_jid = Some(pn.clone());
                                    }
                                    chat.phone = crate::live::friendly_jid_name(pn);
                                }
                                if let Some(lid) = &lid_jid {
                                    if chat.wa_jid.as_deref() != Some(lid.as_str()) && chat.alt_jid.is_none() {
                                        chat.alt_jid = Some(lid.clone());
                                    }
                                }
                                if let Some(dname) = &display_name {
                                    let looks_raw = chat.name.starts_with('+')
                                        || chat.name.chars().all(|c| c.is_ascii_digit());
                                    if chat.is_group || looks_raw {
                                        chat.name = dname.clone();
                                        chat.initials = make_initials(dname);
                                    }
                                }
                                // Also re-check saved phonebook contact_names now that PN/LID is known
                                if !chat.is_group {
                                    if let Some(saved) = resolve_saved_name(
                                        &acc.contact_names,
                                        &acc.lid_pn_map,
                                        chat.wa_jid.as_deref(),
                                        chat.alt_jid.as_deref(),
                                    ) {
                                        chat.name = saved.clone();
                                        chat.initials = make_initials(&saved);
                                    }
                                }
                                if let Some(ab) = &about {
                                    chat.about = Some(ab.clone());
                                }
                                if is_business {
                                    chat.is_business = true;
                                }
                                if let Some(cnt) = participant_count {
                                    chat.participant_count = Some(cnt);
                                    chat.subtitle = format!("{cnt} members");
                                }
                                if !participants.is_empty() {
                                    chat.participants = participants.clone();
                                }
                                self.dirty = true;
                            }
                        }
                    }
                }
                LiveEvent::AvatarLoaded {
                    account_id,
                    jid,
                    path,
                } => {
                    let path_str = path.to_string_lossy().to_string();
                    self.avatar_textures.remove(&path_str);
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        for chat in &mut acc.chats {
                            if chat_matches_jid(chat, &jid, None, &acc.lid_pn_map) {
                                chat.avatar_path = Some(path_str.clone());
                                self.dirty = true;
                            }
                        }
                    }
                }
                LiveEvent::PresenceUpdate {
                    account_id,
                    jid,
                    presence_text,
                } => {
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        for chat in &mut acc.chats {
                            if !chat.is_group && chat_matches_jid(chat, &jid, None, &acc.lid_pn_map) {
                                chat.presence_text = Some(presence_text.clone());
                                chat.subtitle = presence_text.clone();
                            }
                        }
                    }
                }
                LiveEvent::UserAboutUpdate {
                    account_id,
                    jid,
                    about,
                } => {
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        for chat in &mut acc.chats {
                            if !chat.is_group && chat_matches_jid(chat, &jid, None, &acc.lid_pn_map) {
                                chat.about = Some(about.clone());
                                self.dirty = true;
                            }
                        }
                    }
                }
                LiveEvent::InboundMessage {
                    account_id,
                    chat_jid,
                    alt_jid,
                    chat_name,
                    is_group,
                    msg,
                } => {
                    if matches!(
                        self.link_status(account_id),
                        LiveLinkStatus::LoggedOut | LiveLinkStatus::Offline
                    ) {
                        continue;
                    }
                    self.ingest_inbound_message(
                        account_id, chat_jid, alt_jid, chat_name, is_group, msg,
                    );
                }
                LiveEvent::MessageEdited {
                    account_id,
                    chat_jid,
                    alt_jid,
                    target_wa_id,
                    new_body,
                } => {
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if let Some(chat) = acc.chats.iter_mut().find(|c| {
                            chat_matches_jid(c, &chat_jid, alt_jid.as_deref(), &acc.lid_pn_map)
                        }) {
                            if let Some(m) = chat
                                .messages
                                .iter_mut()
                                .find(|m| m.wa_id.as_deref() == Some(target_wa_id.as_str()))
                            {
                                m.body = new_body;
                                m.edited = true;
                                self.dirty = true;
                            }
                        }
                    }
                }
                LiveEvent::MessageRevoked {
                    account_id,
                    chat_jid,
                    alt_jid,
                    target_wa_id,
                } => {
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if let Some(chat) = acc.chats.iter_mut().find(|c| {
                            chat_matches_jid(c, &chat_jid, alt_jid.as_deref(), &acc.lid_pn_map)
                        }) {
                            if let Some(m) = chat
                                .messages
                                .iter_mut()
                                .find(|m| m.wa_id.as_deref() == Some(target_wa_id.as_str()))
                            {
                                m.body = "This message was deleted".to_owned();
                                self.dirty = true;
                            }
                        }
                    }
                }
                LiveEvent::ChatStateSync {
                    account_id,
                    jid,
                    pinned,
                    muted,
                    archived,
                    mark_read,
                    deleted,
                    cleared,
                } => {
                    if matches!(
                        self.link_status(account_id),
                        LiveLinkStatus::LoggedOut | LiveLinkStatus::Offline
                    ) {
                        continue;
                    }
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if deleted {
                            acc.chats
                                .retain(|c| !chat_matches_jid(c, &jid, None, &acc.lid_pn_map));
                            if acc
                                .active_chat_id
                                .is_some_and(|cid| !acc.chats.iter().any(|c| c.id == cid))
                            {
                                acc.active_chat_id = acc.chats.first().map(|c| c.id);
                            }
                            self.dirty = true;
                        } else if let Some(chat) = acc
                            .chats
                            .iter_mut()
                            .find(|c| chat_matches_jid(c, &jid, None, &acc.lid_pn_map))
                        {
                            if let Some(p) = pinned {
                                chat.pinned = p;
                            }
                            if let Some(m) = muted {
                                chat.muted = m;
                            }
                            if let Some(a) = archived {
                                chat.archived = a;
                            }
                            if let Some(read) = mark_read {
                                chat.unread_count = if read { 0 } else { chat.unread_count.max(1) };
                            }
                            if cleared {
                                chat.messages.clear();
                                chat.unread_count = 0;
                            }
                            self.dirty = true;
                        }
                    }
                }
                LiveEvent::TypingUpdate {
                    account_id,
                    chat_jid,
                    alt_jid,
                    typing,
                } => {
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if let Some(chat) = acc.chats.iter_mut().find(|c| {
                            chat_matches_jid(c, &chat_jid, alt_jid.as_deref(), &acc.lid_pn_map)
                        }) {
                            chat.typing_text = typing;
                        }
                    }
                }
                LiveEvent::ReceiptUpdate {
                    account_id,
                    chat_jid,
                    alt_jid,
                    wa_ids,
                    status,
                } => {
                    if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
                        if let Some(chat) = acc.chats.iter_mut().find(|c| {
                            chat_matches_jid(c, &chat_jid, alt_jid.as_deref(), &acc.lid_pn_map)
                        }) {
                            for m in &mut chat.messages {
                                if let Some(mid) = &m.wa_id {
                                    if wa_ids.contains(mid) {
                                        m.status = status;
                                        self.dirty = true;
                                    }
                                }
                            }
                        }
                    }
                }
                LiveEvent::MessageSent {
                    account_id,
                    local_msg_id,
                    wa_id,
                    ok,
                    error,
                } => {
                    if ok {
                        if let Some(real_wa_id) = wa_id {
                            if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id)
                            {
                                'outer: for chat in &mut acc.chats {
                                    for m in chat.messages.iter_mut().rev() {
                                        if m.id == local_msg_id {
                                            m.wa_id = Some(real_wa_id);
                                            self.dirty = true;
                                            break 'outer;
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        let err = error.unwrap_or_else(|| "Unknown send error".to_owned());
                        self.log("WARN", format!("Send failed on account #{account_id}: {err}"));
                        self.push_toast("Message Not Sent", err, format!("Account #{account_id}"));
                    }
                }
                LiveEvent::Log { level, message } => {
                    self.log(level, message);
                }
            }
        }
    }

    fn ingest_history_batch(
        &mut self,
        account_id: u64,
        batch: Vec<LiveChatSync>,
        pushnames: Vec<(String, String)>,
    ) {
        let mut allocs: Vec<u64> = Vec::new();
        let needed: usize = batch.iter().map(|c| 1 + c.messages.len()).sum();
        for _ in 0..needed {
            allocs.push(self.alloc_id());
        }
        let mut ids = allocs.into_iter();

        let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) else {
            return;
        };

        for (jid, pname) in pushnames {
            acc.contact_names.entry(jid).or_insert(pname);
        }

        // First live history sync replaces offline sample placeholder chats cleanly
        if !acc.live_synced {
            acc.chats.clear();
            acc.active_chat_id = None;
            acc.live_synced = true;
        }

        for item in batch {
            if let Some(alt) = &item.alt_jid {
                acc.lid_pn_map.insert(item.jid.clone(), alt.clone());
                acc.lid_pn_map.insert(alt.clone(), item.jid.clone());
            }
            let resolved_name = if !item.is_group {
                resolve_saved_name(
                    &acc.contact_names,
                    &acc.lid_pn_map,
                    Some(item.jid.as_str()),
                    item.alt_jid.as_deref(),
                )
                .unwrap_or_else(|| item.name.clone())
            } else {
                item.name.clone()
            };

            let chat_id = if let Some(existing) = acc
                .chats
                .iter_mut()
                .find(|c| chat_matches_jid(c, &item.jid, item.alt_jid.as_deref(), &acc.lid_pn_map))
            {
                if !resolved_name.is_empty() && !resolved_name.starts_with('+') {
                    existing.name = resolved_name.clone();
                    existing.initials = make_initials(&resolved_name);
                }
                if existing.alt_jid.is_none() {
                    existing.alt_jid = item.alt_jid.clone();
                }
                if let Some(pn) = best_phone_from_jids(
                    existing.wa_jid.as_deref(),
                    existing.alt_jid.as_deref(),
                ) {
                    existing.phone = pn;
                }
                existing.unread_count = existing.unread_count.max(item.unread_count);
                existing.pinned = item.pinned;
                existing.muted = item.muted;
                existing.archived = item.archived;
                let mut added_any = false;
                for lm in item.messages {
                    if !lm.wa_id.is_empty()
                        && existing
                            .messages
                            .iter()
                            .any(|m| m.wa_id.as_deref() == Some(lm.wa_id.as_str()))
                    {
                        continue;
                    }
                    added_any = true;
                    existing.messages.push(Message {
                        id: ids.next().unwrap_or(0),
                        wa_id: Some(lm.wa_id),
                        sender: lm.sender,
                        outgoing: lm.outgoing,
                        timestamp_secs: lm.timestamp_secs,
                        timestamp: lm.time_label,
                        date_header: None,
                        body: lm.body,
                        status: lm.status,
                        edited: false,
                        starred: false,
                        reply_to: None,
                        attachment: None,
                        voice_note: None,
                        link_preview: None,
                        media_caption: None,
                        reactions: vec![],
                    });
                }
                if added_any {
                    existing.messages.sort_by_key(|m| m.timestamp_secs);
                    rebuild_date_headers(&mut existing.messages);
                }
                if item.last_timestamp_secs >= existing.last_timestamp_secs {
                    existing.last_timestamp_secs = item.last_timestamp_secs;
                }
                if let Some(last_m) = existing.messages.last() {
                    if last_m.timestamp_secs >= existing.last_timestamp_secs {
                        existing.last_timestamp_secs = last_m.timestamp_secs;
                    }
                    if !last_m.timestamp.is_empty() {
                        existing.last_time = last_m.timestamp.clone();
                    }
                }
                existing.id
            } else {
                let new_chat_id = ids.next().unwrap_or(0);
                let mut messages = Vec::new();
                for lm in item.messages {
                    messages.push(Message {
                        id: ids.next().unwrap_or(0),
                        wa_id: Some(lm.wa_id),
                        sender: lm.sender,
                        outgoing: lm.outgoing,
                        timestamp_secs: lm.timestamp_secs,
                        timestamp: lm.time_label,
                        date_header: None,
                        body: lm.body,
                        status: lm.status,
                        edited: false,
                        starred: false,
                        reply_to: None,
                        attachment: None,
                        voice_note: None,
                        link_preview: None,
                        media_caption: None,
                        reactions: vec![],
                    });
                }
                messages.sort_by_key(|m| m.timestamp_secs);
                rebuild_date_headers(&mut messages);
                let last_ts = item
                    .last_timestamp_secs
                    .max(messages.last().map(|m| m.timestamp_secs).unwrap_or(0));
                let last_time = messages
                    .last()
                    .map(|m| m.timestamp.clone())
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| crate::live::format_unix_ts(last_ts).0);
                let initials = make_initials(&resolved_name);
                let seed = hash_seed(&item.jid);
                let phone = best_phone_from_jids(Some(&item.jid), item.alt_jid.as_deref())
                    .unwrap_or_else(|| crate::live::friendly_jid_name(&item.jid));
                acc.chats.push(Chat {
                    id: new_chat_id,
                    wa_jid: Some(item.jid),
                    alt_jid: item.alt_jid,
                    name: resolved_name,
                    initials,
                    phone,
                    subtitle: if item.is_group {
                        "Group chat".to_owned()
                    } else {
                        "WhatsApp".to_owned()
                    },
                    about: None,
                    presence_text: None,
                    participant_count: None,
                    participants: Vec::new(),
                    avatar_path: None,
                    is_business: false,
                    is_group: item.is_group,
                    pinned: item.pinned,
                    muted: item.muted,
                    archived: item.archived,
                    favorite: false,
                    unread_count: item.unread_count,
                    typing_text: None,
                    avatar_seed: seed,
                    last_timestamp_secs: last_ts,
                    last_time,
                    messages,
                    draft: String::new(),
                });
                new_chat_id
            };

            if acc.active_chat_id.is_none() {
                acc.active_chat_id = Some(chat_id);
            }
        }
        // Heal any duplicate LID/PN chats and keep conversations sorted with newest activity first
        merge_duplicate_chats(acc);
        acc.chats
            .sort_by(|a, b| b.last_timestamp_secs.cmp(&a.last_timestamp_secs));
        self.dirty = true;
    }

    fn ingest_inbound_message(
        &mut self,
        account_id: u64,
        chat_jid: String,
        alt_jid: Option<String>,
        chat_name: String,
        is_group: bool,
        lm: LiveMessageData,
    ) {
        let new_chat_id = self.alloc_id();
        let new_msg_id = self.alloc_id();
        let is_active_account = self.active_account_id == account_id;
        let mut notify_info: Option<(String, String, String)> = None;

        if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == account_id) {
            if !acc.live_synced {
                acc.chats.clear();
                acc.active_chat_id = None;
                acc.live_synced = true;
            }
            if let Some(alt) = &alt_jid {
                acc.lid_pn_map.insert(chat_jid.clone(), alt.clone());
                acc.lid_pn_map.insert(alt.clone(), chat_jid.clone());
            }
            let acc_name = acc.name.clone();
            let acc_muted = acc.muted;

            let idx = if let Some(pos) = acc.chats.iter().position(|c| {
                chat_matches_jid(c, &chat_jid, alt_jid.as_deref(), &acc.lid_pn_map)
            }) {
                pos
            } else {
                let resolved_name = if !is_group {
                    resolve_saved_name(
                        &acc.contact_names,
                        &acc.lid_pn_map,
                        Some(chat_jid.as_str()),
                        alt_jid.as_deref(),
                    )
                    .unwrap_or_else(|| chat_name.clone())
                } else {
                    chat_name.clone()
                };
                let initials = make_initials(&resolved_name);
                let seed = hash_seed(&chat_jid);
                let phone = best_phone_from_jids(Some(&chat_jid), alt_jid.as_deref())
                    .unwrap_or_else(|| crate::live::friendly_jid_name(&chat_jid));
                acc.chats.insert(
                    0,
                    Chat {
                        id: new_chat_id,
                        wa_jid: Some(chat_jid.clone()),
                        alt_jid: alt_jid.clone(),
                        name: resolved_name,
                        initials,
                        phone,
                        subtitle: if is_group {
                            "Group chat".to_owned()
                        } else {
                            "WhatsApp".to_owned()
                        },
                        about: None,
                        presence_text: None,
                        participant_count: None,
                        participants: Vec::new(),
                        avatar_path: None,
                        is_business: false,
                        is_group,
                        pinned: false,
                        muted: false,
                        archived: false,
                        favorite: false,
                        unread_count: 0,
                        typing_text: None,
                        avatar_seed: seed,
                        last_timestamp_secs: lm.timestamp_secs,
                        last_time: lm.time_label.clone(),
                        messages: Vec::new(),
                        draft: String::new(),
                    },
                );
                0
            };

            let chat = &mut acc.chats[idx];
            if chat.alt_jid.is_none() {
                if let Some(alt) = alt_jid.as_ref() {
                    if chat.wa_jid.as_deref() != Some(alt.as_str()) {
                        chat.alt_jid = Some(alt.clone());
                    }
                } else if chat.wa_jid.as_deref() != Some(chat_jid.as_str()) {
                    chat.alt_jid = Some(chat_jid.clone());
                }
            }
            if !lm.wa_id.is_empty()
                && chat
                    .messages
                    .iter()
                    .any(|m| m.wa_id.as_deref() == Some(lm.wa_id.as_str()))
            {
                return;
            }
            // Deduplicate our own outgoing echo if it arrives before MessageSent populated wa_id
            if lm.outgoing {
                if let Some(local_dup) = chat.messages.iter_mut().rev().take(6).find(|m| {
                    m.outgoing
                        && m.wa_id.is_none()
                        && m.body == lm.body
                        && (lm.timestamp_secs - m.timestamp_secs).abs() <= 120
                }) {
                    local_dup.wa_id = Some(lm.wa_id);
                    if lm.timestamp_secs > 0 {
                        local_dup.timestamp_secs = lm.timestamp_secs;
                    }
                    self.dirty = true;
                    return;
                }
            }

            let is_open_chat = is_active_account && acc.active_chat_id == Some(chat.id);
            if !lm.outgoing && !is_open_chat {
                chat.unread_count += 1;
                if !acc_muted && !chat.muted {
                    notify_info = Some((chat.name.clone(), lm.body.clone(), acc_name));
                }
            }
            chat.typing_text = None;
            if lm.timestamp_secs >= chat.last_timestamp_secs {
                chat.last_timestamp_secs = lm.timestamp_secs;
                chat.last_time = lm.time_label.clone();
            }
            let needs_sort = chat
                .messages
                .last()
                .is_some_and(|prev| prev.timestamp_secs > lm.timestamp_secs);
            chat.messages.push(Message {
                id: new_msg_id,
                wa_id: Some(lm.wa_id),
                sender: lm.sender,
                outgoing: lm.outgoing,
                timestamp_secs: lm.timestamp_secs,
                timestamp: lm.time_label,
                date_header: None,
                body: lm.body,
                status: lm.status,
                edited: false,
                starred: false,
                reply_to: None,
                attachment: None,
                voice_note: None,
                link_preview: None,
                media_caption: None,
                reactions: vec![],
            });
            if needs_sort {
                chat.messages.sort_by_key(|m| m.timestamp_secs);
            }
            rebuild_date_headers(&mut chat.messages);

            // Bubble conversation to top of list
            if idx > 0 {
                let moved = acc.chats.remove(idx);
                acc.chats.insert(0, moved);
            }
            if acc.active_chat_id.is_none() {
                acc.active_chat_id = acc.chats.first().map(|c| c.id);
            }
        }

        if let Some((title, body, acc_name)) = notify_info {
            if self.settings.notifications_enabled && !self.settings.global_mute {
                self.push_toast(title, body, acc_name);
            }
        }
        self.dirty = true;
    }

    pub fn palette(&self, ctx: &egui::Context) -> Palette {
        let system_dark = ctx
            .system_theme()
            .map(|t| t == egui::Theme::Dark)
            .unwrap_or(true);
        Palette::for_theme(
            self.settings.theme,
            self.settings.darkness_depth,
            system_dark,
        )
    }

    pub fn alloc_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn log(&mut self, level: &'static str, msg: impl Into<String>) {
        self.logs.push(LogEntry {
            time: now_hhmm(),
            level,
            message: msg.into(),
        });
        if self.logs.len() > 120 {
            self.logs.drain(0..20);
        }
    }

    pub fn push_toast(
        &mut self,
        title: impl Into<String>,
        body: impl Into<String>,
        account: impl Into<String>,
    ) {
        self.toasts.push(ToastNotification {
            title: title.into(),
            body: body.into(),
            account_name: account.into(),
            created_at: self.last_time_sec,
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    pub fn save_if_dirty(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        if let Some(path) = &self.state_path {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let state = PersistedState {
                settings: self.settings.clone(),
                accounts: self.accounts.clone(),
                active_account_id: self.active_account_id,
                downloads: self.downloads.clone(),
            };
            if let Ok(json) = serde_json::to_string_pretty(&state) {
                let _ = std::fs::write(path, json);
            }
        }
    }

    pub fn active_account(&self) -> Option<&Account> {
        self.accounts
            .iter()
            .find(|a| a.id == self.active_account_id)
            .or_else(|| self.accounts.first())
    }

    pub fn active_account_mut(&mut self) -> Option<&mut Account> {
        let id = self.active_account_id;
        if let Some(pos) = self.accounts.iter().position(|a| a.id == id) {
            Some(&mut self.accounts[pos])
        } else {
            self.accounts.first_mut()
        }
    }

    pub fn set_view(&mut self, next: MainView) {
        if self.view != next {
            self.view = next;
            self.view_anim_start = self.last_time_sec;
        }
    }

    pub fn set_settings_section(&mut self, next: SettingsSection) {
        if self.settings_section != next {
            self.settings_section = next;
            self.settings_anim_start = self.last_time_sec;
        }
    }

    pub fn anim_progress(&self, ctx: &egui::Context, start: f64, duration_secs: f32) -> f32 {
        if self.screenshot_path.is_some() {
            return 1.0;
        }
        let elapsed = (self.last_time_sec - start).max(0.0) as f32;
        if elapsed >= duration_secs {
            1.0
        } else {
            ctx.request_repaint();
            let t = (elapsed / duration_secs).clamp(0.0, 1.0);
            // Smooth cubic ease-out
            1.0 - (1.0 - t).powi(3)
        }
    }

    pub fn move_account(&mut self, from_idx: usize, to_idx: usize) {
        if from_idx >= self.accounts.len() || to_idx >= self.accounts.len() || from_idx == to_idx {
            return;
        }
        let acc = self.accounts.remove(from_idx);
        let name = acc.name.clone();
        self.accounts.insert(to_idx, acc);
        self.log(
            "INFO",
            format!("Moved account '{name}' to position {}.", to_idx + 1),
        );
        self.dirty = true;
        self.save_if_dirty();
    }

    pub fn delete_account(&mut self, id: u64) {
        let removed_name = self
            .accounts
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.name.clone())
            .unwrap_or_else(|| format!("Account #{id}"));

        // Disconnect live session and delete all local WhatsApp & Teams session files
        self.disconnect_live(id);
        self.teams.logout_and_wipe(id);
        purge_account_local_files(id);
        let avatar_prefix = format!("acc_{id}_");
        self.avatar_textures.retain(|k, _| !k.contains(&avatar_prefix));

        self.link_statuses.remove(&id);
        self.sync_progress.remove(&id);
        if self.link_modal_account_id == Some(id) {
            self.link_modal_account_id = None;
        }
        if self.account_form.editing_id == Some(id) {
            self.account_form.open = false;
            self.account_form.editing_id = None;
        }
        if self.custom_scope_account_id == Some(id) {
            self.custom_scope_account_id = None;
        }

        self.accounts.retain(|a| a.id != id);
        if self.active_account_id == id {
            self.active_account_id = self.accounts.first().map(|a| a.id).unwrap_or(0);
            self.account_anim_start = self.last_time_sec;
        }

        self.log("INFO", format!("Deleted account profile '{removed_name}'."));
        self.push_toast(
            "Account Deleted",
            format!("Removed '{removed_name}' and its local session."),
            "Accounts",
        );
        self.dirty = true;
        self.save_if_dirty();
    }

    pub fn select_account(&mut self, id: u64) {
        let mut selected_name: Option<String> = None;
        let mut disabled_name: Option<String> = None;
        if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == id) {
            if !acc.enabled {
                disabled_name = Some(acc.name.clone());
            } else {
                acc.suspended = false;
                selected_name = Some(acc.name.clone());
            }
        }
        if let Some(name) = disabled_name {
            self.push_toast(
                "Account Disabled",
                "Enable this profile to open its chats.",
                name,
            );
            return;
        }
        if let Some(name) = selected_name {
            let switched = self.active_account_id != id;
            self.active_account_id = id;
            self.set_view(MainView::Chats);
            if switched {
                self.account_anim_start = self.last_time_sec;
                self.chat_anim_start = self.last_time_sec;
            }
            self.replying_to = None;
            self.editing_message_id = None;
            self.playing_voice_id = None;
            self.log("INFO", format!("Switched active profile to '{name}'."));
            self.dirty = true;
        }
        let (provider, teams_auto) = self
            .accounts
            .iter()
            .find(|a| a.id == id)
            .map(|a| (a.provider, a.teams_auto_launch))
            .unwrap_or((AccountProvider::WhatsApp, false));

        if provider == AccountProvider::WhatsApp {
            // Only auto-connect Offline WhatsApp accounts; if the user explicitly logged out,
            // stay cleanly logged out until they choose to sign in again.
            if self.live.is_some() && matches!(self.link_status(id), LiveLinkStatus::Offline) {
                self.start_live_connect(id, false);
            }
        } else if self.screenshot_path.is_none()
            && teams_auto
            && !self.teams_status(id).is_running()
        {
            self.launch_teams(id, None);
        }
    }

    pub fn avatar_texture(
        &mut self,
        ctx: &egui::Context,
        path: &str,
    ) -> Option<egui::TextureHandle> {
        if let Some(entry) = self.avatar_textures.get(path) {
            return entry.clone();
        }
        let loaded = load_circular_avatar_texture(ctx, path);
        self.avatar_textures.insert(path.to_owned(), loaded.clone());
        loaded
    }

    pub fn fetch_active_contact_details(&self) {
        let Some(live) = &self.live else {
            return;
        };
        let account_id = self.active_account_id;
        if !self.link_status(account_id).is_connected() {
            return;
        }
        if let Some(chat) = self
            .active_account()
            .and_then(|a| a.active_chat_id.and_then(|cid| a.chats.iter().find(|c| c.id == cid)))
        {
            if let Some(jid) = chat.wa_jid.clone() {
                live.send(LiveCommand::FetchContactDetails {
                    account_id,
                    jid,
                    alt_jid: chat.alt_jid.clone(),
                    is_group: chat.is_group,
                });
            }
        }
    }

    pub fn select_chat(&mut self, chat_id: u64) {
        let mut mark_read_req: Option<(u64, String, Vec<String>)> = None;
        let mut details_req: Option<(u64, String, Option<String>, bool)> = None;
        let mut chat_changed = false;
        let mut slide_dir = 1.0_f32;
        let account_id = self.active_account_id;
        let is_connected = self.link_status(account_id).is_connected();
        let send_receipts = self.settings.send_read_receipts && is_connected;

        if let Some(acc) = self.active_account_mut() {
            if acc.active_chat_id != Some(chat_id) {
                chat_changed = true;
                let old_pos = acc
                    .active_chat_id
                    .and_then(|oid| acc.chats.iter().position(|c| c.id == oid));
                let new_pos = acc.chats.iter().position(|c| c.id == chat_id);
                if let (Some(o), Some(n)) = (old_pos, new_pos) {
                    slide_dir = if n >= o { 1.0 } else { -1.0 };
                }
            }
            acc.active_chat_id = Some(chat_id);
            if let Some(chat) = acc.chats.iter_mut().find(|c| c.id == chat_id) {
                if is_connected {
                    if let Some(jid) = chat.wa_jid.clone() {
                        details_req = Some((account_id, jid, chat.alt_jid.clone(), chat.is_group));
                    }
                }
                if chat.unread_count > 0 && send_receipts {
                    if let Some(jid) = chat.wa_jid.clone() {
                        let ids: Vec<String> = chat
                            .messages
                            .iter()
                            .rev()
                            .filter(|m| !m.outgoing)
                            .filter_map(|m| m.wa_id.clone())
                            .filter(|id| !id.is_empty())
                            .take(chat.unread_count.max(5))
                            .collect();
                        if !ids.is_empty() {
                            mark_read_req = Some((account_id, jid, ids));
                        }
                    }
                }
                chat.unread_count = 0;
            }
        }
        if chat_changed {
            self.chat_anim_start = self.last_time_sec;
            self.chat_slide_dir = slide_dir;
        }
        self.mobile_show_conversation = true;
        if let Some((acc_id, jid, wa_ids)) = mark_read_req {
            if let Some(live) = &self.live {
                live.send(LiveCommand::MarkRead {
                    account_id: acc_id,
                    jid,
                    wa_ids,
                });
            }
        }
        if let Some((acc_id, jid, alt_jid, is_group)) = details_req {
            if let Some(live) = &self.live {
                live.send(LiveCommand::FetchContactDetails {
                    account_id: acc_id,
                    jid,
                    alt_jid,
                    is_group,
                });
            }
        }
        self.replying_to = None;
        self.editing_message_id = None;
        self.emoji_picker_open = false;
        self.attach_menu_open = false;
        self.dirty = true;
    }

    pub fn send_draft(&mut self) {
        let msg_id = self.alloc_id();
        let reply = self.replying_to.take();
        let editing_id = self.editing_message_id.take();
        let time = now_hhmm();
        let account_id = self.active_account_id;
        let is_live = self.link_status(account_id).is_connected();
        let status = if is_live {
            DeliveryStatus::Sent
        } else if self.settings.send_read_receipts {
            DeliveryStatus::Read
        } else {
            DeliveryStatus::Delivered
        };

        let mut live_send_target: Option<(String, String)> = None;

        {
            let Some(acc) = self.active_account_mut() else {
                return;
            };
            let Some(chat_id) = acc.active_chat_id else {
                return;
            };
            let Some(chat) = acc.chats.iter_mut().find(|c| c.id == chat_id) else {
                return;
            };

            let text = chat.draft.trim().to_owned();
            if text.is_empty() {
                return;
            }
            chat.draft.clear();

            if let Some(edit_id) = editing_id {
                if let Some(existing) = chat.messages.iter_mut().find(|m| m.id == edit_id) {
                    existing.body = text;
                    existing.edited = true;
                    self.dirty = true;
                    return;
                }
            }

            if is_live {
                if let Some(jid) = chat.wa_jid.clone() {
                    live_send_target = Some((jid, text.clone()));
                }
            }

            let now_secs = chrono::Utc::now().timestamp();
            chat.messages.push(Message {
                id: msg_id,
                wa_id: None,
                sender: "You".to_owned(),
                outgoing: true,
                timestamp_secs: now_secs,
                timestamp: time.clone(),
                date_header: None,
                body: text,
                status,
                edited: false,
                starred: false,
                reply_to: reply,
                attachment: None,
                voice_note: None,
                link_preview: None,
                media_caption: None,
                reactions: vec![],
            });
            chat.last_timestamp_secs = now_secs;
            chat.last_time = time;
            rebuild_date_headers(&mut chat.messages);

            // Bubble active chat to top after sending
            if let Some(pos) = acc.chats.iter().position(|c| c.id == chat_id) {
                if pos > 0 {
                    let moved = acc.chats.remove(pos);
                    acc.chats.insert(0, moved);
                }
            }
        }

        if let Some((jid, text)) = live_send_target {
            if let Some(live) = &self.live {
                live.send(LiveCommand::SendText {
                    account_id,
                    local_msg_id: msg_id,
                    jid,
                    text,
                });
            }
        }
        self.dirty = true;
    }

    pub fn record_download(&mut self, filename: &str, size_bytes: u64) {
        let dl_id = self.alloc_id();
        let account_name = self
            .active_account()
            .map(|a| a.name.clone())
            .unwrap_or_else(|| "Personal".to_owned());
        let size_label = if size_bytes >= 1_048_576 {
            format!("{:.1} MB", size_bytes as f64 / 1_048_576.0)
        } else {
            format!("{:.1} KB", size_bytes as f64 / 1024.0)
        };
        let saved_path = format!(
            "{}/{}",
            self.settings.download_folder.trim_end_matches('/'),
            filename
        );
        self.downloads.insert(
            0,
            DownloadItem {
                id: dl_id,
                filename: filename.to_owned(),
                size_label: size_label.clone(),
                account_name: account_name.clone(),
                saved_path: saved_path.clone(),
                timestamp: now_hhmm(),
                completed: true,
            },
        );
        self.log(
            "INFO",
            format!("Downloaded {filename} ({size_label}) to {saved_path}."),
        );
        self.push_toast(
            "Download Complete",
            format!("{filename} saved to {}", self.settings.download_folder),
            account_name,
        );
        self.dirty = true;
    }

    pub fn open_chat_by_phone(&mut self, country: &str, raw_number: &str, initial_msg: &str) {
        let clean: String = raw_number
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == ' ')
            .collect::<String>()
            .trim()
            .to_owned();
        if clean.is_empty() {
            return;
        }
        let full_phone = format!("{} {}", country.trim(), clean).trim().to_owned();
        let digits_only: String = full_phone.chars().filter(|c| c.is_ascii_digit()).collect();
        let wa_jid = (!digits_only.is_empty()).then(|| format!("{digits_only}@s.whatsapp.net"));

        let chat_id = self.alloc_id();
        let msg_id = self.alloc_id();
        let time = now_hhmm();
        let account_id = self.active_account_id;
        let is_live = self.link_status(account_id).is_connected();
        let account_name = self
            .active_account()
            .map(|a| a.name.clone())
            .unwrap_or_else(|| "Personal".to_owned());

        let now_secs = chrono::Utc::now().timestamp();
        if let Some(acc) = self.active_account_mut() {
            if let Some(existing) = acc.chats.iter_mut().find(|c| {
                c.phone == full_phone || (wa_jid.is_some() && c.wa_jid == wa_jid)
            }) {
                if !initial_msg.trim().is_empty() {
                    existing.messages.push(Message {
                        id: msg_id,
                        wa_id: None,
                        sender: "You".to_owned(),
                        outgoing: true,
                        timestamp_secs: now_secs,
                        timestamp: time.clone(),
                        date_header: None,
                        body: initial_msg.trim().to_owned(),
                        status: DeliveryStatus::Sent,
                        edited: false,
                        starred: false,
                        reply_to: None,
                        attachment: None,
                        voice_note: None,
                        link_preview: None,
                        media_caption: None,
                        reactions: vec![],
                    });
                    existing.last_timestamp_secs = now_secs;
                    existing.last_time = time;
                }
                acc.active_chat_id = Some(existing.id);
            } else {
                let mut messages = Vec::new();
                if !initial_msg.trim().is_empty() {
                    messages.push(Message {
                        id: msg_id,
                        wa_id: None,
                        sender: "You".to_owned(),
                        outgoing: true,
                        timestamp_secs: now_secs,
                        timestamp: time.clone(),
                        date_header: Some("Today".to_owned()),
                        body: initial_msg.trim().to_owned(),
                        status: DeliveryStatus::Sent,
                        edited: false,
                        starred: false,
                        reply_to: None,
                        attachment: None,
                        voice_note: None,
                        link_preview: None,
                        media_caption: None,
                        reactions: vec![],
                    });
                }
                let digits_tail: String = clean
                    .chars()
                    .filter(|c| c.is_ascii_digit())
                    .rev()
                    .take(2)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect();
                let initials = if digits_tail.is_empty() {
                    "#".to_owned()
                } else {
                    digits_tail
                };
                acc.chats.insert(
                    0,
                    Chat {
                        id: chat_id,
                        wa_jid: wa_jid.clone(),
                        alt_jid: None,
                        name: full_phone.clone(),
                        initials,
                        phone: full_phone.clone(),
                        subtitle: "Direct number chat".to_owned(),
                        about: None,
                        presence_text: None,
                        participant_count: None,
                        participants: Vec::new(),
                        avatar_path: None,
                        is_business: false,
                        is_group: false,
                        pinned: false,
                        muted: false,
                        archived: false,
                        favorite: false,
                        unread_count: 0,
                        typing_text: None,
                        avatar_seed: (chat_id % 7) as u32,
                        last_timestamp_secs: now_secs,
                        last_time: time,
                        messages,
                        draft: String::new(),
                    },
                );
                acc.active_chat_id = Some(chat_id);
            }
        }

        if is_live && !initial_msg.trim().is_empty() {
            if let (Some(jid), Some(live)) = (wa_jid, &self.live) {
                live.send(LiveCommand::SendText {
                    account_id,
                    local_msg_id: msg_id,
                    jid,
                    text: initial_msg.trim().to_owned(),
                });
            }
        }

        self.view = MainView::Chats;
        self.log(
            "INFO",
            format!("Opened direct conversation with {full_phone}."),
        );
        self.push_toast("Direct Chat Ready", full_phone, account_name);
        self.dirty = true;
    }

    pub fn open_new_account_modal(&mut self) {
        self.open_new_provider_modal(AccountProvider::WhatsApp);
    }

    pub fn open_new_teams_account_modal(&mut self) {
        self.open_new_provider_modal(AccountProvider::Teams);
    }

    pub fn open_new_provider_modal(&mut self, provider: AccountProvider) {
        self.account_form = AccountForm {
            open: true,
            editing_id: None,
            provider,
            name: String::new(),
            phone: String::new(),
            teams_url: if provider.is_web_app() {
                provider.default_url().to_owned()
            } else {
                default_teams_url()
            },
            color_idx: swatch_index_for_provider(provider),
            enabled: true,
            muted: false,
        };
    }

    pub fn open_edit_account_modal(&mut self, id: u64) {
        if let Some(acc) = self.accounts.iter().find(|a| a.id == id) {
            let color_idx = ACCOUNT_SWATCHES
                .iter()
                .position(|c| *c == acc.color_rgb)
                .unwrap_or_else(|| swatch_index_for_provider(acc.provider));
            self.account_form = AccountForm {
                open: true,
                editing_id: Some(id),
                provider: acc.provider,
                name: acc.name.clone(),
                phone: acc.phone.clone(),
                teams_url: if acc.teams_url.trim().is_empty() {
                    acc.provider.default_url().to_owned()
                } else {
                    acc.teams_url.clone()
                },
                color_idx,
                enabled: acc.enabled,
                muted: acc.muted,
            };
        }
    }

    pub fn commit_account_form(&mut self) {
        let provider = self.account_form.provider;
        let raw_name = self.account_form.name.trim().to_owned();
        let name = if raw_name.is_empty() {
            provider.short_label().to_owned()
        } else {
            raw_name
        };
        let initials = make_initials(&name);
        let color_rgb = ACCOUNT_SWATCHES[self.account_form.color_idx % ACCOUNT_SWATCHES.len()];
        let teams_url = if provider.is_web_app() {
            let candidate = self.account_form.teams_url.trim();
            if candidate.is_empty() || candidate == "https://" {
                provider.default_url().to_owned()
            } else {
                normalize_teams_url(candidate)
            }
        } else {
            default_teams_url()
        };
        let phone = if self.account_form.phone.trim().is_empty() {
            provider.default_host().to_owned()
        } else {
            self.account_form.phone.trim().to_owned()
        };

        if let Some(edit_id) = self.account_form.editing_id {
            if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == edit_id) {
                acc.name = name.clone();
                acc.initials = initials;
                acc.phone = phone;
                acc.teams_url = teams_url;
                acc.color_rgb = color_rgb;
                acc.enabled = self.account_form.enabled;
                acc.muted = self.account_form.muted;
            }
            self.log("INFO", format!("Updated profile '{name}'."));
        } else {
            let new_id = self.alloc_id();
            let acc = Account {
                id: new_id,
                provider,
                name: name.clone(),
                initials,
                phone,
                teams_url,
                teams_auto_launch: false,
                color_rgb,
                enabled: self.account_form.enabled,
                muted: self.account_form.muted,
                suspended: false,
                live_synced: false,
                contact_names: HashMap::new(),
                lid_pn_map: HashMap::new(),
                custom_css: String::new(),
                custom_js: String::new(),
                chats: Vec::new(),
                active_chat_id: None,
            };
            self.accounts.push(acc);
            if self.account_form.enabled {
                self.active_account_id = new_id;
                self.set_view(MainView::Chats);
                self.account_anim_start = self.last_time_sec;
                if provider == AccountProvider::WhatsApp {
                    self.start_live_connect(new_id, false);
                }
            }
            self.log(
                "INFO",
                format!("Created new isolated {} profile '{name}'.", provider.label()),
            );
            let msg = if provider == AccountProvider::WhatsApp {
                format!("'{name}' is ready to link.")
            } else {
                format!("'{name}' is ready — click Sign In to open {}.", provider.label())
            };
            self.push_toast("Profile Added", msg, name);
        }

        self.account_form.open = false;
        self.dirty = true;
    }

    pub fn misspelled_words(&self, text: &str) -> Vec<String> {
        if !self.settings.spellcheck_enabled || text.trim().is_empty() {
            return Vec::new();
        }
        let custom: HashSet<String> = self
            .settings
            .custom_dictionary
            .iter()
            .map(|w| w.to_lowercase())
            .collect();
        let mut flagged = Vec::new();
        for raw in text.split_whitespace() {
            let word = raw
                .trim_matches(|c: char| !c.is_alphabetic() && c != '\'')
                .to_lowercase();
            if word.len() < 4 || custom.contains(&word) {
                continue;
            }
            if is_likely_misspelled(&word) && !flagged.contains(&word) {
                flagged.push(word);
            }
        }
        flagged
    }
}

pub fn swatch_index_for_provider(provider: AccountProvider) -> usize {
    let target = provider.brand_rgb();
    ACCOUNT_SWATCHES
        .iter()
        .position(|c| *c == target)
        .unwrap_or(match provider {
            AccountProvider::WhatsApp | AccountProvider::AppleMessages => 0,
            AccountProvider::Teams => 1,
            AccountProvider::Telegram => 2,
            AccountProvider::Discord => 3,
            AccountProvider::Slack => 4,
            AccountProvider::Messenger | AccountProvider::GoogleMessages => 5,
            AccountProvider::Instagram => 6,
            AccountProvider::CustomWeb => 7,
        })
}

fn make_initials(name: &str) -> String {
    let initials = name
        .split_whitespace()
        .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .collect::<String>()
        .to_uppercase();
    if initials.is_empty() {
        "W".to_owned()
    } else {
        initials
    }
}

fn hash_seed(s: &str) -> u32 {
    s.bytes()
        .fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32))
}

fn normalize_jid(jid: &str) -> String {
    if let Some((left, domain)) = jid.split_once('@') {
        let user = left.split(':').next().unwrap_or(left);
        format!("{user}@{domain}")
    } else {
        jid.to_owned()
    }
}

fn rebuild_date_headers(messages: &mut [Message]) {
    let mut prev_label: Option<String> = None;
    for m in messages.iter_mut() {
        if m.timestamp_secs > 0 {
            let (_, date_label) = crate::live::format_unix_ts(m.timestamp_secs);
            if prev_label.as_deref() != Some(date_label.as_str()) {
                m.date_header = Some(date_label.clone());
                prev_label = Some(date_label);
            } else {
                m.date_header = None;
            }
        }
    }
}

/// Merges duplicate chats that refer to the same contact under both `@lid` and `@s.whatsapp.net`.
fn merge_duplicate_chats(acc: &mut Account) {
    let mut i = 0;
    while i < acc.chats.len() {
        let (jid_i, alt_i) = (acc.chats[i].wa_jid.clone(), acc.chats[i].alt_jid.clone());
        let Some(jid_s) = jid_i else {
            i += 1;
            continue;
        };
        let mut j = i + 1;
        while j < acc.chats.len() {
            if chat_matches_jid(&acc.chats[j], &jid_s, alt_i.as_deref(), &acc.lid_pn_map) {
                let dup = acc.chats.remove(j);
                let primary = &mut acc.chats[i];
                if acc.active_chat_id == Some(dup.id) {
                    acc.active_chat_id = Some(primary.id);
                }
                if primary.alt_jid.is_none() {
                    if let Some(dj) = dup.wa_jid.as_ref() {
                        if primary.wa_jid.as_deref() != Some(dj.as_str()) {
                            primary.alt_jid = Some(dj.clone());
                        }
                    } else if dup.alt_jid.is_some() {
                        primary.alt_jid = dup.alt_jid.clone();
                    }
                }
                for m in dup.messages {
                    let already = m
                        .wa_id
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .is_some_and(|wid| {
                            primary
                                .messages
                                .iter()
                                .any(|pm| pm.wa_id.as_deref() == Some(wid))
                        });
                    if !already {
                        primary.messages.push(m);
                    }
                }
                primary.messages.sort_by_key(|m| m.timestamp_secs);
                rebuild_date_headers(&mut primary.messages);
                if dup.last_timestamp_secs > primary.last_timestamp_secs {
                    primary.last_timestamp_secs = dup.last_timestamp_secs;
                    if !dup.last_time.is_empty() {
                        primary.last_time = dup.last_time;
                    }
                }
                primary.unread_count = primary.unread_count.max(dup.unread_count);
                if primary.avatar_path.is_none() {
                    primary.avatar_path = dup.avatar_path;
                }
                if primary.about.is_none() {
                    primary.about = dup.about;
                }
            } else {
                j += 1;
            }
        }
        i += 1;
    }
}

fn chat_matches_jid(
    chat: &Chat,
    jid: &str,
    alt_jid: Option<&str>,
    lid_pn_map: &HashMap<String, String>,
) -> bool {
    let norm_jid = normalize_jid(jid);
    let norm_alt = alt_jid.map(normalize_jid);
    let mapped = lid_pn_map
        .get(jid)
        .or_else(|| lid_pn_map.get(&norm_jid))
        .map(|s| normalize_jid(s));
    let mapped_alt = alt_jid
        .and_then(|a| lid_pn_map.get(a))
        .or_else(|| norm_alt.as_deref().and_then(|a| lid_pn_map.get(a)))
        .map(|s| normalize_jid(s));
    let check = |candidate: Option<&str>| {
        let Some(c) = candidate else { return false };
        let nc = normalize_jid(c);
        nc == norm_jid
            || norm_alt.as_deref() == Some(nc.as_str())
            || mapped.as_deref() == Some(nc.as_str())
            || mapped_alt.as_deref() == Some(nc.as_str())
    };
    check(chat.wa_jid.as_deref()) || check(chat.alt_jid.as_deref())
}

fn resolve_saved_name(
    names: &HashMap<String, String>,
    lid_pn_map: &HashMap<String, String>,
    jid: Option<&str>,
    alt: Option<&str>,
) -> Option<String> {
    if let Some(j) = jid {
        if let Some(n) = names.get(j) {
            return Some(n.clone());
        }
        if let Some(m) = lid_pn_map.get(j) {
            if let Some(n) = names.get(m) {
                return Some(n.clone());
            }
        }
    }
    if let Some(a) = alt {
        if let Some(n) = names.get(a) {
            return Some(n.clone());
        }
        if let Some(m) = lid_pn_map.get(a) {
            if let Some(n) = names.get(m) {
                return Some(n.clone());
            }
        }
    }
    None
}

fn best_phone_from_jids(jid: Option<&str>, alt: Option<&str>) -> Option<String> {
    for candidate in [jid, alt].into_iter().flatten() {
        if candidate.ends_with("@s.whatsapp.net") {
            return Some(crate::live::friendly_jid_name(candidate));
        }
    }
    None
}

fn load_circular_avatar_texture(ctx: &egui::Context, path: &str) -> Option<egui::TextureHandle> {
    let bytes = std::fs::read(path).ok()?;
    let dyn_img = image::load_from_memory(&bytes).ok()?;
    let side = 96u32;
    let resized = dyn_img
        .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
        .to_rgba8();
    let mut pixels = Vec::with_capacity((side * side) as usize);
    let center = (side as f32) * 0.5;
    let radius = center - 0.5;
    for y in 0..side {
        for x in 0..side {
            let p = resized.get_pixel(x, y);
            let dx = x as f32 + 0.5 - center;
            let dy = y as f32 + 0.5 - center;
            let dist = (dx * dx + dy * dy).sqrt();
            let alpha_mul = ((radius - dist + 0.75) / 1.25).clamp(0.0, 1.0);
            let a = (p[3] as f32 * alpha_mul).round() as u8;
            pixels.push(egui::Color32::from_rgba_unmultiplied(p[0], p[1], p[2], a));
        }
    }
    let color_image = egui::ColorImage {
        size: [side as usize, side as usize],
        source_size: egui::vec2(side as f32, side as f32),
        pixels,
    };
    Some(ctx.load_texture(
        format!("avatar:{path}"),
        color_image,
        egui::TextureOptions::LINEAR,
    ))
}

fn default_state_path() -> Option<PathBuf> {
    Some(crate::model::app_data_dir().join("state.json"))
}

fn is_likely_misspelled(word: &str) -> bool {
    const COMMON_TYPOS: &[&str] = &[
        "teh", "recieve", "definately", "seperate", "occured", "untill", "wierd", "thier",
        "acheive", "adress", "arguement", "becuase", "calender", "commited", "concious",
        "embarass", "enviroment", "existance", "foriegn", "goverment", "grammer", "happend",
        "independant", "knowlege", "liason", "millenium", "neccessary", "noticable", "occassion",
        "persistant", "pharoah", "posession", "prefered", "publically", "recomend", "refered",
        "relevent", "resistence", "rythm", "succesful", "tommorow", "tounge", "truely", "unfortunatly",
        "mesage", "watsapp", "chatt", "acount", "notificaton", "setings", "downlod", "darkr",
    ];
    if COMMON_TYPOS.contains(&word) {
        return true;
    }
    let chars: Vec<char> = word.chars().collect();
    for w in chars.windows(3) {
        if w[0] == w[1] && w[1] == w[2] {
            return true;
        }
    }
    false
}
