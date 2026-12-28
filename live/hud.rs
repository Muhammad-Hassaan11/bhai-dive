//! The panel: goal, current action, approvals and the steer box.
use super::{apps, skills, config::{self, Pace, Provider}, Phase, Shared, MINE};
use anyhow::Result;
use eframe::egui::{self, Color32, Key, RichText};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{sync::atomic::Ordering::SeqCst, time::{Duration, Instant}};
use windows::{core::HSTRING, Win32::{
    Foundation::{COLORREF, HWND},
    Graphics::Gdi::{CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_OR},
    UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON},
    UI::WindowsAndMessaging::{
        FindWindowW, GetWindowLongPtrW, SetLayeredWindowAttributes, SetWindowDisplayAffinity, SetWindowLongPtrW,
        GWL_EXSTYLE, LWA_ALPHA, WDA_EXCLUDEFROMCAPTURE, WS_EX_LAYERED,
    },
}};

const RED: Color32 = Color32::from_rgb(220, 38, 38);
const AMBER: Color32 = Color32::from_rgb(180, 83, 9);
const GREEN: Color32 = Color32::from_rgb(21, 128, 61);
const INK: Color32 = Color32::from_rgb(23, 23, 23);
/// Chat boxes. The owner's own lines are a shade darker.
const GREY: Color32 = Color32::from_rgb(204, 204, 209);
const GREY_MINE: Color32 = Color32::from_rgb(184, 184, 191);
const PAGE: Color32 = Color32::from_rgb(216, 216, 220);
const LINE: Color32 = Color32::from_rgb(176, 176, 182);

/// The bar at rest. It grows a little for each extra button and for settings.
const TIP: &str = "bhai tip";
const WIDTH: f32 = 241.;

const BOLD: &str = "bold";

/// A fixed name, so buttons that come and go beside the box never take the keyboard from it.
const TYPE_BOX: &str = "bhai type box";

struct Hud {
    shared: &'static Shared,
    text: String,
    key: String,
    /// When the owner last typed in the box.
    wrote: Option<Instant>,
    settings: bool,
    /// Saved goals, read again each time the menu opens.
    saved: Option<Vec<config::Recipe>>,
    notice: String,
    /// Where the bar itself is on screen, whatever is open above or below it.
    anchor: Option<egui::Pos2>,
    bar_height: f32,
    /// The bar is in the top half of the screen, so the chat opens downward.
    below: bool,
    /// Shrunk to the word Bhai.
    mini: bool,
    folded: bool,
    /// The window size and place last asked for, when, and whether it got there.
    sent: Option<(egui::Vec2, egui::Pos2, Instant, bool)>,
    /// The answer already given a position, so the owner can drag it.
    placed: Option<String>,
    window: isize,
    /// The boxes drawn this frame, and the shape the window has now.
    boxes: Vec<(egui::Rect, f32)>,
    shape: Vec<[i32; 5]>,
}

/// Somewhere on screen that leaves `area` free, as near the usual place as the edges allow.
fn beside(area: egui::Rect, usual: egui::Pos2, size: egui::Vec2, screen: egui::Vec2) -> egui::Pos2 {
    let (right, low, middle) = (screen.x - size.x - 4., screen.y - size.y - 50., (screen.x - size.x) / 2.);
    [usual, egui::pos2(middle, low), egui::pos2(middle, 4.), egui::pos2(4., low), egui::pos2(right, low), egui::pos2(4., 4.), egui::pos2(right, 4.)]
        .into_iter()
        .find(|p| !egui::Rect::from_min_size(*p, size).intersects(area))
        .unwrap_or(egui::pos2(right, 4.))
}

/// Top left corner of a window of this size that keeps the bar where it is and stays on screen.
fn place(bar: egui::Pos2, size: egui::Vec2, bar_height: f32, below: bool, screen: egui::Vec2) -> egui::Pos2 {
    let y = if below { bar.y } else { bar.y + bar_height - size.y };
    // A bar on a second monitor is left alone.
    let x = if (0. ..screen.x).contains(&bar.x) { bar.x.min(screen.x - size.x).max(0.) } else { bar.x };
    egui::pos2(x, y)
}

pub fn run(shared: &'static Shared) -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Bhai")
            .with_icon(icon())
            .with_inner_size([WIDTH, 38.])
            .with_decorations(false)
            .with_resizable(false)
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
            let window = match cc.window_handle().map(|h| h.as_raw()) {
                Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
                _ => 0,
            };
            let c = shared.config();
            let settings = c.provider.needs_key() && c.provider.key().is_none();
            drop(c);
            Ok(Box::new(Hud::new(shared, settings, window)))
        }),
    )
    .map_err(|e| anyhow::anyhow!("Cannot open the panel: {e}"))
}

/// A rounded box. The window itself is see-through.
fn bubble() -> egui::Frame {
    egui::Frame::new()
        .fill(GREY)
        .stroke(egui::Stroke::new(1., Color32::from_rgba_unmultiplied(0, 0, 0, 28)))
        .corner_radius(16.)
        .inner_margin(egui::Margin::symmetric(12, 8))
}

/// Three dots, drawn so they look the same whatever fonts are installed.
/// Names a control while the mouse is over it. The window is cut to its boxes, so a floating
/// tooltip would be cut away too. The tab on the bar shows the name instead.
fn tip(response: egui::Response, text: &str) -> egui::Response {
    if response.hovered() {
        response.ctx.data_mut(|d| d.insert_temp(egui::Id::unique(TIP), text.to_string()));
    }
    response
}

fn dots(ui: &mut egui::Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(18., 24.), egui::Sense::click());
    if response.hovered() {
        ui.painter().circle_filled(rect.center(), 9., GREY_MINE);
    }
    for y in [-5., 0., 5.] {
        ui.painter().circle_filled(rect.center() + egui::vec2(0., y), 1.6, INK);
    }
    tip(response, "Settings")
}

/// The name in bold, with a red circle as the dot of its i.
fn logo(ui: &mut egui::Ui) -> egui::Response {
    const SIZE: f32 = 17.;
    let font = egui::FontId::new(SIZE, egui::FontFamily::Name(BOLD.into()));
    // The i without its own dot.
    let [start, i] = ["Bha", "ı"].map(|t| ui.painter().layout_no_wrap(t.into(), font.clone(), INK));
    let (wide, tall) = (start.size().x, start.size().y);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(wide + i.size().x, tall), egui::Sense::click_and_drag());
    let dot = rect.min + egui::vec2(wide + i.size().x / 2., SIZE * 0.4);
    ui.painter().galley(rect.min, start, INK);
    ui.painter().galley(rect.min + egui::vec2(wide, 0.), i, INK);
    ui.painter().circle_filled(dot, 2.6, RED);
    response
}

#[derive(Clone, Copy)]
enum Icon {
    Mic,
    MicOff,
    Pause,
    Resume,
    Stop,
}

/// A small button with a drawn icon, in a colored box when `fill` is given.
fn icon_button(ui: &mut egui::Ui, icon: Icon, color: Color32, fill: Option<Color32>, name: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(26., 24.), egui::Sense::click());
    let back = fill.or(response.hovered().then_some(GREY_MINE));
    let (p, c) = (ui.painter(), rect.center());
    if let Some(b) = back {
        p.rect_filled(rect, 8., b);
    }
    let line = egui::Stroke::new(1.5, color);
    match icon {
        Icon::Mic | Icon::MicOff => {
            p.rect_filled(egui::Rect::from_center_size(c - egui::vec2(0., 2.5), egui::vec2(5., 9.)), 2.5, color);
            // The holder is a half circle under the microphone.
            let holder = (0..=12).map(|i| {
                let a = std::f32::consts::PI * i as f32 / 12.;
                c + egui::vec2(a.cos() * 5., a.sin() * 5. - 1.)
            });
            p.add(egui::Shape::line(holder.collect(), line));
            p.line_segment([c + egui::vec2(0., 4.), c + egui::vec2(0., 7.5)], line);
            if matches!(icon, Icon::MicOff) {
                p.line_segment([c + egui::vec2(-7., -7.), c + egui::vec2(7., 7.)], egui::Stroke::new(2., RED));
            }
        }
        Icon::Pause => {
            for x in [-3., 3.] {
                p.rect_filled(egui::Rect::from_center_size(c + egui::vec2(x, 0.), egui::vec2(3., 11.)), 1., color);
            }
        }
        Icon::Stop => {
            p.rect_filled(egui::Rect::from_center_size(c, egui::vec2(10., 10.)), 2., color);
        }
        Icon::Resume => {
            let shape = vec![c + egui::vec2(-4., -6.), c + egui::vec2(6., 0.), c + egui::vec2(-4., 6.)];
            p.add(egui::Shape::convex_polygon(shape, color, egui::Stroke::NONE));
        }
    }
    tip(response, name)
}

fn pill(text: &str, color: Color32) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).color(color)).corner_radius(13.).min_size(egui::vec2(0., 26.))
}

/// How solid the boxes are, out of 255.
const SOLID: u8 = 178;

fn pixels(boxes: &[(egui::Rect, f32)], scale: f32) -> Vec<[i32; 5]> {
    let px = |v: f32| (v * scale).round() as i32;
    boxes.iter().map(|(r, round)| [px(r.min.x), px(r.min.y), px(r.max.x), px(r.max.y), px(round * 2.)]).collect()
}

/// Cuts the window to its rounded boxes and makes them see-through. Nothing exists between the
/// boxes, so there is nothing to show black and clicks there reach the window behind.
fn cut_out(h: HWND, boxes: &[(egui::Rect, f32)], scale: f32) {
    unsafe {
        let whole = CreateRectRgn(0, 0, 0, 0);
        for [l, t, r, b, round] in pixels(boxes, scale) {
            // The right and bottom edges are not part of a region.
            let part = CreateRoundRectRgn(l, t, r + 1, b + 1, round, round);
            CombineRgn(Some(whole), Some(whole), Some(part), RGN_OR);
            let _ = DeleteObject(part.into());
        }
        // Windows owns the region from here.
        SetWindowRgn(h, Some(whole), true);
        see_through(h);
    }
}

fn see_through(h: HWND) {
    unsafe {
        let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
        if style & WS_EX_LAYERED.0 as isize == 0 {
            SetWindowLongPtrW(h, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), SOLID, LWA_ALPHA);
        }
    }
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
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(5., 6.);
        s.spacing.button_padding = egui::vec2(8., 3.);
        s.spacing.interact_size.y = 24.;
        for (kind, size) in [(egui::TextStyle::Body, 13.), (egui::TextStyle::Button, 12.5), (egui::TextStyle::Small, 11.)] {
            s.text_styles.insert(kind, egui::FontId::proportional(size));
        }
        let v = &mut s.visuals;
        v.panel_fill = PAGE;
        v.window_fill = PAGE;
        v.override_text_color = None;
        v.extreme_bg_color = Color32::from_rgb(222, 222, 226);
        v.selection.bg_fill = Color32::from_rgb(254, 226, 226);
        v.selection.stroke = egui::Stroke::new(1., RED);
        let round = egui::CornerRadius::same(10);
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = round;
            w.fg_stroke = egui::Stroke::new(1., INK);
        }
        v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1., LINE);
        v.widgets.inactive.weak_bg_fill = PAGE;
        v.widgets.inactive.bg_stroke = egui::Stroke::new(1., LINE);
        v.widgets.hovered.weak_bg_fill = GREY_MINE;
    });
    // Segoe UI covers Urdu script, which the bundled font does not.
    let mut fonts = egui::FontDefinitions::default();
    for (name, file) in [("segoe", "segoeui.ttf"), ("segoe bold", "segoeuib.ttf")] {
        if let Ok(bytes) = std::fs::read(format!("C:\\Windows\\Fonts\\{file}")) {
            fonts.font_data.insert(name.into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        }
    }
    let mut plain = fonts.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
    if fonts.font_data.contains_key("segoe") {
        plain.insert(0, "segoe".into());
    }
    let mut bold = plain.clone();
    if fonts.font_data.contains_key("segoe bold") {
        bold.insert(0, "segoe bold".into());
    }
    fonts.families.insert(egui::FontFamily::Proportional, plain);
    fonts.families.insert(egui::FontFamily::Name(BOLD.into()), bold);
    ctx.set_fonts(fonts);
}

impl Hud {
    fn new(shared: &'static Shared, settings: bool, window: isize) -> Self {
        Self {
            shared,
            text: String::new(),
            key: String::new(),
            wrote: None,
            settings,
            saved: None,
            notice: String::new(),
            anchor: None,
            bar_height: 38.,
            below: false,
            mini: false,
            // The owner opens the chat with the arrow when they want to read it.
            folded: true,
            sent: None,
            placed: None,
            window,
            boxes: vec![],
            shape: vec![],
        }
    }

    fn card(&mut self, ctx: &egui::Context) {
        if self.shared.view().avoid.is_some() {
            self.placed = None;
            return;
        }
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
            .with_inner_size(size);
        let builder = if self.placed.as_ref() == Some(&card.text) {
            builder
        } else {
            self.placed = Some(card.text.clone());
            builder.with_position([card.x as f32 / scale + 24., card.y as f32 / scale + 16.])
        };
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("card"), builder, |ui, _| {
            hide_from_capture("Bhai answer");
            if let Ok(h) = unsafe { FindWindowW(None, &HSTRING::from("Bhai answer")) } {
                cut_out(h, &[(ui.max_rect(), 16.)], ui.ctx().pixels_per_point());
            }
            egui::CentralPanel::default().frame(bubble()).show(ui, |ui| {
                let grab = ui.interact(ui.max_rect(), ui.scope_id().with("grab"), egui::Sense::drag());
                if grab.drag_started() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                ui.horizontal(|ui| {
                    ui.colored_label(INK, RichText::new("Bhai").strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close = ui.add(pill("×", INK)).clicked();
                    });
                });
                egui::ScrollArea::vertical().show(ui, |ui| ui.label(RichText::new(&card.text).size(14.)));
            });
            close |= ui.input(|i| i.viewport().close_requested());
        });
        if close {
            self.placed = None;
            self.shared.view().card = None;
        }
    }

    fn say(&mut self, text: &str) {
        self.notice = match self.shared.say(text) {
            // The chat already shows these.
            Ok(s) if s.starts_with("Goal: ") || s.starts_with("Steered") => String::new(),
            Ok(s) => s,
            Err(e) => format!("{e:#}"),
        };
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
        let rect = bubble().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let (mut provider, mut model) = {
                let c = self.shared.config();
                (c.provider, c.model.clone())
            };
            let before = (provider, model.clone());
            ui.horizontal_wrapped(|ui| {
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
                ui.horizontal_wrapped(|ui| {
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
            ui.horizontal_wrapped(|ui| {
                ui.label("Pointer");
                tip(ui.selectable_value(&mut pace, Pace::Auto, "Auto"), "Fast when the work repeats");
                tip(ui.selectable_value(&mut pace, Pace::Balanced, "Balanced"), "Normal pointer speed");
                tip(ui.selectable_value(&mut pace, Pace::Fast, "Fast"), "Fastest pointer");
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Bhai may use");
                tip(ui.checkbox(&mut mouse, "Mouse"), "Let Bhai move the mouse");
                tip(ui.checkbox(&mut keyboard, "Keyboard"), "Let Bhai type");
            });
            if was != (pace, mouse, keyboard) {
                let mut c = self.shared.config();
                (c.pace, c.mouse, c.keyboard) = (pace, mouse, keyboard);
                drop(c);
                self.save();
            }
            let mut pictures = self.shared.config().pictures;
            if ui.checkbox(&mut pictures, "Use screen pictures (needed for Blender and drawings)").changed() {
                self.shared.config().pictures = pictures;
                self.save();
            }
            let (mut plan, mut blocked, mut limit) = {
                let c = self.shared.config();
                (c.plan_first, c.blocked.join(","), c.daily_steps)
            };
            let mut edited = tip(ui.checkbox(&mut plan, "Show me the plan before starting"), "Ask before every new goal").changed();
            ui.horizontal_wrapped(|ui| {
                ui.label("Never touch");
                edited |= ui.add(egui::TextEdit::singleline(&mut blocked).hint_text("WhatsApp, my bank").desired_width(190.)).changed();
            });
            ui.horizontal_wrapped(|ui| {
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
            if tip(ui.add(pill("Skills folder", INK)), "Add or change skills, one text file each").clicked() {
                self.notice = match skills::show(&self.shared.dir).and_then(|f| apps::folder(&f)) {
                    Ok(_) => String::new(),
                    Err(e) => format!("{e:#}"),
                };
            }
            let mut sounds = !self.shared.config().quiet;
            if tip(ui.checkbox(&mut sounds, "Sound when done or when I am needed"), "A short Windows sound").changed() {
                self.shared.config().quiet = !sounds;
                self.save();
            }
            if self.shared.engine().state.current().is_none() {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Start from");
                    for (name, goal) in config::READY {
                        if tip(ui.add(pill(name, INK)), "Puts it in the box. Change it, then Enter").clicked() {
                            self.text = goal.to_string();
                            self.settings = false;
                        }
                    }
                });
                let saved = self.saved.get_or_insert_with(|| config::recipes(&self.shared.dir).unwrap_or_default()).clone();
                if !saved.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Saved");
                        for r in saved {
                            let name = if r.name == config::LAST { "Last goal again" } else { &r.name };
                            let about: String = r.goal.chars().take(40).collect();
                            if tip(ui.add(pill(name, GREEN)), &format!("Start: {about}")).clicked() {
                                self.settings = false;
                                self.say(&format!("run recipe {}", r.name));
                            }
                        }
                    });
                }
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("Place");
                for (name, part) in [("Top", 0.), ("Middle", 0.5), ("Bottom", 1.)] {
                    let screen = ui.input(|i| i.viewport().monitor_size);
                    if let (true, Some(m)) = (tip(ui.add(pill(name, INK)), "Move the bar here").clicked(), screen) {
                        // Clear of the taskbar at the bottom.
                        let y = 8. + (m.y - self.bar_height - 72.) * part;
                        self.anchor = Some(egui::pos2((m.x - WIDTH) / 2., y));
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                if tip(ui.add(pill("Stop this goal", RED)), "End the goal now").clicked() {
                    self.say("cancel");
                }
                if tip(ui.add(pill("Close Bhai", INK)), "Stop and close Bhai").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            if !self.shared.config().consent.contains("voice")
                && ui.button("Allow microphone audio to go to Google for voice").clicked()
            {
                self.agree("voice");
            }
        }).response.rect;
        self.mark(ui, rect, 16.);
    }

    /// The one bar that is always there: Bhai, the text, voice, pause and the three dots.
    fn bar(&mut self, ui: &mut egui::Ui, running: bool) {
        let asking = self.shared.view().question.is_some();
        let held = self.shared.control.held();
        let mini = self.mini;
        let rect = egui::Frame::new()
            .fill(GREY)
            .stroke(egui::Stroke::new(1., Color32::from_rgba_unmultiplied(0, 0, 0, 36)))
            .corner_radius(19.)
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let name = logo(ui);
                    if name.drag_started() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    if name.clicked() {
                        self.mini = !self.mini;
                        self.settings = false;
                    }
                    tip(name, if self.mini { "Click to open, drag to move" } else { "Click to shrink, drag to move" });
                    if mini {
                        self.shared.control.set_composing(false);
                        return;
                    }
                    ui.add_space(6.);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if dots(ui).clicked() {
                            self.settings = !self.settings;
                            self.saved = None;
                        }
                        // One icon that is always there and changes with the state.
                        if !running {
                            icon_button(ui, Icon::Stop, RED, None, "Stopped. No goal is running");
                        } else if held {
                            if icon_button(ui, Icon::Resume, GREEN, None, "Paused. Click to resume").clicked() {
                                self.say("resume");
                            }
                        } else if icon_button(ui, Icon::Pause, INK, None, "Working. Click to pause").clicked() {
                            self.say("pause");
                        }
                        let on = self.shared.voice_on.load(SeqCst);
                        if on {
                            let muted = self.shared.muted.load(SeqCst);
                            if icon_button(ui, if muted { Icon::MicOff } else { Icon::Mic }, INK, None, if muted { "Unmute" } else { "Mute" }).clicked() {
                                self.shared.muted.store(!muted, SeqCst);
                            }
                        }
                        // Always a red box. Darker while the voice call is on.
                        let red = if on { Color32::from_rgb(127, 29, 29) } else { RED };
                        if icon_button(ui, Icon::Mic, Color32::WHITE, Some(red), if on { "End voice" } else { "Voice" }).clicked() {
                            self.toggle_voice(on);
                        }
                        let ready = !self.text.trim().is_empty();
                        let send = ready && {
                            let arrow = egui::Button::new(RichText::new("↑").size(14.).color(Color32::WHITE)).fill(RED).corner_radius(12.).min_size(egui::vec2(24., 24.));
                            tip(ui.add(arrow), if running { "Change the goal" } else { "Start" }).clicked()
                        };
                        let hint = if asking { "Type your answer" } else if running { "Steer" } else { "Type" };
                        let edit = ui.add(egui::TextEdit::singleline(&mut self.text).id(egui::Id::unique(TYPE_BOX)).hint_text(hint).frame(egui::Frame::NONE).align(egui::Align2::LEFT_CENTER).min_size(egui::vec2(0., 24.)).desired_width(ui.available_width()));
                        // Hold the mouse still while the user is writing to us.
                        // Words left in the box must not stop the work for good.
                        if edit.changed() {
                            self.wrote = Some(Instant::now());
                        }
                        let writing = self.wrote.is_some_and(|w| w.elapsed() < Duration::from_secs(4));
                        self.shared.control.set_composing(edit.has_focus() && ready && writing);
                        let entered = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        if (send || entered) && ready {
                            let text = std::mem::take(&mut self.text);
                            self.shared.control.set_composing(false);
                            self.say(&text);
                            edit.request_focus();
                        }
                    });
                });
            }).response.rect;
        self.bar_height = rect.height();
        self.mark(ui, rect, 19.);
    }

    /// What Bhai is doing, in two or three words.
    fn status(&self, running: bool) -> (Color32, String) {
        let grey = Color32::from_rgb(110, 110, 116);
        let v = self.shared.view();
        let (phase, asked, asking, ended) = (v.phase, v.request.is_some(), v.question.is_some(), v.ended);
        drop(v);
        if !running {
            return match ended {
                Some("Finished") => (GREEN, "Finished".into()),
                Some(other) => (grey, other.into()),
                None => (grey, "Ready".into()),
            };
        }
        if self.shared.control.taken_over() {
            return (AMBER, "You took over. Press Resume".into());
        }
        if self.shared.control.held() {
            return (AMBER, "Paused".into());
        }
        if asked {
            return (AMBER, "Waiting: Allow or Deny".into());
        }
        if asking {
            return (AMBER, "Waiting for your answer".into());
        }
        if phase == Phase::Yielding {
            return (AMBER, "You have the mouse".into());
        }
        let steps = self.shared.engine().state.current().map(|g| (g.steps.iter().filter(|s| s.done.is_some()).count(), g.steps.len()));
        match steps {
            Some((done, all)) if all > 0 => (RED, format!("Working, step {} of {all}", (done + 1).min(all))),
            _ => (RED, "Planning".into()),
        }
    }

    /// The status, joined to the side of the bar where the chat opens. Its arrow points the way
    /// the chat will move.
    fn tab(&mut self, ui: &mut egui::Ui, running: bool) {
        const TALL: f32 = 19.;
        let (color, mut text) = self.status(running);
        if let Some(name) = ui.data_mut(|d| d.remove_temp::<String>(egui::Id::unique(TIP))) {
            text = name;
            // Shows the status again soon after the mouse leaves.
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        let text = ui.painter().layout_no_wrap(text, egui::FontId::proportional(11.5), INK);
        let arrow = if self.has_chat(running) { 18. } else { 0. };
        let (row, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), TALL), egui::Sense::hover());
        let rect = egui::Rect::from_center_size(row.center(), egui::vec2(text.size().x + arrow + 36., TALL));
        let response = ui.interact(rect, ui.scope_id().with("fold"), egui::Sense::click());
        let fill = if response.hovered() && arrow > 0. { GREY_MINE } else { GREY };
        let (top, bottom) = if self.below { (0, 9) } else { (9, 0) };
        ui.painter().rect_filled(rect, egui::CornerRadius { nw: top, ne: top, sw: bottom, se: bottom }, fill);
        let left = rect.left_center();
        ui.painter().circle_filled(left + egui::vec2(13., 0.), 3.5, color);
        ui.painter().galley(left + egui::vec2(22., -text.size().y / 2.), text, INK);
        if arrow > 0. {
            let tip = if self.folded != self.below { -2. } else { 2. };
            let points = [(-4., -tip), (0., tip), (4., -tip)].map(|(x, y)| rect.right_center() + egui::vec2(x - 15., y));
            ui.painter().add(egui::Shape::line(points.to_vec(), egui::Stroke::new(1.8, INK)));
        }
        // Reaches into the bar, so the two are one shape.
        let joined = if self.below { rect.with_min_y(rect.min.y - 10.) } else { rect.with_max_y(rect.max.y + 10.) };
        self.boxes.push((joined, 9.));
        let response = if arrow > 0. { tip(response, if self.folded { "Show chat" } else { "Hide chat" }) } else { response };
        if response.clicked() && arrow > 0. {
            self.folded = !self.folded;
        }
    }

    fn has_chat(&self, running: bool) -> bool {
        running || !self.shared.view().log.is_empty()
    }

    /// Remembers where a box is, so the window can be cut to it.
    fn mark(&mut self, ui: &egui::Ui, rect: egui::Rect, round: f32) {
        let seen = rect.intersect(ui.clip_rect());
        if seen.is_positive() {
            self.boxes.push((seen, round));
        }
    }

    fn message(&mut self, ui: &mut egui::Ui, text: &str, mine: bool) {
        let layout = if mine { egui::Layout::right_to_left(egui::Align::Min) } else { egui::Layout::left_to_right(egui::Align::Min) };
        let rect = ui.with_layout(layout, |ui| {
            let frame = if mine { bubble().fill(GREY_MINE) } else { bubble() };
            frame.show(ui, |ui| {
                ui.set_max_width(ui.available_width() * 0.9);
                ui.add(egui::Label::new(RichText::new(text).color(INK)).wrap());
            }).response.rect
        }).inner;
        self.mark(ui, rect, 16.);
    }

    fn chat(&mut self, ui: &mut egui::Ui, goal: &Option<String>, queued: usize) {
        if self.settings {
            self.settings(ui);
        }
        if let Some(title) = goal.as_ref().filter(|_| !self.folded) {
            let rect = bubble().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(if queued > 0 { format!("Goal, {queued} more waiting") } else { "Goal".into() }).small().color(RED));
                ui.add(egui::Label::new(RichText::new(title).strong().color(INK)).wrap());
                let steps = self.shared.engine().state.current().map(|g| g.steps.clone()).unwrap_or_default();
                let now = steps.iter().position(|s| s.done.is_none());
                for (i, s) in steps.iter().enumerate() {
                    let line = format!("{} {}", if s.done.is_some() { "✓".into() } else { format!("{}.", i + 1) }, s.text);
                    let line = RichText::new(line).size(12.).color(if s.done.is_some() { GREEN } else { INK });
                    ui.add(egui::Label::new(if now == Some(i) { line.strong() } else { line }).wrap());
                }
                ui.horizontal_wrapped(|ui| {
                    if self.shared.control.held() && tip(ui.add(pill("Resume", GREEN)), "Continue the goal").clicked() {
                        self.say("resume");
                    }
                    if tip(ui.add(pill("Stop goal", RED)), "End the goal now").clicked() {
                        self.say("cancel");
                    }
                });
            }).response.rect;
            self.mark(ui, rect, 16.);
        }
        // Every line is its own box: the owner's on the right, Bhai's on the left.
        let lines: Vec<String> = self.shared.view().log.iter().filter(|l| !l.starts_with("? May I: ")).cloned().collect();
        for l in lines.iter().skip(if self.folded { lines.len() } else { 0 }) {
            match l.strip_prefix(MINE) {
                Some(mine) => self.message(ui, mine, true),
                None => self.message(ui, l.strip_prefix("? ").unwrap_or(l), false),
            }
        }
        let (doing, question, request, voice, heard) = {
            let v = self.shared.view();
            (v.doing.clone(), v.question.clone(), v.request.clone(), v.voice.clone(), v.heard.clone())
        };
        if self.shared.voice_on.load(SeqCst) || !voice.is_empty() {
            let line = if heard.is_empty() { format!("Voice: {voice}") } else { format!("Voice: {voice} · “{heard}”") };
            self.message(ui, &line, false);
        }
        let (provider, consented) = {
            let c = self.shared.config();
            (c.provider, c.consented())
        };
        if let (false, Some(company)) = (consented, provider.recipient()) {
            let rect = bubble().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(format!("While a goal runs, the text and controls on your screen and your goal go to {company}. Pictures go too only if you turn them on in Settings. Close anything private first."));
                if ui.add(pill(&format!("Allow {}", provider.label()), GREEN)).clicked() {
                    self.agree(provider.label());
                }
            }).response.rect;
            self.mark(ui, rect, 16.);
        }
        if !self.notice.is_empty() {
            let notice = self.notice.clone();
            self.message(ui, &notice, false);
        } else if !self.folded && goal.is_some() && !doing.is_empty() && question.is_none() && request.is_none() && !lines.iter().any(|l| l.contains(&doing)) {
            self.message(ui, &doing, false);
        }
        if let Some(q) = question.filter(|q| self.folded || !lines.iter().any(|l| l.contains(q))) {
            self.message(ui, &q, false);
        }
        if !self.folded && goal.is_none() && !lines.is_empty() {
            let clear = tip(ui.add(pill("Clear chat", INK)), "Remove these messages");
            self.mark(ui, clear.rect, 13.);
            if clear.clicked() {
                self.shared.view().log.clear();
            }
        }
        if let Some(r) = request {
            let rect = bubble().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(&r.what).strong().color(INK));
                ui.colored_label(AMBER, &r.why);
                ui.horizontal(|ui| {
                    let mut answer = None;
                    if tip(ui.add(pill("Allow", Color32::WHITE).fill(GREEN)), "Let Bhai do this once").clicked() {
                        answer = Some(true);
                    }
                    if tip(ui.add(pill("Deny", INK)), "Do not do this").clicked() {
                        answer = Some(false);
                    }
                    if answer.is_some() {
                        // Answer the request that was on screen, never one that replaced it.
                        if let Some(live) = self.shared.view().request.as_mut().filter(|l| l.approval == r.approval) {
                            live.answer = answer;
                        }
                    }
                });
            }).response.rect;
            self.mark(ui, rect, 16.);
        }
    }

    /// The chat, with a gap toward the bar only when there is something to show.
    fn scroll(&mut self, ui: &mut egui::Ui, goal: &Option<String>, queued: usize, gap: f32) {
        let empty = self.boxes.len();
        // Longer chats scroll instead of covering the screen.
        let tall = if self.settings { 320. } else { 190. };
        let top = ui.cursor().min.y;
        if self.below {
            ui.add_space(gap);
        }
        egui::ScrollArea::vertical()
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .max_height(tall)
            .min_scrolled_height(tall)
            .stick_to_bottom(!self.settings)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = gap;
                self.chat(ui, goal, queued);
            });
        if !self.below && self.boxes.len() > empty && ui.cursor().min.y > top {
            ui.add_space(gap);
        }
    }

    /// The bar and the chat beside it. Returns the size of both.
    fn panel(&mut self, ui: &mut egui::Ui, goal: &Option<String>, queued: usize) -> egui::Vec2 {
        let running = goal.is_some();
        // Bhai opens by itself when it needs the owner.
        self.mini &= {
            let v = self.shared.view();
            v.request.is_none() && v.question.is_none()
        };
        let width = if self.mini {
            64.
        } else if self.settings {
            290.
        } else {
            WIDTH + 31. * self.shared.voice_on.load(SeqCst) as u8 as f32
        };
        let (mini, below) = (self.mini, self.below);
        // While Bhai draws, only the bar stays, so it can step aside and still be seen.
        let folded = self.folded;
        let drawing = self.shared.view().avoid.is_some();
        self.folded |= drawing;
        let used = ui
            .vertical(|ui| {
                ui.set_width(width);
                let gap = std::mem::take(&mut ui.spacing_mut().item_spacing.y);
                if mini {
                    self.bar(ui, running);
                } else if below {
                    self.bar(ui, running);
                    self.tab(ui, running);
                    self.scroll(ui, goal, queued, gap);
                } else {
                    self.scroll(ui, goal, queued, gap);
                    self.tab(ui, running);
                    self.bar(ui, running);
                }
            })
            .response
            .rect
            .height();
        if drawing {
            self.folded = folded;
        }
        egui::vec2(width, used.ceil())
    }

    /// Keeps the window exactly as big as what it shows, with the bar staying where the owner put it.
    fn fit(&mut self, ctx: &egui::Context, size: egui::Vec2) {
        let (outer, screen) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().monitor_size));
        let Some(screen) = screen else { return };
        let mut bar = self.anchor.unwrap_or(egui::pos2((screen.x - WIDTH) / 2., screen.y - 64. - self.bar_height));
        // While a button is down the owner may still be dragging. Far off screen, Bhai moved the
        // window aside for a moment to click under it.
        let dragging = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0;
        if dragging {
            return;
        }
        let avoid = self.shared.view().avoid.map(|[l, t, r, b]| {
            let scale = ctx.pixels_per_point();
            egui::Rect::from_min_max(egui::pos2(l as f32, t as f32) / scale, egui::pos2(r as f32, b as f32) / scale)
        });
        // Where Bhai itself put the bar for a while is not where the owner wants it.
        if avoid.is_some() {
        } else if let (Some(o), Some((sent_size, at, when, arrived))) = (outer.filter(|o| o.min.x > -10_000.), &mut self.sent) {
            let off = o.min.distance(*at);
            *arrived |= off < 3.;
            if off >= 3. && (*arrived || when.elapsed() > Duration::from_millis(600)) {
                bar = if self.below { o.min } else { egui::pos2(o.min.x, o.min.y + sent_size.y - self.bar_height) };
            }
        }
        self.anchor = Some(bar);
        let below = bar.y + self.bar_height / 2. < screen.y / 2. - 1.;
        if below != self.below {
            // The next frame draws the chat on the other side. Move only then.
            self.below = below;
            if let Some((_, at, ..)) = &mut self.sent {
                *at = outer.map_or(*at, |o| o.min);
            }
            ctx.request_repaint();
            return;
        }
        let at = place(bar, size, self.bar_height, below, screen);
        let at = avoid.map_or(at, |a| beside(a, at, size, screen));
        let same = self.sent.is_some_and(|(s, p, ..)| (s - size).abs().max_elem() < 1. && p.distance(at) < 1.);
        if !same {
            self.sent = Some((size, at, Instant::now(), false));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(at));
        }
    }
}

impl eframe::App for Hud {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        // Only the soft edge of a box ever touches this.
        [0.8, 0.8, 0.82, 1.]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        if self.shared.control.take_emergency() {
            // Input already stopped in the hook. This saves the hold.
            let _ = self.shared.engine().input("emergency stop");
            self.notice = "Stopped. Press Resume when you want me to continue.".into();
        }
        let ctx = ui.ctx().clone();
        self.boxes.clear();
        self.card(&ctx);
        let (goal, queued) = {
            let e = self.shared.engine();
            (e.state.current().map(|g| g.title.clone()), e.state.queue.len() + e.state.stack.len().saturating_sub(1))
        };
        let size = self.panel(ui, &goal, queued);
        self.fit(&ctx, size);
        let (h, scale) = (HWND(self.window as *mut _), ctx.pixels_per_point());
        let shape = pixels(&self.boxes, scale);
        if self.window != 0 && shape != self.shape {
            cut_out(h, &self.boxes, scale);
            self.shape = shape;
        } else if self.window != 0 {
            // The window library rewrites the style now and then.
            see_through(h);
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(hud: &mut Hud, ctx: &egui::Context, events: Vec<egui::Event>) {
        let input = egui::RawInput { events, ..Default::default() };
        ctx.run_ui(input, |ui| hud.bar(ui, false)).textures_delta.clear();
    }

    fn type_into(hud: &mut Hud, ctx: &egui::Context, keys: &str) {
        for c in keys.chars() {
            let key = |pressed| egui::Event::Key {
                key: match c {
                    ' ' => Key::Space,
                    '\n' => Key::Enter,
                    _ => Key::A,
                },
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Default::default(),
            };
            let mut events = vec![key(true)];
            if c != '\n' {
                events.push(egui::Event::Text(c.to_string()));
            }
            for events in [events, vec![key(false)]] {
                show(hud, ctx, events);
            }
        }
    }

    #[test]
    fn a_sentence_is_typed_whole_and_sent_only_by_enter() {
        let dir = tempfile::tempdir().unwrap();
        let shared: &'static Shared = Box::leak(Box::new(Shared::open(dir.path()).unwrap()));
        let mut hud = Hud::new(shared, false, 0);
        let ctx = egui::Context::default();
        style(&ctx);
        show(&mut hud, &ctx, vec![]);
        show(&mut hud, &ctx, vec![]);
        ctx.memory_mut(|m| m.request_focus(egui::Id::unique(TYPE_BOX)));
        type_into(&mut hud, &ctx, "open google");
        assert_eq!(hud.text, "open google");
        assert!(shared.engine().state.current().is_none(), "nothing is sent while typing");
        type_into(&mut hud, &ctx, "\n");
        assert_eq!(shared.engine().state.current().unwrap().title, "open google");
    }

    #[test]
    fn the_chat_scrolls_both_ways_without_a_scroll_bar() {
        let dir = tempfile::tempdir().unwrap();
        let shared: &'static Shared = Box::leak(Box::new(Shared::open(dir.path()).unwrap()));
        for i in 0..30 {
            shared.log(format!("line {i}"));
        }
        let mut hud = Hud::new(shared, false, 0);
        assert!(hud.folded, "the chat is closed until the owner opens it");
        hud.folded = false;
        let ctx = egui::Context::default();
        style(&ctx);
        let mut time = 0.;
        // Turns the wheel, lets it settle, and gives back the boxes in view.
        let mut wheel = |by: f32| {
            for i in 0..40 {
                time += 0.05;
                let mut events = vec![egui::Event::PointerMoved(egui::pos2(60., 60.))];
                if i == 2 && by != 0. {
                    events.push(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0., by), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Default::default() });
                }
                hud.boxes.clear();
                let input = egui::RawInput { events, time: Some(time), ..Default::default() };
                ctx.run_ui(input, |ui| {
                    hud.panel(ui, &None, 0);
                }).textures_delta.clear();
            }
            hud.boxes.clone()
        };
        let bottom = wheel(0.);
        let up = wheel(70.);
        assert_ne!(bottom, up, "wheel up shows older lines");
        assert_ne!(wheel(-30.), up, "wheel down moves back");
        assert_eq!(wheel(-500.), bottom, "and reaches the newest line");
    }

    #[test]
    fn the_bar_stays_put_and_the_chat_opens_toward_the_middle() {
        let screen = egui::vec2(1536., 864.);
        let (small, tall) = (egui::vec2(210., 38.), egui::vec2(290., 300.));
        // At the bottom the window grows upward, at the top downward.
        let low = egui::pos2(600., 760.);
        assert_eq!(place(low, small, 38., false, screen), low);
        assert_eq!(place(low, tall, 38., false, screen).y + tall.y, low.y + 38.);
        let high = egui::pos2(600., 8.);
        assert_eq!(place(high, tall, 38., true, screen), high);
        // At the right edge it opens inward.
        assert_eq!(place(egui::pos2(1320., 8.), tall, 38., true, screen).x, 1536. - 290.);
    }

    #[test]
    fn a_small_bhai_opens_when_it_needs_an_answer() {
        let dir = tempfile::tempdir().unwrap();
        let shared: &'static Shared = Box::leak(Box::new(Shared::open(dir.path()).unwrap()));
        let mut hud = Hud::new(shared, false, 0);
        hud.mini = true;
        let ctx = egui::Context::default();
        style(&ctx);
        let size = |hud: &mut Hud| {
            let mut size = egui::Vec2::ZERO;
            ctx.run_ui(Default::default(), |ui| size = hud.panel(ui, &None, 0)).textures_delta.clear();
            size
        };
        assert!(size(&mut hud).x < 80.);
        shared.view().question = Some("Which folder?".into());
        assert!(size(&mut hud).x > 200. && !hud.mini);
    }

    #[test]
    fn the_bar_steps_beside_a_drawing_and_stays_on_screen() {
        let (screen, size) = (egui::vec2(1536., 864.), egui::vec2(290., 60.));
        let paint = egui::Rect::from_min_max(egui::pos2(306., 292.), egui::pos2(1227., 732.));
        let usual = egui::pos2(620., 700.);
        let at = egui::Rect::from_min_size(beside(paint, usual, size, screen), size);
        assert!(!at.intersects(paint) && at.min.x >= 0. && at.max.x <= screen.x && at.min.y >= 0. && at.max.y <= screen.y);
        let free = egui::pos2(620., 760.);
        assert_eq!(beside(paint, free, size, screen), free, "it does not move without need");
    }

    #[test]
    fn the_status_always_says_what_is_going_on() {
        let dir = tempfile::tempdir().unwrap();
        let shared: &'static Shared = Box::leak(Box::new(Shared::open(dir.path()).unwrap()));
        let hud = Hud::new(shared, false, 0);
        assert_eq!(hud.status(false).1, "Ready");
        shared.say("Draw a house").unwrap();
        assert_eq!(hud.status(true).1, "Planning");
        shared.say("pause").unwrap();
        assert_eq!(hud.status(true).1, "Paused");
        shared.say("resume").unwrap();
        shared.control.take_over();
        assert!(hud.status(true).1.contains("Resume"));
        shared.say("cancel").unwrap();
        assert_eq!(hud.status(false).1, "Stopped");
        shared.say("Draw a tree").unwrap();
        assert_eq!(hud.status(true).1, "Planning");
    }
}
