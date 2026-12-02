//! ZapFast-style native WhatsApp login card (QR code + 8-character phone number pairing).

use egui::{
    Align, Color32, CornerRadius, Frame, Layout, Margin, Mesh, RichText, Sense, Shape, Stroke,
    TextEdit, Ui, Vec2, pos2, vec2,
};

use crate::app::ObsidianApp;
use crate::live::LiveLinkStatus;
use crate::theme::{Palette, lerp_color, paint_zap_account_badge};

/// Renders ZapFast's centered native WhatsApp login card inside the main workspace pane.
pub fn show(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let active_id = app.active_account_id;
    let (acc_name, acc_color, acc_enabled) = app
        .active_account()
        .map(|a| (a.name.clone(), a.color(), a.enabled))
        .unwrap_or_else(|| ("Personal".to_owned(), palette.accent, true));
    let status = app.link_status(active_id);
    let sync_pct = app.sync_progress.get(&active_id).copied();
    let is_mobile = cfg!(target_os = "android") || ui.ctx().content_rect().width() < 680.0;

    let mut trigger_connect = false;
    let mut trigger_sync_now = false;
    let mut trigger_pair_phone: Option<String> = None;
    let mut copied_code: Option<String> = None;
    let mut copy_and_open_wa_code: Option<String> = None;

    egui::CentralPanel::no_frame()
        .frame(Frame::new().fill(palette.window).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            let top_col = lerp_color(palette.window, palette.accent, 0.10);
            paint_vertical_gradient(ui, rect, top_col, palette.window);

            let card_width = (460.0_f32.min(rect.width() - 24.0)).max(260.0);
            let height_id = ui.scope_id().with(("zapfast-login-height", active_id));
            let known_height = ui
                .ctx()
                .data(|d| d.get_temp::<f32>(height_id))
                .unwrap_or(520.0);
            let card_height = (known_height.min(rect.height() - 24.0)).max(240.0);
            let card_rect =
                egui::Rect::from_center_size(rect.center(), Vec2::new(card_width, card_height));

            let mut card_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(card_rect)
                    .layout(Layout::top_down(Align::Center)),
            );

            let shown = Frame::new()
                .fill(palette.panel)
                .stroke(Stroke::new(1.0, palette.outline_strong))
                .corner_radius(CornerRadius::same(18))
                .inner_margin(Margin::same(28))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 14],
                    blur: 42,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 110),
                })
                .show(&mut card_ui, |ui| {
                    ui.set_width((card_width - 56.0).max(0.0));
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;

                        let (logo, _) =
                            ui.allocate_exact_size(Vec2::splat(58.0), Sense::hover());
                        paint_zap_account_badge(
                            ui.painter(),
                            logo.center(),
                            26.0,
                            acc_color,
                            acc_enabled,
                        );

                        ui.label(
                            RichText::new(format!("Obsidian Chat · {acc_name}"))
                                .size(22.0)
                                .strong()
                                .color(palette.text),
                        );
                        ui.label(
                            RichText::new("A native WhatsApp client.")
                                .size(13.5)
                                .color(palette.secondary),
                        );
                        ui.add_space(10.0);

                        match &status {
                            LiveLinkStatus::Connecting => {
                                busy_row(ui, palette, "Connecting to WhatsApp…");
                            }
                            LiveLinkStatus::RequestingPairCode { phone } => {
                                busy_row(
                                    ui,
                                    palette,
                                    &format!("Requesting a code for +{phone}…"),
                                );
                            }
                            LiveLinkStatus::Paired { .. } => {
                                busy_row(ui, palette, "Linked! Finishing login & syncing chats…");
                            }
                            LiveLinkStatus::Connected { .. } => {
                                if let Some(pct) = sync_pct {
                                    busy_row(
                                        ui,
                                        palette,
                                        &format!("Linked! Syncing your chats… {pct}%"),
                                    );
                                } else {
                                    busy_row(ui, palette, "Linked! Syncing your chats…");
                                }
                                ui.add_space(4.0);
                                if ui.button("Sync chats now").clicked() {
                                    trigger_sync_now = true;
                                }
                            }
                            LiveLinkStatus::Disconnected(reason) => {
                                busy_row(ui, palette, "Reconnecting to WhatsApp…");
                                ui.label(
                                    RichText::new(reason).size(11.5).color(palette.dim),
                                );
                                if ui.button("Reconnect now").clicked() {
                                    trigger_connect = true;
                                }
                            }
                            LiveLinkStatus::Error(err) => {
                                ui.label(
                                    RichText::new(err).size(13.0).color(palette.danger),
                                );
                                ui.add_space(6.0);
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Try again")
                                                .strong()
                                                .color(palette.on_accent),
                                        )
                                        .min_size(vec2(150.0, 34.0))
                                        .fill(palette.accent)
                                        .corner_radius(CornerRadius::same(10)),
                                    )
                                    .clicked()
                                {
                                    trigger_connect = true;
                                }
                            }
                            LiveLinkStatus::QrCode(qr_payload) => {
                                if !app.pair_use_phone_mode && !cfg!(target_os = "android") {
                                    ui.label(
                                        RichText::new("Link this computer")
                                            .size(15.5)
                                            .strong()
                                            .color(palette.text),
                                    );
                                    crate::ui::modals::render_qr_card(ui, qr_payload);
                                    ui.add_space(4.0);
                                    numbered_steps(
                                        ui,
                                        palette,
                                        &[
                                            "Open WhatsApp on your phone",
                                            "Tap Menu or Settings, then Linked devices",
                                            "Tap Link a device and point the phone at this code",
                                        ],
                                    );
                                    ui.add_space(6.0);
                                    if ui
                                        .button(
                                            RichText::new("Link with phone number instead")
                                                .size(12.5)
                                                .color(palette.accent),
                                        )
                                        .clicked()
                                    {
                                        app.pair_use_phone_mode = true;
                                    }
                                } else {
                                    phone_pair_input_view(
                                        app,
                                        ui,
                                        palette,
                                        true,
                                        &mut trigger_pair_phone,
                                        &mut trigger_connect,
                                    );
                                }
                            }
                            LiveLinkStatus::PairCode { code, phone } => {
                                ui.label(
                                    RichText::new("Enter this code on your phone")
                                        .size(15.5)
                                        .strong()
                                        .color(palette.text),
                                );
                                if !phone.is_empty() {
                                    ui.label(
                                        RichText::new(format!("for +{phone}"))
                                            .size(12.5)
                                            .color(palette.secondary),
                                    );
                                }
                                ui.add_space(4.0);
                                let formatted = if code.len() == 8 && !code.contains('-') {
                                    format!("{}-{}", &code[..4], &code[4..])
                                } else {
                                    code.clone()
                                };
                                let code_frame = Frame::new()
                                    .fill(palette.surface)
                                    .stroke(Stroke::new(1.5, palette.accent))
                                    .corner_radius(CornerRadius::same(12))
                                    .inner_margin(Margin::symmetric(24, 12))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(&formatted)
                                                .size(30.0)
                                                .monospace()
                                                .strong()
                                                .color(palette.text),
                                        );
                                    });
                                if ui
                                    .interact(
                                        code_frame.response.rect,
                                        ui.scope_id().with("pair-code-tap"),
                                        Sense::click(),
                                    )
                                    .clicked()
                                {
                                    ui.ctx().copy_text(code.clone());
                                    crate::android_bridge::copy_to_clipboard(code);
                                    copied_code = Some(formatted.clone());
                                }
                                ui.add_space(4.0);
                                numbered_steps(
                                    ui,
                                    palette,
                                    &[
                                        "Open WhatsApp on your phone",
                                        "Tap Menu or Settings, then Linked devices",
                                        "Tap Link a device, then Link with phone number instead",
                                    ],
                                );
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Copy code")
                                                    .size(13.0)
                                                    .strong()
                                                    .color(palette.on_accent),
                                            )
                                            .min_size(vec2(124.0, 34.0))
                                            .fill(palette.accent)
                                            .corner_radius(CornerRadius::same(9)),
                                        )
                                        .clicked()
                                    {
                                        ui.ctx().copy_text(code.clone());
                                        crate::android_bridge::copy_to_clipboard(code);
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
                                                .min_size(vec2(170.0, 38.0))
                                                .fill(palette.surface)
                                                .stroke(Stroke::new(1.0, palette.accent))
                                                .corner_radius(CornerRadius::same(9)),
                                            )
                                            .clicked()
                                        {
                                            ui.ctx().copy_text(code.clone());
                                            copied_code = Some(formatted.clone());
                                            copy_and_open_wa_code = Some(code.clone());
                                        }
                                    }
                                });
                                if !cfg!(target_os = "android")
                                    && ui
                                        .button(
                                            RichText::new("Link with QR code instead")
                                                .size(12.0)
                                                .color(palette.secondary),
                                        )
                                        .clicked()
                                {
                                    app.pair_use_phone_mode = false;
                                    trigger_connect = true;
                                }
                            }
                            LiveLinkStatus::Offline | LiveLinkStatus::LoggedOut => {
                                if matches!(status, LiveLinkStatus::LoggedOut) {
                                    ui.label(
                                        RichText::new(
                                            "Logged out — all local chats and session data were cleared.",
                                        )
                                        .size(12.5)
                                        .color(palette.warning),
                                    );
                                    ui.add_space(4.0);
                                }
                                if is_mobile || app.pair_use_phone_mode {
                                    phone_pair_input_view(
                                        app,
                                        ui,
                                        palette,
                                        false,
                                        &mut trigger_pair_phone,
                                        &mut trigger_connect,
                                    );
                                } else {
                                    numbered_steps(
                                        ui,
                                        palette,
                                        &[
                                            "Open WhatsApp on your phone",
                                            "Tap Menu or Settings, then Linked devices",
                                            "Tap Link a device and scan the QR code or use your phone number",
                                        ],
                                    );
                                    ui.add_space(10.0);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Link this computer")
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
                                            RichText::new("Link with phone number instead")
                                                .size(12.2)
                                                .color(palette.accent),
                                        )
                                        .clicked()
                                    {
                                        app.pair_use_phone_mode = true;
                                    }
                                }
                            }
                        }

                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(
                                "Unofficial native client. Using it may be against WhatsApp's terms of service.",
                            )
                            .size(10.8)
                            .color(palette.dim),
                        );
                    });
                    });
                });

            let h = shown.response.rect.height();
            if (h - known_height).abs() > 2.0 {
                ui.ctx().data_mut(|d| d.insert_temp(height_id, h.round()));
                ui.ctx().request_repaint();
            }
        });

    if let Some(code_str) = copied_code {
        app.push_toast(
            "Pairing Code Copied",
            format!("{code_str} copied — paste in WhatsApp > Linked devices."),
            "WhatsApp",
        );
    }
    if let Some(code_to_open) = copy_and_open_wa_code {
        crate::android_bridge::sync_soft_keyboard(false);
        app.copy_and_open_whatsapp(&code_to_open);
    }
    if trigger_connect {
        app.start_live_connect(active_id, false);
    }
    if trigger_sync_now {
        if let Some(live) = &app.live {
            live.send(crate::live::LiveCommand::SyncContactsAndGroups {
                account_id: active_id,
            });
        }
    }
    if let Some(phone) = trigger_pair_phone {
        app.request_pair_code(active_id, phone);
    }
}

fn phone_pair_input_view(
    app: &mut ObsidianApp,
    ui: &mut Ui,
    palette: &Palette,
    connected_for_qr: bool,
    trigger_pair_phone: &mut Option<String>,
    trigger_connect: &mut bool,
) {
    ui.label(
        RichText::new("Link with a phone number")
            .size(15.5)
            .strong()
            .color(palette.text),
    );
    ui.label(
        RichText::new(
            "Enter the WhatsApp phone number with its country code (no leading zero). You will get an 8-character code to paste into WhatsApp.",
        )
        .size(12.2)
        .color(palette.secondary),
    );
    ui.add_space(4.0);
    let mut submit = false;
    Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.outline_strong))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("+")
                        .size(16.0)
                        .strong()
                        .color(palette.secondary),
                );
                let resp = ui.add(
                    TextEdit::singleline(&mut app.pair_phone_input)
                        .hint_text("15551234567")
                        .font(egui::FontId::proportional(15.5))
                        .frame(Frame::NONE)
                        .desired_width(f32::INFINITY),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit = true;
                }
            });
        });
    let digits_ready = app
        .pair_phone_input
        .chars()
        .filter(|c| c.is_ascii_digit())
        .count()
        >= 7;
    if submit && digits_ready {
        *trigger_pair_phone = Some(app.pair_phone_input.clone());
    }
    ui.add_space(6.0);
    if ui
        .add_enabled(
            digits_ready,
            egui::Button::new(
                RichText::new("Get 8-character code")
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
        *trigger_pair_phone = Some(app.pair_phone_input.clone());
    }
    if !cfg!(target_os = "android")
        && ui
            .button(
                RichText::new("Link with QR code instead")
                    .size(12.0)
                    .color(palette.secondary),
            )
            .clicked()
    {
        app.pair_use_phone_mode = false;
        if !connected_for_qr {
            *trigger_connect = true;
        }
    }
}

fn numbered_steps(ui: &mut Ui, palette: &Palette, steps: &[&str]) {
    Frame::new()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(CornerRadius::same(11))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                for (idx, step) in steps.iter().enumerate() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!("{}.", idx + 1))
                                .size(12.5)
                                .strong()
                                .color(palette.accent),
                        );
                        ui.label(RichText::new(*step).size(12.5).color(palette.secondary));
                    });
                }
            });
        });
}

fn busy_row(ui: &mut Ui, palette: &Palette, label: &str) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(RichText::new(label).size(14.0).strong().color(palette.text));
    });
    ui.add_space(6.0);
}

fn paint_vertical_gradient(ui: &Ui, rect: egui::Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    let idx = mesh.vertices.len() as u32;
    mesh.colored_vertex(pos2(rect.left(), rect.top()), top);
    mesh.colored_vertex(pos2(rect.right(), rect.top()), top);
    mesh.colored_vertex(pos2(rect.right(), rect.bottom()), bottom);
    mesh.colored_vertex(pos2(rect.left(), rect.bottom()), bottom);
    mesh.add_triangle(idx, idx + 1, idx + 2);
    mesh.add_triangle(idx, idx + 2, idx + 3);
    ui.painter().add(Shape::mesh(mesh));
}
