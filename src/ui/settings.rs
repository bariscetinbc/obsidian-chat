use egui::{
    Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Sense, Slider, Stroke, StrokeKind,
    TextEdit, Ui, vec2,
};

use crate::app::ObsidianApp;
use crate::model::{
    DownloadBehavior, FloatingPanelMode, MainView, ProxyType, SettingsSection, TrayIconStyle,
};
use crate::theme::{
    BubbleStyle, Icon, Palette, ThemeMode, click_ripple, icon_button, lerp_color, paint_icon,
    toggle_switch,
};

pub fn show(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    // Left Settings Navigation Sidebar (ZapZap SettingsSidebar in Obsidian Dark)
    egui::Panel::left("settings-nav-sidebar")
        .resizable(false)
        .exact_size(258.0)
        .show_separator_line(false)
        .frame(Frame::new().fill(palette.panel).inner_margin(Margin::ZERO))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            ui.painter().line_segment(
                [rect.right_top(), rect.right_bottom()],
                Stroke::new(1.0, palette.outline),
            );

            Frame::new()
                .inner_margin(Margin::symmetric(14, 16))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                RichText::new("Settings")
                                    .size(20.0)
                                    .strong()
                                    .color(palette.text),
                            );
                            ui.label(
                                RichText::new("Accounts, theme, privacy & power tools")
                                    .size(11.5)
                                    .color(palette.dim),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                            if icon_button(
                                ui,
                                palette,
                                Icon::Close,
                                30.0,
                                false,
                                "Close settings (Esc)",
                            )
                            .clicked()
                            {
                                app.set_view(MainView::Chats);
                            }
                        });
                    });

                    ui.add_space(14.0);

                    let mut next_section = None;
                    let mut selected_item_rect: Option<egui::Rect> = None;

                    ScrollArea::vertical()
                        .id_salt("settings-nav-scroll")
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            for section in SettingsSection::all() {
                                let selected = app.settings_section == *section;
                                let width = ui.available_width();
                                let (r, resp) =
                                    ui.allocate_exact_size(vec2(width, 38.0), Sense::click());
                                if selected {
                                    selected_item_rect = Some(r);
                                }
                                if ui.is_rect_visible(r) {
                                    let ctx = ui.ctx();
                                    let hover_t = ctx.animate_bool_with_time(
                                        resp.id.with("h"),
                                        resp.hovered(),
                                        0.12,
                                    );
                                    let sel_t = ctx.animate_bool_with_time(
                                        resp.id.with("s"),
                                        selected,
                                        0.16,
                                    );
                                    let press_t = ctx.animate_bool_with_time(
                                        resp.id.with("p"),
                                        resp.is_pointer_button_down_on(),
                                        0.08,
                                    );
                                    let ripple = click_ripple(ctx, resp.id, resp.clicked());

                                    let draw_r = r.shrink2(vec2(press_t * 1.5, press_t * 0.8));
                                    let bg = lerp_color(
                                        lerp_color(Color32::TRANSPARENT, palette.surface_hover, hover_t),
                                        palette.surface_active,
                                        sel_t,
                                    );
                                    if bg.a() > 0 {
                                        ui.painter()
                                            .rect_filled(draw_r, CornerRadius::same(10), bg);
                                    }
                                    if sel_t > 0.02 {
                                        let border_c = lerp_color(
                                            Color32::TRANSPARENT,
                                            palette.outline_strong,
                                            sel_t,
                                        );
                                        ui.painter().rect_stroke(
                                            draw_r,
                                            CornerRadius::same(10),
                                            Stroke::new(1.0, border_c),
                                            StrokeKind::Inside,
                                        );
                                    }
                                    if let Some(rt) = ripple {
                                        let ease = 1.0 - (1.0 - rt).powi(3);
                                        let alpha = ((1.0 - ease) * 120.0) as u8;
                                        let rc = Color32::from_rgba_unmultiplied(
                                            palette.accent.r(),
                                            palette.accent.g(),
                                            palette.accent.b(),
                                            alpha,
                                        );
                                        ui.painter().rect_stroke(
                                            r,
                                            CornerRadius::same(10),
                                            Stroke::new(1.4, rc),
                                            StrokeKind::Inside,
                                        );
                                    }
                                    let ic_rect = egui::Rect::from_min_size(
                                        egui::pos2(draw_r.left() + 12.0, draw_r.center().y - 9.0),
                                        vec2(18.0, 18.0),
                                    );
                                    let ic_col = lerp_color(
                                        lerp_color(palette.secondary, palette.text, hover_t),
                                        palette.accent,
                                        sel_t,
                                    );
                                    paint_icon(
                                        ui.painter(),
                                        ic_rect,
                                        section_icon(*section),
                                        ic_col,
                                    );
                                    let txt_col = lerp_color(
                                        lerp_color(palette.secondary, palette.text, hover_t),
                                        palette.text,
                                        sel_t,
                                    );
                                    ui.painter().text(
                                        egui::pos2(draw_r.left() + 40.0, draw_r.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        section.title(),
                                        egui::FontId::proportional(13.2),
                                        txt_col,
                                    );
                                }
                                if resp.clicked() {
                                    next_section = Some(*section);
                                }
                            }

                            // Smoothly gliding emerald indicator pill along the active settings menu item
                            if let Some(sr) = selected_item_rect {
                                let anim_y = ui.ctx().animate_value_with_time(
                                    egui::Id::unique("settings-nav-pill-y"),
                                    sr.center().y,
                                    0.18,
                                );
                                let bar = egui::Rect::from_center_size(
                                    egui::pos2(sr.left() + 2.5, anim_y),
                                    vec2(3.5, 20.0),
                                );
                                ui.painter()
                                    .rect_filled(bar, CornerRadius::same(2), palette.accent);
                            }
                        });

                    if let Some(sec) = next_section {
                        app.set_settings_section(sec);
                    }
                });
        });

    // Right Settings Page Content with smooth glide+fade animation between sections
    egui::CentralPanel::no_frame()
        .frame(
            Frame::new()
                .fill(palette.window)
                .inner_margin(Margin::symmetric(28, 22)),
        )
        .show(ui, |ui| {
            let ease = app.anim_progress(ui.ctx(), app.settings_anim_start, 0.16);
            ui.multiply_opacity(0.25 + 0.75 * ease);
            ui.add_space((1.0 - ease) * 10.0);

            let section = app.settings_section;
            ui.label(
                RichText::new(section.title())
                    .size(22.0)
                    .strong()
                    .color(palette.text),
            );
            ui.label(
                RichText::new(section.subtitle())
                    .size(13.0)
                    .color(palette.secondary),
            );
            ui.add_space(16.0);

            ScrollArea::vertical()
                .id_salt(("settings-page", section as u8))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_max_width(720.0);
                    ui.spacing_mut().item_spacing.y = 14.0;
                    match section {
                        SettingsSection::Accounts => page_accounts(app, ui, palette),
                        SettingsSection::Appearance => page_appearance(app, ui, palette),
                        SettingsSection::Notifications => page_notifications(app, ui, palette),
                        SettingsSection::SystemStartup => page_system_startup(app, ui, palette),
                        SettingsSection::LanguageDownloads => page_language_downloads(app, ui, palette),
                        SettingsSection::NetworkPrivacy => page_network_privacy(app, ui, palette),
                        SettingsSection::Permissions => page_permissions(app, ui, palette),
                        SettingsSection::Customizations => page_customizations(app, ui, palette),
                        SettingsSection::Performance => page_performance(app, ui, palette),
                        SettingsSection::DiagnosticsAbout => page_diagnostics_about(app, ui, palette),
                    }
                });
        });
}

fn section_icon(sec: SettingsSection) -> Icon {
    match sec {
        SettingsSection::Accounts => Icon::Users,
        SettingsSection::Appearance => Icon::Sliders,
        SettingsSection::Notifications => Icon::Bell,
        SettingsSection::SystemStartup => Icon::Monitor,
        SettingsSection::LanguageDownloads => Icon::Download,
        SettingsSection::NetworkPrivacy => Icon::Shield,
        SettingsSection::Permissions => Icon::Lock,
        SettingsSection::Customizations => Icon::Code,
        SettingsSection::Performance => Icon::Zap,
        SettingsSection::DiagnosticsAbout => Icon::Info,
    }
}

fn settings_card(ui: &mut Ui, palette: &Palette, title: &str, add: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(palette.panel)
        .stroke(Stroke::new(1.0, palette.outline_strong))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.label(
                RichText::new(title)
                    .size(14.0)
                    .strong()
                    .color(palette.accent),
            );
            add(ui);
        });
}

fn toggle_row(
    ui: &mut Ui,
    palette: &Palette,
    title: &str,
    desc: &str,
    value: &mut bool,
    dirty: &mut bool,
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(title).size(13.5).color(palette.text));
            ui.label(RichText::new(desc).size(11.8).color(palette.secondary));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if toggle_switch(ui, palette, value).changed() {
                *dirty = true;
            }
        });
    });
}

fn page_accounts(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    let mut edit_id = None;
    let mut logout_id = None;
    let mut del_id = None;
    let mut move_req: Option<(usize, usize)> = None;
    let mut quick_add_prov: Option<crate::model::AccountProvider> = None;
    let mut changed = false;

    let logged_in_ids: std::collections::HashSet<u64> = app
        .accounts
        .iter()
        .filter(|a| {
            if a.provider.is_web_app() {
                app.teams_status(a.id).is_signed_in()
            } else {
                app.link_status(a.id).is_connected() || !a.chats.is_empty()
            }
        })
        .map(|a| a.id)
        .collect();

    settings_card(ui, palette, "Quick Add a Messaging App", |ui| {
        ui.label(
            RichText::new("Pick any service to add a new isolated account profile:")
                .size(12.0)
                .color(palette.secondary),
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(7.0, 7.0);
            for &prov in crate::model::AccountProvider::all() {
                let rgb = prov.brand_rgb();
                let bcol = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(format!("+ {}", prov.short_label()))
                                .size(12.2)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(lerp_color(palette.surface, bcol, 0.72))
                        .stroke(Stroke::new(1.0, bcol))
                        .corner_radius(CornerRadius::same(9)),
                    )
                    .on_hover_text(format!("{} — {}", prov.label(), prov.tagline()))
                    .clicked()
                {
                    quick_add_prov = Some(prov);
                }
            }
        });
    });

    settings_card(ui, palette, "Connected Profiles", |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("+ Add Account Studio")
                            .strong()
                            .color(palette.on_accent),
                    )
                    .fill(palette.accent)
                    .corner_radius(CornerRadius::same(8)),
                )
                .clicked()
            {
                app.open_new_account_modal();
            }
            if ui.button("Open Accounts Grid").clicked() {
                app.set_view(MainView::AccountsGrid);
            }
        });

        ui.separator();

        if app.accounts.is_empty() {
            ui.label(
                RichText::new("No accounts yet. Pick a messaging service above to add one.")
                    .size(12.5)
                    .color(palette.secondary),
            );
        }

        let acc_count = app.accounts.len();
        for (idx, acc) in app.accounts.iter_mut().enumerate() {
            let is_logged_in = logged_in_ids.contains(&acc.id);
            Frame::new()
                .fill(palette.surface)
                .stroke(Stroke::new(1.0, palette.outline))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(12, 9))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (av, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                        crate::theme::paint_provider_badge(
                            ui.painter(),
                            av.center(),
                            14.0,
                            acc.provider,
                            acc.color(),
                            acc.enabled,
                        );
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(
                                RichText::new(format!(
                                    "{} · {}",
                                    acc.name,
                                    acc.provider.short_label()
                                ))
                                .size(13.5)
                                .strong()
                                .color(palette.text),
                            );
                            let sub = if acc.provider.is_web_app() {
                                format!(
                                    "{} · {}",
                                    acc.provider.default_host(),
                                    if is_logged_in {
                                        "Signed in"
                                    } else {
                                        "Not signed in"
                                    }
                                )
                            } else {
                                format!("{} · {} chats", acc.phone, acc.chats.len())
                            };
                            ui.label(RichText::new(sub).size(11.5).color(palette.secondary));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Delete").size(12.0).color(palette.danger),
                                    )
                                    .fill(palette.panel)
                                    .stroke(Stroke::new(1.0, palette.danger))
                                    .corner_radius(CornerRadius::same(7)),
                                )
                                .clicked()
                            {
                                del_id = Some(acc.id);
                            }
                            if is_logged_in {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Log Out")
                                                .size(12.0)
                                                .color(palette.warning),
                                        )
                                        .fill(palette.panel)
                                        .stroke(Stroke::new(1.0, palette.warning))
                                        .corner_radius(CornerRadius::same(7)),
                                    )
                                    .on_hover_text("Log out and clear all local chats/session data")
                                    .clicked()
                                {
                                    logout_id = Some(acc.id);
                                }
                            }
                            if ui.small_button("Edit").clicked() {
                                edit_id = Some(acc.id);
                            }
                            if acc_count > 1 {
                                if ui
                                    .add_enabled(
                                        idx + 1 < acc_count,
                                        egui::Button::new(RichText::new("Down").size(11.0)),
                                    )
                                    .on_hover_text("Move account down in left rail")
                                    .clicked()
                                {
                                    move_req = Some((idx, idx + 1));
                                }
                                if ui
                                    .add_enabled(
                                        idx > 0,
                                        egui::Button::new(RichText::new("Up").size(11.0)),
                                    )
                                    .on_hover_text("Move account up in left rail")
                                    .clicked()
                                {
                                    move_req = Some((idx, idx - 1));
                                }
                            }
                            ui.label(RichText::new("Muted").size(11.5).color(palette.dim));
                            if toggle_switch(ui, palette, &mut acc.muted).changed() {
                                changed = true;
                            }
                            ui.label(RichText::new("Enabled").size(11.5).color(palette.dim));
                            if toggle_switch(ui, palette, &mut acc.enabled).changed() {
                                changed = true;
                            }
                        });
                    });
                });
        }
    });

    if let Some(prov) = quick_add_prov {
        app.open_new_provider_modal(prov);
    }
    if changed {
        app.dirty = true;
    }
    if let Some(id) = edit_id {
        app.open_edit_account_modal(id);
    }
    if let Some(id) = logout_id {
        app.logout_account(id);
    }
    if let Some((from_idx, to_idx)) = move_req {
        app.move_account(from_idx, to_idx);
    }
    if let Some(id) = del_id {
        app.delete_account(id);
    }
}

fn page_appearance(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    settings_card(ui, palette, "Theme & Darker Surface Depth", |ui| {
        ui.horizontal_wrapped(|ui| {
            for mode in ThemeMode::all() {
                let selected = app.settings.theme == *mode;
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(mode.label())
                                .size(12.5)
                                .color(if selected {
                                    palette.on_accent
                                } else {
                                    palette.text
                                }),
                        )
                        .fill(if selected {
                            palette.accent
                        } else {
                            palette.surface
                        })
                        .stroke(Stroke::new(
                            1.0,
                            if selected {
                                palette.accent
                            } else {
                                palette.outline_strong
                            },
                        ))
                        .corner_radius(CornerRadius::same(9)),
                    )
                    .clicked()
                {
                    app.settings.theme = *mode;
                    app.dirty = true;
                }
            }
        });

        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Darkness depth")
                    .size(13.0)
                    .color(palette.text),
            );
            if ui
                .add(Slider::new(&mut app.settings.darkness_depth, 0.0..=1.0).show_value(false))
                .changed()
            {
                app.dirty = true;
            }
            ui.label(
                RichText::new(format!("{}%", (app.settings.darkness_depth * 100.0).round() as u32))
                    .size(12.0)
                    .color(palette.secondary),
            );
        });

        ui.horizontal(|ui| {
            ui.label(RichText::new("Bubble style").size(13.0).color(palette.text));
            for style in [BubbleStyle::Classic, BubbleStyle::Modern] {
                if ui
                    .selectable_label(app.settings.bubble_style == style, style.label())
                    .clicked()
                {
                    app.settings.bubble_style = style;
                    app.dirty = true;
                }
            }
        });

        ui.horizontal(|ui| {
            ui.label(RichText::new("Interface zoom").size(13.0).color(palette.text));
            if ui.small_button(" - ").clicked() {
                app.settings.zoom_percent = app.settings.zoom_percent.saturating_sub(10).max(75);
                app.dirty = true;
            }
            ui.label(
                RichText::new(format!("{}%", app.settings.zoom_percent))
                    .size(13.0)
                    .strong()
                    .color(palette.accent),
            );
            if ui.small_button(" + ").clicked() {
                app.settings.zoom_percent = (app.settings.zoom_percent + 10).min(150);
                app.dirty = true;
            }
            if ui.small_button("Reset").clicked() {
                app.settings.zoom_percent = 100;
                app.dirty = true;
            }
        });
    });

    settings_card(ui, palette, "Layout & Navigation", |ui| {
        toggle_row(
            ui,
            palette,
            "Show left account rail",
            "Keep multi-account switcher and quick tools pinned on the far left.",
            &mut app.settings.show_account_rail,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Show top menu bar",
            "Display File, View, Account, and Help menus above the workspace.",
            &mut app.settings.show_menu_bar,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Integrated account selector pills",
            "Show quick profile switcher pills directly inside the Chats header.",
            &mut app.settings.integrated_account_selector,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Show composer shortcut hints",
            "Display formatting and keyboard shortcuts below the message box.",
            &mut app.settings.show_composer_hints,
            &mut app.dirty,
        );
    });

    settings_card(ui, palette, "Floating Monitoring Panel (ZapZap)", |ui| {
        toggle_row(
            ui,
            palette,
            "Enable floating monitoring panel",
            "Compact quick-access window listing all accounts and live unread counts.",
            &mut app.settings.floating_panel_enabled,
            &mut app.dirty,
        );
        if app.settings.floating_panel_enabled {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Display mode").size(13.0).color(palette.secondary));
                for mode in [
                    FloatingPanelMode::Always,
                    FloatingPanelMode::WhenHidden,
                    FloatingPanelMode::OnDemand,
                ] {
                    if ui
                        .selectable_label(app.settings.floating_panel_mode == mode, mode.label())
                        .clicked()
                    {
                        app.settings.floating_panel_mode = mode;
                        app.dirty = true;
                    }
                }
            });
            toggle_row(
                ui,
                palette,
                "Keep monitor above workspace",
                "Float the monitoring card over conversations.",
                &mut app.settings.floating_panel_on_top,
                &mut app.dirty,
            );
            toggle_row(
                ui,
                palette,
                "Lock monitor position",
                "Prevent accidental dragging of the floating monitor card.",
                &mut app.settings.floating_panel_lock_pos,
                &mut app.dirty,
            );
            if ui.button("Show Floating Monitor Now").clicked() {
                app.floating_monitor_open = true;
            }
        }
    });
}

fn page_notifications(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    settings_card(ui, palette, "Desktop Notifications", |ui| {
        toggle_row(
            ui,
            palette,
            "Enable notifications",
            "Deliver alerts for new incoming messages across enabled accounts.",
            &mut app.settings.notifications_enabled,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Global Do Not Disturb (Mute All)",
            "Silence all notification banners and alert sounds immediately.",
            &mut app.settings.global_mute,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Show sender avatar",
            "Include contact avatar in notification banners.",
            &mut app.settings.notify_show_photo,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Show sender name",
            "Display contact or group name on incoming alerts.",
            &mut app.settings.notify_show_name,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Show message preview",
            "Include a snippet of the message body in alerts.",
            &mut app.settings.notify_show_preview,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Hide content while locked",
            "Suppress message snippets when App Lock is active.",
            &mut app.settings.notify_hide_when_locked,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Notification sound",
            "Play a subtle chime when new messages arrive.",
            &mut app.settings.notification_sound,
            &mut app.dirty,
        );
        if ui.button("Send Test Notification").clicked() {
            app.push_toast(
                "Notifications Active",
                "Desktop notification banners are enabled for this profile.",
                "System",
            );
        }
    });

    settings_card(ui, palette, "Quiet Hours", |ui| {
        toggle_row(
            ui,
            palette,
            "Schedule quiet hours",
            "Automatically mute alerts during nighttime hours.",
            &mut app.settings.quiet_hours_enabled,
            &mut app.dirty,
        );
        if app.settings.quiet_hours_enabled {
            ui.horizontal(|ui| {
                ui.label(RichText::new("From").size(12.5).color(palette.secondary));
                if ui
                    .add(TextEdit::singleline(&mut app.settings.quiet_hours_start).desired_width(72.0))
                    .changed()
                {
                    app.dirty = true;
                }
                ui.label(RichText::new("to").size(12.5).color(palette.secondary));
                if ui
                    .add(TextEdit::singleline(&mut app.settings.quiet_hours_end).desired_width(72.0))
                    .changed()
                {
                    app.dirty = true;
                }
            });
        }
    });
}

fn page_system_startup(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    settings_card(ui, palette, "Startup & Background", |ui| {
        toggle_row(
            ui,
            palette,
            "Start with system",
            "Launch Obsidian Chat automatically when you log in.",
            &mut app.settings.start_with_system,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Start minimized in system tray",
            "Open silently in the background on startup.",
            &mut app.settings.start_minimized,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Keep running in background when closed",
            "Closing the window hides it to the tray instead of quitting.",
            &mut app.settings.keep_in_background,
            &mut app.dirty,
        );
    });

    settings_card(ui, palette, "System Tray Icon", |ui| {
        toggle_row(
            ui,
            palette,
            "Show system tray icon",
            "Display status badge and quick menu in the desktop tray.",
            &mut app.settings.show_tray_icon,
            &mut app.dirty,
        );
        ui.horizontal(|ui| {
            ui.label(RichText::new("Tray icon style").size(13.0).color(palette.secondary));
            for style in [
                TrayIconStyle::Default,
                TrayIconStyle::SymbolicLight,
                TrayIconStyle::SymbolicDark,
            ] {
                if ui
                    .selectable_label(app.settings.tray_icon_style == style, style.label())
                    .clicked()
                {
                    app.settings.tray_icon_style = style;
                    app.dirty = true;
                }
            }
        });
    });
}

fn page_language_downloads(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    settings_card(ui, palette, "Language & Spell Checker", |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Interface language").size(13.0).color(palette.text));
            egui::ComboBox::from_id_salt("lang-combo")
                .selected_text(&app.settings.language)
                .show_ui(ui, |ui| {
                    for lang in [
                        "English (US)",
                        "English (UK)",
                        "Deutsch",
                        "Español",
                        "Français",
                        "Português (Brasil)",
                        "Türkçe",
                    ] {
                        if ui
                            .selectable_value(&mut app.settings.language, lang.to_owned(), lang)
                            .changed()
                        {
                            app.dirty = true;
                        }
                    }
                });
        });

        toggle_row(
            ui,
            palette,
            "Enable spell checker",
            "Detect typos live while composing messages and allow adding words to your dictionary.",
            &mut app.settings.spellcheck_enabled,
            &mut app.dirty,
        );

        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Active dictionaries:").size(12.5).color(palette.secondary));
            for code in ["en_US", "en_GB", "de_DE", "es_ES", "fr_FR", "pt_BR", "tr_TR"] {
                let has = app.settings.spellcheck_languages.iter().any(|l| l == code);
                if ui.selectable_label(has, code).clicked() {
                    if has {
                        app.settings.spellcheck_languages.retain(|l| l != code);
                    } else {
                        app.settings.spellcheck_languages.push(code.to_owned());
                    }
                    app.dirty = true;
                }
            }
        });

        ui.separator();
        ui.label(
            RichText::new("Custom Dictionary Words")
                .size(13.0)
                .strong()
                .color(palette.text),
        );
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut app.new_dict_word)
                    .desired_width(200.0)
                    .hint_text("Add a custom word…"),
            );
            if ui.button("Add Word").clicked() {
                let w = app.new_dict_word.trim().to_lowercase();
                if !w.is_empty() && !app.settings.custom_dictionary.contains(&w) {
                    app.settings.custom_dictionary.push(w);
                    app.new_dict_word.clear();
                    app.dirty = true;
                }
            }
        });
        let mut remove_word = None;
        ui.horizontal_wrapped(|ui| {
            for word in &app.settings.custom_dictionary {
                Frame::new()
                    .fill(palette.surface)
                    .stroke(Stroke::new(1.0, palette.outline_strong))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(word).size(12.0).color(palette.text));
                            if ui.small_button("×").clicked() {
                                remove_word = Some(word.clone());
                            }
                        });
                    });
            }
        });
        if let Some(w) = remove_word {
            app.settings.custom_dictionary.retain(|item| item != &w);
            app.dirty = true;
        }
    });

    settings_card(ui, palette, "Downloads", |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Download folder").size(13.0).color(palette.text));
            if ui
                .add(
                    TextEdit::singleline(&mut app.settings.download_folder)
                        .desired_width(300.0),
                )
                .changed()
            {
                app.dirty = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Download behavior").size(13.0).color(palette.secondary));
            for behavior in [DownloadBehavior::AutoSave, DownloadBehavior::AskWhereToSave] {
                if ui
                    .selectable_label(app.settings.download_behavior == behavior, behavior.label())
                    .clicked()
                {
                    app.settings.download_behavior = behavior;
                    app.dirty = true;
                }
            }
        });
    });
}

fn page_network_privacy(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    settings_card(ui, palette, "Proxy Configuration", |ui| {
        ui.horizontal(|ui| {
            for ptype in [ProxyType::None, ProxyType::Http, ProxyType::Socks5] {
                if ui
                    .selectable_label(app.settings.proxy_type == ptype, ptype.label())
                    .clicked()
                {
                    app.settings.proxy_type = ptype;
                    app.dirty = true;
                }
            }
        });
        if app.settings.proxy_type != ProxyType::None {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Host").size(12.5).color(palette.secondary));
                if ui
                    .add(TextEdit::singleline(&mut app.settings.proxy_host).desired_width(190.0))
                    .changed()
                {
                    app.dirty = true;
                }
                ui.label(RichText::new("Port").size(12.5).color(palette.secondary));
                if ui
                    .add(TextEdit::singleline(&mut app.settings.proxy_port).desired_width(72.0))
                    .changed()
                {
                    app.dirty = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Username").size(12.5).color(palette.secondary));
                if ui
                    .add(TextEdit::singleline(&mut app.settings.proxy_user).desired_width(140.0))
                    .changed()
                {
                    app.dirty = true;
                }
                ui.label(RichText::new("Password").size(12.5).color(palette.secondary));
                if ui
                    .add(
                        TextEdit::singleline(&mut app.settings.proxy_pass)
                            .password(true)
                            .desired_width(140.0),
                    )
                    .changed()
                {
                    app.dirty = true;
                }
            });
        }
    });

    settings_card(ui, palette, "App Lock & Messaging Privacy", |ui| {
        toggle_row(
            ui,
            palette,
            "Require passcode on launch",
            "Lock the workspace behind a local passcode when Obsidian Chat starts.",
            &mut app.settings.app_lock_enabled,
            &mut app.dirty,
        );
        ui.horizontal(|ui| {
            ui.label(RichText::new("Lock passcode").size(12.5).color(palette.secondary));
            if ui
                .add(
                    TextEdit::singleline(&mut app.settings.app_lock_pin)
                        .password(true)
                        .desired_width(130.0),
                )
                .changed()
            {
                app.dirty = true;
            }
            if ui.button("Lock Window Now").clicked() {
                app.locked = true;
                app.lock_pin_input.clear();
            }
        });
        toggle_row(
            ui,
            palette,
            "Send read receipts",
            "Mark outgoing and incoming messages with blue double-check ticks.",
            &mut app.settings.send_read_receipts,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Show typing indicators",
            "Broadcast when you are actively typing in a conversation.",
            &mut app.settings.show_typing_indicator,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Privacy blur when unfocused",
            "Dim conversation previews when another app is in front.",
            &mut app.settings.blur_when_unfocused,
            &mut app.dirty,
        );
    });
}

fn page_permissions(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    settings_card(ui, palette, "Device & Session Permissions", |ui| {
        toggle_row(
            ui,
            palette,
            "Camera access",
            "Allow video calls and photo capture.",
            &mut app.settings.perm_camera,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Microphone access",
            "Allow voice messages and audio calls.",
            &mut app.settings.perm_microphone,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Desktop notification bridge",
            "Allow accounts to emit native desktop alerts.",
            &mut app.settings.perm_notifications,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Geolocation",
            "Allow sharing your current location inside chats.",
            &mut app.settings.perm_geolocation,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Clipboard read & paste",
            "Allow pasting images and text directly into the composer.",
            &mut app.settings.perm_clipboard,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Inline media autoplay",
            "Automatically play animated stickers and short clips in chats.",
            &mut app.settings.perm_autoplay,
            &mut app.dirty,
        );
    });
}

fn page_customizations(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    settings_card(ui, palette, "Custom CSS & JavaScript Injection (ZapZap)", |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Scope:").size(13.0).color(palette.secondary));
            if ui
                .selectable_label(app.custom_scope_account_id.is_none(), "Global (All Accounts)")
                .clicked()
            {
                app.custom_scope_account_id = None;
            }
            let acc_list: Vec<(u64, String)> = app
                .accounts
                .iter()
                .map(|a| (a.id, a.name.clone()))
                .collect();
            for (id, name) in acc_list {
                if ui
                    .selectable_label(app.custom_scope_account_id == Some(id), name)
                    .clicked()
                {
                    app.custom_scope_account_id = Some(id);
                }
            }
        });

        toggle_row(
            ui,
            palette,
            "Enable Custom CSS",
            "Apply custom stylesheet rules globally or to the selected account profile.",
            &mut app.settings.custom_css_enabled,
            &mut app.dirty,
        );

        let scope = app.custom_scope_account_id;
        if let Some(acc_id) = scope {
            if let Some(acc) = app.accounts.iter_mut().find(|a| a.id == acc_id) {
                if ui
                    .add(
                        TextEdit::multiline(&mut acc.custom_css)
                            .code_editor()
                            .desired_rows(4)
                            .desired_width(f32::INFINITY)
                            .hint_text("/* Per-account CSS overrides */"),
                    )
                    .changed()
                {
                    app.dirty = true;
                }
            }
        } else if ui
            .add(
                TextEdit::multiline(&mut app.settings.global_custom_css)
                    .code_editor()
                    .desired_rows(4)
                    .desired_width(f32::INFINITY),
            )
            .changed()
        {
            app.dirty = true;
        }

        toggle_row(
            ui,
            palette,
            "Enable Custom JavaScript",
            "Run user scripts when an account session loads.",
            &mut app.settings.custom_js_enabled,
            &mut app.dirty,
        );

        if let Some(acc_id) = scope {
            if let Some(acc) = app.accounts.iter_mut().find(|a| a.id == acc_id) {
                if ui
                    .add(
                        TextEdit::multiline(&mut acc.custom_js)
                            .code_editor()
                            .desired_rows(4)
                            .desired_width(f32::INFINITY)
                            .hint_text("// Per-account JavaScript snippet"),
                    )
                    .changed()
                {
                    app.dirty = true;
                }
            }
        } else if ui
            .add(
                TextEdit::multiline(&mut app.settings.global_custom_js)
                    .code_editor()
                    .desired_rows(4)
                    .desired_width(f32::INFINITY),
            )
            .changed()
        {
            app.dirty = true;
        }

        ui.horizontal(|ui| {
            ui.label(RichText::new("Custom User-Agent").size(12.5).color(palette.secondary));
            if ui
                .add(
                    TextEdit::singleline(&mut app.settings.custom_user_agent)
                        .desired_width(340.0),
                )
                .changed()
            {
                app.dirty = true;
            }
        });
    });
}

fn page_performance(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    settings_card(ui, palette, "Resource & Session Throttling", |ui| {
        toggle_row(
            ui,
            palette,
            "Hardware acceleration",
            "Use GPU rendering for crisp scrolling, blur, and high-DPI scaling.",
            &mut app.settings.hardware_acceleration,
            &mut app.dirty,
        );
        toggle_row(
            ui,
            palette,
            "Auto-suspend inactive accounts",
            "Pause background profiles after a period of inactivity to save RAM.",
            &mut app.settings.auto_suspend_enabled,
            &mut app.dirty,
        );
        if app.settings.auto_suspend_enabled {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Suspend inactive profiles after")
                        .size(12.5)
                        .color(palette.secondary),
                );
                if ui
                    .add(Slider::new(&mut app.settings.auto_suspend_minutes, 5..=120).suffix(" min"))
                    .changed()
                {
                    app.dirty = true;
                }
            });
        }

        ui.separator();
        let active_count = app.accounts.iter().filter(|a| a.enabled && !a.suspended).count();
        let est_ram = 48 + active_count * 14;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "Native Rust footprint: ~{est_ram} MB RAM across {active_count} active profiles"
                ))
                .size(12.5)
                .color(palette.accent),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Suspend Inactive Now").clicked() {
                    let active_id = app.active_account_id;
                    for acc in &mut app.accounts {
                        if acc.id != active_id && acc.enabled {
                            acc.suspended = true;
                        }
                    }
                    app.log("INFO", "Suspended inactive background account profiles.");
                    app.dirty = true;
                }
            });
        });
    });
}

fn page_diagnostics_about(app: &mut ObsidianApp, ui: &mut Ui, palette: &Palette) {
    settings_card(ui, palette, "About Obsidian Chat", |ui| {
        ui.label(
            RichText::new(concat!("Obsidian Chat v", env!("CARGO_PKG_VERSION")))
                .size(15.0)
                .strong()
                .color(palette.text),
        );
        ui.label(
            RichText::new(
                "A native Rust + egui desktop messaging app with an ultra-dark obsidian interface and complete multi-account, floating monitor, spellcheck, download, and customization controls.",
            )
            .size(12.5)
            .color(palette.secondary),
        );
        ui.horizontal(|ui| {
            if ui.button("Keyboard Shortcuts (Ctrl+/)").clicked() {
                app.shortcuts_open = true;
            }
            if ui.button("Check for Updates").clicked() {
                app.push_toast(
                    "Up to Date",
                    concat!("Obsidian Chat v", env!("CARGO_PKG_VERSION"), " is the latest build."),
                    "System",
                );
            }
        });
    });

    settings_card(ui, palette, "Diagnostics & Activity Log", |ui| {
        toggle_row(
            ui,
            palette,
            "Prepare local crash reports",
            "Keep sanitized diagnostic logs locally for troubleshooting.",
            &mut app.settings.crash_prompts_enabled,
            &mut app.dirty,
        );
        Frame::new()
            .fill(palette.window)
            .stroke(Stroke::new(1.0, palette.outline))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt("diag-log-scroll")
                    .max_height(150.0)
                    .show(ui, |ui| {
                        for entry in app.logs.iter().rev() {
                            ui.label(
                                RichText::new(format!(
                                    "[{}] {}  {}",
                                    entry.time, entry.level, entry.message
                                ))
                                .size(11.5)
                                .monospace()
                                .color(palette.secondary),
                            );
                        }
                    });
            });
    });
}
