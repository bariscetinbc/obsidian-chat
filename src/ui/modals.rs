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

pub fn show_all(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    show_link_device_modal(app, ctx, palette);
    show_phone_dialog(app, ctx, palette);
    show_account_form(app, ctx, palette);
    show_downloads_drawer(app, ctx, palette);
    show_shortcuts_dialog(app, ctx, palette);
    show_floating_monitor(app, ctx, palette);
    show_quick_switcher(app, ctx, palette);
    show_image_lightbox(app, ctx, palette);
    show_message_info_modal(app, ctx, palette);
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

    Window::new(format!("Link WhatsApp · {acc_name}"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .fixed_size(vec2(430.0, 440.0))
        .frame(
            Frame::new()
                .fill(palette.overlay)
                .stroke(Stroke::new(1.0, palette.outline_strong))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(Margin::same(20)),
        )
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                match &status {
                    crate::live::LiveLinkStatus::Connecting => {
                        ui.add_space(50.0);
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
                        ui.add_space(50.0);
                        ui.spinner();
                        ui.label(
                            RichText::new(format!("Requesting a code for +{phone}…"))
                                .size(15.0)
                                .strong()
                                .color(palette.text),
                        );
                    }
                    crate::live::LiveLinkStatus::Paired { .. } => {
                        ui.add_space(50.0);
                        ui.spinner();
                        ui.label(
                            RichText::new("Linked. Waiting for your chats…")
                                .size(15.0)
                                .strong()
                                .color(palette.accent),
                        );
                    }
                    crate::live::LiveLinkStatus::QrCode(qr_payload) => {
                        if !app.pair_use_phone_mode {
                            render_qr_card(ui, qr_payload);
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
                            ui.add_space(24.0);
                            ui.label(
                                RichText::new("Link with Phone Number")
                                    .size(16.0)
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
                                    trigger_pair_phone = Some(app.pair_phone_input.clone());
                                }
                                if ui.button("Back to QR").clicked() {
                                    app.pair_use_phone_mode = false;
                                }
                            });
                        }
                    }
                    crate::live::LiveLinkStatus::PairCode { code, phone } => {
                        ui.add_space(24.0);
                        ui.label(
                            RichText::new("Enter this code on your phone")
                                .size(16.0)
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
                            .inner_margin(Margin::symmetric(22, 14))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(&formatted)
                                        .size(28.0)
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
                        ui.add_space(36.0);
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
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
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
                        ui.add_space(40.0);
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
                        ui.add_space(36.0);
                        ui.label(
                            RichText::new("Could not link WhatsApp")
                                .size(15.5)
                                .strong()
                                .color(palette.danger),
                        );
                        ui.label(RichText::new(err).size(12.0).color(palette.secondary));
                        ui.add_space(8.0);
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
                        ui.add_space(40.0);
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
                        ui.add_space(10.0);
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
        });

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
    let Ok(code) = qrcode::QrCode::new(payload.as_bytes()) else {
        ui.label("Encoding QR code…");
        return;
    };
    let dim = code.width();
    let quiet = 3usize;
    let total = dim + quiet * 2;
    let card_px = 236.0_f32;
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
                ui.painter()
                    .rect_filled(r, CornerRadius::ZERO, Color32::from_rgb(0x09, 0x0d, 0x10));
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

    Window::new("Message a Phone Number")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .fixed_size(vec2(400.0, 240.0))
        .frame(
            Frame::new()
                .fill(palette.overlay)
                .stroke(Stroke::new(1.0, palette.outline_strong))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(18)),
        )
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.label(
                RichText::new("Start a conversation without saving the contact to your address book.")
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
                            .desired_width(275.0)
                            .hint_text("555 019 8822"),
                    );
                });
            });

            ui.label(RichText::new("Initial message (optional)").size(11.5).color(palette.dim));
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
                                RichText::new("Open Chat")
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
                        cancel = true;
                    }
                });
            });
        });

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

    Window::new(title)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .fixed_size(modal_size)
        .frame(
            Frame::new()
                .fill(palette.overlay)
                .stroke(Stroke::new(1.0, palette.outline_strong))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(Margin::same(20)),
        )
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 11.0;

            let selected_provider = app.account_form.provider;
            let swatch_rgb =
                ACCOUNT_SWATCHES[app.account_form.color_idx % ACCOUNT_SWATCHES.len()];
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
                        ui.painter().rect_filled(
                            prev_r,
                            CornerRadius::same(11),
                            palette.panel,
                        );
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
                                format!(
                                    "{} · Isolated dark web app",
                                    selected_provider.label()
                                )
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
                                let s_t = ctx.animate_bool_with_time(
                                    resp.id.with("s"),
                                    sel,
                                    0.16,
                                );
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
                                ui.painter()
                                    .rect_filled(draw_r, CornerRadius::same(11), bg);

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
                        ui.label(
                            RichText::new("Web App URL")
                                .size(11.5)
                                .color(palette.dim),
                        );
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
                        .on_disabled_hover_text("Enter a web app URL first (e.g. https://app.element.io)")
                        .clicked()
                    {
                        commit = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Cancel")
                                    .size(12.5)
                                    .color(palette.secondary),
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
        });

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
                                RichText::new("No downloads yet. Click any file in a chat to save it.")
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

/// ZapZap Keyboard Shortcuts Reference Dialog (Ctrl+/)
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
        .fixed_size(vec2(520.0, 400.0))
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
                    RichText::new("Application & Window (ZapZap)")
                        .size(13.5)
                        .strong()
                        .color(palette.accent),
                );
                ui.add_space(6.0);
                let app_keys = [
                    ("Global Quick Switcher (Chats, Messages & Commands)", "Ctrl + K"),
                    ("Paste Image / Drop File to Attach", "Ctrl + V / Drop"),
                    ("Open Settings", "Ctrl + P"),
                    ("Message a Phone Number", "Ctrl + M"),
                    ("Add New Account", "Ctrl + U"),
                    ("Lock Application", "Ctrl + Alt + L"),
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
                    RichText::new("Conversations & Messaging")
                        .size(13.5)
                        .strong()
                        .color(palette.accent),
                );
                ui.add_space(6.0);
                let chat_keys = [
                    ("Send Message", "Enter"),
                    ("Insert New Line", "Shift + Enter"),
                    ("Search in Conversation", "Ctrl + F"),
                    ("Close Modal / Panel", "Escape"),
                    ("Voice Playback Speed", "Click speed pill"),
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
                        ui.label(RichText::new(*keys).size(11.5).monospace().color(palette.secondary));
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
                            if active { palette.accent } else { palette.outline },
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
                                ui.label(
                                    RichText::new(&acc.name)
                                        .size(12.5)
                                        .color(if acc.enabled {
                                            palette.text
                                        } else {
                                            palette.dim
                                        }),
                                );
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
            if icon_button(ui, palette, Icon::Download, 28.0, app.downloads_open, "Downloads")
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
    app.toasts.retain(|t| now - t.created_at < 4.5);
    if app.toasts.is_empty() {
        return;
    }

    egui::Area::new(egui::Id::unique("obsidian-toasts"))
        .order(egui::Order::Foreground)
        .anchor(Align2::RIGHT_TOP, vec2(-16.0, 16.0))
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for toast in &app.toasts {
                Frame::new()
                    .fill(palette.overlay)
                    .stroke(Stroke::new(1.0, palette.accent))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_max_width(300.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&toast.title)
                                    .size(12.8)
                                    .strong()
                                    .color(palette.text),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(&toast.account_name)
                                            .size(10.5)
                                            .color(palette.accent),
                                    );
                                },
                            );
                        });
                        if app.settings.notify_show_preview {
                            ui.label(
                                RichText::new(&toast.body)
                                    .size(12.0)
                                    .color(palette.secondary),
                            );
                        }
                    });
            }
        });
}

fn show_lock_screen(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.locked {
        return;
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
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(egui::Rect::from_center_size(
                    rect.center(),
                    vec2(340.0, 240.0),
                )),
                |ui| {
                    Frame::new()
                        .fill(palette.panel)
                        .stroke(Stroke::new(1.2, palette.outline_strong))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::same(24))
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                let (ic, _) =
                                    ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                                ui.painter().circle_filled(ic.center(), 21.0, palette.accent_dim);
                                paint_icon(ui.painter(), ic.shrink(11.0), Icon::Lock, palette.accent);
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new("Obsidian Chat Locked")
                                        .size(17.0)
                                        .strong()
                                        .color(palette.text),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "Enter passcode to unlock (default: {})",
                                        app.settings.app_lock_pin
                                    ))
                                    .size(12.0)
                                    .color(palette.secondary),
                                );
                                ui.add_space(12.0);
                                let resp = ui.add(
                                    TextEdit::singleline(&mut app.lock_pin_input)
                                        .password(true)
                                        .desired_width(180.0)
                                        .hint_text("Passcode"),
                                );
                                let submit = (resp.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                                    || ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Unlock")
                                                    .strong()
                                                    .color(palette.on_accent),
                                            )
                                            .fill(palette.accent)
                                            .corner_radius(CornerRadius::same(8)),
                                        )
                                        .clicked();
                                if submit {
                                    if app.lock_pin_input == app.settings.app_lock_pin
                                        || app.settings.app_lock_pin.is_empty()
                                    {
                                        app.locked = false;
                                        app.lock_pin_input.clear();
                                        app.lock_error = None;
                                    } else {
                                        app.lock_error = Some("Incorrect passcode".to_owned());
                                    }
                                }
                                if let Some(err) = &app.lock_error {
                                    ui.label(RichText::new(err).size(11.5).color(palette.danger));
                                }
                            });
                        });
                },
            );
        });
}

enum SwitcherAction {
    JumpChat { account_id: u64, chat_id: u64 },
    JumpAccount { account_id: u64 },
    AddAccount,
    AccountsGrid,
    OpenSettings,
    ToggleTheme,
    ToggleDnd,
    CheckUpdates,
}

struct SwitcherEntry {
    title: String,
    subtitle: String,
    badge: String,
    dot_color: Color32,
    action: SwitcherAction,
}

/// Spotlight-style `Ctrl+K` Global Quick Switcher across all accounts, chats, messages, and commands.
fn show_quick_switcher(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    if !app.quick_switcher_open {
        return;
    }

    let screen = ctx.content_rect();
    let q = app.quick_switcher_query.trim().to_lowercase();
    let mut entries: Vec<SwitcherEntry> = Vec::new();

    // 1. Matching chats across ALL accounts
    for acc in &app.accounts {
        let acc_col = acc.color();
        for chat in &acc.chats {
            let name_match = q.is_empty()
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
                    title: chat.name.clone(),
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

    // 2. Matching message contents across ALL accounts (when query has >= 2 chars)
    if q.len() >= 2 {
        let mut msg_hits = 0usize;
        'acc_loop: for acc in &app.accounts {
            let acc_col = acc.color();
            for chat in &acc.chats {
                for m in chat.messages.iter().rev() {
                    let body_l = m.body.to_lowercase();
                    let file_l = m
                        .attachment
                        .as_ref()
                        .map(|a| a.filename.to_lowercase())
                        .unwrap_or_default();
                    if body_l.contains(&q) || file_l.contains(&q) {
                        let snippet: String = if !m.body.is_empty() {
                            m.body.chars().take(72).collect()
                        } else {
                            m.attachment
                                .as_ref()
                                .map(|a| format!("File: {}", a.filename))
                                .unwrap_or_default()
                        };
                        entries.push(SwitcherEntry {
                            title: format!("{}  in  {}", m.sender, chat.name),
                            subtitle: format!("{} · {}", acc.name, snippet),
                            badge: m.timestamp.clone(),
                            dot_color: acc_col,
                            action: SwitcherAction::JumpChat {
                                account_id: acc.id,
                                chat_id: chat.id,
                            },
                        });
                        msg_hits += 1;
                        if msg_hits >= 16 {
                            break 'acc_loop;
                        }
                        break; // at most 1 latest hit per chat to keep list scannable
                    }
                }
            }
        }
    }

    // 3. Matching accounts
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

    // 4. Quick commands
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
            "Check for Updates on GitHub",
            "Check bariscetinbc/obsidian-chat for new releases",
            "Update",
            SwitcherAction::CheckUpdates,
        ),
    ];
    for (title, sub, badge, action) in commands {
        if q.is_empty()
            || title.to_lowercase().contains(&q)
            || sub.to_lowercase().contains(&q)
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
            let card_w = 540.0_f32.min(screen.width() - 32.0).max(280.0);
            let card_h = 430.0_f32.min(screen.height() - 60.0).max(240.0);
            let card_rect = egui::Rect::from_center_size(
                pos2(screen.center().x, screen.top() + card_h * 0.5 + 48.0),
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
                        ui.horizontal(|ui| {
                            let (ic_r, _) =
                                ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                            paint_icon(ui.painter(), ic_r.shrink(3.0), Icon::Search, palette.accent);
                            let resp = ui.add(
                                TextEdit::singleline(&mut app.quick_switcher_query)
                                    .frame(Frame::NONE)
                                    .desired_width(ui.available_width() - 56.0)
                                    .font(FontId::proportional(15.0))
                                    .hint_text("Jump to any chat, message, account, or command…"),
                            );
                            resp.request_focus();
                            ui.label(
                                RichText::new("ESC")
                                    .size(10.0)
                                    .strong()
                                    .color(palette.dim),
                            );
                        });
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(6.0);

                        ScrollArea::vertical()
                            .id_salt("quick-switcher-results")
                            .max_height((card_h - 90.0).max(120.0))
                            .show(ui, |ui| {
                                if entries.is_empty() {
                                    ui.add_space(20.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new("No matching chats, messages, or commands")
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
                SwitcherAction::JumpAccount { account_id } => {
                    app.jump_to_account_chat(account_id, None)
                }
                SwitcherAction::AddAccount => app.open_new_account_modal(),
                SwitcherAction::AccountsGrid => app.set_view(MainView::AccountsGrid),
                SwitcherAction::OpenSettings => app.set_view(MainView::Settings),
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
            }
        }
    }
}

/// Full-window Click-to-Zoom Photo Lightbox with Open Externally and Save Copy actions.
fn show_image_lightbox(app: &mut ObsidianApp, ctx: &egui::Context, palette: &Palette) {
    let Some((path, caption)) = app.lightbox_image.clone() else {
        return;
    };
    let tex = app.media_texture(ctx, &path);
    let screen = ctx.content_rect();
    let mut close_now = false;
    let mut save_copy = false;

    egui::Area::new(egui::Id::unique("obsidian-image-lightbox"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (bg_r, bg_resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                bg_r,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(3, 5, 8, 228),
            );
            let card_w = (screen.width() - 80.0).clamp(320.0, 960.0);
            let card_h = (screen.height() - 80.0).clamp(260.0, 760.0);
            let card_r = egui::Rect::from_center_size(screen.center(), vec2(card_w, card_h));
            if bg_resp.clicked() {
                if let Some(pos) = bg_resp.interact_pointer_pos() {
                    if !card_r.contains(pos) {
                        close_now = true;
                    }
                }
            }

            ui.scope_builder(egui::UiBuilder::new().max_rect(card_r), |ui| {
                Frame::new()
                    .fill(palette.panel)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&caption)
                                    .size(14.0)
                                    .strong()
                                    .color(palette.text),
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
                                    if ui.button("Open Externally").clicked() {
                                        crate::desktop_services::open_local_file(
                                            std::path::Path::new(&path),
                                        );
                                    }
                                    if ui.button("Save to Downloads").clicked() {
                                        save_copy = true;
                                    }
                                },
                            );
                        });
                        ui.add_space(10.0);
                        ui.centered_and_justified(|ui| {
                            if let Some(t) = tex {
                                let avail = ui.available_size();
                                let ts = t.size_vec2();
                                let scale = (avail.x / ts.x.max(1.0))
                                    .min(avail.y / ts.y.max(1.0))
                                    .min(1.0);
                                ui.add(
                                    egui::Image::new((t.id(), ts * scale))
                                        .corner_radius(CornerRadius::same(10)),
                                );
                            } else {
                                ui.label(
                                    RichText::new("Loading full-resolution image…")
                                        .size(13.5)
                                        .color(palette.secondary),
                                );
                            }
                        });
                    });
            });
        });

    if save_copy {
        if let Ok(bytes) = std::fs::read(&path) {
            let fname = std::path::Path::new(&path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("obsidian_photo.jpg")
                .to_owned();
            let raw_dir = app.settings.download_folder.trim();
            let dir = if let Some(rest) = raw_dir.strip_prefix("~/") {
                std::env::var_os("HOME")
                    .or_else(|| std::env::var_os("USERPROFILE"))
                    .map(|h| std::path::PathBuf::from(h).join(rest))
                    .unwrap_or_else(|| std::path::PathBuf::from(raw_dir))
            } else {
                std::path::PathBuf::from(raw_dir)
            };
            let _ = std::fs::create_dir_all(&dir);
            let dest = dir.join(&fname);
            if std::fs::write(&dest, &bytes).is_ok() {
                app.record_download_at(&fname, bytes.len() as u64, &dest.to_string_lossy());
            }
        }
    }
    if close_now {
        app.lightbox_image = None;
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
    Window::new("Message Info")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .fixed_size(vec2(380.0, 420.0))
        .frame(
            Frame::new()
                .fill(palette.overlay)
                .stroke(Stroke::new(1.0, palette.outline_strong))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(16)),
        )
        .show(ctx, |ui| {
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
        });

    if !open {
        app.message_info_target = None;
    }
}
