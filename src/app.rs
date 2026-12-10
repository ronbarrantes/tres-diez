//! The app: menus along the top, the 3D view in the middle, the objects
//! on the right and the command line along the bottom.

use std::sync::{Arc, Mutex};

use eframe::egui;
use egui::{Color32, Key, KeyboardShortcut, Modifiers, RichText};
use glam::{Mat4, Vec2, Vec3};

use crate::camera::{Camera, View};
use crate::commands::{self, Axis, Command};
use crate::formats::{self, Format};
use crate::render::Renderer;
use crate::scene::Scene;
use crate::viewport::{self, Tool};

/// How a two-finger scroll or a mouse wheel moves the view.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ScrollMode {
    /// Guess from the device: trackpads orbit, wheels zoom.
    Auto,
    Trackpad,
    Mouse,
}

pub struct Printer {
    pub name: String,
    /// Build space in mm: width (X), depth (Y), height (Z).
    pub bed: Vec3,
}

impl Default for Printer {
    fn default() -> Self {
        Printer {
            name: "Tina2 Plus".into(),
            bed: Vec3::new(100.0, 120.0, 100.0),
        }
    }
}

pub struct App {
    pub scene: Scene,
    pub camera: Camera,
    pub printer: Printer,
    pub tool: Tool,
    /// The last finished measurement: two points.
    pub measurement: Option<(Vec3, Vec3)>,
    pub scroll_mode: ScrollMode,
    pub renderer: Option<Arc<Mutex<Renderer>>>,
    pub gl_error: Option<String>,
    command: String,
    history: Vec<String>,
    history_pos: Option<usize>,
    focus_command: bool,
    status: Option<(String, bool)>,
    show_help: bool,
    export_open: bool,
    export_format: Format,
    /// Tab presses taken before egui could use them to move focus.
    tabs: Vec<bool>,
    #[cfg(target_arch = "wasm32")]
    picked: (Sender<Picked>, std::sync::mpsc::Receiver<Picked>),
}

/// A file the browser handed over: its name and contents.
#[cfg(target_arch = "wasm32")]
type Picked = (String, Vec<u8>);
#[cfg(target_arch = "wasm32")]
use std::sync::mpsc::Sender;

const COMMAND_ID: &str = "command-line";

impl App {
    pub fn new(cc: &eframe::CreationContext) -> App {
        // A two-finger trackpad click may drift a little and still count.
        cc.egui_ctx
            .options_mut(|o| o.input_options.max_click_dist = 12.0);
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        let (renderer, gl_error) = match cc.gl.as_ref().map(|gl| Renderer::new(gl)) {
            Some(Ok(r)) => (Some(Arc::new(Mutex::new(r))), None),
            Some(Err(e)) => (None, Some(e)),
            None => (None, Some("No OpenGL on this computer".to_string())),
        };
        let mut app = App {
            scene: Scene::default(),
            camera: Camera::default(),
            printer: Printer::default(),
            tool: Tool::Select,
            measurement: None,
            scroll_mode: ScrollMode::Auto,
            renderer,
            gl_error,
            command: String::new(),
            history: Vec::new(),
            history_pos: None,
            focus_command: false,
            status: None,
            show_help: false,
            export_open: false,
            export_format: Format::Stl,
            tabs: Vec::new(),
            #[cfg(target_arch = "wasm32")]
            picked: std::sync::mpsc::channel(),
        };
        // Start with the whole printer bed in view.
        app.frame();
        app
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.status = Some((text.into(), false));
    }

    pub fn warn(&mut self, text: impl Into<String>) {
        self.status = Some((text.into(), true));
    }

    // ----- Files -----

    fn open_dialog(&mut self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = ctx;
            let Some(paths) = rfd::FileDialog::new()
                .add_filter("3D models", &formats::EXTENSIONS)
                .pick_files()
            else {
                return;
            };
            for path in paths {
                let name = path.to_string_lossy().to_string();
                match std::fs::read(&path) {
                    Ok(bytes) => self.import(&name, &bytes),
                    Err(e) => self.warn(format!("Couldn't open {name}: {e}")),
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::pick(ctx, self.picked.0.clone());
    }

    pub fn import(&mut self, name: &str, bytes: &[u8]) {
        match formats::import(name, bytes) {
            Ok(parts) => {
                let count = parts.len();
                let size = parts
                    .iter()
                    .filter_map(|p| p.mesh.bounds())
                    .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
                    .map_or(Vec3::ZERO, |(lo, hi)| hi - lo);
                self.scene.add_parts(parts);
                if let Some((lo, hi)) = self.scene.bounds() {
                    self.camera.frame(lo, hi);
                }
                let file = formats::file_stem(name);
                let biggest = size.max_element();
                // Files without units are often in metres or inches.
                if biggest < 1.0 {
                    self.warn(format!(
                        "Opened {file}. It's only {biggest:.3} mm across: if it's in metres, type scale 1000"
                    ));
                } else if biggest > 2000.0 {
                    self.warn(format!(
                        "Opened {file}. It's {biggest:.0} mm across: if it's in microns, type scale 0.001"
                    ));
                } else {
                    let parts = if count == 1 {
                        String::new()
                    } else {
                        format!(" ({count} parts)")
                    };
                    self.say(format!(
                        "Opened {file}{parts}: {} mm. If it's in inches, type scale 25.4",
                        dims(size)
                    ));
                }
            }
            Err(e) => self.warn(e),
        }
    }

    fn export(&mut self, format: Format) {
        let parts = self.scene.exportable();
        if parts.is_empty() {
            self.warn("Nothing to export: references and hidden objects are left out");
            return;
        }
        let bytes = match formats::export(format, &parts) {
            Ok(b) => b,
            Err(e) => return self.warn(e),
        };
        let stem = if parts.len() == 1 {
            parts[0].name.clone()
        } else {
            "tres-diez".to_string()
        };
        let file = format!("{stem}.{}", format.extension());
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(path) = rfd::FileDialog::new()
                .set_file_name(&file)
                .add_filter(format.label(), &[format.extension()])
                .save_file()
            else {
                return;
            };
            match std::fs::write(&path, bytes) {
                Ok(()) => self.say(format!("Exported {}", path.display())),
                Err(e) => self.warn(format!("Couldn't save {}: {e}", path.display())),
            }
        }
        #[cfg(target_arch = "wasm32")]
        match crate::web::download(&file, &bytes, format.mime()) {
            Ok(()) => self.say(format!("Exported {file}")),
            Err(e) => self.warn(e),
        }
    }

    // ----- Commands -----

    pub fn run_line(&mut self, ctx: &egui::Context, line: &str) {
        match commands::parse(line) {
            Ok(command) => self.run(ctx, command),
            Err(e) => self.warn(e),
        }
    }

    /// Changes the selected object, with undo. Fails nicely when nothing is
    /// selected.
    fn change_selected(&mut self, what: &str, f: impl FnOnce(&mut crate::scene::Object)) -> bool {
        if self.scene.selected.is_none() && self.scene.objects.len() == 1 {
            self.scene.selected = Some(0);
        }
        if self.scene.selected().is_none() {
            self.warn(format!(
                "Select an object to {what} first (click it, or Tab)"
            ));
            return false;
        }
        self.scene.checkpoint();
        if let Some(o) = self.scene.selected_mut() {
            f(o);
        }
        true
    }

    /// Scales the selected object around the middle of its base, so it
    /// stays where it sits.
    fn scale_selected(&mut self, factor: Vec3) -> bool {
        self.change_selected("scale", |o| {
            let pivot = o.mesh.bounds().map_or(Vec3::ZERO, |(lo, hi)| {
                Vec3::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z)
            });
            o.transform(
                Mat4::from_translation(pivot)
                    * Mat4::from_scale(factor)
                    * Mat4::from_translation(-pivot),
            );
        })
    }

    fn selected_report(&self) -> String {
        self.scene.selected().map_or(String::new(), |o| {
            format!("{}: {} mm", o.name, dims(o.mesh.size()))
        })
    }

    pub fn run(&mut self, ctx: &egui::Context, command: Command) {
        match command {
            Command::Open => self.open_dialog(ctx),
            Command::Export(None) => self.export_open = true,
            Command::Export(Some(f)) => self.export(f),
            Command::View(v) => {
                self.camera.set_view(v);
                self.say(format!("{} view", v.label()));
            }
            Command::Frame => self.frame(),
            Command::Ortho => {
                self.camera.ortho = !self.camera.ortho;
                self.say(if self.camera.ortho {
                    "Flat (ortho) view"
                } else {
                    "Perspective view"
                });
            }
            Command::Measure => self.start_measure(),
            Command::Scale(f) => {
                if self.scale_selected(Vec3::splat(f)) {
                    self.say(format!("Scaled ×{f}. {}", self.selected_report()));
                }
            }
            Command::Size(axis, mm) => {
                let current = self
                    .scene
                    .selected()
                    .map_or(0.0, |o| o.mesh.size()[axis.index()]);
                if self.scene.selected().is_some() && current <= 0.0 {
                    return self.warn("It's flat along that axis, so it can't be sized by it");
                }
                if self.scale_selected(Vec3::splat(mm / current.max(f32::MIN_POSITIVE))) {
                    self.say(format!("Sized. {}", self.selected_report()));
                }
            }
            Command::Fix(mm) => {
                let Some((a, b)) = self.measurement else {
                    return self.warn("Measure something first (M, then click two points)");
                };
                let measured = a.distance(b);
                if measured <= 0.0 {
                    return self.warn("The last measurement was zero");
                }
                let factor = mm / measured;
                if self.scale_selected(Vec3::splat(factor)) {
                    self.measurement = None;
                    self.say(format!(
                        "Scaled ×{factor:.4} so {measured:.2} mm became {mm} mm. {}",
                        self.selected_report()
                    ));
                }
            }
            Command::Move(d) => {
                let d = Vec3::from(d);
                if self.change_selected("move", |o| o.transform(Mat4::from_translation(d))) {
                    self.say(format!("Moved {} mm", dims_signed(d)));
                }
            }
            Command::Rotate(axis, degrees) => {
                let angle = degrees.to_radians();
                let turn = match axis {
                    Axis::X => Mat4::from_rotation_x(angle),
                    Axis::Y => Mat4::from_rotation_y(angle),
                    Axis::Z => Mat4::from_rotation_z(angle),
                };
                let done = self.change_selected("rotate", |o| {
                    let c = o
                        .mesh
                        .bounds()
                        .map_or(Vec3::ZERO, |(lo, hi)| (lo + hi) / 2.0);
                    o.transform(Mat4::from_translation(c) * turn * Mat4::from_translation(-c));
                });
                if done {
                    self.say(format!("Turned {degrees}° around {axis:?}"));
                }
            }
            Command::Drop => {
                if self.change_selected("put on the bed", |o| {
                    if let Some((lo, hi)) = o.mesh.bounds() {
                        let c = (lo + hi) / 2.0;
                        o.transform(Mat4::from_translation(Vec3::new(-c.x, -c.y, -lo.z)));
                    }
                }) {
                    let fits = self.scene.selected().is_some_and(|o| {
                        let s = o.mesh.size();
                        s.x <= self.printer.bed.x
                            && s.y <= self.printer.bed.y
                            && s.z <= self.printer.bed.z
                    });
                    if fits {
                        self.say("On the bed");
                    } else {
                        self.warn("On the bed, but it's bigger than the printer's build space");
                    }
                }
            }
            Command::Reference => {
                if self.change_selected("make a reference", |o| o.reference = !o.reference) {
                    let r = self.scene.selected().is_some_and(|o| o.reference);
                    self.say(if r {
                        "Reference: see-through, never exported"
                    } else {
                        "A part again: it gets exported"
                    });
                }
            }
            Command::Hide => {
                self.change_selected("hide", |o| o.visible = !o.visible);
            }
            Command::Delete => match self.scene.delete_selected() {
                Some(name) => self.say(format!("Removed {name} (Ctrl+Z brings it back)")),
                None => self.warn("Select an object to remove first"),
            },
            Command::Select(name) => {
                let found = name
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| n.checked_sub(1))
                    .filter(|&i| i < self.scene.objects.len())
                    .or_else(|| {
                        let lower = name.to_lowercase();
                        let objects = &self.scene.objects;
                        objects
                            .iter()
                            .position(|o| o.name.to_lowercase() == lower)
                            .or_else(|| {
                                objects
                                    .iter()
                                    .position(|o| o.name.to_lowercase().contains(&lower))
                            })
                    });
                match found {
                    Some(i) => {
                        self.scene.selected = Some(i);
                        self.say(self.selected_report());
                    }
                    None => self.warn(format!("No object called {name}")),
                }
            }
            Command::Rename(name) => {
                self.change_selected("rename", |o| o.name = name);
            }
            Command::Bed([x, y, z]) => {
                self.printer.bed = Vec3::new(x, y, z);
                self.printer.name = "Custom".into();
                self.say(format!("Build space: {} mm", dims(self.printer.bed)));
            }
            Command::Undo => {
                if self.scene.undo() {
                    self.say("Undone");
                } else {
                    self.warn("Nothing to undo");
                }
            }
            Command::Redo => {
                if self.scene.redo() {
                    self.say("Redone");
                } else {
                    self.warn("Nothing to redo");
                }
            }
            Command::Help => self.show_help = true,
        }
    }

    fn frame(&mut self) {
        let target = match self.scene.selected().filter(|o| o.visible) {
            Some(o) => o.mesh.bounds(),
            None => self.scene.bounds(),
        };
        let (lo, hi) = target.unwrap_or((
            -self.printer.bed * Vec3::new(0.5, 0.5, 0.0),
            self.printer.bed * Vec3::new(0.5, 0.5, 1.0),
        ));
        self.camera.frame(lo, hi);
    }

    fn start_measure(&mut self) {
        self.tool = Tool::Measure { first: None };
        self.say("Measure: click the first point (corners snap)");
    }

    // ----- Keys -----

    fn keys(&mut self, ctx: &egui::Context) {
        for back in std::mem::take(&mut self.tabs) {
            self.scene.cycle(!back);
            let report = self.selected_report();
            self.say(report);
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let pressed = |mods: Modifiers, key: Key| {
            ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(mods, key)))
        };
        let cmd = Modifiers::COMMAND;
        let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let none = Modifiers::NONE;

        // Longer shortcuts first, so Ctrl+Shift+Z isn't taken as Ctrl+Z.
        if pressed(cmd_shift, Key::Z) || pressed(cmd, Key::Y) {
            self.run(ctx, Command::Redo);
        }
        if pressed(cmd, Key::Z) {
            self.run(ctx, Command::Undo);
        }
        if pressed(cmd, Key::O) {
            self.run(ctx, Command::Open);
        }
        if pressed(cmd, Key::E) || pressed(cmd, Key::S) {
            self.export_open = true;
        }

        // The export window uses 1-3 and Enter itself.
        if self.export_open {
            if pressed(none, Key::Escape) {
                self.export_open = false;
            }
            return;
        }

        let step = 15f32.to_radians();
        let pan = 40.0;
        let height = 600.0;
        if pressed(Modifiers::SHIFT, Key::ArrowLeft) {
            self.camera.pan(Vec2::new(pan, 0.0), height);
        }
        if pressed(Modifiers::SHIFT, Key::ArrowRight) {
            self.camera.pan(Vec2::new(-pan, 0.0), height);
        }
        if pressed(Modifiers::SHIFT, Key::ArrowUp) {
            self.camera.pan(Vec2::new(0.0, pan), height);
        }
        if pressed(Modifiers::SHIFT, Key::ArrowDown) {
            self.camera.pan(Vec2::new(0.0, -pan), height);
        }
        if pressed(none, Key::ArrowLeft) {
            self.camera.orbit(step, 0.0);
        }
        if pressed(none, Key::ArrowRight) {
            self.camera.orbit(-step, 0.0);
        }
        if pressed(none, Key::ArrowUp) {
            self.camera.orbit(0.0, step);
        }
        if pressed(none, Key::ArrowDown) {
            self.camera.orbit(0.0, -step);
        }
        if pressed(none, Key::Equals)
            || pressed(none, Key::Plus)
            || pressed(Modifiers::SHIFT, Key::Equals)
        {
            self.camera.zoom(1.25);
        }
        if pressed(none, Key::Minus) {
            self.camera.zoom(0.8);
        }

        for (key, view) in [
            (Key::Num1, View::Front),
            (Key::Num3, View::Right),
            (Key::Num7, View::Top),
            (Key::Num0, View::Home),
        ] {
            if pressed(none, key) {
                self.run(ctx, Command::View(view));
            }
        }
        if pressed(none, Key::Num9) {
            // The other side, like Blender's 9.
            let flipped = Camera {
                yaw: self.camera.yaw + std::f32::consts::PI,
                pitch: -self.camera.pitch,
                ..self.camera
            };
            self.camera = flipped;
            self.say("Other side");
        }
        if pressed(none, Key::Num5) {
            self.run(ctx, Command::Ortho);
        }
        if pressed(none, Key::F) {
            self.run(ctx, Command::Frame);
        }
        if pressed(none, Key::M) {
            self.run(ctx, Command::Measure);
        }
        if pressed(none, Key::R) {
            self.run(ctx, Command::Reference);
        }
        if pressed(none, Key::H) {
            self.run(ctx, Command::Hide);
        }
        if pressed(none, Key::B) {
            self.run(ctx, Command::Drop);
        }
        if pressed(none, Key::Delete) || pressed(none, Key::Backspace) {
            self.run(ctx, Command::Delete);
        }
        if pressed(none, Key::F1) || pressed(Modifiers::SHIFT, Key::Slash) {
            self.show_help = !self.show_help;
        }
        if pressed(none, Key::Escape) {
            if self.tool != Tool::Select {
                self.tool = Tool::Select;
                self.say("Stopped measuring");
            } else if self.show_help {
                self.show_help = false;
            } else {
                self.scene.selected = None;
                self.measurement = None;
            }
        }
        if pressed(none, Key::Space) || pressed(none, Key::Slash) || pressed(none, Key::Colon) {
            self.focus_command = true;
        }
    }

    // ----- Panels -----

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("Open...   Ctrl+O").clicked() {
                    self.run(&ctx, Command::Open);
                    ui.close();
                }
                if ui.button("Export...   Ctrl+E").clicked() {
                    self.export_open = true;
                    ui.close();
                }
            });
            ui.menu_button("View", |ui| {
                for (view, key) in [
                    (View::Front, "1"),
                    (View::Right, "3"),
                    (View::Top, "7"),
                    (View::Home, "0"),
                    (View::Back, ""),
                    (View::Left, ""),
                    (View::Bottom, ""),
                ] {
                    if ui.button(format!("{}   {key}", view.label())).clicked() {
                        self.run(&ctx, Command::View(view));
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button("Frame   F").clicked() {
                    self.run(&ctx, Command::Frame);
                    ui.close();
                }
                let mut ortho = self.camera.ortho;
                if ui.checkbox(&mut ortho, "Flat (ortho)   5").changed() {
                    self.run(&ctx, Command::Ortho);
                }
                ui.separator();
                ui.label("Scrolling");
                ui.radio_value(
                    &mut self.scroll_mode,
                    ScrollMode::Auto,
                    "Auto: trackpad orbits, wheel zooms",
                );
                ui.radio_value(
                    &mut self.scroll_mode,
                    ScrollMode::Trackpad,
                    "Always orbit (trackpad)",
                );
                ui.radio_value(
                    &mut self.scroll_mode,
                    ScrollMode::Mouse,
                    "Always zoom (mouse wheel)",
                );
            });
            ui.menu_button("Tools", |ui| {
                if ui.button("Measure   M").clicked() {
                    self.run(&ctx, Command::Measure);
                    ui.close();
                }
            });
            ui.menu_button("Help", |ui| {
                if ui.button("Keys and commands   F1").clicked() {
                    self.show_help = true;
                    ui.close();
                }
                ui.label(format!("tres-diez {}", env!("CARGO_PKG_VERSION")));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "{}  {} mm",
                        self.printer.name,
                        dims(self.printer.bed)
                    ))
                    .weak(),
                );
            });
        });
    }

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.heading("Objects");
        if self.scene.objects.is_empty() {
            ui.label(
                RichText::new("None yet. Open a file (Ctrl+O) or drop one on the window.").weak(),
            );
        }
        let mut clicked = None;
        egui::ScrollArea::vertical()
            .max_height(ui.available_height() * 0.45)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (i, o) in self.scene.objects.iter().enumerate() {
                    let mut text = RichText::new(&o.name);
                    if o.reference {
                        text = text.italics().color(Color32::from_rgb(110, 200, 235));
                    }
                    if !o.visible {
                        text = text.weak().strikethrough();
                    }
                    if ui
                        .selectable_label(self.scene.selected == Some(i), text)
                        .clicked()
                    {
                        clicked = Some(i);
                    }
                }
            });
        if let Some(i) = clicked {
            self.scene.selected = if self.scene.selected == Some(i) {
                None
            } else {
                Some(i)
            };
        }

        let Some(o) = self.scene.selected().cloned() else {
            return;
        };
        ui.separator();
        ui.heading(&o.name);
        let size = o.mesh.size();
        egui::Grid::new("info").num_columns(2).show(ui, |ui| {
            ui.label("Size");
            ui.label(format!("{} mm", dims(size)));
            ui.end_row();
            if let Some((lo, _)) = o.mesh.bounds() {
                ui.label("From");
                ui.label(format!("{} mm", dims_signed(lo)));
                ui.end_row();
            }
            ui.label("Triangles");
            ui.label(o.mesh.triangles.len().to_string());
            ui.end_row();
            ui.label("Watertight");
            if o.open_edges == 0 {
                ui.label("yes");
                ui.end_row();
                ui.label("Volume");
                ui.label(format!("{:.2} cm³", o.mesh.volume().abs() / 1000.0));
            } else {
                ui.label(
                    RichText::new(format!("no, {} open edges", o.open_edges))
                        .color(Color32::from_rgb(240, 170, 80)),
                )
                .on_hover_text("Slicers may print it wrong. Fine for a reference.");
            }
            ui.end_row();
        });
        let fits = size.x <= self.printer.bed.x
            && size.y <= self.printer.bed.y
            && size.z <= self.printer.bed.z;
        if !fits && !o.reference {
            ui.label(
                RichText::new("Bigger than the printer's build space")
                    .color(Color32::from_rgb(240, 170, 80)),
            );
        }

        ui.horizontal_wrapped(|ui| {
            let mut reference = o.reference;
            if ui
                .checkbox(&mut reference, "Reference (R)")
                .on_hover_text("See-through, measurable, never exported. For building around.")
                .changed()
            {
                self.run(&ctx, Command::Reference);
            }
            if ui
                .button(if o.visible { "Hide (H)" } else { "Show (H)" })
                .clicked()
            {
                self.run(&ctx, Command::Hide);
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Put on bed (B)").clicked() {
                self.run(&ctx, Command::Drop);
            }
            if ui.button("Delete").clicked() {
                self.run(&ctx, Command::Delete);
            }
        });

        ui.separator();
        ui.label(RichText::new("Fix the scale").strong());
        ui.horizontal_wrapped(|ui| {
            for (label, factor, tip) in [
                ("inches", 25.4, "It was made in inches: scale ×25.4"),
                ("cm", 10.0, "It was made in centimetres: scale ×10"),
                ("metres", 1000.0, "It was made in metres: scale ×1000"),
            ] {
                if ui
                    .button(format!("{label} to mm"))
                    .on_hover_text(tip)
                    .clicked()
                {
                    self.run(&ctx, Command::Scale(factor));
                }
            }
        });
        match self.measurement {
            Some((a, b)) => {
                ui.label(format!(
                    "Last measured {:.2} mm. To match your caliper, type fix and the real size, e.g. fix 31.5",
                    a.distance(b)
                ));
            }
            None => {
                ui.label(
                    RichText::new(
                        "To match a caliper: measure (M), then type fix and the real size.",
                    )
                    .weak(),
                );
            }
        }
    }

    fn bottom_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(">").monospace().strong());
            let id = egui::Id::unique(COMMAND_ID);
            let edit = egui::TextEdit::singleline(&mut self.command)
                .id(id)
                .hint_text("Space to type a command: help, size x 65, export stl...")
                .desired_width(f32::INFINITY)
                .font(egui::TextStyle::Monospace);
            let response = ui.add(edit);
            if self.focus_command {
                response.request_focus();
                self.focus_command = false;
            }
            if response.has_focus() {
                let (up, down, esc) = ui.input(|i| {
                    (
                        i.key_pressed(Key::ArrowUp),
                        i.key_pressed(Key::ArrowDown),
                        i.key_pressed(Key::Escape),
                    )
                });
                if up && !self.history.is_empty() {
                    let pos = self
                        .history_pos
                        .map_or(self.history.len() - 1, |p| p.saturating_sub(1));
                    self.history_pos = Some(pos);
                    self.command = self.history[pos].clone();
                }
                if down {
                    match self.history_pos {
                        Some(p) if p + 1 < self.history.len() => {
                            self.history_pos = Some(p + 1);
                            self.command = self.history[p + 1].clone();
                        }
                        _ => {
                            self.history_pos = None;
                            self.command.clear();
                        }
                    }
                }
                if esc {
                    response.surrender_focus();
                }
            }
            if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                let line = std::mem::take(&mut self.command);
                self.history_pos = None;
                if !line.trim().is_empty() {
                    if self.history.last() != Some(&line) {
                        self.history.push(line.clone());
                    }
                    self.run_line(&ctx, &line);
                }
            }
        });
        ui.horizontal(|ui| match &self.status {
            Some((text, true)) => {
                ui.label(RichText::new(text).color(Color32::from_rgb(240, 170, 80)));
            }
            Some((text, false)) => {
                ui.label(text);
            }
            None => {
                ui.label(
                    RichText::new("Welcome. Open a model with Ctrl+O, or press F1 for keys.")
                        .weak(),
                );
            }
        });
        ui.label(RichText::new(self.hints()).weak().small());
        ui.add_space(2.0);
    }

    /// The keys that make sense right now, always on screen.
    fn hints(&self) -> String {
        match self.tool {
            Tool::Measure { first: None } => "Click the first point (corners snap)  ·  Esc stop".into(),
            Tool::Measure { first: Some(_) } => "Click the second point  ·  Esc stop".into(),
            Tool::Select if self.scene.selected.is_some() => {
                "Space command  ·  M measure  ·  R reference  ·  B on bed  ·  H hide  ·  Del remove  ·  F frame  ·  Tab next  ·  Esc deselect  ·  F1 help".into()
            }
            Tool::Select => {
                "Space command  ·  Ctrl+O open  ·  Ctrl+E export  ·  Arrows orbit  ·  1 3 7 views  ·  F frame  ·  Tab select  ·  F1 help".into()
            }
        }
    }

    fn export_window(&mut self, ctx: &egui::Context) {
        if !self.export_open {
            return;
        }
        let mut open = true;
        let mut go = false;
        egui::Window::new("Export")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let parts = self.scene.exportable();
                if parts.is_empty() {
                    ui.label("Nothing to export yet: references and hidden objects are left out.");
                    return;
                }
                let names: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
                ui.label(format!("Exports: {}", names.join(", ")));
                ui.add_space(4.0);
                for (n, format) in Format::ALL.into_iter().enumerate() {
                    ui.radio_value(
                        &mut self.export_format,
                        format,
                        format!("{}   {}", n + 1, format.label()),
                    );
                }
                ui.add_space(4.0);
                if ui.button("Export   Enter").clicked() {
                    go = true;
                }
                ui.input_mut(|i| {
                    for (n, format) in Format::ALL.into_iter().enumerate() {
                        let key = [Key::Num1, Key::Num2, Key::Num3][n];
                        if i.consume_key(Modifiers::NONE, key) {
                            self.export_format = format;
                        }
                    }
                    if i.consume_key(Modifiers::NONE, Key::Enter) {
                        go = true;
                    }
                });
            });
        if go {
            self.export_open = false;
            self.export(self.export_format);
        } else if !open {
            self.export_open = false;
        }
    }

    fn help_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_help;
        egui::Window::new("Keys and commands")
            .open(&mut open)
            .default_width(520.0)
            .default_height(480.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.label(crate::help::ABOUT);
                    for (group, keys) in crate::help::KEYS {
                        ui.add_space(6.0);
                        ui.label(RichText::new(*group).strong());
                        egui::Grid::new(group).num_columns(2).show(ui, |ui| {
                            for (key, what) in *keys {
                                ui.label(RichText::new(*key).monospace());
                                ui.label(*what);
                                ui.end_row();
                            }
                        });
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new("Commands (Space, type, Enter)").strong());
                    egui::Grid::new("commands").num_columns(2).show(ui, |ui| {
                        for (cmd, what) in commands::LIST {
                            ui.label(RichText::new(*cmd).monospace());
                            ui.label(*what);
                            ui.end_row();
                        }
                    });
                });
            });
        self.show_help = open && self.show_help;
    }

    fn take_dropped_and_picked(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            let name = file.path().to_string_lossy().to_string();
            #[cfg(not(target_arch = "wasm32"))]
            match file.bytes() {
                Ok(bytes) => self.import(&name, &bytes),
                Err(e) => self.warn(format!("Couldn't open {name}: {e}")),
            }
            // Browsers read files later; they arrive with picked ones.
            #[cfg(target_arch = "wasm32")]
            {
                let tx = self.picked.0.clone();
                let ctx = ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    if let Ok(bytes) = file.bytes_async().await {
                        let _ = tx.send((name, bytes));
                        ctx.request_repaint();
                    }
                });
            }
        }
        #[cfg(target_arch = "wasm32")]
        while let Ok((name, bytes)) = self.picked.1.try_recv() {
            self.import(&name, &bytes);
        }
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        // Tab selects objects, unless something is being typed; egui would
        // otherwise use it to move between buttons.
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        raw.events.retain(|e| match e {
            egui::Event::Key {
                key: Key::Tab,
                pressed,
                modifiers,
                ..
            } => {
                if *pressed {
                    self.tabs.push(modifiers.shift);
                }
                false
            }
            _ => true,
        });
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.take_dropped_and_picked(&ctx);
        self.keys(&ctx);

        egui::Panel::top("top").show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("bottom").show(ui, |ui| self.bottom_bar(ui));
        egui::Panel::right("side")
            .resizable(true)
            .default_size(250.0)
            .show(ui, |ui| self.side_panel(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| viewport::show(self, ui));

        self.export_window(&ctx);
        self.help_window(&ctx);
    }

    fn on_exit(&mut self, gl: Option<&glow::Context>) {
        if let (Some(gl), Some(r)) = (gl, &self.renderer) {
            if let Ok(mut r) = r.lock() {
                r.destroy(gl);
            }
        }
    }
}

/// "65.00 × 40.00 × 20.00"
pub fn dims(v: Vec3) -> String {
    format!("{:.2} × {:.2} × {:.2}", v.x, v.y, v.z)
}

fn dims_signed(v: Vec3) -> String {
    format!("x {:.2}, y {:.2}, z {:.2}", v.x, v.y, v.z)
}
