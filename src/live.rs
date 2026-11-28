use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};

use chrono::{Local, TimeZone};
use tokio::sync::mpsc as tokio_mpsc;
use whatsapp_rust::pair::NATIVE_CAMERA_DEEP_LINK_PREFIX;
use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::prelude::{
    Bot, BotHandle, Client, Event, EventHandler, Jid, MessageExt, SqliteStore, wa,
};
use whatsapp_rust::types::presence::{ChatActivity, PresenceStatus, ReceiptType};
use whatsapp_rust::wacore::net::HttpRequest;
use whatsapp_rust::wacore::store::DevicePropsOverride;
use whatsapp_rust::{
    AppStateResyncMode, ProfilePictureRequest, ProfilePictureTarget, ProfilePictureType,
    WAPatchName,
};

use crate::model::DeliveryStatus;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LiveLinkStatus {
    #[default]
    Offline,
    Connecting,
    QrCode(String),
    RequestingPairCode {
        phone: String,
    },
    PairCode {
        code: String,
        phone: String,
    },
    Paired {
        jid: Option<String>,
    },
    Connected {
        jid: Option<String>,
    },
    Disconnected(String),
    LoggedOut,
    Error(String),
}

impl LiveLinkStatus {
    pub fn is_connected(&self) -> bool {
        matches!(self, Self::Connected { .. })
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Offline => "Offline",
            Self::Connecting => "Connecting…",
            Self::QrCode(_) => "Scan QR",
            Self::RequestingPairCode { .. } => "Requesting Code…",
            Self::PairCode { .. } => "Enter Code",
            Self::Paired { .. } => "Linked…",
            Self::Connected { .. } => "Live",
            Self::Disconnected(_) => "Reconnecting",
            Self::LoggedOut => "Logged out",
            Self::Error(_) => "Error",
        }
    }
}

#[derive(Clone, Debug)]
pub struct LiveMessageData {
    pub wa_id: String,
    pub sender: String,
    pub outgoing: bool,
    pub timestamp_secs: i64,
    pub time_label: String,
    pub body: String,
    pub status: DeliveryStatus,
}

#[derive(Clone, Debug)]
pub struct LiveChatSync {
    pub jid: String,
    pub alt_jid: Option<String>,
    pub name: String,
    pub is_group: bool,
    pub unread_count: usize,
    pub pinned: bool,
    pub muted: bool,
    pub archived: bool,
    pub last_timestamp_secs: i64,
    pub messages: Vec<LiveMessageData>,
}

#[derive(Clone, Debug)]
pub enum LiveEvent {
    LinkStatus {
        account_id: u64,
        status: LiveLinkStatus,
    },
    HistoryBatch {
        account_id: u64,
        chats: Vec<LiveChatSync>,
        pushnames: Vec<(String, String)>,
        progress: Option<u32>,
    },
    ContactName {
        account_id: u64,
        jid: String,
        alt_jid: Option<String>,
        full_name: Option<String>,
        first_name: Option<String>,
    },
    ContactDetails {
        account_id: u64,
        jid: String,
        pn_jid: Option<String>,
        lid_jid: Option<String>,
        display_name: Option<String>,
        about: Option<String>,
        is_business: bool,
        participant_count: Option<u32>,
        participants: Vec<String>,
    },
    AvatarLoaded {
        account_id: u64,
        jid: String,
        path: PathBuf,
    },
    PresenceUpdate {
        account_id: u64,
        jid: String,
        presence_text: String,
    },
    UserAboutUpdate {
        account_id: u64,
        jid: String,
        about: String,
    },
    InboundMessage {
        account_id: u64,
        chat_jid: String,
        alt_jid: Option<String>,
        chat_name: String,
        is_group: bool,
        msg: LiveMessageData,
    },
    MessageEdited {
        account_id: u64,
        chat_jid: String,
        alt_jid: Option<String>,
        target_wa_id: String,
        new_body: String,
    },
    MessageRevoked {
        account_id: u64,
        chat_jid: String,
        alt_jid: Option<String>,
        target_wa_id: String,
    },
    ChatStateSync {
        account_id: u64,
        jid: String,
        pinned: Option<bool>,
        muted: Option<bool>,
        archived: Option<bool>,
        mark_read: Option<bool>,
        deleted: bool,
        cleared: bool,
    },
    TypingUpdate {
        account_id: u64,
        chat_jid: String,
        alt_jid: Option<String>,
        typing: Option<String>,
    },
    ReceiptUpdate {
        account_id: u64,
        chat_jid: String,
        alt_jid: Option<String>,
        wa_ids: Vec<String>,
        status: DeliveryStatus,
    },
    MessageSent {
        account_id: u64,
        local_msg_id: u64,
        wa_id: Option<String>,
        ok: bool,
        error: Option<String>,
    },
    Log {
        level: &'static str,
        message: String,
    },
}

pub enum LiveCommand {
    Connect {
        account_id: u64,
        db_path: PathBuf,
    },
    Relink {
        account_id: u64,
        db_path: PathBuf,
    },
    PairWithPhone {
        account_id: u64,
        phone: String,
    },
    SendText {
        account_id: u64,
        local_msg_id: u64,
        jid: String,
        text: String,
    },
    MarkRead {
        account_id: u64,
        jid: String,
        wa_ids: Vec<String>,
    },
    SyncContactsAndGroups {
        account_id: u64,
    },
    EnrichChats {
        account_id: u64,
        targets: Vec<(String, Option<String>, bool)>,
    },
    FetchContactDetails {
        account_id: u64,
        jid: String,
        alt_jid: Option<String>,
        is_group: bool,
    },
    Disconnect {
        account_id: u64,
    },
    Logout {
        account_id: u64,
        db_path: PathBuf,
    },
}

#[derive(Clone, Default)]
pub struct UiWaker {
    ctx: Arc<Mutex<Option<egui::Context>>>,
}

impl UiWaker {
    pub fn set_ctx(&self, ctx: egui::Context) {
        if let Ok(mut guard) = self.ctx.lock() {
            if guard.is_none() {
                *guard = Some(ctx);
            }
        }
    }

    pub fn wake(&self) {
        if let Ok(guard) = self.ctx.lock() {
            if let Some(ctx) = guard.as_ref() {
                ctx.request_repaint();
            }
        }
    }
}

pub struct LiveManager {
    cmd_tx: tokio_mpsc::UnboundedSender<LiveCommand>,
    evt_rx: mpsc::Receiver<LiveEvent>,
    pub waker: UiWaker,
}

impl LiveManager {
    pub fn spawn() -> Self {
        let (cmd_tx, mut cmd_rx) = tokio_mpsc::unbounded_channel::<LiveCommand>();
        let worker_cmd_tx = cmd_tx.clone();
        let (evt_tx, evt_rx) = mpsc::channel::<LiveEvent>();
        let waker = UiWaker::default();
        let worker_waker = waker.clone();

        std::thread::Builder::new()
            .name("obsidian-live-wa".to_owned())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build();
                let Ok(rt) = rt else {
                    let _ = evt_tx.send(LiveEvent::Log {
                        level: "ERROR",
                        message: "Failed to initialize live async runtime.".to_owned(),
                    });
                    return;
                };

                rt.block_on(async move {
                    let mut sessions: HashMap<u64, ActiveSession> = HashMap::new();
                    let mut watch_tick =
                        tokio::time::interval(std::time::Duration::from_secs(5));
                    watch_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

                    loop {
                        let cmd = tokio::select! {
                            maybe_cmd = cmd_rx.recv() => {
                                match maybe_cmd {
                                    Some(c) => c,
                                    None => break,
                                }
                            }
                            _ = watch_tick.tick() => {
                                // ZapFast LinkWatch: recover silently wedged sockets after sleep/network switch
                                for sess in sessions.values() {
                                    if sess.connected.load(std::sync::atomic::Ordering::Relaxed)
                                        && !sess.client.is_socket_connected()
                                    {
                                        let client = sess.client.clone();
                                        tokio::spawn(async move {
                                            client.reconnect_immediately().await;
                                        });
                                    }
                                }
                                continue;
                            }
                        };

                        match cmd {
                            LiveCommand::Connect {
                                account_id,
                                db_path,
                            }
                            | LiveCommand::Relink {
                                account_id,
                                db_path,
                            } => {
                                // Stop any existing handle for this account cleanly
                                if let Some(prev) = sessions.remove(&account_id) {
                                    drop(prev.handle);
                                }
                                emit(
                                    &evt_tx,
                                    &worker_waker,
                                    LiveEvent::LinkStatus {
                                        account_id,
                                        status: LiveLinkStatus::Connecting,
                                    },
                                );
                                if let Some(parent) = db_path.parent() {
                                    let _ = std::fs::create_dir_all(parent);
                                }
                                let db_str = db_path.to_string_lossy().to_string();
                                match SqliteStore::open(&db_str).await {
                                    Ok(store) => {
                                        let connected_flag = Arc::new(
                                            std::sync::atomic::AtomicBool::new(false),
                                        );
                                        let pairing_phone = Arc::new(Mutex::new(None::<String>));
                                        let handler = BridgeEventHandler {
                                            account_id,
                                            db_path: db_path.clone(),
                                            evt_tx: evt_tx.clone(),
                                            cmd_tx: worker_cmd_tx.clone(),
                                            waker: worker_waker.clone(),
                                            connected: connected_flag.clone(),
                                            pairing_phone: pairing_phone.clone(),
                                        };
                                        let bot_res = Bot::builder()
                                            .with_backend(store)
                                            .with_device_props(
                                                DevicePropsOverride::new()
                                                    .with_os(zapfast_device_name())
                                                    .with_version(zapfast_app_version())
                                                    .with_platform_type(
                                                        wa::device_props::PlatformType::DESKTOP,
                                                    ),
                                            )
                                            .with_event_handler(handler)
                                            .build()
                                            .await;

                                        match bot_res {
                                            Ok(bot) => {
                                                let handle = bot.spawn();
                                                let client = handle.client();
                                                sessions.insert(
                                                    account_id,
                                                    ActiveSession {
                                                        handle,
                                                        client,
                                                        connected: connected_flag,
                                                        pairing_phone,
                                                    },
                                                );
                                                emit(
                                                    &evt_tx,
                                                    &worker_waker,
                                                    LiveEvent::Log {
                                                        level: "INFO",
                                                        message: format!(
                                                            "Started ZapFast native WhatsApp session for account #{account_id}."
                                                        ),
                                                    },
                                                );
                                            }
                                            Err(err) => {
                                                emit(
                                                    &evt_tx,
                                                    &worker_waker,
                                                    LiveEvent::LinkStatus {
                                                        account_id,
                                                        status: LiveLinkStatus::Error(format!(
                                                            "Connection error: {err}"
                                                        )),
                                                    },
                                                );
                                            }
                                        }
                                    }
                                    Err(err) => {
                                        emit(
                                            &evt_tx,
                                            &worker_waker,
                                            LiveEvent::LinkStatus {
                                                account_id,
                                                status: LiveLinkStatus::Error(format!(
                                                    "Could not open session store: {err}"
                                                )),
                                            },
                                        );
                                    }
                                }
                            }
                            LiveCommand::PairWithPhone { account_id, phone } => {
                                let clean_digits: String =
                                    phone.chars().filter(|c| c.is_ascii_digit()).collect();
                                if clean_digits.len() < 7 {
                                    emit(
                                        &evt_tx,
                                        &worker_waker,
                                        LiveEvent::LinkStatus {
                                            account_id,
                                            status: LiveLinkStatus::Error(
                                                "Enter a full international phone number (digits with country code)."
                                                    .to_owned(),
                                            ),
                                        },
                                    );
                                    continue;
                                }
                                if let Some(sess) = sessions.get(&account_id) {
                                    if let Ok(mut g) = sess.pairing_phone.lock() {
                                        *g = Some(clean_digits.clone());
                                    }
                                    emit(
                                        &evt_tx,
                                        &worker_waker,
                                        LiveEvent::LinkStatus {
                                            account_id,
                                            status: LiveLinkStatus::RequestingPairCode {
                                                phone: clean_digits.clone(),
                                            },
                                        },
                                    );
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        let opts = PairCodeOptions {
                                            phone_number: clean_digits.clone(),
                                            ..Default::default()
                                        };
                                        match client.pair_with_code(opts).await {
                                            Ok(code) => {
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::LinkStatus {
                                                        account_id,
                                                        status: LiveLinkStatus::PairCode {
                                                            code,
                                                            phone: clean_digits,
                                                        },
                                                    },
                                                );
                                            }
                                            Err(err) => {
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::LinkStatus {
                                                        account_id,
                                                        status: LiveLinkStatus::Error(format!(
                                                            "Pairing code request failed: {err}"
                                                        )),
                                                    },
                                                );
                                            }
                                        }
                                    });
                                } else {
                                    emit(
                                        &evt_tx,
                                        &worker_waker,
                                        LiveEvent::LinkStatus {
                                            account_id,
                                            status: LiveLinkStatus::Error(
                                                "Start the connection first before requesting a pairing code."
                                                    .to_owned(),
                                            ),
                                        },
                                    );
                                }
                            }
                            LiveCommand::SendText {
                                account_id,
                                local_msg_id,
                                jid,
                                text,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        let parsed: Result<Jid, _> = jid.parse();
                                        match parsed {
                                            Ok(target) => {
                                                match client.send_text(target, text).await {
                                                    Ok(res) => {
                                                        emit(
                                                            &tx,
                                                            &wk,
                                                            LiveEvent::MessageSent {
                                                                account_id,
                                                                local_msg_id,
                                                                wa_id: Some(res.message_id.to_string()),
                                                                ok: true,
                                                                error: None,
                                                            },
                                                        );
                                                    }
                                                    Err(err) => {
                                                        emit(
                                                            &tx,
                                                            &wk,
                                                            LiveEvent::MessageSent {
                                                                account_id,
                                                                local_msg_id,
                                                                wa_id: None,
                                                                ok: false,
                                                                error: Some(err.to_string()),
                                                            },
                                                        );
                                                    }
                                                }
                                            }
                                            Err(err) => {
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::MessageSent {
                                                        account_id,
                                                        local_msg_id,
                                                        wa_id: None,
                                                        ok: false,
                                                        error: Some(format!("Invalid recipient JID: {err}")),
                                                    },
                                                );
                                            }
                                        }
                                    });
                                }
                            }
                            LiveCommand::MarkRead {
                                account_id,
                                jid,
                                wa_ids,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    tokio::spawn(async move {
                                        if let Ok(target) = jid.parse::<Jid>() {
                                            let refs: Vec<&str> =
                                                wa_ids.iter().map(|s| s.as_str()).collect();
                                            let _ = client.mark_as_read(&target, None, &refs).await;
                                        }
                                    });
                                }
                            }
                            LiveCommand::SyncContactsAndGroups { account_id } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        // 1. Replay phonebook contacts from WhatsApp app-state so
                                        // saved names (full_name / first_name) arrive via ContactUpdate.
                                        let _ = client
                                            .resync_app_state(
                                                [WAPatchName::CriticalUnblockLow],
                                                AppStateResyncMode::Snapshot,
                                            )
                                            .await;

                                        // 2. Fetch all participating groups to populate group titles
                                        // and member counts immediately.
                                        if let Ok(groups) = client.groups().list_participating().await {
                                            for g in groups {
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::ContactDetails {
                                                        account_id,
                                                        jid: g.id.to_string(),
                                                        pn_jid: None,
                                                        lid_jid: None,
                                                        display_name: g.subject,
                                                        about: None,
                                                        is_business: false,
                                                        participant_count: g.participant_count,
                                                        participants: Vec::new(),
                                                    },
                                                );
                                            }
                                        }
                                    });
                                }
                            }
                            LiveCommand::EnrichChats {
                                account_id,
                                targets,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        // Batch-fetch DM user info (PN/LID mapping, About status, Business verified name)
                                        let mut dm_jids = Vec::new();
                                        for (jid_s, alt_s, is_group) in &targets {
                                            if !is_group {
                                                let preferred = alt_s
                                                    .as_deref()
                                                    .filter(|s| s.ends_with("@s.whatsapp.net"))
                                                    .unwrap_or(jid_s.as_str());
                                                if let Ok(j) = preferred.parse::<Jid>() {
                                                    dm_jids.push(j);
                                                }
                                            }
                                        }
                                        for chunk in dm_jids.chunks(25) {
                                            if let Ok(map) = client.contacts().get_user_info(chunk).await {
                                                for (jid, info) in map {
                                                    let verified = info
                                                        .verified_name
                                                        .as_ref()
                                                        .and_then(|v| v.name.clone())
                                                        .filter(|s| !s.trim().is_empty());
                                                    emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::ContactDetails {
                                                            account_id,
                                                            jid: jid.to_string(),
                                                            pn_jid: info.pn_jid.map(|j| j.to_string()),
                                                            lid_jid: info.lid.map(|j| j.to_string()),
                                                            display_name: verified,
                                                            about: info
                                                                .status
                                                                .filter(|s| !s.trim().is_empty()),
                                                            is_business: info.is_business,
                                                            participant_count: None,
                                                            participants: Vec::new(),
                                                        },
                                                    );
                                                }
                                            }
                                        }

                                        // Fetch profile pictures for up to 24 visible chats
                                        for (jid_s, alt_s, is_group) in targets.into_iter().take(24) {
                                            let lookup_jid = alt_s
                                                .as_deref()
                                                .filter(|s| !is_group && s.ends_with("@s.whatsapp.net"))
                                                .unwrap_or(jid_s.as_str());
                                            if let Ok(parsed) = lookup_jid.parse::<Jid>() {
                                                if let Some(path) =
                                                    fetch_and_cache_avatar(&client, account_id, &parsed, is_group, false)
                                                        .await
                                                {
                                                    emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::AvatarLoaded {
                                                            account_id,
                                                            jid: jid_s,
                                                            path,
                                                        },
                                                    );
                                                }
                                            }
                                        }
                                    });
                                }
                            }
                            LiveCommand::FetchContactDetails {
                                account_id,
                                jid,
                                alt_jid,
                                is_group,
                            } => {
                                if let Some(sess) = sessions.get(&account_id) {
                                    let client = sess.client.clone();
                                    let tx = evt_tx.clone();
                                    let wk = worker_waker.clone();
                                    tokio::spawn(async move {
                                        let lookup_str = alt_jid
                                            .as_deref()
                                            .filter(|s| !is_group && s.ends_with("@s.whatsapp.net"))
                                            .unwrap_or(jid.as_str());
                                        let Ok(parsed) = lookup_str.parse::<Jid>() else {
                                            return;
                                        };

                                        if is_group {
                                            if let Ok(meta) = client.groups().fetch_metadata(&parsed).await {
                                                let count = meta.participants.len() as u32;
                                                let members: Vec<String> = meta
                                                    .participants
                                                    .iter()
                                                    .map(|p| {
                                                        p.phone_number
                                                            .as_ref()
                                                            .map(|pn| friendly_jid_name(&pn.to_string()))
                                                            .unwrap_or_else(|| {
                                                                friendly_jid_name(&p.jid.to_string())
                                                            })
                                                    })
                                                    .collect();
                                                emit(
                                                    &tx,
                                                    &wk,
                                                    LiveEvent::ContactDetails {
                                                        account_id,
                                                        jid: jid.clone(),
                                                        pn_jid: None,
                                                        lid_jid: None,
                                                        display_name: meta.subject,
                                                        about: None,
                                                        is_business: false,
                                                        participant_count: Some(count),
                                                        participants: members,
                                                    },
                                                );
                                            }
                                        } else {
                                            let _ = client.presence().subscribe(parsed.clone()).await;
                                            if let Ok(map) =
                                                client.contacts().get_user_info(&[parsed.clone()]).await
                                            {
                                                if let Some(info) = map.values().next() {
                                                    let verified = info
                                                        .verified_name
                                                        .as_ref()
                                                        .and_then(|v| v.name.clone())
                                                        .filter(|s| !s.trim().is_empty());
                                                    emit(
                                                        &tx,
                                                        &wk,
                                                        LiveEvent::ContactDetails {
                                                            account_id,
                                                            jid: jid.clone(),
                                                            pn_jid: info
                                                                .pn_jid
                                                                .as_ref()
                                                                .map(|j| j.to_string()),
                                                            lid_jid: info
                                                                .lid
                                                                .as_ref()
                                                                .map(|j| j.to_string()),
                                                            display_name: verified,
                                                            about: info
                                                                .status
                                                                .clone()
                                                                .filter(|s| !s.trim().is_empty()),
                                                            is_business: info.is_business,
                                                            participant_count: None,
                                                            participants: Vec::new(),
                                                        },
                                                    );
                                                }
                                            }
                                        }

                                        if let Some(path) =
                                            fetch_and_cache_avatar(&client, account_id, &parsed, is_group, true)
                                                .await
                                        {
                                            emit(
                                                &tx,
                                                &wk,
                                                LiveEvent::AvatarLoaded {
                                                    account_id,
                                                    jid,
                                                    path,
                                                },
                                            );
                                        }
                                    });
                                }
                            }
                            LiveCommand::Disconnect { account_id } => {
                                sessions.remove(&account_id);
                                emit(
                                    &evt_tx,
                                    &worker_waker,
                                    LiveEvent::LinkStatus {
                                        account_id,
                                        status: LiveLinkStatus::Offline,
                                    },
                                );
                            }
                            LiveCommand::Logout {
                                account_id,
                                db_path,
                            } => {
                                if let Some(sess) = sessions.remove(&account_id) {
                                    let _ = sess.client.logout().await;
                                    drop(sess.handle);
                                }
                                let _ = std::fs::remove_file(&db_path);
                                let _ = std::fs::remove_file(format!("{}-wal", db_path.display()));
                                let _ = std::fs::remove_file(format!("{}-shm", db_path.display()));
                                purge_account_local_files(account_id);
                                emit(
                                    &evt_tx,
                                    &worker_waker,
                                    LiveEvent::LinkStatus {
                                        account_id,
                                        status: LiveLinkStatus::LoggedOut,
                                    },
                                );
                            }
                        }
                    }
                });
            })
            .expect("spawn live WhatsApp worker thread");

        Self {
            cmd_tx,
            evt_rx,
            waker,
        }
    }

    pub fn send(&self, cmd: LiveCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn drain_events(&self) -> Vec<LiveEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.evt_rx.try_recv() {
            out.push(ev);
        }
        out
    }
}

struct ActiveSession {
    handle: BotHandle,
    client: Arc<Client>,
    connected: Arc<std::sync::atomic::AtomicBool>,
    pairing_phone: Arc<Mutex<Option<String>>>,
}

struct BridgeEventHandler {
    account_id: u64,
    db_path: PathBuf,
    evt_tx: mpsc::Sender<LiveEvent>,
    cmd_tx: tokio_mpsc::UnboundedSender<LiveCommand>,
    waker: UiWaker,
    connected: Arc<std::sync::atomic::AtomicBool>,
    pairing_phone: Arc<Mutex<Option<String>>>,
}

fn zapfast_device_name() -> String {
    let host = std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .unwrap_or_default();
    let host = host.trim();
    if host.is_empty() {
        "Obsidian Chat".to_owned()
    } else {
        format!("Obsidian Chat ({host})")
    }
}

fn zapfast_app_version() -> wa::device_props::AppVersion {
    let mut parts = env!("CARGO_PKG_VERSION")
        .split('.')
        .map(|part| part.parse::<u32>().ok());
    let mut proto = wa::device_props::AppVersion::default();
    proto.primary = parts.next().flatten();
    proto.secondary = parts.next().flatten();
    proto.tertiary = parts.next().flatten();
    proto
}

impl EventHandler for BridgeEventHandler {
    fn handle_event(&self, event: Arc<Event>) {
        match event.as_ref() {
            Event::PairingQrCode(qr) => {
                // ZapFast native camera deep-link prefix: allows even the stock phone camera
                // to open WhatsApp directly at Linked devices.
                let deep_link = format!("{NATIVE_CAMERA_DEEP_LINK_PREFIX}{}", qr.code);
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::LinkStatus {
                        account_id: self.account_id,
                        status: LiveLinkStatus::QrCode(deep_link),
                    },
                );
            }
            Event::PairingQrCodesExhausted(exhausted) => {
                // ZapFast relink: WhatsApp serves 6 QR refs then shuts down the client.
                // Spinning up a fresh client over the same device store immediately fetches fresh refs.
                if exhausted.disconnected {
                    let _ = self.cmd_tx.send(LiveCommand::Relink {
                        account_id: self.account_id,
                        db_path: self.db_path.clone(),
                    });
                }
            }
            Event::PairingCode(pc) => {
                let phone = self
                    .pairing_phone
                    .lock()
                    .ok()
                    .and_then(|g| g.clone())
                    .unwrap_or_default();
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::LinkStatus {
                        account_id: self.account_id,
                        status: LiveLinkStatus::PairCode {
                            code: pc.code.clone(),
                            phone,
                        },
                    },
                );
            }
            Event::PairingCodeRefresh(_) => {
                if let Some(phone) = self.pairing_phone.lock().ok().and_then(|g| g.clone()) {
                    let _ = self.cmd_tx.send(LiveCommand::PairWithPhone {
                        account_id: self.account_id,
                        phone,
                    });
                }
            }
            Event::PairingCodeError(err) => {
                if let Ok(mut g) = self.pairing_phone.lock() {
                    *g = None;
                }
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::LinkStatus {
                        account_id: self.account_id,
                        status: LiveLinkStatus::Error(format!(
                            "Could not link by phone number: {}",
                            err.error
                        )),
                    },
                );
            }
            Event::PairSuccess(ok) => {
                if let Ok(mut g) = self.pairing_phone.lock() {
                    *g = None;
                }
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::LinkStatus {
                        account_id: self.account_id,
                        status: LiveLinkStatus::Paired {
                            jid: Some(ok.id.to_string()),
                        },
                    },
                );
            }
            Event::PairError(err) => {
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::LinkStatus {
                        account_id: self.account_id,
                        status: LiveLinkStatus::Error(err.error.clone()),
                    },
                );
            }
            Event::Connected(_) => {
                self.connected
                    .store(true, std::sync::atomic::Ordering::Relaxed);
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::LinkStatus {
                        account_id: self.account_id,
                        status: LiveLinkStatus::Connected { jid: None },
                    },
                );
            }
            Event::Disconnected(d) => {
                self.connected
                    .store(false, std::sync::atomic::Ordering::Relaxed);
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::LinkStatus {
                        account_id: self.account_id,
                        status: LiveLinkStatus::Disconnected(format!("{:?}", d.reason)),
                    },
                );
            }
            Event::LoggedOut(_) => {
                self.connected
                    .store(false, std::sync::atomic::Ordering::Relaxed);
                if let Ok(mut g) = self.pairing_phone.lock() {
                    *g = None;
                }
                purge_account_local_files(self.account_id);
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::LinkStatus {
                        account_id: self.account_id,
                        status: LiveLinkStatus::LoggedOut,
                    },
                );
            }
            Event::HistorySync(lazy) => {
                let progress = lazy.progress();
                if let Some(sync) = lazy.get() {
                    let pushnames_vec: Vec<(String, String)> = sync
                        .pushnames
                        .iter()
                        .filter_map(|p| {
                            let id = p.id.clone()?;
                            let name = p.pushname.clone().filter(|s| !s.trim().is_empty())?;
                            Some((id, name))
                        })
                        .collect();
                    let pushnames: HashMap<&str, &str> = pushnames_vec
                        .iter()
                        .map(|(k, v)| (k.as_str(), v.as_str()))
                        .collect();

                    let mut synced_chats = Vec::new();
                    for conv in &sync.conversations {
                        let jid = conv.id.clone();
                        if jid.is_empty()
                            || jid == "status@broadcast"
                            || jid.ends_with("@newsletter")
                        {
                            continue;
                        }
                        let is_group = jid.ends_with("@g.us");
                        let alt_jid = if jid.ends_with("@lid") {
                            conv.pn_jid.clone().filter(|s| !s.is_empty())
                        } else {
                            conv.lid_jid.clone().filter(|s| !s.is_empty())
                        };
                        let name = conv
                            .display_name
                            .as_deref()
                            .filter(|s| !s.trim().is_empty())
                            .or_else(|| conv.name.as_deref().filter(|s| !s.trim().is_empty()))
                            .or_else(|| pushnames.get(jid.as_str()).copied())
                            .or_else(|| {
                                alt_jid
                                    .as_deref()
                                    .and_then(|a| pushnames.get(a).copied())
                            })
                            .map(ToOwned::to_owned)
                            .unwrap_or_else(|| {
                                friendly_jid_name(alt_jid.as_deref().unwrap_or(&jid))
                            });

                        // Parse ALL messages in the conversation FIRST, then sort chronologically
                        // and keep the newest 80. WhatsApp HistorySync often delivers messages
                        // newest-first, so slicing before sorting previously dropped recent messages!
                        let mut msgs = Vec::new();
                        for hmsg in &conv.messages {
                            let Some(info) = hmsg.message.as_option() else {
                                continue;
                            };
                            let Some(wa_msg) = info.message.as_option() else {
                                continue;
                            };
                            let Some(body) = describe_wa_message(wa_msg) else {
                                continue;
                            };
                            let key = &info.key;
                            let outgoing = key.from_me.unwrap_or(false);
                            let wa_id = key.id.clone().unwrap_or_default();
                            let ts = info.message_timestamp.unwrap_or(0) as i64;
                            let sender = if outgoing {
                                "You".to_owned()
                            } else {
                                info.push_name
                                    .as_deref()
                                    .filter(|s| !s.trim().is_empty())
                                    .map(ToOwned::to_owned)
                                    .unwrap_or_else(|| name.clone())
                            };
                            let status = match info.status {
                                Some(wa::web_message_info::Status::READ)
                                | Some(wa::web_message_info::Status::PLAYED) => DeliveryStatus::Read,
                                Some(wa::web_message_info::Status::DELIVERY_ACK) => {
                                    DeliveryStatus::Delivered
                                }
                                _ => DeliveryStatus::Sent,
                            };
                            let (time_label, _) = format_unix_ts(ts);
                            msgs.push(LiveMessageData {
                                wa_id,
                                sender,
                                outgoing,
                                timestamp_secs: ts,
                                time_label,
                                body,
                                status,
                            });
                        }
                        msgs.sort_by_key(|m| m.timestamp_secs);
                        if msgs.len() > 80 {
                            let drop_n = msgs.len() - 80;
                            msgs.drain(0..drop_n);
                        }
                        let conv_ts = conv.conversation_timestamp.map(|t| t as i64).unwrap_or(0);
                        let msg_ts = msgs.last().map(|m| m.timestamp_secs).unwrap_or(0);
                        let last_ts = conv_ts.max(msg_ts);

                        synced_chats.push(LiveChatSync {
                            jid,
                            alt_jid,
                            name,
                            is_group,
                            unread_count: conv.unread_count.unwrap_or(0) as usize,
                            pinned: conv.pinned.unwrap_or(0) > 0,
                            muted: conv.mute_end_time.unwrap_or(0) != 0,
                            archived: conv.archived.unwrap_or(false),
                            last_timestamp_secs: last_ts,
                            messages: msgs,
                        });
                    }
                    if !synced_chats.is_empty() || !pushnames_vec.is_empty() {
                        synced_chats.sort_by(|a, b| b.last_timestamp_secs.cmp(&a.last_timestamp_secs));
                        emit(
                            &self.evt_tx,
                            &self.waker,
                            LiveEvent::HistoryBatch {
                                account_id: self.account_id,
                                chats: synced_chats,
                                pushnames: pushnames_vec,
                                progress,
                            },
                        );
                    }
                }
            }
            Event::ContactUpdate(u) => {
                let jid = u.jid.to_string();
                let alt_jid = if jid.ends_with("@lid") {
                    u.action.pn_jid.clone().filter(|s| !s.is_empty())
                } else {
                    u.action.lid_jid.clone().filter(|s| !s.is_empty())
                };
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::ContactName {
                        account_id: self.account_id,
                        jid,
                        alt_jid,
                        full_name: u.action.full_name.clone().filter(|s| !s.trim().is_empty()),
                        first_name: u.action.first_name.clone().filter(|s| !s.trim().is_empty()),
                    },
                );
            }
            Event::Presence(p) => {
                let presence_text = match p.status {
                    PresenceStatus::Available => "online".to_owned(),
                    PresenceStatus::Unavailable => {
                        if let Some(last) = p.last_seen {
                            let (tm, dt) = format_unix_ts(last.as_secs());
                            if dt == "Today" {
                                format!("last seen today at {tm}")
                            } else if dt == "Yesterday" {
                                format!("last seen yesterday at {tm}")
                            } else {
                                format!("last seen {dt}")
                            }
                        } else {
                            "offline".to_owned()
                        }
                    }
                    _ => "offline".to_owned(),
                };
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::PresenceUpdate {
                        account_id: self.account_id,
                        jid: p.from.to_string(),
                        presence_text,
                    },
                );
            }
            Event::UserAboutUpdate(u) => {
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::UserAboutUpdate {
                        account_id: self.account_id,
                        jid: u.jid.to_string(),
                        about: u.status.clone(),
                    },
                );
            }
            Event::Messages(batch) => {
                for inbound in batch.iter() {
                    let chat_jid = inbound.info.source.chat.to_non_ad().to_string();
                    if chat_jid == "status@broadcast" || chat_jid.ends_with("@newsletter") {
                        continue;
                    }
                    let outgoing = inbound.info.source.is_from_me;
                    let is_group = inbound.info.source.is_group;
                    let alt_jid = if is_group {
                        None
                    } else if outgoing {
                        inbound
                            .info
                            .source
                            .recipient_alt
                            .as_ref()
                            .or(inbound.info.source.sender_alt.as_ref())
                            .map(|j| j.to_non_ad().to_string())
                            .filter(|s| s != &chat_jid)
                    } else {
                        inbound
                            .info
                            .source
                            .sender_alt
                            .as_ref()
                            .or(inbound.info.source.recipient_alt.as_ref())
                            .map(|j| j.to_non_ad().to_string())
                            .filter(|s| s != &chat_jid)
                    };

                    // Handle live message edits & deletions (revokes) before regular body decoding
                    let base_msg = inbound.message.get_base_message();
                    if let Some(proto) = base_msg.protocol_message.as_option() {
                        if let Some(target_id) =
                            proto.key.as_option().and_then(|k| k.id.clone())
                        {
                            match proto.r#type {
                                Some(wa::message::protocol_message::Type::MESSAGE_EDIT) => {
                                    if let Some(edited) = proto.edited_message.as_option() {
                                        if let Some(new_body) = describe_wa_message(edited) {
                                            emit(
                                                &self.evt_tx,
                                                &self.waker,
                                                LiveEvent::MessageEdited {
                                                    account_id: self.account_id,
                                                    chat_jid: chat_jid.clone(),
                                                    alt_jid: alt_jid.clone(),
                                                    target_wa_id: target_id,
                                                    new_body,
                                                },
                                            );
                                            continue;
                                        }
                                    }
                                }
                                Some(wa::message::protocol_message::Type::REVOKE) => {
                                    emit(
                                        &self.evt_tx,
                                        &self.waker,
                                        LiveEvent::MessageRevoked {
                                            account_id: self.account_id,
                                            chat_jid: chat_jid.clone(),
                                            alt_jid: alt_jid.clone(),
                                            target_wa_id: target_id,
                                        },
                                    );
                                    continue;
                                }
                                _ => {}
                            }
                        }
                    }

                    let Some(body) = describe_wa_message(&inbound.message) else {
                        continue;
                    };
                    let push = inbound.info.push_name.as_str().trim();
                    let sender = if outgoing {
                        "You".to_owned()
                    } else if !push.is_empty() {
                        push.to_owned()
                    } else {
                        friendly_jid_name(&inbound.info.source.sender.to_non_ad().to_string())
                    };
                    let chat_name = if !is_group && !outgoing && !push.is_empty() {
                        push.to_owned()
                    } else {
                        friendly_jid_name(alt_jid.as_deref().unwrap_or(&chat_jid))
                    };
                    let ts = inbound.info.timestamp.as_secs();
                    let (time_label, _) = format_unix_ts(ts);
                    emit(
                        &self.evt_tx,
                        &self.waker,
                        LiveEvent::InboundMessage {
                            account_id: self.account_id,
                            chat_jid,
                            alt_jid,
                            chat_name,
                            is_group,
                            msg: LiveMessageData {
                                wa_id: inbound.info.id.to_string(),
                                sender,
                                outgoing,
                                timestamp_secs: ts,
                                time_label,
                                body,
                                status: DeliveryStatus::Delivered,
                            },
                        },
                    );
                }
            }
            Event::ChatPresence(cp) => {
                let chat_jid = cp.source.chat.to_non_ad().to_string();
                let alt_jid = cp
                    .source
                    .sender_alt
                    .as_ref()
                    .or(cp.source.recipient_alt.as_ref())
                    .map(|j| j.to_non_ad().to_string());
                let typing = match cp.state {
                    ChatActivity::Typing => Some("typing…".to_owned()),
                    ChatActivity::RecordingAudio => Some("recording audio…".to_owned()),
                    ChatActivity::Idle | _ => None,
                };
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::TypingUpdate {
                        account_id: self.account_id,
                        chat_jid,
                        alt_jid,
                        typing,
                    },
                );
            }
            Event::Receipt(r) => {
                let status = match r.r#type {
                    ReceiptType::Read | ReceiptType::ReadSelf | ReceiptType::Played => {
                        Some(DeliveryStatus::Read)
                    }
                    ReceiptType::Delivered => Some(DeliveryStatus::Delivered),
                    _ => None,
                };
                if let Some(status) = status {
                    let alt_jid = r
                        .source
                        .sender_alt
                        .as_ref()
                        .or(r.source.recipient_alt.as_ref())
                        .map(|j| j.to_non_ad().to_string());
                    emit(
                        &self.evt_tx,
                        &self.waker,
                        LiveEvent::ReceiptUpdate {
                            account_id: self.account_id,
                            chat_jid: r.source.chat.to_non_ad().to_string(),
                            alt_jid,
                            wa_ids: r.message_ids.iter().map(|s| s.to_string()).collect(),
                            status,
                        },
                    );
                }
            }
            Event::PinUpdate(u) => {
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::ChatStateSync {
                        account_id: self.account_id,
                        jid: u.jid.to_non_ad().to_string(),
                        pinned: u.action.pinned,
                        muted: None,
                        archived: None,
                        mark_read: None,
                        deleted: false,
                        cleared: false,
                    },
                );
            }
            Event::MuteUpdate(u) => {
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::ChatStateSync {
                        account_id: self.account_id,
                        jid: u.jid.to_non_ad().to_string(),
                        pinned: None,
                        muted: u.action.muted,
                        archived: None,
                        mark_read: None,
                        deleted: false,
                        cleared: false,
                    },
                );
            }
            Event::ArchiveUpdate(u) => {
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::ChatStateSync {
                        account_id: self.account_id,
                        jid: u.jid.to_non_ad().to_string(),
                        pinned: None,
                        muted: None,
                        archived: u.action.archived,
                        mark_read: None,
                        deleted: false,
                        cleared: false,
                    },
                );
            }
            Event::MarkChatAsReadUpdate(u) => {
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::ChatStateSync {
                        account_id: self.account_id,
                        jid: u.jid.to_non_ad().to_string(),
                        pinned: None,
                        muted: None,
                        archived: None,
                        mark_read: u.action.read,
                        deleted: false,
                        cleared: false,
                    },
                );
            }
            Event::DeleteChatUpdate(u) => {
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::ChatStateSync {
                        account_id: self.account_id,
                        jid: u.jid.to_non_ad().to_string(),
                        pinned: None,
                        muted: None,
                        archived: None,
                        mark_read: None,
                        deleted: true,
                        cleared: false,
                    },
                );
            }
            Event::ClearChatUpdate(u) => {
                emit(
                    &self.evt_tx,
                    &self.waker,
                    LiveEvent::ChatStateSync {
                        account_id: self.account_id,
                        jid: u.jid.to_non_ad().to_string(),
                        pinned: None,
                        muted: None,
                        archived: None,
                        mark_read: None,
                        deleted: false,
                        cleared: true,
                    },
                );
            }
            _ => {}
        }
    }
}

fn emit(tx: &mpsc::Sender<LiveEvent>, waker: &UiWaker, ev: LiveEvent) {
    let _ = tx.send(ev);
    waker.wake();
}

fn describe_wa_message(msg: &wa::Message) -> Option<String> {
    let base = msg.get_base_message();
    if let Some(text) = base.text_content() {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_owned());
        }
    }
    if let Some(img) = base.image_message.as_option() {
        if let Some(cap) = img.caption.as_deref().filter(|s| !s.trim().is_empty()) {
            return Some(format!("Photo: {}", cap.trim()));
        }
        return Some("Photo".to_owned());
    }
    if let Some(vid) = base.video_message.as_option() {
        if let Some(cap) = vid.caption.as_deref().filter(|s| !s.trim().is_empty()) {
            return Some(format!("Video: {}", cap.trim()));
        }
        return Some("Video".to_owned());
    }
    if base.audio_message.as_option().is_some() {
        return Some("Voice message".to_owned());
    }
    if let Some(doc) = base.document_message.as_option() {
        let name = doc
            .file_name
            .as_deref()
            .or(doc.title.as_deref())
            .unwrap_or("Document");
        return Some(format!("File: {name}"));
    }
    if base.sticker_message.as_option().is_some() {
        return Some("Sticker".to_owned());
    }
    if base.location_message.as_option().is_some()
        || base.live_location_message.as_option().is_some()
    {
        return Some("Location shared".to_owned());
    }
    if let Some(contact) = base.contact_message.as_option() {
        let cname = contact.display_name.as_deref().unwrap_or("Contact");
        return Some(format!("Contact: {cname}"));
    }
    if base.contacts_array_message.as_option().is_some() {
        return Some("Shared contacts".to_owned());
    }
    if base.ptv_message.as_option().is_some() {
        return Some("Video note".to_owned());
    }
    if let Some(poll) = base.poll_creation_message.as_option() {
        let q = poll.name.as_deref().unwrap_or("Poll");
        return Some(format!("Poll: {q}"));
    }
    None
}

pub fn friendly_jid_name(jid: &str) -> String {
    let user = jid.split('@').next().unwrap_or(jid);
    let user = user.split(':').next().unwrap_or(user);
    if user.chars().all(|c| c.is_ascii_digit()) && user.len() >= 7 {
        format!("+{user}")
    } else if user.is_empty() {
        jid.to_owned()
    } else {
        user.to_owned()
    }
}

pub fn format_unix_ts(ts_secs: i64) -> (String, String) {
    if ts_secs <= 0 {
        return (String::new(), "Today".to_owned());
    }
    let Some(dt) = Local.timestamp_opt(ts_secs, 0).single() else {
        return (String::new(), "Today".to_owned());
    };
    let today = Local::now().date_naive();
    let msg_date = dt.date_naive();
    let time_label = dt.format("%H:%M").to_string();
    let date_label = if msg_date == today {
        "Today".to_owned()
    } else if Some(msg_date) == today.pred_opt() {
        "Yesterday".to_owned()
    } else {
        dt.format("%A, %-d %B %Y").to_string()
    };
    (time_label, date_label)
}

pub fn session_db_path(account_id: u64) -> PathBuf {
    crate::model::app_data_dir()
        .join("sessions")
        .join(format!("account_{account_id}.db"))
}

pub fn has_saved_session(account_id: u64) -> bool {
    let p = session_db_path(account_id);
    std::fs::metadata(p).map(|m| m.len() > 0).unwrap_or(false)
}

/// Removes an account's isolated SQLite session database and all cached contact avatars on disk.
pub fn purge_account_local_files(account_id: u64) {
    let db_path = session_db_path(account_id);
    let _ = std::fs::remove_file(&db_path);
    let _ = std::fs::remove_file(format!("{}-wal", db_path.display()));
    let _ = std::fs::remove_file(format!("{}-shm", db_path.display()));

    let avatar_dir = crate::model::app_data_dir().join("avatars");
    let prefix = format!("acc_{account_id}_");
    if let Ok(entries) = std::fs::read_dir(&avatar_dir) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                if name.starts_with(&prefix) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
}

fn avatar_cache_path(account_id: u64, jid: &Jid) -> PathBuf {
    let sanitized: String = jid
        .to_string()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    crate::model::app_data_dir()
        .join("avatars")
        .join(format!("acc_{account_id}_{sanitized}.img"))
}

async fn fetch_and_cache_avatar(
    client: &Arc<Client>,
    account_id: u64,
    jid: &Jid,
    is_group: bool,
    force_refresh: bool,
) -> Option<PathBuf> {
    let path = avatar_cache_path(account_id, jid);
    if !force_refresh && std::fs::metadata(&path).map(|m| m.len() > 64).unwrap_or(false) {
        return Some(path);
    }
    let target = if is_group {
        ProfilePictureTarget::Group(jid)
    } else {
        ProfilePictureTarget::Contact(jid)
    };
    let request = ProfilePictureRequest::new(target, ProfilePictureType::Preview);
    let pic = client
        .pictures()
        .lookup(request)
        .await
        .ok()?
        .into_found()?;
    if pic.url.is_empty() {
        return None;
    }
    let resp = client
        .http_client()
        .execute(HttpRequest::get(pic.url))
        .await
        .ok()?;
    if resp.body.len() < 64 {
        return None;
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&path, &resp.body).ok()?;
    Some(path)
}

/// Runs a short headless live handshake against WhatsApp servers to verify
/// real WebSocket + QR generation works on this machine, then cleans up.
pub fn self_test_live_qr() -> Result<String, String> {
    let temp_db = std::env::temp_dir().join(format!(
        "obsidian_chat_qr_test_{}.db",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&temp_db);

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;

    let result = rt.block_on(async {
        let store = SqliteStore::open(&temp_db.to_string_lossy())
            .await
            .map_err(|e| e.to_string())?;
        let (tx, mut rx) = tokio_mpsc::unbounded_channel::<String>();
        struct TestHandler(tokio_mpsc::UnboundedSender<String>);
        impl EventHandler for TestHandler {
            fn handle_event(&self, event: Arc<Event>) {
                if let Event::PairingQrCode(qr) = event.as_ref() {
                    let _ = self.0.send(qr.code.clone());
                }
            }
        }
        let bot = Bot::builder()
            .with_backend(store)
            .with_device_props(
                DevicePropsOverride::new()
                    .with_os("Obsidian Chat")
                    .with_platform_type(wa::device_props::PlatformType::DESKTOP),
            )
            .with_event_handler(TestHandler(tx))
            .build()
            .await
            .map_err(|e| e.to_string())?;

        let handle = bot.spawn();
        let res = match tokio::time::timeout(std::time::Duration::from_secs(18), rx.recv()).await {
            Ok(Some(code)) => Ok(code),
            Ok(None) => Err("Event channel closed before QR arrived".to_owned()),
            Err(_) => Err("Timed out waiting for live QR code from WhatsApp".to_owned()),
        };
        drop(handle);
        res
    });

    let _ = std::fs::remove_file(&temp_db);
    let _ = std::fs::remove_file(format!("{}-wal", temp_db.display()));
    let _ = std::fs::remove_file(format!("{}-shm", temp_db.display()));
    result
}
