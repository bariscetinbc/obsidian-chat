use egui::{
    Color32, CornerRadius, FontId, Frame, Margin, RichText, ScrollArea, Sense, Stroke, TextEdit,
    Ui, pos2, vec2,
};

use crate::app::ObsidianApp;
use crate::model::{ChatFilter, DeliveryStatus};
use crate::theme::{
    Icon, Palette, click_ripple, icon_button, lerp_color, paint_avatar, paint_icon, pill_chip,
};

pub fn show(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    egui::Panel::left("chats-sidebar")
        .resizable(true)
        .default_size(276.0)
        .size_range(235.0..=390.0)
        .show_separator_line(false)
        .frame(Frame::new().fill(palette.panel).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let panel_rect = ui.max_rect();
            ui.painter().line_segment(
                [panel_rect.right_top(), panel_rect.right_bottom()],
                Stroke::new(1.0, palette.outline),
            );
            show_contents(app, ui, palette);
        });
}

pub fn show_mobile_full(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    egui::CentralPanel::no_frame()
        .frame(Frame::new().fill(palette.panel).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            show_contents(app, ui, palette);
        });
}

fn show_contents(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {

            // ZapFast compact header (picture-2.png: bold "Chats" + sidebar toggle & compose icons)
            Frame::new()
                .inner_margin(Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let title = if app.chat_filter == ChatFilter::Starred {
                            "Starred"
                        } else {
                            "Chats"
                        };
                        ui.label(
                            RichText::new(title)
                                .size(19.0)
                                .strong()
                                .color(palette.text),
                        );

                        // Subtle live connection badge / one-click QR link pill
                        let active_id = app.active_account_id;
                        let link_status = app.link_status(active_id);
                        let sync_pct = app.sync_progress.get(&active_id).copied();
                        let (pill_text, pill_col, pill_bg) = match (&link_status, sync_pct) {
                            (crate::live::LiveLinkStatus::Connected { .. }, Some(pct)) => (
                                format!("Sync {pct}%"),
                                palette.accent,
                                palette.accent_dim,
                            ),
                            (crate::live::LiveLinkStatus::Connected { .. }, None) => (
                                "Live".to_owned(),
                                palette.accent,
                                palette.accent_dim,
                            ),
                            (crate::live::LiveLinkStatus::Connecting, _)
                            | (crate::live::LiveLinkStatus::RequestingPairCode { .. }, _)
                            | (crate::live::LiveLinkStatus::Paired { .. }, _) => (
                                link_status.label().to_owned(),
                                palette.warning,
                                palette.surface,
                            ),
                            (crate::live::LiveLinkStatus::QrCode(_), _)
                            | (crate::live::LiveLinkStatus::PairCode { .. }, _) => (
                                "Link QR".to_owned(),
                                palette.accent,
                                palette.accent_dim,
                            ),
                            (crate::live::LiveLinkStatus::Disconnected(_), _) => (
                                "Reconnecting".to_owned(),
                                palette.warning,
                                palette.surface,
                            ),
                            _ => ("Link Live".to_owned(), palette.secondary, palette.surface),
                        };
                        ui.add_space(4.0);
                        let link_btn = ui
                            .add(
                                egui::Button::new(
                                    RichText::new(pill_text).size(10.5).color(pill_col),
                                )
                                .fill(pill_bg)
                                .stroke(Stroke::new(1.0, palette.outline_strong))
                                .corner_radius(CornerRadius::same(10)),
                            )
                            .on_hover_text("Link or manage live WhatsApp connection for this account");
                        if link_btn.clicked() {
                            if matches!(
                                link_status,
                                crate::live::LiveLinkStatus::Offline
                                    | crate::live::LiveLinkStatus::LoggedOut
                                    | crate::live::LiveLinkStatus::Error(_)
                            ) {
                                app.start_live_connect(active_id, true);
                            } else {
                                app.link_modal_account_id = Some(active_id);
                            }
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_button(
                                ui,
                                palette,
                                Icon::Compose,
                                28.0,
                                false,
                                "Message a phone number (Ctrl+M)",
                            )
                            .clicked()
                            {
                                app.phone_dialog.open = true;
                            }
                            if icon_button(
                                ui,
                                palette,
                                Icon::SidebarToggle,
                                28.0,
                                false,
                                "Hide chat list",
                            )
                            .clicked()
                            {
                                app.settings.show_chat_sidebar = false;
                                app.dirty = true;
                            }
                        });
                    });

                    // Optional Integrated Account Selector pills (ZapZap setting)
                    if app.settings.integrated_account_selector {
                        ui.add_space(6.0);
                        ScrollArea::horizontal()
                            .id_salt("integrated-acc-selector")
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    let list: Vec<(u64, String, usize)> = app
                                        .accounts
                                        .iter()
                                        .filter(|a| a.enabled)
                                        .map(|a| (a.id, a.name.clone(), a.unread_total()))
                                        .collect();
                                    for (id, name, unread) in list {
                                        let active = app.active_account_id == id;
                                        if pill_chip(ui, palette, &name, Some(unread), active)
                                            .clicked()
                                        {
                                            app.select_account(id);
                                        }
                                    }
                                });
                            });
                    }

                    ui.add_space(8.0);

                    // Compact ZapFast Pill Search Bar (picture-2.png)
                    Frame::new()
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.outline))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (ic_rect, _) =
                                    ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                                paint_icon(ui.painter(), ic_rect, Icon::Search, palette.dim);
                                ui.add_space(3.0);
                                ui.add(
                                    TextEdit::singleline(&mut app.chat_search)
                                        .frame(Frame::NONE)
                                        .hint_text(
                                            RichText::new("Search")
                                                .size(13.0)
                                                .color(palette.dim),
                                        )
                                        .desired_width(ui.available_width() - 18.0),
                                );
                                if !app.chat_search.is_empty() {
                                    let (clr_r, clr_resp) =
                                        ui.allocate_exact_size(vec2(14.0, 14.0), Sense::click());
                                    paint_icon(ui.painter(), clr_r, Icon::Close, palette.secondary);
                                    if clr_resp.clicked() {
                                        app.chat_search.clear();
                                    }
                                }
                            });
                        });

                    ui.add_space(8.0);

                    // ZapFast Filter Chips Row (picture-2.png: All / Unread / Private / Favorites / Groups)
                    let (unread_n, priv_n, fav_n, grp_n, arch_n) = app
                        .active_account()
                        .map(|a| {
                            (
                                a.chats
                                    .iter()
                                    .filter(|c| !c.archived && c.unread_count > 0)
                                    .count(),
                                a.chats
                                    .iter()
                                    .filter(|c| !c.archived && !c.is_group)
                                    .count(),
                                a.chats
                                    .iter()
                                    .filter(|c| !c.archived && c.favorite)
                                    .count(),
                                a.chats
                                    .iter()
                                    .filter(|c| !c.archived && c.is_group)
                                    .count(),
                                a.chats.iter().filter(|c| c.archived).count(),
                            )
                        })
                        .unwrap_or((0, 0, 0, 0, 0));

                    ScrollArea::horizontal()
                        .id_salt("chat-filter-chips")
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                let chips = [
                                    (ChatFilter::All, None),
                                    (ChatFilter::Unread, Some(unread_n)),
                                    (ChatFilter::Private, Some(priv_n)),
                                    (ChatFilter::Favorites, Some(fav_n)),
                                    (ChatFilter::Groups, Some(grp_n)),
                                    (ChatFilter::Archived, Some(arch_n)),
                                ];
                                for (filter, cnt) in chips {
                                    if pill_chip(
                                        ui,
                                        palette,
                                        filter.label(),
                                        cnt,
                                        app.chat_filter == filter,
                                    )
                                    .clicked()
                                    {
                                        app.chat_filter = filter;
                                    }
                                }
                            });
                        });
                });

            // Compact Dense Chat Rows (matching ZapFast picture-2.png density)
            let mut clicked_chat: Option<u64> = None;
            let mut toggle_pin: Option<u64> = None;
            let mut toggle_mute: Option<u64> = None;
            let mut toggle_archive: Option<u64> = None;
            let mut toggle_unread: Option<u64> = None;

            let query = app.chat_search.trim().to_lowercase();
            let active_chat_id = app.active_account().and_then(|a| a.active_chat_id);

            struct RowSnap {
                id: u64,
                name: String,
                initials: String,
                avatar_seed: u32,
                avatar_path: Option<String>,
                last_time: String,
                preview: String,
                is_typing: bool,
                pinned: bool,
                muted: bool,
                archived: bool,
                unread_count: usize,
                out_status: Option<DeliveryStatus>,
            }

            let is_logged_out = matches!(
                app.link_status(app.active_account_id),
                crate::live::LiveLinkStatus::LoggedOut
            );

            let mut rows: Vec<RowSnap> = if is_logged_out {
                Vec::new()
            } else {
                app.active_account()
                    .map(|acc| {
                        acc.chats
                            .iter()
                            .filter(|c| match app.chat_filter {
                                ChatFilter::All => !c.archived,
                                ChatFilter::Unread => !c.archived && c.unread_count > 0,
                                ChatFilter::Private => !c.archived && !c.is_group,
                                ChatFilter::Favorites => !c.archived && c.favorite,
                                ChatFilter::Groups => !c.archived && c.is_group,
                                ChatFilter::Starred => c.messages.iter().any(|m| m.starred),
                                ChatFilter::Archived => c.archived,
                            })
                            .filter(|c| {
                                query.is_empty()
                                    || c.name.to_lowercase().contains(&query)
                                    || c.last_preview().to_lowercase().contains(&query)
                                    || c.phone.to_lowercase().contains(&query)
                            })
                            .map(|c| RowSnap {
                                id: c.id,
                                name: c.name.clone(),
                                initials: c.initials.clone(),
                                avatar_seed: c.avatar_seed,
                                avatar_path: c.avatar_path.clone(),
                                last_time: c.last_time.clone(),
                                preview: c.last_preview(),
                                is_typing: c.typing_text.is_some(),
                                pinned: c.pinned,
                                muted: c.muted,
                                archived: c.archived,
                                unread_count: c.unread_count,
                                out_status: c.last_outgoing_status(),
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            };

            rows.sort_by_key(|r| !r.pinned);

            // Resolve cached circular profile photo textures for visible rows
            let mut row_textures: Vec<Option<egui::TextureHandle>> = Vec::with_capacity(rows.len());
            for row in &rows {
                let tex = row
                    .avatar_path
                    .as_deref()
                    .and_then(|p| app.avatar_texture(ui.ctx(), p));
                row_textures.push(tex);
            }

            let mut selected_row_rect: Option<egui::Rect> = None;

            ScrollArea::vertical()
                .id_salt("chat-list-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    Frame::new()
                        .inner_margin(Margin::symmetric(6, 0))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            if rows.is_empty() {
                                ui.add_space(36.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new(if is_logged_out {
                                            "Logged out"
                                        } else {
                                            "No conversations yet"
                                        })
                                        .size(13.0)
                                        .color(palette.secondary),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(if is_logged_out {
                                            "All local chats were cleared. Link again to sync."
                                        } else {
                                            "Link your WhatsApp account to sync chats"
                                        })
                                        .size(11.5)
                                        .color(palette.dim),
                                    );
                                });
                            }
                            for (row, avatar_tex) in rows.into_iter().zip(row_textures.into_iter()) {
                                let selected = active_chat_id == Some(row.id);
                                let width = ui.available_width();
                                let (rect, resp) =
                                    ui.allocate_exact_size(vec2(width, 56.0), Sense::click());
                                if selected {
                                    selected_row_rect = Some(rect);
                                }

                                if ui.is_rect_visible(rect) {
                                    let ctx = ui.ctx();
                                    let hover_t = ctx.animate_bool_with_time(
                                        resp.id.with("hover"),
                                        resp.hovered(),
                                        0.13,
                                    );
                                    let sel_t = ctx.animate_bool_with_time(
                                        resp.id.with("sel"),
                                        selected,
                                        0.18,
                                    );
                                    let press_t = ctx.animate_bool_with_time(
                                        resp.id.with("press"),
                                        resp.is_pointer_button_down_on(),
                                        0.08,
                                    );
                                    let ripple = click_ripple(ctx, resp.id, resp.clicked());

                                    let draw_rect = rect.shrink2(vec2(press_t * 2.0, press_t * 1.0));
                                    let bg = lerp_color(
                                        lerp_color(
                                            Color32::TRANSPARENT,
                                            palette.surface_hover,
                                            hover_t,
                                        ),
                                        palette.surface_active,
                                        sel_t,
                                    );
                                    if bg.a() > 0 {
                                        ui.painter()
                                            .rect_filled(draw_rect, CornerRadius::same(10), bg);
                                    }
                                    if let Some(rt) = ripple {
                                        let ease = 1.0 - (1.0 - rt).powi(3);
                                        let alpha = ((1.0 - ease) * 115.0) as u8;
                                        let ring_col = Color32::from_rgba_unmultiplied(
                                            palette.accent.r(),
                                            palette.accent.g(),
                                            palette.accent.b(),
                                            alpha,
                                        );
                                        ui.painter().rect_stroke(
                                            rect,
                                            CornerRadius::same(10),
                                            Stroke::new(1.4, ring_col),
                                            egui::StrokeKind::Inside,
                                        );
                                    }

                                    // Real circular WhatsApp profile photo (or monogram fallback) with subtle hover pop
                                    let av_r = 19.0 + hover_t * 0.9 - press_t * 0.8;
                                    let av_c = pos2(draw_rect.left() + 26.0, draw_rect.center().y);
                                    if let Some(tex) = &avatar_tex {
                                        let img_rect = egui::Rect::from_center_size(
                                            av_c,
                                            vec2(av_r * 2.0, av_r * 2.0),
                                        );
                                        ui.painter().image(
                                            tex.id(),
                                            img_rect,
                                            egui::Rect::from_min_max(
                                                pos2(0.0, 0.0),
                                                pos2(1.0, 1.0),
                                            ),
                                            Color32::WHITE,
                                        );
                                    } else {
                                        paint_avatar(
                                            ui.painter(),
                                            av_c,
                                            av_r,
                                            row.avatar_seed,
                                            &row.initials,
                                            false,
                                        );
                                    }

                                    let text_left = rect.left() + 53.0;
                                    let right_pad = rect.right() - 10.0;

                                    // Top row: Name + Timestamp
                                    let time_color = if row.unread_count > 0 && !row.muted {
                                        palette.accent
                                    } else {
                                        palette.dim
                                    };
                                    let time_galley = ui.painter().layout_no_wrap(
                                        row.last_time.clone(),
                                        FontId::proportional(10.8),
                                        time_color,
                                    );
                                    let time_x = right_pad - time_galley.size().x;
                                    ui.painter().galley(
                                        pos2(time_x, rect.top() + 11.0),
                                        time_galley,
                                        time_color,
                                    );

                                    let name_max_w = (time_x - text_left - 6.0).max(40.0);
                                    let name_galley = ui.painter().layout_no_wrap(
                                        truncate_str(&row.name, (name_max_w / 7.2) as usize),
                                        FontId::proportional(13.5),
                                        palette.text,
                                    );
                                    ui.painter().galley(
                                        pos2(text_left, rect.top() + 10.0),
                                        name_galley,
                                        palette.text,
                                    );

                                    // Bottom row: Status ticks / preview + right badges
                                    let mut badge_right = right_pad;

                                    if row.unread_count > 0 {
                                        let badge_text = row.unread_count.to_string();
                                        let badge_bg = if row.muted {
                                            palette.surface_hover
                                        } else {
                                            palette.accent
                                        };
                                        let badge_fg = if row.muted {
                                            palette.secondary
                                        } else {
                                            palette.on_accent
                                        };
                                        let g = ui.painter().layout_no_wrap(
                                            badge_text,
                                            FontId::proportional(10.0),
                                            badge_fg,
                                        );
                                        let bw = (g.size().x + 10.0).max(17.0);
                                        let br = egui::Rect::from_min_size(
                                            pos2(badge_right - bw, rect.bottom() - 23.0),
                                            vec2(bw, 17.0),
                                        );
                                        ui.painter()
                                            .rect_filled(br, CornerRadius::same(9), badge_bg);
                                        ui.painter().galley(
                                            pos2(
                                                br.center().x - g.size().x * 0.5,
                                                br.center().y - g.size().y * 0.5,
                                            ),
                                            g,
                                            badge_fg,
                                        );
                                        badge_right -= bw + 5.0;
                                    }

                                    if row.pinned {
                                        let pr = egui::Rect::from_min_size(
                                            pos2(badge_right - 13.0, rect.bottom() - 21.0),
                                            vec2(13.0, 13.0),
                                        );
                                        paint_icon(ui.painter(), pr, Icon::Pin, palette.dim);
                                        badge_right -= 16.0;
                                    }

                                    if row.muted {
                                        let mr = egui::Rect::from_min_size(
                                            pos2(badge_right - 13.0, rect.bottom() - 21.0),
                                            vec2(13.0, 13.0),
                                        );
                                        paint_icon(ui.painter(), mr, Icon::BellOff, palette.dim);
                                        badge_right -= 16.0;
                                    }

                                    let mut preview_x = text_left;
                                    if !row.is_typing {
                                        if let Some(st) = row.out_status {
                                            let tick_r = egui::Rect::from_min_size(
                                                pos2(preview_x, rect.bottom() - 21.0),
                                                vec2(13.0, 13.0),
                                            );
                                            let (icon, col) = match st {
                                                DeliveryStatus::Sent => (Icon::CheckSingle, palette.dim),
                                                DeliveryStatus::Delivered => (Icon::CheckDouble, palette.dim),
                                                DeliveryStatus::Read => (Icon::CheckDouble, palette.read),
                                            };
                                            paint_icon(ui.painter(), tick_r, icon, col);
                                            preview_x += 16.0;
                                        }
                                    }

                                    let prev_max_w = (badge_right - preview_x - 4.0).max(28.0);
                                    let prev_color = if row.is_typing {
                                        palette.accent
                                    } else {
                                        palette.secondary
                                    };
                                    let prev_galley = ui.painter().layout_no_wrap(
                                        truncate_str(&row.preview, (prev_max_w / 6.3) as usize),
                                        FontId::proportional(11.8),
                                        prev_color,
                                    );
                                    ui.painter().galley(
                                        pos2(preview_x, rect.bottom() - 23.0),
                                        prev_galley,
                                        prev_color,
                                    );
                                }

                                if resp.clicked() {
                                    clicked_chat = Some(row.id);
                                }
                                resp.context_menu(|ui| {
                                    if ui
                                        .button(if row.pinned { "Unpin chat" } else { "Pin chat" })
                                        .clicked()
                                    {
                                        toggle_pin = Some(row.id);
                                        ui.close();
                                    }
                                    if ui
                                        .button(if row.muted {
                                            "Unmute notifications"
                                        } else {
                                            "Mute notifications"
                                        })
                                        .clicked()
                                    {
                                        toggle_mute = Some(row.id);
                                        ui.close();
                                    }
                                    if ui
                                        .button(if row.unread_count > 0 {
                                            "Mark as read"
                                        } else {
                                            "Mark as unread"
                                        })
                                        .clicked()
                                    {
                                        toggle_unread = Some(row.id);
                                        ui.close();
                                    }
                                    if ui
                                        .button(if row.archived {
                                            "Unarchive chat"
                                        } else {
                                            "Archive chat"
                                        })
                                        .clicked()
                                    {
                                        toggle_archive = Some(row.id);
                                        ui.close();
                                    }
                                });
                            }

                            // Smoothly gliding emerald indicator pill along the active contact row
                            if let Some(sr) = selected_row_rect {
                                let anim_y = ui.ctx().animate_value_with_time(
                                    egui::Id::unique("chat-list-active-pill-y"),
                                    sr.center().y,
                                    0.18,
                                );
                                let pill = egui::Rect::from_center_size(
                                    pos2(sr.left() + 2.5, anim_y),
                                    vec2(3.2, 26.0),
                                );
                                ui.painter()
                                    .rect_filled(pill, CornerRadius::same(2), palette.accent);
                            }
                        });
                });

            if let Some(id) = clicked_chat {
                app.select_chat(id);
            }
            if let Some(id) = toggle_pin {
                if let Some(chat) = app
                    .active_account_mut()
                    .and_then(|a| a.chats.iter_mut().find(|c| c.id == id))
                {
                    chat.pinned = !chat.pinned;
                    app.dirty = true;
                }
            }
            if let Some(id) = toggle_mute {
                if let Some(chat) = app
                    .active_account_mut()
                    .and_then(|a| a.chats.iter_mut().find(|c| c.id == id))
                {
                    chat.muted = !chat.muted;
                    app.dirty = true;
                }
            }
            if let Some(id) = toggle_unread {
                if let Some(chat) = app
                    .active_account_mut()
                    .and_then(|a| a.chats.iter_mut().find(|c| c.id == id))
                {
                    chat.unread_count = if chat.unread_count > 0 { 0 } else { 1 };
                    app.dirty = true;
                }
            }
            if let Some(id) = toggle_archive {
                if let Some(chat) = app
                    .active_account_mut()
                    .and_then(|a| a.chats.iter_mut().find(|c| c.id == id))
                {
                    chat.archived = !chat.archived;
                    app.dirty = true;
                }
            }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let max_chars = max_chars.max(6);
    let mut chars = s.chars();
    let taken: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{taken}…")
    } else {
        taken
    }
}
