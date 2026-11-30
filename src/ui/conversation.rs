use egui::{
    Color32, CornerRadius, FontId, Frame, Margin, RichText, ScrollArea, Sense, Stroke, TextEdit,
    Ui, pos2, vec2,
};

use crate::app::ObsidianApp;
use crate::model::{DeliveryStatus, Message, QuotedReply};
use crate::theme::{
    BubbleStyle, Icon, Palette, icon_button, paint_avatar, paint_doodle_wallpaper, paint_icon,
};

pub fn show(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let chat_ease =
        app.anim_progress(ui.ctx(), app.chat_anim_start.max(app.account_anim_start), 0.19);
    let slide_offset = (1.0 - chat_ease) * 14.0 * app.chat_slide_dir;
    ui.multiply_opacity(0.28 + 0.72 * chat_ease);

    let Some(acc) = app.active_account() else {
        show_no_accounts_pane(app, ui, palette);
        return;
    };
    if matches!(
        app.link_status(acc.id),
        crate::live::LiveLinkStatus::LoggedOut
    ) {
        crate::ui::login::show(app, ui, palette);
        return;
    }
    let Some(chat_id) = acc.active_chat_id else {
        crate::ui::login::show(app, ui, palette);
        return;
    };

    struct ChatHeaderMeta {
        name: String,
        initials: String,
        avatar_seed: u32,
        avatar_path: Option<String>,
        subtitle: String,
        about: Option<String>,
        presence_text: Option<String>,
        typing_text: Option<String>,
        pinned: bool,
        muted: bool,
        favorite: bool,
        is_group: bool,
        wa_jid: Option<String>,
    }

    let Some(chat_meta) = acc.chats.iter().find(|c| c.id == chat_id).map(|c| ChatHeaderMeta {
        name: c.name.clone(),
        initials: c.initials.clone(),
        avatar_seed: c.avatar_seed,
        avatar_path: c.avatar_path.clone(),
        subtitle: c.subtitle.clone(),
        about: c.about.clone(),
        presence_text: c.presence_text.clone(),
        typing_text: c.typing_text.clone(),
        pinned: c.pinned,
        muted: c.muted,
        favorite: c.favorite,
        is_group: c.is_group,
        wa_jid: c.wa_jid.clone(),
    }) else {
        return;
    };

    let header_avatar_tex = chat_meta
        .avatar_path
        .as_deref()
        .and_then(|p| app.avatar_texture(ui.ctx(), p));

    // Smoothly animated right-side Contact / Group Info drawer (slides open/closed!)
    let info_open_t = ui.ctx().animate_bool_with_time(
        egui::Id::unique("contact-info-drawer-w"),
        app.contact_info_open,
        0.20,
    );
    if info_open_t > 0.02 {
        let drawer_w = (info_open_t * 288.0).max(16.0);
        let drawer_chat = if drawer_w >= 160.0 {
            app.active_account()
                .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                .cloned()
        } else {
            None
        };
        egui::Panel::right("contact-info-drawer")
            .resizable(false)
            .exact_size(drawer_w)
            .show_separator_line(false)
            .frame(Frame::new().fill(palette.panel).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                ui.multiply_opacity(info_open_t);
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [rect.left_top(), rect.left_bottom()],
                    Stroke::new(1.0, palette.outline),
                );
                if let Some(chat_snap) = &drawer_chat {
                    show_contact_info_panel(app, ui, palette, chat_snap, header_avatar_tex.as_ref());
                }
            });
    }

    // Compact ZapFast Conversation Header (picture-2.png: clickable avatar+name; Search, Video, Phone, Info, More)
    egui::Panel::top("conversation-header")
        .resizable(false)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::symmetric(14, 8)),
        )
        .show(ui, |ui| {
            let hrect = ui.max_rect();
            ui.painter().line_segment(
                [hrect.left_bottom(), hrect.right_bottom()],
                Stroke::new(1.0, palette.outline),
            );

            ui.horizontal(|ui| {
                let is_mobile =
                    cfg!(target_os = "android") || ui.ctx().content_rect().width() < 680.0;
                if is_mobile {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("< Chats")
                                    .size(12.5)
                                    .strong()
                                    .color(palette.accent),
                            )
                            .fill(palette.surface)
                            .stroke(Stroke::new(1.0, palette.outline_strong))
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        app.mobile_show_conversation = false;
                        app.chat_anim_start = app.last_time_sec;
                    }
                    ui.add_space(4.0);
                } else if !app.settings.show_chat_sidebar {
                    if icon_button(
                        ui,
                        palette,
                        Icon::SidebarToggle,
                        28.0,
                        false,
                        "Show chats sidebar",
                    )
                    .clicked()
                    {
                        app.settings.show_chat_sidebar = true;
                        app.dirty = true;
                    }
                    ui.add_space(4.0);
                }

                // Clickable contact avatar + name opens/closes the Contact Info panel
                let (av_rect, av_resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
                if let Some(tex) = &header_avatar_tex {
                    ui.painter().image(
                        tex.id(),
                        av_rect,
                        egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    paint_avatar(
                        ui.painter(),
                        av_rect.center(),
                        16.5,
                        chat_meta.avatar_seed,
                        &chat_meta.initials,
                        false,
                    );
                }
                ui.add_space(6.0);

                let name_resp = ui
                    .vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            RichText::new(&chat_meta.name)
                                .size(14.5)
                                .strong()
                                .color(palette.text),
                        );
                        let status_line = chat_meta
                            .typing_text
                            .as_deref()
                            .or(chat_meta.presence_text.as_deref())
                            .or(chat_meta.about.as_deref())
                            .unwrap_or(&chat_meta.subtitle);
                        let sub_col = if chat_meta.typing_text.is_some()
                            || chat_meta.presence_text.as_deref() == Some("online")
                        {
                            palette.accent
                        } else {
                            palette.secondary
                        };
                        ui.label(RichText::new(status_line).size(11.0).color(sub_col));
                    })
                    .response
                    .interact(Sense::click());

                if av_resp
                    .on_hover_text("View contact info")
                    .clicked()
                    || name_resp.on_hover_text("View contact info").clicked()
                {
                    app.contact_info_open = !app.contact_info_open;
                    if app.contact_info_open {
                        app.fetch_active_contact_details();
                    }
                }

                // ZapFast header right cluster: Search, Info, Video Call, Voice Call, More (...)
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let more = icon_button(ui, palette, Icon::MoreDots, 28.0, false, "Chat options");
                    egui::Popup::menu(&more).show(|ui| {
                        ui.set_min_width(175.0);
                        if ui.button("Contact / Group Info").clicked() {
                            app.contact_info_open = true;
                            app.fetch_active_contact_details();
                            ui.close();
                        }
                        if ui.button("Sync Missed & Older Messages").clicked() {
                            app.fetch_active_contact_details();
                            app.request_group_history_repair(app.active_account_id, chat_id, true);
                            app.push_toast(
                                "Syncing Chat History",
                                "Requesting missed and older messages from your phone…",
                                "WhatsApp",
                            );
                            ui.close();
                        }
                        if ui.button("Export Chat (.txt)").clicked() {
                            app.export_chat_transcript(chat_id);
                            ui.close();
                        }
                        if ui
                            .button(if chat_meta.pinned {
                                "Unpin conversation"
                            } else {
                                "Pin conversation"
                            })
                            .clicked()
                        {
                            if let Some(c) = app
                                .active_account_mut()
                                .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                            {
                                c.pinned = !c.pinned;
                                app.dirty = true;
                            }
                            ui.close();
                        }
                        if ui
                            .button(if chat_meta.muted {
                                "Unmute conversation"
                            } else {
                                "Mute conversation"
                            })
                            .clicked()
                        {
                            if let Some(c) = app
                                .active_account_mut()
                                .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                            {
                                c.muted = !c.muted;
                                app.dirty = true;
                            }
                            ui.close();
                        }
                        if ui
                            .button(if chat_meta.favorite {
                                "Remove from favorites"
                            } else {
                                "Add to favorites"
                            })
                            .clicked()
                        {
                            if let Some(c) = app
                                .active_account_mut()
                                .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                            {
                                c.favorite = !c.favorite;
                                app.dirty = true;
                            }
                            ui.close();
                        }
                        if ui.button("Export chat summary").clicked() {
                            app.record_download(
                                &format!("{}_export.txt", chat_meta.name.replace(' ', "_")),
                                14_200,
                            );
                            ui.close();
                        }
                    });

                    if icon_button(
                        ui,
                        palette,
                        Icon::Info,
                        28.0,
                        app.contact_info_open,
                        "Contact info",
                    )
                    .clicked()
                    {
                        app.contact_info_open = !app.contact_info_open;
                        if app.contact_info_open {
                            app.fetch_active_contact_details();
                        }
                    }

                    if icon_button(ui, palette, Icon::PhoneCall, 28.0, false, "Start voice call")
                        .clicked()
                    {
                        app.push_toast("Voice Call", format!("Calling {}…", chat_meta.name), "Calls");
                    }

                    if icon_button(ui, palette, Icon::VideoCall, 28.0, false, "Start video call")
                        .clicked()
                    {
                        app.push_toast("Video Call", format!("Starting video with {}…", chat_meta.name), "Calls");
                    }

                    if icon_button(
                        ui,
                        palette,
                        Icon::Search,
                        28.0,
                        app.conv_search_open,
                        "Search in conversation (Ctrl+F)",
                    )
                    .clicked()
                    {
                        app.conv_search_open = !app.conv_search_open;
                        if !app.conv_search_open {
                            app.conv_search_query.clear();
                        }
                    }
                });
            });

            if app.conv_search_open {
                ui.add_space(6.0);
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.outline))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(10, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Find:").size(11.5).color(palette.secondary));
                            ui.add(
                                TextEdit::singleline(&mut app.conv_search_query)
                                    .frame(Frame::NONE)
                                    .hint_text("Filter messages in this chat…")
                                    .desired_width(ui.available_width() - 26.0),
                            );
                            if icon_button(ui, palette, Icon::Close, 20.0, false, "Close search")
                                .clicked()
                            {
                                app.conv_search_open = false;
                                app.conv_search_query.clear();
                            }
                        });
                    });
            }
        });

    // Sleek Bottom Composer Area
    egui::Panel::bottom("conversation-composer")
        .resizable(false)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(palette.chat)
                .inner_margin(Margin::symmetric(14, 8)),
        )
        .show(ui, |ui| {
            if let Some(reply) = app.replying_to.clone() {
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.outline))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (bar, _) = ui.allocate_exact_size(vec2(3.0, 26.0), Sense::hover());
                            ui.painter()
                                .rect_filled(bar, CornerRadius::same(2), palette.accent);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(
                                    RichText::new(format!("Replying to {}", reply.author))
                                        .size(11.5)
                                        .strong()
                                        .color(palette.accent),
                                );
                                render_singleline_emoji_label(
                                    ui,
                                    &reply.preview,
                                    11.5,
                                    palette.secondary,
                                    (ui.available_width() - 34.0).max(80.0),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if icon_button(ui, palette, Icon::Close, 22.0, false, "Cancel")
                                        .clicked()
                                    {
                                        app.replying_to = None;
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(5.0);
            } else if app.editing_message_id.is_some() {
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.accent))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Editing message")
                                    .size(11.5)
                                    .strong()
                                    .color(palette.accent),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if icon_button(ui, palette, Icon::Close, 22.0, false, "Cancel (Esc)")
                                        .clicked()
                                    {
                                        app.editing_message_id = None;
                                        if let Some(c) = app
                                            .active_account_mut()
                                            .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                                        {
                                            c.draft.clear();
                                        }
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(5.0);
            }

            if app.emoji_picker_open {
                Frame::new()
                    .fill(palette.overlay)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(11))
                    .inner_margin(Margin::symmetric(8, 7))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                            for &(emoji, label) in crate::emoji::PICKER_EMOJIS {
                                if crate::emoji::emoji_button(
                                    ui,
                                    emoji,
                                    28.0,
                                    palette.surface,
                                    palette.surface_hover,
                                    palette.outline,
                                    label,
                                )
                                .clicked()
                                {
                                    if let Some(c) = app
                                        .active_account_mut()
                                        .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                                    {
                                        c.draft.push_str(emoji);
                                    }
                                }
                            }
                        });
                    });
                ui.add_space(5.0);
            }

            // Show a crisp full-color preview bar whenever the draft contains emojis so the
            // user sees their actual emojis live while typing or picking them.
            let draft_has_emoji = app
                .active_account()
                .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                .and_then(|c| {
                    if crate::emoji::contains_emoji(&c.draft) {
                        Some(c.draft.clone())
                    } else {
                        None
                    }
                });
            if let Some(draft_preview) = draft_has_emoji {
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.outline))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        let max_prev_w = (ui.available_width() - 8.0).max(80.0);
                        render_singleline_emoji_label(
                            ui,
                            &draft_preview.replace('\n', " "),
                            13.0,
                            palette.text,
                            max_prev_w,
                        );
                    });
                ui.add_space(4.0);
            }

            if app.attach_menu_open {
                Frame::new()
                    .fill(palette.overlay)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(11))
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Attach Photo or File…")
                                            .size(12.2)
                                            .strong()
                                            .color(palette.on_accent),
                                    )
                                    .fill(palette.accent)
                                    .corner_radius(CornerRadius::same(8)),
                                )
                                .clicked()
                            {
                                app.open_file_picker();
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Paste Clipboard Image")
                                            .size(12.0)
                                            .color(palette.text),
                                    )
                                    .fill(palette.surface)
                                    .stroke(Stroke::new(1.0, palette.outline_strong))
                                    .corner_radius(CornerRadius::same(8)),
                                )
                                .clicked()
                            {
                                if !app.attach_clipboard_image() {
                                    app.push_toast(
                                        "No Image in Clipboard",
                                        "Copy an image or screenshot first, or drop a file onto the window.",
                                        "Media",
                                    );
                                }
                            }
                            ui.label(
                                RichText::new("Tip: drag & drop files here or press Ctrl+V for images")
                                    .size(11.0)
                                    .color(palette.dim),
                            );
                            if icon_button(ui, palette, Icon::Close, 20.0, false, "Close").clicked() {
                                app.attach_menu_open = false;
                            }
                        });
                    });
                ui.add_space(5.0);
            }

            if let Some(pending) = app.pending_attachment.clone() {
                let preview_tex = pending
                    .preview_path
                    .as_deref()
                    .and_then(|p| app.media_texture(ui.ctx(), p));
                let sz = pending.bytes.len() as u64;
                let size_lbl = if sz >= 1_048_576 {
                    format!("{:.1} MB", sz as f64 / 1_048_576.0)
                } else {
                    format!("{} KB", (sz / 1024).max(1))
                };
                let mut clear_pending = false;
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.accent))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if let Some(tex) = preview_tex {
                                let tsize = tex.size_vec2();
                                let aspect = (tsize.x / tsize.y.max(1.0)).clamp(0.5, 2.0);
                                let h = 44.0;
                                let w = h * aspect;
                                ui.add(
                                    egui::Image::new((tex.id(), vec2(w, h)))
                                        .corner_radius(CornerRadius::same(6)),
                                );
                            } else {
                                let (ic_r, _) =
                                    ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                                ui.painter()
                                    .circle_filled(ic_r.center(), 16.0, palette.accent_dim);
                                paint_icon(
                                    ui.painter(),
                                    ic_r.shrink(8.0),
                                    Icon::FileDoc,
                                    palette.accent,
                                );
                            }
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(
                                    RichText::new(&pending.filename)
                                        .size(12.5)
                                        .strong()
                                        .color(palette.text),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {} · Ready to send",
                                        if pending.is_image { "Photo" } else { "File" },
                                        size_lbl
                                    ))
                                    .size(11.0)
                                    .color(palette.accent),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if icon_button(
                                        ui,
                                        palette,
                                        Icon::Close,
                                        22.0,
                                        false,
                                        "Remove attachment",
                                    )
                                    .clicked()
                                    {
                                        clear_pending = true;
                                    }
                                },
                            );
                        });
                    });
                if clear_pending {
                    app.pending_attachment = None;
                }
                ui.add_space(5.0);
            }

            let draft_non_empty = app
                .active_account()
                .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                .is_some_and(|c| !c.draft.trim().is_empty())
                || app.pending_attachment.is_some();
            let mut send_now = false;

            Frame::new()
                .fill(palette.surface)
                .stroke(Stroke::new(1.0, palette.outline_strong))
                .corner_radius(CornerRadius::same(20))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if icon_button(
                            ui,
                            palette,
                            Icon::Plus,
                            28.0,
                            app.attach_menu_open,
                            "Attach document or voice note",
                        )
                        .clicked()
                        {
                            app.attach_menu_open = !app.attach_menu_open;
                            app.emoji_picker_open = false;
                        }

                        if icon_button(
                            ui,
                            palette,
                            Icon::Smiley,
                            28.0,
                            app.emoji_picker_open,
                            "Emoji picker",
                        )
                        .clicked()
                        {
                            app.emoji_picker_open = !app.emoji_picker_open;
                            app.attach_menu_open = false;
                        }

                        let input_w = (ui.available_width() - 38.0).max(80.0);
                        if let Some(c) = app
                            .active_account_mut()
                            .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                        {
                            let enter_pressed = ui.input(|i| {
                                i.key_pressed(egui::Key::Enter) && !i.modifiers.shift
                            });
                            let resp = ui.add(
                                TextEdit::multiline(&mut c.draft)
                                    .frame(Frame::NONE)
                                    .desired_rows(1)
                                    .desired_width(input_w)
                                    .hint_text(
                                        RichText::new("Type a message")
                                            .size(13.5)
                                            .color(palette.dim),
                                    ),
                            );
                            if resp.has_focus() && enter_pressed {
                                if c.draft.ends_with('\n') {
                                    c.draft.pop();
                                }
                                send_now = true;
                            }
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if draft_non_empty {
                                if icon_button(ui, palette, Icon::Send, 28.0, true, "Send (Enter)")
                                    .clicked()
                                {
                                    send_now = true;
                                }
                            } else {
                                icon_button(
                                    ui,
                                    palette,
                                    Icon::Mic,
                                    28.0,
                                    false,
                                    "Type a message to send",
                                );
                            }
                        });
                    });
                });

            if send_now {
                app.emoji_picker_open = false;
                if app.pending_attachment.is_some() {
                    let caption = app
                        .active_account()
                        .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                        .map(|c| c.draft.clone())
                        .unwrap_or_default();
                    app.send_pending_attachment(caption);
                } else {
                    app.send_draft();
                }
            }
        });

    // Central Chat Canvas with Denser ZapFast Doodle Wallpaper, Date Pills & Snug Inline-Time Bubbles
    egui::CentralPanel::no_frame()
        .frame(Frame::new().fill(palette.chat).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let canvas_rect = ui.max_rect();
            paint_doodle_wallpaper(ui.painter(), canvas_rect, palette.doodle);

            let search_q = app.conv_search_query.trim().to_lowercase();
            let mut action_download: Option<(Option<String>, Option<crate::model::MediaDownloadSpec>, Option<String>, String, u64)> = None;
            let mut action_open_lightbox: Option<u64> = None;
            let mut action_reply: Option<QuotedReply> = None;
            let mut action_react: Option<(u64, String)> = None;
            let mut action_star: Option<u64> = None;
            let mut action_delete: Option<(u64, bool)> = None;
            let mut action_edit: Option<(u64, String)> = None;
            let mut action_copy: Option<String> = None;
            let mut action_toggle_voice: Option<u64> = None;
            let mut action_cycle_speed = false;
            let mut action_msg_info: Option<u64> = None;
            let mut action_forward: Option<u64> = None;

            // Pre-load visible media textures for this chat without cloning messages
            let media_paths: Vec<(u64, String)> = app
                .active_account()
                .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                .map(|c| {
                    c.messages
                        .iter()
                        .filter_map(|m| {
                            if m.voice_note.is_none() && m.attachment.is_none() {
                                m.media_path.as_ref().map(|p| (m.id, p.clone()))
                            } else {
                                None
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            let mut media_tex_map: std::collections::HashMap<u64, egui::TextureHandle> =
                std::collections::HashMap::with_capacity(media_paths.len());
            for (mid, p) in &media_paths {
                if let Some(tex) = app.media_texture(ui.ctx(), p) {
                    media_tex_map.insert(*mid, tex);
                }
            }

            // Pre-resolve live group sender names & per-sender pastel colors (zero Message clones)
            let is_group = chat_meta.is_group;
            let sender_display_map = if is_group {
                app.resolve_group_senders_for_chat(chat_id)
            } else {
                std::collections::HashMap::new()
            };

            let playing_id = app.playing_voice_id;
            let voice_progress = app.voice_progress;
            let voice_speed = app.voice_speed;
            let bubble_style = app.settings.bubble_style;
            let group_others_count: Option<usize> = app
                .active_account()
                .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                .and_then(|c| {
                    if !c.is_group {
                        return None;
                    }
                    let total = c
                        .participant_count
                        .map(|n| n as usize)
                        .filter(|&n| n >= 2)
                        .or_else(|| {
                            let n = c.participant_entries.len().max(c.participants.len());
                            (n >= 2).then_some(n)
                        })?;
                    Some(total.saturating_sub(1).max(1))
                });

            ScrollArea::vertical()
                .id_salt(("conv-scroll", chat_id))
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    Frame::new()
                        .inner_margin(Margin::symmetric(18, 10))
                        .show(ui, |ui| {
                            if slide_offset > 0.1 {
                                ui.add_space(slide_offset);
                            }
                            ui.spacing_mut().item_spacing.y = 4.0;
                            let max_bubble_w = (ui.available_width() * 0.62).clamp(240.0, 520.0);
                            let mut prev_outgoing: Option<bool> = None;

                            if let Some(messages) = app
                                .active_account()
                                .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                                .map(|c| c.messages.as_slice())
                            {
                                for msg in messages {
                                    if !search_q.is_empty()
                                        && !msg.body.to_lowercase().contains(&search_q)
                                        && !msg
                                            .attachment
                                            .as_ref()
                                            .map(|a| a.filename.to_lowercase().contains(&search_q))
                                            .unwrap_or(false)
                                    {
                                        continue;
                                    }

                                    // Compact Centered Date Divider Pill (exact picture-2.png proportions)
                                    if let Some(date_label) = &msg.date_header {
                                        ui.add_space(6.0);
                                        let row_w = ui.available_width();
                                        let (row_r, _) =
                                            ui.allocate_exact_size(vec2(row_w, 24.0), Sense::hover());
                                        let galley = ui.painter().layout_no_wrap(
                                            date_label.clone(),
                                            FontId::proportional(11.0),
                                            palette.secondary,
                                        );
                                        let pill_r = egui::Rect::from_center_size(
                                            row_r.center(),
                                            vec2(galley.size().x + 22.0, 22.0),
                                        );
                                        ui.painter().rect_filled(
                                            pill_r,
                                            CornerRadius::same(11),
                                            palette.surface,
                                        );
                                        ui.painter().rect_stroke(
                                            pill_r,
                                            CornerRadius::same(11),
                                            Stroke::new(1.0, palette.outline),
                                            egui::StrokeKind::Inside,
                                        );
                                        ui.painter().galley(
                                            pos2(
                                                pill_r.center().x - galley.size().x * 0.5,
                                                pill_r.center().y - galley.size().y * 0.5,
                                            ),
                                            galley,
                                            palette.secondary,
                                        );
                                        ui.add_space(6.0);
                                    } else if let Some(prev) = prev_outgoing {
                                        if prev != msg.outgoing {
                                            ui.add_space(4.0);
                                        }
                                    }

                                    render_message_row(
                                        ui,
                                        palette,
                                        msg,
                                        media_tex_map.get(&msg.id),
                                        sender_display_map.get(&msg.id),
                                        is_group,
                                        group_others_count,
                                        max_bubble_w,
                                        bubble_style,
                                        playing_id,
                                        voice_progress,
                                        voice_speed,
                                        &mut action_download,
                                        &mut action_open_lightbox,
                                        &mut action_reply,
                                        &mut action_react,
                                        &mut action_star,
                                        &mut action_delete,
                                        &mut action_edit,
                                        &mut action_copy,
                                        &mut action_toggle_voice,
                                        &mut action_cycle_speed,
                                        &mut action_msg_info,
                                        &mut action_forward,
                                    );
                                    prev_outgoing = Some(msg.outgoing);
                                }
                            }
                        });
                });

            if let Some((wa_id_opt, spec_opt, cached_path, fname, bytes)) = action_download {
                if let (Some(wid), Some(spec)) = (wa_id_opt, spec_opt) {
                    app.push_toast("Downloading File", format!("Fetching {fname} from WhatsApp…"), "Downloads");
                    let chat_jid = chat_meta.wa_jid.clone().unwrap_or_default();
                    app.request_media_download(
                        app.active_account_id,
                        chat_jid,
                        wid,
                        spec,
                        true,
                        false,
                    );
                } else if let Some(p) = cached_path {
                    crate::desktop_services::open_local_file(std::path::Path::new(&p));
                } else {
                    app.record_download(&fname, bytes);
                }
            }
            if let Some(mid) = action_open_lightbox {
                app.open_media_lightbox(chat_id, mid);
            }
            if let Some(rep) = action_reply {
                app.replying_to = Some(rep);
            }
            if let Some((mid, emoji)) = action_react {
                app.react_to_message(chat_id, mid, &emoji);
            }
            if let Some(mid) = action_star {
                if let Some(m) = app
                    .active_account_mut()
                    .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                    .and_then(|c| c.messages.iter_mut().find(|m| m.id == mid))
                {
                    m.starred = !m.starred;
                    app.dirty = true;
                }
            }
            if let Some((mid, for_everyone)) = action_delete {
                app.delete_message(chat_id, mid, for_everyone);
            }
            if let Some((mid, body)) = action_edit {
                app.editing_message_id = Some(mid);
                app.replying_to = None;
                if let Some(c) = app
                    .active_account_mut()
                    .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                {
                    c.draft = body;
                }
            }
            if let Some(text) = action_copy {
                ui.ctx().copy_text(text);
                app.push_toast("Copied", "Message text copied to clipboard.", "Chat");
            }
            if let Some(vid) = action_toggle_voice {
                app.play_or_toggle_voice_note(vid);
            }
            if action_cycle_speed {
                app.voice_speed = if app.voice_speed < 1.25 {
                    1.5
                } else if app.voice_speed < 1.75 {
                    2.0
                } else {
                    1.0
                };
            }
            if let Some(mid) = action_msg_info {
                app.message_info_target = Some((chat_id, mid));
            }
            if let Some(mid) = action_forward {
                app.forward_target = Some((chat_id, mid));
                app.forward_query.clear();
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn render_message_row(
    ui: &mut Ui,
    palette: &Palette,
    msg: &Message,
    media_tex: Option<&egui::TextureHandle>,
    resolved_sender: Option<&(String, Color32)>,
    is_group: bool,
    group_others_count: Option<usize>,
    max_w: f32,
    bubble_style: BubbleStyle,
    playing_id: Option<u64>,
    voice_progress: f32,
    voice_speed: f32,
    action_download: &mut Option<(Option<String>, Option<crate::model::MediaDownloadSpec>, Option<String>, String, u64)>,
    action_open_lightbox: &mut Option<u64>,
    action_reply: &mut Option<QuotedReply>,
    action_react: &mut Option<(u64, String)>,
    action_star: &mut Option<u64>,
    action_delete: &mut Option<(u64, bool)>,
    action_edit: &mut Option<(u64, String)>,
    action_copy: &mut Option<String>,
    action_toggle_voice: &mut Option<u64>,
    action_cycle_speed: &mut bool,
    action_msg_info: &mut Option<u64>,
    action_forward: &mut Option<u64>,
) {
    let outer_align = if msg.outgoing {
        egui::Align::Max
    } else {
        egui::Align::Min
    };

    let fill = if msg.outgoing {
        palette.bubble_out
    } else {
        palette.bubble_in
    };
    let border = if msg.outgoing {
        palette.bubble_out_border
    } else {
        palette.bubble_in_border
    };
    let radius = match bubble_style {
        BubbleStyle::Classic => {
            if msg.outgoing {
                CornerRadius {
                    nw: 9,
                    ne: 3,
                    sw: 9,
                    se: 9,
                }
            } else {
                CornerRadius {
                    nw: 3,
                    ne: 9,
                    sw: 9,
                    se: 9,
                }
            }
        }
        BubbleStyle::Modern => CornerRadius::same(14),
    };

    let is_simple_text = msg.reply_to.is_none()
        && msg.attachment.is_none()
        && msg.voice_note.is_none()
        && msg.media_caption.is_none()
        && !(is_group && !msg.outgoing);

    ui.with_layout(egui::Layout::top_down(outer_align), |ui| {
        let has_media_card = crate::app::is_gallery_media(msg) || media_tex.is_some();
        let needs_text_bubble = !has_media_card
            || !msg.body.trim().is_empty()
            || msg.reply_to.is_some()
            || msg.attachment.is_some()
            || msg.voice_note.is_some();
        let mut media_card_rect: Option<egui::Rect> = None;
        let mut media_click_resp: Option<egui::Response> = None;

        // Optional Inline Photo / Sticker / Video Preview Card (click to open scrollable gallery!)
        if has_media_card {
            let is_video = crate::app::is_message_video(msg);
            let cap_label = msg
                .media_caption
                .clone()
                .unwrap_or_else(|| if is_video { "Video" } else { "Photo" }.to_owned());
            let media_frame_resp = Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(4))
                .show(ui, |ui| {
                    // Show group sender name above caption-less group media (just like WhatsApp)
                    if !needs_text_bubble && is_group && !msg.outgoing {
                        let (sname, scol) = match resolved_sender {
                            Some((n, c)) => (n.as_str(), *c),
                            None => (msg.sender.as_str(), palette.accent),
                        };
                        ui.horizontal(|ui| {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(sname)
                                    .size(11.5)
                                    .strong()
                                    .color(scol),
                            );
                        });
                        ui.add_space(2.0);
                    }

                    let paint_media_time_pill = |painter: &egui::Painter, mr: egui::Rect| {
                        let ts_text = if msg.starred {
                            format!("* {}", msg.timestamp)
                        } else {
                            msg.timestamp.clone()
                        };
                        let ts_galley = painter.layout_no_wrap(
                            ts_text,
                            FontId::proportional(9.5),
                            palette.text,
                        );
                        let tick_w = if msg.outgoing { 16.0 } else { 0.0 };
                        let pill_w = ts_galley.size().x + tick_w + 12.0;
                        let pill_r = egui::Rect::from_min_size(
                            pos2(mr.right() - pill_w - 4.0, mr.bottom() - 20.0),
                            vec2(pill_w, 16.0),
                        );
                        painter.rect_filled(
                            pill_r,
                            CornerRadius::same(7),
                            Color32::from_rgba_unmultiplied(0, 0, 0, 168),
                        );
                        painter.galley(
                            pos2(
                                pill_r.left() + 6.0,
                                pill_r.center().y - ts_galley.size().y * 0.5,
                            ),
                            ts_galley,
                            palette.text,
                        );
                        if msg.outgoing {
                            let (tick_icon, tick_col) = match msg.status {
                                DeliveryStatus::Read => (Icon::CheckDouble, palette.read),
                                DeliveryStatus::Delivered => {
                                    (Icon::CheckDouble, palette.secondary)
                                }
                                DeliveryStatus::Sent => (Icon::CheckSingle, palette.secondary),
                            };
                            paint_icon(
                                painter,
                                egui::Rect::from_center_size(
                                    pos2(pill_r.right() - 10.0, pill_r.center().y),
                                    vec2(12.0, 12.0),
                                ),
                                tick_icon,
                                tick_col,
                            );
                        }
                    };

                    if let Some(tex) = media_tex {
                        let tsize = tex.size_vec2();
                        let scale = (276.0 / tsize.x.max(1.0))
                            .min(250.0 / tsize.y.max(1.0))
                            .min(1.0);
                        let disp = vec2(
                            (tsize.x * scale).max(110.0),
                            (tsize.y * scale).max(76.0),
                        );
                        let (mr, resp) = ui.allocate_exact_size(disp, Sense::click());
                        ui.painter().image(
                            tex.id(),
                            mr,
                            egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        if is_video {
                            let badge_r = 22.0;
                            ui.painter().circle_filled(
                                mr.center(),
                                badge_r,
                                Color32::from_rgba_unmultiplied(6, 11, 14, 190),
                            );
                            ui.painter().circle_stroke(
                                mr.center(),
                                badge_r,
                                Stroke::new(1.5, palette.accent),
                            );
                            paint_icon(
                                ui.painter(),
                                egui::Rect::from_center_size(
                                    mr.center() + vec2(1.5, 0.0),
                                    vec2(20.0, 20.0),
                                ),
                                Icon::Play,
                                palette.text,
                            );
                        }
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            ui.painter().rect_stroke(
                                mr,
                                CornerRadius::same(6),
                                Stroke::new(1.5, palette.accent),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if !needs_text_bubble {
                            paint_media_time_pill(ui.painter(), mr);
                        }
                        let tip = if is_video {
                            "Click to view video in gallery"
                        } else {
                            "Click to open & zoom photo"
                        };
                        let resp = resp.on_hover_text(tip);
                        if resp.clicked() {
                            *action_open_lightbox = Some(msg.id);
                        }
                        media_click_resp = Some(resp);
                    } else {
                        let (mr, resp) = ui.allocate_exact_size(vec2(236.0, 96.0), Sense::click());
                        ui.painter().rect_filled(
                            mr,
                            CornerRadius::same(6),
                            Color32::from_rgb(0x1c, 0x2a, 0x33),
                        );
                        if is_video {
                            let icon_center = mr.center() - vec2(0.0, 14.0);
                            ui.painter().circle_filled(
                                icon_center,
                                16.0,
                                Color32::from_rgba_unmultiplied(0, 168, 132, 48),
                            );
                            paint_icon(
                                ui.painter(),
                                egui::Rect::from_center_size(
                                    icon_center + vec2(1.0, 0.0),
                                    vec2(16.0, 16.0),
                                ),
                                Icon::Play,
                                palette.accent,
                            );
                            ui.painter().text(
                                mr.center() + vec2(0.0, 12.0),
                                egui::Align2::CENTER_CENTER,
                                &cap_label,
                                FontId::proportional(12.0),
                                palette.text,
                            );
                            ui.painter().text(
                                mr.center() + vec2(0.0, 28.0),
                                egui::Align2::CENTER_CENTER,
                                "Click to open video in gallery",
                                FontId::proportional(10.0),
                                palette.accent,
                            );
                        } else {
                            ui.painter().text(
                                mr.center() - vec2(0.0, 8.0),
                                egui::Align2::CENTER_CENTER,
                                &cap_label,
                                FontId::proportional(12.5),
                                palette.text,
                            );
                            ui.painter().text(
                                mr.center() + vec2(0.0, 12.0),
                                egui::Align2::CENTER_CENTER,
                                if msg.media_spec.is_some() {
                                    "Click to download preview"
                                } else {
                                    "Click to view in gallery"
                                },
                                FontId::proportional(10.5),
                                palette.accent,
                            );
                        }
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            ui.painter().rect_stroke(
                                mr,
                                CornerRadius::same(6),
                                Stroke::new(1.5, palette.accent),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if !needs_text_bubble {
                            paint_media_time_pill(ui.painter(), mr);
                        }
                        if resp.clicked() {
                            *action_open_lightbox = Some(msg.id);
                        }
                        media_click_resp = Some(resp);
                    }
                });
            media_card_rect = Some(media_frame_resp.response.rect);
            if needs_text_bubble {
                ui.add_space(3.0);
            }
        }

        // Compute tight content-hugging width so outgoing & incoming bubbles never stretch past their text
        let emoji_only = crate::emoji::emoji_only_clusters(&msg.body);
        let is_snug_single_line = (is_simple_text
            || (has_media_card
                && msg.reply_to.is_none()
                && msg.attachment.is_none()
                && msg.voice_note.is_none()
                && !(is_group && !msg.outgoing)))
            && !msg.body.trim().contains('\n');
        let snug_w = if is_snug_single_line {
            let meta_w = 36.0
                + if msg.edited { 36.0 } else { 0.0 }
                + if msg.outgoing { 22.0 } else { 0.0 };
            if let Some(clusters) = &emoji_only {
                (clusters.len() as f32 * 38.0 + meta_w + 18.0).min(max_w)
            } else {
                let measured_text = if crate::emoji::contains_emoji(&msg.body) {
                    let mut s = String::with_capacity(msg.body.len());
                    for seg in crate::emoji::split_emoji_segments(&msg.body) {
                        match seg {
                            crate::emoji::Segment::Text(t) => s.push_str(t),
                            crate::emoji::Segment::Emoji(_) => s.push(crate::emoji::EMOJI_PLACEHOLDER),
                        }
                    }
                    s
                } else {
                    msg.body.clone()
                };
                let text_g = ui.painter().layout_no_wrap(
                    measured_text,
                    FontId::proportional(13.2),
                    palette.text,
                );
                (text_g.size().x + meta_w + 18.0).min(max_w)
            }
        } else if msg.reply_to.is_some()
            && msg.attachment.is_none()
            && msg.voice_note.is_none()
        {
            let text_w = if let Some(clusters) = &emoji_only {
                clusters.len() as f32 * 38.0
            } else {
                ui.painter()
                    .layout_no_wrap(
                        msg.body.clone(),
                        FontId::proportional(13.2),
                        palette.text,
                    )
                    .size()
                    .x
            };
            (text_w + 90.0).clamp(210.0, max_w)
        } else {
            max_w
        };

        let text_bubble_rect = if needs_text_bubble {
            let frame_resp = Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(radius)
                .inner_margin(Margin::symmetric(10, 5))
                .show(ui, |ui| {
                    ui.set_max_width(snug_w);
                    if is_snug_single_line && snug_w < max_w - 4.0 {
                        // ZapFast signature single-line snug bubble with inline timestamp & ticks (left-to-right!)
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::BOTTOM), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            render_formatted_body(ui, palette, &msg.body);
                            render_inline_meta(ui, palette, msg, is_group, group_others_count, action_msg_info);
                        });
                    } else {
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 5.0;

                        if is_group && !msg.outgoing {
                            let (sname, scol) = match resolved_sender {
                                Some((n, c)) => (n.as_str(), *c),
                                None => (msg.sender.as_str(), palette.accent),
                            };
                            ui.label(
                                RichText::new(sname)
                                    .size(11.5)
                                    .strong()
                                    .color(scol),
                            );
                        }

                        // Quoted Reply Block (picture-2.png right-top magenta bar)
                        if let Some(reply) = &msg.reply_to {
                            let inner_bg = Color32::from_rgba_unmultiplied(0, 0, 0, 54);
                            Frame::new()
                                .fill(inner_bg)
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(8, 5))
                                .show(ui, |ui| {
                                    ui.set_width((snug_w - 16.0).max(185.0));
                                    ui.horizontal(|ui| {
                                        let (bar, _) =
                                            ui.allocate_exact_size(vec2(3.0, 28.0), Sense::hover());
                                        ui.painter().rect_filled(
                                            bar,
                                            CornerRadius::same(2),
                                            Color32::from_rgb(0xd4, 0x62, 0x9b),
                                        );
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            ui.label(
                                                RichText::new(&reply.author)
                                                    .size(11.5)
                                                    .strong()
                                                    .color(Color32::from_rgb(0xe0, 0x7b, 0xae)),
                                            );
                                            render_singleline_emoji_label(
                                                ui,
                                                &reply.preview,
                                                11.5,
                                                palette.secondary,
                                                (snug_w - 42.0).max(120.0),
                                            );
                                        });
                                    });
                                });
                        }

                        // Document Attachment Card
                        if let Some(att) = &msg.attachment {
                            let card_bg = Color32::from_rgba_unmultiplied(0, 0, 0, 52);
                            Frame::new()
                                .fill(card_bg)
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.set_min_width(240.0);
                                    ui.horizontal(|ui| {
                                        let (ic_r, _) =
                                            ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                                        ui.painter().circle_filled(
                                            ic_r.center(),
                                            15.5,
                                            palette.accent_dim,
                                        );
                                        paint_icon(
                                            ui.painter(),
                                            ic_r.shrink(8.0),
                                            Icon::FileDoc,
                                            palette.accent,
                                        );
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            ui.label(
                                                RichText::new(&att.filename)
                                                    .size(12.5)
                                                    .strong()
                                                    .color(palette.text),
                                            );
                                            ui.label(
                                                RichText::new(&att.meta)
                                                    .size(11.0)
                                                    .color(palette.secondary),
                                            );
                                        });
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if icon_button(
                                                    ui,
                                                    palette,
                                                    Icon::Download,
                                                    26.0,
                                                    false,
                                                    "Download file",
                                                )
                                                .clicked()
                                                {
                                                    *action_download = Some((
                                                        msg.wa_id.clone(),
                                                        msg.media_spec.clone(),
                                                        msg.media_path.clone(),
                                                        att.filename.clone(),
                                                        att.size_bytes,
                                                    ));
                                                }
                                            },
                                        );
                                    });
                                });
                        }

                        // Voice Note Waveform
                        if let Some(vn) = &msg.voice_note {
                            let is_playing = playing_id == Some(msg.id);
                            ui.horizontal(|ui| {
                                let (btn_r, btn_resp) =
                                    ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                                ui.painter().circle_filled(
                                    btn_r.center(),
                                    15.5,
                                    if is_playing {
                                        palette.accent
                                    } else {
                                        palette.accent_dim
                                    },
                                );
                                paint_icon(
                                    ui.painter(),
                                    btn_r.shrink(8.0),
                                    if is_playing { Icon::Pause } else { Icon::Play },
                                    if is_playing {
                                        palette.on_accent
                                    } else {
                                        palette.accent
                                    },
                                );
                                if btn_resp.on_hover_text("Play / pause voice note").clicked() {
                                    *action_toggle_voice = Some(msg.id);
                                }
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    let bar_count = vn.bars.len().max(1);
                                    let wave_w = (bar_count as f32 * 6.0).min(210.0);
                                    let (wave_r, _) =
                                        ui.allocate_exact_size(vec2(wave_w, 22.0), Sense::hover());
                                    let step = wave_w / bar_count as f32;
                                    for (i, amp) in vn.bars.iter().enumerate() {
                                        let frac = i as f32 / bar_count as f32;
                                        let h = ((*amp as f32 / 100.0) * 20.0).max(3.5);
                                        let x = wave_r.left() + i as f32 * step + step * 0.5;
                                        let played = is_playing && frac <= voice_progress;
                                        let col = if played {
                                            palette.accent
                                        } else {
                                            palette.secondary
                                        };
                                        ui.painter().line_segment(
                                            [
                                                pos2(x, wave_r.center().y - h * 0.5),
                                                pos2(x, wave_r.center().y + h * 0.5),
                                            ],
                                            Stroke::new(2.0, col),
                                        );
                                    }
                                    ui.horizontal(|ui| {
                                        let elapsed = if is_playing {
                                            (vn.duration_secs as f32 * voice_progress).round() as u32
                                        } else {
                                            vn.duration_secs
                                        };
                                        ui.label(
                                            RichText::new(format!("{}:{:02}", elapsed / 60, elapsed % 60))
                                                .size(10.5)
                                                .color(palette.secondary),
                                        );
                                        if is_playing
                                            && ui.small_button(format!("{voice_speed:.1}x")).clicked()
                                        {
                                            *action_cycle_speed = true;
                                        }
                                    });
                                });
                            });
                        }

                        if !msg.body.is_empty() {
                            if msg.reply_to.is_some()
                                && !msg.body.contains('\n')
                                && msg.body.chars().count() <= 34
                            {
                                ui.with_layout(egui::Layout::left_to_right(egui::Align::BOTTOM), |ui| {
                                    render_formatted_body(ui, palette, &msg.body);
                                    ui.add_space(16.0);
                                    render_inline_meta(ui, palette, msg, is_group, group_others_count, action_msg_info);
                                });
                            } else {
                                render_formatted_body(ui, palette, &msg.body);
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        render_inline_meta_rtl(ui, palette, msg, is_group, group_others_count, action_msg_info);
                                    },
                                );
                            }
                        } else {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    render_inline_meta_rtl(ui, palette, msg, is_group, group_others_count, action_msg_info);
                                },
                            );
                        }
                    });
                }
            });
            Some(frame_resp.response.rect)
        } else {
            None
        };

        // Reliable right-click context menu WITHOUT stealing left-clicks from the media preview card!
        let bubble_rect = match (media_card_rect, text_bubble_rect) {
            (Some(mr), Some(tr)) => mr.union(tr),
            (Some(mr), None) => mr,
            (None, Some(tr)) => tr,
            (None, None) => egui::Rect::NOTHING,
        };
        let text_bubble_interact = text_bubble_rect.map(|tr| {
            ui.interact(
                tr,
                ui.scope_id().with(("msg-ctx", msg.id)),
                Sense::click(),
            )
        });

        let btn_rect = if msg.outgoing {
            egui::Rect::from_min_size(
                pos2(bubble_rect.left() - 28.0, bubble_rect.top() + 3.0),
                vec2(24.0, 24.0),
            )
        } else {
            egui::Rect::from_min_size(
                pos2(bubble_rect.right() + 4.0, bubble_rect.top() + 3.0),
                vec2(24.0, 24.0),
            )
        };
        let hover_zone = bubble_rect.union(btn_rect).expand(6.0);
        let pointer_near = ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|p| hover_zone.contains(p));
        let menu_btn_resp = ui.interact(
            btn_rect,
            ui.scope_id().with(("msg-more-btn", msg.id)),
            Sense::click(),
        );
        let menu_is_open = egui::Popup::is_id_open(ui.ctx(), menu_btn_resp.id.with("popup"));
        if pointer_near || menu_is_open {
            let bg = if menu_btn_resp.hovered() || menu_is_open {
                palette.surface_active
            } else {
                palette.surface
            };
            ui.painter()
                .circle_filled(btn_rect.center(), 11.5, bg);
            ui.painter().circle_stroke(
                btn_rect.center(),
                11.5,
                Stroke::new(1.0, palette.outline_strong),
            );
            paint_icon(
                ui.painter(),
                btn_rect.shrink(4.0),
                Icon::MoreDots,
                if menu_btn_resp.hovered() || menu_is_open {
                    palette.accent
                } else {
                    palette.secondary
                },
            );
        }

        let mut render_msg_menu = |ui: &mut Ui| {
            ui.set_min_width(222.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for (emoji, label) in [
                    ("👍", "Thumbs up"),
                    ("❤️", "Love"),
                    ("😂", "Haha"),
                    ("😮", "Wow"),
                    ("😢", "Sad"),
                    ("🙏", "Thanks"),
                    ("🔥", "Fire"),
                ] {
                    if crate::emoji::emoji_button(
                        ui,
                        emoji,
                        27.0,
                        palette.surface,
                        palette.surface_hover,
                        Color32::TRANSPARENT,
                        label,
                    )
                    .clicked()
                    {
                        *action_react = Some((msg.id, emoji.to_owned()));
                        ui.close();
                    }
                }
            });
            ui.separator();
            if ui.button("Reply").clicked() {
                let preview = if !msg.body.is_empty() {
                    msg.body.chars().take(60).collect()
                } else if let Some(att) = &msg.attachment {
                    format!("Document: {}", att.filename)
                } else if let Some(vn) = &msg.voice_note {
                    format!(
                        "Voice message ({}:{:02})",
                        vn.duration_secs / 60,
                        vn.duration_secs % 60
                    )
                } else {
                    "Message".to_owned()
                };
                *action_reply = Some(QuotedReply {
                    author: msg.sender.clone(),
                    preview,
                    accent_seed: 0,
                    wa_id: msg.wa_id.clone(),
                    participant: msg.sender_jid.clone(),
                });
                ui.close();
            }
            if (!msg.body.trim().is_empty() || msg.media_path.is_some())
                && msg.body != "You deleted this message"
                && msg.body != "This message was deleted"
                && ui.button("Forward").clicked()
            {
                *action_forward = Some(msg.id);
                ui.close();
            }
            if !msg.body.trim().is_empty() && ui.button("Copy text").clicked() {
                *action_copy = Some(msg.body.clone());
                ui.close();
            }
            if msg.outgoing
                && !msg.body.trim().is_empty()
                && msg.body != "You deleted this message"
                && ui.button("Edit message").clicked()
            {
                *action_edit = Some((msg.id, msg.body.clone()));
                ui.close();
            }
            if ui
                .button(if msg.starred {
                    "Unstar message"
                } else {
                    "Star message"
                })
                .clicked()
            {
                *action_star = Some(msg.id);
                ui.close();
            }
            if msg.outgoing && is_group && ui.button("Message Info").clicked() {
                *action_msg_info = Some(msg.id);
                ui.close();
            }
            ui.separator();
            if msg.outgoing
                && msg.body != "You deleted this message"
                && ui
                    .button(RichText::new("Delete for everyone").color(palette.danger))
                    .clicked()
            {
                *action_delete = Some((msg.id, true));
                ui.close();
            }
            if ui
                .button(RichText::new("Delete for me").color(palette.warning))
                .clicked()
            {
                *action_delete = Some((msg.id, false));
                ui.close();
            }
        };

        if let Some(mresp) = media_click_resp {
            mresp.context_menu(&mut render_msg_menu);
        }
        if let Some(tresp) = text_bubble_interact {
            tresp.context_menu(&mut render_msg_menu);
        }
        egui::Popup::menu(&menu_btn_resp)
            .id(menu_btn_resp.id.with("popup"))
            .show(&mut render_msg_menu);

        // Compact Floating Reaction Pill tucked right below the bubble's corner
        if !msg.reactions.is_empty() {
            let row_w = ui.available_width();
            let (row_r, _) = ui.allocate_exact_size(vec2(row_w, 22.0), Sense::hover());
            let mut cursor_x = if msg.outgoing {
                row_r.right() - 4.0
            } else {
                row_r.left() + 4.0
            };
            for react in &msg.reactions {
                let mut parts = react.split_whitespace();
                let emoji_str = parts.next().unwrap_or(react.as_str());
                let count: usize = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1);
                let count_galley = (count > 1).then(|| {
                    ui.painter().layout_no_wrap(
                        count.to_string(),
                        FontId::proportional(10.5),
                        palette.secondary,
                    )
                });
                let icon_side = 15.0;
                let pill_w = if let Some(ref g) = count_galley {
                    6.0 + icon_side + 4.0 + g.size().x + 7.0
                } else {
                    6.0 + icon_side + 6.0
                };
                let pill_r = if msg.outgoing {
                    let r = egui::Rect::from_min_size(
                        pos2(cursor_x - pill_w, row_r.top()),
                        vec2(pill_w, 21.0),
                    );
                    cursor_x -= pill_w + 4.0;
                    r
                } else {
                    let r = egui::Rect::from_min_size(
                        pos2(cursor_x, row_r.top()),
                        vec2(pill_w, 21.0),
                    );
                    cursor_x += pill_w + 4.0;
                    r
                };
                let resp = ui.interact(
                    pill_r,
                    ui.scope_id().with(("react", msg.id, react)),
                    Sense::click(),
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().rect_filled(
                    pill_r,
                    CornerRadius::same(11),
                    if resp.hovered() {
                        palette.surface_hover
                    } else {
                        palette.surface
                    },
                );
                ui.painter().rect_stroke(
                    pill_r,
                    CornerRadius::same(11),
                    Stroke::new(1.0, palette.outline_strong),
                    egui::StrokeKind::Inside,
                );
                let ic_r = egui::Rect::from_min_size(
                    pos2(pill_r.left() + 6.0, pill_r.center().y - icon_side * 0.5),
                    vec2(icon_side, icon_side),
                );
                if !crate::emoji::paint_emoji_cluster(ui.painter(), ui.ctx(), emoji_str, ic_r) {
                    ui.painter().text(
                        ic_r.center(),
                        egui::Align2::CENTER_CENTER,
                        emoji_str,
                        FontId::proportional(12.0),
                        palette.text,
                    );
                }
                if let Some(g) = count_galley {
                    ui.painter().galley(
                        pos2(ic_r.right() + 4.0, pill_r.center().y - g.size().y * 0.5),
                        g,
                        palette.secondary,
                    );
                }
                if resp.clicked() {
                    *action_react = Some((msg.id, emoji_str.to_owned()));
                }
            }
        }
    });
}

fn paint_status_tick(
    ui: &mut Ui,
    palette: &Palette,
    msg: &Message,
    is_group: bool,
    group_others_count: Option<usize>,
    action_msg_info: &mut Option<u64>,
) {
    let sense = if is_group { Sense::click() } else { Sense::hover() };
    let (tick_r, resp) = ui.allocate_exact_size(vec2(15.0, 11.0), sense);
    let (ic, col) = match msg.status {
        DeliveryStatus::Sent => (Icon::CheckSingle, palette.secondary),
        DeliveryStatus::Delivered => (Icon::CheckDouble, palette.secondary),
        DeliveryStatus::Read => (Icon::CheckDouble, palette.read),
    };
    paint_icon(ui.painter(), tick_r, ic, col);
    let tip = if is_group {
        let r_cnt = msg.read_by.len();
        let d_cnt = msg.delivered_by.len().max(r_cnt);
        if let Some(total) = group_others_count {
            match msg.status {
                DeliveryStatus::Read => {
                    format!("Read by everyone ({total}/{total}) · click for Message Info")
                }
                DeliveryStatus::Delivered => format!(
                    "Delivered to all ({total}/{total}) · Read by {r_cnt}/{total} · click for Message Info"
                ),
                DeliveryStatus::Sent => format!(
                    "Sent · Delivered to {d_cnt}/{total} · Read by {r_cnt}/{total} · click for Message Info"
                ),
            }
        } else {
            format!(
                "{} · Delivered to {d_cnt} · Read by {r_cnt} · click for Message Info",
                msg.status.label()
            )
        }
    } else {
        msg.status.label().to_owned()
    };
    if resp.hovered() && is_group {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.on_hover_text(tip).clicked() && is_group {
        *action_msg_info = Some(msg.id);
    }
}

fn render_inline_meta(
    ui: &mut Ui,
    palette: &Palette,
    msg: &Message,
    is_group: bool,
    group_others_count: Option<usize>,
    action_msg_info: &mut Option<u64>,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if msg.edited {
            ui.label(
                RichText::new("edited")
                    .size(10.0)
                    .italics()
                    .color(palette.dim),
            );
        }
        ui.label(
            RichText::new(&msg.timestamp)
                .size(10.0)
                .color(palette.secondary),
        );
        if msg.outgoing {
            paint_status_tick(ui, palette, msg, is_group, group_others_count, action_msg_info);
        }
    });
}

/// Right-to-left metadata row for multi-line, media, document, and voice bubbles so
/// ticks stay pinned cleanly to the bottom-right corner without flipping left.
fn render_inline_meta_rtl(
    ui: &mut Ui,
    palette: &Palette,
    msg: &Message,
    is_group: bool,
    group_others_count: Option<usize>,
    action_msg_info: &mut Option<u64>,
) {
    ui.spacing_mut().item_spacing.x = 4.0;
    if msg.outgoing {
        paint_status_tick(ui, palette, msg, is_group, group_others_count, action_msg_info);
    }
    ui.label(
        RichText::new(&msg.timestamp)
            .size(10.0)
            .color(palette.secondary),
    );
    if msg.edited {
        ui.label(
            RichText::new("edited")
                .size(10.0)
                .italics()
                .color(palette.dim),
        );
    }
}

fn render_singleline_emoji_label(
    ui: &mut Ui,
    text: &str,
    size: f32,
    color: Color32,
    max_width: f32,
) {
    let font = FontId::proportional(size);
    if !crate::emoji::contains_emoji(text) {
        ui.label(RichText::new(text).size(size).color(color));
        return;
    }
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = max_width.max(40.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let mut placements = Vec::new();
    crate::emoji::append_job_with_emoji(
        &mut job,
        &mut placements,
        text,
        egui::TextFormat::simple(font, color),
    );
    let galley = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
    ui.painter().galley(rect.min, galley.clone(), color);
    crate::emoji::paint_galley_emojis(ui.painter(), ui.ctx(), &galley, rect.min, &placements, color);
}

fn render_formatted_body(ui: &mut Ui, palette: &Palette, text: &str) {
    // Jumbo full-color WhatsApp emojis when a message is just 1-3 emojis
    if let Some(clusters) = crate::emoji::emoji_only_clusters(text) {
        let side = 34.0;
        let gap = 4.0;
        let total_w = clusters.len() as f32 * side + (clusters.len().saturating_sub(1)) as f32 * gap;
        let (rect, _) = ui.allocate_exact_size(vec2(total_w, side), Sense::hover());
        for (i, cluster) in clusters.iter().enumerate() {
            let er = egui::Rect::from_min_size(
                pos2(rect.left() + i as f32 * (side + gap), rect.top()),
                vec2(side, side),
            );
            if !crate::emoji::paint_emoji_cluster(ui.painter(), ui.ctx(), cluster, er) {
                ui.painter().text(
                    er.center(),
                    egui::Align2::CENTER_CENTER,
                    cluster,
                    FontId::proportional(24.0),
                    palette.text,
                );
            }
        }
        return;
    }

    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = ui.available_width().max(40.0);
    let mut placements: Vec<String> = Vec::new();
    let font = FontId::proportional(13.2);
    let bold_font = FontId::proportional(13.5);

    for (line_idx, line) in text.lines().enumerate() {
        if line_idx > 0 {
            job.append("\n", 0.0, egui::TextFormat::simple(font.clone(), palette.text));
        }
        let mut rest = line;
        while !rest.is_empty() {
            if let Some(http_idx) = rest.find("https://").or_else(|| rest.find("http://")) {
                if http_idx > 0 {
                    append_styled_spans(
                        &mut job,
                        &mut placements,
                        &rest[..http_idx],
                        palette,
                        &font,
                        &bold_font,
                    );
                }
                let after = &rest[http_idx..];
                let end = after.find(char::is_whitespace).unwrap_or(after.len());
                let mut fmt = egui::TextFormat::simple(font.clone(), palette.link);
                fmt.underline = Stroke::new(1.0, palette.link);
                job.append(&after[..end], 0.0, fmt);
                rest = &after[end..];
            } else {
                append_styled_spans(&mut job, &mut placements, rest, palette, &font, &bold_font);
                break;
            }
        }
    }

    if placements.is_empty() {
        ui.label(job);
    } else {
        let galley = ui.painter().layout_job(job);
        let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
        ui.painter().galley(rect.min, galley.clone(), palette.text);
        crate::emoji::paint_galley_emojis(
            ui.painter(),
            ui.ctx(),
            &galley,
            rect.min,
            &placements,
            palette.text,
        );
    }
}

fn append_styled_spans(
    job: &mut egui::text::LayoutJob,
    placements: &mut Vec<String>,
    mut slice: &str,
    palette: &Palette,
    font: &FontId,
    bold_font: &FontId,
) {
    while !slice.is_empty() {
        let next_marker = slice.find(['*', '_', '~']);
        match next_marker {
            None => {
                crate::emoji::append_job_with_emoji(
                    job,
                    placements,
                    slice,
                    egui::TextFormat::simple(font.clone(), palette.text),
                );
                break;
            }
            Some(idx) => {
                if idx > 0 {
                    crate::emoji::append_job_with_emoji(
                        job,
                        placements,
                        &slice[..idx],
                        egui::TextFormat::simple(font.clone(), palette.text),
                    );
                }
                let marker = slice.as_bytes()[idx] as char;
                let after = &slice[idx + 1..];
                if let Some(close) = after.find(marker) {
                    if close > 0 {
                        let inner = &after[..close];
                        let fmt = match marker {
                            '*' => egui::TextFormat {
                                font_id: bold_font.clone(),
                                color: Color32::WHITE,
                                ..Default::default()
                            },
                            '_' => {
                                let mut f = egui::TextFormat::simple(font.clone(), palette.text);
                                f.italics = true;
                                f
                            }
                            _ => {
                                let mut f =
                                    egui::TextFormat::simple(font.clone(), palette.secondary);
                                f.strikethrough = Stroke::new(1.0, palette.secondary);
                                f
                            }
                        };
                        crate::emoji::append_job_with_emoji(job, placements, inner, fmt);
                        slice = &after[close + 1..];
                        continue;
                    }
                }
                job.append(
                    &slice[idx..idx + 1],
                    0.0,
                    egui::TextFormat::simple(font.clone(), palette.text),
                );
                slice = after;
            }
        }
    }
}

/// Renders the inline Obsidian Live WhatsApp Linking screen directly inside the main pane
/// whenever the active account has no conversations selected yet.
fn show_no_accounts_pane(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let mut open_new = false;
    egui::CentralPanel::no_frame()
        .frame(Frame::new().fill(palette.chat).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let canvas = ui.max_rect();
            paint_doodle_wallpaper(ui.painter(), canvas, palette.doodle);
            let card_rect = egui::Rect::from_center_size(canvas.center(), vec2(380.0, 220.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(card_rect), |ui| {
                Frame::new()
                    .fill(palette.panel)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(24))
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.spacing_mut().item_spacing.y = 10.0;
                            ui.label(
                                RichText::new("No Accounts Configured")
                                    .size(18.0)
                                    .strong()
                                    .color(palette.text),
                            );
                            ui.label(
                                RichText::new(
                                    "Add a WhatsApp profile to link your phone via QR code or pairing code.",
                                )
                                .size(12.5)
                                .color(palette.secondary),
                            );
                            ui.add_space(6.0);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("+ Add WhatsApp Account")
                                            .size(13.5)
                                            .strong()
                                            .color(palette.on_accent),
                                    )
                                    .min_size(vec2(210.0, 36.0))
                                    .fill(palette.accent)
                                    .corner_radius(CornerRadius::same(10)),
                                )
                                .clicked()
                            {
                                open_new = true;
                            }
                        });
                    });
            });
        });
    if open_new {
        app.open_new_account_modal();
    }
}

fn show_contact_info_panel(
    app: &mut ObsidianApp,
    ui: &mut Ui,
    palette: &Palette,
    chat: &crate::model::Chat,
    avatar_tex: Option<&egui::TextureHandle>,
) {
    let mut refresh = false;
    let mut sync_history = false;
    let mut close_panel = false;
    let mut toggle_mute = false;
    let mut toggle_pin = false;
    let mut toggle_fav = false;

    Frame::new()
        .inner_margin(Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if chat.is_group {
                        "Group Info"
                    } else {
                        "Contact Info"
                    })
                    .size(15.0)
                    .strong()
                    .color(palette.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(ui, palette, Icon::Close, 26.0, false, "Close info").clicked() {
                        close_panel = true;
                    }
                    if icon_button(ui, palette, Icon::Refresh, 26.0, false, "Refresh contact info")
                        .clicked()
                    {
                        refresh = true;
                    }
                });
            });

            ui.add_space(12.0);
            ScrollArea::vertical()
                .id_salt(("contact-info-scroll", chat.id))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        let (av_r, _) = ui.allocate_exact_size(vec2(82.0, 82.0), Sense::hover());
                        if let Some(tex) = avatar_tex {
                            ui.painter().image(
                                tex.id(),
                                av_r,
                                egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        } else {
                            paint_avatar(
                                ui.painter(),
                                av_r.center(),
                                40.0,
                                chat.avatar_seed,
                                &chat.initials,
                                false,
                            );
                        }
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(&chat.name)
                                .size(16.5)
                                .strong()
                                .color(palette.text),
                        );
                        if !chat.is_group && !chat.phone.is_empty() {
                            ui.label(
                                RichText::new(&chat.phone)
                                    .size(12.5)
                                    .color(palette.secondary),
                            );
                        }
                        if chat.is_business {
                            Frame::new()
                                .fill(palette.accent_dim)
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::symmetric(8, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("Business Account")
                                            .size(10.5)
                                            .color(palette.accent),
                                    );
                                });
                        }
                        if let Some(pres) = &chat.presence_text {
                            ui.label(
                                RichText::new(pres)
                                    .size(11.5)
                                    .color(if pres == "online" {
                                        palette.accent
                                    } else {
                                        palette.dim
                                    }),
                            );
                        }
                    });

                    ui.add_space(14.0);

                    if !chat.is_group {
                        Frame::new()
                            .fill(palette.surface)
                            .stroke(Stroke::new(1.0, palette.outline))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::same(12))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new("About").size(11.0).color(palette.dim));
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(
                                        chat.about
                                            .as_deref()
                                            .unwrap_or("No about status available"),
                                    )
                                    .size(12.5)
                                    .color(palette.text),
                                );
                            });
                    } else {
                        Frame::new()
                            .fill(palette.surface)
                            .stroke(Stroke::new(1.0, palette.outline))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::same(12))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                let resolved_members = app.resolve_group_participants(chat);
                                let title = match chat.participant_count {
                                    Some(n) => format!("Participants ({n})"),
                                    None if !resolved_members.is_empty() => {
                                        format!("Participants ({})", resolved_members.len())
                                    }
                                    None => "Participants".to_owned(),
                                };
                                ui.label(RichText::new(title).size(11.5).strong().color(palette.accent));
                                ui.add_space(6.0);
                                if resolved_members.is_empty() {
                                    ui.label(
                                        RichText::new("Click Refresh above to load member list")
                                            .size(11.5)
                                            .color(palette.dim),
                                    );
                                } else {
                                    for (member_name, phone_sub, is_admin) in resolved_members {
                                        ui.horizontal(|ui| {
                                            ui.vertical(|ui| {
                                                ui.spacing_mut().item_spacing.y = 0.0;
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(&member_name)
                                                            .size(12.2)
                                                            .strong()
                                                            .color(palette.text),
                                                    );
                                                    if is_admin {
                                                        Frame::new()
                                                            .fill(palette.accent_dim)
                                                            .corner_radius(CornerRadius::same(4))
                                                            .inner_margin(Margin::symmetric(5, 1))
                                                            .show(ui, |ui| {
                                                                ui.label(
                                                                    RichText::new("Admin")
                                                                        .size(9.5)
                                                                        .strong()
                                                                        .color(palette.accent),
                                                                );
                                                            });
                                                    }
                                                });
                                                if let Some(ph) = phone_sub {
                                                    ui.label(
                                                        RichText::new(ph)
                                                            .size(10.5)
                                                            .color(palette.dim),
                                                    );
                                                }
                                            });
                                        });
                                        ui.add_space(4.0);
                                    }
                                }
                            });
                    }

                    ui.add_space(10.0);
                    Frame::new()
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.outline))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 6.0;
                            if chat.is_group
                                && ui.button("Sync older messages & names").clicked()
                            {
                                sync_history = true;
                            }
                            if ui
                                .button(if chat.pinned {
                                    "Unpin conversation"
                                } else {
                                    "Pin conversation"
                                })
                                .clicked()
                            {
                                toggle_pin = true;
                            }
                            if ui
                                .button(if chat.muted {
                                    "Unmute notifications"
                                } else {
                                    "Mute notifications"
                                })
                                .clicked()
                            {
                                toggle_mute = true;
                            }
                            if ui
                                .button(if chat.favorite {
                                    "Remove from favorites"
                                } else {
                                    "Add to favorites"
                                })
                                .clicked()
                            {
                                toggle_fav = true;
                            }
                        });
                });
        });

    if close_panel {
        app.contact_info_open = false;
    }
    if refresh {
        app.fetch_active_contact_details();
    }
    if sync_history {
        app.fetch_active_contact_details();
        app.request_group_history_repair(app.active_account_id, chat.id, true);
        app.push_toast(
            "Syncing Group History",
            "Requesting older messages and sender names from your phone…",
            "Sync",
        );
    }
    if toggle_pin || toggle_mute || toggle_fav {
        let cid = chat.id;
        if let Some(c) = app
            .active_account_mut()
            .and_then(|a| a.chats.iter_mut().find(|c| c.id == cid))
        {
            if toggle_pin {
                c.pinned = !c.pinned;
            }
            if toggle_mute {
                c.muted = !c.muted;
            }
            if toggle_fav {
                c.favorite = !c.favorite;
            }
            app.dirty = true;
        }
    }
}
