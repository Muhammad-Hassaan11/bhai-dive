//! The panel: goal, current action, approvals and the steer box.
use super::{config::{Pace, Provider}, Phase, Shared};
use anyhow::Result;
use eframe::egui::{self, Color32, Key, RichText};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{sync::atomic::Ordering::SeqCst, time::Duration};
use windows::{core::HSTRING, Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{FindWindowW, SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE},
}};

const BLUE: Color32 = Color32::from_rgb(59, 130, 246);
const AMBER: Color32 = Color32::from_rgb(245, 158, 11);
const GREEN: Color32 = Color32::from_rgb(34, 197, 94);
const RED: Color32 = Color32::from_rgb(239, 68, 68);
const DIM: Color32 = Color32::from_rgb(156, 163, 175);

struct Hud {
    shared: &'static Shared,
    text: String,
    key: String,
    settings: bool,
    notice: String,
}

pub fn run(shared: &'static Shared) -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Bhai")
            .with_icon(icon())
            .with_inner_size([440., 430.])
            .with_min_inner_size([360., 220.])
            .with_always_on_top(),
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "Bhai",
        options,
        Box::new(move |cc| {
            style(&cc.egui_ctx);
            // Keep the panel out of the pictures sent to the model.
            // BHAI_SHOW_PANEL is for taking screenshots of the panel itself.
            if std::env::var_os("BHAI_SHOW_PANEL").is_none() {
                if let Ok(RawWindowHandle::Win32(h)) = cc.window_handle().map(|h| h.as_raw()) {
                    unsafe { SetWindowDisplayAffinity(HWND(h.hwnd.get() as *mut _), WDA_EXCLUDEFROMCAPTURE)? };
                }
            }
            let c = shared.config();
            let settings = c.provider.needs_key() && c.provider.key().is_none();
            drop(c);
            Ok(Box::new(Hud { shared, text: String::new(), key: String::new(), settings, notice: String::new() }))
        }),
    )
    .map_err(|e| anyhow::anyhow!("Cannot open the panel: {e}"))
}

fn hide_from_capture(title: &str) {
    if std::env::var_os("BHAI_SHOW_PANEL").is_some() {
        return;
    }
    unsafe {
        if let Ok(h) = FindWindowW(None, &HSTRING::from(title)) {
            // Fails harmlessly for a window that belongs to another program.
            let _ = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE);
        }
    }
}

fn icon() -> egui::IconData {
    let rgba = image::load_from_memory_with_format(include_bytes!("../assets/bhai.jpg"), image::ImageFormat::Jpeg)
        .map(|i| i.to_rgba8())
        .unwrap_or_default();
    egui::IconData { width: rgba.width(), height: rgba.height(), rgba: rgba.into_raw() }
}

fn style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    // Segoe UI covers Urdu script, which the bundled font does not.
    if let Ok(bytes) = std::fs::read("C:\\Windows\\Fonts\\segoeui.ttf") {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert("segoe".into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "segoe".into());
        ctx.set_fonts(fonts);
    }
}

impl Hud {
    fn card(&mut self, ctx: &egui::Context) {
        let Some(card) = self.shared.view().card.clone() else { return };
        let scale = ctx.pixels_per_point();
        let mut close = false;
        let lines = card.text.chars().count() as f32 / 48. + card.text.lines().count() as f32;
        let size = egui::vec2(380., (70. + lines * 19.).clamp(110., 420.));
        let builder = egui::ViewportBuilder::default()
            .with_title("Bhai answer")
            .with_decorations(false)
            .with_always_on_top()
            .with_taskbar(false)
            .with_active(false)
            .with_inner_size(size)
            .with_position([card.x as f32 / scale + 24., card.y as f32 / scale + 16.]);
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("card"), builder, |ui, _| {
            hide_from_capture("Bhai answer");
            egui::CentralPanel::default().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.colored_label(BLUE, RichText::new("Bhai").strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close = ui.button("✕").clicked();
                    });
                });
                egui::ScrollArea::vertical().show(ui, |ui| ui.label(RichText::new(&card.text).size(14.)));
            });
            close |= ui.input(|i| i.viewport().close_requested());
        });
        if close {
            self.shared.view().card = None;
        }
    }

    fn say(&mut self, text: &str) {
        self.notice = match self.shared.say(text) {
            Ok(s) => s,
            Err(e) => format!("{e:#}"),
        };
    }

    fn header(&mut self, ui: &mut egui::Ui, running: bool) {
        let (phase, taken) = (self.shared.view().phase, self.shared.control.taken_over());
        let (color, label) = match phase {
            Phase::Idle => (DIM, "Ready"),
            Phase::Looking => (BLUE, "Looking"),
            Phase::Thinking => (BLUE, "Thinking"),
            Phase::Acting => (GREEN, "Working"),
            Phase::Waiting => (AMBER, "Waiting for you"),
            Phase::Yielding => (AMBER, "You moved, holding back"),
            Phase::Paused if taken => (AMBER, "You took over"),
            Phase::Paused => (RED, "Paused"),
        };
        ui.horizontal(|ui| {
            ui.colored_label(color, "●");
            ui.strong(label);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Settings").clicked() {
                    self.settings = !self.settings;
                }
                let on = self.shared.voice_on.load(SeqCst);
                let mic = egui::Button::new(if on { "Voice on" } else { "Voice" }).selected(on);
                if ui.add(mic).on_hover_text("Talk with Bhai through Gemini").clicked() {
                    self.toggle_voice(on);
                }
                if running {
                    if ui.button(RichText::new("Cancel").color(RED)).clicked() {
                        self.say("cancel");
                    }
                    if self.shared.control.held() {
                        if ui.button(RichText::new("Resume").color(GREEN)).clicked() {
                            self.say("resume");
                        }
                    } else if ui.button("Pause").on_hover_text("Or press Esc twice anywhere").clicked() {
                        self.say("pause");
                    }
                }
            });
        });
    }

    fn toggle_voice(&mut self, on: bool) {
        if !on && !self.shared.config().consent.contains("voice") {
            self.settings = true;
            self.notice = "Allow microphone audio to go to Google first.".into();
            return;
        }
        self.shared.view().voice.clear();
        self.shared.voice_on.store(!on, SeqCst);
    }

    fn save(&mut self) {
        let result = self.shared.config().save(&self.shared.dir);
        if let Err(e) = result {
            self.notice = format!("{e:#}");
        }
        self.shared.control.revise();
    }

    fn agree(&mut self, what: &str) {
        self.shared.config().consent.insert(what.into());
        self.save();
        self.notice.clear();
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            let (mut provider, mut model) = {
                let c = self.shared.config();
                (c.provider, c.model.clone())
            };
            let before = (provider, model.clone());
            ui.horizontal(|ui| {
                ui.label("Model");
                egui::ComboBox::from_id_salt("provider").selected_text(provider.label()).show_ui(ui, |ui| {
                    for p in Provider::ALL {
                        ui.selectable_value(&mut provider, p, p.label());
                    }
                });
                if provider != before.0 {
                    model.clear();
                }
                ui.add(egui::TextEdit::singleline(&mut model).hint_text(provider.model()).desired_width(150.));
            });
            if (provider, &model) != (before.0, &before.1) {
                let mut c = self.shared.config();
                c.provider = provider;
                c.model = model;
                drop(c);
                self.save();
            }
            // Voice always uses the Gemini key, whichever model drives the mouse.
            let mut wanted = vec![provider];
            if provider != Provider::Gemini {
                wanted.push(Provider::Gemini);
            }
            for p in wanted.into_iter().filter(|p| p.needs_key()) {
                if p.key().is_some() {
                    ui.colored_label(GREEN, format!("{} key saved", p.label()));
                    continue;
                }
                let optional = if p == provider { "" } else { " (only for voice)" };
                ui.horizontal(|ui| {
                    ui.label(format!("{} key{optional}", p.label()));
                    ui.add(egui::TextEdit::singleline(&mut self.key).password(true).desired_width(130.));
                    if ui.button("Save").clicked() && !self.key.trim().is_empty() {
                        let actual = p.of_key(self.key.trim());
                        self.notice = match actual.save_key(&self.key) {
                            Ok(()) => format!("{} key saved in Windows Credential Manager.", actual.label()),
                            Err(e) => format!("{e:#}"),
                        };
                        self.key.clear();
                        if actual != p && p == provider {
                            self.shared.config().provider = actual;
                            self.shared.config().model.clear();
                        }
                        self.save();
                    }
                });
            }
            let (mut pace, mut mouse, mut keyboard) = {
                let c = self.shared.config();
                (c.pace, c.mouse, c.keyboard)
            };
            let was = (pace, mouse, keyboard);
            ui.horizontal(|ui| {
                ui.label("Pointer");
                ui.selectable_value(&mut pace, Pace::Auto, "Auto").on_hover_text("Balanced, then fast when the work repeats");
                ui.selectable_value(&mut pace, Pace::Balanced, "Balanced");
                ui.selectable_value(&mut pace, Pace::Fast, "Fast");
            });
            ui.horizontal(|ui| {
                ui.label("Bhai may use");
                ui.checkbox(&mut mouse, "Mouse");
                ui.checkbox(&mut keyboard, "Keyboard");
            });
            if was != (pace, mouse, keyboard) {
                let mut c = self.shared.config();
                (c.pace, c.mouse, c.keyboard) = (pace, mouse, keyboard);
                drop(c);
                self.save();
            }
            let (mut plan, mut blocked, mut limit) = {
                let c = self.shared.config();
                (c.plan_first, c.blocked.join(","), c.daily_steps)
            };
            let mut edited = ui.checkbox(&mut plan, "Show me the plan before starting").changed();
            ui.horizontal(|ui| {
                ui.label("Never touch");
                edited |= ui.add(egui::TextEdit::singleline(&mut blocked).hint_text("WhatsApp, my bank").desired_width(190.)).changed();
            });
            ui.horizontal(|ui| {
                ui.label("Steps per day (0 = no limit)");
                edited |= ui.add(egui::DragValue::new(&mut limit).range(0..=100_000)).changed();
            });
            if edited {
                let mut c = self.shared.config();
                c.plan_first = plan;
                c.blocked = blocked.split(',').map(String::from).collect();
                c.daily_steps = limit;
                drop(c);
                self.save();
            }
            if !self.shared.config().consent.contains("voice")
                && ui.button("Allow microphone audio to go to Google for voice").clicked()
            {
                self.agree("voice");
            }
        });
    }

    fn steer_box(&mut self, ui: &mut egui::Ui, running: bool) {
        let hint = if self.shared.view().question.is_some() {
            "Type your answer"
        } else if running {
            "Steer: add an instruction to this goal"
        } else {
            "What should I get done?"
        };
        ui.horizontal(|ui| {
            let width = ui.available_width() - 84.;
            let edit = ui.add(egui::TextEdit::singleline(&mut self.text).hint_text(hint).desired_width(width).margin(egui::vec2(8., 7.)));
            let label = if running { "Steer ↑" } else { "Start ↑" };
            let send = ui.add(egui::Button::new(RichText::new(label).color(Color32::WHITE).strong()).fill(BLUE).min_size(egui::vec2(72., 30.)));
            // Hold the mouse still while the user is writing to us.
            self.shared.control.set_composing(edit.has_focus() && !self.text.trim().is_empty());
            let entered = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if (send.clicked() || entered) && !self.text.trim().is_empty() {
                let text = std::mem::take(&mut self.text);
                self.shared.control.set_composing(false);
                self.say(&text);
            }
        });
    }
}

impl eframe::App for Hud {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        if self.shared.control.take_emergency() {
            // Input already stopped in the hook. This saves the hold.
            let _ = self.shared.engine().input("emergency stop");
            self.notice = "Stopped. Press Resume when you want me to continue.".into();
        }
        self.card(&ui.ctx().clone());
        let (goal, queued) = {
            let e = self.shared.engine();
            (e.state.current().map(|g| (g.title.clone(), g.additions.clone())), e.state.queue.len() + e.state.stack.len().saturating_sub(1))
        };
        let running = goal.is_some();
        egui::Panel::bottom("steer").show(ui, |ui| {
            ui.add_space(6.);
            if !self.notice.is_empty() {
                ui.colored_label(DIM, &self.notice);
            }
            self.steer_box(ui, running);
            ui.add_space(6.);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            self.header(ui, running);
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink(false).stick_to_bottom(!self.settings).show(ui, |ui| {
                if self.settings {
                    self.settings(ui);
                }
                if let Some((title, additions)) = &goal {
                    ui.label(RichText::new(title).size(15.).strong());
                    for a in additions {
                        ui.colored_label(BLUE, format!("↪ {a}"));
                    }
                    if queued > 0 {
                        ui.colored_label(DIM, format!("{queued} more waiting"));
                    }
                }
                let (doing, question, request, log, voice, heard) = {
                    let v = self.shared.view();
                    (v.doing.clone(), v.question.clone(), v.request.clone(), v.log.iter().rev().take(12).rev().cloned().collect::<Vec<_>>(), v.voice.clone(), v.heard.clone())
                };
                if self.shared.voice_on.load(SeqCst) || !voice.is_empty() {
                    ui.colored_label(GREEN, if heard.is_empty() { format!("Voice: {voice}") } else { format!("Voice: {voice} · “{heard}”") });
                }
                let (provider, consented) = {
                    let c = self.shared.config();
                    (c.provider, c.consented())
                };
                if let (false, Some(company)) = (consented, provider.recipient()) {
                    ui.group(|ui| {
                        ui.label(format!("{} works from pictures of your screen. While a goal runs, screenshots, control names and the goal text go to {company}. Close anything private first.", provider.label()));
                        if ui.button(format!("Allow {}", provider.label())).clicked() {
                            self.agree(provider.label());
                        }
                    });
                }
                for l in &log {
                    ui.colored_label(DIM, l);
                }
                if !doing.is_empty() {
                    ui.label(doing);
                }
                let recipe = self.shared.view().last.is_some() && !running;
                if recipe {
                    ui.colored_label(DIM, "To reuse this, type: save recipe <name>");
                }
                if let Some(q) = question {
                    ui.colored_label(AMBER, RichText::new(q).strong());
                }
                if let Some(r) = request {
                    ui.group(|ui| {
                        ui.label(RichText::new(&r.what).strong());
                        ui.colored_label(AMBER, &r.why);
                        ui.horizontal(|ui| {
                            let mut answer = None;
                            if ui.add(egui::Button::new(RichText::new("Allow once").color(Color32::WHITE)).fill(GREEN)).clicked() {
                                answer = Some(true);
                            }
                            if ui.button("Deny").clicked() {
                                answer = Some(false);
                            }
                            if answer.is_some() {
                                // Answer the request that was on screen, never one that replaced it.
                                if let Some(live) = self.shared.view().request.as_mut().filter(|l| l.approval == r.approval) {
                                    live.answer = answer;
                                }
                            }
                        });
                    });
                }
            });
        });
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }
}
