use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Margin, RichText, ScrollArea, Sense, Stroke,
    TextEdit, Ui, pos2, vec2,
};

use crate::app::ObsidianApp;
use crate::live::LiveLinkStatus;
use crate::model::{AccountProvider, ChatFilter, DeliveryStatus, MobileTab};
use crate::theme::{
    Icon, Palette, icon_button, lerp_color, paint_avatar, paint_icon, paint_provider_badge,
    paint_zap_account_badge, pill_chip, toggle_switch,
};

/// Thumb-friendly 4-tab bottom navigation bar for Android & compact mobile viewports.
pub fn show_bottom_nav(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let total_unread: usize = app
        .accounts
        .iter()
        .filter(|a| a.enabled)
        .map(|a| {
            if a.provider.is_web_app() {
                app.teams.unread_count(a.id)
            } else {
                a.unread_total()
            }
        })
        .sum();
    let enabled_networks = app.accounts.iter().filter(|a| a.enabled).count();

    egui::Panel::bottom("mobile-bottom-nav")
        .resizable(false)
        .exact_size(62.0)
        .show_separator_line(false)
        .frame(Frame::new().fill(palette.rail).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let r = ui.max_rect();
            ui.painter().line_segment(
                [r.left_top(), r.right_top()],
                Stroke::new(1.0, palette.outline),
            );

            let tabs = [
                (MobileTab::Inbox, Icon::Chats, "Inbox", total_unread),
                (MobileTab::Starred, Icon::Star, "Starred", 0),
                (
                    MobileTab::Networks,
                    Icon::Grid,
                    "Networks",
                    enabled_networks,
                ),
                (MobileTab::Settings, Icon::Settings, "Settings", 0),
            ];

            let col_w = (r.width() / 4.0).max(56.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (tab, icon, label, badge) in tabs {
                    let selected = app.mobile_tab == tab;
                    let (btn_r, resp) = ui.allocate_exact_size(vec2(col_w, 60.0), Sense::click());
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if selected {
                        let pill_r = egui::Rect::from_center_size(
                            pos2(btn_r.center().x, btn_r.top() + 3.0),
                            vec2(30.0, 3.0),
                        );
                        ui.painter()
                            .rect_filled(pill_r, CornerRadius::same(2), palette.accent);
                    }
                    let fg = if selected {
                        palette.accent
                    } else if resp.hovered() {
                        palette.text
                    } else {
                        palette.secondary
                    };
                    let ic_r = egui::Rect::from_center_size(
                        pos2(btn_r.center().x, btn_r.top() + 22.0),
                        vec2(20.0, 20.0),
                    );
                    paint_icon(ui.painter(), ic_r, icon, fg);

                    if badge > 0 && matches!(tab, MobileTab::Inbox) {
                        let btxt = if badge > 99 {
                            "99+".to_owned()
                        } else {
                            badge.to_string()
                        };
                        let bc = pos2(ic_r.right() + 5.0, ic_r.top() + 2.0);
                        let bw = (btxt.len() as f32 * 6.5 + 6.0).max(16.0);
                        let br = egui::Rect::from_center_size(bc, vec2(bw, 14.0));
                        ui.painter()
                            .rect_filled(br, CornerRadius::same(7), palette.accent);
                        ui.painter().text(
                            br.center(),
                            Align2::CENTER_CENTER,
                            btxt,
                            FontId::proportional(9.5),
                            palette.on_accent,
                        );
                    }

                    ui.painter().text(
                        pos2(btn_r.center().x, btn_r.top() + 44.0),
                        Align2::CENTER_CENTER,
                        label,
                        FontId::proportional(11.0),
                        fg,
                    );

                    if resp.clicked() {
                        if tab == MobileTab::Inbox {
                            app.mobile_show_conversation = false;
                            app.contact_info_open = false;
                        } else if tab == MobileTab::Settings {
                            app.mobile_settings_in_detail = false;
                        }
                        app.mobile_tab = tab;
                    }
                }
            });
        });
}

/// Beeper-inspired local multi-account unified Inbox for mobile devices (zero Matrix server).
pub fn show_inbox(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let unified = app.settings.unified_chat;
    if !unified {
        if app.mobile_inbox_account.is_none()
            || app
                .mobile_inbox_account
                .is_some_and(|sel_id| !app.accounts.iter().any(|a| a.id == sel_id && a.enabled))
        {
            app.mobile_inbox_account = app
                .accounts
                .iter()
                .find(|a| a.id == app.active_account_id && a.enabled)
                .or_else(|| app.accounts.iter().find(|a| a.enabled))
                .map(|a| a.id);
        }
    } else if let Some(sel_id) = app.mobile_inbox_account {
        if !app.accounts.iter().any(|a| a.id == sel_id && a.enabled) {
            app.mobile_inbox_account = None;
        }
    }

    let selected_acc = app
        .mobile_inbox_account
        .and_then(|id| app.accounts.iter().find(|a| a.id == id && a.enabled))
        .map(|a| (a.id, a.name.clone(), a.provider, a.chats.is_empty()));

    let header_title = selected_acc
        .as_ref()
        .map(|(_, name, _, _)| name.as_str())
        .unwrap_or(if unified { "Unified" } else { "Inbox" });

    // 1. Top Header + Swipeable Network / Account Filter Strip
    egui::Panel::top("mobile-inbox-header")
        .resizable(false)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::symmetric(14, 10)),
        )
        .show(ui, |ui| {
            let rect = ui.max_rect();
            ui.painter().line_segment(
                [rect.left_bottom(), rect.right_bottom()],
                Stroke::new(1.0, palette.outline),
            );

            ui.horizontal(|ui| {
                let (gem_r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                paint_zap_account_badge(ui.painter(), gem_r.center(), 12.0, palette.accent, true);
                ui.add_space(4.0);
                ui.label(
                    RichText::new(header_title)
                        .size(21.0)
                        .strong()
                        .color(palette.text),
                );

                // Compact live connection pill
                let status_id = selected_acc
                    .as_ref()
                    .map(|(id, _, _, _)| *id)
                    .unwrap_or(app.active_account_id);
                let link_status = app.link_status(status_id);
                let sync_pct = app.sync_progress.get(&status_id).copied();
                let (dot_col, status_txt) = match (&link_status, sync_pct) {
                    (LiveLinkStatus::Connected { .. }, Some(pct)) => {
                        (palette.accent, format!("Sync {pct}%"))
                    }
                    (LiveLinkStatus::Connected { .. }, None) => (palette.accent, "Live".to_owned()),
                    (LiveLinkStatus::Connecting, _)
                    | (LiveLinkStatus::Paired { .. }, _)
                    | (LiveLinkStatus::RequestingPairCode { .. }, _) => {
                        (palette.warning, "Linking".to_owned())
                    }
                    (LiveLinkStatus::Disconnected(_), _) => {
                        (palette.warning, "Reconnecting".to_owned())
                    }
                    _ => (palette.secondary, "Local".to_owned()),
                };
                if selected_acc
                    .as_ref()
                    .is_none_or(|(_, _, p, _)| !p.is_web_app())
                {
                    ui.add_space(4.0);
                    let pill_resp = Frame::new()
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.outline))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(7, 2))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let (dr, _) =
                                    ui.allocate_exact_size(vec2(6.0, 6.0), Sense::hover());
                                ui.painter().circle_filled(dr.center(), 3.0, dot_col);
                                ui.label(
                                    RichText::new(status_txt)
                                        .size(10.5)
                                        .color(palette.secondary),
                                );
                            });
                        })
                        .response
                        .interact(Sense::click());
                    if pill_resp.clicked() {
                        app.link_modal_account_id = Some(status_id);
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if let Some((web_aid, _, web_prov, _)) =
                        selected_acc.as_ref().filter(|(_, _, p, _)| p.is_web_app())
                    {
                        let aid = *web_aid;
                        let prov = *web_prov;
                        if icon_button(ui, palette, Icon::Home, 32.0, false, "Web app home")
                            .clicked()
                        {
                            let home_url = app
                                .accounts
                                .iter()
                                .find(|a| a.id == aid)
                                .map(|a| {
                                    if a.teams_url.trim().is_empty() {
                                        prov.default_url().to_owned()
                                    } else {
                                        a.teams_url.clone()
                                    }
                                })
                                .unwrap_or_else(|| prov.default_url().to_owned());
                            app.teams.navigate(aid, &home_url);
                        }
                        if icon_button(ui, palette, Icon::Refresh, 32.0, false, "Reload page")
                            .clicked()
                        {
                            app.teams.reload_embedded(aid);
                        }
                        if icon_button(ui, palette, Icon::ArrowLeft, 32.0, false, "Back").clicked()
                        {
                            app.teams.go_back(aid);
                        }
                    } else {
                        if icon_button(
                            ui,
                            palette,
                            Icon::Search,
                            32.0,
                            app.quick_switcher_open,
                            "Global Search",
                        )
                        .clicked()
                        {
                            app.quick_switcher_open = !app.quick_switcher_open;
                            if app.quick_switcher_open {
                                app.quick_switcher_query.clear();
                                app.quick_switcher_selected = 0;
                                app.quick_switcher_tab = 0;
                            }
                        }
                        if icon_button(
                            ui,
                            palette,
                            Icon::Pin,
                            32.0,
                            false,
                            "Saved Messages (Note to Self)",
                        )
                        .clicked()
                        {
                            app.open_or_create_saved_messages();
                        }
                        if icon_button(ui, palette, Icon::Compose, 32.0, false, "New message")
                            .clicked()
                        {
                            app.phone_dialog.open = true;
                        }
                        if icon_button(
                            ui,
                            palette,
                            Icon::Users,
                            32.0,
                            app.new_group_modal_open,
                            "New group",
                        )
                        .clicked()
                        {
                            app.new_group_modal_open = true;
                        }
                        {
                            let (st_r, st_resp) =
                                ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                            if ui.is_rect_visible(st_r) {
                                let has_st = app
                                    .active_account()
                                    .is_some_and(|a| !a.status_updates.is_empty());
                                let fg = if app.status_modal_open || has_st {
                                    palette.accent
                                } else {
                                    palette.secondary
                                };
                                ui.painter().circle_stroke(
                                    st_r.center(),
                                    7.5,
                                    Stroke::new(1.7, fg),
                                );
                                ui.painter().circle_filled(st_r.center(), 2.3, fg);
                            }
                            if st_resp.on_hover_text("Status updates").clicked() {
                                app.status_modal_open = !app.status_modal_open;
                            }
                        }
                        if icon_button(
                            ui,
                            palette,
                            Icon::Shield,
                            32.0,
                            app.settings.privacy_blur,
                            "Privacy Blur Mode",
                        )
                        .clicked()
                        {
                            app.settings.privacy_blur = !app.settings.privacy_blur;
                            app.dirty = true;
                        }
                    }
                });
            });

            ui.add_space(8.0);

            // Horizontal Swipeable Network / Account Pill Switcher ("All" + each enabled account)
            struct AccPill {
                id: u64,
                name: String,
                color: Color32,
                unread: usize,
            }
            let acc_pills: Vec<AccPill> = app
                .accounts
                .iter()
                .filter(|a| a.enabled)
                .map(|a| {
                    let unread = if a.provider.is_web_app() {
                        app.teams.unread_count(a.id)
                    } else {
                        a.unread_total()
                    };
                    AccPill {
                        id: a.id,
                        name: a.name.clone(),
                        color: a.color(),
                        unread,
                    }
                })
                .collect();
            let combined_wa_unread: usize = app
                .accounts
                .iter()
                .filter(|a| a.enabled && !a.provider.is_web_app())
                .map(|a| a.unread_total())
                .sum();

            ScrollArea::horizontal()
                .id_salt("mobile-network-pills")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if unified {
                            let all_selected = app.mobile_inbox_account.is_none();
                            if pill_chip(ui, palette, "All", Some(combined_wa_unread), all_selected)
                                .clicked()
                            {
                                app.mobile_inbox_account = None;
                            }
                        }
                        for p in acc_pills {
                            let is_sel = app.mobile_inbox_account == Some(p.id);
                            let lbl = if p.unread > 0 {
                                format!("{}  {}", p.name, p.unread)
                            } else {
                                p.name.clone()
                            };
                            let fill = if is_sel {
                                palette.accent_dim
                            } else {
                                palette.surface
                            };
                            let stroke = if is_sel {
                                Stroke::new(1.0, palette.accent)
                            } else {
                                Stroke::new(1.0, palette.outline)
                            };
                            let resp = ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(lbl).size(12.0).color(if is_sel {
                                            palette.accent
                                        } else {
                                            palette.text
                                        }),
                                    )
                                    .fill(fill)
                                    .stroke(stroke)
                                    .corner_radius(CornerRadius::same(14)),
                                )
                                .on_hover_text(format!("Filter by {}", p.name));
                            // Subtle colored dot accent next to label inside chip isn't needed on top of text,
                            // paint a tiny dot indicator on top-left corner if unread or active
                            if is_sel {
                                ui.painter().circle_filled(
                                    pos2(resp.rect.left() + 6.0, resp.rect.center().y),
                                    2.5,
                                    p.color,
                                );
                            }
                            if resp.clicked() {
                                app.mobile_inbox_account = Some(p.id);
                                app.select_account(p.id);
                            }
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("+ Add").size(12.0).color(palette.accent),
                                )
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(14)),
                            )
                            .clicked()
                        {
                            app.open_new_account_modal();
                        }
                    });
                });
        });

    // 2. Branch cleanly if user specifically tapped a Web App or an unlinked WhatsApp account
    if let Some((acc_id, _, provider, empty_chats)) = &selected_acc {
        if provider.is_web_app() {
            crate::ui::teams::show(app, ui, palette);
            return;
        }
        let logged_out = matches!(app.link_status(*acc_id), LiveLinkStatus::LoggedOut);
        if *empty_chats || logged_out {
            crate::ui::login::show(app, ui, palette);
            return;
        }
    }

    // 3. Main Unified / Filtered Mobile Inbox Surface
    egui::CentralPanel::no_frame()
        .frame(Frame::new().fill(palette.window).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            Frame::new()
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    // Search bar
                    Frame::new()
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.outline))
                        .corner_radius(CornerRadius::same(18))
                        .inner_margin(Margin::symmetric(12, 7))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (ic_r, _) = ui.allocate_exact_size(vec2(15.0, 15.0), Sense::hover());
                                paint_icon(ui.painter(), ic_r, Icon::Search, palette.dim);
                                ui.add_space(4.0);
                                ui.add(
                                    TextEdit::singleline(&mut app.chat_search)
                                        .frame(Frame::NONE)
                                        .hint_text(
                                            RichText::new("Search all conversations…")
                                                .size(13.5)
                                                .color(palette.dim),
                                        )
                                        .desired_width((ui.available_width() - 24.0).max(80.0)),
                                );
                                if !app.chat_search.is_empty() {
                                    let (cr, cresp) =
                                        ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
                                    paint_icon(ui.painter(), cr, Icon::Close, palette.secondary);
                                    if cresp.clicked() {
                                        app.chat_search.clear();
                                    }
                                }
                            });
                        });

                    ui.add_space(8.0);

                    // Horizontal Filter Chips
                    let custom_folders = app.settings.custom_folders.clone();
                    ScrollArea::horizontal()
                        .id_salt("mobile-filter-chips")
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                for f in [
                                    ChatFilter::All,
                                    ChatFilter::Unread,
                                    ChatFilter::Favorites,
                                    ChatFilter::Groups,
                                    ChatFilter::Drafts,
                                    ChatFilter::Archived,
                                ] {
                                    let sel = app.active_custom_folder.is_none() && app.chat_filter == f;
                                    if pill_chip(ui, palette, f.label(), None, sel).clicked() {
                                        app.active_custom_folder = None;
                                        app.chat_filter = f;
                                    }
                                }
                                for fname in &custom_folders {
                                    let sel = app.active_custom_folder.as_deref() == Some(fname.as_str());
                                    if pill_chip(ui, palette, fname, None, sel).clicked() {
                                        app.active_custom_folder = if sel {
                                            None
                                        } else {
                                            Some(fname.clone())
                                        };
                                    }
                                }
                            });
                        });
                });

            // Collect lightweight unified chat indices without cloning rows every frame
            let query = app.chat_search.trim().to_lowercase();
            let active_folder = app.active_custom_folder.clone();
            let multi_wa = app
                .accounts
                .iter()
                .filter(|a| a.enabled && !a.provider.is_web_app())
                .count()
                > 1;

            let mut rows: Vec<(usize, usize, bool, i64)> = Vec::new();
            for (acc_idx, acc) in app.accounts.iter().enumerate() {
                if !acc.enabled || acc.provider.is_web_app() {
                    continue;
                }
                if let Some(filter_id) = app.mobile_inbox_account {
                    if acc.id != filter_id {
                        continue;
                    }
                }
                if matches!(app.link_status(acc.id), LiveLinkStatus::LoggedOut) {
                    continue;
                }
                for (chat_idx, c) in acc.chats.iter().enumerate() {
                    let matches_filter = if let Some(ref f) = active_folder {
                        !c.archived && c.folders.iter().any(|cf| cf == f)
                    } else {
                        match app.chat_filter {
                            ChatFilter::All => !c.archived,
                            ChatFilter::Unread => !c.archived && c.unread_count > 0,
                            ChatFilter::Private => !c.archived && !c.is_group,
                            ChatFilter::Favorites => !c.archived && c.favorite,
                            ChatFilter::Groups => !c.archived && c.is_group,
                            ChatFilter::Starred => {
                                !c.archived && c.messages.iter().any(|m| m.starred)
                            }
                            ChatFilter::Drafts => !c.archived && !c.draft.trim().is_empty(),
                            ChatFilter::Archived => c.archived,
                        }
                    };
                    if !matches_filter {
                        continue;
                    }
                    if !query.is_empty() {
                        let dname = c.display_name();
                        let prev = c.last_preview();
                        if !dname.to_lowercase().contains(&query)
                            && !c.name.to_lowercase().contains(&query)
                            && !c.phone.to_lowercase().contains(&query)
                            && !prev.to_lowercase().contains(&query)
                        {
                            continue;
                        }
                    }
                    rows.push((acc_idx, chat_idx, c.pinned, c.last_timestamp_secs));
                }
            }

            rows.sort_by_key(|r| (std::cmp::Reverse(r.2), std::cmp::Reverse(r.3)));

            let mut clicked: Option<(u64, u64)> = None;
            let mut toggle_pin: Option<(u64, u64)> = None;
            let mut mute_action: Option<(u64, u64, bool, Option<i64>)> = None;
            let mut toggle_archive: Option<(u64, u64)> = None;
            let mut toggle_unread: Option<(u64, u64)> = None;
            let mut toggle_folder: Option<(u64, u64, String)> = None;
            let privacy_blur = app.settings.privacy_blur;
            let custom_folders_menu = app.settings.custom_folders.clone();

            let parsed_q = crate::search::parse_query(&app.chat_search);
            let mut mobile_msg_hits: Vec<(u64, u64, u64, String, String, String, String)> =
                Vec::new();
            if query.chars().count() >= 2 {
                'mob_search: for acc in &app.accounts {
                    if !acc.enabled || acc.provider.is_web_app() {
                        continue;
                    }
                    if let Some(fid) = app.mobile_inbox_account {
                        if acc.id != fid {
                            continue;
                        }
                    }
                    for c in &acc.chats {
                        for m in c.messages.iter().rev() {
                            if crate::search::message_matches(
                                m,
                                &parsed_q,
                                crate::search::SearchFilterKind::All,
                            ) {
                                let snip: String = if !m.body.trim().is_empty() {
                                    m.body.replace('\n', " ").chars().take(60).collect()
                                } else if let Some(att) = &m.attachment {
                                    format!("File: {}", att.filename)
                                } else if m.voice_note.is_some() {
                                    "Voice message".to_owned()
                                } else {
                                    "Media message".to_owned()
                                };
                                mobile_msg_hits.push((
                                    acc.id,
                                    c.id,
                                    m.id,
                                    c.display_name().to_owned(),
                                    acc.name.clone(),
                                    m.timestamp.clone(),
                                    snip,
                                ));
                                if mobile_msg_hits.len() >= 15 {
                                    break 'mob_search;
                                }
                            }
                        }
                    }
                }
            }
            let mut jump_mobile_msg: Option<(u64, u64, u64)> = None;

            if unified && app.mobile_inbox_account.is_none() && query.is_empty() {
                let mob_webapps: Vec<(u64, String, Color32, usize)> = app
                    .accounts
                    .iter()
                    .filter(|a| a.enabled && a.provider.is_web_app())
                    .map(|a| (a.id, a.name.clone(), a.color(), app.teams.unread_count(a.id)))
                    .collect();
                if !mob_webapps.is_empty() {
                    let mut picked_web: Option<u64> = None;
                    Frame::new()
                        .inner_margin(Margin::symmetric(14, 2))
                        .show(ui, |ui| {
                            ScrollArea::horizontal()
                                .id_salt("mobile-unified-webapps")
                                .scroll_bar_visibility(
                                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                )
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        for (wid, wname, wcol, wunread) in &mob_webapps {
                                            let lbl = if *wunread > 0 {
                                                format!("{wname} · {wunread}")
                                            } else {
                                                wname.clone()
                                            };
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new(lbl)
                                                            .size(11.5)
                                                            .color(palette.text),
                                                    )
                                                    .fill(palette.surface)
                                                    .stroke(Stroke::new(1.0, *wcol))
                                                    .corner_radius(CornerRadius::same(12)),
                                                )
                                                .clicked()
                                            {
                                                picked_web = Some(*wid);
                                            }
                                        }
                                    });
                                });
                        });
                    if let Some(wid) = picked_web {
                        app.mobile_inbox_account = Some(wid);
                        app.select_account(wid);
                    }
                }
            }

            if app.chat_filter == ChatFilter::Unread && !rows.is_empty() {
                Frame::new()
                    .inner_margin(Margin::symmetric(14, 2))
                    .show(ui, |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Mark all read")
                                        .size(11.5)
                                        .strong()
                                        .color(palette.accent),
                                )
                                .fill(palette.accent_dim)
                                .stroke(Stroke::new(1.0, palette.accent))
                                .corner_radius(CornerRadius::same(10)),
                            )
                            .clicked()
                        {
                            app.mark_all_chats_read_all_accounts();
                        }
                    });
            }

            let mut missing_avatars: Vec<String> = Vec::new();
            if rows.is_empty()
                && mobile_msg_hits.is_empty()
                && query.is_empty()
                && app.chat_filter == ChatFilter::All
            {
                // Clean Beeper-style Local Onboarding Card (zero Matrix server)
                ui.add_space(24.0);
                Frame::new()
                    .fill(palette.panel)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(22))
                    .outer_margin(Margin::symmetric(16, 0))
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            let (gr, _) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
                            paint_zap_account_badge(ui.painter(), gr.center(), 24.0, palette.accent, true);
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new("Your unified dark inbox")
                                    .size(18.0)
                                    .strong()
                                    .color(palette.text),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(
                                    "Connect WhatsApp, Teams, Telegram, Slack or Discord directly on this device — no Matrix bridge or external servers.",
                                )
                                .size(12.5)
                                .color(palette.secondary),
                            );
                            ui.add_space(14.0);
                            let first_wa = app
                                .accounts
                                .iter()
                                .find(|a| !a.provider.is_web_app())
                                .map(|a| a.id)
                                .unwrap_or(app.active_account_id);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Link WhatsApp Account")
                                            .size(14.0)
                                            .strong()
                                            .color(palette.on_accent),
                                    )
                                    .fill(palette.accent)
                                    .corner_radius(CornerRadius::same(10))
                                    .min_size(vec2(ui.available_width(), 42.0)),
                                )
                                .clicked()
                            {
                                app.mobile_inbox_account = Some(first_wa);
                                app.select_account(first_wa);
                                if matches!(
                                    app.link_status(first_wa),
                                    LiveLinkStatus::Offline | LiveLinkStatus::LoggedOut | LiveLinkStatus::Error(_)
                                ) {
                                    app.start_live_connect(first_wa, true);
                                }
                            }
                            ui.add_space(8.0);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("+ Add Another Network")
                                            .size(13.0)
                                            .color(palette.text),
                                    )
                                    .fill(palette.surface)
                                    .stroke(Stroke::new(1.0, palette.outline_strong))
                                    .corner_radius(CornerRadius::same(10))
                                    .min_size(vec2(ui.available_width(), 38.0)),
                                )
                                .clicked()
                            {
                                app.open_new_account_modal();
                            }
                        });
                    });
            } else if rows.is_empty() && mobile_msg_hits.is_empty() {
                ui.add_space(36.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("No matching chats")
                            .size(14.5)
                            .strong()
                            .color(palette.secondary),
                    );
                    ui.label(
                        RichText::new("Try another search or filter chip")
                            .size(12.0)
                            .color(palette.dim),
                    );
                });
            } else {
                if !rows.is_empty() {
                    let accounts = &app.accounts;
                    let avatar_textures = &app.avatar_textures;
                    let mobile_inbox_account = app.mobile_inbox_account;
                    let mobile_scroll_animated =
                        !cfg!(target_os = "android") && !app.settings.reduce_motion;
                    ScrollArea::vertical()
                        .id_salt("mobile-unified-inbox-list")
                        .auto_shrink([false, !mobile_msg_hits.is_empty()])
                        .max_height(if mobile_msg_hits.is_empty() {
                            ui.available_height().max(140.0)
                        } else {
                            (ui.available_height() * 0.54).max(120.0)
                        })
                        .animated(mobile_scroll_animated)
                        .show_rows(ui, 72.0, rows.len() + 1, |ui, row_range| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for idx in row_range {
                            let width = ui.available_width();
                            if idx >= rows.len() {
                                ui.allocate_exact_size(vec2(width, 72.0), Sense::hover());
                                continue;
                            }
                            let (acc_idx, chat_idx, _, _) = rows[idx];
                            let acc = &accounts[acc_idx];
                            let acc_color = acc.color();
                            let c = &acc.chats[chat_idx];
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(width, 72.0), Sense::click());
                            {
                                let hover_t = if cfg!(target_os = "android") {
                                    0.0
                                } else {
                                    ui.ctx().animate_bool_with_time(
                                        resp.id.with("mhov"),
                                        resp.hovered(),
                                        0.12,
                                    )
                                };
                                let bg = lerp_color(Color32::TRANSPARENT, palette.surface_hover, hover_t);
                                if bg.a() > 0 {
                                    ui.painter().rect_filled(rect, CornerRadius::ZERO, bg);
                                }
                                ui.painter().line_segment(
                                    [
                                        pos2(rect.left() + 74.0, rect.bottom()),
                                        pos2(rect.right() - 14.0, rect.bottom()),
                                    ],
                                    Stroke::new(1.0, palette.outline),
                                );

                                // 48px circular avatar + account color dot badge (Beeper style!)
                                let av_center = pos2(rect.left() + 38.0, rect.center().y);
                                let av_rect = egui::Rect::from_center_size(av_center, vec2(48.0, 48.0));
                                let av_tex = c.avatar_path.as_ref().and_then(|p| {
                                    match avatar_textures.get(p) {
                                        Some(Some(tex)) => Some(tex),
                                        Some(None) => None,
                                        None => {
                                            missing_avatars.push(p.clone());
                                            None
                                        }
                                    }
                                });
                                if let Some(tex) = av_tex {
                                    ui.painter().image(
                                        tex.id(),
                                        av_rect,
                                        egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                } else {
                                    paint_avatar(
                                        ui.painter(),
                                        av_center,
                                        23.0,
                                        c.avatar_seed,
                                        &c.initials,
                                        false,
                                    );
                                }
                                if multi_wa || mobile_inbox_account.is_none() {
                                    let badge_c = pos2(av_rect.right() - 5.0, av_rect.bottom() - 5.0);
                                    ui.painter().circle_filled(badge_c, 7.5, palette.window);
                                    ui.painter().circle_filled(badge_c, 5.5, acc_color);
                                }

                                let text_left = rect.left() + 74.0;
                                let right_pad = rect.right() - 14.0;
                                let time_g = ui.painter().layout_no_wrap(
                                    c.last_time.clone(),
                                    FontId::proportional(11.5),
                                    if c.unread_count > 0 {
                                        palette.accent
                                    } else {
                                        palette.dim
                                    },
                                );
                                let time_w = time_g.size().x;
                                ui.painter().galley(
                                    pos2(right_pad - time_w, rect.top() + 14.0),
                                    time_g,
                                    palette.dim,
                                );

                                let name_max_w = (right_pad - time_w - text_left - 8.0).max(60.0);
                                let blur_row = privacy_blur && !resp.hovered();
                                if blur_row {
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_size(
                                            pos2(text_left, rect.top() + 15.0),
                                            vec2((name_max_w * 0.65).clamp(48.0, 140.0), 13.0),
                                        ),
                                        CornerRadius::same(5),
                                        palette.surface_active,
                                    );
                                } else {
                                    crate::emoji::paint_singleline_with_emoji(
                                        ui.painter(),
                                        ui.ctx(),
                                        pos2(text_left, rect.top() + 13.0),
                                        name_max_w,
                                        c.display_name(),
                                        FontId::proportional(15.0),
                                        palette.text,
                                    );
                                }

                                // Bottom line: ticks + preview + unread badge / pin
                                let mut badge_left = right_pad;
                                if c.unread_count > 0 {
                                    let cnt_txt = c.unread_count.to_string();
                                    let bw = (cnt_txt.len() as f32 * 7.0 + 10.0).max(20.0);
                                    let br = egui::Rect::from_min_size(
                                        pos2(right_pad - bw, rect.top() + 38.0),
                                        vec2(bw, 20.0),
                                    );
                                    ui.painter()
                                        .rect_filled(br, CornerRadius::same(10), palette.accent);
                                    ui.painter().text(
                                        br.center(),
                                        Align2::CENTER_CENTER,
                                        cnt_txt,
                                        FontId::proportional(11.0),
                                        palette.on_accent,
                                    );
                                    badge_left = br.left() - 6.0;
                                } else if c.pinned {
                                    let pr = egui::Rect::from_center_size(
                                        pos2(right_pad - 8.0, rect.top() + 47.0),
                                        vec2(12.0, 12.0),
                                    );
                                    paint_icon(ui.painter(), pr, Icon::Pin, palette.dim);
                                    badge_left = pr.left() - 6.0;
                                }
                                if c.muted {
                                    let mr = egui::Rect::from_center_size(
                                        pos2(badge_left - 7.0, rect.top() + 47.0),
                                        vec2(12.0, 12.0),
                                    );
                                    paint_icon(ui.painter(), mr, Icon::BellOff, palette.dim);
                                    badge_left = mr.left() - 6.0;
                                }

                                let has_draft = !c.draft.trim().is_empty();
                                let mut prev_x = text_left;
                                if !has_draft {
                                    if let Some(status) = c.last_outgoing_status() {
                                        let (ic, col) = match status {
                                            DeliveryStatus::Read => (Icon::CheckDouble, palette.read),
                                            DeliveryStatus::Delivered => {
                                                (Icon::CheckDouble, palette.secondary)
                                            }
                                            DeliveryStatus::Sent => (Icon::CheckSingle, palette.secondary),
                                        };
                                        let tr = egui::Rect::from_center_size(
                                            pos2(prev_x + 7.0, rect.top() + 47.0),
                                            vec2(14.0, 14.0),
                                        );
                                        paint_icon(ui.painter(), tr, ic, col);
                                        prev_x += 18.0;
                                    }
                                }
                                let prev_max_w = (badge_left - prev_x - 4.0).max(40.0);
                                let prev_col = if c.typing_text.is_some() || has_draft {
                                    palette.accent
                                } else {
                                    palette.secondary
                                };
                                if blur_row {
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_size(
                                            pos2(prev_x, rect.top() + 41.0),
                                            vec2((prev_max_w * 0.72).clamp(60.0, 175.0), 11.0),
                                        ),
                                        CornerRadius::same(5),
                                        palette.surface,
                                    );
                                } else {
                                    let preview = if has_draft {
                                        format!("Draft: {}", c.draft.trim().replace('\n', " "))
                                    } else {
                                        c.last_preview()
                                    };
                                    crate::emoji::paint_singleline_with_emoji(
                                        ui.painter(),
                                        ui.ctx(),
                                        pos2(prev_x, rect.top() + 39.0),
                                        prev_max_w,
                                        &preview,
                                        FontId::proportional(13.0),
                                        prev_col,
                                    );
                                }
                            }

                            if resp.clicked() {
                                clicked = Some((acc.id, c.id));
                            }
                            resp.context_menu(|ui| {
                                if ui
                                    .button(if c.pinned { "Unpin chat" } else { "Pin chat" })
                                    .clicked()
                                {
                                    toggle_pin = Some((acc.id, c.id));
                                    ui.close();
                                }
                                if c.muted {
                                    if ui.button("Unmute notifications").clicked() {
                                        mute_action = Some((acc.id, c.id, false, None));
                                        ui.close();
                                    }
                                    if let Some(until) = c.muted_until_secs {
                                        let rem_mins =
                                            ((until - chrono::Utc::now().timestamp()) / 60).max(1);
                                        ui.label(
                                            RichText::new(format!("Muted · {rem_mins}m left"))
                                                .size(11.0)
                                                .color(palette.dim),
                                        );
                                    }
                                } else {
                                    ui.menu_button("Mute notifications…", |ui| {
                                        for (lbl, dur) in [
                                            ("For 1 hour", Some(3600i64)),
                                            ("For 8 hours", Some(8 * 3600)),
                                            ("For 1 week", Some(7 * 24 * 3600)),
                                            ("Always", None),
                                        ] {
                                            if ui.button(lbl).clicked() {
                                                mute_action =
                                                    Some((acc.id, c.id, true, dur));
                                                ui.close();
                                            }
                                        }
                                    });
                                }
                                if !custom_folders_menu.is_empty() {
                                    ui.menu_button("Folders…", |ui| {
                                        for f in &custom_folders_menu {
                                            let has = c.folders.iter().any(|rf| rf == f);
                                            let lbl = if has {
                                                format!("✓ {f}")
                                            } else {
                                                format!("   {f}")
                                            };
                                            if ui.button(lbl).clicked() {
                                                toggle_folder =
                                                    Some((acc.id, c.id, f.clone()));
                                                ui.close();
                                            }
                                        }
                                    });
                                }
                                if ui
                                    .button(if c.unread_count > 0 {
                                        "Mark as read"
                                    } else {
                                        "Mark as unread"
                                    })
                                    .clicked()
                                {
                                    toggle_unread = Some((acc.id, c.id));
                                    ui.close();
                                }
                                if ui
                                    .button(if c.archived {
                                        "Unarchive chat"
                                    } else {
                                        "Archive chat"
                                    })
                                    .clicked()
                                {
                                toggle_archive = Some((acc.id, c.id));
                                ui.close();
                            }
                        });
                    }
                });
                }
                if !mobile_msg_hits.is_empty() {
                    ui.add_space(4.0);
                    ui.separator();
                    ScrollArea::vertical()
                        .id_salt("mobile-inbox-msg-hits")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            Frame::new()
                                .inner_margin(Margin::symmetric(14, 8))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "Matching Messages ({})",
                                            mobile_msg_hits.len()
                                        ))
                                        .size(12.0)
                                        .strong()
                                        .color(palette.accent),
                                    );
                                    ui.add_space(6.0);
                                    for (aid, cid, mid, cname, aname, ts, snip) in &mobile_msg_hits {
                                        let card = Frame::new()
                                            .fill(palette.panel)
                                            .stroke(Stroke::new(1.0, palette.outline))
                                            .corner_radius(CornerRadius::same(10))
                                            .inner_margin(Margin::symmetric(12, 8))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(cname)
                                                            .size(13.0)
                                                            .strong()
                                                            .color(palette.text),
                                                    );
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "{aname} · {ts}"
                                                                ))
                                                                .size(10.5)
                                                                .color(palette.accent),
                                                            );
                                                        },
                                                    );
                                                });
                                                ui.label(
                                                    RichText::new(snip)
                                                        .size(12.0)
                                                        .color(palette.secondary),
                                                );
                                            })
                                            .response
                                            .interact(Sense::click());
                                        if card.clicked() {
                                            jump_mobile_msg = Some((*aid, *cid, *mid));
                                        }
                                        ui.add_space(4.0);
                                    }
                                });
                        });
                }
            }
            for path in missing_avatars {
                let _ = app.avatar_texture(ui.ctx(), &path);
            }

            if let Some((aid, cid, mid)) = jump_mobile_msg {
                app.open_mobile_chat(aid, cid);
                app.scroll_to_msg_id = Some(mid);
                app.highlight_msg = Some((mid, std::time::Instant::now()));
            }
            if let Some((aid, cid)) = clicked {
                app.open_mobile_chat(aid, cid);
            }
            if let Some((aid, cid)) = toggle_pin {
                if let Some(c) = app
                    .accounts
                    .iter_mut()
                    .find(|a| a.id == aid)
                    .and_then(|a| a.chats.iter_mut().find(|c| c.id == cid))
                {
                    c.pinned = !c.pinned;
                    app.dirty = true;
                }
            }
            if let Some((aid, cid, should_mute, dur)) = mute_action {
                app.active_account_id = aid;
                if should_mute {
                    app.mute_chat_for(cid, dur);
                } else {
                    app.unmute_chat(cid);
                }
            }
            if let Some((aid, cid, folder)) = toggle_folder {
                app.active_account_id = aid;
                app.toggle_chat_folder(cid, &folder);
            }
            if let Some((aid, cid)) = toggle_unread {
                if let Some(c) = app
                    .accounts
                    .iter_mut()
                    .find(|a| a.id == aid)
                    .and_then(|a| a.chats.iter_mut().find(|c| c.id == cid))
                {
                    c.unread_count = if c.unread_count > 0 { 0 } else { 1 };
                    app.dirty = true;
                }
            }
            if let Some((aid, cid)) = toggle_archive {
                if let Some(c) = app
                    .accounts
                    .iter_mut()
                    .find(|a| a.id == aid)
                    .and_then(|a| a.chats.iter_mut().find(|c| c.id == cid))
                {
                    c.archived = !c.archived;
                    app.dirty = true;
                }
            }
        });

    // Floating Compose FAB above the bottom nav bar (hidden if any modal is open)
    let modal_blocking = app.locked
        || app.phone_dialog.open
        || app.account_form.open
        || app.link_modal_account_id.is_some()
        || app.quick_switcher_open
        || app.scheduled_modal_open
        || app.status_modal_open
        || app.new_group_modal_open;
    if !modal_blocking {
        let (_, safe_bottom) = crate::android_bridge::safe_insets_dp(ui.ctx().pixels_per_point());
        egui::Area::new(egui::Id::unique("mobile-compose-fab"))
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-18.0, -(78.0 + safe_bottom)))
            .show(ui.ctx(), |ui| {
                let (rect, resp) = ui.allocate_exact_size(vec2(54.0, 54.0), Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().circle_filled(
                    rect.center() + vec2(0.0, 2.0),
                    26.0,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 110),
                );
                ui.painter()
                    .circle_filled(rect.center(), 25.0, palette.accent);
                paint_icon(
                    ui.painter(),
                    rect.shrink(14.0),
                    Icon::Compose,
                    palette.on_accent,
                );
                if resp.on_hover_text("Start new chat").clicked() {
                    app.phone_dialog.open = true;
                }
            });
    }
}

/// Full-screen mobile Starred Messages screen.
pub fn show_starred(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    struct StarRow {
        acc_id: u64,
        chat_id: u64,
        msg_id: u64,
        acc_name: String,
        chat_name: String,
        sender: String,
        ts: String,
        body: String,
    }

    let q = app.starred_query.trim().to_lowercase();
    let mut items: Vec<StarRow> = Vec::new();
    for acc in &app.accounts {
        for chat in &acc.chats {
            for m in chat.messages.iter().rev() {
                if !m.starred {
                    continue;
                }
                let text = if !m.body.trim().is_empty() {
                    m.body.replace('\n', " ")
                } else if let Some(att) = &m.attachment {
                    format!("File: {}", att.filename)
                } else if m.voice_note.is_some() {
                    "Voice message".to_owned()
                } else if let Some(cap) = &m.media_caption {
                    cap.clone()
                } else {
                    "Media message".to_owned()
                };
                if !q.is_empty()
                    && !text.to_lowercase().contains(&q)
                    && !chat.name.to_lowercase().contains(&q)
                    && !m.sender.to_lowercase().contains(&q)
                {
                    continue;
                }
                items.push(StarRow {
                    acc_id: acc.id,
                    chat_id: chat.id,
                    msg_id: m.id,
                    acc_name: acc.name.clone(),
                    chat_name: chat.display_name().to_owned(),
                    sender: m.sender.clone(),
                    ts: m.timestamp.clone(),
                    body: text,
                });
            }
        }
    }

    let mut open_msg: Option<(u64, u64, u64)> = None;
    let mut unstar: Option<(u64, u64, u64)> = None;

    egui::CentralPanel::no_frame()
        .frame(
            Frame::new()
                .fill(palette.window)
                .inner_margin(Margin::symmetric(14, 12)),
        )
        .show(ui, |ui| {
            ui.label(
                RichText::new("Starred Messages")
                    .size(21.0)
                    .strong()
                    .color(palette.text),
            );
            ui.add_space(8.0);
            Frame::new()
                .fill(palette.surface)
                .stroke(Stroke::new(1.0, palette.outline))
                .corner_radius(CornerRadius::same(18))
                .inner_margin(Margin::symmetric(12, 7))
                .show(ui, |ui| {
                    ui.add(
                        TextEdit::singleline(&mut app.starred_query)
                            .frame(Frame::NONE)
                            .hint_text("Search starred messages…")
                            .desired_width(ui.available_width()),
                    );
                });
            ui.add_space(10.0);

            if items.is_empty() {
                ui.add_space(36.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("No starred messages")
                            .size(15.0)
                            .strong()
                            .color(palette.text),
                    );
                    ui.label(
                        RichText::new("Long-press any message and tap Star to keep it handy here.")
                            .size(12.5)
                            .color(palette.secondary),
                    );
                });
            } else {
                ScrollArea::vertical()
                    .id_salt("mobile-starred-list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for it in &items {
                            let card = Frame::new()
                                .fill(palette.panel)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(12))
                                .inner_margin(Margin::same(12))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} in {}",
                                                it.sender, it.chat_name
                                            ))
                                            .size(13.0)
                                            .strong()
                                            .color(palette.text),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .small_button(
                                                        RichText::new("Unstar")
                                                            .size(11.0)
                                                            .color(palette.secondary),
                                                    )
                                                    .clicked()
                                                {
                                                    unstar =
                                                        Some((it.acc_id, it.chat_id, it.msg_id));
                                                }
                                            },
                                        );
                                    });
                                    ui.label(
                                        RichText::new(format!("{} · {}", it.acc_name, it.ts))
                                            .size(11.0)
                                            .color(palette.accent),
                                    );
                                    ui.add_space(4.0);
                                    let pw = (ui.available_width() - 4.0).max(140.0);
                                    let (pr, _) =
                                        ui.allocate_exact_size(vec2(pw, 18.0), Sense::hover());
                                    crate::emoji::paint_singleline_with_emoji(
                                        ui.painter(),
                                        ui.ctx(),
                                        pr.min,
                                        pw,
                                        &it.body,
                                        FontId::proportional(13.0),
                                        palette.secondary,
                                    );
                                })
                                .response
                                .interact(Sense::click());
                            if card.clicked() {
                                open_msg = Some((it.acc_id, it.chat_id, it.msg_id));
                            }
                            ui.add_space(8.0);
                        }
                    });
            }
        });

    if let Some((aid, cid, mid)) = unstar {
        if let Some(m) = app
            .accounts
            .iter_mut()
            .find(|a| a.id == aid)
            .and_then(|a| a.chats.iter_mut().find(|c| c.id == cid))
            .and_then(|c| c.messages.iter_mut().find(|m| m.id == mid))
        {
            m.starred = false;
            app.dirty = true;
        }
    }
    if let Some((aid, cid, mid)) = open_msg {
        app.open_mobile_chat(aid, cid);
        app.scroll_to_msg_id = Some(mid);
        app.highlight_msg = Some((mid, std::time::Instant::now()));
    }
}

/// Full-screen Beeper-style Networks / Isolated Accounts manager for mobile.
pub fn show_networks(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let mut open_acc: Option<(u64, AccountProvider)> = None;
    let mut link_acc: Option<u64> = None;
    let mut edit_acc: Option<u64> = None;
    let mut changed = false;

    let teams_statuses: std::collections::HashMap<u64, crate::teams::TeamsStatus> = app
        .accounts
        .iter()
        .filter(|a| a.provider.is_web_app())
        .map(|a| (a.id, app.teams_status(a.id)))
        .collect();
    let link_statuses = app.link_statuses.clone();

    egui::CentralPanel::no_frame()
        .frame(
            Frame::new()
                .fill(palette.window)
                .inner_margin(Margin::symmetric(14, 12)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(
                        RichText::new("Networks")
                            .size(21.0)
                            .strong()
                            .color(palette.text),
                    );
                    ui.label(
                        RichText::new("Local on-device sessions · No relay servers")
                            .size(12.0)
                            .color(palette.secondary),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("+ Add")
                                    .size(13.0)
                                    .strong()
                                    .color(palette.on_accent),
                            )
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(10)),
                        )
                        .clicked()
                    {
                        app.open_new_account_modal();
                    }
                });
            });

            ui.add_space(12.0);
            ScrollArea::vertical()
                .id_salt("mobile-networks-list")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for acc in &mut app.accounts {
                        let unread = acc.unread_total();
                        let col = acc.color();
                        let status_text = if acc.provider.is_web_app() {
                            teams_statuses
                                .get(&acc.id)
                                .map(|s| s.label().to_owned())
                                .unwrap_or_else(|| "Web App".to_owned())
                        } else {
                            link_statuses
                                .get(&acc.id)
                                .map(|s| s.label().to_owned())
                                .unwrap_or_else(|| "Offline".to_owned())
                        };

                        Frame::new()
                            .fill(palette.panel)
                            .stroke(Stroke::new(1.0, palette.outline_strong))
                            .corner_radius(CornerRadius::same(14))
                            .inner_margin(Margin::same(14))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let (ar, _) =
                                        ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                                    paint_provider_badge(
                                        ui.painter(),
                                        ar.center(),
                                        17.5,
                                        acc.provider,
                                        col,
                                        acc.enabled,
                                    );
                                    ui.add_space(6.0);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 1.0;
                                        ui.label(
                                            RichText::new(&acc.name)
                                                .size(15.5)
                                                .strong()
                                                .color(palette.text),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{} · {status_text}",
                                                acc.provider.label()
                                            ))
                                            .size(12.0)
                                            .color(palette.secondary),
                                        );
                                    });
                                    if unread > 0 && acc.enabled {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                Frame::new()
                                                    .fill(palette.accent)
                                                    .corner_radius(CornerRadius::same(10))
                                                    .inner_margin(Margin::symmetric(8, 3))
                                                    .show(ui, |ui| {
                                                        ui.label(
                                                            RichText::new(format!("{unread}"))
                                                                .size(11.5)
                                                                .strong()
                                                                .color(palette.on_accent),
                                                        );
                                                    });
                                            },
                                        );
                                    }
                                });

                                ui.add_space(10.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Enabled")
                                            .size(12.5)
                                            .color(palette.secondary),
                                    );
                                    if toggle_switch(ui, palette, &mut acc.enabled).changed() {
                                        changed = true;
                                    }
                                    ui.add_space(12.0);
                                    ui.label(
                                        RichText::new("Mute").size(12.5).color(palette.secondary),
                                    );
                                    if toggle_switch(ui, palette, &mut acc.muted).changed() {
                                        changed = true;
                                    }
                                });

                                ui.add_space(10.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                                    if ui
                                        .add_enabled(
                                            acc.enabled,
                                            egui::Button::new(
                                                RichText::new("Open").size(12.5).strong().color(
                                                    if acc.enabled {
                                                        palette.on_accent
                                                    } else {
                                                        palette.dim
                                                    },
                                                ),
                                            )
                                            .fill(if acc.enabled {
                                                palette.accent
                                            } else {
                                                palette.surface
                                            })
                                            .corner_radius(CornerRadius::same(8)),
                                        )
                                        .clicked()
                                    {
                                        open_acc = Some((acc.id, acc.provider));
                                    }
                                    if !acc.provider.is_web_app()
                                        && ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Link / Reconnect")
                                                        .size(12.5)
                                                        .color(palette.text),
                                                )
                                                .fill(palette.surface)
                                                .stroke(Stroke::new(1.0, palette.outline))
                                                .corner_radius(CornerRadius::same(8)),
                                            )
                                            .clicked()
                                    {
                                        link_acc = Some(acc.id);
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Edit")
                                                    .size(12.5)
                                                    .color(palette.secondary),
                                            )
                                            .fill(palette.surface)
                                            .stroke(Stroke::new(1.0, palette.outline))
                                            .corner_radius(CornerRadius::same(8)),
                                        )
                                        .clicked()
                                    {
                                        edit_acc = Some(acc.id);
                                    }
                                });
                            });
                        ui.add_space(10.0);
                    }
                });
        });

    if changed {
        app.dirty = true;
    }
    if let Some((aid, _prov)) = open_acc {
        app.mobile_inbox_account = Some(aid);
        app.select_account(aid);
        app.mobile_tab = MobileTab::Inbox;
        app.mobile_show_conversation = false;
    }
    if let Some(aid) = link_acc {
        app.start_live_connect(aid, true);
    }
    if let Some(aid) = edit_acc {
        app.open_edit_account_modal(aid);
    }
}
