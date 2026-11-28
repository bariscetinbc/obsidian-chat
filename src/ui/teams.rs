use egui::{
    Color32, CornerRadius, FontId, Frame, Margin, RichText, ScrollArea, Sense, Stroke, StrokeKind,
    TextEdit, Ui, pos2, vec2,
};

use crate::app::ObsidianApp;
use crate::model::AccountProvider;
use crate::teams::{TeamsStatus, detect_webapp_browser, teams_profile_dir};
use crate::theme::{
    Palette, click_ripple, lerp_color, paint_doodle_wallpaper, paint_provider_badge, toggle_switch,
};

struct WebNavItem {
    label: &'static str,
    subtitle: &'static str,
}

fn nav_items_for(provider: AccountProvider) -> &'static [WebNavItem] {
    match provider {
        AccountProvider::Teams => &[
            WebNavItem { label: "Activity", subtitle: "Mentions, replies & alerts" },
            WebNavItem { label: "Chat", subtitle: "Direct & group messages" },
            WebNavItem { label: "Teams & Channels", subtitle: "Workspaces and project channels" },
            WebNavItem { label: "Calendar", subtitle: "Scheduled meetings & joins" },
            WebNavItem { label: "Calls", subtitle: "Audio & video calls" },
        ],
        AccountProvider::Telegram => &[
            WebNavItem { label: "All Chats", subtitle: "Private chats, groups & bots" },
            WebNavItem { label: "Channels", subtitle: "Broadcast feeds & updates" },
            WebNavItem { label: "Saved Messages", subtitle: "Personal cloud notes & files" },
            WebNavItem { label: "Contacts", subtitle: "Synced Telegram contacts" },
        ],
        AccountProvider::Discord => &[
            WebNavItem { label: "Direct Messages", subtitle: "Friends & group DMs" },
            WebNavItem { label: "Servers", subtitle: "Communities, threads & forums" },
            WebNavItem { label: "Voice Channels", subtitle: "Audio, video & screen share" },
            WebNavItem { label: "Inbox", subtitle: "Mentions & unread pings" },
        ],
        AccountProvider::Slack => &[
            WebNavItem { label: "Home", subtitle: "Channels & starred conversations" },
            WebNavItem { label: "Direct Messages", subtitle: "1:1 and team DMs" },
            WebNavItem { label: "Activity", subtitle: "Mentions, reactions & threads" },
            WebNavItem { label: "Huddles", subtitle: "Quick voice & screen syncs" },
        ],
        AccountProvider::Messenger => &[
            WebNavItem { label: "Chats", subtitle: "Recent Messenger conversations" },
            WebNavItem { label: "People", subtitle: "Active contacts & friends" },
            WebNavItem { label: "Marketplace & Requests", subtitle: "Filtered message requests" },
        ],
        AccountProvider::Instagram => &[
            WebNavItem { label: "Primary Inbox", subtitle: "Direct messages & replies" },
            WebNavItem { label: "General & Requests", subtitle: "Secondary DMs & requests" },
            WebNavItem { label: "Notes & Calls", subtitle: "Quick notes & video chat" },
        ],
        AccountProvider::GoogleMessages => &[
            WebNavItem { label: "Conversations", subtitle: "SMS & RCS messages from your phone" },
            WebNavItem { label: "Starred", subtitle: "Saved texts & codes" },
            WebNavItem { label: "Archived", subtitle: "Archived SMS threads" },
        ],
        AccountProvider::AppleMessages => &[
            WebNavItem { label: "iMessage Bridge", subtitle: "Open your BlueBubbles or Beeper web app" },
            WebNavItem { label: "Mac Relay Server", subtitle: "Connect via your Mac's BlueBubbles URL" },
            WebNavItem { label: "iCloud Services", subtitle: "Mail, Notes & Contacts on iCloud.com" },
        ],
        _ => &[
            WebNavItem { label: "Open Workspace", subtitle: "Launch isolated dark web app" },
            WebNavItem { label: "Active Session", subtitle: "Dedicated cookies & storage" },
        ],
    }
}

pub fn show(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let Some(acc_snapshot) = app.active_account().map(|a| {
        (
            a.id,
            a.provider,
            a.name.clone(),
            a.color(),
            a.enabled,
            a.teams_url.clone(),
            a.teams_auto_launch,
        )
    }) else {
        return;
    };

    let (acc_id, provider, acc_name, acc_color, acc_enabled, acc_url, mut auto_launch) =
        acc_snapshot;
    let status = app.teams_status(acc_id);
    let mut launch_url: Option<Option<String>> = None;
    let mut open_sys_browser = false;
    let mut do_reload = false;
    let mut do_stop = false;
    let mut do_logout = false;
    let mut edit_acc = false;
    let mut updated_url = if acc_url.trim().is_empty() {
        provider.default_url().to_owned()
    } else {
        acc_url.clone()
    };
    let mut url_changed = false;
    let mut auto_launch_changed = false;

    let brand_col = acc_color;
    let brand_soft = lerp_color(brand_col, Color32::WHITE, 0.35);
    let brand_bg = lerp_color(palette.panel, brand_col, 0.22);
    let prov_label = provider.label();
    let prov_short = provider.short_label();
    let host_label = provider.default_host();

    // Left Service Navigation Sidebar (hidden on mobile phone screens so the card fills cleanly)
    let is_mobile = cfg!(target_os = "android") || ui.ctx().content_rect().width() < 680.0;
    if app.settings.show_chat_sidebar && !is_mobile {
        egui::Panel::left("webapp-sidebar")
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

                Frame::new()
                    .inner_margin(Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(prov_short)
                                    .size(19.0)
                                    .strong()
                                    .color(palette.text),
                            );
                            ui.add_space(6.0);
                            let (pill_text, pill_col, pill_bg) = match &status {
                                TeamsStatus::Running { .. } => {
                                    ("Running", palette.accent, palette.accent_dim)
                                }
                                TeamsStatus::SignedInSaved => ("Session Saved", brand_soft, brand_bg),
                                TeamsStatus::Error(_) => ("Error", palette.danger, palette.surface),
                                TeamsStatus::NotSignedIn => {
                                    ("Sign In", palette.secondary, palette.surface)
                                }
                            };
                            Frame::new()
                                .fill(pill_bg)
                                .stroke(Stroke::new(1.0, palette.outline_strong))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(8, 2))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(pill_text).size(10.5).color(pill_col));
                                });
                        });

                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(&acc_name)
                                .size(12.5)
                                .strong()
                                .color(palette.secondary),
                        );
                        ui.label(
                            RichText::new(format!("{host_label} · Isolated web app"))
                                .size(11.0)
                                .color(palette.dim),
                        );
                    });

                ui.add_space(2.0);
                let line_rect = ui.available_rect_before_wrap();
                ui.painter().line_segment(
                    [
                        pos2(line_rect.left() + 12.0, line_rect.top()),
                        pos2(line_rect.right() - 12.0, line_rect.top()),
                    ],
                    Stroke::new(1.0, palette.outline),
                );
                ui.add_space(6.0);

                // Smooth animated quick-launch rows
                ScrollArea::vertical()
                    .id_salt(("webapp-nav-scroll", acc_id))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        Frame::new()
                            .inner_margin(Margin::symmetric(10, 4))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 4.0;
                                for item in nav_items_for(provider) {
                                    let (row_rect, resp) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 48.0),
                                        Sense::click(),
                                    );
                                    if ui.is_rect_visible(row_rect) {
                                        let ctx = ui.ctx();
                                        let hover_t = ctx.animate_bool_with_time(
                                            resp.id.with("h"),
                                            resp.hovered(),
                                            0.13,
                                        );
                                        let press_t = ctx.animate_bool_with_time(
                                            resp.id.with("p"),
                                            resp.is_pointer_button_down_on(),
                                            0.08,
                                        );
                                        let ripple = click_ripple(ctx, resp.id, resp.clicked());
                                        let draw_rect = row_rect.shrink(press_t * 1.4);

                                        let bg = lerp_color(
                                            Color32::TRANSPARENT,
                                            palette.surface_hover,
                                            hover_t,
                                        );
                                        if bg.a() > 0 {
                                            ui.painter().rect_filled(
                                                draw_rect,
                                                CornerRadius::same(10),
                                                bg,
                                            );
                                        }
                                        if let Some(rt) = ripple {
                                            let ease = 1.0 - (1.0 - rt).powi(3);
                                            let alpha = ((1.0 - ease) * 140.0) as u8;
                                            let rc = Color32::from_rgba_unmultiplied(
                                                brand_col.r(),
                                                brand_col.g(),
                                                brand_col.b(),
                                                alpha,
                                            );
                                            ui.painter().rect_stroke(
                                                row_rect,
                                                CornerRadius::same(10),
                                                Stroke::new(1.5, rc),
                                                StrokeKind::Inside,
                                            );
                                        }

                                        let dot_c = pos2(draw_rect.left() + 18.0, draw_rect.center().y);
                                        let dot_col = lerp_color(brand_col, brand_soft, hover_t);
                                        ui.painter().circle_filled(
                                            dot_c,
                                            4.0 + hover_t * 0.8,
                                            dot_col,
                                        );

                                        ui.painter().text(
                                            pos2(draw_rect.left() + 34.0, draw_rect.center().y - 7.5),
                                            egui::Align2::LEFT_CENTER,
                                            item.label,
                                            FontId::proportional(13.2),
                                            palette.text,
                                        );
                                        ui.painter().text(
                                            pos2(draw_rect.left() + 34.0, draw_rect.center().y + 8.5),
                                            egui::Align2::LEFT_CENTER,
                                            item.subtitle,
                                            FontId::proportional(11.0),
                                            palette.secondary,
                                        );
                                    }
                                    if resp
                                        .on_hover_text(format!(
                                            "Open {} in isolated {} web app",
                                            item.label, prov_label
                                        ))
                                        .clicked()
                                    {
                                        launch_url = Some(None);
                                    }
                                }

                                ui.add_space(16.0);
                                Frame::new()
                                    .fill(palette.surface)
                                    .stroke(Stroke::new(1.0, palette.outline))
                                    .corner_radius(CornerRadius::same(12))
                                    .inner_margin(Margin::same(12))
                                    .show(ui, |ui| {
                                        ui.spacing_mut().item_spacing.y = 6.0;
                                        ui.label(
                                            RichText::new("Isolated Session")
                                                .size(11.5)
                                                .strong()
                                                .color(palette.text),
                                        );
                                        ui.label(
                                            RichText::new(
                                                "Cookies and logins stay separated inside this profile only and wipe completely on Log Out.",
                                            )
                                            .size(11.0)
                                            .color(palette.secondary),
                                        );
                                        if status.is_signed_in() {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Log Out & Clear Session")
                                                            .size(11.8)
                                                            .color(palette.danger),
                                                    )
                                                    .min_size(vec2(ui.available_width(), 30.0))
                                                    .fill(palette.panel)
                                                    .stroke(Stroke::new(1.0, palette.danger))
                                                    .corner_radius(CornerRadius::same(8)),
                                                )
                                                .clicked()
                                            {
                                                do_logout = true;
                                            }
                                        }
                                    });
                            });
                    });
            });
    }

    // Main Obsidian Dark Web App Workspace Panel
    let view_ease = app.anim_progress(
        ui.ctx(),
        app.account_anim_start.max(app.view_anim_start),
        0.18,
    );
    egui::CentralPanel::no_frame()
        .frame(Frame::new().fill(palette.chat).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let canvas = ui.max_rect();
            paint_doodle_wallpaper(ui.painter(), canvas, palette.doodle);
            ui.multiply_opacity(0.30 + 0.70 * view_ease);

            let card_w = (canvas.width() - 48.0).clamp(360.0, 530.0);
            let card_h = (canvas.height() - 48.0).clamp(390.0, 530.0);
            let offset_y = (1.0 - view_ease) * 14.0;
            let card_rect = egui::Rect::from_center_size(
                pos2(canvas.center().x, canvas.center().y + offset_y),
                vec2(card_w, card_h),
            );

            ui.scope_builder(egui::UiBuilder::new().max_rect(card_rect), |ui| {
                Frame::new()
                    .fill(palette.panel)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(24))
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.spacing_mut().item_spacing.y = 10.0;

                            let (badge_rect, _) =
                                ui.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
                            paint_provider_badge(
                                ui.painter(),
                                badge_rect.center(),
                                23.0,
                                provider,
                                acc_color,
                                acc_enabled,
                            );

                            ui.label(
                                RichText::new(format!("{prov_label} · {acc_name}"))
                                    .size(18.5)
                                    .strong()
                                    .color(palette.text),
                            );

                            let engine_label = detect_webapp_browser()
                                .map(|(name, _)| format!("{name} Isolated Dark Web App"))
                                .unwrap_or_else(|| "System Web Browser".to_owned());

                            match &status {
                                TeamsStatus::Running { engine } => {
                                    Frame::new()
                                        .fill(palette.accent_dim)
                                        .stroke(Stroke::new(1.0, palette.accent))
                                        .corner_radius(CornerRadius::same(12))
                                        .inner_margin(Margin::symmetric(12, 5))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(format!("Active · {engine}"))
                                                    .size(12.0)
                                                    .strong()
                                                    .color(palette.accent),
                                            );
                                        });

                                    ui.label(
                                        RichText::new(format!(
                                            "Your isolated {prov_label} web app window is open and signed into its dedicated profile."
                                        ))
                                        .size(12.3)
                                        .color(palette.secondary),
                                    );

                                    ui.add_space(6.0);
                                    ui.horizontal_wrapped(|ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(format!("Open / Focus {prov_short}"))
                                                        .size(13.0)
                                                        .strong()
                                                        .color(Color32::WHITE),
                                                )
                                                .min_size(vec2(168.0, 34.0))
                                                .fill(brand_col)
                                                .corner_radius(CornerRadius::same(9)),
                                            )
                                            .clicked()
                                        {
                                            launch_url = Some(None);
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Reload")
                                                        .size(12.5)
                                                        .color(palette.text),
                                                )
                                                .min_size(vec2(82.0, 34.0))
                                                .fill(palette.surface)
                                                .stroke(Stroke::new(1.0, palette.outline_strong))
                                                .corner_radius(CornerRadius::same(9)),
                                            )
                                            .clicked()
                                        {
                                            do_reload = true;
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Close Window")
                                                        .size(12.5)
                                                        .color(palette.secondary),
                                                )
                                                .min_size(vec2(108.0, 34.0))
                                                .fill(palette.surface)
                                                .stroke(Stroke::new(1.0, palette.outline_strong))
                                                .corner_radius(CornerRadius::same(9)),
                                            )
                                            .clicked()
                                        {
                                            do_stop = true;
                                        }
                                    });
                                }
                                TeamsStatus::SignedInSaved => {
                                    Frame::new()
                                        .fill(brand_bg)
                                        .stroke(Stroke::new(1.0, brand_col))
                                        .corner_radius(CornerRadius::same(12))
                                        .inner_margin(Margin::symmetric(12, 5))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "Saved {prov_label} Session Ready"
                                                ))
                                                .size(12.0)
                                                .strong()
                                                .color(brand_soft),
                                            );
                                        });

                                    ui.label(
                                        RichText::new(format!(
                                            "Launches {} using {engine_label}.",
                                            updated_url
                                        ))
                                        .size(12.2)
                                        .color(palette.secondary),
                                    );

                                    ui.add_space(6.0);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(format!("Open {prov_label}"))
                                                    .size(13.5)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            )
                                            .min_size(vec2(236.0, 38.0))
                                            .fill(brand_col)
                                            .corner_radius(CornerRadius::same(10)),
                                        )
                                        .clicked()
                                    {
                                        launch_url = Some(None);
                                    }
                                }
                                TeamsStatus::Error(err) => {
                                    ui.label(
                                        RichText::new(err).size(12.2).color(palette.danger),
                                    );
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(format!("Retry Opening {prov_short}"))
                                                    .size(13.0)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            )
                                            .min_size(vec2(210.0, 36.0))
                                            .fill(brand_col)
                                            .corner_radius(CornerRadius::same(10)),
                                        )
                                        .clicked()
                                    {
                                        launch_url = Some(None);
                                    }
                                }
                                TeamsStatus::NotSignedIn => {
                                    ui.label(
                                        RichText::new(if provider == AccountProvider::AppleMessages {
                                            "Apple does not provide a direct iMessage web app on Linux, so this profile connects through a Mac bridge (BlueBubbles) or Beeper."
                                        } else {
                                            "Runs as an isolated dark desktop web app with its own cookies and storage."
                                        })
                                        .size(12.2)
                                        .color(palette.secondary),
                                    );

                                    Frame::new()
                                        .fill(palette.surface)
                                        .stroke(Stroke::new(1.0, palette.outline))
                                        .corner_radius(CornerRadius::same(10))
                                        .inner_margin(Margin::symmetric(16, 11))
                                        .show(ui, |ui| {
                                            ui.with_layout(
                                                egui::Layout::top_down(egui::Align::Min),
                                                |ui| {
                                                    ui.spacing_mut().item_spacing.y = 5.0;
                                                    if provider == AccountProvider::AppleMessages {
                                                        ui.label(
                                                            RichText::new("1. Pick a bridge below (Beeper Web, BlueBubbles Web, or your Mac's BlueBubbles server URL)")
                                                                .size(12.0)
                                                                .color(palette.text),
                                                        );
                                                        ui.label(
                                                            RichText::new("2. Click Sign In to open the isolated dark web app and link your bridge")
                                                                .size(12.0)
                                                                .color(palette.text),
                                                        );
                                                        ui.label(
                                                            RichText::new("3. Your session stays isolated here and wipes completely when you Log Out")
                                                                .size(12.0)
                                                                .color(palette.text),
                                                        );
                                                    } else {
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "1. Click Sign In to open {} in dark app mode ({engine_label})",
                                                                host_label
                                                            ))
                                                            .size(12.2)
                                                            .color(palette.text),
                                                        );
                                                        ui.label(
                                                            RichText::new(
                                                                "2. Sign in normally (passwords, Ctrl+V paste, SSO & MFA supported)",
                                                            )
                                                            .size(12.2)
                                                            .color(palette.text),
                                                        );
                                                        ui.label(
                                                            RichText::new(
                                                                "3. Your session stays isolated to this profile and wipes completely on Log Out",
                                                            )
                                                            .size(12.2)
                                                            .color(palette.text),
                                                        );
                                                    }
                                                },
                                            );
                                        });

                                    ui.add_space(6.0);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(format!("Sign In to {prov_label}"))
                                                    .size(13.5)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            )
                                            .min_size(vec2(240.0, 38.0))
                                            .fill(brand_col)
                                            .corner_radius(CornerRadius::same(10)),
                                        )
                                        .clicked()
                                    {
                                        launch_url = Some(None);
                                    }
                                }
                            }

                            ui.add_space(6.0);
                            Frame::new()
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0, palette.outline))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(12, 10))
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 8.0;
                                    if provider == AccountProvider::AppleMessages {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(
                                                RichText::new("Bridge presets:")
                                                    .size(11.3)
                                                    .color(palette.dim),
                                            );
                                            for (lbl, preset_url) in [
                                                ("Beeper Web", "https://chat.beeper.com/"),
                                                ("BlueBubbles Web", "https://bluebubbles.app/web"),
                                                ("iCloud Web", "https://www.icloud.com/"),
                                            ] {
                                                if ui.small_button(lbl).clicked() {
                                                    updated_url = preset_url.to_owned();
                                                    url_changed = true;
                                                }
                                            }
                                        });
                                    }
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Web App URL")
                                                .size(11.5)
                                                .color(palette.secondary),
                                        );
                                        let resp = ui.add(
                                            TextEdit::singleline(&mut updated_url)
                                                .desired_width(ui.available_width())
                                                .hint_text(provider.default_url()),
                                        );
                                        if resp.changed() {
                                            url_changed = true;
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "Auto-open {prov_short} when selecting this account"
                                            ))
                                            .size(11.8)
                                            .color(palette.secondary),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if toggle_switch(ui, palette, &mut auto_launch)
                                                    .changed()
                                                {
                                                    auto_launch_changed = true;
                                                }
                                            },
                                        );
                                    });
                                });

                            ui.horizontal_wrapped(|ui| {
                                if ui.small_button("Edit Profile").clicked() {
                                    edit_acc = true;
                                }
                                if ui
                                    .small_button("Open in Default Browser")
                                    .on_hover_text(
                                        "Open in your regular browser if your password manager extension lives there",
                                    )
                                    .clicked()
                                {
                                    open_sys_browser = true;
                                }
                                if status.is_signed_in() {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Log Out & Clear Session")
                                                    .size(12.0)
                                                    .color(palette.danger),
                                            )
                                            .fill(palette.surface)
                                            .stroke(Stroke::new(1.0, palette.danger))
                                            .corner_radius(CornerRadius::same(8)),
                                        )
                                        .clicked()
                                    {
                                        do_logout = true;
                                    }
                                }
                            });

                            let dir_label = teams_profile_dir(acc_id);
                            ui.label(
                                RichText::new(format!("Isolated profile: {}", dir_label.display()))
                                    .size(10.0)
                                    .color(palette.dim),
                            );
                        });
                    });
            });
        });

    if url_changed || auto_launch_changed {
        if let Some(acc) = app.accounts.iter_mut().find(|a| a.id == acc_id) {
            if url_changed {
                acc.teams_url = updated_url.clone();
            }
            if auto_launch_changed {
                acc.teams_auto_launch = auto_launch;
            }
            app.dirty = true;
        }
    }
    if let Some(opt_url) = launch_url {
        app.launch_teams(acc_id, opt_url.as_deref());
    }
    if open_sys_browser {
        if let Err(err) = app.teams.open_in_system_browser(&updated_url) {
            app.push_toast("Browser Error", err, acc_name.clone());
        }
    }
    if do_reload {
        app.reload_teams(acc_id);
    }
    if do_stop {
        app.stop_teams(acc_id);
    }
    if do_logout {
        app.logout_teams(acc_id);
    }
    if edit_acc {
        app.open_edit_account_modal(acc_id);
    }
}
