//! Edit mode in the app: Tab in and out, 1 2 3 for points, edges or
//! faces, and the keys and commands that run the tools in `edit.rs`.

use std::collections::BTreeSet;
use std::sync::Arc;

use eframe::egui;
use egui::{Key, KeyboardShortcut, Modifiers};
use glam::{Mat4, Vec2, Vec3};

use crate::app::App;
use crate::commands::{Axis, Command};
use crate::edit::{self, Done, Elem, Mirror, Pick, Selection};
use crate::mesh::Mesh;
use crate::poly::PolyMesh;
use crate::transform::{Kind, Transform};

pub struct EditState {
    /// The object being edited (always the selected one).
    pub object: usize,
    pub sel: Selection,
    /// B was pressed: the next drag draws a box to select in.
    pub boxing: bool,
    /// Where the box started, while dragging.
    pub box_from: Option<egui::Pos2>,
    /// What's under the pointer.
    pub hover: Option<Pick>,
    /// An inset in progress.
    pub inset: Option<Inset>,
    /// The selection before an extrude, for when it's cancelled.
    pub before_extrude: Option<Selection>,
    /// The model as it would be, while moving or insetting.
    pub preview: Option<Preview>,
    /// What's drawn for the selection, kept until it changes.
    pub drawn: Option<Drawn>,
}

/// A loop picked with a double-click.
pub enum Picked {
    Edges(BTreeSet<crate::poly::Edge>),
    Faces(BTreeSet<usize>),
}

/// An inset, or a bevel, sized with the pointer or typed.
pub struct Inset {
    pub typed: String,
    pub start: Option<Vec2>,
    pub amount: f32,
    /// A bevel, with this many steps round (Up / Down change it).
    pub bevel: Option<u32>,
}

/// The edges a bevel works on: the selected ones, or in point and face
/// mode the creased edges among them.
pub fn bevel_edges(poly: &PolyMesh, sel: &Selection) -> BTreeSet<crate::poly::Edge> {
    match sel.mode {
        Elem::Edge => sel.edges.clone(),
        _ => {
            let sharp = edit::sharp_edges(poly, 1.0);
            sel.edge_set(poly).intersection(&sharp).copied().collect()
        }
    }
}

pub struct Preview {
    /// The move or inset amount it was made for.
    pub key: [f32; 16],
    pub poly: Arc<PolyMesh>,
    pub mesh: Arc<Mesh>,
    pub id: u64,
}

/// The selection, ready to draw: an overlay of the selected faces and
/// the edges as lines.
pub struct Drawn {
    pub mesh_id: u64,
    pub sel: Selection,
    pub faces: Arc<Mesh>,
    pub faces_id: u64,
    pub edges: Vec<(Vec3, Vec3)>,
    pub selected_edges: Vec<(Vec3, Vec3)>,
    /// The mirrored side's edges, with symmetry on.
    pub mirror_edges: Vec<(Vec3, Vec3)>,
}

impl EditState {
    fn new(object: usize, mode: Elem) -> EditState {
        EditState {
            object,
            sel: Selection::new(mode),
            boxing: false,
            box_from: None,
            hover: None,
            inset: None,
            before_extrude: None,
            preview: None,
            drawn: None,
        }
    }
}

impl App {
    pub fn toggle_edit(&mut self) {
        if self.edit.take().is_some() {
            self.transform = None;
            return self.say("Back to objects");
        }
        if self.scene.selected.is_none() && self.scene.objects.len() == 1 {
            self.scene.selected = Some(0);
        }
        let Some(i) = self.scene.selected else {
            return self.warn("Select an object to edit first (click it)");
        };
        self.transform = None;
        // The handles stay on, for the selected points, edges or faces.
        if !self.tool.selects() {
            self.tool = crate::viewport::Tool::Select;
        }
        self.edit = Some(EditState::new(i, self.edit_mode));
        self.say(format!(
            "Editing {}: click {}. 1 points, 2 edges, 3 faces. Tab to finish",
            self.scene.objects[i].name,
            self.edit_mode.label()
        ));
    }

    /// Symmetry on an axis (through the object's middle, keeping the +
    /// side), or off (both halves become real).
    pub fn set_symmetry(&mut self, axis: Option<Axis>) {
        if self.scene.selected.is_none() && self.scene.objects.len() == 1 {
            self.scene.selected = Some(0);
        }
        let Some(o) = self.scene.selected() else {
            return self.warn("Select an object first (click it)");
        };
        if axis.is_none() && o.symmetry.is_none() {
            return self.say("Symmetry is already off");
        }
        let mirror = axis.and_then(|a| {
            let (lo, hi) = o.mesh.bounds()?;
            let dir = [Vec3::X, Vec3::Y, Vec3::Z][a.index()];
            Some(Mirror {
                point: (lo + hi) / 2.0,
                normal: dir,
            })
        });
        self.scene.checkpoint();
        if let Some(o) = self.scene.selected_mut() {
            o.set_symmetry(mirror);
        }
        if let Some(e) = &mut self.edit {
            e.sel.clear();
        }
        self.say(match axis {
            Some(a) => format!(
                "Symmetry across {a:?}: edit the + side, the other follows. Shift+X or symmetry off to stop"
            ),
            None => "Symmetry off: both halves are real now".into(),
        });
    }

    pub fn toggle_symmetry(&mut self) {
        let on = self.scene.selected().is_some_and(|o| o.symmetry.is_some());
        self.set_symmetry(if on { None } else { Some(Axis::X) });
    }

    /// The model being edited, as it is now (not the preview).
    pub fn edit_poly(&self) -> Option<Arc<PolyMesh>> {
        let e = self.edit.as_ref()?;
        Some(Arc::clone(&self.scene.objects.get(e.object)?.poly))
    }

    /// Leaves edit mode if its object went away (deleted, undone,
    /// another one selected), and drops selected things that are gone.
    pub fn check_edit(&mut self) {
        let Some(e) = &mut self.edit else {
            return;
        };
        let alive = self.scene.selected == Some(e.object) && e.object < self.scene.objects.len();
        if !alive {
            self.edit = None;
            self.transform = None;
            return;
        }
        e.sel.sanitize(&self.scene.objects[e.object].poly);
    }

    pub fn set_elem(&mut self, mode: Elem) {
        self.edit_mode = mode;
        let Some(poly) = self.edit_poly() else {
            return;
        };
        if let Some(e) = &mut self.edit {
            e.sel.set_mode(mode, &poly);
        }
        self.say(format!("Selecting {}", mode.label()));
    }

    /// Swaps in a tool's result, with undo.
    fn edit_done(&mut self, what: &str, result: Done) -> bool {
        match result {
            Ok((poly, sel)) => {
                self.scene.checkpoint();
                let Some(e) = &mut self.edit else {
                    return false;
                };
                self.scene.objects[e.object].set_poly(poly);
                self.edit_mode = sel.mode;
                e.sel = sel;
                let open = self.scene.objects[e.object].open_edges;
                if open == 0 {
                    self.say(what.to_string());
                } else {
                    self.say(format!("{what}. Not watertight: {open} open edges"));
                }
                true
            }
            Err(e) => {
                self.warn(e);
                false
            }
        }
    }

    /// Whole-object tools also work outside edit mode.
    fn on_whole(&mut self, what: &str, f: impl FnOnce(&PolyMesh) -> PolyMesh) {
        if self.edit.is_some() {
            let poly = self.edit_poly().unwrap();
            let mode = self.edit_mode;
            self.edit_done(what, Ok((f(&poly), Selection::new(mode))));
            return;
        }
        let done = self.change_selected(&what.to_lowercase(), |o| {
            let poly = f(&o.poly);
            o.set_poly(poly);
        });
        if done {
            let report = self.selected_report();
            self.say(format!("{what}. {report}"));
        }
    }

    /// Runs an edit tool; false if this command isn't one.
    pub fn run_edit(&mut self, command: &Command) -> bool {
        let needs_edit = matches!(
            command,
            Command::SelectAll
                | Command::Extrude(_)
                | Command::Inset(_)
                | Command::LoopCut(_)
                | Command::Knife
                | Command::Merge
                | Command::Bridge
                | Command::Relax(_)
                | Command::Loop
                | Command::Grow(_)
        );
        if needs_edit && self.edit.is_none() {
            self.warn("That's for edit mode: Tab, then select points, edges or faces");
            return true;
        }
        let poly = self.edit_poly();
        let sel = self.edit.as_ref().map(|e| e.sel.clone());
        match (command, poly, sel) {
            (Command::Edit, ..) => self.toggle_edit(),
            (Command::SelectAll, Some(poly), _) => {
                if let Some(e) = &mut self.edit {
                    e.sel.toggle_all(&poly);
                }
            }
            (Command::Extrude(None), ..) => self.start_extrude(),
            (Command::Extrude(Some(d)), Some(poly), Some(sel)) => {
                let d = *d;
                match edit::extrude(&poly, &sel) {
                    Ok((out, next, normal)) => {
                        let dir = normal.unwrap_or(Vec3::Z);
                        let moved = edit::transform_points(
                            &out,
                            &next.point_set(&out),
                            Mat4::from_translation(dir * d),
                        );
                        self.edit_done(
                            &format!("Extruded {}", crate::units::len(d)),
                            Ok((moved, next)),
                        );
                    }
                    Err(e) => self.warn(e),
                }
            }
            (Command::Inset(None), ..) => self.start_inset(),
            (Command::Bevel(None, steps), ..) => self.start_bevel(*steps),
            (Command::Bevel(Some(w), steps), Some(poly), Some(sel)) => {
                let edges = bevel_edges(&poly, &sel);
                let what = format!("Bevelled {}", crate::units::len(*w));
                self.edit_done(&what, edit::bevel(&poly, &edges, *w, *steps));
            }
            (Command::Bevel(Some(w), steps), ..) => {
                let (w, steps) = (*w, *steps);
                self.on_whole_result(
                    &format!("Bevelled the sharp edges {}", crate::units::len(w)),
                    |p| edit::bevel(p, &edit::sharp_edges(p, 30.0), w, steps).map(|r| r.0),
                );
            }
            (Command::Inset(Some(d)), Some(poly), Some(sel)) => {
                let d = *d;
                self.edit_done(
                    &format!("Inset {}", crate::units::len(d)),
                    edit::inset(&poly, &sel, d),
                );
            }
            (Command::LoopCut(n), Some(poly), Some(sel)) => {
                let what = if *n == 1 {
                    "Cut".to_string()
                } else {
                    format!("Cut {n} times")
                };
                self.edit_done(&what, edit::loop_cut(&poly, &sel, *n));
            }
            (Command::Knife, Some(poly), Some(sel)) => {
                self.edit_done("Cut", edit::knife(&poly, &sel));
            }
            (Command::Merge, Some(poly), Some(sel)) => {
                self.edit_done("Merged", edit::merge(&poly, &sel));
            }
            (Command::Bridge, Some(poly), Some(sel)) => {
                self.edit_done("Bridged", edit::bridge(&poly, &sel));
            }
            (Command::Relax(n), Some(poly), Some(sel)) => {
                let points = sel.point_set(&poly);
                let n = *n;
                if points.is_empty() {
                    self.warn("Select points to relax");
                } else {
                    let out = edit::relax(&poly, &points, n);
                    self.edit_done("Relaxed", Ok((out, sel)));
                }
            }
            (Command::Fill, poly, sel) => match (poly, sel) {
                (Some(poly), Some(sel)) => {
                    self.edit_done("Filled", edit::fill(&poly, &sel));
                }
                _ => self.on_whole_result("Filled the holes", |p| {
                    edit::fill(p, &Selection::new(Elem::Face)).map(|r| r.0)
                }),
            },
            (Command::Weld(d), ..) => {
                let d = *d;
                let mut gone = 0;
                self.on_whole("Welded", |p| {
                    let (out, n) = edit::weld(p, d);
                    gone = n;
                    out
                });
                if self.scene.selected().is_some() {
                    self.say(format!(
                        "Welded {gone} points closer than {}",
                        crate::units::len(d)
                    ));
                }
            }
            (Command::Subdivide(n), ..) => {
                let n = *n;
                self.on_whole("Subdivided", |p| {
                    (0..n).fold(p.clone(), |p, _| edit::subdivide(&p, false))
                });
            }
            (Command::Smooth(n), ..) => {
                let n = *n;
                self.on_whole("Smoothed", |p| {
                    (0..n).fold(p.clone(), |p, _| edit::subdivide(&p, true))
                });
            }
            (Command::Flip, Some(poly), Some(sel)) if !sel.is_empty() => {
                let faces = sel.face_set(&poly);
                self.edit_done("Flipped", Ok((edit::flip(&poly, &faces), sel)));
            }
            (Command::Flip, ..) => self.on_whole("Flipped inside out", |p| {
                let all: BTreeSet<usize> = (0..p.faces.len()).collect();
                edit::flip(p, &all)
            }),
            (Command::Duplicate, Some(poly), Some(sel)) => {
                if self.edit_done("Duplicated", edit::duplicate(&poly, &sel)) {
                    if let Some(e) = &mut self.edit {
                        e.before_extrude = Some(sel);
                    }
                    self.start_edit_transform(Kind::Move);
                    if let Some(t) = &mut self.transform {
                        t.undo_on_cancel = true;
                    }
                }
            }
            (Command::Mirror(axis), Some(poly), Some(sel)) => {
                let axis = *axis;
                self.edit_done(
                    &format!("Mirrored across {axis:?}"),
                    edit::mirror_points(&poly, &sel, axis.index()),
                );
            }
            (Command::Shell(t), poly, sel) => {
                let t = *t;
                let what = format!("Walls {} thick", crate::units::len(t));
                match (poly, sel) {
                    (Some(poly), Some(sel)) => {
                        // Selected faces become the opening.
                        let base = if sel.face_set(&poly).is_empty() {
                            Ok((*poly).clone())
                        } else {
                            edit::delete(
                                &poly,
                                &Selection {
                                    mode: Elem::Face,
                                    faces: sel.face_set(&poly),
                                    ..Selection::new(Elem::Face)
                                },
                            )
                            .map(|r| r.0)
                        };
                        let result = base.and_then(|p| edit::shell(&p, t));
                        let mode = self.edit_mode;
                        self.edit_done(&what, result.map(|p| (p, Selection::new(mode))));
                    }
                    _ => self.on_whole_result(&what, |p| edit::shell(p, t)),
                }
            }
            (Command::At(at), Some(poly), Some(sel)) => {
                let mut result: Done = Ok(((*poly).clone(), sel.clone()));
                for (axis, v) in at.iter().enumerate() {
                    if let Some(v) = v {
                        result = result.and_then(|(p, s)| edit::set_coordinate(&p, &s, axis, *v));
                    }
                }
                self.edit_done("Placed", result);
            }
            (Command::Loop, Some(poly), Some(sel)) => {
                let next = loops(&poly, &sel);
                if next.is_empty() {
                    self.warn("Select an edge (or two faces side by side) to select its loop");
                } else if let Some(e) = &mut self.edit {
                    e.sel = next;
                    let n = e.sel.count();
                    self.say(format!("Loop: {n} selected"));
                }
            }
            (Command::Grow(more), Some(poly), Some(sel)) => {
                let next = edit::grow(&poly, &sel, *more);
                if let Some(e) = &mut self.edit {
                    e.sel = next;
                }
            }
            (Command::Symmetry(axis), ..) => {
                let axis = *axis;
                self.set_symmetry(axis);
            }
            (Command::Delete, Some(poly), Some(sel)) => {
                self.edit_done("Deleted", edit::delete(&poly, &sel));
            }
            (Command::Move(d), Some(poly), Some(sel)) => {
                let d = Vec3::from(*d);
                self.edit_points("move", &poly, &sel, |_| Mat4::from_translation(d));
            }
            (Command::Rotate(axis, degrees), Some(poly), Some(sel)) => {
                let turn = Mat4::from_axis_angle(
                    [Vec3::X, Vec3::Y, Vec3::Z][axis.index()],
                    degrees.to_radians(),
                );
                self.edit_points("rotate", &poly, &sel, |c| {
                    Mat4::from_translation(c) * turn * Mat4::from_translation(-c)
                });
            }
            (Command::Scale(f), Some(poly), Some(sel)) => {
                let f = *f;
                self.edit_points("scale", &poly, &sel, |c| {
                    Mat4::from_translation(c)
                        * Mat4::from_scale(Vec3::splat(f))
                        * Mat4::from_translation(-c)
                });
            }
            _ => return false,
        }
        true
    }

    fn on_whole_result(
        &mut self,
        what: &str,
        f: impl FnOnce(&PolyMesh) -> Result<PolyMesh, String>,
    ) {
        let Some(poly) = self.scene.selected().map(|o| Arc::clone(&o.poly)) else {
            return self.warn("Select an object first (click it)");
        };
        match f(&poly) {
            Ok(out) => self.on_whole(what, |_| out),
            Err(e) => self.warn(e),
        }
    }

    /// Moves the selected points with a matrix made from their middle.
    fn edit_points(
        &mut self,
        what: &str,
        poly: &PolyMesh,
        sel: &Selection,
        m: impl FnOnce(Vec3) -> Mat4,
    ) {
        let points = sel.point_set(poly);
        let Some(centre) = centre_of(poly, &points) else {
            return self.warn(format!("Select something to {what} first"));
        };
        let out = edit::transform_points(poly, &points, m(centre));
        let done = match what {
            "move" => "Moved",
            "rotate" => "Turned",
            _ => "Scaled",
        };
        self.edit_done(done, Ok((out, sel.clone())));
    }

    // ----- Move, rotate, scale and extrude with the pointer -----

    /// W / E / R in edit mode: the selection follows the pointer.
    pub fn start_edit_transform(&mut self, kind: Kind) {
        let (Some(poly), Some(e)) = (self.edit_poly(), self.edit.as_mut()) else {
            return;
        };
        let points = e.sel.point_set(&poly);
        let Some(centre) = centre_of(&poly, &points) else {
            return self.warn(format!(
                "Select {} to {} first",
                self.edit_mode.label(),
                kind.label().to_lowercase()
            ));
        };
        e.preview = None;
        self.transform = Some(Transform::around(kind, centre));
        self.preview = (Mat4::IDENTITY, String::new());
    }

    fn start_extrude(&mut self) {
        let (Some(poly), Some(sel)) = (self.edit_poly(), self.edit.as_ref().map(|e| e.sel.clone()))
        else {
            return;
        };
        match edit::extrude(&poly, &sel) {
            Ok((out, next, normal)) => {
                self.edit_done("Extrude", Ok((out, next)));
                if let Some(e) = &mut self.edit {
                    e.before_extrude = Some(sel);
                }
                self.start_edit_transform(Kind::Move);
                if let Some(t) = &mut self.transform {
                    t.along = normal;
                    t.extrude = true;
                    t.undo_on_cancel = true;
                }
            }
            Err(e) => self.warn(e),
        }
    }

    pub fn apply_edit_transform(&mut self, m: Mat4, text: &str) {
        let (Some(poly), Some(e)) = (self.edit_poly(), self.edit.as_mut()) else {
            return;
        };
        e.before_extrude = None;
        e.preview = None;
        let sel = e.sel.clone();
        let sym = self.scene.objects[e.object].symmetry;
        let out = moved(&poly, &sel.point_set(&poly), m, sym.as_ref());
        self.edit_done(text, Ok((out, sel)));
    }

    /// A cancelled extrude takes the new faces back too.
    pub fn cancel_edit_transform(&mut self, t: &Transform) {
        let Some(e) = self.edit.as_mut() else {
            return;
        };
        e.preview = None;
        if t.undo_on_cancel {
            let before = e.before_extrude.take();
            self.scene.undo_discard();
            if let (Some(e), Some(sel)) = (self.edit.as_mut(), before) {
                e.sel = sel;
            }
        }
    }

    // ----- Inset with the pointer -----

    fn start_inset(&mut self) {
        let (Some(poly), Some(e)) = (self.edit_poly(), self.edit.as_mut()) else {
            return;
        };
        if e.sel.face_set(&poly).is_empty() {
            return self.warn("Select faces to inset (3, then click them)");
        }
        e.preview = None;
        e.inset = Some(Inset {
            typed: String::new(),
            start: None,
            amount: 0.0,
            bevel: None,
        });
    }

    fn start_bevel(&mut self, steps: u32) {
        let (Some(poly), Some(e)) = (self.edit_poly(), self.edit.as_mut()) else {
            return self.warn("Outside edit mode, type the width: bevel 1 (every sharp edge)");
        };
        if bevel_edges(&poly, &e.sel).is_empty() {
            return self.warn("Select edges to bevel (2, then click them)");
        }
        e.preview = None;
        e.inset = Some(Inset {
            typed: String::new(),
            start: None,
            amount: 0.0,
            bevel: Some(steps),
        });
    }

    pub fn apply_inset(&mut self) {
        let Some(e) = self.edit.as_mut() else {
            return;
        };
        let Some(inset) = e.inset.take() else {
            return;
        };
        e.preview = None;
        let (Some(poly), Some(sel)) = (self.edit_poly(), self.edit.as_ref().map(|e| e.sel.clone()))
        else {
            return;
        };
        if inset.amount <= 0.0 {
            return self.say("Nothing changed");
        }
        if let Some(steps) = inset.bevel {
            let text = format!("Bevelled {}", crate::units::len(inset.amount));
            let edges = bevel_edges(&poly, &sel);
            self.edit_done(&text, edit::bevel(&poly, &edges, inset.amount, steps));
            return;
        }
        let text = format!("Inset {}", crate::units::len(inset.amount));
        self.edit_done(&text, edit::inset(&poly, &sel, inset.amount));
    }

    pub fn cancel_inset(&mut self) {
        if let Some(e) = self.edit.as_mut() {
            if e.inset.take().is_some() {
                e.preview = None;
                self.say("Cancelled");
            }
        }
    }

    /// The inset amount: typed, or how far right the pointer went.
    pub fn update_inset(&mut self, pointer: Option<Vec2>, mm_per_point: f32) {
        let snap = self.snap;
        let Some(inset) = self.edit.as_mut().and_then(|e| e.inset.as_mut()) else {
            return;
        };
        if inset.start.is_none() {
            inset.start = pointer;
        }
        inset.amount = match inset.typed.parse::<f32>().ok().filter(|v| v.is_finite()) {
            // Typed in the chosen unit.
            Some(v) => (v * crate::units::current().mm()).max(0.0),
            None => match (inset.start, pointer) {
                (Some(s), Some(p)) => {
                    let step = if snap { 0.5 } else { 0.05 };
                    (((p.x - s.x) * mm_per_point) / step).round().max(0.0) * step
                }
                _ => 0.0,
            },
        };
        self.preview.1 = match inset.bevel {
            Some(1) => format!(
                "Bevel {}, flat (Up: rounder)",
                crate::units::len(inset.amount)
            ),
            Some(n) => format!(
                "Bevel {}, {n} steps round (Up / Down)",
                crate::units::len(inset.amount)
            ),
            None => format!("Inset {}", crate::units::len(inset.amount)),
        };
    }

    /// Keeps the preview model in step with the move or inset.
    pub fn update_edit_preview(&mut self) {
        let (Some(poly), Some(e)) = (self.edit_poly(), self.edit.as_ref()) else {
            return;
        };
        let sym = self.scene.objects[e.object].symmetry;
        let (key, make): ([f32; 16], Box<dyn Fn() -> Option<PolyMesh>>) =
            if let Some(inset) = &e.inset {
                let amount = inset.amount;
                let sel = e.sel.clone();
                let poly = Arc::clone(&poly);
                let bevel = inset.bevel;
                let mut key = [0.0; 16];
                key[0] = amount;
                key[1] = bevel.map_or(0.0, |n| n as f32);
                (
                    key,
                    Box::new(move || match bevel {
                        _ if amount <= 0.0 => Some((*poly).clone()),
                        Some(steps) => {
                            let edges = bevel_edges(&poly, &sel);
                            edit::bevel(&poly, &edges, amount, steps).ok().map(|r| r.0)
                        }
                        None => edit::inset(&poly, &sel, amount).ok().map(|r| r.0),
                    }),
                )
            } else if self.transform.is_some() {
                let m = self.preview.0;
                let points = e.sel.point_set(&poly);
                let poly = Arc::clone(&poly);
                (
                    m.to_cols_array(),
                    Box::new(move || Some(moved(&poly, &points, m, sym.as_ref()))),
                )
            } else {
                return;
            };
        if e.preview.as_ref().is_some_and(|p| p.key == key) {
            return;
        }
        let Some(out) = make() else {
            return;
        };
        let mesh = crate::scene::full_mesh(&out, sym.as_ref()).0;
        if let Some(e) = self.edit.as_mut() {
            e.preview = Some(Preview {
                key,
                poly: Arc::new(out),
                mesh: Arc::new(mesh),
                id: crate::scene::next_mesh_id(),
            });
        }
    }

    // ----- Keys -----

    /// Keys while an inset is running.
    pub fn inset_keys(&mut self, ctx: &egui::Context) {
        self.snap = ctx.input(|i| i.modifiers.command || i.modifiers.ctrl);
        let events = ctx.input(|i| i.events.clone());
        let (mut apply, mut cancel) = (false, false);
        let Some(inset) = self.edit.as_mut().and_then(|e| e.inset.as_mut()) else {
            return;
        };
        for event in events {
            match event {
                egui::Event::Text(text) => {
                    for c in text.chars() {
                        let ok = c.is_ascii_digit() || (c == '.' && !inset.typed.contains('.'));
                        if ok {
                            inset.typed.push(c);
                        }
                    }
                }
                egui::Event::Key {
                    key, pressed: true, ..
                } => match key {
                    Key::Backspace => {
                        inset.typed.pop();
                    }
                    Key::Enter | Key::I => apply = true,
                    Key::ArrowUp | Key::ArrowDown => {
                        if let Some(n) = &mut inset.bevel {
                            let up = key == Key::ArrowUp;
                            *n = if up {
                                (*n + 1).min(32)
                            } else {
                                n.saturating_sub(1).max(1)
                            };
                        }
                    }
                    Key::Escape => cancel = true,
                    _ => {}
                },
                _ => {}
            }
        }
        if apply {
            self.apply_inset();
        } else if cancel {
            self.cancel_inset();
        }
    }

    /// Edit mode's own keys. True when one was used.
    pub fn edit_keys(&mut self, ctx: &egui::Context) -> bool {
        let pressed = |mods: Modifiers, key: Key| {
            ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(mods, key)))
        };
        let shift = Modifiers::SHIFT;
        let none = Modifiers::NONE;
        // Shift versions first: a plain key would take them too.
        if pressed(shift, Key::X) {
            self.toggle_symmetry();
            return true;
        }
        if pressed(Modifiers::COMMAND, Key::B) {
            self.run(ctx, Command::Bevel(None, 1));
            return true;
        }
        let shifted = [
            (Key::D, Command::Duplicate),
            (Key::E, Command::Extrude(None)),
            (Key::I, Command::Inset(None)),
            (Key::M, Command::Merge),
            (Key::F, Command::Fill),
            (Key::B, Command::Bridge),
            (Key::S, Command::Smooth(1)),
        ];
        for (key, command) in shifted {
            if pressed(shift, key) {
                self.run(ctx, command);
                return true;
            }
        }
        for (key, mode) in [
            (Key::Num1, Elem::Point),
            (Key::Num2, Elem::Edge),
            (Key::Num3, Elem::Face),
        ] {
            if pressed(none, key) {
                self.set_elem(mode);
                return true;
            }
        }
        for (key, kind) in [
            (Key::W, Kind::Move),
            (Key::E, Kind::Rotate),
            (Key::R, Kind::Scale),
        ] {
            if pressed(none, key) {
                self.start_edit_transform(kind);
                return true;
            }
        }
        let plain = [
            (Key::CloseBracket, Command::Grow(true)),
            (Key::OpenBracket, Command::Grow(false)),
            (Key::A, Command::SelectAll),
            (Key::L, Command::LoopCut(1)),
            (Key::K, Command::Knife),
            (Key::X, Command::Delete),
            (Key::Delete, Command::Delete),
            (Key::Backspace, Command::Delete),
        ];
        for (key, command) in plain {
            if pressed(none, key) {
                self.run(ctx, command);
                return true;
            }
        }
        if pressed(none, Key::B) {
            if let Some(e) = &mut self.edit {
                e.boxing = !e.boxing;
                let on = e.boxing;
                self.say(if on {
                    "Drag a box to select in (Shift adds)"
                } else {
                    "Box select off"
                });
            }
            return true;
        }
        if self.tool == crate::viewport::Tool::Select && pressed(none, Key::Escape) {
            let Some(e) = &mut self.edit else {
                return false;
            };
            if e.boxing {
                e.boxing = false;
            } else if !e.sel.is_empty() {
                e.sel.clear();
            } else {
                self.toggle_edit();
            }
            return true;
        }
        false
    }

    /// Hints along the bottom in edit mode.
    pub fn edit_hints(&self) -> Option<String> {
        let e = self.edit.as_ref()?;
        if e.inset.as_ref().is_some_and(|i| i.bevel.is_some()) {
            return Some(
                "Pointer right to widen  ·  Up / Down rounder or flatter  ·  type a number  ·  Enter or click apply  ·  Esc cancel"
                    .into(),
            );
        }
        if e.inset.is_some() {
            return Some(
                "Pointer right to inset more  ·  type a number  ·  Ctrl snap  ·  Enter or click apply  ·  Esc cancel"
                    .into(),
            );
        }
        if e.boxing {
            return Some("Drag a box around what to select  ·  Shift adds  ·  Esc stop".into());
        }
        Some(match (self.edit_mode, e.sel.is_empty()) {
            (_, true) => format!(
                "Click {} (Shift adds)  ·  1 points  2 edges  3 faces  ·  A all  ·  B box  ·  Tab done",
                self.edit_mode.label()
            ),
            (Elem::Face, false) => "W E R move  ·  Shift+E extrude  ·  Shift+I inset  ·  Shift+B bridge two  ·  X delete  ·  Tab done".into(),
            (Elem::Edge, false) => "W E R move  ·  Ctrl+B bevel  ·  L loop cut  ·  K knife (two edges)  ·  Shift+E extrude  ·  Shift+F fill  ·  X delete  ·  Tab done".into(),
            (Elem::Point, false) => "W E R move  ·  Shift+M merge  ·  K knife (two points)  ·  Shift+F fill / make face  ·  X delete  ·  Tab done".into(),
        })
    }
}

/// Whole loops through the selection: edge loops through selected edges;
/// with faces, the ring through two that sit side by side.
pub fn loops(poly: &PolyMesh, sel: &Selection) -> Selection {
    let mut next = Selection::new(sel.mode);
    match sel.mode {
        Elem::Face => {
            let faces: Vec<usize> = sel.faces.iter().copied().collect();
            for (i, &f) in faces.iter().enumerate() {
                for &g in &faces[i + 1..] {
                    if let Some(across) = across_shared(poly, f, g) {
                        next.faces.extend(edit::face_loop(poly, across));
                    }
                }
            }
        }
        _ => {
            for e in sel.edge_set(poly) {
                next.edges.extend(edit::edge_loop(poly, e));
            }
            let mode = sel.mode;
            next.mode = Elem::Edge;
            next.set_mode(mode, poly);
        }
    }
    next
}

/// For two four-sided faces sharing an edge: an edge of the first that
/// crosses the shared one, so the ring runs through both.
fn across_shared(poly: &PolyMesh, f: usize, g: usize) -> Option<crate::poly::Edge> {
    let (a, b) = (&poly.faces[f], &poly.faces[g]);
    if a.len() != 4 {
        return None;
    }
    let k = (0..4).find(|&k| {
        let e = crate::poly::edge(a[k], a[(k + 1) % 4]);
        PolyMesh::face_edges(b).any(|(x, y)| crate::poly::edge(x, y) == e)
    })?;
    Some(crate::poly::edge(a[(k + 1) % 4], a[(k + 2) % 4]))
}

/// Moves points; with symmetry, points on the mirror stay on it.
pub fn moved(poly: &PolyMesh, points: &BTreeSet<u32>, m: Mat4, sym: Option<&Mirror>) -> PolyMesh {
    let mut out = edit::transform_points(poly, points, m);
    if let Some(s) = sym {
        let eps = poly
            .positions
            .iter()
            .fold(0f32, |a, p| a.max(p.abs().max_element()))
            * 1e-5
            + 1e-5;
        for &v in points {
            let i = v as usize;
            if s.distance(poly.positions[i]).abs() <= eps {
                let p = out.positions[i];
                out.positions[i] = p - s.distance(p) * s.normal;
            }
        }
    }
    out
}

/// The middle of a set of corners' box.
pub fn centre_of(poly: &PolyMesh, points: &BTreeSet<u32>) -> Option<Vec3> {
    let (lo, hi) = points
        .iter()
        .filter_map(|&v| poly.positions.get(v as usize))
        .fold(None, |acc: Option<(Vec3, Vec3)>, &p| {
            Some(acc.map_or((p, p), |(lo, hi)| (lo.min(p), hi.max(p))))
        })?;
    Some((lo + hi) / 2.0)
}
