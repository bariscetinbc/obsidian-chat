pub mod chats;
pub mod conversation;
pub mod grid;
pub mod login;
pub mod modals;
pub mod rail;
pub mod settings;
pub mod teams;

use std::sync::atomic::Ordering;

use egui::{Frame, Margin, RichText, Stroke, ViewportCommand};

use crate::app::ObsidianApp;
use crate::model::MainView;
use crate::theme::ThemeMode;

impl eframe::App for ObsidianApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.screenshot_path.is_some() {
            if self.screenshot_saved.load(Ordering::SeqCst) {
                ctx.send_viewport_cmd(ViewportCommand::Close);
                std::process::exit(0);
            }
            self.logic_ticks += 1;
            // On pure Wayland without XWayland, if the compositor withholds frame
            // callbacks for an occluded window, eframe ticks `logic` only. After
            // ~2 seconds of stalled frames, toggle hidden paint so eframe runs a
            // full pass and captures the screenshot instead of timing out.
            if !self.screenshot_requested
                && self.frames_drawn >= 1
                && self.logic_ticks >= 8
                && self.screenshot_started.elapsed().as_secs_f32() >= 2.0
            {
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
            } else {
                ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
            }
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.last_time_sec = ctx.input(|i| i.time);

        // Drain live WhatsApp events (QR codes, history sync, incoming messages, typing, receipts)
        self.poll_live_events(&ctx);
        // Keep polling gently while any live session is active so incoming messages & status
        // changes always appear promptly even if a Wayland compositor coalesces wakeups.
        if self.screenshot_path.is_none() && self.live.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }

        // Advance active voice playback smoothly
        if self.playing_voice_id.is_some() {
            let dt = ctx.input(|i| i.stable_dt).min(0.1);
            self.voice_progress += (dt / 12.0) * self.voice_speed;
            if self.voice_progress >= 1.0 {
                self.playing_voice_id = None;
                self.voice_progress = 0.0;
            } else {
                ctx.request_repaint();
            }
        }

        // Apply UI zoom factor cleanly
        let zoom = (self.settings.zoom_percent as f32 / 100.0).clamp(0.75, 1.5);
        ctx.set_zoom_factor(zoom);

        // Handle ZapZap & messaging keyboard shortcuts
        handle_shortcuts(self, &ctx);

        // Apply darker Obsidian / selected palette to egui visuals
        let palette = self.palette(&ctx);
        palette.apply_to_ctx(&ctx);

        // Optional Top Menu Bar (ZapZap View -> Show Menu Bar)
        if self.settings.show_menu_bar {
            egui::Panel::top("top-menu-bar")
                .resizable(false)
                .show_separator_line(false)
                .frame(
                    Frame::new()
                        .fill(palette.rail)
                        .inner_margin(Margin::symmetric(10, 4)),
                )
                .show(ui, |ui| {
                    let r = ui.max_rect();
                    ui.painter().line_segment(
                        [r.left_bottom(), r.right_bottom()],
                        Stroke::new(1.0, palette.outline),
                    );
                    egui::MenuBar::new().ui(ui, |ui| {
                        ui.menu_button("File", |ui| {
                            if ui.button("Message Phone Number (Ctrl+M)").clicked() {
                                self.phone_dialog.open = true;
                                ui.close();
                            }
                            if ui.button("Downloads Manager").clicked() {
                                self.downloads_open = !self.downloads_open;
                                ui.close();
                            }
                            if ui.button("Settings (Ctrl+P)").clicked() {
                                self.view = MainView::Settings;
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Quit").clicked() {
                                ctx.send_viewport_cmd(ViewportCommand::Close);
                            }
                        });
                        ui.menu_button("View", |ui| {
                            if ui.button("Obsidian Dark").clicked() {
                                self.settings.theme = ThemeMode::Obsidian;
                                self.dirty = true;
                                ui.close();
                            }
                            if ui.button("Pitch Black (OLED)").clicked() {
                                self.settings.theme = ThemeMode::PitchOled;
                                self.dirty = true;
                                ui.close();
                            }
                            if ui.button("Daylight").clicked() {
                                self.settings.theme = ThemeMode::Light;
                                self.dirty = true;
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Toggle Account Rail").clicked() {
                                self.settings.show_account_rail = !self.settings.show_account_rail;
                                self.dirty = true;
                                ui.close();
                            }
                            if ui.button("Toggle Floating Monitor").clicked() {
                                self.floating_monitor_open = !self.floating_monitor_open;
                                ui.close();
                            }
                            if ui.button("Hide Menu Bar").clicked() {
                                self.settings.show_menu_bar = false;
                                self.dirty = true;
                                ui.close();
                            }
                        });
                        ui.menu_button("Accounts", |ui| {
                            if ui.button("Accounts Grid Overview").clicked() {
                                self.view = MainView::AccountsGrid;
                                ui.close();
                            }
                            if ui.button("Add Isolated Account (Ctrl+U)").clicked() {
                                self.open_new_account_modal();
                                ui.close();
                            }
                        });
                        ui.menu_button("Help", |ui| {
                            if ui.button("Keyboard Shortcuts (Ctrl+/)").clicked() {
                                self.shortcuts_open = true;
                                ui.close();
                            }
                            if ui.button("Diagnostics & About").clicked() {
                                self.view = MainView::Settings;
                                self.settings_section = crate::model::SettingsSection::DiagnosticsAbout;
                                ui.close();
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.settings.global_mute {
                                ui.label(
                                    RichText::new("Do Not Disturb")
                                        .size(11.0)
                                        .color(palette.warning),
                                );
                            }
                        });
                    });
                });
        }

        // Far-left multi-account & quick-action rail
        if self.settings.show_account_rail {
            rail::show(self, ui, &palette);
        }

        // Main Workspace Area with smooth cubic-out menu & view transition animations
        let view_ease = self.anim_progress(&ctx, self.view_anim_start, 0.18);
        let is_mobile = cfg!(target_os = "android") || ctx.content_rect().width() < 680.0;
        match self.view {
            MainView::Chats => {
                let is_webapp = self
                    .active_account()
                    .is_some_and(|a| a.provider.is_web_app());
                if is_webapp {
                    teams::show(self, ui, &palette);
                } else if is_mobile {
                    let has_chats = self
                        .active_account()
                        .is_some_and(|a| !a.chats.is_empty())
                        && !matches!(
                            self.link_status(self.active_account_id),
                            crate::live::LiveLinkStatus::LoggedOut
                        );
                    if has_chats && !self.mobile_show_conversation {
                        chats::show_mobile_full(self, ui, &palette);
                    } else {
                        egui::CentralPanel::no_frame()
                            .frame(Frame::new().fill(palette.chat).inner_margin(Margin::ZERO))
                            .show(ui, |ui| {
                                ui.multiply_opacity(0.30 + 0.70 * view_ease);
                                conversation::show(self, ui, &palette);
                            });
                    }
                } else {
                    if self.settings.show_chat_sidebar {
                        chats::show(self, ui, &palette);
                    }
                    egui::CentralPanel::no_frame()
                        .frame(Frame::new().fill(palette.chat).inner_margin(Margin::ZERO))
                        .show(ui, |ui| {
                            ui.multiply_opacity(0.30 + 0.70 * view_ease);
                            conversation::show(self, ui, &palette);
                        });
                }
            }
            MainView::Calls => {
                egui::CentralPanel::no_frame()
                    .frame(Frame::new().fill(palette.window).inner_margin(Margin::symmetric(28, 22)))
                    .show(ui, |ui| {
                        ui.multiply_opacity(0.25 + 0.75 * view_ease);
                        ui.add_space((1.0 - view_ease) * 12.0);
                        ui.label(
                            RichText::new("Calls")
                                .size(21.0)
                                .strong()
                                .color(palette.text),
                        );
                        ui.label(
                            RichText::new("Voice and video call history for the active linked account.")
                                .size(12.5)
                                .color(palette.secondary),
                        );
                        ui.add_space(32.0);
                        Frame::new()
                            .fill(palette.panel)
                            .stroke(Stroke::new(1.0, palette.outline_strong))
                            .corner_radius(egui::CornerRadius::same(12))
                            .inner_margin(Margin::same(22))
                            .show(ui, |ui| {
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new("No recent calls yet")
                                            .size(14.5)
                                            .strong()
                                            .color(palette.text),
                                    );
                                    ui.label(
                                        RichText::new(
                                            "Incoming and missed calls from your linked WhatsApp device will appear here.",
                                        )
                                        .size(12.0)
                                        .color(palette.secondary),
                                    );
                                });
                            });
                    });
            }
            MainView::AccountsGrid => {
                egui::CentralPanel::no_frame()
                    .frame(Frame::new().fill(palette.window).inner_margin(Margin::ZERO))
                    .show(ui, |ui| {
                        ui.multiply_opacity(0.25 + 0.75 * view_ease);
                        ui.add_space((1.0 - view_ease) * 12.0);
                        grid::show(self, ui, &palette);
                    });
            }
            MainView::Settings => {
                egui::CentralPanel::no_frame()
                    .frame(Frame::new().fill(palette.window).inner_margin(Margin::ZERO))
                    .show(ui, |ui| {
                        ui.multiply_opacity(0.25 + 0.75 * view_ease);
                        settings::show(self, ui, &palette);
                    });
            }
        }

        // Floating modals, monitor panel, downloads drawer, toasts, and lock screen
        modals::show_all(self, &ctx, &palette);

        // Persist user changes cleanly
        self.save_if_dirty();

        // Automated screenshot mode: draw ~120 frames, save PNG, and exit cleanly
        if let Some(target_path) = self.screenshot_path.clone() {
            self.frames_drawn += 1;
            self.logic_ticks = 0;
            if self.screenshot_saved.load(Ordering::SeqCst) {
                ctx.send_viewport_cmd(ViewportCommand::Close);
                std::process::exit(0);
            }
            let elapsed_s = self.screenshot_started.elapsed().as_secs_f32();
            let ready = self.frames_drawn >= 120
                || (self.frames_drawn >= 4 && elapsed_s >= 6.0);
            if !self.screenshot_requested && ready {
                self.screenshot_requested = true;
                let saved_flag = self.screenshot_saved.clone();
                let ctx_close = ctx.clone();
                ctx.request_screenshot(move |img| {
                    if let Some(parent) = target_path.parent() {
                        if !parent.as_os_str().is_empty() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                    }
                    let [w, h] = img.size;
                    let mut rgba = Vec::with_capacity(w * h * 4);
                    for px in &img.pixels {
                        let [r, g, b, a] = px.to_srgba_unmultiplied();
                        rgba.extend_from_slice(&[r, g, b, a]);
                    }
                    if image::save_buffer_with_format(
                        &target_path,
                        &rgba,
                        w as u32,
                        h as u32,
                        image::ColorType::Rgba8,
                        image::ImageFormat::Png,
                    )
                    .is_ok()
                    {
                        saved_flag.store(true, Ordering::SeqCst);
                    }
                    ctx_close.send_viewport_cmd(ViewportCommand::Close);
                    ctx_close.request_repaint();
                });
            }
            ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
            ctx.request_repaint();
        }
    }
}

fn handle_shortcuts(app: &mut ObsidianApp, ctx: &egui::Context) {
    let (ctrl, alt) = ctx.input(|i| (i.modifiers.command || i.modifiers.ctrl, i.modifiers.alt));

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        if app.phone_dialog.open {
            app.phone_dialog.open = false;
        } else if app.account_form.open {
            app.account_form.open = false;
        } else if app.shortcuts_open {
            app.shortcuts_open = false;
        } else if app.downloads_open {
            app.downloads_open = false;
        } else if app.view != MainView::Chats {
            app.set_view(MainView::Chats);
        } else if app.conv_search_open {
            app.conv_search_open = false;
            app.conv_search_query.clear();
        }
    }

    if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
        let is_fs = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!is_fs));
    }

    if ctrl && !alt {
        if ctx.input(|i| i.key_pressed(egui::Key::P)) {
            app.set_view(if app.view == MainView::Settings {
                MainView::Chats
            } else {
                MainView::Settings
            });
        }
        if ctx.input(|i| i.key_pressed(egui::Key::M)) {
            app.phone_dialog.open = !app.phone_dialog.open;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::U)) {
            app.open_new_account_modal();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F)) && app.view == MainView::Chats {
            app.conv_search_open = !app.conv_search_open;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Slash)) {
            app.shortcuts_open = !app.shortcuts_open;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)) {
            app.settings.zoom_percent = (app.settings.zoom_percent + 10).min(150);
            app.dirty = true;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Minus)) {
            app.settings.zoom_percent = app.settings.zoom_percent.saturating_sub(10).max(75);
            app.dirty = true;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Num0)) {
            app.settings.zoom_percent = 100;
            app.dirty = true;
        }
    }

    if ctrl && alt {
        if ctx.input(|i| i.key_pressed(egui::Key::L)) {
            app.locked = true;
            app.lock_pin_input.clear();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Num1)) {
            app.settings.theme = ThemeMode::Obsidian;
            app.dirty = true;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Num2)) {
            app.settings.theme = ThemeMode::PitchOled;
            app.dirty = true;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Num3)) {
            app.settings.theme = ThemeMode::Light;
            app.dirty = true;
        }
    }
}
