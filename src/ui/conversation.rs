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
        show_inline_link_or_empty(app, ui, palette);
        return;
    }
    let Some(chat_id) = acc.active_chat_id else {
        show_inline_link_or_empty(app, ui, palette);
        return;
    };

    let Some(chat) = acc.chats.iter().find(|c| c.id == chat_id).cloned() else {
        return;
    };

    let header_avatar_tex = chat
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
                if drawer_w >= 160.0 {
                    show_contact_info_panel(app, ui, palette, &chat, header_avatar_tex.as_ref());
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
                        chat.avatar_seed,
                        &chat.initials,
                        false,
                    );
                }
                ui.add_space(6.0);

                let name_resp = ui
                    .vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            RichText::new(&chat.name)
                                .size(14.5)
                                .strong()
                                .color(palette.text),
                        );
                        let status_line = chat
                            .typing_text
                            .as_deref()
                            .or(chat.presence_text.as_deref())
                            .or(chat.about.as_deref())
                            .unwrap_or(&chat.subtitle);
                        let sub_col = if chat.typing_text.is_some()
                            || chat.presence_text.as_deref() == Some("online")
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
                        if ui
                            .button(if chat.pinned {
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
                            .button(if chat.muted {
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
                            .button(if chat.favorite {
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
                                &format!("{}_export.txt", chat.name.replace(' ', "_")),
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
                        app.push_toast("Voice Call", format!("Calling {}…", chat.name), "Calls");
                    }

                    if icon_button(ui, palette, Icon::VideoCall, 28.0, false, "Start video call")
                        .clicked()
                    {
                        app.push_toast("Video Call", format!("Starting video with {}…", chat.name), "Calls");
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
                                ui.label(
                                    RichText::new(&reply.preview)
                                        .size(11.5)
                                        .color(palette.secondary),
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
                                    if icon_button(ui, palette, Icon::Close, 22.0, false, "Cancel")
                                        .clicked()
                                    {
                                        app.editing_message_id = None;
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
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for emoji in ["👍", "❤️", "😂", "🔥", "✨", "🎉", "🙏", "😎", "🚀", "💡", "✅", "⚡"] {
                                if ui
                                    .add(
                                        egui::Button::new(RichText::new(emoji).size(15.0))
                                            .fill(Color32::TRANSPARENT)
                                            .stroke(Stroke::NONE),
                                    )
                                    .clicked()
                                {
                                    if let Some(c) = app
                                        .active_account_mut()
                                        .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                                    {
                                        c.draft.push_str(emoji);
                                    }
                                    app.emoji_picker_open = false;
                                }
                            }
                        });
                    });
                ui.add_space(5.0);
            }

            if app.attach_menu_open {
                Frame::new()
                    .fill(palette.overlay)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(11))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Media & document upload coming next — text messaging is live.")
                                    .size(12.0)
                                    .color(palette.secondary),
                            );
                            if icon_button(ui, palette, Icon::Close, 20.0, false, "Close").clicked() {
                                app.attach_menu_open = false;
                            }
                        });
                    });
                ui.add_space(5.0);
            }

            let current_draft = app
                .active_account()
                .and_then(|a| a.chats.iter().find(|c| c.id == chat_id))
                .map(|c| c.draft.clone())
                .unwrap_or_default();
            let flagged = app.misspelled_words(&current_draft);
            if !flagged.is_empty() {
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.warning))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(10, 4))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new("Spellcheck:")
                                    .size(11.0)
                                    .strong()
                                    .color(palette.warning),
                            );
                            for word in flagged {
                                ui.label(
                                    RichText::new(&word)
                                        .size(11.0)
                                        .underline()
                                        .color(palette.text),
                                );
                                if ui.small_button(format!("+ Add \"{word}\"")).clicked() {
                                    app.settings.custom_dictionary.push(word.clone());
                                    app.log("INFO", format!("Added '{word}' to custom dictionary."));
                                    app.dirty = true;
                                }
                            }
                        });
                    });
                ui.add_space(5.0);
            }

            let mut send_now = false;
            let draft_non_empty = !current_draft.trim().is_empty();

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
                app.send_draft();
            }
        });

    // Central Chat Canvas with Denser ZapFast Doodle Wallpaper, Date Pills & Snug Inline-Time Bubbles
    egui::CentralPanel::no_frame()
        .frame(Frame::new().fill(palette.chat).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let canvas_rect = ui.max_rect();
            paint_doodle_wallpaper(ui.painter(), canvas_rect, palette.doodle);

            let search_q = app.conv_search_query.trim().to_lowercase();
            let mut action_download: Option<(String, u64)> = None;
            let mut action_reply: Option<QuotedReply> = None;
            let mut action_react: Option<(u64, String)> = None;
            let mut action_star: Option<u64> = None;
            let mut action_delete: Option<u64> = None;
            let mut action_edit: Option<(u64, String)> = None;
            let mut action_toggle_voice: Option<u64> = None;
            let mut action_cycle_speed = false;

            let playing_id = app.playing_voice_id;
            let voice_progress = app.voice_progress;
            let voice_speed = app.voice_speed;
            let bubble_style = app.settings.bubble_style;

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

                            for msg in &chat.messages {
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
                                    chat.is_group,
                                    max_bubble_w,
                                    bubble_style,
                                    playing_id,
                                    voice_progress,
                                    voice_speed,
                                    &mut action_download,
                                    &mut action_reply,
                                    &mut action_react,
                                    &mut action_star,
                                    &mut action_delete,
                                    &mut action_edit,
                                    &mut action_toggle_voice,
                                    &mut action_cycle_speed,
                                );
                                prev_outgoing = Some(msg.outgoing);
                            }
                        });
                });

            if let Some((fname, bytes)) = action_download {
                app.record_download(&fname, bytes);
            }
            if let Some(rep) = action_reply {
                app.replying_to = Some(rep);
            }
            if let Some((mid, emoji)) = action_react {
                if let Some(m) = app
                    .active_account_mut()
                    .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                    .and_then(|c| c.messages.iter_mut().find(|m| m.id == mid))
                {
                    if let Some(pos) = m.reactions.iter().position(|r| r == &emoji) {
                        m.reactions.remove(pos);
                    } else {
                        m.reactions.push(emoji);
                    }
                    app.dirty = true;
                }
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
            if let Some(mid) = action_delete {
                if let Some(c) = app
                    .active_account_mut()
                    .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                {
                    c.messages.retain(|m| m.id != mid);
                    app.dirty = true;
                }
            }
            if let Some((mid, body)) = action_edit {
                app.editing_message_id = Some(mid);
                if let Some(c) = app
                    .active_account_mut()
                    .and_then(|a| a.chats.iter_mut().find(|c| c.id == chat_id))
                {
                    c.draft = body;
                }
            }
            if let Some(vid) = action_toggle_voice {
                if app.playing_voice_id == Some(vid) {
                    app.playing_voice_id = None;
                } else {
                    app.playing_voice_id = Some(vid);
                    app.voice_progress = 0.0;
                }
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
        });
}

#[allow(clippy::too_many_arguments)]
fn render_message_row(
    ui: &mut Ui,
    palette: &Palette,
    msg: &Message,
    is_group: bool,
    max_w: f32,
    bubble_style: BubbleStyle,
    playing_id: Option<u64>,
    voice_progress: f32,
    voice_speed: f32,
    action_download: &mut Option<(String, u64)>,
    action_reply: &mut Option<QuotedReply>,
    action_react: &mut Option<(u64, String)>,
    action_star: &mut Option<u64>,
    action_delete: &mut Option<u64>,
    action_edit: &mut Option<(u64, String)>,
    action_toggle_voice: &mut Option<u64>,
    action_cycle_speed: &mut bool,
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
        && msg.link_preview.is_none()
        && msg.media_caption.is_none()
        && !(is_group && !msg.outgoing);

    ui.with_layout(egui::Layout::top_down(outer_align), |ui| {
        // Optional Media Card directly above caption (picture-2.png top-left dark rounded photo tile)
        if let Some(_cap) = &msg.media_caption {
            Frame::new()
                .fill(Color32::from_rgb(0x18, 0x24, 0x2b))
                .stroke(Stroke::new(1.0, palette.bubble_in_border))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::same(4))
                .show(ui, |ui| {
                    let (mr, _) = ui.allocate_exact_size(vec2(236.0, 96.0), Sense::hover());
                    ui.painter()
                        .rect_filled(mr, CornerRadius::same(6), Color32::from_rgb(0x1c, 0x2a, 0x33));
                    // Subtle geometric placeholder hills/sun inside photo card
                    ui.painter().circle_filled(
                        pos2(mr.left() + 44.0, mr.top() + 30.0),
                        10.0,
                        Color32::from_rgb(0x28, 0x3d, 0x4a),
                    );
                    let hill = vec![
                        pos2(mr.left() + 8.0, mr.bottom() - 6.0),
                        pos2(mr.left() + 74.0, mr.top() + 44.0),
                        pos2(mr.left() + 148.0, mr.bottom() - 6.0),
                    ];
                    ui.painter().add(egui::Shape::convex_polygon(
                        hill,
                        Color32::from_rgb(0x14, 0x1f, 0x26),
                        Stroke::NONE,
                    ));
                    // Bottom-right time pill overlay
                    let pill_r = egui::Rect::from_min_size(
                        pos2(mr.right() - 42.0, mr.bottom() - 20.0),
                        vec2(38.0, 16.0),
                    );
                    ui.painter().rect_filled(
                        pill_r,
                        CornerRadius::same(7),
                        Color32::from_rgba_unmultiplied(0, 0, 0, 130),
                    );
                    ui.painter().text(
                        pill_r.center(),
                        egui::Align2::CENTER_CENTER,
                        &msg.timestamp,
                        FontId::proportional(9.5),
                        palette.text,
                    );
                });
            ui.add_space(3.0);
        }

        // Compute tight content-hugging width so outgoing & incoming bubbles never stretch past their text
        let snug_w = if is_simple_text && !msg.body.contains('\n') {
            let text_g = ui.painter().layout_no_wrap(
                msg.body.clone(),
                FontId::proportional(13.2),
                palette.text,
            );
            let meta_w = 34.0
                + if msg.edited { 34.0 } else { 0.0 }
                + if msg.outgoing { 18.0 } else { 0.0 };
            (text_g.size().x + meta_w + 18.0).min(max_w)
        } else if msg.reply_to.is_some()
            && msg.attachment.is_none()
            && msg.voice_note.is_none()
            && msg.link_preview.is_none()
        {
            let text_g = ui.painter().layout_no_wrap(
                msg.body.clone(),
                FontId::proportional(13.2),
                palette.text,
            );
            (text_g.size().x + 90.0).clamp(210.0, max_w)
        } else {
            max_w
        };

        let frame_resp = Frame::new()
            .fill(fill)
            .stroke(Stroke::new(1.0, border))
            .corner_radius(radius)
            .inner_margin(Margin::symmetric(10, 5))
            .show(ui, |ui| {
                ui.set_max_width(snug_w);
                if is_simple_text && !msg.body.contains('\n') && snug_w < max_w - 4.0 {
                    // ZapFast signature single-line snug bubble with inline timestamp & ticks (left-to-right!)
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::BOTTOM), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        render_formatted_body(ui, palette, &msg.body);
                        render_inline_meta(ui, palette, msg);
                    });
                } else {
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 5.0;

                        if is_group && !msg.outgoing {
                            ui.label(
                                RichText::new(&msg.sender)
                                    .size(11.5)
                                    .strong()
                                    .color(palette.accent),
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
                                            ui.label(
                                                RichText::new(&reply.preview)
                                                    .size(11.5)
                                                    .color(palette.secondary),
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
                                                    *action_download =
                                                        Some((att.filename.clone(), att.size_bytes));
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

                        // Link Preview Card
                        if let Some(lp) = &msg.link_preview {
                            let card_bg = Color32::from_rgba_unmultiplied(0, 0, 0, 52);
                            Frame::new()
                                .fill(card_bg)
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::same(8))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let (thumb_r, _) =
                                            ui.allocate_exact_size(vec2(46.0, 46.0), Sense::hover());
                                        let accent_c = Color32::from_rgb(
                                            lp.accent_rgb[0],
                                            lp.accent_rgb[1],
                                            lp.accent_rgb[2],
                                        );
                                        ui.painter().rect_filled(
                                            thumb_r,
                                            CornerRadius::same(6),
                                            Color32::from_rgb(0x0c, 0x26, 0x20),
                                        );
                                        ui.painter().circle_filled(thumb_r.center(), 13.0, accent_c);
                                        paint_icon(
                                            ui.painter(),
                                            thumb_r.shrink(14.0),
                                            Icon::Globe,
                                            palette.on_accent,
                                        );
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            ui.label(
                                                RichText::new(&lp.title)
                                                    .size(12.5)
                                                    .strong()
                                                    .color(palette.text),
                                            );
                                            ui.label(
                                                RichText::new(&lp.description)
                                                    .size(11.0)
                                                    .color(palette.secondary),
                                            );
                                            ui.label(
                                                RichText::new(&lp.domain)
                                                    .size(10.5)
                                                    .color(palette.dim),
                                            );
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
                                    render_inline_meta(ui, palette, msg);
                                });
                            } else {
                                render_formatted_body(ui, palette, &msg.body);
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        render_inline_meta(ui, palette, msg);
                                    },
                                );
                            }
                        } else {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    render_inline_meta(ui, palette, msg);
                                },
                            );
                        }
                    });
                }
            });

        // Message Context Menu
        frame_resp.response.context_menu(|ui| {
            ui.horizontal(|ui| {
                for em in ["👍 1", "❤️ 1", "😂 1", "🔥 1", "✨ 1"] {
                    if ui.button(em).clicked() {
                        *action_react = Some((msg.id, em.to_owned()));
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
                });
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
            if msg.outgoing && !msg.body.is_empty() && ui.button("Edit message").clicked() {
                *action_edit = Some((msg.id, msg.body.clone()));
                ui.close();
            }
            if ui.button("Delete message").clicked() {
                *action_delete = Some(msg.id);
                ui.close();
            }
        });

        // Compact Floating Reaction Pill tucked right below the bubble's corner (picture-2.png)
        if !msg.reactions.is_empty() {
            let row_w = ui.available_width();
            let (row_r, _) = ui.allocate_exact_size(vec2(row_w, 20.0), Sense::hover());
            let mut cursor_x = if msg.outgoing {
                row_r.right() - 4.0
            } else {
                row_r.left() + 4.0
            };
            for react in &msg.reactions {
                let count_str: String = react.chars().filter(|c| c.is_ascii_digit()).collect();
                let label = if count_str.is_empty() {
                    "1".to_owned()
                } else {
                    count_str
                };
                let g = ui.painter().layout_no_wrap(
                    label,
                    FontId::proportional(10.5),
                    palette.secondary,
                );
                let pill_w = 12.0 + 4.0 + g.size().x + 12.0;
                let pill_r = if msg.outgoing {
                    let r = egui::Rect::from_min_size(
                        pos2(cursor_x - pill_w, row_r.top()),
                        vec2(pill_w, 19.0),
                    );
                    cursor_x -= pill_w + 4.0;
                    r
                } else {
                    let r = egui::Rect::from_min_size(
                        pos2(cursor_x, row_r.top()),
                        vec2(pill_w, 19.0),
                    );
                    cursor_x += pill_w + 4.0;
                    r
                };
                let resp = ui.interact(pill_r, ui.scope_id().with(("react", msg.id, react)), Sense::click());
                ui.painter()
                    .rect_filled(pill_r, CornerRadius::same(10), palette.surface);
                ui.painter().rect_stroke(
                    pill_r,
                    CornerRadius::same(10),
                    Stroke::new(1.0, palette.outline_strong),
                    egui::StrokeKind::Inside,
                );
                let ic_r = egui::Rect::from_min_size(
                    pos2(pill_r.left() + 5.0, pill_r.center().y - 6.0),
                    vec2(12.0, 12.0),
                );
                paint_reaction_mark(ui.painter(), ic_r, react, palette);
                ui.painter().galley(
                    pos2(ic_r.right() + 4.0, pill_r.center().y - g.size().y * 0.5),
                    g,
                    palette.secondary,
                );
                if resp.clicked() {
                    *action_react = Some((msg.id, react.clone()));
                }
            }
        }
    });
}

fn paint_reaction_mark(painter: &egui::Painter, rect: egui::Rect, react: &str, palette: &Palette) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.42;
    if react.contains('❤') {
        painter.circle_filled(c + vec2(-r * 0.42, -r * 0.2), r * 0.52, palette.danger);
        painter.circle_filled(c + vec2(r * 0.42, -r * 0.2), r * 0.52, palette.danger);
        let tri = vec![
            c + vec2(-r * 0.9, -r * 0.05),
            c + vec2(r * 0.9, -r * 0.05),
            c + vec2(0.0, r * 0.95),
        ];
        painter.add(egui::Shape::convex_polygon(tri, palette.danger, Stroke::NONE));
    } else {
        // Crisp warm gold thumbs-up / like emblem
        let gold = Color32::from_rgb(0xf5, 0xc2, 0x42);
        painter.rect_filled(
            egui::Rect::from_center_size(c + vec2(r * 0.18, r * 0.2), vec2(r * 1.15, r * 0.95)),
            CornerRadius::same(2),
            gold,
        );
        painter.rect_filled(
            egui::Rect::from_center_size(c + vec2(-r * 0.62, r * 0.24), vec2(r * 0.36, r * 0.9)),
            CornerRadius::same(1),
            Color32::from_rgb(0x4b, 0x9c, 0xd3),
        );
        let thumb = vec![
            c + vec2(-r * 0.2, -r * 0.25),
            c + vec2(r * 0.15, -r * 0.95),
            c + vec2(r * 0.45, -r * 0.25),
        ];
        painter.add(egui::Shape::convex_polygon(thumb, gold, Stroke::NONE));
    }
}

fn render_inline_meta(ui: &mut Ui, palette: &Palette, msg: &Message) {
    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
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
            let (tick_r, _) = ui.allocate_exact_size(vec2(13.0, 11.0), Sense::hover());
            let (ic, col) = match msg.status {
                DeliveryStatus::Sent => (Icon::CheckSingle, palette.dim),
                DeliveryStatus::Delivered => (Icon::CheckDouble, palette.secondary),
                DeliveryStatus::Read => (Icon::CheckDouble, palette.read),
            };
            paint_icon(ui.painter(), tick_r, ic, col);
        }
    });
}

fn render_formatted_body(ui: &mut Ui, palette: &Palette, text: &str) {
    let mut job = egui::text::LayoutJob::default();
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
                    append_styled_spans(&mut job, &rest[..http_idx], palette, &font, &bold_font);
                }
                let after = &rest[http_idx..];
                let end = after.find(char::is_whitespace).unwrap_or(after.len());
                let mut fmt = egui::TextFormat::simple(font.clone(), palette.link);
                fmt.underline = Stroke::new(1.0, palette.link);
                job.append(&after[..end], 0.0, fmt);
                rest = &after[end..];
            } else {
                append_styled_spans(&mut job, rest, palette, &font, &bold_font);
                break;
            }
        }
    }
    ui.label(job);
}

fn append_styled_spans(
    job: &mut egui::text::LayoutJob,
    mut slice: &str,
    palette: &Palette,
    font: &FontId,
    bold_font: &FontId,
) {
    while !slice.is_empty() {
        let next_marker = slice.find(['*', '_', '~']);
        match next_marker {
            None => {
                job.append(slice, 0.0, egui::TextFormat::simple(font.clone(), palette.text));
                break;
            }
            Some(idx) => {
                if idx > 0 {
                    job.append(
                        &slice[..idx],
                        0.0,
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
                        job.append(inner, 0.0, fmt);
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
fn show_inline_link_or_empty(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let active_id = app.active_account_id;
    let (acc_name, acc_color) = app
        .active_account()
        .map(|a| (a.name.clone(), a.color()))
        .unwrap_or_else(|| ("Personal".to_owned(), palette.accent));
    let status = app.link_status(active_id);
    let sync_pct = app.sync_progress.get(&active_id).copied();

    let mut trigger_connect = false;
    let mut trigger_pair_phone: Option<String> = None;
    let mut copied_code: Option<String> = None;
    let mut open_wa_app = false;
    let is_mobile = cfg!(target_os = "android") || ui.ctx().content_rect().width() < 680.0;

    egui::CentralPanel::no_frame()
        .frame(Frame::new().fill(palette.chat).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let canvas = ui.max_rect();
            paint_doodle_wallpaper(ui.painter(), canvas, palette.doodle);

            let card_w = 430.0_f32.min((canvas.width() - 40.0).max(280.0));
            let card_h = 440.0_f32.min((canvas.height() - 40.0).max(320.0));
            let card_rect = egui::Rect::from_center_size(canvas.center(), vec2(card_w, card_h));

            ui.scope_builder(egui::UiBuilder::new().max_rect(card_rect), |ui| {
                Frame::new()
                    .fill(palette.panel)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(24))
                    .show(ui, |ui| {
                        ui.set_width((card_w - 48.0).max(200.0));
                        ui.vertical_centered(|ui| {
                            ui.spacing_mut().item_spacing.y = 10.0;

                            // Account orb header
                            let (orb_r, _) =
                                ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
                            crate::theme::paint_zap_account_badge(
                                ui.painter(),
                                orb_r.center(),
                                20.0,
                                acc_color,
                                true,
                            );

                            ui.label(
                                RichText::new(format!("Link WhatsApp · {acc_name}"))
                                    .size(18.0)
                                    .strong()
                                    .color(palette.text),
                            );

                            match &status {
                                crate::live::LiveLinkStatus::Connecting => {
                                    ui.add_space(28.0);
                                    ui.spinner();
                                    ui.label(
                                        RichText::new("Connecting to WhatsApp…")
                                            .size(14.0)
                                            .color(palette.text),
                                    );
                                    ui.label(
                                        RichText::new(
                                            "Requesting a live QR code for this isolated profile.",
                                        )
                                        .size(12.0)
                                        .color(palette.secondary),
                                    );
                                }
                                crate::live::LiveLinkStatus::QrCode(payload) => {
                                    if !app.pair_use_phone_mode {
                                        crate::ui::modals::render_qr_card(ui, payload);
                                        ui.label(
                                            RichText::new(
                                                "Open WhatsApp on your phone > Linked devices > Link a device",
                                            )
                                            .size(12.0)
                                            .color(palette.secondary),
                                        );
                                        if ui
                                            .button(
                                                RichText::new("Link with phone number instead")
                                                    .size(12.0)
                                                    .color(palette.accent),
                                            )
                                            .clicked()
                                        {
                                            app.pair_use_phone_mode = true;
                                        }
                                    } else {
                                        ui.add_space(16.0);
                                        ui.label(
                                            RichText::new(
                                                "Enter your phone number with country code (e.g. +90 555 123 4567):",
                                            )
                                            .size(12.0)
                                            .color(palette.secondary),
                                        );
                                        ui.add(
                                            TextEdit::singleline(&mut app.pair_phone_input)
                                                .desired_width(240.0)
                                                .hint_text("+1 555 123 4567"),
                                        );
                                        ui.horizontal(|ui| {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Get 8-Character Code")
                                                            .strong()
                                                            .color(palette.on_accent),
                                                    )
                                                    .fill(palette.accent)
                                                    .corner_radius(CornerRadius::same(8)),
                                                )
                                                .clicked()
                                            {
                                                trigger_pair_phone =
                                                    Some(app.pair_phone_input.clone());
                                            }
                                            if ui.button("Back to QR").clicked() {
                                                app.pair_use_phone_mode = false;
                                            }
                                        });
                                    }
                                }
                                crate::live::LiveLinkStatus::PairCode { code, phone } => {
                                    ui.add_space(12.0);
                                    let formatted = if code.len() == 8 && !code.contains('-') {
                                        format!("{}-{}", &code[..4], &code[4..])
                                    } else {
                                        code.clone()
                                    };
                                    if !phone.is_empty() {
                                        ui.label(
                                            RichText::new(format!("1-Device Pairing Code for +{phone}"))
                                                .size(12.5)
                                                .color(palette.secondary),
                                        );
                                    }
                                    Frame::new()
                                        .fill(palette.surface)
                                        .stroke(Stroke::new(1.6, palette.accent))
                                        .corner_radius(CornerRadius::same(12))
                                        .inner_margin(Margin::symmetric(22, 12))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(&formatted)
                                                    .size(28.0)
                                                    .monospace()
                                                    .strong()
                                                    .color(palette.accent),
                                            );
                                        });
                                    ui.horizontal_wrapped(|ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Copy Code")
                                                        .size(13.0)
                                                        .strong()
                                                        .color(palette.on_accent),
                                                )
                                                .min_size(vec2(120.0, 34.0))
                                                .fill(palette.accent)
                                                .corner_radius(CornerRadius::same(9)),
                                            )
                                            .clicked()
                                        {
                                            ui.ctx().copy_text(code.clone());
                                            copied_code = Some(formatted.clone());
                                        }
                                        if is_mobile {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Copy & Open WhatsApp")
                                                            .size(12.5)
                                                            .color(palette.text),
                                                    )
                                                    .min_size(vec2(160.0, 34.0))
                                                    .fill(palette.surface)
                                                    .stroke(Stroke::new(1.0, palette.accent))
                                                    .corner_radius(CornerRadius::same(9)),
                                                )
                                                .clicked()
                                            {
                                                ui.ctx().copy_text(code.clone());
                                                copied_code = Some(formatted.clone());
                                                open_wa_app = true;
                                            }
                                        }
                                    });
                                    ui.label(
                                        RichText::new(
                                            "Open WhatsApp on this phone > Settings > Linked devices > Link a device > Link with phone number instead > Paste code.",
                                        )
                                        .size(11.6)
                                        .color(palette.secondary),
                                    );
                                    if !cfg!(target_os = "android") && ui.button("Use QR code instead").clicked() {
                                        app.pair_use_phone_mode = false;
                                        trigger_connect = true;
                                    }
                                }
                                crate::live::LiveLinkStatus::Connected { .. } => {
                                    ui.add_space(24.0);
                                    if let Some(pct) = sync_pct {
                                        ui.spinner();
                                        ui.label(
                                            RichText::new(format!(
                                                "Connected! Syncing chat history… {pct}%"
                                            ))
                                            .size(14.0)
                                            .color(palette.accent),
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new("Connected Live to WhatsApp")
                                                .size(15.0)
                                                .strong()
                                                .color(palette.accent),
                                        );
                                        ui.label(
                                            RichText::new(
                                                "Select a conversation on the left or press Ctrl+M to message a phone number.",
                                            )
                                            .size(12.5)
                                            .color(palette.secondary),
                                        );
                                    }
                                }
                                crate::live::LiveLinkStatus::Disconnected(reason) => {
                                    ui.add_space(20.0);
                                    ui.spinner();
                                    ui.label(
                                        RichText::new("Reconnecting to WhatsApp…")
                                            .size(14.0)
                                            .color(palette.warning),
                                    );
                                    ui.label(
                                        RichText::new(reason)
                                            .size(11.5)
                                            .color(palette.secondary),
                                    );
                                    if ui.button("Reconnect Now").clicked() {
                                        trigger_connect = true;
                                    }
                                }
                                crate::live::LiveLinkStatus::Error(err) => {
                                    ui.add_space(18.0);
                                    ui.label(
                                        RichText::new("Connection failed")
                                            .size(14.5)
                                            .strong()
                                            .color(palette.danger),
                                    );
                                    ui.label(
                                        RichText::new(err)
                                            .size(12.0)
                                            .color(palette.secondary),
                                    );
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Try Again")
                                                    .strong()
                                                    .color(palette.on_accent),
                                            )
                                            .fill(palette.accent)
                                            .corner_radius(CornerRadius::same(8)),
                                        )
                                        .clicked()
                                    {
                                        trigger_connect = true;
                                    }
                                }
                                crate::live::LiveLinkStatus::Offline
                                | crate::live::LiveLinkStatus::LoggedOut => {
                                    let was_logged_out = matches!(
                                        status,
                                        crate::live::LiveLinkStatus::LoggedOut
                                    );
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new(if was_logged_out {
                                            "Logged out — all local chats, contacts, and session data were cleared."
                                        } else if is_mobile || app.pair_use_phone_mode {
                                            "1-Device Phone Pairing — no camera or second phone needed."
                                        } else {
                                            "Native dark WhatsApp desktop client with isolated multi-account profiles."
                                        })
                                        .size(12.5)
                                        .color(palette.secondary),
                                    );
                                    ui.add_space(6.0);
                                    if is_mobile || app.pair_use_phone_mode {
                                        Frame::new()
                                            .fill(palette.surface)
                                            .stroke(Stroke::new(1.0, palette.outline))
                                            .corner_radius(CornerRadius::same(10))
                                            .inner_margin(Margin::symmetric(14, 12))
                                            .show(ui, |ui| {
                                                ui.with_layout(
                                                    egui::Layout::top_down(egui::Align::Min),
                                                    |ui| {
                                                        ui.spacing_mut().item_spacing.y = 5.0;
                                                        ui.label(
                                                            RichText::new("1. Enter your WhatsApp number with country code below")
                                                                .size(12.0)
                                                                .color(palette.text),
                                                        );
                                                        ui.label(
                                                            RichText::new("2. Tap Get 8-Character Code, then Copy Code")
                                                                .size(12.0)
                                                                .color(palette.text),
                                                        );
                                                        ui.label(
                                                            RichText::new("3. Paste it into WhatsApp > Linked devices > Link with phone number")
                                                                .size(12.0)
                                                                .color(palette.text),
                                                        );
                                                    },
                                                );
                                            });
                                        ui.add_space(8.0);
                                        ui.add(
                                            TextEdit::singleline(&mut app.pair_phone_input)
                                                .desired_width(250.0)
                                                .hint_text("+90 555 123 4567"),
                                        );
                                        ui.add_space(6.0);
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Get 8-Character Pairing Code")
                                                        .size(13.5)
                                                        .strong()
                                                        .color(palette.on_accent),
                                                )
                                                .min_size(vec2(236.0, 36.0))
                                                .fill(palette.accent)
                                                .corner_radius(CornerRadius::same(10)),
                                            )
                                            .clicked()
                                        {
                                            app.pair_use_phone_mode = true;
                                            trigger_pair_phone = Some(app.pair_phone_input.clone());
                                        }
                                        if ui
                                            .button(
                                                RichText::new("Use QR code instead (second device)")
                                                    .size(11.8)
                                                    .color(palette.secondary),
                                            )
                                            .clicked()
                                        {
                                            app.pair_use_phone_mode = false;
                                            trigger_connect = true;
                                        }
                                    } else {
                                        Frame::new()
                                            .fill(palette.surface)
                                            .stroke(Stroke::new(1.0, palette.outline))
                                            .corner_radius(CornerRadius::same(10))
                                            .inner_margin(Margin::symmetric(16, 12))
                                            .show(ui, |ui| {
                                                ui.with_layout(
                                                    egui::Layout::top_down(egui::Align::Min),
                                                    |ui| {
                                                        ui.spacing_mut().item_spacing.y = 6.0;
                                                        ui.label(
                                                            RichText::new("1. Open WhatsApp on your phone")
                                                                .size(12.5)
                                                                .color(palette.text),
                                                        );
                                                        ui.label(
                                                            RichText::new("2. Tap Settings > Linked devices > Link a device")
                                                                .size(12.5)
                                                                .color(palette.text),
                                                        );
                                                        ui.label(
                                                            RichText::new("3. Scan the live QR code or pair by phone number")
                                                                .size(12.5)
                                                                .color(palette.text),
                                                        );
                                                    },
                                                );
                                            });
                                        ui.add_space(12.0);
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Connect & Show QR Code")
                                                        .size(13.5)
                                                        .strong()
                                                        .color(palette.on_accent),
                                                )
                                                .min_size(vec2(220.0, 36.0))
                                                .fill(palette.accent)
                                                .corner_radius(CornerRadius::same(10)),
                                            )
                                            .clicked()
                                        {
                                            trigger_connect = true;
                                        }
                                        if ui
                                            .button(
                                                RichText::new("Pair with phone number instead (no camera)")
                                                    .size(11.8)
                                                    .color(palette.accent),
                                            )
                                            .clicked()
                                        {
                                            app.pair_use_phone_mode = true;
                                        }
                                    }
                                }
                            }
                        });
                    });
            });
        });

    if let Some(code_str) = copied_code {
        app.push_toast(
            "Pairing Code Copied",
            format!("{code_str} copied — paste in WhatsApp > Linked devices."),
            "WhatsApp",
        );
    }
    if open_wa_app {
        app.open_whatsapp_app();
    }
    if trigger_connect {
        app.start_live_connect(active_id, false);
    }
    if let Some(phone) = trigger_pair_phone {
        app.request_pair_code(active_id, phone);
    }
}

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
                                let title = match chat.participant_count {
                                    Some(n) => format!("Participants ({n})"),
                                    None => "Participants".to_owned(),
                                };
                                ui.label(RichText::new(title).size(11.5).strong().color(palette.accent));
                                ui.add_space(4.0);
                                if chat.participants.is_empty() {
                                    ui.label(
                                        RichText::new("Click Refresh above to load member list")
                                            .size(11.5)
                                            .color(palette.dim),
                                    );
                                } else {
                                    for member in chat.participants.iter().take(25) {
                                        ui.label(
                                            RichText::new(member)
                                                .size(12.0)
                                                .color(palette.text),
                                        );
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
