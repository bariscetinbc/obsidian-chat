use egui::{
    Color32, CornerRadius, Frame, Margin, RichText, Sense, Stroke, TextEdit, Ui, vec2,
};

use crate::app::ObsidianApp;
use crate::teams::{TeamsStatus, normalize_teams_url};
use crate::theme::{Icon, Palette, icon_button, lerp_color, paint_provider_badge};

/// Renders any web-based messaging app (Teams, Telegram, Discord, Slack, Messenger,
/// Instagram, Google Messages, Apple Messages, or Custom Web App) **directly inside
/// the Obsidian Chat window** using a built-in embedded WebView — zero popups!
pub fn show(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let Some(acc_snapshot) = app.active_account().map(|a| {
        (
            a.id,
            a.provider,
            a.name.clone(),
            a.color(),
            a.enabled,
            a.teams_url.clone(),
        )
    }) else {
        return;
    };

    let (acc_id, provider, acc_name, acc_color, acc_enabled, acc_url) = acc_snapshot;
    let default_url = if acc_url.trim().is_empty() {
        provider.default_url().to_owned()
    } else {
        acc_url.clone()
    };
    let status = app.teams_status(acc_id);
    let live_url = app.teams.current_url(acc_id);

    let url_buf = app
        .webview_url_inputs
        .entry(acc_id)
        .or_insert_with(|| live_url.clone().unwrap_or_else(|| default_url.clone()));

    let mut do_back = false;
    let mut do_forward = false;
    let mut do_reload = false;
    let mut do_home = false;
    let mut do_navigate: Option<String> = None;
    let mut do_edit = false;
    let mut do_logout = false;
    let mut do_retry = false;

    let prov_label = provider.label();
    let brand_soft = lerp_color(acc_color, Color32::WHITE, 0.35);

    // Sleek 44px Obsidian Top Bar with crisp vector icons (zero missing glyphs!)
    egui::Panel::top("embedded-webapp-topbar")
        .resizable(false)
        .exact_size(44.0)
        .show_separator_line(false)
        .frame(Frame::new().fill(palette.panel).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            ui.painter().line_segment(
                [rect.left_bottom(), rect.right_bottom()],
                Stroke::new(1.0, palette.outline),
            );
            Frame::new()
                .inner_margin(Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        // Account badge + name
                        let (br, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                        paint_provider_badge(
                            ui.painter(),
                            br.center(),
                            11.5,
                            provider,
                            acc_color,
                            acc_enabled,
                        );
                        ui.label(
                            RichText::new(&acc_name)
                                .size(13.5)
                                .strong()
                                .color(palette.text),
                        );

                        // Live status pill
                        let (dot_col, status_txt) = match &status {
                            TeamsStatus::Running { .. } => (palette.accent, "In-App"),
                            TeamsStatus::Error(_) => (palette.danger, "Error"),
                            _ => (brand_soft, prov_label),
                        };
                        Frame::new()
                            .fill(palette.surface)
                            .stroke(Stroke::new(1.0, palette.outline))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(8, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    let (dr, _) =
                                        ui.allocate_exact_size(vec2(6.0, 6.0), Sense::hover());
                                    ui.painter().circle_filled(dr.center(), 3.0, dot_col);
                                    ui.label(
                                        RichText::new(status_txt)
                                            .size(10.5)
                                            .color(palette.secondary),
                                    );
                                });
                            });

                        ui.add_space(4.0);

                        // Crisp vector navigation buttons (Back, Forward, Reload, Home)
                        if icon_button(ui, palette, Icon::ArrowLeft, 28.0, false, "Back").clicked()
                        {
                            do_back = true;
                        }
                        if icon_button(ui, palette, Icon::ArrowRight, 28.0, false, "Forward")
                            .clicked()
                        {
                            do_forward = true;
                        }
                        if icon_button(ui, palette, Icon::Refresh, 28.0, false, "Reload page")
                            .clicked()
                        {
                            do_reload = true;
                        }
                        if icon_button(ui, palette, Icon::Home, 28.0, false, "Go to app home URL")
                            .clicked()
                        {
                            do_home = true;
                        }

                        // Address bar (press Enter to navigate inside the embedded WebView)
                        let right_reserve = 148.0;
                        let url_w = (ui.available_width() - right_reserve).clamp(140.0, 560.0);
                        let resp = ui.add(
                            TextEdit::singleline(url_buf)
                                .desired_width(url_w)
                                .hint_text(provider.default_url())
                                .margin(Margin::symmetric(10, 5)),
                        );
                        if !resp.has_focus() {
                            if let Some(cur) = &live_url {
                                if url_buf != cur {
                                    *url_buf = cur.clone();
                                }
                            }
                        }
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            do_navigate = Some(url_buf.clone());
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Log Out")
                                            .size(11.5)
                                            .color(palette.danger),
                                    )
                                    .fill(palette.surface)
                                    .stroke(Stroke::new(1.0, palette.outline))
                                    .corner_radius(CornerRadius::same(7)),
                                )
                                .on_hover_text("Clear cookies & session for this account")
                                .clicked()
                            {
                                do_logout = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Edit")
                                            .size(11.5)
                                            .color(palette.text),
                                    )
                                    .fill(palette.surface)
                                    .stroke(Stroke::new(1.0, palette.outline))
                                    .corner_radius(CornerRadius::same(7)),
                                )
                                .on_hover_text("Edit account name, color, or home URL")
                                .clicked()
                            {
                                do_edit = true;
                            }
                        });
                    });
                });
        });

    // Full-Bleed Embedded WebView Canvas
    egui::CentralPanel::no_frame()
        .frame(Frame::new().fill(palette.chat).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let canvas = ui.max_rect();

            if !acc_enabled {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "'{acc_name}' is disabled. Enable it in Accounts to load {prov_label}."
                        ))
                        .size(14.0)
                        .color(palette.secondary),
                    );
                });
                return;
            }

            if let TeamsStatus::Error(err) = &status {
                let card_rect = egui::Rect::from_center_size(canvas.center(), vec2(440.0, 210.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(card_rect), |ui| {
                    Frame::new()
                        .fill(palette.panel)
                        .stroke(Stroke::new(1.0, palette.danger))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(Margin::same(22))
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.spacing_mut().item_spacing.y = 10.0;
                                ui.label(
                                    RichText::new(format!("Could not load {prov_label} in-app"))
                                        .size(16.0)
                                        .strong()
                                        .color(palette.text),
                                );
                                ui.label(RichText::new(err).size(12.0).color(palette.danger));
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Retry Loading")
                                                .size(13.0)
                                                .strong()
                                                .color(palette.on_accent),
                                        )
                                        .fill(palette.accent)
                                        .corner_radius(CornerRadius::same(8)),
                                    )
                                    .clicked()
                                {
                                    do_retry = true;
                                }
                            });
                        });
                });
            } else if cfg!(target_os = "android") {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "Embedded desktop web apps ({prov_label}) run inside Obsidian Chat on Linux, Windows, and macOS."
                        ))
                        .size(13.5)
                        .color(palette.secondary),
                    );
                });
            } else {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
                        paint_provider_badge(
                            ui.painter(),
                            r.center(),
                            24.0,
                            provider,
                            acc_color,
                            true,
                        );
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(format!("Loading {prov_label} inside Obsidian Chat…"))
                                .size(14.0)
                                .color(palette.secondary),
                        );
                    });
                });

                app.desired_webview = Some((acc_id, normalize_teams_url(&default_url), canvas));
            }
        });

    if do_back {
        app.teams.go_back(acc_id);
    }
    if do_forward {
        app.teams.go_forward(acc_id);
    }
    if do_reload {
        app.teams.reload_embedded(acc_id);
    }
    if do_home {
        let home = normalize_teams_url(&default_url);
        app.webview_url_inputs.insert(acc_id, home.clone());
        app.teams.navigate(acc_id, &home);
    }
    if let Some(target_url) = do_navigate {
        let norm = normalize_teams_url(&target_url);
        app.webview_url_inputs.insert(acc_id, norm.clone());
        app.teams.navigate(acc_id, &norm);
    }
    if do_retry {
        app.teams.stop(acc_id);
    }
    if do_edit {
        app.open_edit_account_modal(acc_id);
    }
    if do_logout {
        app.logout_teams(acc_id);
    }
}
