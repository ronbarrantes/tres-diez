//! The app: menus along the top, the 3D view in the middle, the objects
//! on the right and the command line along the bottom.

use std::sync::{Arc, Mutex};

use eframe::egui;
use egui::{Color32, Key, KeyboardShortcut, Modifiers, RichText};
use glam::{Mat4, Vec2, Vec3};

use crate::camera::{Camera, View};
use crate::commands::{self, Axis, Command};
use crate::edit::Elem;
use crate::edit_mode::EditState;
use crate::formats::{self, Format};
use crate::project::SceneFile;
use crate::render::Renderer;
use crate::scene::Scene;
use crate::shapes::Shape;
use crate::transform::{Kind, Transform};
use crate::units::{self, Unit};
use crate::viewport::{self, Tool};

/// How a two-finger scroll or a mouse wheel moves the view.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ScrollMode {
    /// Guess from the device: trackpads orbit, wheels zoom.
    Auto,
    Trackpad,
    Mouse,
}

/// The space you work in: a box on the floor, centred on the middle.
/// Set it to your printer's build size to see what fits.
pub struct Canvas {
    /// Width (X), depth (Y), height (Z), in mm.
    pub size: Vec3,
}

impl Default for Canvas {
    fn default() -> Self {
        Canvas {
            size: Vec3::splat(100.0),
        }
    }
}

pub struct App {
    pub scene: Scene,
    pub camera: Camera,
    pub canvas: Canvas,
    pub tool: Tool,
    /// Edit mode, when on: points, edges and faces of the selected object.
    pub edit: Option<EditState>,
    /// What edit mode picks; kept between visits.
    pub edit_mode: Elem,
    /// A move, turn or scale in progress, and what it would do now.
    pub transform: Option<Transform>,
    pub preview: (Mat4, String),
    /// Ctrl held during a transform: whole numbers.
    pub snap: bool,
    show_add: bool,
    /// The array settings in the side panel.
    array: (u32, Axis, f32, f32, f32),
    /// The side panel's other object for join / subtract / overlap.
    combine_with: String,
    /// The side panel's split: across which axis, where, and for which
    /// object's shape (a new shape starts again from its middle).
    split_at: (Axis, f32, u64),
    /// A position in the side panel is being dragged or typed in.
    nudging: bool,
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
    /// The scene's file: its path (or, in the browser, its name), once
    /// saved or opened.
    file: Option<String>,
    /// The scene version and canvas last saved, to show unsaved changes.
    saved: (u64, Vec3),
    /// In the browser: what was last kept, and when the scene last changed.
    #[cfg(target_arch = "wasm32")]
    kept: (u64, Vec3, f64),
    /// The window is closing with unsaved changes: asking first.
    #[cfg(not(target_arch = "wasm32"))]
    closing: bool,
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
            canvas: Canvas::default(),
            tool: Tool::Select,
            edit: None,
            edit_mode: Elem::Face,
            transform: None,
            preview: (Mat4::IDENTITY, String::new()),
            snap: false,
            show_add: false,
            array: (5, Axis::X, 20.0, 1.0, 0.0),
            nudging: false,
            combine_with: String::new(),
            split_at: (Axis::Z, 0.0, 0),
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
            file: None,
            #[cfg(not(target_arch = "wasm32"))]
            closing: false,
            saved: (0, Canvas::default().size),
            #[cfg(target_arch = "wasm32")]
            kept: (0, Canvas::default().size, 0.0),
            #[cfg(target_arch = "wasm32")]
            picked: std::sync::mpsc::channel(),
        };
        // The browser keeps the units and the last scene between visits.
        #[cfg(target_arch = "wasm32")]
        if let Some(u) = crate::web::load_units().and_then(|u| Unit::parse(&u)) {
            units::set(u);
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(text) = crate::web::load() {
            match SceneFile::from_json(&text).and_then(|f| Ok((f.objects()?, f.canvas))) {
                Ok((objects, canvas)) if !objects.is_empty() => {
                    app.scene.objects = objects;
                    app.canvas.size = canvas.into();
                    app.saved = (app.scene.version, app.canvas.size);
                    app.kept = (app.scene.version, app.canvas.size, 0.0);
                    app.say("Picked up where you left off. Ctrl+S saves a copy; new starts over");
                }
                Ok(_) => {}
                Err(e) => app.warn(format!("Couldn't bring back the last scene: {e}")),
            }
        }
        // Start with the whole canvas in view.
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
        if Format::from_name(name) == Some(Format::ThreeMf) {
            if let Some(file) = SceneFile::from_3mf(bytes) {
                return self.open_scene(name, file);
            }
        }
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

    /// Opens a scene saved by tres-diez, in place of the current one
    /// (Ctrl+Z brings that back).
    fn open_scene(&mut self, name: &str, file: Result<SceneFile, String>) {
        let loaded = file.and_then(|f| Ok((f.objects()?, f.canvas, f.units)));
        match loaded {
            Ok((objects, canvas, unit)) => {
                // A scene opens in the units it was saved in.
                if let Some(u) = unit {
                    units::set(u);
                }
                self.edit = None;
                self.transform = None;
                self.scene.replace(objects);
                self.canvas.size = canvas.into();
                self.file = Some(name.to_string());
                self.saved = (self.scene.version, self.canvas.size);
                self.frame();
                self.say(format!(
                    "Opened {} ({} objects)",
                    formats::file_stem(name),
                    self.scene.objects.len()
                ));
            }
            Err(e) => self.warn(e),
        }
    }

    /// Saves the scene as a 3MF file with everything tres-diez needs to
    /// reopen it. Slicers open the same file.
    fn save(&mut self, ask: bool) {
        let file = SceneFile::from_scene(&self.scene, self.canvas.size);
        let bytes = match file.to_3mf(&self.scene) {
            Ok(b) => b,
            Err(e) => return self.warn(e),
        };
        let stem = self
            .file
            .as_deref()
            .map(formats::file_stem)
            .or_else(|| self.scene.objects.first().map(|o| o.name.as_str()))
            .unwrap_or("scene")
            .to_string();
        #[cfg(not(target_arch = "wasm32"))]
        {
            let path = match (&self.file, ask) {
                (Some(path), false) => std::path::PathBuf::from(path),
                _ => {
                    let Some(path) = rfd::FileDialog::new()
                        .set_file_name(format!("{stem}.3mf"))
                        .add_filter("tres-diez scene (3MF)", &["3mf"])
                        .save_file()
                    else {
                        return;
                    };
                    path
                }
            };
            match std::fs::write(&path, bytes) {
                Ok(()) => {
                    self.file = Some(path.to_string_lossy().to_string());
                    self.saved = (self.scene.version, self.canvas.size);
                    self.say(format!("Saved {}", path.display()));
                }
                Err(e) => self.warn(format!("Couldn't save {}: {e}", path.display())),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = ask;
            let name = format!("{stem}.3mf");
            match crate::web::download(&name, &bytes, Format::ThreeMf.mime()) {
                Ok(()) => {
                    self.file = Some(name.clone());
                    self.saved = (self.scene.version, self.canvas.size);
                    self.say(format!(
                        "Saved {name} to your downloads. Open it again with Ctrl+O"
                    ));
                }
                Err(e) => self.warn(e),
            }
        }
    }

    fn unsaved(&self) -> bool {
        !self.scene.objects.is_empty()
            && (self.saved.0 != self.scene.version || self.saved.1 != self.canvas.size)
    }

    /// In the browser: keeps the scene a second after it last changed.
    #[cfg(target_arch = "wasm32")]
    fn keep(&mut self, now: f64) {
        let state = (self.scene.version, self.canvas.size);
        if (self.kept.0, self.kept.1) != state {
            self.kept = (state.0, state.1, now);
        } else if self.kept.2 > 0.0 && now - self.kept.2 > 1.0 {
            self.kept.2 = 0.0;
            let text = SceneFile::from_scene(&self.scene, self.canvas.size).to_json();
            if let Err(e) = crate::web::store(&text) {
                self.warn(e);
            }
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
    pub(crate) fn change_selected(
        &mut self,
        what: &str,
        f: impl FnOnce(&mut crate::scene::Object),
    ) -> bool {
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

    /// Mm, cm or inches, to pick from.
    fn unit_picker(&mut self, ui: &mut egui::Ui) {
        ui.label("Units");
        ui.horizontal(|ui| {
            for u in Unit::ALL {
                if ui
                    .selectable_label(units::current() == u, u.suffix())
                    .on_hover_text(u.name())
                    .clicked()
                {
                    self.set_unit(u);
                }
            }
        });
    }

    pub fn set_unit(&mut self, unit: Unit) {
        units::set(unit);
        #[cfg(target_arch = "wasm32")]
        crate::web::store_units(unit.suffix());
        self.say(format!(
            "Showing {}. Type a unit to use another once: 5mm, 2cm, 1in. Files stay in mm",
            unit.name().to_lowercase()
        ));
    }

    pub(crate) fn selected_report(&self) -> String {
        self.scene.selected().map_or(String::new(), |o| {
            format!("{}: {}", o.name, units::dims(o.mesh.size()))
        })
    }

    pub fn run(&mut self, ctx: &egui::Context, command: Command) {
        if self.run_edit(&command) {
            return;
        }
        match command {
            Command::Open => self.open_dialog(ctx),
            Command::Add(shape) => {
                self.transform = None;
                self.scene.add(shape.name(), shape.build());
                self.say(format!(
                    "Added {}: {}. W move, E rotate, R scale",
                    shape.name(),
                    self.scene
                        .selected()
                        .map_or(String::new(), |o| units::dims(o.mesh.size()))
                ));
            }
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
                        "Scaled ×{factor:.4} so {} became {}. {}",
                        units::len(measured),
                        units::len(mm),
                        self.selected_report()
                    ));
                }
            }
            Command::Move(d) => {
                let d = Vec3::from(d);
                if self.change_selected("move", |o| o.transform(Mat4::from_translation(d))) {
                    self.say(format!("Moved {}", units::xyz(d)));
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
                        s.x <= self.canvas.size.x
                            && s.y <= self.canvas.size.y
                            && s.z <= self.canvas.size.z
                    });
                    if fits {
                        self.say("On the floor, in the middle");
                    } else {
                        self.warn("On the floor, but it's bigger than the canvas");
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
            Command::Combine(op, name) => self.combine(op, &name),
            Command::Split(axis, at) => self.split(axis, at),
            Command::Select(name) => match self.scene.find(&name) {
                Some(i) => {
                    self.scene.selected = Some(i);
                    self.say(self.selected_report());
                }
                None => self.warn(format!("No object called {name}")),
            },
            Command::Rename(name) => {
                self.change_selected("rename", |o| o.name = name);
            }
            Command::Canvas([x, y, z]) => {
                self.canvas.size = Vec3::new(x, y, z);
                self.say(format!("Canvas: {}", units::dims(self.canvas.size)));
            }
            Command::Units(u) => self.set_unit(u),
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
            Command::Save(ask) => self.save(ask),
            Command::New => {
                self.edit = None;
                self.transform = None;
                self.scene.replace(Vec::new());
                self.file = None;
                self.saved = (self.scene.version, self.canvas.size);
                self.say("New scene. Ctrl+Z brings the old one back");
            }
            // Handled by run_edit.
            Command::Edit
            | Command::SelectAll
            | Command::Extrude(_)
            | Command::Inset(_)
            | Command::Bevel(..)
            | Command::LoopCut(_)
            | Command::Knife
            | Command::Merge
            | Command::Weld(_)
            | Command::Fill
            | Command::Bridge
            | Command::Subdivide(_)
            | Command::Smooth(_)
            | Command::Relax(_)
            | Command::Flip
            | Command::Symmetry(_)
            | Command::Shell(_)
            | Command::Loop
            | Command::Grow(_) => {}
            Command::At(at) => {
                // The object's middle goes there; for Z, its bottom.
                let done = self.change_selected("place", |o| {
                    if let Some((lo, hi)) = o.mesh.bounds() {
                        let from = Vec3::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z);
                        let mut d = Vec3::ZERO;
                        for i in 0..3 {
                            if let Some(v) = at[i] {
                                d[i] = v - from[i];
                            }
                        }
                        o.transform(Mat4::from_translation(d));
                    }
                });
                if done {
                    self.say(format!("Placed. {}", self.selected_report()));
                }
            }
            Command::Duplicate => {
                if self.scene.selected.is_none() && self.scene.objects.len() == 1 {
                    self.scene.selected = Some(0);
                }
                match self.scene.duplicate_selected() {
                    Some(name) => {
                        self.say(format!("Copied as {name}"));
                        self.start_transform(Kind::Move);
                        if let Some(t) = &mut self.transform {
                            t.undo_on_cancel = true;
                        }
                    }
                    None => self.warn("Select an object to duplicate first"),
                }
            }
            Command::Mirror(axis) => {
                let mut v = Vec3::ONE;
                v[axis.index()] = -1.0;
                let done = self.change_selected("mirror", |o| {
                    let c = o
                        .mesh
                        .bounds()
                        .map_or(Vec3::ZERO, |(lo, hi)| (lo + hi) / 2.0);
                    o.transform(
                        Mat4::from_translation(c)
                            * Mat4::from_scale(v)
                            * Mat4::from_translation(-c),
                    );
                });
                if done {
                    self.say(format!("Mirrored across {axis:?}"));
                }
            }
            Command::Array {
                count,
                axis,
                step,
                scale,
                turn,
            } => self.make_array(count, axis, step, scale, turn),
        }
    }

    /// Copies of the selected object in a row; each is `scale` times the
    /// one before (gaps too) and turned `turn` degrees more around Z.
    fn make_array(&mut self, count: u32, axis: Axis, step: f32, scale: f32, turn: f32) {
        if self.scene.selected.is_none() && self.scene.objects.len() == 1 {
            self.scene.selected = Some(0);
        }
        let Some((lo, hi)) = self.scene.selected().and_then(|o| o.mesh.bounds()) else {
            return self.warn("Select an object to copy first");
        };
        let pivot = Vec3::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z);
        let dir = [Vec3::X, Vec3::Y, Vec3::Z][axis.index()];
        let mut offset = 0.0;
        let changes: Vec<Mat4> = (1..count)
            .map(|i| {
                offset += step * scale.powi(i as i32 - 1);
                Mat4::from_translation(dir * offset + pivot)
                    * Mat4::from_rotation_z((turn * i as f32).to_radians())
                    * Mat4::from_scale(Vec3::splat(scale.powi(i as i32)))
                    * Mat4::from_translation(-pivot)
            })
            .collect();
        self.scene.add_copies(&changes);
        self.say(format!(
            "{count} in a row, {} apart along {axis:?}. Ctrl+Z takes them back",
            units::len(step)
        ));
    }

    fn frame(&mut self) {
        if let (Some(poly), Some(e)) = (self.edit_poly(), &self.edit) {
            let points = e.sel.point_set(&poly);
            let ps = points.iter().map(|&v| poly.positions[v as usize]);
            if let Some((lo, hi)) = ps.fold(None, |acc: Option<(Vec3, Vec3)>, p| {
                Some(acc.map_or((p, p), |(lo, hi)| (lo.min(p), hi.max(p))))
            }) {
                let pad = Vec3::splat(2.0);
                return self.camera.frame(lo - pad, hi + pad);
            }
        }
        let target = match self.scene.selected().filter(|o| o.visible) {
            Some(o) => o.mesh.bounds(),
            None => self.scene.bounds(),
        };
        let (lo, hi) = target.unwrap_or((
            -self.canvas.size * Vec3::new(0.5, 0.5, 0.0),
            self.canvas.size * Vec3::new(0.5, 0.5, 1.0),
        ));
        self.camera.frame(lo, hi);
    }

    fn start_measure(&mut self) {
        self.tool = Tool::Measure { first: None };
        self.say("Measure: click the first point (corners snap)");
    }

    // ----- Move, rotate, scale -----

    /// Starts moving, turning or scaling the selected object with the
    /// pointer (W, E, R).
    pub fn start_transform(&mut self, kind: Kind) {
        if self.edit.is_some() {
            return self.start_edit_transform(kind);
        }
        if self.scene.selected.is_none() && self.scene.objects.len() == 1 {
            self.scene.selected = Some(0);
        }
        let Some(bounds) = self.scene.selected().and_then(|o| o.mesh.bounds()) else {
            return self.warn(format!(
                "Select an object to {} first (click it, or Tab)",
                kind.label().to_lowercase()
            ));
        };
        if !self.tool.selects() {
            self.tool = Tool::Select;
        }
        self.transform = Some(Transform::new(kind, bounds));
        self.preview = (Mat4::IDENTITY, String::new());
    }

    /// The Move, Rotate or Scale tool: handles on the selection to drag.
    pub fn choose_handles(&mut self, kind: Kind) {
        self.cancel_transform();
        if self.edit.is_none() && self.scene.selected.is_none() && self.scene.objects.len() == 1 {
            self.scene.selected = Some(0);
        }
        self.tool = Tool::Handles(kind);
        let what = match kind {
            Kind::Move => "Drag an arrow to move along it, the square or the object to move freely",
            Kind::Rotate => "Drag a ring to turn around that axis",
            Kind::Scale => "Drag a cube to stretch along that axis, the square to scale evenly",
        };
        self.say(format!("{what}. Q or Esc: back to selecting"));
    }

    pub fn apply_transform(&mut self) {
        let Some(t) = self.transform.take() else {
            return;
        };
        let (m, text) = std::mem::replace(&mut self.preview, (Mat4::IDENTITY, String::new()));
        if m == Mat4::IDENTITY {
            if t.undo_on_cancel && self.edit.is_some() {
                // An extrude that went nowhere would leave faces inside.
                self.cancel_edit_transform(&t);
                return self.say("Extrude: nothing changed");
            }
            if let Some(e) = &mut self.edit {
                e.preview = None;
            }
            return self.say(format!("{}: nothing changed", t.label()));
        }
        if self.edit.is_some() {
            return self.apply_edit_transform(m, &text);
        }
        self.scene.checkpoint();
        if let Some(o) = self.scene.selected_mut() {
            o.transform(m);
        }
        self.say(format!("{text}. {}", self.selected_report()));
    }

    pub fn cancel_transform(&mut self) {
        if let Some(t) = self.transform.take() {
            if t.undo_on_cancel && self.edit.is_none() {
                self.scene.undo_discard();
            }
            self.cancel_edit_transform(&t);
            self.say(format!("{} cancelled", t.label()));
        }
    }

    /// While transforming: X / Y / Z pick an axis, numbers are typed,
    /// Enter applies, Esc cancels.
    fn transform_keys(&mut self, ctx: &egui::Context) {
        self.snap = ctx.input(|i| i.modifiers.command || i.modifiers.ctrl);
        let events = ctx.input(|i| i.events.clone());
        let (mut apply, mut cancel) = (false, false);
        let Some(t) = self.transform.as_mut() else {
            return;
        };
        for event in events {
            match event {
                egui::Event::Text(text) => {
                    for c in text.chars() {
                        match c.to_ascii_lowercase() {
                            'x' => t.toggle_axis(Axis::X),
                            'y' => t.toggle_axis(Axis::Y),
                            'z' => t.toggle_axis(Axis::Z),
                            c => t.type_char(c),
                        }
                    }
                }
                egui::Event::Key {
                    key, pressed: true, ..
                } => match key {
                    Key::Backspace => {
                        t.typed.pop();
                    }
                    Key::Enter => apply = true,
                    Key::Escape => cancel = true,
                    // Pressing the tool's own key again also applies it.
                    Key::W if t.kind == Kind::Move => apply = true,
                    Key::E if t.kind == Kind::Rotate => apply = true,
                    Key::R if t.kind == Kind::Scale => apply = true,
                    _ => {}
                },
                _ => {}
            }
        }
        if apply {
            self.apply_transform();
        } else if cancel {
            self.cancel_transform();
        }
    }

    // ----- Keys -----

    fn keys(&mut self, ctx: &egui::Context) {
        let tabs = std::mem::take(&mut self.tabs);
        if !tabs.is_empty() && self.transform.is_none() && !self.export_open {
            self.cancel_inset();
            if tabs.len() % 2 == 1 {
                self.toggle_edit();
            }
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
        if pressed(cmd_shift, Key::S) {
            self.run(ctx, Command::Save(true));
        }
        if pressed(cmd, Key::S) {
            self.run(ctx, Command::Save(false));
        }
        if pressed(cmd, Key::E) {
            self.export_open = true;
        }

        // The export window uses 1-3 and Enter itself.
        if self.export_open {
            if pressed(none, Key::Escape) {
                self.export_open = false;
            }
            return;
        }
        if self.transform.is_some() {
            return self.transform_keys(ctx);
        }
        if self.edit.as_ref().is_some_and(|e| e.inset.is_some()) {
            return self.inset_keys(ctx);
        }
        if self.show_add {
            return;
        }
        if self.edit.is_some() && self.edit_keys(ctx) {
            return;
        }
        for (key, forward) in [(Key::CloseBracket, true), (Key::OpenBracket, false)] {
            if pressed(none, key) && self.edit.is_none() {
                self.scene.cycle(forward);
                let report = self.selected_report();
                self.say(report);
            }
        }
        if pressed(Modifiers::SHIFT, Key::A) {
            self.show_add = true;
            return;
        }
        if pressed(Modifiers::SHIFT, Key::R) {
            self.run(ctx, Command::Reference);
        }
        if pressed(Modifiers::SHIFT, Key::D) {
            self.run(ctx, Command::Duplicate);
            return;
        }
        if pressed(Modifiers::SHIFT, Key::X) {
            self.toggle_symmetry();
        }
        for (key, kind) in [
            (Key::W, Kind::Move),
            (Key::E, Kind::Rotate),
            (Key::R, Kind::Scale),
        ] {
            if pressed(none, key) {
                self.start_transform(kind);
                return;
            }
        }
        if pressed(none, Key::Q) {
            self.tool = Tool::Select;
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
        if pressed(none, Key::H) && self.edit.is_none() {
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
                if matches!(self.tool, Tool::Measure { .. }) {
                    self.say("Stopped measuring");
                }
                self.tool = Tool::Select;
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
                if ui.button("Save   Ctrl+S").clicked() {
                    self.run(&ctx, Command::Save(false));
                    ui.close();
                }
                #[cfg(not(target_arch = "wasm32"))]
                if ui.button("Save as...   Ctrl+Shift+S").clicked() {
                    self.run(&ctx, Command::Save(true));
                    ui.close();
                }
                if ui.button("Export...   Ctrl+E").clicked() {
                    self.export_open = true;
                    ui.close();
                }
                ui.separator();
                if ui.button("New scene").clicked() {
                    self.run(&ctx, Command::New);
                    ui.close();
                }
            });
            ui.menu_button("Add", |ui| {
                for shape in Shape::DEFAULTS {
                    if ui
                        .button(shape.name())
                        .on_hover_text(format!("Or type: {}", shape.usage()))
                        .clicked()
                    {
                        self.run(&ctx, Command::Add(shape));
                        ui.close();
                    }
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
                ui.separator();
                self.unit_picker(ui);
            });
            ui.menu_button("Tools", |ui| {
                if ui.button("Select   Q").clicked() {
                    self.tool = Tool::Select;
                    ui.close();
                }
                for (kind, key) in [(Kind::Move, "W"), (Kind::Rotate, "E"), (Kind::Scale, "R")] {
                    if ui
                        .button(format!("{} with handles", kind.label()))
                        .clicked()
                    {
                        self.choose_handles(kind);
                        ui.close();
                    }
                    if ui
                        .button(format!("{} with the pointer   {key}", kind.label()))
                        .clicked()
                    {
                        self.start_transform(kind);
                        ui.close();
                    }
                }
                if ui.button("Measure   M").clicked() {
                    self.run(&ctx, Command::Measure);
                    ui.close();
                }
            });
            ui.menu_button("Edit", |ui| {
                let label = if self.edit.is_some() {
                    "Finish editing   Tab"
                } else {
                    "Edit points, edges, faces   Tab"
                };
                if ui.button(label).clicked() {
                    self.run(&ctx, Command::Edit);
                    ui.close();
                }
                ui.separator();
                for (text, command) in edit_tools() {
                    if ui.button(text).clicked() {
                        self.run(&ctx, command);
                        ui.close();
                    }
                }
                ui.separator();
                for (text, command) in whole_tools() {
                    if ui.button(text).clicked() {
                        self.run(&ctx, command);
                        ui.close();
                    }
                }
            });
            ui.menu_button("Help", |ui| {
                if ui.button("Keys and commands   F1").clicked() {
                    self.show_help = true;
                    ui.close();
                }
                ui.label(format!("tres-diez {}", env!("CARGO_PKG_VERSION")));
            });
            let name = self
                .file
                .as_deref()
                .map_or("Untitled", formats::file_stem)
                .to_string();
            let mark = if self.unsaved() { " *" } else { "" };
            ui.label(RichText::new(format!("{name}{mark}")).weak())
                .on_hover_text(if self.unsaved() {
                    "Changed since it was saved (Ctrl+S)"
                } else {
                    "Saved"
                });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = format!("Canvas  {}", units::dims_short(self.canvas.size));
                ui.menu_button(label, |ui| {
                    ui.label("Canvas size. Set it to your printer's to see what fits.");
                    ui.horizontal(|ui| {
                        for (name, v) in [("W", 0), ("D", 1), ("H", 2)] {
                            ui.label(name);
                            length_drag(
                                ui,
                                &mut self.canvas.size[v],
                                1.0,
                                Some((10.0, 2000.0)),
                                "",
                                false,
                            );
                        }
                    });
                    ui.label(RichText::new("Or type: canvas 100 120 100").weak());
                    ui.separator();
                    self.unit_picker(ui);
                });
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
        if let Some(e) = &self.edit {
            let poly = &o.poly;
            ui.label(
                RichText::new(format!(
                    "Editing: {} {} selected",
                    e.sel.count(),
                    e.sel.mode.label()
                ))
                .color(Color32::from_rgb(255, 170, 80)),
            );
            if let Some(c) = crate::edit_mode::centre_of(poly, &e.sel.point_set(poly)) {
                ui.horizontal(|ui| {
                    ui.label("Middle")
                        .on_hover_text("Drag or type to move the selection (or: at x 5)");
                    let (moved, active) = position_row(ui, c);
                    self.nudge(moved, active);
                });
            }
            ui.label(
                RichText::new(format!(
                    "{} points, {} edges, {} faces",
                    poly.positions.len(),
                    poly.edges().len(),
                    poly.faces.len()
                ))
                .weak(),
            );
        }
        let size = o.mesh.size();
        egui::Grid::new("info").num_columns(2).show(ui, |ui| {
            ui.label("Size");
            ui.label(units::dims(size));
            ui.end_row();
            if let Some((lo, hi)) = o.mesh.bounds() {
                ui.label("At").on_hover_text(
                    "Its middle (and bottom, for Z). Drag or type to move it (or: at x 5)",
                );
                let at = Vec3::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z);
                ui.horizontal(|ui| {
                    let (moved, active) = position_row(ui, at);
                    self.nudge(moved, active);
                });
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
                ui.label(units::volume(o.mesh.volume().abs()));
            } else {
                ui.label(
                    RichText::new(format!("no, {} open edges", o.open_edges))
                        .color(Color32::from_rgb(240, 170, 80)),
                )
                .on_hover_text("Slicers may print it wrong. Fine for a reference.");
            }
            ui.end_row();
        });
        let fits = size.x <= self.canvas.size.x
            && size.y <= self.canvas.size.y
            && size.z <= self.canvas.size.z;
        if !fits && !o.reference {
            ui.label(
                RichText::new("Bigger than the canvas").color(Color32::from_rgb(240, 170, 80)),
            );
        }

        ui.horizontal_wrapped(|ui| {
            let mut reference = o.reference;
            if ui
                .checkbox(&mut reference, "Reference (Shift+R)")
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
            if ui.button("Put on floor (B)").clicked() {
                self.run(&ctx, Command::Drop);
            }
            if ui.button("Delete").clicked() {
                self.run(&ctx, Command::Delete);
            }
        });

        ui.separator();
        self.copies_panel(ui, &o);

        ui.separator();
        self.combine_panel(ui, &o);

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
                    "Last measured {}. To match your caliper, type fix and the real size, e.g. fix 31.5",
                    units::len(a.distance(b))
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
        let insetting = self.edit.as_ref().and_then(|e| e.inset.as_ref());
        let live = insetting.map(|i| {
            let typed = if i.typed.is_empty() {
                String::new()
            } else {
                format!("   typed: {}", i.typed)
            };
            format!("{}{typed}", self.preview.1)
        });
        let live = live.or_else(|| {
            self.transform.as_ref().map(|t| {
                let typed = if t.typed.is_empty() {
                    String::new()
                } else {
                    format!("   typed: {}", t.typed)
                };
                format!("{}{typed}", self.preview.1)
            })
        });
        ui.horizontal(|ui| match (&live, &self.status) {
            (Some(text), _) => {
                ui.label(RichText::new(text).strong());
            }
            (None, Some((text, true))) => {
                ui.label(RichText::new(text).color(Color32::from_rgb(240, 170, 80)));
            }
            (None, Some((text, false))) => {
                ui.label(text);
            }
            (None, None) => {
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
        if let Some(t) = &self.transform {
            let what = match t.kind {
                Kind::Move => "Move the pointer",
                Kind::Rotate => "Circle the pointer around it",
                Kind::Scale => "Pointer away or towards it",
            };
            let what = if t.by_drag == Some(true) && t.start.is_none() {
                "Drag it where you want it"
            } else if t.extrude {
                "Move the pointer to pull it out"
            } else {
                what
            };
            return format!(
                "{what}  ·  X Y Z lock an axis  ·  type a number  ·  Ctrl snap  ·  Enter, click or let go to apply  ·  Esc cancel"
            );
        }
        if self.tool == Tool::Select {
            if let Some(h) = self.edit_hints() {
                return h;
            }
        }
        match self.tool {
            Tool::Handles(kind) => {
                let what = match kind {
                    Kind::Move => "Drag an arrow, or the square",
                    Kind::Rotate => "Drag a ring",
                    Kind::Scale => "Drag a cube, or the square",
                };
                format!(
                    "{what}  ·  Shift one direction  ·  Ctrl snap  ·  click to select  ·  W E R with the pointer  ·  Q or Esc select"
                )
            }
            Tool::Measure { first: None } => {
                "Click the first point (corners snap)  ·  Esc stop".into()
            }
            Tool::Measure { first: Some(_) } => "Click the second point  ·  Esc stop".into(),
            Tool::Select if self.scene.selected.is_some() => {
                "Tab edit  ·  W move  ·  E rotate  ·  R scale  ·  B on floor  ·  M measure  ·  Shift+R reference  ·  H hide  ·  Del remove  ·  Space command  ·  F1 help".into()
            }
            Tool::Select => {
                "Shift+A add a shape  ·  Ctrl+O open  ·  Ctrl+E export  ·  Arrows orbit  ·  1 3 7 views  ·  F frame  ·  ] next object  ·  Space command  ·  F1 help".into()
            }
        }
    }

    /// Shift+A: pick a shape with a number key or a click.
    fn add_window(&mut self, ctx: &egui::Context) {
        if !self.show_add {
            return;
        }
        let mut open = true;
        let mut picked = None;
        egui::Window::new("Add a shape")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                for (n, shape) in Shape::DEFAULTS.into_iter().enumerate() {
                    let text = format!("{}   {}   ({})", n + 1, shape.name(), shape.command());
                    if ui.button(text).clicked() {
                        picked = Some(shape);
                    }
                }
                ui.add_space(4.0);
                ui.label(RichText::new("Exact sizes: Esc, then type e.g. box 40 20 5").weak());
                ui.input_mut(|i| {
                    let keys = [
                        Key::Num1,
                        Key::Num2,
                        Key::Num3,
                        Key::Num4,
                        Key::Num5,
                        Key::Num6,
                    ];
                    for (n, key) in keys.into_iter().enumerate() {
                        if i.consume_key(Modifiers::NONE, key) {
                            picked = Some(Shape::DEFAULTS[n]);
                        }
                    }
                    if i.consume_key(Modifiers::NONE, Key::Escape) {
                        self.show_add = false;
                    }
                });
            });
        if let Some(shape) = picked {
            self.show_add = false;
            self.run(ctx, Command::Add(shape));
        } else if !open {
            self.show_add = false;
        }
    }

    /// A column of tool buttons, so everything works with a mouse or pen.
    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        ui.add_space(4.0);
        let moving = self.transform.as_ref().map(|t| t.kind);
        let tools = [
            ("Select", "Click to pick an object (Q)", None),
            ("Move", "Move it (W)", Some(Kind::Move)),
            ("Rotate", "Turn it (E)", Some(Kind::Rotate)),
            ("Scale", "Resize it (R)", Some(Kind::Scale)),
        ];
        for (short, tip, kind) in tools {
            let on = match kind {
                None => moving.is_none() && self.tool == Tool::Select,
                Some(k) => moving == Some(k) || self.tool == Tool::Handles(k),
            };
            if ui.selectable_label(on, short).on_hover_text(tip).clicked() {
                match kind {
                    None => {
                        self.cancel_transform();
                        self.tool = Tool::Select;
                    }
                    Some(k) => self.choose_handles(k),
                }
            }
        }
        let measuring = matches!(self.tool, Tool::Measure { .. });
        if ui
            .selectable_label(measuring, "Measure")
            .on_hover_text("Measure (M)")
            .clicked()
        {
            self.run(&ui.ctx().clone(), Command::Measure);
        }
        ui.separator();
        if ui
            .button("Add")
            .on_hover_text("Add a shape (Shift+A)")
            .clicked()
        {
            self.show_add = true;
        }
        // One switch in and out of editing points, edges and faces.
        let editing = self.edit.is_some();
        let tip = if editing {
            "Back to objects (Tab)"
        } else {
            "Edit points, edges and faces (Tab)"
        };
        if ui
            .selectable_label(editing, "Edit")
            .on_hover_text(tip)
            .clicked()
        {
            self.run(&ui.ctx().clone(), Command::Edit);
        }
        if editing {
            self.select_modes(ui);
        }
        // While moving, axis buttons for mouse and pen.
        if let Some(t) = self.transform.as_mut() {
            ui.separator();
            for axis in [Axis::X, Axis::Y, Axis::Z] {
                if ui
                    .selectable_label(t.axis == Some(axis), format!("{axis:?} axis"))
                    .on_hover_text("Lock to this axis")
                    .clicked()
                {
                    t.toggle_axis(axis);
                }
            }
            ui.separator();
            if ui.button("Apply").clicked() {
                self.apply_transform();
            } else if ui.button("Cancel").clicked() {
                self.cancel_transform();
            }
        }
    }

    /// Moves the selection (edit mode) or the object by `d`, from the side
    /// panel. One undo step per drag or typed number (`active`: a box is
    /// still being dragged or typed in).
    fn nudge(&mut self, moved: Option<Vec3>, active: bool) {
        let Some(d) = moved else {
            self.nudging &= active;
            return;
        };
        if !self.nudging {
            self.scene.checkpoint();
        }
        self.nudging = active;
        let m = Mat4::from_translation(d);
        if let (Some(poly), Some(e)) = (self.edit_poly(), &self.edit) {
            let sym = self.scene.objects[e.object].symmetry;
            let out = crate::edit_mode::moved(&poly, &e.sel.point_set(&poly), m, sym.as_ref());
            let i = e.object;
            self.scene.objects[i].set_poly(out);
        } else if let Some(o) = self.scene.selected_mut() {
            o.transform(m);
        }
    }

    /// Joins, subtracts or overlaps the selected object with another.
    fn combine(&mut self, op: crate::boolean::Op, name: &str) {
        use crate::boolean::Op;
        if self.edit.is_some() {
            return self.warn("Finish editing first (Tab)");
        }
        let Some(keep) = self.scene.selected else {
            return self.warn("Select an object first (click it)");
        };
        let others: Vec<usize> = (0..self.scene.objects.len())
            .filter(|&i| i != keep && !self.scene.objects[i].reference)
            .collect();
        let word = match op {
            Op::Join => "join",
            Op::Cut => "subtract",
            Op::Overlap => "overlap",
        };
        let other = if name.trim().is_empty() {
            match others.as_slice() {
                [one] => *one,
                [] => return self.warn("It needs another object to work with"),
                _ => return self.warn(format!("Which one? e.g. {word} Cylinder")),
            }
        } else {
            match self.scene.find(name).filter(|&i| i != keep) {
                Some(i) => i,
                None => return self.warn(format!("No other object called {name}")),
            }
        };
        let (a, b) = (&self.scene.objects[keep], &self.scene.objects[other]);
        let (kept, used) = (a.name.clone(), b.name.clone());
        match crate::boolean::boolean(&a.mesh, &b.mesh, op) {
            Ok(poly) => {
                self.scene.combine(keep, other, poly);
                let what = match op {
                    Op::Join => format!("Joined {used} into {kept}"),
                    Op::Cut => format!("Cut {used} out of {kept}"),
                    Op::Overlap => format!("Kept where {kept} and {used} overlap"),
                };
                self.say(format!("{what}. Ctrl+Z brings {used} back"));
            }
            Err(e) => self.warn(e),
        }
    }

    /// Cuts the selected object in two across an axis.
    fn split(&mut self, axis: Axis, at: Option<f32>) {
        if self.edit.is_some() {
            return self.warn("Finish editing first (Tab)");
        }
        let Some(o) = self.scene.selected() else {
            return self.warn("Select an object first (click it)");
        };
        let Some((lo, hi)) = o.mesh.bounds() else {
            return;
        };
        let i = axis.index();
        let at = at.unwrap_or((lo[i] + hi[i]) / 2.0);
        let names = match axis {
            Axis::X => ["left", "right"],
            Axis::Y => ["front", "back"],
            Axis::Z => ["bottom", "top"],
        };
        let name = o.name.clone();
        match crate::boolean::split_at(&o.mesh, i, at) {
            Ok((first, second)) => {
                self.scene.split_selected([
                    (format!("{name} {}", names[0]), first),
                    (format!("{name} {}", names[1]), second),
                ]);
                self.say(format!(
                    "Cut in two at {} {at:.2}: {name} {} and {}",
                    format!("{axis:?}").to_lowercase(),
                    names[0],
                    names[1]
                ));
            }
            Err(e) => self.warn(e),
        }
    }

    /// Join, subtract, overlap and split, for the selected object.
    fn combine_panel(&mut self, ui: &mut egui::Ui, o: &crate::scene::Object) {
        use crate::boolean::Op;
        let ctx = ui.ctx().clone();
        ui.label(RichText::new("Combine and split").strong());
        let others: Vec<String> = self
            .scene
            .objects
            .iter()
            .filter(|x| x.name != o.name && !x.reference)
            .map(|x| x.name.clone())
            .collect();
        if !others.contains(&self.combine_with) {
            self.combine_with = others.first().cloned().unwrap_or_default();
        }
        if !others.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label("With");
                egui::ComboBox::from_id_salt("combine-with")
                    .selected_text(self.combine_with.clone())
                    .show_ui(ui, |ui| {
                        for name in &others {
                            ui.selectable_value(&mut self.combine_with, name.clone(), name);
                        }
                    });
            });
            ui.horizontal_wrapped(|ui| {
                for (text, tip, op) in [
                    ("Join", "Make them one part (or type: join Cylinder)", Op::Join),
                    (
                        "Subtract",
                        "Cut the other one out of this: holes, pockets (or type: subtract Cylinder)",
                        Op::Cut,
                    ),
                    (
                        "Overlap",
                        "Keep only where they overlap (or type: overlap Cylinder)",
                        Op::Overlap,
                    ),
                ] {
                    if ui.button(text).on_hover_text(tip).clicked() {
                        let name = self.combine_with.clone();
                        self.run(&ctx, Command::Combine(op, name));
                    }
                }
            });
        }
        let (lo, hi) = o.mesh.bounds().unwrap_or_default();
        let (axis, at, for_mesh) = &mut self.split_at;
        if *for_mesh != o.mesh_id {
            *for_mesh = o.mesh_id;
            *at = (lo[axis.index()] + hi[axis.index()]) / 2.0;
        }
        let mut go = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Split at");
            let before = *axis;
            egui::ComboBox::from_id_salt("split-axis")
                .selected_text(format!("{axis:?}"))
                .width(36.0)
                .show_ui(ui, |ui| {
                    for a in [Axis::X, Axis::Y, Axis::Z] {
                        ui.selectable_value(axis, a, format!("{a:?}"));
                    }
                });
            if *axis != before {
                *at = (lo[axis.index()] + hi[axis.index()]) / 2.0;
            }
            let i = axis.index();
            length_drag(ui, at, 0.1, Some((lo[i], hi[i])), "", true);
            go = ui
                .button("Cut in two")
                .on_hover_text(
                    "Both halves closed, e.g. to print a case in two (or type: split z 5)",
                )
                .clicked();
        });
        if go {
            let (axis, at, _) = self.split_at;
            self.run(&ctx, Command::Split(axis, Some(at)));
        }
    }

    /// Duplicate, mirror, symmetry and arrays, for the selected object.
    fn copies_panel(&mut self, ui: &mut egui::Ui, o: &crate::scene::Object) {
        let ctx = ui.ctx().clone();
        ui.label(RichText::new("Copies and mirrors").strong());
        ui.horizontal_wrapped(|ui| {
            if ui.button("Duplicate (Shift+D)").clicked() {
                self.run(&ctx, Command::Duplicate);
            }
            ui.label("Mirror");
            for axis in [Axis::X, Axis::Y, Axis::Z] {
                if ui
                    .button(format!("{axis:?}"))
                    .on_hover_text(format!("Flip it across {axis:?}"))
                    .clicked()
                {
                    self.run(&ctx, Command::Mirror(axis));
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Symmetry")
                .on_hover_text("Model one half; the other side follows (Shift+X)");
            let current = o.symmetry.map(|m| {
                let n = m.normal.abs();
                if n.x >= n.y && n.x >= n.z {
                    Axis::X
                } else if n.y >= n.z {
                    Axis::Y
                } else {
                    Axis::Z
                }
            });
            for axis in [Axis::X, Axis::Y, Axis::Z] {
                if ui
                    .selectable_label(current == Some(axis), format!("{axis:?}"))
                    .clicked()
                {
                    self.run(&ctx, Command::Symmetry(Some(axis)));
                }
            }
            if ui
                .selectable_label(current.is_none(), "Off")
                .on_hover_text("Make both halves real")
                .clicked()
                && current.is_some()
            {
                self.run(&ctx, Command::Symmetry(None));
            }
        });
        ui.horizontal_wrapped(|ui| {
            let (count, axis, step, scale, turn) = &mut self.array;
            ui.label("Array");
            ui.add(egui::DragValue::new(count).range(2..=500).suffix(" in all"));
            egui::ComboBox::from_id_salt("array-axis")
                .selected_text(format!("{axis:?}"))
                .width(36.0)
                .show_ui(ui, |ui| {
                    for a in [Axis::X, Axis::Y, Axis::Z] {
                        ui.selectable_value(axis, a, format!("{a:?}"));
                    }
                });
            length_drag(ui, step, 0.5, None, "", true);
            ui.label("scale");
            ui.add(egui::DragValue::new(scale).range(0.1..=2.0).speed(0.005));
            ui.label("turn");
            ui.add(egui::DragValue::new(turn).range(-180.0..=180.0).suffix("°"));
        });
        if ui
            .button("Make array")
            .on_hover_text("Or type: array 10 x 12 scale 0.95 turn 5")
            .clicked()
        {
            let (count, axis, step, scale, turn) = self.array;
            self.run(
                &ctx,
                Command::Array {
                    count,
                    axis,
                    step,
                    scale,
                    turn,
                },
            );
        }
    }

    /// Edit mode's buttons: what to pick, and the tools.
    /// Points, edges, faces and box select, under the Edit switch.
    fn select_modes(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        for (mode, text, key) in [
            (Elem::Point, "Points", "1"),
            (Elem::Edge, "Edges", "2"),
            (Elem::Face, "Faces", "3"),
        ] {
            if ui
                .selectable_label(self.edit_mode == mode, text)
                .on_hover_text(format!("Select {} ({key})", mode.label()))
                .clicked()
            {
                self.set_elem(mode);
            }
        }
        let boxing = self.edit.as_ref().is_some_and(|e| e.boxing);
        if ui
            .selectable_label(boxing, "Box")
            .on_hover_text("Drag a box to select in (B)")
            .clicked()
        {
            if let Some(e) = &mut self.edit {
                e.boxing = !e.boxing;
            }
        }
    }

    /// The shelf along the top: the tools for what's being worked on. It
    /// spills onto another row when the window is narrow.
    fn shelf(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if self.edit.is_some() {
                self.edit_shelf(ui);
            } else {
                self.object_shelf(ui);
            }
        });
    }

    fn object_shelf(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        for shape in Shape::DEFAULTS {
            if ui
                .button(shape.name())
                .on_hover_text(format!(
                    "Add a {} (or type {})",
                    shape.name().to_lowercase(),
                    shape.command()
                ))
                .clicked()
            {
                self.run(&ctx, Command::Add(shape));
            }
        }
        ui.separator();
        use crate::boolean::Op;
        for (text, tip, command) in [
            (
                "Duplicate",
                "Copy it, then move the copy (Shift+D)",
                Command::Duplicate,
            ),
            (
                "Mirror",
                "Flip it across X (or type mirror y)",
                Command::Mirror(Axis::X),
            ),
            (
                "On floor",
                "Put it on the floor, in the middle (B)",
                Command::Drop,
            ),
        ] {
            if ui.button(text).on_hover_text(tip).clicked() {
                self.run(&ctx, command);
            }
        }
        ui.separator();
        for (text, tip, command) in [
            (
                "Join",
                "Join it with the other part (or type join Name)",
                Command::Combine(Op::Join, String::new()),
            ),
            (
                "Subtract",
                "Cut the other part out of it (or type subtract Name)",
                Command::Combine(Op::Cut, String::new()),
            ),
            (
                "Overlap",
                "Keep only where they overlap (or type overlap Name)",
                Command::Combine(Op::Overlap, String::new()),
            ),
            (
                "Split",
                "Cut it in two across its middle (or type split z 5)",
                Command::Split(Axis::Z, None),
            ),
        ] {
            if ui.button(text).on_hover_text(tip).clicked() {
                self.run(&ctx, command);
            }
        }
    }

    fn edit_shelf(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        for (text, tip, command) in [
            (
                "Extrude",
                "Pull faces or edges out (Shift+E)",
                Command::Extrude(None),
            ),
            (
                "Inset",
                "Shrink faces into themselves (Shift+I)",
                Command::Inset(None),
            ),
            (
                "Bevel",
                "Bevel the selected edges: drag or type the width, Up / Down to round (Ctrl+B)",
                Command::Bevel(None, 1),
            ),
            (
                "Loop cut",
                "Cut round across an edge (L)",
                Command::LoopCut(1),
            ),
            (
                "Knife",
                "Cut between two points or edges (K)",
                Command::Knife,
            ),
            ("Merge", "Merge points into one (Shift+M)", Command::Merge),
            (
                "Fill",
                "Fill holes, or make a face (Shift+F)",
                Command::Fill,
            ),
            (
                "Bridge",
                "Join two faces with a tube (Shift+B)",
                Command::Bridge,
            ),
            (
                "Duplicate",
                "Copy the faces and move them (Shift+D)",
                Command::Duplicate,
            ),
            (
                "Walls",
                "Hollow it into 2 mm walls; selected faces become the opening (or type: shell 1.6)",
                Command::Shell(2.0),
            ),
            (
                "Loop",
                "Select the whole loop (double-click or Alt+click one)",
                Command::Loop,
            ),
            (
                "Grow",
                "Grow the selection by one step (])",
                Command::Grow(true),
            ),
            ("Smooth", "Round it off (Shift+S)", Command::Smooth(1)),
            ("Delete", "Delete the selection (X)", Command::Delete),
        ] {
            if ui.button(text).on_hover_text(tip).clicked() {
                self.run(&ctx, command);
            }
        }
        let sym = self.scene.selected().is_some_and(|o| o.symmetry.is_some());
        if ui
            .selectable_label(sym, "Symmetry")
            .on_hover_text("Model one half across X; the other follows (Shift+X)")
            .clicked()
        {
            self.toggle_symmetry();
        }
    }

    /// Closing with unsaved changes asks first (on the desktop; the
    /// browser keeps the scene by itself).
    fn close_window(&mut self, ctx: &egui::Context) {
        #[cfg(target_arch = "wasm32")]
        let _ = ctx;
        #[cfg(not(target_arch = "wasm32"))]
        {
            if ctx.input(|i| i.viewport().close_requested()) && self.unsaved() && !self.closing {
                self.closing = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            if !self.closing {
                return;
            }
            let mut choice = None;
            egui::Window::new("Save first?")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label("The scene has changes that aren't saved.");
                    ui.horizontal(|ui| {
                        if ui.button("Save").clicked() {
                            choice = Some(0);
                        }
                        if ui.button("Don't save").clicked() {
                            choice = Some(1);
                        }
                        if ui.button("Cancel").clicked() {
                            choice = Some(2);
                        }
                    });
                });
            match choice {
                Some(0) => {
                    self.save(false);
                    if !self.unsaved() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    self.closing = false;
                }
                Some(1) => {
                    self.saved = (self.scene.version, self.canvas.size);
                    self.closing = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Some(_) => self.closing = false,
                None => {}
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
        self.check_edit();
        self.keys(&ctx);
        self.check_edit();
        #[cfg(target_arch = "wasm32")]
        {
            let now = ctx.input(|i| i.time);
            self.keep(now);
            if self.kept.2 > 0.0 {
                ctx.request_repaint_after(std::time::Duration::from_millis(1100));
            }
        }

        egui::Panel::top("top").show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("bottom").show(ui, |ui| self.bottom_bar(ui));
        egui::Panel::top("shelf").show(ui, |ui| self.shelf(ui));
        egui::Panel::left("tools")
            .resizable(false)
            .exact_size(88.0)
            .show(ui, |ui| {
                // Short windows: the tools scroll instead of being cut off.
                egui::ScrollArea::vertical()
                    .id_salt("tools")
                    .auto_shrink([false, true])
                    .show(ui, |ui| self.toolbar(ui));
            });
        egui::Panel::right("side")
            .resizable(true)
            .default_size(250.0)
            .show(ui, |ui| self.side_panel(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| viewport::show(self, ui));

        self.close_window(&ctx);
        self.export_window(&ctx);
        self.add_window(&ctx);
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

/// A box for a length: it shows and takes the chosen unit, and holds mm.
fn length_drag(
    ui: &mut egui::Ui,
    mm: &mut f32,
    speed_mm: f32,
    range: Option<(f32, f32)>,
    prefix: &str,
    with_unit: bool,
) -> egui::Response {
    let u = units::current();
    let mut v = *mm / u.mm();
    // No "-0.00" for a hair below zero.
    if v.abs() < 1e-4 {
        v = 0.0;
    }
    let shown = v;
    let mut d = egui::DragValue::new(&mut v)
        .speed(speed_mm / u.mm())
        .fixed_decimals(u.decimals())
        .prefix(prefix);
    if with_unit {
        d = d.suffix(format!(" {}", u.suffix()));
    }
    if let Some((lo, hi)) = range {
        d = d.range(lo / u.mm()..=hi / u.mm());
    }
    let r = ui.add(d);
    if r.changed() && v != shown {
        *mm = v * u.mm();
    }
    r
}

/// Edit mode's tools, for the menu.
fn edit_tools() -> [(&'static str, Command); 13] {
    [
        ("Select all / none   A", Command::SelectAll),
        ("Select loop   Alt+click", Command::Loop),
        ("Grow selection   ]", Command::Grow(true)),
        ("Shrink selection   [", Command::Grow(false)),
        ("Extrude   Shift+E", Command::Extrude(None)),
        ("Inset   Shift+I", Command::Inset(None)),
        ("Bevel edges   Ctrl+B", Command::Bevel(None, 1)),
        ("Loop cut   L", Command::LoopCut(1)),
        ("Knife   K", Command::Knife),
        ("Merge points   Shift+M", Command::Merge),
        ("Bridge two faces   Shift+B", Command::Bridge),
        ("Relax points", Command::Relax(3)),
        ("Delete   X", Command::Delete),
    ]
}

/// Tools for the whole object (or, in edit mode, also the selection).
fn whole_tools() -> [(&'static str, Command); 8] {
    [
        ("Chamfer edges 1 mm", Command::Bevel(Some(1.0), 1)),
        ("Round edges 1 mm", Command::Bevel(Some(1.0), 6)),
        ("Hollow into 2 mm walls (shell)", Command::Shell(2.0)),
        ("Fill holes / make face   Shift+F", Command::Fill),
        ("Smooth (round off)   Shift+S", Command::Smooth(1)),
        ("Subdivide (same shape)", Command::Subdivide(1)),
        ("Weld close points", Command::Weld(0.01)),
        ("Flip inside out", Command::Flip),
    ]
}

/// X, Y and Z boxes to drag or type in. Gives how far it moved, and
/// whether one is still being dragged or typed in.
fn position_row(ui: &mut egui::Ui, at: Vec3) -> (Option<Vec3>, bool) {
    let mut out = None;
    let mut active = false;
    for i in 0..3 {
        let mut v = at[i];
        let r = length_drag(ui, &mut v, 0.1, None, ["x ", "y ", "z "][i], false);
        active |= r.dragged() || r.has_focus();
        if v != at[i] {
            let mut d = Vec3::ZERO;
            d[i] = v - at[i];
            out = Some(d);
        }
    }
    (out, active)
}
