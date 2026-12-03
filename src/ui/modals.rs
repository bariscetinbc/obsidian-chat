use chrono::TimeZone;
use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Margin, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, TextEdit, Ui, Window, pos2, vec2,
};

use crate::app::{ACCOUNT_SWATCHES, ObsidianApp, swatch_index_for_provider};
use crate::model::{AccountProvider, MainView};
use crate::theme::{
    Icon, Palette, click_ripple, icon_button, lerp_color, paint_icon, paint_provider_badge,
    toggle_switch,
};

fn responsive_modal_size(ctx: &egui::Context, max_w: f32, max_h: f32) -> egui::Vec2 {
    let r = ctx.content_rect();
    let (safe_top, safe_bottom) = crate::android_bridge::safe_insets_dp(ctx.pixels_per_point());
    vec2(
        (r.width() - 28.0).clamp(240.0, max_w),
        (r.height() - safe_top - safe_bottom - 56.0).clamp(200.0, max_h),
    )
}

#[allow(clippy::too_many_arguments)]
fn show_sheet_or_window(
    ctx: &egui::Context,
    title: &str,
    max_w: f32,
    max_h: f32,
    corner_r: u8,
    margin: i8,
    fill: Color32,
    palette: &Palette,
    open: &mut bool,
    add_contents: impl FnOnce(&mut Ui),
) {
    let is_mobile = cfg!(target_os = "android") || ctx.content_rect().width() < 680.0;
    if is_mobile {
        let screen = ctx.content_rect();
        let scrim = egui::Area::new(egui::Id::unique(("mobile-modal-scrim", title)))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    r,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 145),
                );
                resp
            })
            .inner;
        if scrim.clicked() {
            *open = false;
        }
        let (safe_top, safe_bottom) = crate::android_bridge::safe_insets_dp(ctx.pixels_per_point());
        let sheet_w = (screen.width() - 16.0).clamp(250.0, max_w.max(440.0));
        let avail_h = (screen.height() - safe_top - safe_bottom - 16.0).max(120.0);
        let sheet_h = avail_h.min((max_h + 72.0).max(340.0));
        let mut close_btn = false;
        Window::new(title)
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .movable(false)
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -(safe_bottom + 8.0)))
            .fixed_size(vec2(sheet_w, sheet_h))
            .frame(
                Frame::new()
                    .fill(fill)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(22))
                    .inner_margin(Margin::symmetric(16, 12)),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    let (hr, _) = ui.allocate_exact_size(vec2(38.0, 6.0), Sense::hover());
                    ui.painter().rect_filled(
                        egui::Rect::from_center_size(hr.center(), vec2(36.0, 4.0)),
                        CornerRadius::same(2),
                        palette.outline_strong,
                    );
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).size(18.0).strong().color(palette.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(ui, palette, Icon::Close, 36.0, false, "Close").clicked() {
                            close_btn = true;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(6.0);
                ScrollArea::vertical()
                    .id_salt(("mobile-modal-scroll", title))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let inner_w = ui.available_width();
                        ui.set_max_width(inner_w);
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        add_contents(ui);
                    });
            });
        if close_btn {
            *open = false;
        }
    } else {
        Window::new(title)
            .open(open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .fixed_size(responsive_modal_size(ctx, max_w, max_h))
            .frame(
                Frame::new()
                    .fill(fill)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(corner_r))
                    .inner_margin(Margin::same(margin)),
            )
            .show(ctx, add_contents);
    }
}

pub fn show_all(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    show_link_device_modal(app, ctx, palette);
    show_phone_dialog(app, ctx, palette);
    show_account_form(app, ctx, palette);
    show_downloads_drawer(app, ctx, palette);
    show_shortcuts_dialog(app, ctx, palette);
    show_floating_monitor(app, ctx, palette);
    show_quick_switcher(app, ctx, palette);
    show_starred_messages_modal(app, ctx, palette);
    show_unified_inbox_modal(app, ctx, palette);
    show_attachment_preview_modal(app, ctx, palette);
    show_image_lightbox(app, ctx, palette);
    show_message_info_modal(app, ctx, palette);
    show_forward_modal(app, ctx, palette);
    show_poll_modal(app, ctx, palette);
    show_location_modal(app, ctx, palette);
    show_new_group_modal(app, ctx, palette);
    show_status_modal(app, ctx, palette);
    show_scheduled_reminders_modal(app, ctx, palette);
    show_encrypted_backup_modal(app, ctx, palette);
    show_incoming_share_modal(app, ctx, palette);
    show_toasts(app, ctx, palette);
    show_lock_screen(app, ctx, palette);
}

/// Live WhatsApp QR code & 8-character phone pairing modal (per isolated account).
fn show_link_device_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    let Some(acc_id) = app.link_modal_account_id else {
        return;
    };
    let acc_name = app
        .accounts
        .iter()
        .find(|a| a.id == acc_id)
        .map(|a| a.name.clone())
        .unwrap_or_else(|| format!("Account #{acc_id}"));
    let status = app.link_status(acc_id);

    let mut open = true;
    let mut trigger_connect = false;
    let mut trigger_pair_phone: Option<String> = None;
    let mut trigger_logout = false;
    let mut trigger_disconnect = false;

    show_sheet_or_window(
        ctx,
        &format!("Link WhatsApp · {acc_name}"),
        430.0,
        440.0,
        16,
        20,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 7.0;
                match &status {
                    crate::live::LiveLinkStatus::Connecting => {
                        ui.add_space(16.0);
                        ui.spinner();
                        ui.label(
                            RichText::new("Connecting to WhatsApp…")
                                .size(15.0)
                                .strong()
                                .color(palette.text),
                        );
                        ui.label(
                            RichText::new("Negotiating encrypted companion session and requesting QR code.")
                                .size(12.0)
                                .color(palette.secondary),
                        );
                    }
                    crate::live::LiveLinkStatus::RequestingPairCode { phone } => {
                        ui.add_space(16.0);
                        ui.spinner();
                        ui.label(
                            RichText::new(format!("Requesting a code for +{phone}…"))
                                .size(15.0)
                                .strong()
                                .color(palette.text),
                        );
                    }
                    crate::live::LiveLinkStatus::Paired { .. } => {
                        ui.add_space(16.0);
                        ui.spinner();
                        ui.label(
                            RichText::new("Linked. Waiting for your chats…")
                                .size(15.0)
                                .strong()
                                .color(palette.accent),
                        );
                    }
                    crate::live::LiveLinkStatus::QrCode(qr_payload) => {
                        if !app.pair_use_phone_mode && !cfg!(target_os = "android") {
                            let qr_px = (ui.available_height() - 135.0).clamp(140.0, 192.0);
                            render_qr_card_sized(ui, qr_payload, qr_px);
                            ui.label(
                                RichText::new("Scan with WhatsApp on your phone")
                                    .size(14.5)
                                    .strong()
                                    .color(palette.text),
                            );
                            ui.label(
                                RichText::new(
                                    "Settings > Linked devices > Link a device > Point your camera here",
                                )
                                .size(11.8)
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
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("Link with Phone Number")
                                    .size(15.5)
                                    .strong()
                                    .color(palette.text),
                            );
                            ui.label(
                                RichText::new(
                                    "Enter your WhatsApp phone number with country code (digits only, e.g. 905551234567).",
                                )
                                .size(12.0)
                                .color(palette.secondary),
                            );
                            ui.add(
                                TextEdit::singleline(&mut app.pair_phone_input)
                                    .desired_width((ui.available_width() - 16.0).clamp(160.0, 240.0))
                                    .hint_text("+1 555 123 4567"),
                            );
                            ui.horizontal_wrapped(|ui| {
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
                                    trigger_pair_phone = Some(app.pair_phone_input.clone());
                                }
                                if ui.button("Back to QR").clicked() {
                                    app.pair_use_phone_mode = false;
                                }
                            });
                        }
                    }
                    crate::live::LiveLinkStatus::PairCode { code, phone } => {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Enter this code on your phone")
                                .size(15.5)
                                .strong()
                                .color(palette.text),
                        );
                        if !phone.is_empty() {
                            ui.label(
                                RichText::new(format!("Pairing +{phone}"))
                                    .size(12.0)
                                    .color(palette.secondary),
                            );
                        }
                        let formatted = if code.len() == 8 && !code.contains('-') {
                            format!("{}-{}", &code[..4], &code[4..])
                        } else {
                            code.clone()
                        };
                        Frame::new()
                            .fill(palette.surface)
                            .stroke(Stroke::new(1.5, palette.accent))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::symmetric(20, 10))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(&formatted)
                                        .size(26.0)
                                        .monospace()
                                        .strong()
                                        .color(palette.accent),
                                );
                            });
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Copy Code")
                                        .strong()
                                        .color(palette.on_accent),
                                )
                                .fill(palette.accent)
                                .corner_radius(CornerRadius::same(8)),
                            )
                            .clicked()
                        {
                            ui.ctx().copy_text(code.clone());
                            crate::android_bridge::copy_to_clipboard(code);
                        }
                        ui.label(
                            RichText::new(
                                "WhatsApp > Settings > Linked devices > Link a device > Link with phone number instead",
                            )
                            .size(11.8)
                            .color(palette.secondary),
                        );
                        if ui.button("Switch back to QR").clicked() {
                            app.pair_use_phone_mode = false;
                            trigger_connect = true;
                        }
                    }
                    crate::live::LiveLinkStatus::Connected { jid } => {
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new("Connected Live to WhatsApp")
                                .size(17.0)
                                .strong()
                                .color(palette.accent),
                        );
                        if let Some(j) = jid {
                            ui.label(
                                RichText::new(crate::live::friendly_jid_name(j))
                                    .size(13.0)
                                    .color(palette.text),
                            );
                        }
                        ui.label(
                            RichText::new(
                                "Your messages and conversations are synced in real time in this account's isolated session.",
                            )
                            .size(12.0)
                            .color(palette.secondary),
                        );
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Pause Connection").clicked() {
                                trigger_disconnect = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Log Out & Clear Chats")
                                            .color(palette.danger),
                                    )
                                    .fill(palette.surface)
                                    .stroke(Stroke::new(1.0, palette.danger))
                                    .corner_radius(CornerRadius::same(8)),
                                )
                                .clicked()
                            {
                                trigger_logout = true;
                            }
                        });
                    }
                    crate::live::LiveLinkStatus::Disconnected(reason) => {
                        ui.add_space(16.0);
                        ui.spinner();
                        ui.label(
                            RichText::new("Reconnecting to WhatsApp…")
                                .size(15.0)
                                .strong()
                                .color(palette.warning),
                        );
                        ui.label(RichText::new(reason).size(11.5).color(palette.secondary));
                        if ui.button("Reconnect Now").clicked() {
                            trigger_connect = true;
                        }
                    }
                    crate::live::LiveLinkStatus::Error(err) => {
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new("Could not link WhatsApp")
                                .size(15.5)
                                .strong()
                                .color(palette.danger),
                        );
                        ui.label(RichText::new(err).size(12.0).color(palette.secondary));
                        ui.add_space(6.0);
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
                        ui.add_space(16.0);
                        ui.label(
                            RichText::new(format!("Link '{acc_name}' to WhatsApp"))
                                .size(16.0)
                                .strong()
                                .color(palette.text),
                        );
                        ui.label(
                            RichText::new(
                                "This account uses its own isolated SQLite session so you can stay linked to multiple WhatsApp numbers simultaneously.",
                            )
                            .size(12.0)
                            .color(palette.secondary),
                        );
                        ui.add_space(8.0);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Generate Live QR Code")
                                        .strong()
                                        .color(palette.on_accent),
                                )
                                .fill(palette.accent)
                                .corner_radius(CornerRadius::same(9)),
                            )
                            .clicked()
                        {
                            trigger_connect = true;
                        }
                    }
                }
            });
        },
    );

    if !open {
        app.link_modal_account_id = None;
    }
    if trigger_connect {
        app.start_live_connect(acc_id, true);
    }
    if let Some(phone) = trigger_pair_phone {
        app.request_pair_code(acc_id, phone);
    }
    if trigger_disconnect {
        app.disconnect_live(acc_id);
    }
    if trigger_logout {
        app.logout_live(acc_id);
    }
}

pub fn render_qr_card(ui: &mut Ui, payload: &str) {
    render_qr_card_sized(ui, payload, 196.0);
}

pub fn render_qr_card_sized(ui: &mut Ui, payload: &str, card_px: f32) {
    let Ok(code) = qrcode::QrCode::new(payload.as_bytes()) else {
        ui.label("Encoding QR code…");
        return;
    };
    let dim = code.width();
    let quiet = 3usize;
    let total = dim + quiet * 2;
    let cell = card_px / total as f32;

    let (rect, _) = ui.allocate_exact_size(vec2(card_px, card_px), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(12), Color32::WHITE);

    for y in 0..dim {
        for x in 0..dim {
            if code[(x, y)] == qrcode::Color::Dark {
                let min = pos2(
                    rect.left() + (x + quiet) as f32 * cell,
                    rect.top() + (y + quiet) as f32 * cell,
                );
                let r = egui::Rect::from_min_size(min, vec2(cell + 0.3, cell + 0.3));
                ui.painter().rect_filled(
                    r,
                    CornerRadius::ZERO,
                    Color32::from_rgb(0x09, 0x0d, 0x10),
                );
            }
        }
    }
}

/// ZapZap's `SendMessageToNumberDialog` (Ctrl+M).
fn show_phone_dialog(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.phone_dialog.open {
        return;
    }
    let mut open = app.phone_dialog.open;
    let mut submit = false;
    let mut cancel = false;

    show_sheet_or_window(
        ctx,
        "Message a Phone Number",
        400.0,
        240.0,
        14,
        18,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.label(
                RichText::new(
                    "Start a conversation without saving the contact to your address book.",
                )
                .size(12.5)
                .color(palette.secondary),
            );

            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Country").size(11.5).color(palette.dim));
                    ui.add(
                        TextEdit::singleline(&mut app.phone_dialog.country_code)
                            .desired_width(68.0)
                            .hint_text("+1"),
                    );
                });
                ui.vertical(|ui| {
                    ui.label(RichText::new("Phone number").size(11.5).color(palette.dim));
                    ui.add(
                        TextEdit::singleline(&mut app.phone_dialog.phone_number)
                            .desired_width((ui.available_width() - 6.0).clamp(110.0, 275.0))
                            .hint_text("555 019 8822"),
                    );
                });
            });

            ui.label(
                RichText::new("Initial message (optional)")
                    .size(11.5)
                    .color(palette.dim),
            );
            ui.add(
                TextEdit::multiline(&mut app.phone_dialog.initial_message)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .hint_text("Hello! Reaching out regarding…"),
            );

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Open Chat").strong().color(palette.on_accent),
                            )
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        submit = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });
        },
    );

    app.phone_dialog.open = open && !cancel;
    if submit {
        let cc = app.phone_dialog.country_code.clone();
        let num = app.phone_dialog.phone_number.clone();
        let msg = app.phone_dialog.initial_message.clone();
        if !num.trim().is_empty() {
            app.open_chat_by_phone(&cc, &num, &msg);
            app.phone_dialog.phone_number.clear();
            app.phone_dialog.initial_message.clear();
            app.phone_dialog.open = false;
        }
    }
}

/// Revamped Add / Edit Account Studio modal (Ctrl+U):
/// visual 3x3 messaging service picker, live badge preview, brand swatches, and isolated profile details.
fn show_account_form(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.account_form.open {
        return;
    }
    let mut open = app.account_form.open;
    let mut commit = false;
    let mut cancel = false;
    let mut delete_this: Option<u64> = None;
    let editing_id = app.account_form.editing_id;
    let is_creating = editing_id.is_none();
    let title = if is_creating {
        "Add Messaging Account"
    } else {
        "Edit Account Profile"
    };
    let modal_size = if is_creating {
        vec2(564.0, 558.0)
    } else {
        vec2(450.0, 356.0)
    };

    show_sheet_or_window(
        ctx,
        title,
        modal_size.x,
        modal_size.y,
        16,
        20,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ui.spacing_mut().item_spacing.y = 11.0;

            let selected_provider = app.account_form.provider;
            let swatch_rgb = ACCOUNT_SWATCHES[app.account_form.color_idx % ACCOUNT_SWATCHES.len()];
            let swatch_col = Color32::from_rgb(swatch_rgb[0], swatch_rgb[1], swatch_rgb[2]);
            let preview_name = if app.account_form.name.trim().is_empty() {
                selected_provider.short_label().to_owned()
            } else {
                app.account_form.name.trim().to_owned()
            };

            // Live Account Preview Strip
            Frame::new()
                .fill(palette.surface)
                .stroke(Stroke::new(1.0, palette.outline))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (prev_r, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                        ui.painter()
                            .rect_filled(prev_r, CornerRadius::same(11), palette.panel);
                        ui.painter().rect_stroke(
                            prev_r,
                            CornerRadius::same(11),
                            Stroke::new(1.4, swatch_col),
                            StrokeKind::Inside,
                        );
                        paint_provider_badge(
                            ui.painter(),
                            prev_r.center(),
                            13.0,
                            selected_provider,
                            swatch_col,
                            app.account_form.enabled,
                        );
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                RichText::new(&preview_name)
                                    .size(14.5)
                                    .strong()
                                    .color(palette.text),
                            );
                            let sub = if selected_provider.is_web_app() {
                                format!("{} · Isolated dark web app", selected_provider.label())
                            } else {
                                "WhatsApp · Native live companion session".to_owned()
                            };
                            ui.label(RichText::new(sub).size(11.5).color(palette.secondary));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            Frame::new()
                                .fill(lerp_color(palette.panel, swatch_col, 0.24))
                                .stroke(Stroke::new(1.0, swatch_col))
                                .corner_radius(CornerRadius::same(9))
                                .inner_margin(Margin::symmetric(8, 3))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(if selected_provider.is_web_app() {
                                            "Web App"
                                        } else {
                                            "Native"
                                        })
                                        .size(10.5)
                                        .strong()
                                        .color(lerp_color(swatch_col, Color32::WHITE, 0.42)),
                                    );
                                });
                        });
                    });
                });

            // Visual 2x5 Messaging Service Picker Grid (shown when adding a new account)
            if is_creating {
                ui.label(
                    RichText::new("1. Choose a messaging app")
                        .size(12.2)
                        .strong()
                        .color(palette.secondary),
                );
                let providers = AccountProvider::all();
                let tile_w = ((ui.available_width() - 8.0) / 2.0).floor();
                let tile_h = 42.0;
                egui::Grid::new("provider-picker-grid")
                    .num_columns(2)
                    .spacing(vec2(8.0, 7.0))
                    .show(ui, |ui| {
                        for (idx, &prov) in providers.iter().enumerate() {
                            let sel = app.account_form.provider == prov;
                            let rgb = prov.brand_rgb();
                            let bcol = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(tile_w, tile_h), Sense::click());

                            if ui.is_rect_visible(rect) {
                                let h_t = ctx.animate_bool_with_time(
                                    resp.id.with("h"),
                                    resp.hovered(),
                                    0.12,
                                );
                                let s_t = ctx.animate_bool_with_time(resp.id.with("s"), sel, 0.16);
                                let p_t = ctx.animate_bool_with_time(
                                    resp.id.with("p"),
                                    resp.is_pointer_button_down_on(),
                                    0.07,
                                );
                                let ripple = click_ripple(ctx, resp.id, resp.clicked());
                                let draw_r = rect.shrink(p_t * 1.4);

                                let idle_bg = lerp_color(palette.panel, palette.surface_hover, h_t);
                                let sel_bg = lerp_color(palette.surface, bcol, 0.16);
                                let bg = lerp_color(idle_bg, sel_bg, s_t);
                                ui.painter().rect_filled(draw_r, CornerRadius::same(11), bg);

                                let border_col = lerp_color(
                                    lerp_color(palette.outline, palette.outline_strong, h_t),
                                    bcol,
                                    s_t,
                                );
                                ui.painter().rect_stroke(
                                    draw_r,
                                    CornerRadius::same(11),
                                    Stroke::new(1.0 + s_t * 0.7, border_col),
                                    StrokeKind::Inside,
                                );

                                if let Some(rt) = ripple {
                                    let ease = 1.0 - (1.0 - rt).powi(3);
                                    let alpha = ((1.0 - ease) * 145.0) as u8;
                                    let rc = Color32::from_rgba_unmultiplied(
                                        bcol.r(),
                                        bcol.g(),
                                        bcol.b(),
                                        alpha,
                                    );
                                    ui.painter().rect_stroke(
                                        rect,
                                        CornerRadius::same(11),
                                        Stroke::new(1.6, rc),
                                        StrokeKind::Inside,
                                    );
                                }

                                let icon_c = pos2(draw_r.left() + 23.0, draw_r.center().y);
                                paint_provider_badge(
                                    ui.painter(),
                                    icon_c,
                                    12.0 + h_t * 0.6,
                                    prov,
                                    bcol,
                                    true,
                                );

                                ui.painter().text(
                                    pos2(draw_r.left() + 45.0, draw_r.center().y - 6.5),
                                    Align2::LEFT_CENTER,
                                    prov.label(),
                                    FontId::proportional(12.8),
                                    palette.text,
                                );
                                ui.painter().text(
                                    pos2(draw_r.left() + 45.0, draw_r.center().y + 8.0),
                                    Align2::LEFT_CENTER,
                                    prov.tagline(),
                                    FontId::proportional(10.5),
                                    palette.secondary,
                                );
                            }

                            if resp.on_hover_text(prov.label()).clicked() {
                                app.account_form.provider = prov;
                                app.account_form.color_idx = swatch_index_for_provider(prov);
                                if prov.is_web_app() {
                                    app.account_form.teams_url = prov.default_url().to_owned();
                                }
                            }

                            if (idx + 1) % 2 == 0 {
                                ui.end_row();
                            }
                        }
                    });
            }

            // Profile Details Form
            ui.label(
                RichText::new(if is_creating {
                    "2. Profile details"
                } else {
                    "Profile details"
                })
                .size(12.2)
                .strong()
                .color(palette.secondary),
            );

            let mut enter_pressed = false;
            ui.columns(2, |cols| {
                cols[0].vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(
                        RichText::new("Profile name (optional)")
                            .size(11.5)
                            .color(palette.dim),
                    );
                    let resp = ui.add(
                        TextEdit::singleline(&mut app.account_form.name)
                            .desired_width(f32::INFINITY)
                            .hint_text(app.account_form.provider.name_hint()),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        enter_pressed = true;
                    }
                });
                cols[1].vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if app.account_form.provider.is_web_app() {
                        ui.label(RichText::new("Web App URL").size(11.5).color(palette.dim));
                        let resp = ui.add(
                            TextEdit::singleline(&mut app.account_form.teams_url)
                                .desired_width(f32::INFINITY)
                                .hint_text(app.account_form.provider.default_url()),
                        );
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            enter_pressed = true;
                        }
                    } else {
                        ui.label(
                            RichText::new("Phone label (optional)")
                                .size(11.5)
                                .color(palette.dim),
                        );
                        let resp = ui.add(
                            TextEdit::singleline(&mut app.account_form.phone)
                                .desired_width(f32::INFINITY)
                                .hint_text("+1 555 010 4000"),
                        );
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            enter_pressed = true;
                        }
                    }
                });
            });
            let custom_url_missing = app.account_form.provider == AccountProvider::CustomWeb
                && app
                    .account_form
                    .teams_url
                    .trim()
                    .trim_start_matches("https://")
                    .trim_start_matches("http://")
                    .is_empty();
            if enter_pressed && !custom_url_missing {
                commit = true;
            }

            // Badge Color Swatches + Toggles Row
            ui.horizontal(|ui| {
                ui.label(RichText::new("Color").size(11.8).color(palette.secondary));
                for (idx, rgb) in ACCOUNT_SWATCHES.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                    let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                    let sel = app.account_form.color_idx == idx;
                    ui.painter()
                        .circle_filled(r.center(), if sel { 8.5 } else { 7.5 }, col);
                    if sel {
                        ui.painter().circle_stroke(
                            r.center(),
                            10.5,
                            Stroke::new(1.8, palette.text),
                        );
                    }
                    if resp.clicked() {
                        app.account_form.color_idx = idx;
                    }
                }
            });

            ui.horizontal(|ui| {
                ui.label(RichText::new("Enabled").size(12.2).color(palette.secondary));
                toggle_switch(ui, palette, &mut app.account_form.enabled);
                ui.add_space(16.0);
                ui.label(
                    RichText::new("Mute notifications")
                        .size(12.2)
                        .color(palette.secondary),
                );
                toggle_switch(ui, palette, &mut app.account_form.muted);
            });

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if let Some(eid) = editing_id {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Delete Account")
                                    .size(12.5)
                                    .color(palette.danger),
                            )
                            .fill(palette.surface)
                            .stroke(Stroke::new(1.0, palette.danger))
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        delete_this = Some(eid);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let action_lbl = if is_creating {
                        format!("Add {}", app.account_form.provider.short_label())
                    } else {
                        "Save Changes".to_owned()
                    };
                    if ui
                        .add_enabled(
                            !custom_url_missing,
                            egui::Button::new(
                                RichText::new(action_lbl)
                                    .size(13.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .min_size(vec2(126.0, 32.0))
                            .fill(swatch_col)
                            .corner_radius(CornerRadius::same(9)),
                        )
                        .on_disabled_hover_text(
                            "Enter a web app URL first (e.g. https://app.element.io)",
                        )
                        .clicked()
                    {
                        commit = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Cancel").size(12.5).color(palette.secondary),
                            )
                            .min_size(vec2(76.0, 32.0))
                            .fill(palette.surface)
                            .stroke(Stroke::new(1.0, palette.outline_strong))
                            .corner_radius(CornerRadius::same(9)),
                        )
                        .clicked()
                    {
                        cancel = true;
                    }
                });
            });
        },
    );

    app.account_form.open = open && !cancel;
    if let Some(del_id) = delete_this {
        app.delete_account(del_id);
    } else if commit {
        app.commit_account_form();
    }
}

/// ZapZap Downloads Manager Drawer
fn show_downloads_drawer(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.downloads_open {
        return;
    }
    let mut open = app.downloads_open;
    Window::new("Downloads Manager")
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .anchor(Align2::LEFT_BOTTOM, vec2(66.0, -16.0))
        .default_size(vec2(360.0, 290.0))
        .frame(
            Frame::new()
                .fill(palette.overlay)
                .stroke(Stroke::new(1.0, palette.outline_strong))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(14)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Folder: {}", app.settings.download_folder))
                        .size(11.5)
                        .color(palette.dim),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !app.downloads.is_empty() && ui.small_button("Clear history").clicked() {
                        app.downloads.clear();
                        app.dirty = true;
                    }
                });
            });
            ui.add_space(8.0);

            ScrollArea::vertical()
                .id_salt("downloads-drawer-scroll")
                .max_height(220.0)
                .show(ui, |ui| {
                    if app.downloads.is_empty() {
                        ui.add_space(24.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(
                                    "No downloads yet. Click any file in a chat to save it.",
                                )
                                .size(12.5)
                                .color(palette.dim),
                            );
                        });
                    }
                    for item in &app.downloads {
                        Frame::new()
                            .fill(palette.surface)
                            .stroke(Stroke::new(1.0, palette.outline))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (ic, _) =
                                        ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                                    paint_icon(ui.painter(), ic, Icon::FileDoc, palette.accent);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 1.0;
                                        ui.label(
                                            RichText::new(&item.filename)
                                                .size(12.8)
                                                .strong()
                                                .color(palette.text),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{} · {} · {}",
                                                item.size_label, item.account_name, item.timestamp
                                            ))
                                            .size(11.0)
                                            .color(palette.secondary),
                                        );
                                    });
                                });
                            });
                        ui.add_space(5.0);
                    }
                });
        });
    app.downloads_open = open;
}

/// Preview, rotate, and add a caption before sending an attached or pasted image.
fn show_attachment_preview_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.attachment_preview_open {
        return;
    }
    let Some(att) = app.pending_attachment.clone() else {
        app.attachment_preview_open = false;
        return;
    };

    let mut open = app.attachment_preview_open;
    let mut do_send = false;
    let mut do_cancel = false;
    let mut do_rotate = false;

    let sz = att.bytes.len() as u64;
    let size_lbl = if sz >= 1_048_576 {
        format!("{:.1} MB", sz as f64 / 1_048_576.0)
    } else {
        format!("{} KB", (sz / 1024).max(1))
    };

    show_sheet_or_window(
        ctx,
        "Send Photo",
        480.0,
        470.0,
        14,
        16,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            let preview_tex = att
                .preview_path
                .as_deref()
                .and_then(|p| app.media_texture(ctx, p));
            let dims_lbl = preview_tex
                .as_ref()
                .map(|t| {
                    let s = t.size();
                    format!("{}x{} · ", s[0], s[1])
                })
                .unwrap_or_default();

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&att.filename)
                        .size(13.0)
                        .strong()
                        .color(palette.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{dims_lbl}{size_lbl}"))
                            .size(11.5)
                            .color(palette.secondary),
                    );
                });
            });
            ui.add_space(8.0);

            Frame::new()
                .fill(palette.surface)
                .stroke(Stroke::new(1.0, palette.outline))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    let box_w = ui.available_width().clamp(200.0, 432.0);
                    let box_h = (box_w * 0.64).clamp(160.0, 276.0);
                    let box_size = vec2(box_w, box_h);
                    ui.allocate_ui(box_size, |ui| {
                        ui.centered_and_justified(|ui| {
                            if let Some(tex) = preview_tex {
                                let ts = tex.size_vec2();
                                let scale = ((box_w - 16.0) / ts.x.max(1.0))
                                    .min((box_h - 12.0) / ts.y.max(1.0))
                                    .min(1.0);
                                let disp = vec2((ts.x * scale).max(1.0), (ts.y * scale).max(1.0));
                                ui.add(
                                    egui::Image::new((tex.id(), disp))
                                        .corner_radius(CornerRadius::same(8)),
                                );
                            } else {
                                let decode_failed = att
                                    .preview_path
                                    .as_deref()
                                    .is_none_or(|p| app.media_textures.get(p) == Some(&None));
                                ui.label(
                                    RichText::new(if decode_failed {
                                        "Unable to preview image"
                                    } else {
                                        "Loading preview…"
                                    })
                                    .size(12.5)
                                    .color(palette.secondary),
                                );
                            }
                        });
                    });
                });

            let has_valid_preview = att
                .preview_path
                .as_deref()
                .is_some_and(|p| app.media_textures.get(p) != Some(&None));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        has_valid_preview,
                        egui::Button::new(
                            RichText::new("Rotate 90°").size(12.0).color(palette.text),
                        )
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.outline_strong))
                        .corner_radius(CornerRadius::same(8)),
                    )
                    .clicked()
                {
                    do_rotate = true;
                }
                let cap_resp = ui.add(
                    TextEdit::singleline(&mut app.attachment_caption)
                        .hint_text("Add a caption…")
                        .desired_width(ui.available_width().max(120.0)),
                );
                if cap_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    do_send = true;
                }
            });

            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Send Photo")
                                .size(13.0)
                                .strong()
                                .color(palette.on_accent),
                        )
                        .fill(palette.accent)
                        .corner_radius(CornerRadius::same(8))
                        .min_size(vec2(106.0, 32.0)),
                    )
                    .clicked()
                {
                    do_send = true;
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Cancel").size(12.5).color(palette.secondary),
                        )
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.outline))
                        .corner_radius(CornerRadius::same(8))
                        .min_size(vec2(80.0, 32.0)),
                    )
                    .clicked()
                {
                    do_cancel = true;
                }
            });
        },
    );

    if !open || do_cancel {
        if let Some(p) = att.preview_path.as_deref() {
            let pb = std::path::Path::new(p);
            if pb.components().any(|c| c.as_os_str() == "shared_inbox") {
                let _ = std::fs::remove_file(pb);
            }
        }
        app.attachment_preview_open = false;
        app.attachment_caption.clear();
        app.pending_attachment = None;
    } else if do_rotate {
        app.rotate_pending_attachment_cw();
    } else if do_send {
        let cap = std::mem::take(&mut app.attachment_caption);
        app.send_pending_attachment(cap);
    }
}

/// Interactive keyboard shortcuts reference dialog (Ctrl+/)
fn show_shortcuts_dialog(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.shortcuts_open {
        return;
    }
    let mut open = app.shortcuts_open;
    Window::new("Keyboard Shortcuts")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .fixed_size(responsive_modal_size(ctx, 520.0, 400.0))
        .frame(
            Frame::new()
                .fill(palette.overlay)
                .stroke(Stroke::new(1.0, palette.outline_strong))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(16)),
        )
        .show(ctx, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                ui.label(
                    RichText::new("Application & Window (OnyxHub)")
                        .size(13.5)
                        .strong()
                        .color(palette.accent),
                );
                ui.add_space(6.0);
                let app_keys = [
                    (
                        "Global Quick Switcher (Chats, Messages & Commands)",
                        "Ctrl + K",
                    ),
                    ("Unified Unread Inbox", "Ctrl + I"),
                    ("Privacy Blur Mode (Screen Share)", "Ctrl + B"),
                    ("Lock Application Immediately", "Ctrl + L"),
                    ("Paste Image / Drop File to Attach", "Ctrl + V / Drop"),
                    ("Open Settings", "Ctrl + P"),
                    ("Message a Phone Number", "Ctrl + M"),
                    ("Add New Account", "Ctrl + U"),
                    ("Toggle Split-Screen Mode", "Ctrl + \\"),
                    ("Toggle Focus / Zen Mode", "Ctrl + Shift + F"),
                    ("Switch Previous / Next Chat", "Alt + Up / Down"),
                    ("Obsidian Dark Theme", "Ctrl + Alt + 1"),
                    ("Pitch Black (OLED) Theme", "Ctrl + Alt + 2"),
                    ("Daylight Theme", "Ctrl + Alt + 3"),
                    ("Zoom In / Out / Reset", "Ctrl + + / - / 0"),
                    ("Toggle Fullscreen", "F11"),
                    ("Keyboard Shortcuts", "Ctrl + /"),
                ];
                render_shortcut_table(ui, palette, &app_keys);

                ui.add_space(14.0);
                ui.label(
                    RichText::new("Conversations & Voice Notes")
                        .size(13.5)
                        .strong()
                        .color(palette.accent),
                );
                ui.add_space(6.0);
                let chat_keys = [
                    ("Send Message", "Enter"),
                    ("Insert New Line", "Shift + Enter"),
                    ("Quick-Reply Snippets", "Type / in composer"),
                    ("Group @mention Autocomplete", "Type @ in group chat"),
                    ("Quick Edit Last Sent Message", "Up Arrow (empty box)"),
                    ("Double-Click / Tap to Reply", "Double-click message"),
                    ("Search in Conversation", "Ctrl + F (Enter / Shift+Enter)"),
                    ("Close Modal / Picker / Search", "Escape"),
                    ("Seek Voice Note", "Click waveform"),
                    ("Voice Playback Speed (1x / 1.5x / 2x)", "Click speed pill"),
                ];
                render_shortcut_table(ui, palette, &chat_keys);
            });
        });
    app.shortcuts_open = open;
}

fn render_shortcut_table(ui: &mut Ui, palette: &Palette, items: &[(&str, &str)]) {
    for (desc, keys) in items {
        ui.horizontal(|ui| {
            ui.label(RichText::new(*desc).size(12.5).color(palette.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(*keys)
                                .size(11.5)
                                .monospace()
                                .color(palette.secondary),
                        );
                    });
            });
        });
        ui.add_space(4.0);
    }
}

/// ZapZap's `FloatingMonitoringPanel`: independent quick-access account monitor card.
fn show_floating_monitor(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.floating_monitor_open || !app.settings.floating_panel_enabled {
        return;
    }
    let mut open = app.floating_monitor_open;
    let mut switch_to: Option<u64> = None;

    let mut win = Window::new("Quick Monitor")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .movable(!app.settings.floating_panel_lock_pos)
        .default_pos(pos2(900.0, 96.0))
        .fixed_size(vec2(276.0, 260.0))
        .frame(
            Frame::new()
                .fill(palette.overlay)
                .stroke(Stroke::new(1.2, palette.outline_strong))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(14)),
        );
    if app.settings.floating_panel_on_top {
        win = win.order(egui::Order::Foreground);
    }

    win.show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "Mode: {}",
                    app.settings.floating_panel_mode.label()
                ))
                .size(11.0)
                .color(palette.dim),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(
                    ui,
                    palette,
                    if app.settings.floating_panel_lock_pos {
                        Icon::Lock
                    } else {
                        Icon::Unlock
                    },
                    22.0,
                    app.settings.floating_panel_lock_pos,
                    if app.settings.floating_panel_lock_pos {
                        "Unlock position"
                    } else {
                        "Lock position"
                    },
                )
                .clicked()
                {
                    app.settings.floating_panel_lock_pos = !app.settings.floating_panel_lock_pos;
                    app.dirty = true;
                }
            });
        });
        ui.add_space(6.0);

        ScrollArea::vertical()
            .id_salt("floating-monitor-scroll")
            .max_height(160.0)
            .show(ui, |ui| {
                for acc in &app.accounts {
                    let active = acc.id == app.active_account_id;
                    let unread = acc.unread_total();
                    let row_bg = if active {
                        palette.surface_active
                    } else {
                        palette.surface
                    };
                    let resp = Frame::new()
                        .fill(row_bg)
                        .stroke(Stroke::new(
                            1.0,
                            if active {
                                palette.accent
                            } else {
                                palette.outline
                            },
                        ))
                        .corner_radius(CornerRadius::same(9))
                        .inner_margin(Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (av, _) =
                                    ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                                ui.painter().circle_filled(
                                    av.center(),
                                    11.0,
                                    if acc.enabled {
                                        acc.color()
                                    } else {
                                        palette.dim
                                    },
                                );
                                ui.painter().text(
                                    av.center(),
                                    Align2::CENTER_CENTER,
                                    &acc.initials,
                                    FontId::proportional(10.5),
                                    Color32::WHITE,
                                );
                                ui.label(RichText::new(&acc.name).size(12.5).color(
                                    if acc.enabled {
                                        palette.text
                                    } else {
                                        palette.dim
                                    },
                                ));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if unread > 0 && acc.enabled {
                                            Frame::new()
                                                .fill(palette.accent)
                                                .corner_radius(CornerRadius::same(8))
                                                .inner_margin(Margin::symmetric(6, 1))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new(unread.to_string())
                                                            .size(10.5)
                                                            .strong()
                                                            .color(palette.on_accent),
                                                    );
                                                });
                                        } else if acc.muted {
                                            ui.label(
                                                RichText::new("muted")
                                                    .size(10.5)
                                                    .color(palette.dim),
                                            );
                                        }
                                    },
                                );
                            });
                        })
                        .response
                        .interact(Sense::click());
                    if resp.clicked() {
                        switch_to = Some(acc.id);
                    }
                    ui.add_space(4.0);
                }
            });

        ui.add_space(6.0);
        ui.separator();
        ui.horizontal(|ui| {
            if icon_button(ui, palette, Icon::Plus, 28.0, false, "Add account").clicked() {
                app.open_new_account_modal();
            }
            if icon_button(
                ui,
                palette,
                if app.settings.global_mute {
                    Icon::BellOff
                } else {
                    Icon::Bell
                },
                28.0,
                app.settings.global_mute,
                "Toggle global mute",
            )
            .clicked()
            {
                app.settings.global_mute = !app.settings.global_mute;
                app.dirty = true;
            }
            if icon_button(
                ui,
                palette,
                Icon::Download,
                28.0,
                app.downloads_open,
                "Downloads",
            )
            .clicked()
            {
                app.downloads_open = !app.downloads_open;
            }
            if icon_button(ui, palette, Icon::Settings, 28.0, false, "Settings").clicked() {
                app.view = MainView::Settings;
            }
        });
    });

    app.floating_monitor_open = open;
    if let Some(id) = switch_to {
        app.select_account(id);
    }
}

fn show_toasts(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    let now = app.last_time_sec;
    // Keep replyable message toasts open longer (and never auto-dismiss while typing a reply!)
    app.toasts.retain(|t| {
        if !t.reply_draft.is_empty() {
            return true;
        }
        let ttl = if t.reply_target.is_some() { 8.0 } else { 4.5 };
        now - t.created_at < ttl
    });
    if app.toasts.is_empty() {
        return;
    }

    let mut send_reply: Option<(u64, u64, u64, String)> = None;
    let mut open_chat: Option<(u64, u64, u64)> = None;
    let mut dismiss_id: Option<u64> = None;

    let (safe_top, _) = crate::android_bridge::safe_insets_dp(ctx.pixels_per_point());
    let screen_w = ctx.content_rect().width();
    let is_mobile = cfg!(target_os = "android") || screen_w < 680.0;
    let (anchor, offset, card_max_w) = if is_mobile {
        (
            Align2::CENTER_TOP,
            vec2(0.0, safe_top + 10.0),
            (screen_w - 56.0).clamp(200.0, 340.0),
        )
    } else {
        (Align2::RIGHT_TOP, vec2(-16.0, safe_top + 16.0), 320.0)
    };

    egui::Area::new(egui::Id::unique("obsidian-toasts"))
        .order(egui::Order::Foreground)
        .anchor(anchor, offset)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for toast in &mut app.toasts {
                let tid = toast.id;
                let reply_target = toast.reply_target;
                let card = Frame::new()
                    .fill(palette.overlay)
                    .stroke(Stroke::new(1.0, palette.accent))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_max_width(card_max_w);
                        ui.horizontal(|ui| {
                            let title_resp = ui.add(
                                egui::Label::new(
                                    RichText::new(&toast.title)
                                        .size(12.8)
                                        .strong()
                                        .color(palette.text),
                                )
                                .sense(Sense::click()),
                            );
                            if let Some((aid, cid)) = reply_target {
                                if title_resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if title_resp.clicked() {
                                    open_chat = Some((tid, aid, cid));
                                }
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .small_button(
                                            RichText::new("×").size(11.0).color(palette.dim),
                                        )
                                        .on_hover_text("Dismiss")
                                        .clicked()
                                    {
                                        dismiss_id = Some(tid);
                                    }
                                    ui.label(
                                        RichText::new(&toast.account_name)
                                            .size(10.5)
                                            .color(palette.accent),
                                    );
                                },
                            );
                        });
                        if app.settings.notify_show_preview {
                            let prev_w = (ui.available_width() - 4.0).max(160.0);
                            let (pr, _) =
                                ui.allocate_exact_size(vec2(prev_w, 18.0), Sense::hover());
                            crate::emoji::paint_singleline_with_emoji(
                                ui.painter(),
                                ui.ctx(),
                                pr.min,
                                prev_w,
                                &toast.body,
                                FontId::proportional(12.0),
                                palette.secondary,
                            );
                        }
                        if let Some((aid, cid)) = reply_target {
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let input_w = (ui.available_width() - 56.0).max(120.0);
                                let resp = ui.add(
                                    TextEdit::singleline(&mut toast.reply_draft)
                                        .desired_width(input_w)
                                        .hint_text("Quick reply…"),
                                );
                                if resp.has_focus() {
                                    toast.created_at = now;
                                }
                                let enter_send = resp.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                let btn_send = ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Reply")
                                                .size(11.0)
                                                .strong()
                                                .color(palette.on_accent),
                                        )
                                        .fill(palette.accent)
                                        .corner_radius(CornerRadius::same(7)),
                                    )
                                    .clicked();
                                if (enter_send || btn_send) && !toast.reply_draft.trim().is_empty()
                                {
                                    send_reply = Some((tid, aid, cid, toast.reply_draft.clone()));
                                }
                            });
                        }
                    });
                if card.response.hovered() && reply_target.is_some() {
                    toast.created_at = now;
                }
            }
        });

    if let Some((tid, aid, cid, text)) = send_reply {
        app.send_quick_reply(aid, cid, &text);
        app.toasts.retain(|t| t.id != tid);
    } else if let Some((tid, aid, cid)) = open_chat {
        app.jump_to_account_chat(aid, Some(cid));
        app.toasts.retain(|t| t.id != tid);
    } else if let Some(tid) = dismiss_id {
        app.toasts.retain(|t| t.id != tid);
    }
}

fn show_lock_screen(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.locked {
        app.biometric_auto_prompted = false;
        return;
    }
    let bio_ready = app.settings.biometric_unlock_enabled
        && crate::android_bridge::android_biometric_available();
    if bio_ready && !app.biometric_auto_prompted && app.screenshot_path.is_none() {
        app.biometric_auto_prompted = true;
        crate::android_bridge::android_request_biometric_unlock();
    }
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique("obsidian-lock-overlay"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(4, 7, 10, 246),
            );
            let (safe_top, safe_bottom) =
                crate::android_bridge::safe_insets_dp(ctx.pixels_per_point());
            let usable_rect = egui::Rect::from_min_max(
                pos2(rect.left(), rect.top() + safe_top),
                pos2(rect.right(), rect.bottom() - safe_bottom),
            );
            let card_w = (usable_rect.width() - 24.0).clamp(260.0, 340.0);
            let card_h = (usable_rect.height() - 16.0).clamp(200.0, 500.0);
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(egui::Rect::from_center_size(
                    usable_rect.center(),
                    vec2(card_w, card_h),
                )),
                |ui| {
                    Frame::new()
                        .fill(palette.panel)
                        .stroke(Stroke::new(1.2, palette.outline_strong))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::same(18))
                        .show(ui, |ui| {
                            ScrollArea::vertical()
                                .id_salt("obsidian-lock-scroll")
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.vertical_centered(|ui| {
                                        let (ic, _) = ui
                                            .allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                                        ui.painter()
                                            .circle_filled(ic.center(), 21.0, palette.accent_dim);
                                        paint_icon(
                                            ui.painter(),
                                            ic.shrink(11.0),
                                            Icon::Lock,
                                            palette.accent,
                                        );
                                        ui.add_space(8.0);
                                        ui.label(
                                            RichText::new("OnyxHub Locked")
                                                .size(17.0)
                                                .strong()
                                                .color(palette.text),
                                        );
                                        ui.label(
                                            RichText::new("Enter your passcode to unlock")
                                                .size(12.0)
                                                .color(palette.secondary),
                                        );
                                        ui.add_space(10.0);
                                        let resp = ui.add(
                                            TextEdit::singleline(&mut app.lock_pin_input)
                                                .password(true)
                                                .desired_width(196.0)
                                                .hint_text("Passcode"),
                                        );
                                        #[cfg(not(target_os = "android"))]
                                        if !resp.has_focus() {
                                            resp.request_focus();
                                        }
                                        let _ = resp;
                                        ui.add_space(10.0);

                                        // Tactile numeric keypad for quick mouse / touch PIN entry
                                        let keypad = [
                                            ["1", "2", "3"],
                                            ["4", "5", "6"],
                                            ["7", "8", "9"],
                                            ["C", "0", "⌫"],
                                        ];
                                        for row_keys in keypad {
                                            ui.horizontal(|ui| {
                                                let row_w = 3.0 * 58.0 + 2.0 * 8.0;
                                                let pad =
                                                    ((ui.available_width() - row_w) * 0.5).max(0.0);
                                                ui.add_space(pad);
                                                ui.spacing_mut().item_spacing.x = 8.0;
                                                for k in row_keys {
                                                    if ui
                                                        .add_sized(
                                                            vec2(58.0, 34.0),
                                                            egui::Button::new(
                                                                RichText::new(k)
                                                                    .size(14.0)
                                                                    .strong()
                                                                    .color(palette.text),
                                                            )
                                                            .fill(palette.surface)
                                                            .stroke(Stroke::new(
                                                                1.0,
                                                                palette.outline,
                                                            ))
                                                            .corner_radius(CornerRadius::same(8)),
                                                        )
                                                        .clicked()
                                                    {
                                                        app.lock_error = None;
                                                        match k {
                                                            "C" => app.lock_pin_input.clear(),
                                                            "⌫" => {
                                                                app.lock_pin_input.pop();
                                                            }
                                                            digit => {
                                                                app.lock_pin_input.push_str(digit)
                                                            }
                                                        }
                                                        crate::android_bridge::sync_ime_text(
                                                            &app.lock_pin_input,
                                                            app.lock_pin_input
                                                                .encode_utf16()
                                                                .count(),
                                                        );
                                                    }
                                                }
                                            });
                                            ui.add_space(6.0);
                                        }

                                        ui.add_space(4.0);
                                        let submit = ui.input(|i| i.key_pressed(egui::Key::Enter))
                                            || ui
                                                .add_sized(
                                                    vec2(190.0, 34.0),
                                                    egui::Button::new(
                                                        RichText::new("Unlock")
                                                            .size(13.5)
                                                            .strong()
                                                            .color(palette.on_accent),
                                                    )
                                                    .fill(palette.accent)
                                                    .corner_radius(CornerRadius::same(9)),
                                                )
                                                .clicked();
                                        if submit {
                                            if app.lock_pin_input == app.settings.app_lock_pin
                                                || app.settings.app_lock_pin.is_empty()
                                            {
                                                app.locked = false;
                                                app.lock_pin_input.clear();
                                                app.lock_error = None;
                                                app.biometric_auto_prompted = false;
                                                app.last_activity_at = std::time::Instant::now();
                                                crate::android_bridge::sync_ime_text("", 0);
                                                crate::android_bridge::android_cancel_biometric_unlock();
                                            } else {
                                                app.lock_pin_input.clear();
                                                app.lock_error =
                                                    Some("Incorrect passcode".to_owned());
                                                crate::android_bridge::sync_ime_text("", 0);
                                            }
                                        }
                                        if let Some(err) = &app.lock_error {
                                            ui.add_space(4.0);
                                            ui.label(
                                                RichText::new(err).size(11.5).color(palette.danger),
                                            );
                                        }
                                        if bio_ready {
                                            ui.add_space(8.0);
                                            if ui
                                                .add_sized(
                                                    vec2(190.0, 34.0),
                                                    egui::Button::new(
                                                        RichText::new("Unlock with Biometrics")
                                                            .size(12.5)
                                                            .color(palette.accent),
                                                    )
                                                    .fill(palette.surface)
                                                    .stroke(Stroke::new(1.0, palette.accent))
                                                    .corner_radius(CornerRadius::same(9)),
                                                )
                                                .clicked()
                                            {
                                                crate::android_bridge::android_request_biometric_unlock();
                                            }
                                        }
                                    });
                                });
                        });
                },
            );
        });
}

enum SwitcherAction {
    JumpChat {
        account_id: u64,
        chat_id: u64,
    },
    JumpMessage {
        account_id: u64,
        chat_id: u64,
        msg_id: u64,
    },
    JumpAccount {
        account_id: u64,
    },
    AddAccount,
    AccountsGrid,
    OpenSettings,
    LockWindow,
    TogglePrivacyBlur,
    OpenStarred,
    OpenUnifiedInbox,
    ToggleTheme,
    ToggleDnd,
    CheckUpdates,
    OpenSavedMessages,
    OpenScheduled,
    ToggleFocusMode,
    ToggleUnifiedChat,
    MarkAllRead,
}

struct SwitcherEntry {
    title: String,
    subtitle: String,
    badge: String,
    dot_color: Color32,
    action: SwitcherAction,
}

/// Spotlight-style `Ctrl+K` Global Search & Quick Switcher across all accounts, chats, messages, and commands.
fn show_quick_switcher(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.quick_switcher_open {
        return;
    }

    let screen = ctx.content_rect();
    let q = app.quick_switcher_query.trim().to_lowercase();
    let tab = app.quick_switcher_tab;
    let tab_filter = match tab {
        2 => crate::search::SearchFilterKind::Media,
        3 => crate::search::SearchFilterKind::Links,
        4 => crate::search::SearchFilterKind::Files,
        5 => crate::search::SearchFilterKind::Starred,
        _ => crate::search::SearchFilterKind::All,
    };
    let parsed_q = crate::search::parse_query(&app.quick_switcher_query);
    let mut entries: Vec<SwitcherEntry> = Vec::new();

    // 1. Matching chats across ALL accounts (when in All mode)
    if tab == 0 {
        for acc in &app.accounts {
            let acc_col = acc.color();
            for chat in &acc.chats {
                let dname = chat.display_name();
                let name_match = q.is_empty()
                    || dname.to_lowercase().contains(&q)
                    || chat.name.to_lowercase().contains(&q)
                    || chat.phone.to_lowercase().contains(&q)
                    || acc.name.to_lowercase().contains(&q);
                if name_match {
                    let preview = chat.last_preview();
                    let sub = if preview.is_empty() {
                        format!("{} · {}", acc.name, acc.provider.short_label())
                    } else {
                        format!("{} · {}", acc.name, preview)
                    };
                    let badge = if chat.unread_count > 0 {
                        format!("{} unread", chat.unread_count)
                    } else {
                        chat.last_time.clone()
                    };
                    entries.push(SwitcherEntry {
                        title: dname.to_owned(),
                        subtitle: sub,
                        badge,
                        dot_color: acc_col,
                        action: SwitcherAction::JumpChat {
                            account_id: acc.id,
                            chat_id: chat.id,
                        },
                    });
                }
            }
        }
    }

    // 2. Global message search across ALL chats & accounts with exact jump-to-message!
    let min_msg_len = match tab {
        0 => 2,
        1 => 1,
        _ => 0,
    };
    let active_search = crate::search::is_active(&parsed_q, tab_filter);
    if active_search && (tab >= 2 || q.len() >= min_msg_len) {
        let mut msg_hits = 0usize;
        'acc_loop: for acc in &app.accounts {
            let acc_col = acc.color();
            for chat in &acc.chats {
                let mut per_chat_hits = 0usize;
                for m in chat.messages.iter().rev() {
                    if crate::search::message_matches(m, &parsed_q, tab_filter) {
                        let snippet: String = if !m.body.is_empty() {
                            m.body.replace('\n', " ").chars().take(78).collect()
                        } else if let Some(att) = &m.attachment {
                            format!("File: {}", att.filename)
                        } else if m.voice_note.is_some() {
                            "Voice message".to_owned()
                        } else if let Some(p) = &m.poll {
                            format!("Poll: {}", p.question)
                        } else if let Some(cap) = &m.media_caption {
                            cap.clone()
                        } else {
                            "Media message".to_owned()
                        };
                        entries.push(SwitcherEntry {
                            title: format!("{}  in  {}", m.sender, chat.display_name()),
                            subtitle: format!("{} · {}", acc.name, snippet),
                            badge: m.timestamp.clone(),
                            dot_color: acc_col,
                            action: SwitcherAction::JumpMessage {
                                account_id: acc.id,
                                chat_id: chat.id,
                                msg_id: m.id,
                            },
                        });
                        msg_hits += 1;
                        per_chat_hits += 1;
                        if msg_hits >= 40 {
                            break 'acc_loop;
                        }
                        if per_chat_hits >= 5 {
                            break;
                        }
                    }
                }
            }
        }
    }

    // 3. Matching accounts & quick commands (when in All mode)
    if tab == 0 {
        for acc in &app.accounts {
            if q.is_empty()
                || acc.name.to_lowercase().contains(&q)
                || acc.provider.label().to_lowercase().contains(&q)
            {
                entries.push(SwitcherEntry {
                    title: format!("Switch to {}", acc.name),
                    subtitle: acc.provider.label().to_owned(),
                    badge: "Account".to_owned(),
                    dot_color: acc.color(),
                    action: SwitcherAction::JumpAccount { account_id: acc.id },
                });
            }
        }

        let commands = [
            (
                "Add New Account",
                "WhatsApp, Teams, Telegram, Discord, Slack, iMessage & more",
                "Ctrl+U",
                SwitcherAction::AddAccount,
            ),
            (
                "Accounts Overview Grid",
                "Monitor all isolated accounts side-by-side",
                "View",
                SwitcherAction::AccountsGrid,
            ),
            (
                "Open Settings",
                "Appearance, Notifications, Tray, Downloads & About",
                "Ctrl+P",
                SwitcherAction::OpenSettings,
            ),
            (
                "Lock OnyxHub Now",
                "Hide all chats and web apps behind your passcode",
                "Ctrl+L",
                SwitcherAction::LockWindow,
            ),
            (
                "Toggle Privacy Blur Mode",
                "Obscure chat names and messages until hovered",
                "Ctrl+B",
                SwitcherAction::TogglePrivacyBlur,
            ),
            (
                "All Starred Messages",
                "Browse and jump to every starred message across chats",
                "Starred",
                SwitcherAction::OpenStarred,
            ),
            (
                "Unified Unread Inbox",
                "View unread chats from all WhatsApp accounts in one list",
                "Ctrl+I",
                SwitcherAction::OpenUnifiedInbox,
            ),
            (
                "Cycle Theme (Obsidian / OLED / Daylight)",
                "Switch color mode immediately",
                "Theme",
                SwitcherAction::ToggleTheme,
            ),
            (
                "Toggle Do Not Disturb",
                "Silence or restore notifications and sounds",
                "DND",
                SwitcherAction::ToggleDnd,
            ),
            (
                "Saved Messages (Note to Self)",
                "Open your private scratchpad & saved notes chat",
                "Notes",
                SwitcherAction::OpenSavedMessages,
            ),
            (
                "Scheduled Messages & Reminders",
                "View, send now, or cancel queued sends and follow-ups",
                "Queue",
                SwitcherAction::OpenScheduled,
            ),
            (
                "Toggle Focus / Zen Mode",
                "Hide account rail and sidebar for distraction-free chat",
                "Ctrl+Shift+F",
                SwitcherAction::ToggleFocusMode,
            ),
            (
                "Toggle Unified Chat (All-in-One)",
                "Switch between Beeper-style unified inbox and per-account sidebar",
                "Unified",
                SwitcherAction::ToggleUnifiedChat,
            ),
            (
                "Mark All Chats Read",
                "Clear all unread badges across accounts",
                "Read",
                SwitcherAction::MarkAllRead,
            ),
            (
                "Check for Updates on GitHub",
                "Check bariscetinbc/onyxhub for new releases",
                "Update",
                SwitcherAction::CheckUpdates,
            ),
        ];
        for (title, sub, badge, action) in commands {
            if q.is_empty() || title.to_lowercase().contains(&q) || sub.to_lowercase().contains(&q)
            {
                entries.push(SwitcherEntry {
                    title: title.to_owned(),
                    subtitle: sub.to_owned(),
                    badge: badge.to_owned(),
                    dot_color: palette.accent,
                    action,
                });
            }
        }
    }

    if entries.is_empty() {
        app.quick_switcher_selected = 0;
    } else if app.quick_switcher_selected >= entries.len() {
        app.quick_switcher_selected = entries.len() - 1;
    }

    let down_pressed = ctx.input(|i| i.key_pressed(egui::Key::ArrowDown));
    let up_pressed = ctx.input(|i| i.key_pressed(egui::Key::ArrowUp));
    let enter_pressed = ctx.input(|i| i.key_pressed(egui::Key::Enter));
    if down_pressed && !entries.is_empty() {
        app.quick_switcher_selected = (app.quick_switcher_selected + 1) % entries.len();
    }
    if up_pressed && !entries.is_empty() {
        app.quick_switcher_selected = if app.quick_switcher_selected == 0 {
            entries.len() - 1
        } else {
            app.quick_switcher_selected - 1
        };
    }

    let mut chosen: Option<usize> = None;
    let mut close_requested = false;

    egui::Area::new(egui::Id::unique("obsidian-quick-switcher"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (bg_rect, bg_resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                bg_rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(4, 7, 10, 175),
            );
            let (safe_top, _) = crate::android_bridge::safe_insets_dp(ctx.pixels_per_point());
            let card_w = 540.0_f32.min(screen.width() - 24.0).max(260.0);
            let card_h = 430.0_f32
                .min(screen.height() - safe_top - 48.0)
                .max(220.0);
            let card_rect = egui::Rect::from_center_size(
                pos2(
                    screen.center().x,
                    (screen.top() + safe_top + card_h * 0.5 + 18.0).min(screen.center().y),
                ),
                vec2(card_w, card_h),
            );
            if bg_resp.clicked() {
                if let Some(pos) = bg_resp.interact_pointer_pos() {
                    if !card_rect.contains(pos) {
                        close_requested = true;
                    }
                }
            }

            ui.scope_builder(egui::UiBuilder::new().max_rect(card_rect), |ui| {
                Frame::new()
                    .fill(palette.panel)
                    .stroke(Stroke::new(1.2, palette.outline_strong))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(14))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 16],
                        blur: 44,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, 150),
                    })
                    .show(ui, |ui| {
                        let qs_inner_w = (card_w - 28.0).max(200.0);
                        ui.set_width(qs_inner_w);
                        ui.set_max_width(qs_inner_w);
                        ui.horizontal(|ui| {
                            let (ic_r, _) =
                                ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                            paint_icon(
                                ui.painter(),
                                ic_r.shrink(3.0),
                                Icon::Search,
                                palette.accent,
                            );
                            let resp = ui.add(
                                TextEdit::singleline(&mut app.quick_switcher_query)
                                    .frame(Frame::NONE)
                                    .desired_width(ui.available_width() - 56.0)
                                    .font(FontId::proportional(15.0))
                                    .hint_text("Jump to any chat, message, account, or command…"),
                            );
                            resp.request_focus();
                            ui.label(RichText::new("ESC").size(10.0).strong().color(palette.dim));
                        });
                        ui.add_space(4.0);
                        ScrollArea::horizontal()
                            .id_salt("quick-switcher-filter-tabs")
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    for (t_idx, label) in [
                                        (0usize, "All"),
                                        (1, "Messages"),
                                        (2, "Media"),
                                        (3, "Links"),
                                        (4, "Files"),
                                        (5, "Starred"),
                                    ] {
                                        let active = app.quick_switcher_tab == t_idx;
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(label)
                                                        .size(11.0)
                                                        .strong()
                                                        .color(if active {
                                                            palette.on_accent
                                                        } else {
                                                            palette.secondary
                                                        }),
                                                )
                                                .fill(if active {
                                                    palette.accent
                                                } else {
                                                    palette.surface
                                                })
                                                .corner_radius(CornerRadius::same(7)),
                                            )
                                            .clicked()
                                        {
                                            app.quick_switcher_tab = t_idx;
                                            app.quick_switcher_selected = 0;
                                        }
                                    }
                                });
                            });
                        if app.quick_switcher_tab == 1 && q.is_empty() {
                            ui.label(
                                RichText::new(
                                    "Try operators: from:name has:photo has:file has:link has:voice is:starred",
                                )
                                .size(10.5)
                                .color(palette.dim),
                            );
                        }
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(6.0);

                        ScrollArea::vertical()
                            .id_salt("quick-switcher-results")
                            .max_height((card_h - 118.0).max(120.0))
                            .show(ui, |ui| {
                                if entries.is_empty() {
                                    ui.add_space(20.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new(
                                                "No matching chats, messages, or commands",
                                            )
                                            .size(13.0)
                                            .color(palette.secondary),
                                        );
                                    });
                                } else {
                                    for (idx, item) in entries.iter().enumerate() {
                                        let is_sel = idx == app.quick_switcher_selected;
                                        let bg = if is_sel {
                                            palette.surface_active
                                        } else {
                                            Color32::TRANSPARENT
                                        };
                                        let row = Frame::new()
                                            .fill(bg)
                                            .stroke(Stroke::new(
                                                1.0,
                                                if is_sel {
                                                    palette.accent
                                                } else {
                                                    Color32::TRANSPARENT
                                                },
                                            ))
                                            .corner_radius(CornerRadius::same(9))
                                            .inner_margin(Margin::symmetric(10, 7))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    let (dr, _) = ui.allocate_exact_size(
                                                        vec2(10.0, 10.0),
                                                        Sense::hover(),
                                                    );
                                                    ui.painter().circle_filled(
                                                        dr.center(),
                                                        4.5,
                                                        item.dot_color,
                                                    );
                                                    ui.vertical(|ui| {
                                                        ui.spacing_mut().item_spacing.y = 1.0;
                                                        ui.label(
                                                            RichText::new(&item.title)
                                                                .size(13.0)
                                                                .strong()
                                                                .color(palette.text),
                                                        );
                                                        ui.label(
                                                            RichText::new(&item.subtitle)
                                                                .size(11.2)
                                                                .color(palette.secondary),
                                                        );
                                                    });
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            if !item.badge.is_empty() {
                                                                ui.label(
                                                                    RichText::new(&item.badge)
                                                                        .size(10.5)
                                                                        .color(palette.accent),
                                                                );
                                                            }
                                                        },
                                                    );
                                                });
                                            })
                                            .response
                                            .interact(Sense::click());
                                        if row.hovered() {
                                            app.quick_switcher_selected = idx;
                                            ui.ctx()
                                                .set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        if row.clicked() {
                                            chosen = Some(idx);
                                        }
                                        ui.add_space(2.0);
                                    }
                                }
                            });
                    });
            });
        });

    if enter_pressed && !entries.is_empty() && chosen.is_none() {
        chosen = Some(app.quick_switcher_selected);
    }

    if close_requested {
        app.quick_switcher_open = false;
        app.quick_switcher_query.clear();
        return;
    }

    if let Some(idx) = chosen {
        if let Some(entry) = entries.into_iter().nth(idx) {
            app.quick_switcher_open = false;
            app.quick_switcher_query.clear();
            match entry.action {
                SwitcherAction::JumpChat {
                    account_id,
                    chat_id,
                } => app.jump_to_account_chat(account_id, Some(chat_id)),
                SwitcherAction::JumpMessage {
                    account_id,
                    chat_id,
                    msg_id,
                } => app.jump_to_account_chat_msg(account_id, chat_id, msg_id),
                SwitcherAction::JumpAccount { account_id } => {
                    app.jump_to_account_chat(account_id, None)
                }
                SwitcherAction::AddAccount => app.open_new_account_modal(),
                SwitcherAction::AccountsGrid => app.set_view(MainView::AccountsGrid),
                SwitcherAction::OpenSettings => app.set_view(MainView::Settings),
                SwitcherAction::LockWindow => app.lock_now(),
                SwitcherAction::TogglePrivacyBlur => {
                    app.settings.privacy_blur = !app.settings.privacy_blur;
                    app.dirty = true;
                }
                SwitcherAction::OpenStarred => {
                    app.starred_view_open = true;
                    app.starred_query.clear();
                }
                SwitcherAction::OpenUnifiedInbox => {
                    app.unified_inbox_open = true;
                }
                SwitcherAction::ToggleTheme => {
                    app.settings.theme = match app.settings.theme {
                        crate::theme::ThemeMode::Obsidian => crate::theme::ThemeMode::PitchOled,
                        crate::theme::ThemeMode::PitchOled => crate::theme::ThemeMode::SlateDark,
                        crate::theme::ThemeMode::SlateDark => crate::theme::ThemeMode::Light,
                        crate::theme::ThemeMode::Light | crate::theme::ThemeMode::System => {
                            crate::theme::ThemeMode::Obsidian
                        }
                    };
                    app.dirty = true;
                }
                SwitcherAction::ToggleDnd => {
                    app.settings.global_mute = !app.settings.global_mute;
                    app.dirty = true;
                }
                SwitcherAction::CheckUpdates => app.check_for_updates(true),
                SwitcherAction::OpenSavedMessages => app.open_or_create_saved_messages(),
                SwitcherAction::OpenScheduled => app.scheduled_modal_open = true,
                SwitcherAction::ToggleFocusMode => app.toggle_focus_mode(),
                SwitcherAction::ToggleUnifiedChat => {
                    app.set_unified_chat(!app.settings.unified_chat);
                }
                SwitcherAction::MarkAllRead => app.mark_all_chats_read_all_accounts(),
            }
        }
    }
}

#[derive(Clone)]
struct GalleryEntry {
    msg_id: u64,
    path: String,
    caption: String,
    sender: String,
    timestamp: String,
    is_video: bool,
    wa_id: Option<String>,
    spec: Option<crate::model::MediaDownloadSpec>,
}

/// Full-window Scrollable Photo & Video Media Gallery Lightbox
/// Supports Left/Right arrows, mouse-wheel scrolling, clickable thumbnail filmstrip,
/// Play Video (with auto-download), Save to Downloads, and Open Externally.
fn show_image_lightbox(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    let Some(lb_snapshot) = app.lightbox_image.clone() else {
        return;
    };

    let (chat_jid, items): (String, Vec<GalleryEntry>) = app
        .accounts
        .iter()
        .find(|a| a.id == lb_snapshot.account_id)
        .and_then(|a| a.chats.iter().find(|c| c.id == lb_snapshot.chat_id))
        .map(|chat| {
            let jid = chat.wa_jid.clone().unwrap_or_default();
            let list = chat
                .messages
                .iter()
                .filter(|m| crate::app::is_gallery_media(m))
                .map(|m| {
                    let is_video = crate::app::is_message_video(m);
                    let caption = m
                        .media_caption
                        .clone()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| if is_video { "Video" } else { "Photo" }.to_owned());
                    let sender = if m.outgoing {
                        "You".to_owned()
                    } else if !m.sender.trim().is_empty() {
                        m.sender.clone()
                    } else {
                        chat.name.clone()
                    };
                    GalleryEntry {
                        msg_id: m.id,
                        path: m.media_path.clone().unwrap_or_default(),
                        caption,
                        sender,
                        timestamp: m.timestamp.clone(),
                        is_video,
                        wa_id: m.wa_id.clone(),
                        spec: m.media_spec.clone(),
                    }
                })
                .collect();
            (jid, list)
        })
        .unwrap_or_default();

    if items.is_empty() {
        app.lightbox_image = None;
        return;
    }

    let current_idx = items
        .iter()
        .position(|it| it.msg_id == lb_snapshot.msg_id)
        .unwrap_or(items.len() - 1);
    let total = items.len();
    let current = items[current_idx].clone();

    let path_exists = !current.path.is_empty() && std::path::Path::new(&current.path).is_file();

    // Auto-request full-res photo when viewing a thumbnail, deleted file, or uncached image
    if !current.is_video && (!path_exists || current.path.contains("_thumb_")) {
        if let (Some(wid), Some(spec)) = (current.wa_id.clone(), current.spec.clone()) {
            let need_req = app
                .lightbox_image
                .as_mut()
                .is_some_and(|lb| lb.requested_wa_ids.insert(wid.clone()));
            if need_req {
                app.request_media_download(
                    lb_snapshot.account_id,
                    chat_jid.clone(),
                    wid,
                    spec,
                    false,
                    false,
                );
            }
        }
    }

    let main_tex = if current.path.is_empty() {
        None
    } else {
        app.media_texture(ctx, &current.path)
    };

    // Preload textures for thumbnail filmstrip (cap near window to stay fast on huge chats)
    let strip_textures: Vec<Option<egui::TextureHandle>> = items
        .iter()
        .enumerate()
        .map(|(i, it)| {
            if !it.path.is_empty() && i.abs_diff(current_idx) <= 40 {
                app.media_texture(ctx, &it.path)
            } else {
                None
            }
        })
        .collect();

    let is_video_ready = current.is_video
        && !current.path.is_empty()
        && crate::app::is_video_path(&current.path)
        && std::path::Path::new(&current.path).is_file();
    let is_video_downloading = current.is_video
        && current.wa_id.is_some()
        && app.pending_open_video_wa_id.as_deref() == current.wa_id.as_deref();

    let screen = ctx.content_rect();
    let mut close_now = false;
    let mut save_copy = false;
    let mut play_video = false;
    let mut open_externally = false;
    let mut next_idx: Option<usize> = None;
    let need_center_strip = lb_snapshot.centered_msg_id != Some(current.msg_id);
    let mut did_center_strip = false;

    // Keyboard navigation (Left/Right arrows, PageUp/PageDown)
    if total > 1 && !ctx.egui_wants_keyboard_input() {
        let (prev_key, next_key) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::PageUp),
                i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::PageDown),
            )
        });
        if prev_key && current_idx > 0 {
            next_idx = Some(current_idx - 1);
        } else if next_key && current_idx + 1 < total {
            next_idx = Some(current_idx + 1);
        }
    }

    let is_mobile = cfg!(target_os = "android") || screen.width() < 680.0;
    let (safe_top, safe_bottom) = crate::android_bridge::safe_insets_dp(ctx.pixels_per_point());

    egui::Area::new(egui::Id::unique("obsidian-image-lightbox"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (bg_r, bg_resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                bg_r,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(3, 5, 8, if is_mobile { 248 } else { 232 }),
            );
            let card_r = if is_mobile {
                egui::Rect::from_min_max(
                    pos2(screen.left(), screen.top() + safe_top),
                    pos2(screen.right(), screen.bottom() - safe_bottom),
                )
            } else {
                let card_w = (screen.width() - 48.0).clamp(320.0, 1080.0);
                let card_h = (screen.height() - 48.0).clamp(300.0, 820.0);
                egui::Rect::from_center_size(screen.center(), vec2(card_w, card_h))
            };
            if bg_resp.clicked() {
                if let Some(pos) = bg_resp.interact_pointer_pos() {
                    if !card_r.contains(pos) {
                        close_now = true;
                    }
                }
            }

            let pad_x: i8 = if is_mobile { 10 } else { 14 };
            let pad_y: i8 = if is_mobile { 8 } else { 14 };
            ui.scope_builder(egui::UiBuilder::new().max_rect(card_r), |ui| {
                Frame::new()
                    .fill(palette.panel)
                    .stroke(if is_mobile {
                        Stroke::NONE
                    } else {
                        Stroke::new(1.0, palette.outline_strong)
                    })
                    .corner_radius(CornerRadius::same(if is_mobile { 0 } else { 16 }))
                    .inner_margin(Margin::symmetric(pad_x, pad_y))
                    .show(ui, |ui| {
                        let inner_w = (card_r.width() - (pad_x as f32) * 2.0).max(200.0);
                        ui.set_width(inner_w);
                        ui.set_max_width(inner_w);

                        // Top bar: mobile uses a clean 2-row header; desktop uses a single row
                        if is_mobile {
                            ui.horizontal(|ui| {
                                if icon_button(
                                    ui,
                                    palette,
                                    Icon::ArrowLeft,
                                    36.0,
                                    false,
                                    "Back to chat",
                                )
                                .clicked()
                                {
                                    close_now = true;
                                }
                                let right_reserve = if total > 1 { 110.0 } else { 46.0 };
                                let text_w = (inner_w - 44.0 - right_reserve).max(90.0);
                                ui.allocate_ui_with_layout(
                                    vec2(text_w, 0.0),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_max_width(text_w);
                                        ui.spacing_mut().item_spacing.y = 1.0;
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&current.caption)
                                                    .size(13.5)
                                                    .strong()
                                                    .color(palette.text),
                                            )
                                            .truncate(),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!(
                                                    "{} · {}",
                                                    current.sender, current.timestamp
                                                ))
                                                .size(11.0)
                                                .color(palette.secondary),
                                            )
                                            .truncate(),
                                        );
                                    },
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if icon_button(
                                            ui,
                                            palette,
                                            Icon::Close,
                                            34.0,
                                            false,
                                            "Close",
                                        )
                                        .clicked()
                                        {
                                            close_now = true;
                                        }
                                        if total > 1 {
                                            Frame::new()
                                                .fill(Color32::from_rgba_unmultiplied(
                                                    0, 168, 132, 34,
                                                ))
                                                .stroke(Stroke::new(
                                                    1.0,
                                                    Color32::from_rgba_unmultiplied(
                                                        0, 168, 132, 110,
                                                    ),
                                                ))
                                                .corner_radius(CornerRadius::same(8))
                                                .inner_margin(Margin::symmetric(7, 3))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{}/{}",
                                                            current_idx + 1,
                                                            total
                                                        ))
                                                        .size(11.0)
                                                        .strong()
                                                        .color(palette.accent),
                                                    );
                                                });
                                        }
                                    },
                                );
                            });
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                                if current.is_video {
                                    let play_lbl = if is_video_downloading {
                                        "Downloading…"
                                    } else if is_video_ready {
                                        "Play"
                                    } else {
                                        "Download & Play"
                                    };
                                    if ui
                                        .add_enabled(
                                            !is_video_downloading,
                                            egui::Button::new(
                                                RichText::new(play_lbl)
                                                    .size(12.0)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(palette.accent)
                                            .corner_radius(CornerRadius::same(8)),
                                        )
                                        .clicked()
                                    {
                                        play_video = true;
                                    }
                                } else if !current.path.is_empty() && ui.button("Open").clicked() {
                                    open_externally = true;
                                }
                                if (!current.path.is_empty() || current.spec.is_some())
                                    && ui.button("Save").clicked()
                                {
                                    save_copy = true;
                                }
                                if main_tex.is_some() && !current.is_video {
                                    if ui.button("-").clicked() {
                                        if let Some(lb) = app.lightbox_image.as_mut() {
                                            lb.zoom = (lb.zoom / 1.25).clamp(1.0, 5.0);
                                            if lb.zoom <= 1.01 {
                                                lb.zoom = 1.0;
                                                lb.pan = [0.0, 0.0];
                                            }
                                        }
                                    }
                                    let zoom_pct = (lb_snapshot.zoom * 100.0).round() as i32;
                                    if ui.button(format!("{zoom_pct}%")).clicked() {
                                        if let Some(lb) = app.lightbox_image.as_mut() {
                                            lb.zoom = 1.0;
                                            lb.pan = [0.0, 0.0];
                                        }
                                    }
                                    if ui.button("+").clicked() {
                                        if let Some(lb) = app.lightbox_image.as_mut() {
                                            lb.zoom = (lb.zoom * 1.25).clamp(1.0, 5.0);
                                        }
                                    }
                                }
                            });
                        } else {
                            ui.horizontal(|ui| {
                                if total > 1 {
                                    Frame::new()
                                        .fill(Color32::from_rgba_unmultiplied(0, 168, 132, 34))
                                        .stroke(Stroke::new(
                                            1.0,
                                            Color32::from_rgba_unmultiplied(0, 168, 132, 110),
                                        ))
                                        .corner_radius(CornerRadius::same(8))
                                        .inner_margin(Margin::symmetric(8, 3))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} / {}",
                                                    current_idx + 1,
                                                    total
                                                ))
                                                .size(11.5)
                                                .strong()
                                                .color(palette.accent),
                                            );
                                        });
                                }
                                if current.is_video {
                                    Frame::new()
                                        .fill(Color32::from_rgba_unmultiplied(98, 100, 167, 45))
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(Margin::symmetric(6, 2))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new("VIDEO")
                                                    .size(10.0)
                                                    .strong()
                                                    .color(palette.text),
                                            );
                                        });
                                }
                                let desktop_text_w = (inner_w - 430.0).max(120.0);
                                ui.allocate_ui_with_layout(
                                    vec2(desktop_text_w, 0.0),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_max_width(desktop_text_w);
                                        ui.spacing_mut().item_spacing.y = 1.0;
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&current.caption)
                                                    .size(13.5)
                                                    .strong()
                                                    .color(palette.text),
                                            )
                                            .truncate(),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!(
                                                    "{}  ·  {}",
                                                    current.sender, current.timestamp
                                                ))
                                                .size(11.0)
                                                .color(palette.secondary),
                                            )
                                            .truncate(),
                                        );
                                    },
                                );

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if icon_button(
                                            ui,
                                            palette,
                                            Icon::Close,
                                            26.0,
                                            false,
                                            "Close (Esc)",
                                        )
                                        .clicked()
                                        {
                                            close_now = true;
                                        }
                                        if current.is_video {
                                            let play_lbl = if is_video_downloading {
                                                "Downloading…"
                                            } else if is_video_ready {
                                                "Play Video"
                                            } else {
                                                "Download & Play"
                                            };
                                            if ui
                                                .add_enabled(
                                                    !is_video_downloading,
                                                    egui::Button::new(
                                                        RichText::new(play_lbl)
                                                            .size(12.0)
                                                            .strong()
                                                            .color(Color32::WHITE),
                                                    )
                                                    .fill(palette.accent)
                                                    .corner_radius(CornerRadius::same(8)),
                                                )
                                                .clicked()
                                            {
                                                play_video = true;
                                            }
                                        } else if !current.path.is_empty()
                                            && ui.button("Open Externally").clicked()
                                        {
                                            open_externally = true;
                                        }
                                        if (!current.path.is_empty() || current.spec.is_some())
                                            && ui.button("Save to Downloads").clicked()
                                        {
                                            save_copy = true;
                                        }
                                        if main_tex.is_some() && !current.is_video {
                                            if ui
                                                .button("+")
                                                .on_hover_text("Zoom in (Ctrl + Scroll or Ctrl +)")
                                                .clicked()
                                            {
                                                if let Some(lb) = app.lightbox_image.as_mut() {
                                                    lb.zoom = (lb.zoom * 1.25).clamp(1.0, 5.0);
                                                }
                                            }
                                            let zoom_pct =
                                                (lb_snapshot.zoom * 100.0).round() as i32;
                                            if ui
                                                .button(format!("{zoom_pct}%"))
                                                .on_hover_text(
                                                    "Reset zoom (Ctrl + 0 or double-click)",
                                                )
                                                .clicked()
                                            {
                                                if let Some(lb) = app.lightbox_image.as_mut() {
                                                    lb.zoom = 1.0;
                                                    lb.pan = [0.0, 0.0];
                                                }
                                            }
                                            if ui
                                                .button("-")
                                                .on_hover_text("Zoom out (Ctrl + Scroll or Ctrl -)")
                                                .clicked()
                                            {
                                                if let Some(lb) = app.lightbox_image.as_mut() {
                                                    lb.zoom = (lb.zoom / 1.25).clamp(1.0, 5.0);
                                                    if lb.zoom <= 1.01 {
                                                        lb.zoom = 1.0;
                                                        lb.pan = [0.0, 0.0];
                                                    }
                                                }
                                            }
                                        }
                                    },
                                );
                            });
                        }

                        ui.add_space(6.0);

                        let filmstrip_h = if total > 1 { 70.0 } else { 0.0 };
                        let stage_h = (ui.available_height() - filmstrip_h - 6.0).max(140.0);
                        let stage_w = ui.available_width();
                        let (stage_r, stage_resp) =
                            ui.allocate_exact_size(vec2(stage_w, stage_h), Sense::click_and_drag());

                        // Dark recessed stage canvas
                        ui.painter().rect_filled(
                            stage_r,
                            CornerRadius::same(if is_mobile { 10 } else { 12 }),
                            Color32::from_rgb(0x07, 0x0c, 0x10),
                        );

                        // Inner media rect (full-width on mobile; leaves arrow margin on desktop)
                        let arrow_pad = if is_mobile {
                            6.0
                        } else if total > 1 {
                            54.0
                        } else {
                            12.0
                        };
                        let media_box =
                            stage_r.shrink2(vec2(arrow_pad, if is_mobile { 6.0 } else { 12.0 }));

                        // Handle Ctrl+Scroll / trackpad pinch zoom, drag-to-pan, double-click zoom,
                        // and plain mouse-wheel scrolling between photos/videos.
                        let pointer_pos = ctx.input(|i| i.pointer.hover_pos());
                        let pointer_over_stage = pointer_pos.is_some_and(|p| stage_r.contains(p));
                        if pointer_over_stage {
                            let (zoom_delta, smooth_delta, ctrl_held, now) = ctx.input(|i| {
                                (
                                    i.zoom_delta(),
                                    i.smooth_scroll_delta,
                                    i.modifiers.ctrl || i.modifiers.command,
                                    i.time,
                                )
                            });
                            let scroll_zoom_factor = if (zoom_delta - 1.0).abs() > 0.001 {
                                zoom_delta
                            } else if (ctrl_held || total == 1) && smooth_delta.y.abs() > 0.1 {
                                (smooth_delta.y * 0.0045).exp()
                            } else {
                                1.0
                            };

                            if (scroll_zoom_factor - 1.0).abs() > 0.001
                                && main_tex.is_some()
                                && !current.is_video
                            {
                                if let Some(lb) = app.lightbox_image.as_mut() {
                                    let old_zoom = lb.zoom.clamp(1.0, 5.0);
                                    let new_zoom = (old_zoom * scroll_zoom_factor).clamp(1.0, 5.0);
                                    if new_zoom <= 1.01 {
                                        lb.zoom = 1.0;
                                        lb.pan = [0.0, 0.0];
                                    } else {
                                        // Zoom cleanly toward cursor position
                                        let ratio = new_zoom / old_zoom;
                                        if let Some(p) = pointer_pos {
                                            let offset = p - media_box.center();
                                            lb.pan[0] = offset.x - (offset.x - lb.pan[0]) * ratio;
                                            lb.pan[1] = offset.y - (offset.y - lb.pan[1]) * ratio;
                                        }
                                        lb.zoom = new_zoom;
                                    }
                                }
                            } else if !ctrl_held && total > 1 {
                                let primary = if smooth_delta.x.abs() > smooth_delta.y.abs() {
                                    smooth_delta.x
                                } else {
                                    smooth_delta.y
                                };
                                if primary.abs() > 4.0 && now - lb_snapshot.last_scroll_at > 0.16 {
                                    if primary < 0.0 && current_idx + 1 < total {
                                        next_idx = Some(current_idx + 1);
                                    } else if primary > 0.0 && current_idx > 0 {
                                        next_idx = Some(current_idx - 1);
                                    }
                                    if let Some(lb) = app.lightbox_image.as_mut() {
                                        lb.last_scroll_at = now;
                                    }
                                }
                            }
                        }

                        // Double-click toggles 1x <-> 2.25x zoom; drag pans when zoomed in, or swipes on mobile
                        let swipe_id = egui::Id::unique("lb-mobile-swipe-start");
                        let cur_zoom = app.lightbox_image.as_ref().map(|lb| lb.zoom).unwrap_or(1.0);
                        if main_tex.is_some() && !current.is_video && stage_resp.double_clicked() {
                            if let Some(lb) = app.lightbox_image.as_mut() {
                                if lb.zoom > 1.05 {
                                    lb.zoom = 1.0;
                                    lb.pan = [0.0, 0.0];
                                } else {
                                    lb.zoom = 2.25;
                                    lb.pan = [0.0, 0.0];
                                }
                            }
                        }
                        if cur_zoom > 1.01 && main_tex.is_some() && !current.is_video {
                            ctx.data_mut(|d| d.remove::<egui::Pos2>(swipe_id));
                            if stage_resp.dragged() {
                                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                                let d = stage_resp.drag_delta();
                                if let Some(lb) = app.lightbox_image.as_mut() {
                                    lb.pan[0] += d.x;
                                    lb.pan[1] += d.y;
                                }
                            } else if stage_resp.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::Grab);
                            }
                        } else if is_mobile {
                            if stage_resp.drag_started() {
                                if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                                    ctx.data_mut(|d| d.insert_temp(swipe_id, pos));
                                }
                            }
                            if stage_resp.drag_stopped() {
                                let start_opt =
                                    ctx.data_mut(|d| d.remove_temp::<egui::Pos2>(swipe_id));
                                let end_opt = ctx.input(|i| i.pointer.interact_pos());
                                if let (Some(start), Some(end)) = (start_opt, end_opt) {
                                    let dx = end.x - start.x;
                                    let dy = end.y - start.y;
                                    if dx <= -48.0
                                        && dy.abs() < 64.0
                                        && total > 1
                                        && current_idx + 1 < total
                                    {
                                        next_idx = Some(current_idx + 1);
                                    } else if dx >= 48.0
                                        && dy.abs() < 64.0
                                        && total > 1
                                        && current_idx > 0
                                    {
                                        next_idx = Some(current_idx - 1);
                                    } else if dy >= 72.0 && dx.abs() < 56.0 {
                                        close_now = true;
                                    }
                                }
                            }
                        }

                        if let Some(t) = main_tex {
                            let ts = t.size_vec2();
                            let max_auto_scale = if is_mobile { 2.0 } else { 1.0 };
                            let base_scale = (media_box.width() / ts.x.max(1.0))
                                .min(media_box.height() / ts.y.max(1.0))
                                .min(max_auto_scale);
                            let (zoom, pan) = app
                                .lightbox_image
                                .as_mut()
                                .map(|lb| {
                                    let z = lb.zoom.clamp(1.0, 5.0);
                                    let disp = ts * (base_scale * z);
                                    let max_x = ((disp.x - stage_r.width()) * 0.5).max(0.0);
                                    let max_y = ((disp.y - stage_r.height()) * 0.5).max(0.0);
                                    lb.pan[0] = lb.pan[0].clamp(-max_x, max_x);
                                    lb.pan[1] = lb.pan[1].clamp(-max_y, max_y);
                                    (z, vec2(lb.pan[0], lb.pan[1]))
                                })
                                .unwrap_or((1.0, vec2(0.0, 0.0)));
                            let disp_size = ts * (base_scale * zoom);
                            let img_r =
                                egui::Rect::from_center_size(media_box.center() + pan, disp_size);
                            let stage_painter = ui.painter().with_clip_rect(stage_r);
                            stage_painter.image(
                                t.id(),
                                img_r,
                                egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        } else if !current.is_video {
                            let failed = (!path_exists && current.spec.is_none())
                                || (path_exists
                                    && app.media_textures.get(&current.path) == Some(&None));
                            ui.painter().text(
                                media_box.center(),
                                Align2::CENTER_CENTER,
                                if failed {
                                    "Image unavailable"
                                } else {
                                    "Loading full-resolution image…"
                                },
                                FontId::proportional(13.5),
                                palette.secondary,
                            );
                        }

                        // Center Play button overlay for Videos
                        if current.is_video {
                            let play_btn_r =
                                egui::Rect::from_center_size(media_box.center(), vec2(68.0, 68.0));
                            let play_resp = ui.interact(
                                play_btn_r,
                                ui.scope_id().with(("lb-play-vid", current.msg_id)),
                                Sense::click(),
                            );
                            let hovered = play_resp.hovered();
                            if hovered {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            ui.painter().circle_filled(
                                play_btn_r.center(),
                                32.0,
                                if hovered {
                                    palette.accent
                                } else {
                                    Color32::from_rgba_unmultiplied(6, 11, 14, 210)
                                },
                            );
                            ui.painter().circle_stroke(
                                play_btn_r.center(),
                                32.0,
                                Stroke::new(2.0, palette.accent),
                            );
                            paint_icon(
                                ui.painter(),
                                egui::Rect::from_center_size(
                                    play_btn_r.center() + vec2(2.0, 0.0),
                                    vec2(28.0, 28.0),
                                ),
                                Icon::Play,
                                Color32::WHITE,
                            );
                            let sub_txt = if is_video_downloading {
                                "Downloading video…"
                            } else if is_video_ready {
                                "Click to play video"
                            } else {
                                "Click to download & play video"
                            };
                            let pill_g = ui.painter().layout_no_wrap(
                                sub_txt.to_owned(),
                                FontId::proportional(11.5),
                                palette.text,
                            );
                            let pill_r = egui::Rect::from_center_size(
                                play_btn_r.center() + vec2(0.0, 50.0),
                                vec2(pill_g.size().x + 20.0, 24.0),
                            );
                            ui.painter().rect_filled(
                                pill_r,
                                CornerRadius::same(12),
                                Color32::from_rgba_unmultiplied(6, 11, 14, 205),
                            );
                            ui.painter().galley(
                                pos2(
                                    pill_r.center().x - pill_g.size().x * 0.5,
                                    pill_r.center().y - pill_g.size().y * 0.5,
                                ),
                                pill_g,
                                palette.text,
                            );
                            if play_resp.clicked() && !is_video_downloading {
                                play_video = true;
                            }
                        }

                        // Floating Left / Right navigation buttons
                        if total > 1 {
                            let prev_enabled = current_idx > 0;
                            let next_enabled = current_idx + 1 < total;
                            let nav_sz = if is_mobile { 32.0 } else { 38.0 };
                            let nav_r = nav_sz * 0.5;
                            let nav_inset = if is_mobile { 22.0 } else { 28.0 };

                            let left_r = egui::Rect::from_center_size(
                                pos2(stage_r.left() + nav_inset, stage_r.center().y),
                                vec2(nav_sz, nav_sz),
                            );
                            let left_resp = ui.interact(
                                left_r,
                                ui.scope_id().with("lb-nav-prev"),
                                Sense::click(),
                            );
                            if prev_enabled && left_resp.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            ui.painter().circle_filled(
                                left_r.center(),
                                nav_r,
                                if !prev_enabled {
                                    Color32::from_rgba_unmultiplied(15, 22, 27, 110)
                                } else if left_resp.hovered() {
                                    palette.accent
                                } else {
                                    Color32::from_rgba_unmultiplied(18, 28, 35, 220)
                                },
                            );
                            ui.painter().circle_stroke(
                                left_r.center(),
                                nav_r,
                                Stroke::new(
                                    1.0,
                                    if prev_enabled {
                                        palette.outline_strong
                                    } else {
                                        palette.outline
                                    },
                                ),
                            );
                            paint_icon(
                                ui.painter(),
                                egui::Rect::from_center_size(left_r.center(), vec2(16.0, 16.0)),
                                Icon::ArrowLeft,
                                if !prev_enabled {
                                    palette.secondary.gamma_multiply(0.45)
                                } else if left_resp.hovered() {
                                    Color32::WHITE
                                } else {
                                    palette.text
                                },
                            );
                            if prev_enabled
                                && left_resp
                                    .on_hover_text("Previous (Left arrow or scroll up)")
                                    .clicked()
                            {
                                next_idx = Some(current_idx - 1);
                            }

                            let right_r = egui::Rect::from_center_size(
                                pos2(stage_r.right() - nav_inset, stage_r.center().y),
                                vec2(nav_sz, nav_sz),
                            );
                            let right_resp = ui.interact(
                                right_r,
                                ui.scope_id().with("lb-nav-next"),
                                Sense::click(),
                            );
                            if next_enabled && right_resp.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            ui.painter().circle_filled(
                                right_r.center(),
                                nav_r,
                                if !next_enabled {
                                    Color32::from_rgba_unmultiplied(15, 22, 27, 110)
                                } else if right_resp.hovered() {
                                    palette.accent
                                } else {
                                    Color32::from_rgba_unmultiplied(18, 28, 35, 220)
                                },
                            );
                            ui.painter().circle_stroke(
                                right_r.center(),
                                nav_r,
                                Stroke::new(
                                    1.0,
                                    if next_enabled {
                                        palette.outline_strong
                                    } else {
                                        palette.outline
                                    },
                                ),
                            );
                            paint_icon(
                                ui.painter(),
                                egui::Rect::from_center_size(right_r.center(), vec2(16.0, 16.0)),
                                Icon::ArrowRight,
                                if !next_enabled {
                                    palette.secondary.gamma_multiply(0.45)
                                } else if right_resp.hovered() {
                                    Color32::WHITE
                                } else {
                                    palette.text
                                },
                            );
                            if next_enabled
                                && right_resp
                                    .on_hover_text("Next (Right arrow or scroll down)")
                                    .clicked()
                            {
                                next_idx = Some(current_idx + 1);
                            }
                        }

                        // Bottom horizontal scrollable thumbnail filmstrip
                        if total > 1 {
                            ui.add_space(8.0);
                            ScrollArea::horizontal()
                                .id_salt(("lb-filmstrip", lb_snapshot.chat_id))
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        for (i, it) in items.iter().enumerate() {
                                            let is_active = i == current_idx;
                                            let (tr, resp) = ui.allocate_exact_size(
                                                vec2(58.0, 58.0),
                                                Sense::click(),
                                            );
                                            if resp.hovered() {
                                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                            }
                                            ui.painter().rect_filled(
                                                tr,
                                                CornerRadius::same(8),
                                                Color32::from_rgb(0x13, 0x1e, 0x24),
                                            );
                                            if let Some(tex) = strip_textures[i].as_ref() {
                                                let ts = tex.size_vec2();
                                                let aspect = ts.x / ts.y.max(1.0);
                                                let uv = if aspect > 1.0 {
                                                    let crop = (1.0 - 1.0 / aspect) * 0.5;
                                                    egui::Rect::from_min_max(
                                                        pos2(crop, 0.0),
                                                        pos2(1.0 - crop, 1.0),
                                                    )
                                                } else {
                                                    let crop = (1.0 - aspect) * 0.5;
                                                    egui::Rect::from_min_max(
                                                        pos2(0.0, crop),
                                                        pos2(1.0, 1.0 - crop),
                                                    )
                                                };
                                                ui.painter().image(
                                                    tex.id(),
                                                    tr.shrink(2.0),
                                                    uv,
                                                    if is_active {
                                                        Color32::WHITE
                                                    } else {
                                                        Color32::from_rgba_unmultiplied(
                                                            255, 255, 255, 190,
                                                        )
                                                    },
                                                );
                                            }
                                            if it.is_video {
                                                ui.painter().circle_filled(
                                                    tr.center(),
                                                    11.0,
                                                    Color32::from_rgba_unmultiplied(6, 11, 14, 195),
                                                );
                                                paint_icon(
                                                    ui.painter(),
                                                    egui::Rect::from_center_size(
                                                        tr.center() + vec2(1.0, 0.0),
                                                        vec2(11.0, 11.0),
                                                    ),
                                                    Icon::Play,
                                                    Color32::WHITE,
                                                );
                                            }
                                            let border_stroke = if is_active {
                                                Stroke::new(2.0, palette.accent)
                                            } else if resp.hovered() {
                                                Stroke::new(1.2, palette.outline_strong)
                                            } else {
                                                Stroke::new(1.0, palette.outline)
                                            };
                                            ui.painter().rect_stroke(
                                                tr,
                                                CornerRadius::same(8),
                                                border_stroke,
                                                StrokeKind::Inside,
                                            );
                                            if is_active && need_center_strip {
                                                resp.scroll_to_me(Some(egui::Align::Center));
                                                did_center_strip = true;
                                            }
                                            if resp.on_hover_text(&it.caption).clicked() {
                                                next_idx = Some(i);
                                            }
                                        }
                                    });
                                });
                        }
                    });
            });
        });

    if did_center_strip {
        if let Some(lb) = app.lightbox_image.as_mut() {
            lb.centered_msg_id = Some(current.msg_id);
        }
    }

    if let Some(target_i) = next_idx {
        if let Some(target) = items.get(target_i) {
            if let Some(lb) = app.lightbox_image.as_mut() {
                lb.msg_id = target.msg_id;
                lb.zoom = 1.0;
                lb.pan = [0.0, 0.0];
            }
        }
    }

    if play_video {
        if is_video_ready {
            crate::desktop_services::open_local_file(std::path::Path::new(&current.path));
        } else if let (Some(wid), Some(spec)) = (current.wa_id.clone(), current.spec.clone()) {
            app.pending_open_video_wa_id = Some(wid.clone());
            app.push_toast(
                "Downloading Video",
                "Fetching video from WhatsApp…".to_owned(),
                "Media",
            );
            app.request_media_download(
                lb_snapshot.account_id,
                chat_jid.clone(),
                wid,
                spec,
                false,
                false,
            );
        } else if !current.path.is_empty() {
            crate::desktop_services::open_local_file(std::path::Path::new(&current.path));
        }
    }

    if open_externally && !current.path.is_empty() {
        crate::desktop_services::open_local_file(std::path::Path::new(&current.path));
    }

    if save_copy {
        let needs_remote_download = (!path_exists
            || current.path.contains("_thumb_")
            || (current.is_video && !is_video_ready))
            && current.wa_id.is_some()
            && current.spec.is_some();
        if needs_remote_download {
            if let (Some(wid), Some(spec)) = (current.wa_id.clone(), current.spec.clone()) {
                app.push_toast(
                    "Saving Media",
                    "Downloading full media to Downloads…".to_owned(),
                    "Downloads",
                );
                app.request_media_download(
                    lb_snapshot.account_id,
                    chat_jid,
                    wid,
                    spec,
                    true,
                    false,
                );
            }
        } else {
            match std::fs::read(&current.path) {
                Ok(bytes) => {
                    let default_name = if current.is_video {
                        "obsidian_video.mp4"
                    } else {
                        "obsidian_photo.jpg"
                    };
                    let fname = std::path::Path::new(&current.path)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(default_name)
                        .to_owned();
                    let raw_dir = app.settings.download_folder.trim();
                    let dir = if raw_dir.is_empty() {
                        crate::model::app_data_dir().join("downloads")
                    } else if let Some(rest) = raw_dir.strip_prefix("~/") {
                        std::env::var_os("HOME")
                            .or_else(|| std::env::var_os("USERPROFILE"))
                            .map(|h| std::path::PathBuf::from(h).join(rest))
                            .unwrap_or_else(|| std::path::PathBuf::from(raw_dir))
                    } else {
                        std::path::PathBuf::from(raw_dir)
                    };
                    if let Err(err) = std::fs::create_dir_all(&dir) {
                        app.push_toast(
                            "Save Failed",
                            format!("Could not create folder: {err}"),
                            "Downloads",
                        );
                    } else {
                        let dest = dir.join(&fname);
                        if let Err(err) = std::fs::write(&dest, &bytes) {
                            app.push_toast(
                                "Save Failed",
                                format!("Could not save file: {err}"),
                                "Downloads",
                            );
                        } else {
                            app.record_download_at(
                                &fname,
                                bytes.len() as u64,
                                &dest.to_string_lossy(),
                            );
                        }
                    }
                }
                Err(err) => {
                    app.push_toast(
                        "Save Failed",
                        format!("Media file could not be read: {err}"),
                        "Downloads",
                    );
                }
            }
        }
    }

    if close_now {
        app.lightbox_image = None;
    }
}

/// Sleek Forward Message picker modal with instant chat search.
fn show_forward_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    let Some((src_chat_id, src_msg_id)) = app.forward_target else {
        return;
    };
    let batch_count = app.multi_forward_msgs.len();
    let preview: String = if batch_count > 1 {
        format!("Forwarding {batch_count} selected messages")
    } else {
        app.active_account()
            .and_then(|a| a.chats.iter().find(|c| c.id == src_chat_id))
            .and_then(|c| c.messages.iter().find(|m| m.id == src_msg_id))
            .map(|m| {
                if !m.body.trim().is_empty() {
                    m.body.chars().take(80).collect()
                } else if let Some(cap) = &m.media_caption {
                    format!("Media: {cap}")
                } else {
                    "Media message".to_owned()
                }
            })
            .unwrap_or_else(|| "Message".to_owned())
    };

    let query = app.forward_query.trim().to_lowercase();
    let targets: Vec<(u64, String, bool)> = app
        .active_account()
        .map(|a| {
            a.chats
                .iter()
                .filter(|c| {
                    query.is_empty()
                        || c.name.to_lowercase().contains(&query)
                        || c.phone.to_lowercase().contains(&query)
                })
                .take(40)
                .map(|c| (c.id, c.name.clone(), c.is_group))
                .collect()
        })
        .unwrap_or_default();

    let mut close_now = false;
    let mut chosen_chat: Option<u64> = None;

    let mut fwd_open = true;
    show_sheet_or_window(
        ctx,
        "Forward Message",
        380.0,
        420.0,
        14,
        14,
        palette.panel,
        palette,
        &mut fwd_open,
        |ui| {
            let is_mobile = cfg!(target_os = "android") || ctx.content_rect().width() < 680.0;
            if !is_mobile {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Forward to…")
                            .size(15.0)
                            .strong()
                            .color(palette.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(ui, palette, Icon::Close, 24.0, false, "Close (Esc)")
                            .clicked()
                        {
                            close_now = true;
                        }
                    });
                });
            }
            ui.add_space(4.0);
            Frame::new()
                .fill(palette.surface)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.label(RichText::new(&preview).size(12.0).color(palette.secondary));
                });
            ui.add_space(8.0);
            ui.add(
                TextEdit::singleline(&mut app.forward_query)
                    .hint_text("Search contacts or groups…")
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(8.0);
            ScrollArea::vertical()
                .id_salt("forward-chat-list")
                .max_height(280.0)
                .show(ui, |ui| {
                    if targets.is_empty() {
                        ui.label(
                            RichText::new("No matching chats found.")
                                .size(12.0)
                                .color(palette.secondary),
                        );
                    }
                    for (cid, cname, is_grp) in &targets {
                        let row_w = ui.available_width();
                        let row_h = if is_mobile { 46.0 } else { 36.0 };
                        let (r, resp) = ui.allocate_exact_size(vec2(row_w, row_h), Sense::click());
                        if resp.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            ui.painter().rect_filled(
                                r,
                                CornerRadius::same(8),
                                palette.surface_hover,
                            );
                        }
                        ui.painter().text(
                            pos2(r.left() + 10.0, r.center().y),
                            Align2::LEFT_CENTER,
                            cname,
                            FontId::proportional(13.0),
                            palette.text,
                        );
                        if *is_grp {
                            ui.painter().text(
                                pos2(r.right() - 10.0, r.center().y),
                                Align2::RIGHT_CENTER,
                                "Group",
                                FontId::proportional(10.5),
                                palette.secondary,
                            );
                        }
                        if resp.clicked() {
                            chosen_chat = Some(*cid);
                        }
                    }
                });
        },
    );
    if !fwd_open {
        close_now = true;
    }

    if let Some(target_cid) = chosen_chat {
        if app.multi_forward_msgs.len() > 1 {
            app.forward_selected_messages(src_chat_id, target_cid);
        } else {
            app.multi_forward_msgs.clear();
            app.forward_message_to_chat(target_cid);
        }
    } else if close_now {
        app.forward_target = None;
        app.multi_forward_msgs.clear();
        app.forward_query.clear();
    }
}

struct StarredItemRow {
    acc_id: u64,
    chat_id: u64,
    msg_id: u64,
    acc_name: String,
    chat_name: String,
    sender: String,
    ts: String,
    body: String,
}

/// Dedicated All Starred Messages browser across every chat and account with jump-to-message.
fn show_starred_messages_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.starred_view_open {
        return;
    }

    let q = app.starred_query.trim().to_lowercase();
    let mut items: Vec<StarredItemRow> = Vec::new();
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
                items.push(StarredItemRow {
                    acc_id: acc.id,
                    chat_id: chat.id,
                    msg_id: m.id,
                    acc_name: acc.name.clone(),
                    chat_name: chat.name.clone(),
                    sender: m.sender.clone(),
                    ts: m.timestamp.clone(),
                    body: text,
                });
            }
        }
    }

    let mut open = true;
    let mut jump_to: Option<(u64, u64, u64)> = None;
    let mut unstar_target: Option<(u64, u64, u64)> = None;

    Window::new("All Starred Messages")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .fixed_size(responsive_modal_size(ctx, 520.0, 480.0))
        .frame(
            Frame::new()
                .fill(palette.overlay)
                .stroke(Stroke::new(1.2, palette.outline_strong))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(16)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    TextEdit::singleline(&mut app.starred_query)
                        .desired_width(ui.available_width())
                        .hint_text("Filter starred messages by text, sender, or chat…"),
                );
            });
            ui.add_space(10.0);

            ScrollArea::vertical()
                .id_salt("starred-messages-scroll")
                .max_height(390.0)
                .show(ui, |ui| {
                    if items.is_empty() {
                        ui.add_space(36.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new("No starred messages yet")
                                    .size(14.0)
                                    .strong()
                                    .color(palette.text),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Right-click any message and choose Star message to save it here.")
                                    .size(12.0)
                                    .color(palette.secondary),
                            );
                        });
                    } else {
                        for item in &items {
                            let row = Frame::new()
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(12, 8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("{}  in  {}", item.sender, item.chat_name))
                                                .size(12.2)
                                                .strong()
                                                .color(palette.text),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .small_button(
                                                        RichText::new("Unstar")
                                                            .size(10.5)
                                                            .color(palette.secondary),
                                                    )
                                                    .clicked()
                                                {
                                                    unstar_target = Some((item.acc_id, item.chat_id, item.msg_id));
                                                }
                                                ui.label(
                                                    RichText::new(format!("{} · {}", item.acc_name, item.ts))
                                                        .size(10.5)
                                                        .color(palette.accent),
                                                );
                                            },
                                        );
                                    });
                                    ui.add_space(4.0);
                                    let prev_w = (ui.available_width() - 4.0).max(160.0);
                                    let (pr, _) = ui.allocate_exact_size(vec2(prev_w, 18.0), Sense::hover());
                                    crate::emoji::paint_singleline_with_emoji(
                                        ui.painter(),
                                        ui.ctx(),
                                        pr.min,
                                        prev_w,
                                        &item.body,
                                        FontId::proportional(12.2),
                                        palette.secondary,
                                    );
                                })
                                .response
                                .interact(Sense::click());
                            if row.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if row.clicked() {
                                jump_to = Some((item.acc_id, item.chat_id, item.msg_id));
                            }
                            ui.add_space(6.0);
                        }
                    }
                });
        });

    if !open {
        app.starred_view_open = false;
    }
    if let Some((aid, cid, mid)) = unstar_target {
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
    if let Some((aid, cid, mid)) = jump_to {
        app.starred_view_open = false;
        app.jump_to_account_chat_msg(aid, cid, mid);
    }
}

struct UnifiedInboxRow {
    acc_id: u64,
    chat_id: u64,
    acc_name: String,
    acc_col: Color32,
    chat_name: String,
    preview: String,
    last_time: String,
    unread_count: usize,
    last_ts: i64,
}

/// Unified Unread Inbox showing all unread conversations across every WhatsApp account in one list.
fn show_unified_inbox_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.unified_inbox_open {
        return;
    }

    let mut rows: Vec<UnifiedInboxRow> = Vec::new();
    for acc in &app.accounts {
        let col = acc.color();
        for chat in &acc.chats {
            if chat.unread_count > 0 && !chat.archived {
                rows.push(UnifiedInboxRow {
                    acc_id: acc.id,
                    chat_id: chat.id,
                    acc_name: acc.name.clone(),
                    acc_col: col,
                    chat_name: chat.name.clone(),
                    preview: chat.last_preview(),
                    last_time: chat.last_time.clone(),
                    unread_count: chat.unread_count,
                    last_ts: chat.last_timestamp_secs,
                });
            }
        }
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.last_ts));

    let mut open = true;
    let mut jump_target: Option<(u64, u64)> = None;
    let mut mark_all = false;

    Window::new("Unified Unread Inbox")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .fixed_size(responsive_modal_size(ctx, 500.0, 460.0))
        .frame(
            Frame::new()
                .fill(palette.overlay)
                .stroke(Stroke::new(1.2, palette.outline_strong))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(16)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{} unread conversation(s) across all accounts", rows.len()))
                        .size(12.2)
                        .color(palette.secondary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !rows.is_empty()
                        && ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Mark All Read")
                                        .size(11.0)
                                        .strong()
                                        .color(palette.on_accent),
                                )
                                .fill(palette.accent)
                                .corner_radius(CornerRadius::same(7)),
                            )
                            .clicked()
                    {
                        mark_all = true;
                    }
                });
            });
            ui.add_space(10.0);

            ScrollArea::vertical()
                .id_salt("unified-inbox-scroll")
                .max_height(380.0)
                .show(ui, |ui| {
                    if rows.is_empty() {
                        ui.add_space(40.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new("You're all caught up!")
                                    .size(14.5)
                                    .strong()
                                    .color(palette.text),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Unread messages from all your WhatsApp accounts will appear here.")
                                    .size(12.0)
                                    .color(palette.secondary),
                            );
                        });
                    } else {
                        for entry in &rows {
                            let row = Frame::new()
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(12, 8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let (dr, _) =
                                            ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                                        ui.painter().circle_filled(dr.center(), 4.5, entry.acc_col);
                                        ui.label(
                                            RichText::new(&entry.chat_name)
                                                .size(13.0)
                                                .strong()
                                                .color(palette.text),
                                        );
                                        ui.label(
                                            RichText::new(&entry.acc_name)
                                                .size(10.5)
                                                .color(palette.dim),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                Frame::new()
                                                    .fill(palette.accent)
                                                    .corner_radius(CornerRadius::same(9))
                                                    .inner_margin(Margin::symmetric(6, 1))
                                                    .show(ui, |ui| {
                                                        ui.label(
                                                            RichText::new(entry.unread_count.to_string())
                                                                .size(10.5)
                                                                .strong()
                                                                .color(palette.on_accent),
                                                        );
                                                    });
                                                ui.label(
                                                    RichText::new(&entry.last_time)
                                                        .size(10.5)
                                                        .color(palette.secondary),
                                                );
                                            },
                                        );
                                    });
                                    ui.add_space(3.0);
                                    let prev_w = (ui.available_width() - 4.0).max(160.0);
                                    let (pr, _) = ui.allocate_exact_size(vec2(prev_w, 18.0), Sense::hover());
                                    crate::emoji::paint_singleline_with_emoji(
                                        ui.painter(),
                                        ui.ctx(),
                                        pr.min,
                                        prev_w,
                                        &entry.preview,
                                        FontId::proportional(12.0),
                                        palette.secondary,
                                    );
                                })
                                .response
                                .interact(Sense::click());
                            if row.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if row.clicked() {
                                jump_target = Some((entry.acc_id, entry.chat_id));
                            }
                            ui.add_space(6.0);
                        }
                    }
                });
        });

    if !open {
        app.unified_inbox_open = false;
    }
    if mark_all {
        app.mark_all_accounts_read();
    }
    if let Some((aid, cid)) = jump_target {
        app.unified_inbox_open = false;
        app.jump_to_account_chat(aid, Some(cid));
    }
}

/// WhatsApp-style Group Message Info popup showing exactly who has Read and Received an outgoing message.
fn show_message_info_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    let Some((chat_id, msg_id)) = app.message_info_target else {
        return;
    };
    let Some((status, expected_others, read_names, delivered_only_names, preview, ts)) =
        app.resolve_message_info(chat_id, msg_id)
    else {
        app.message_info_target = None;
        return;
    };

    let mut open = true;
    show_sheet_or_window(
        ctx,
        "Message Info",
        380.0,
        420.0,
        14,
        16,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            // Message preview card
            Frame::new()
                .fill(palette.bubble_out)
                .stroke(Stroke::new(1.0, palette.bubble_out_border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let short: String = preview.chars().take(120).collect();
                    ui.label(RichText::new(short).size(12.8).color(palette.text));
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{ts} · {}", status.label()))
                                .size(11.0)
                                .color(if status == crate::model::DeliveryStatus::Read {
                                    palette.read
                                } else {
                                    palette.secondary
                                }),
                        );
                    });
                });

            ui.add_space(10.0);
            let total_deliv = read_names.len() + delivered_only_names.len();
            let remaining = expected_others.map(|tot| tot.saturating_sub(total_deliv));

            ScrollArea::vertical()
                .id_salt("msg-info-scroll")
                .max_height(300.0)
                .show(ui, |ui| {
                    let read_hdr = match expected_others {
                        Some(tot) => format!("Read by ({}/{})", read_names.len(), tot),
                        None => format!("Read by ({})", read_names.len()),
                    };
                    ui.label(RichText::new(read_hdr).size(12.0).strong().color(palette.read));
                    ui.add_space(4.0);
                    if read_names.is_empty() {
                        let msg_txt = if delivered_only_names.is_empty()
                            && status == crate::model::DeliveryStatus::Read
                        {
                            "Read by everyone (historical message — WhatsApp only retains per-member lists for recent messages)"
                        } else {
                            "No read receipts yet"
                        };
                        ui.label(RichText::new(msg_txt).size(11.5).color(palette.dim));
                    } else {
                        for (name, sub) in &read_names {
                            ui.label(RichText::new(name).size(12.2).color(palette.text));
                            if let Some(p) = sub {
                                ui.label(RichText::new(p).size(10.5).color(palette.dim));
                            }
                            ui.add_space(3.0);
                        }
                    }

                    ui.add_space(10.0);
                    let deliv_hdr = match expected_others {
                        Some(tot) => format!("Delivered to ({}/{})", total_deliv, tot),
                        None => format!("Delivered to ({})", total_deliv),
                    };
                    ui.label(
                        RichText::new(deliv_hdr)
                            .size(12.0)
                            .strong()
                            .color(palette.accent),
                    );
                    ui.add_space(4.0);
                    if delivered_only_names.is_empty() {
                        let empty_msg = if !read_names.is_empty() {
                            "Everyone who received it has already read it"
                        } else {
                            "Waiting for delivery receipts…"
                        };
                        ui.label(RichText::new(empty_msg).size(11.5).color(palette.dim));
                    } else {
                        for (name, sub) in &delivered_only_names {
                            ui.label(RichText::new(name).size(12.2).color(palette.text));
                            if let Some(p) = sub {
                                ui.label(RichText::new(p).size(10.5).color(palette.dim));
                            }
                            ui.add_space(3.0);
                        }
                    }

                    if let Some(rem) = remaining {
                        if rem > 0 {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!("{rem} remaining not yet delivered"))
                                    .size(11.5)
                                    .color(palette.dim),
                            );
                        }
                    }
                });
        },
    );

    if !open {
        app.message_info_target = None;
    }
}

fn show_poll_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.poll_modal_open {
        return;
    }
    let mut open = true;
    let mut submit = false;
    show_sheet_or_window(
        ctx,
        "Create WhatsApp Poll",
        420.0,
        340.0,
        14,
        18,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(
                RichText::new("Question")
                    .size(12.0)
                    .color(palette.secondary),
            );
            ui.add(
                TextEdit::singleline(&mut app.poll_question_input)
                    .desired_width(ui.available_width())
                    .hint_text("Ask a question…"),
            );
            ui.label(
                RichText::new("Options (one per line, 2–12 options)")
                    .size(12.0)
                    .color(palette.secondary),
            );
            ui.add(
                TextEdit::multiline(&mut app.poll_options_input)
                    .desired_rows(5)
                    .desired_width(ui.available_width())
                    .hint_text("Option 1\nOption 2\nOption 3"),
            );
            ui.checkbox(&mut app.poll_multi_select, "Allow multiple answers");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Send Poll")
                                    .size(12.5)
                                    .strong()
                                    .color(palette.on_accent),
                            )
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        submit = true;
                    }
                    if ui.button("Cancel").clicked() {
                        app.poll_modal_open = false;
                    }
                });
            });
        },
    );
    if submit {
        app.submit_create_poll();
    } else if !open {
        app.poll_modal_open = false;
    }
}

fn show_location_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.location_modal_open {
        return;
    }
    let mut open = true;
    let mut submit = false;
    show_sheet_or_window(
        ctx,
        "Share Location",
        430.0,
        350.0,
        14,
        18,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ui.spacing_mut().item_spacing.y = 7.0;
            ui.label(
                RichText::new("Paste Google Maps Link (optional auto-fill)")
                    .size(11.5)
                    .color(palette.secondary),
            );
            ui.horizontal(|ui| {
                let link_edit = ui.add(
                    TextEdit::singleline(&mut app.location_maps_url_input)
                        .desired_width((ui.available_width() - 88.0).max(120.0))
                        .hint_text("https://maps.google.com/?q=37.7749,-122.4194"),
                );
                if (ui.button("Parse Link").clicked() || link_edit.changed())
                    && !app.location_maps_url_input.trim().is_empty()
                {
                    if let Some((lat, lon)) =
                        crate::desktop_services::parse_maps_coords(&app.location_maps_url_input)
                    {
                        app.location_lat_input = format!("{lat:.6}");
                        app.location_lon_input = format!("{lon:.6}");
                    }
                }
            });
            ui.horizontal(|ui| {
                let half = ((ui.available_width() - 8.0) * 0.5).max(80.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Latitude")
                            .size(11.5)
                            .color(palette.secondary),
                    );
                    ui.add(
                        TextEdit::singleline(&mut app.location_lat_input)
                            .desired_width(half)
                            .hint_text("37.7749"),
                    );
                });
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Longitude")
                            .size(11.5)
                            .color(palette.secondary),
                    );
                    ui.add(
                        TextEdit::singleline(&mut app.location_lon_input)
                            .desired_width(half)
                            .hint_text("-122.4194"),
                    );
                });
            });
            ui.label(
                RichText::new("Place Name (optional)")
                    .size(11.5)
                    .color(palette.secondary),
            );
            ui.add(
                TextEdit::singleline(&mut app.location_name_input)
                    .desired_width(ui.available_width())
                    .hint_text("Coffee Shop"),
            );
            ui.label(
                RichText::new("Address (optional)")
                    .size(11.5)
                    .color(palette.secondary),
            );
            ui.add(
                TextEdit::singleline(&mut app.location_address_input)
                    .desired_width(ui.available_width())
                    .hint_text("123 Market St"),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Send Location")
                                    .size(12.5)
                                    .strong()
                                    .color(palette.on_accent),
                            )
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        submit = true;
                    }
                    if ui.button("Cancel").clicked() {
                        app.location_modal_open = false;
                    }
                });
            });
        },
    );
    if submit {
        app.submit_share_location();
    } else if !open {
        app.location_modal_open = false;
    }
}

fn show_new_group_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.new_group_modal_open {
        return;
    }
    let mut open = true;
    let mut submit = false;
    show_sheet_or_window(
        ctx,
        "Create WhatsApp Group",
        420.0,
        310.0,
        14,
        18,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(
                RichText::new("Group Subject")
                    .size(12.0)
                    .color(palette.secondary),
            );
            ui.add(
                TextEdit::singleline(&mut app.new_group_name_input)
                    .desired_width(ui.available_width())
                    .hint_text("Project Team"),
            );
            ui.label(
                RichText::new("Members (phone numbers separated by comma or newline)")
                    .size(12.0)
                    .color(palette.secondary),
            );
            ui.add(
                TextEdit::multiline(&mut app.new_group_members_input)
                    .desired_rows(4)
                    .desired_width(ui.available_width())
                    .hint_text("+15551234567, +447700900123"),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Create Group")
                                    .size(12.5)
                                    .strong()
                                    .color(palette.on_accent),
                            )
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        submit = true;
                    }
                    if ui.button("Cancel").clicked() {
                        app.new_group_modal_open = false;
                    }
                });
            });
        },
    );
    if submit {
        app.submit_create_group();
    } else if !open {
        app.new_group_modal_open = false;
    }
}

fn show_status_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.status_modal_open {
        return;
    }
    let mut open = true;
    let mut post_now = false;
    let updates = app
        .active_account()
        .map(|a| a.status_updates.clone())
        .unwrap_or_default();

    show_sheet_or_window(
        ctx,
        "WhatsApp Status (Last 48h)",
        480.0,
        490.0,
        14,
        18,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            Frame::new()
                .fill(palette.surface)
                .stroke(Stroke::new(1.0, palette.outline))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Post Text Status")
                            .size(12.0)
                            .strong()
                            .color(palette.accent),
                    );
                    ui.add(
                        TextEdit::multiline(&mut app.status_compose_input)
                            .desired_rows(2)
                            .desired_width(ui.available_width())
                            .hint_text("Share a quick status update with your contacts…"),
                    );
                    ui.horizontal(|ui| {
                        const SWATCHES: [Color32; 5] = [
                            Color32::from_rgb(0x1F, 0x6E, 0x4A),
                            Color32::from_rgb(0x25, 0x4E, 0x80),
                            Color32::from_rgb(0x6B, 0x2D, 0x5C),
                            Color32::from_rgb(0x8C, 0x4A, 0x1F),
                            Color32::from_rgb(0x20, 0x24, 0x2A),
                        ];
                        for (i, col) in SWATCHES.iter().enumerate() {
                            let (r, resp) =
                                ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
                            ui.painter().circle_filled(r.center(), 8.0, *col);
                            if app.status_bg_index == i {
                                ui.painter().circle_stroke(
                                    r.center(),
                                    9.5,
                                    Stroke::new(1.5, palette.accent),
                                );
                            }
                            if resp.clicked() {
                                app.status_bg_index = i;
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Post Status")
                                            .size(12.0)
                                            .strong()
                                            .color(palette.on_accent),
                                    )
                                    .fill(palette.accent)
                                    .corner_radius(CornerRadius::same(7)),
                                )
                                .clicked()
                            {
                                post_now = true;
                            }
                        });
                    });
                });

            ui.label(
                RichText::new(format!("Recent Updates ({})", updates.len()))
                    .size(12.0)
                    .strong()
                    .color(palette.secondary),
            );
            ScrollArea::vertical()
                .id_salt("status-updates-scroll")
                .max_height(ui.available_height().max(110.0))
                .show(ui, |ui| {
                    if updates.is_empty() {
                        ui.label(
                            RichText::new("No recent contact status updates yet.")
                                .size(12.0)
                                .color(palette.dim),
                        );
                    } else {
                        for st in &updates {
                            Frame::new()
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(9))
                                .inner_margin(Margin::same(10))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(&st.sender_name)
                                                .size(12.5)
                                                .strong()
                                                .color(palette.accent),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(&st.timestamp)
                                                        .size(10.5)
                                                        .color(palette.dim),
                                                );
                                            },
                                        );
                                    });
                                    if !st.text.is_empty() {
                                        ui.label(
                                            RichText::new(&st.text).size(12.2).color(palette.text),
                                        );
                                    }
                                    if st.media_path.is_some() {
                                        ui.label(
                                            RichText::new("[Media status]")
                                                .size(11.5)
                                                .color(palette.secondary),
                                        );
                                    }
                                });
                            ui.add_space(5.0);
                        }
                    }
                });
        },
    );

    if post_now {
        app.submit_post_status();
    }
    if !open {
        app.status_modal_open = false;
    }
}

fn show_encrypted_backup_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    let Some(path) = app.pending_encrypted_backup_path.clone() else {
        return;
    };
    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("backup.obsbackup")
        .to_owned();
    let mut open = true;
    let mut unlock = false;
    Window::new("Unlock Encrypted Backup")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .fixed_size(responsive_modal_size(ctx, 380.0, 200.0))
        .frame(
            Frame::new()
                .fill(palette.overlay)
                .stroke(Stroke::new(1.0, palette.outline_strong))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(18)),
        )
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(
                RichText::new(format!("Enter password to decrypt {fname}:"))
                    .size(12.2)
                    .color(palette.secondary),
            );
            let pw = ui.add(
                TextEdit::singleline(&mut app.backup_restore_password_input)
                    .password(true)
                    .desired_width(ui.available_width())
                    .hint_text("Backup password…"),
            );
            let enter = pw.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Unlock & Restore")
                                    .size(12.0)
                                    .strong()
                                    .color(palette.on_accent),
                            )
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                        || enter
                    {
                        unlock = true;
                    }
                    if ui.button("Cancel").clicked() {
                        app.pending_encrypted_backup_path = None;
                        app.backup_restore_password_input.clear();
                    }
                });
            });
        });
    if unlock {
        app.unlock_and_restore_encrypted_backup();
    } else if !open {
        app.pending_encrypted_backup_path = None;
        app.backup_restore_password_input.clear();
    }
}

fn format_countdown_secs(secs_left: i64) -> String {
    if secs_left <= 0 {
        "Due now".to_owned()
    } else if secs_left >= 86_400 {
        format!(
            "in {}d {}h",
            secs_left / 86_400,
            (secs_left % 86_400) / 3600
        )
    } else if secs_left >= 3600 {
        format!("in {}h {}m", secs_left / 3600, (secs_left % 3600) / 60)
    } else {
        format!("in {}m", (secs_left / 60).max(1))
    }
}

fn show_scheduled_reminders_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.scheduled_modal_open {
        return;
    }
    let mut open = app.scheduled_modal_open;
    let now_secs = chrono::Utc::now().timestamp();
    let sched_snap = app.scheduled_messages.clone();
    let rem_snap = app.reminders.clone();
    let mut send_now_id: Option<u64> = None;
    let mut cancel_sched_id: Option<u64> = None;
    let mut cancel_rem_id: Option<u64> = None;
    let mut jump_rem: Option<(u64, u64, u64)> = None;

    show_sheet_or_window(
        ctx,
        "Scheduled Messages & Reminders",
        480.0,
        440.0,
        14,
        16,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            ScrollArea::vertical()
                .id_salt("scheduled-reminders-scroll")
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("Scheduled Messages ({})", sched_snap.len()))
                            .size(13.5)
                            .strong()
                            .color(palette.accent),
                    );
                    ui.add_space(6.0);
                    if sched_snap.is_empty() {
                        ui.label(
                            RichText::new(
                                "No scheduled messages queued. Use the 'Later' button when composing.",
                            )
                            .size(11.8)
                            .color(palette.dim),
                        );
                    } else {
                        for sm in &sched_snap {
                            let when = chrono::Local
                                .timestamp_opt(sm.send_at_secs, 0)
                                .single()
                                .map(|dt| dt.format("%b %d, %H:%M").to_string())
                                .unwrap_or_else(|| "Scheduled".to_owned());
                            let countdown = format_countdown_secs(sm.send_at_secs - now_secs);
                            Frame::new()
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::same(10))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(&sm.chat_name)
                                                .size(13.0)
                                                .strong()
                                                .color(palette.text),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format!("{when} · {countdown}"))
                                                        .size(11.0)
                                                        .color(palette.accent),
                                                );
                                            },
                                        );
                                    });
                                    ui.label(
                                        RichText::new(&sm.body)
                                            .size(12.0)
                                            .color(palette.secondary),
                                    );
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        if ui.small_button("Send Now").clicked() {
                                            send_now_id = Some(sm.id);
                                        }
                                        if ui
                                            .small_button(
                                                RichText::new("Cancel").color(palette.danger),
                                            )
                                            .clicked()
                                        {
                                            cancel_sched_id = Some(sm.id);
                                        }
                                    });
                                });
                            ui.add_space(6.0);
                        }
                    }

                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(format!("Message Reminders ({})", rem_snap.len()))
                            .size(13.5)
                            .strong()
                            .color(palette.accent),
                    );
                    ui.add_space(6.0);
                    if rem_snap.is_empty() {
                        ui.label(
                            RichText::new(
                                "No active reminders. Open any message menu and pick 'Remind me'.",
                            )
                            .size(11.8)
                            .color(palette.dim),
                        );
                    } else {
                        for rm in &rem_snap {
                            let when = chrono::Local
                                .timestamp_opt(rm.remind_at_secs, 0)
                                .single()
                                .map(|dt| dt.format("%b %d, %H:%M").to_string())
                                .unwrap_or_else(|| "Reminder".to_owned());
                            let countdown = format_countdown_secs(rm.remind_at_secs - now_secs);
                            Frame::new()
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::same(10))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("{} · {}", rm.sender, rm.chat_name))
                                                .size(13.0)
                                                .strong()
                                                .color(palette.text),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format!("{when} · {countdown}"))
                                                        .size(11.0)
                                                        .color(palette.accent),
                                                );
                                            },
                                        );
                                    });
                                    ui.label(
                                        RichText::new(&rm.preview)
                                            .size(12.0)
                                            .color(palette.secondary),
                                    );
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        if ui.small_button("Jump to Message").clicked() {
                                            jump_rem = Some((rm.account_id, rm.chat_id, rm.msg_id));
                                        }
                                        if ui
                                            .small_button(
                                                RichText::new("Dismiss").color(palette.danger),
                                            )
                                            .clicked()
                                        {
                                            cancel_rem_id = Some(rm.id);
                                        }
                                    });
                                });
                            ui.add_space(6.0);
                        }
                    }
                });
        },
    );

    app.scheduled_modal_open = open;
    if let Some(id) = send_now_id {
        app.send_scheduled_now(id);
    }
    if let Some(id) = cancel_sched_id {
        app.cancel_scheduled(id);
    }
    if let Some(id) = cancel_rem_id {
        app.cancel_reminder(id);
    }
    if let Some((aid, cid, mid)) = jump_rem {
        app.scheduled_modal_open = false;
        app.jump_to_account_chat_msg(aid, cid, mid);
    }
}

fn show_incoming_share_modal(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    let Some(share) = app.pending_incoming_share.clone() else {
        return;
    };
    let mut open = true;
    let mut picked: Option<(u64, u64)> = None;
    let mut cancel = false;

    show_sheet_or_window(
        ctx,
        "Share to OnyxHub",
        420.0,
        480.0,
        14,
        16,
        palette.overlay,
        palette,
        &mut open,
        |ui| {
            let mut summary = String::new();
            if let Some(p) = &share.file_path {
                let fname = std::path::Path::new(p)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Shared item");
                summary.push_str(&format!("Attachment: {fname}"));
            }
            let t = share.text.trim();
            if !t.is_empty() {
                if !summary.is_empty() {
                    summary.push('\n');
                }
                let preview: String = t.chars().take(120).collect();
                summary.push_str(&preview);
            }
            if summary.is_empty() {
                summary.push_str("Choose a chat to receive this shared item.");
            }
            ui.add(
                egui::Label::new(RichText::new(summary).size(12.0).color(palette.secondary)).wrap(),
            );
            ui.add_space(6.0);
            ui.add(
                TextEdit::singleline(&mut app.share_picker_query)
                    .desired_width(f32::INFINITY)
                    .hint_text("Search chats…"),
            );
            ui.add_space(6.0);
            let q = app.share_picker_query.trim().to_lowercase();
            let mut candidates: Vec<(u64, u64, String, String, i64)> = Vec::new();
            for acc in &app.accounts {
                if !acc.enabled || acc.provider.is_web_app() {
                    continue;
                }
                for c in &acc.chats {
                    if c.archived {
                        continue;
                    }
                    if !q.is_empty() && !crate::search::chat_matches_query(c, &q) {
                        continue;
                    }
                    candidates.push((
                        acc.id,
                        c.id,
                        c.display_name().to_owned(),
                        acc.name.clone(),
                        c.last_timestamp_secs,
                    ));
                }
            }
            candidates.sort_by_key(|r| std::cmp::Reverse(r.4));
            let scroll_h = (ui.available_height() - 44.0).max(80.0);
            ScrollArea::vertical()
                .id_salt("incoming-share-chats")
                .max_height(scroll_h)
                .show(ui, |ui| {
                    if candidates.is_empty() {
                        ui.label(
                            RichText::new("No matching chats found")
                                .size(12.0)
                                .color(palette.dim),
                        );
                    }
                    for (aid, cid, cname, aname, _) in candidates.iter().take(60) {
                        if ui
                            .add_sized(
                                vec2(ui.available_width(), 40.0),
                                egui::Button::new(
                                    RichText::new(format!("{cname} · {aname}"))
                                        .size(13.0)
                                        .color(palette.text),
                                )
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(8)),
                            )
                            .clicked()
                        {
                            picked = Some((*aid, *cid));
                        }
                        ui.add_space(3.0);
                    }
                });
            ui.add_space(6.0);
            if ui.button("Cancel").clicked() {
                cancel = true;
            }
        },
    );

    if let Some((aid, cid)) = picked {
        app.apply_incoming_share_to_chat(aid, cid);
    } else if !open || cancel {
        app.clear_pending_incoming_share();
    }
}
