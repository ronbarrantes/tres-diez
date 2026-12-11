//! The 3D view: moving around with a trackpad, mouse or keys, clicking to
//! select and measure, and what gets drawn.

use std::sync::Arc;

use eframe::egui;
use egui::{Color32, Pos2, Rect, Sense, Stroke};
use glam::{Mat4, Vec2, Vec3};

use crate::app::{App, ScrollMode};
use crate::edit::{Elem, Pick};
use crate::edit_mode::Drawn;
use crate::handles::{Handles, Part};
use crate::mesh::Mesh;
use crate::poly::PolyMesh;
use crate::render::{Frame, Item, Line};
use crate::transform::Kind;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tool {
    Select,
    /// Move, rotate or scale with handles on the selection; clicks still
    /// select.
    Handles(Kind),
    /// Measuring: waiting for the first point, or the second.
    Measure {
        first: Option<Vec3>,
    },
}

impl Tool {
    /// Clicks pick things (the select tool, and the handles).
    pub fn selects(self) -> bool {
        matches!(self, Tool::Select | Tool::Handles(_))
    }
}

/// How far, in points, a click may be from a corner and still snap to it.
const SNAP: f32 = 12.0;
const ORBIT_PER_POINT: f32 = 0.008;

const BACKGROUND: [f32; 3] = [0.105, 0.11, 0.12];
const PART: [f32; 4] = [0.66, 0.71, 0.78, 1.0];
const SELECTED: [f32; 4] = [0.96, 0.64, 0.32, 1.0];
const REFERENCE: [f32; 4] = [0.42, 0.78, 0.92, 0.28];
const REFERENCE_SELECTED: [f32; 4] = [0.96, 0.7, 0.4, 0.38];
const MEASURE: [f32; 4] = [1.0, 0.86, 0.25, 1.0];
const WIRE: [f32; 4] = [0.1, 0.11, 0.13, 1.0];
const MIRROR_WIRE: [f32; 4] = [0.35, 0.37, 0.42, 1.0];
const PICKED: [f32; 4] = [1.0, 0.55, 0.15, 1.0];
const PICKED_FACE: [f32; 4] = [0.98, 0.7, 0.42, 1.0];
/// Above this many corners × triangles, hidden corners aren't worked out
/// every frame (it would be slow); only selected ones are drawn.
const DOTS_BUDGET: usize = 4_000_000;

/// Maps world points to screen points and back, for this frame.
struct Projector {
    rect: Rect,
    matrix: Mat4,
    camera: crate::camera::Camera,
}

impl Projector {
    fn to_screen(&self, p: Vec3) -> Option<Pos2> {
        let clip = self.matrix * p.extend(1.0);
        if clip.w <= 1e-6 {
            return None;
        }
        let ndc = Vec2::new(clip.x, clip.y) / clip.w;
        Some(Pos2::new(
            self.rect.left() + (ndc.x + 1.0) / 2.0 * self.rect.width(),
            self.rect.top() + (1.0 - ndc.y) / 2.0 * self.rect.height(),
        ))
    }

    fn to_ndc(&self, p: Pos2) -> Vec2 {
        Vec2::new(
            (p.x - self.rect.left()) / self.rect.width() * 2.0 - 1.0,
            1.0 - (p.y - self.rect.top()) / self.rect.height() * 2.0,
        )
    }
}

impl crate::transform::Screen for Projector {
    fn to_screen(&self, p: Vec3) -> Option<Vec2> {
        Projector::to_screen(self, p).map(|q| Vec2::new(q.x, q.y))
    }

    fn ray(&self, p: Vec2) -> (Vec3, Vec3) {
        let aspect = self.rect.width() / self.rect.height().max(1.0);
        self.camera.ray(self.to_ndc(Pos2::new(p.x, p.y)), aspect)
    }
}

/// What's under the pointer: the object and the point, snapped to a nearby
/// corner of the face it's on.
fn pick(app: &App, proj: &Projector, aspect: f32, at: Pos2) -> Option<(usize, Vec3)> {
    let (origin, dir) = app.camera.ray(proj.to_ndc(at), aspect);
    let (index, hit) = app
        .scene
        .objects
        .iter()
        .enumerate()
        .filter(|(_, o)| o.visible)
        .filter_map(|(i, o)| Some((i, o.mesh.ray_hit(origin, dir)?)))
        .min_by(|a, b| a.1.t.total_cmp(&b.1.t))?;
    let mesh = &app.scene.objects[index].mesh;
    let corner = mesh
        .corners(hit.triangle)
        .into_iter()
        .filter_map(|c| Some((c, proj.to_screen(c)?.distance(at))))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|(_, d)| *d <= SNAP)
        .map(|(c, _)| c);
    Some((index, corner.unwrap_or(hit.point)))
}

/// Where the handles sit and how big: on the selected object, or on the
/// selected points, edges or faces.
fn handles_for(app: &App, kind: Kind, proj: &Projector) -> Option<Handles> {
    let base = if let Some(e) = &app.edit {
        let poly = app.edit_poly()?;
        crate::edit_mode::centre_of(&poly, &e.sel.point_set(&poly))?
    } else {
        let (lo, hi) = app.scene.selected()?.mesh.bounds()?;
        (lo + hi) / 2.0
    };
    // They follow a move as it's dragged.
    let origin = match &app.transform {
        Some(t) if t.kind == Kind::Move => app.preview.0.transform_point3(base),
        _ => base,
    };
    let o = proj.to_screen(origin)?;
    let r = proj.to_screen(origin + app.camera.right())?;
    Some(Handles {
        kind,
        origin,
        mm_per_point: 1.0 / o.distance(r).max(1e-6),
        right: app.camera.right(),
        up: app.camera.up(),
    })
}

/// Which handles to show: the ones being dragged, or the chosen tool's.
fn handles_kind(app: &App) -> Option<Kind> {
    match (&app.transform, app.tool) {
        (Some(t), _) if !t.extrude => Some(t.kind),
        (None, Tool::Handles(k)) => Some(k),
        _ => None,
    }
}

fn projector(app: &App, rect: Rect) -> Projector {
    let aspect = rect.width() / rect.height().max(1.0);
    Projector {
        rect,
        matrix: app.camera.projection(aspect) * app.camera.view_matrix(),
        camera: app.camera,
    }
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let aspect = rect.width() / rect.height().max(1.0);

    // ----- Grabbing a handle (before the view turns with the drag) -----
    if let (None, Tool::Handles(kind)) = (&app.transform, app.tool) {
        if response.drag_started_by(egui::PointerButton::Primary) {
            let proj = projector(app, rect);
            // Where the press began, not where the pointer is by the time
            // it counts as a drag.
            let press = ui
                .input(|i| i.pointer.press_origin())
                .or(response.interact_pointer_pos());
            let part =
                press.and_then(|p| handles_for(app, kind, &proj)?.hit(&proj, Vec2::new(p.x, p.y)));
            // Off the handles, grabbing the selected object moves it freely.
            let on_object = part.is_none()
                && app.edit.is_none()
                && press
                    .and_then(|p| pick(app, &proj, aspect, p))
                    .map(|(i, _)| i)
                    == app.scene.selected
                && app.scene.selected.is_some();
            if let (Some(p), true) = (press, part.is_some() || on_object) {
                let anchor = grab_point(app, &proj, Vec2::new(p.x, p.y));
                app.start_transform(kind);
                app.tool = Tool::Handles(kind);
                if let Some(t) = app.transform.as_mut() {
                    t.by_drag = Some(true);
                    t.start = Some(Vec2::new(p.x, p.y));
                    t.anchor = anchor;
                    if let Some(Part::Axis(a)) = part {
                        t.axis = Some(a);
                    }
                }
            }
        }
    }

    // ----- Moving around -----
    if response.hovered() {
        let events = ui.input(|i| i.events.clone());
        for event in events {
            match event {
                egui::Event::Zoom(factor) => app.camera.zoom(factor),
                egui::Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                    source,
                    ..
                } => {
                    let points = match unit {
                        egui::MouseWheelUnit::Point => delta,
                        egui::MouseWheelUnit::Line => delta * 40.0,
                        egui::MouseWheelUnit::Page => delta * rect.height(),
                    };
                    let is_wheel = match app.scroll_mode {
                        ScrollMode::Mouse => true,
                        ScrollMode::Trackpad => false,
                        ScrollMode::Auto => match source {
                            egui::MouseWheelSource::Wheel => true,
                            egui::MouseWheelSource::Trackpad | egui::MouseWheelSource::Momentum => {
                                false
                            }
                            // Browsers don't say: wheels jump in big, whole
                            // steps on one axis; fingers glide.
                            _ => {
                                unit != egui::MouseWheelUnit::Point
                                    || (delta.x == 0.0
                                        && delta.y.abs() >= 50.0
                                        && delta.y.fract() == 0.0)
                            }
                        },
                    };
                    if modifiers.command || modifiers.ctrl {
                        app.camera.zoom((points.y * 0.01).exp());
                    } else if modifiers.shift {
                        // Some systems turn Shift+wheel sideways.
                        let d = if points.x == 0.0 {
                            Vec2::new(0.0, points.y)
                        } else {
                            Vec2::new(points.x, points.y)
                        };
                        app.camera.pan(d, rect.height());
                    } else if is_wheel {
                        app.camera.zoom((points.y * 0.004).exp());
                    } else {
                        // Fingers turn it like a drag does.
                        app.camera
                            .orbit(-points.x * ORBIT_PER_POINT, points.y * ORBIT_PER_POINT);
                    }
                }
                _ => {}
            }
        }
    }
    let boxing = app.edit.as_ref().is_some_and(|e| e.boxing);
    if boxing && response.drag_started_by(egui::PointerButton::Primary) {
        if let Some(e) = &mut app.edit {
            e.box_from = response.interact_pointer_pos();
        }
    }
    let box_from = app.edit.as_ref().and_then(|e| e.box_from);
    // While moving, turning or scaling, a drag with the main button carries
    // the object (it lets go where the drag ends) instead of turning the view.
    let carrying = (app.transform.is_some()
        || app.edit.as_ref().is_some_and(|e| e.inset.is_some()))
        && response.dragged_by(egui::PointerButton::Primary);
    let drag = response.drag_delta();
    if drag != egui::Vec2::ZERO && box_from.is_none() && !carrying {
        let shift = ui.input(|i| i.modifiers.shift);
        let pan = response.dragged_by(egui::PointerButton::Secondary)
            || response.dragged_by(egui::PointerButton::Middle)
            || shift;
        if pan {
            app.camera.pan(Vec2::new(drag.x, drag.y), rect.height());
        } else {
            app.camera
                .orbit(-drag.x * ORBIT_PER_POINT, drag.y * ORBIT_PER_POINT);
        }
    }

    let view = app.camera.view_matrix();
    let projection = app.camera.projection(aspect);
    let proj = projector(app, rect);

    // ----- Moving, turning, scaling -----
    let pointer = response
        .hover_pos()
        .or_else(|| ui.input(|i| i.pointer.latest_pos()))
        .map(|p| Vec2::new(p.x, p.y));
    let mut transforming = false;
    if app.edit.as_ref().is_some_and(|e| e.inset.is_some()) {
        transforming = true;
        let mm = crate::transform::camera_mm_per_point(&app.camera, rect.height());
        app.update_inset(pointer, mm);
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        if response.clicked() || response.drag_stopped_by(egui::PointerButton::Primary) {
            app.apply_inset();
        } else if response.secondary_clicked() {
            app.cancel_inset();
        }
    }
    if app.transform.is_some() {
        transforming = true;
        // It starts from where the pointer first is inside the view, so
        // starting from a button or menu doesn't make it jump.
        // Started from a button or menu, it waits for a press and drag.
        let inside = response.hover_pos().map(|p| Vec2::new(p.x, p.y));
        let pressed = response
            .drag_started_by(egui::PointerButton::Primary)
            .then(|| response.interact_pointer_pos())
            .flatten()
            .map(|p| Vec2::new(p.x, p.y));
        if let Some(t) = app.transform.as_mut() {
            if t.by_drag.is_none() {
                t.by_drag = Some(inside.is_none());
            }
        }
        let by_drag = app.transform.as_ref().and_then(|t| t.by_drag) == Some(true);
        let from = if by_drag { pressed } else { inside };
        if app.transform.as_ref().is_some_and(|t| t.start.is_none()) && from.is_some() {
            let anchor = from.and_then(|p| grab_point(app, &proj, p));
            if let Some(t) = app.transform.as_mut() {
                t.start = from;
                t.anchor = anchor;
            }
        }
        let t = app.transform.clone().unwrap();
        // Waiting for a drag: nothing moves until it starts.
        let pointer = if by_drag && t.start.is_none() {
            None
        } else {
            pointer
        };
        // Shift keeps it to one direction; holding V snaps onto a point.
        let shift = ui.input(|i| i.modifiers.shift);
        app.preview = t.compute(pointer, &app.camera, &proj, rect.height(), app.snap, shift);
        let v = ui.input(|i| i.key_down(egui::Key::V));
        if let (true, Kind::Move, Some(anchor), Some(p)) = (v, t.kind, t.anchor, pointer) {
            if let Some(target) = snap_point(app, &proj, Pos2::new(p.x, p.y)) {
                let d = target - anchor;
                app.preview = (
                    Mat4::from_translation(d),
                    format!("Move onto a point: {}", crate::units::xyz(d)),
                );
            }
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
        if (response.clicked() && !by_drag)
            || response.drag_stopped_by(egui::PointerButton::Primary)
        {
            app.apply_transform();
        } else if response.secondary_clicked() {
            app.cancel_transform();
        }
    }
    if app.edit.is_some() {
        app.update_edit_preview();
    }

    // ----- Edit mode: hovering, clicking, box select -----
    let editing = app.edit.is_some() && app.tool.selects() && !transforming;
    let mut box_area = None;
    if let Some(from) = box_from {
        let to = response
            .interact_pointer_pos()
            .or_else(|| ui.input(|i| i.pointer.latest_pos()))
            .unwrap_or(from);
        let area = Rect::from_two_pos(from, to);
        box_area = Some(area);
        if response.drag_stopped() || !ui.input(|i| i.pointer.any_down()) {
            let add = ui.input(|i| i.modifiers.shift);
            let picks = edit_in_box(app, &proj, area);
            if let Some(e) = &mut app.edit {
                if !add {
                    e.sel.clear();
                }
                for p in picks {
                    match p {
                        Pick::Point(v) => e.sel.points.insert(v),
                        Pick::Edge(x) => e.sel.edges.insert(x),
                        Pick::Face(f) => e.sel.faces.insert(f),
                    };
                }
                e.box_from = None;
                e.boxing = false;
                let n = e.sel.count();
                let what = e.sel.mode.label();
                app.say(format!("{n} {what} selected"));
            }
        }
    }
    let hover = if editing && box_from.is_none() {
        response.hover_pos().and_then(|p| edit_pick(app, &proj, p))
    } else {
        None
    };
    if let Some(e) = &mut app.edit {
        e.hover = hover;
    }

    // ----- Clicking -----
    let hover = if matches!(app.tool, Tool::Measure { .. }) {
        response
            .hover_pos()
            .and_then(|p| pick(app, &proj, aspect, p))
            .map(|(_, p)| p)
    } else {
        None
    };
    let alt = ui.input(|i| i.modifiers.alt);
    if editing && (response.double_clicked() || (response.clicked() && alt)) {
        let add = ui.input(|i| i.modifiers.shift);
        if let Some(at) = response.interact_pointer_pos() {
            let picked = loop_at(app, &proj, at);
            if let Some(e) = &mut app.edit {
                if !add {
                    e.sel.clear();
                }
                match picked {
                    Some(crate::edit_mode::Picked::Edges(x)) => e.sel.edges.extend(x),
                    Some(crate::edit_mode::Picked::Faces(x)) => e.sel.faces.extend(x),
                    None => {}
                }
                let n = e.sel.count();
                let what = e.sel.mode.label();
                app.say(format!("Loop: {n} {what} selected"));
            }
        }
    } else if response.clicked() && editing {
        let add = ui.input(|i| i.modifiers.shift);
        let pick = response
            .interact_pointer_pos()
            .and_then(|p| edit_pick(app, &proj, p));
        if let Some(e) = &mut app.edit {
            e.sel.click(pick, add);
            let n = e.sel.count();
            let what = e.sel.mode.label();
            app.say(format!("{n} {what} selected"));
        }
    } else if response.clicked() && !transforming {
        if let Some(at) = response.interact_pointer_pos() {
            let picked = pick(app, &proj, aspect, at);
            match app.tool {
                Tool::Select | Tool::Handles(_) => {
                    app.scene.selected = picked.map(|(i, _)| i);
                    if let Some(o) = app.scene.selected() {
                        let text = format!("{}: {}", o.name, crate::units::dims(o.mesh.size()));
                        app.say(text);
                    }
                }
                Tool::Measure { first } => match (first, picked) {
                    (_, None) => app.warn("Click on an object to measure"),
                    (None, Some((_, p))) => {
                        app.tool = Tool::Measure { first: Some(p) };
                        app.say("Now click the second point");
                    }
                    (Some(a), Some((_, b))) => {
                        app.measurement = Some((a, b));
                        app.tool = Tool::Measure { first: None };
                        let d = b - a;
                        app.say(format!(
                            "{}  ({}). Click again for another, Esc to stop",
                            crate::units::len(d.length()),
                            crate::units::xyz(d.abs()),
                        ));
                    }
                },
            }
        }
    }
    if matches!(app.tool, Tool::Measure { .. }) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }

    // ----- Drawing -----
    let mut items = Vec::new();
    let mut lines = canvas_lines(app.canvas.size);
    let editing_object = app.edit.as_ref().map(|e| e.object);
    if editing_object.is_some() {
        edit_drawing(app, &mut items, &mut lines);
    }
    if let Some(kind) = handles_kind(app) {
        if let Some(h) = handles_for(app, kind, &proj) {
            let hot = match &app.transform {
                Some(t) => t
                    .axis
                    .map(Part::Axis)
                    .or(Some(Part::Middle))
                    .filter(|_| t.start.is_some()),
                None => response
                    .hover_pos()
                    .and_then(|p| h.hit(&proj, Vec2::new(p.x, p.y))),
            };
            lines.extend(h.lines(hot));
        }
    }
    for (i, o) in app.scene.objects.iter().enumerate() {
        if !o.visible || editing_object == Some(i) {
            continue;
        }
        let selected = app.scene.selected == Some(i);
        let color = match (o.reference, selected) {
            (false, false) => PART,
            (false, true) => SELECTED,
            (true, false) => REFERENCE,
            (true, true) => REFERENCE_SELECTED,
        };
        let model = match &app.transform {
            Some(_) if selected => app.preview.0,
            _ => Mat4::IDENTITY,
        };
        items.push(Item {
            id: o.mesh_id,
            mesh: Arc::clone(&o.mesh),
            color,
            model,
        });
    }
    if let Some(o) = app
        .scene
        .selected()
        .filter(|o| o.visible && editing_object.is_none())
    {
        if let (Some((lo, hi)), None) = (o.mesh.bounds(), &app.transform) {
            box_lines(&mut lines, lo, hi, [0.96, 0.64, 0.32, 0.45], false);
        }
    }
    // The locked axis, as a long line through the pivot.
    if let Some(axis) = app
        .transform
        .as_ref()
        .and_then(|t| Some((t.pivot, t.axis?)))
    {
        let (pivot, axis) = axis;
        let dir = [Vec3::X, Vec3::Y, Vec3::Z][axis.index()];
        let color = [
            [0.9, 0.35, 0.35, 1.0],
            [0.45, 0.8, 0.4, 1.0],
            [0.4, 0.6, 0.95, 1.0],
        ][axis.index()];
        let reach = app.canvas.size.max_element() * 2.0;
        lines.push(Line {
            a: pivot - dir * reach,
            b: pivot + dir * reach,
            color,
            on_top: false,
        });
    }
    let pending = match app.tool {
        Tool::Measure { first: Some(a) } => hover.map(|b| (a, b)),
        _ => None,
    };
    for (a, b) in app.measurement.into_iter().chain(pending) {
        lines.push(Line {
            a,
            b,
            color: MEASURE,
            on_top: true,
        });
    }

    if let Some(renderer) = app.renderer.clone() {
        let frame = Frame {
            view,
            projection,
            background: BACKGROUND,
            items,
            lines,
        };
        let callback = egui_glow::CallbackFn::new(move |_info, painter| {
            if let Ok(mut r) = renderer.lock() {
                r.paint(painter.gl(), &frame);
            }
        });
        ui.painter().add(egui::PaintCallback {
            rect,
            callback: Arc::new(callback),
        });
    } else {
        ui.painter()
            .rect_filled(rect, 0.0, Color32::from_rgb(27, 28, 31));
        let message = app.gl_error.clone().unwrap_or_default();
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("The 3D view can't start: {message}"),
            egui::FontId::proportional(15.0),
            Color32::from_rgb(240, 140, 120),
        );
        return;
    }

    // ----- Labels on top -----
    let painter = ui.painter_at(rect);
    let label_font = egui::FontId::proportional(13.0);
    let mark = |p: Vec3, color: Color32| {
        if let Some(s) = proj.to_screen(p) {
            painter.circle_stroke(s, 4.0, Stroke::new(1.5, color));
        }
    };
    let yellow = Color32::from_rgb(255, 220, 64);
    if let Some((a, b)) = app.measurement {
        mark(a, yellow);
        mark(b, yellow);
        if let Some(mid) = proj.to_screen((a + b) / 2.0) {
            label(
                &painter,
                mid,
                &crate::units::len(a.distance(b)),
                yellow,
                &label_font,
            );
        }
    }
    if let Tool::Measure { first } = app.tool {
        if let Some(a) = first {
            mark(a, yellow);
            if let (Some(b), Some(mid)) = (hover, hover.and_then(|b| proj.to_screen((a + b) / 2.0)))
            {
                label(
                    &painter,
                    mid,
                    &crate::units::len(a.distance(b)),
                    yellow,
                    &label_font,
                );
            }
        }
        if let Some(h) = hover {
            mark(h, Color32::WHITE);
        }
    }

    let corner = rect.left_top() + egui::vec2(10.0, 8.0);
    let mode = if app.camera.ortho {
        "flat"
    } else {
        "perspective"
    };
    painter.text(
        corner,
        egui::Align2::LEFT_TOP,
        format!(
            "{mode}  ·  grid {}",
            match crate::units::current() {
                crate::units::Unit::Inch => "1 in",
                _ => "10 mm",
            }
        ),
        egui::FontId::proportional(12.0),
        Color32::from_gray(140),
    );
    axis_gizmo(&painter, app, rect);
    if app.edit.is_some() {
        edit_marks(app, &proj, &painter);
    }
    if let Some(area) = box_area {
        painter.rect_stroke(
            area,
            0.0,
            Stroke::new(1.0, Color32::from_rgb(255, 170, 80)),
            egui::StrokeKind::Inside,
        );
    }

    if let Some(e) = &app.edit {
        painter.text(
            rect.right_top() + egui::vec2(-10.0, 8.0),
            egui::Align2::RIGHT_TOP,
            format!(
                "EDIT  ·  {}  ·  {} selected",
                e.sel.mode.label(),
                e.sel.count()
            ),
            egui::FontId::proportional(13.0),
            Color32::from_rgb(255, 170, 80),
        );
    }
    if app.scene.objects.is_empty() {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Drop an STL, 3MF or OBJ file here, or press Ctrl+O",
            egui::FontId::proportional(16.0),
            Color32::from_gray(150),
        );
    }
}

fn label(painter: &egui::Painter, at: Pos2, text: &str, color: Color32, font: &egui::FontId) {
    let galley = painter.layout_no_wrap(text.to_string(), font.clone(), color);
    let r = Rect::from_center_size(
        at + egui::vec2(0.0, -14.0),
        galley.size() + egui::vec2(10.0, 4.0),
    );
    painter.rect_filled(r, 3.0, Color32::from_black_alpha(200));
    painter.galley(r.min + egui::vec2(5.0, 2.0), galley, color);
}

/// X, Y and Z arrows in the corner, turning with the view.
fn axis_gizmo(painter: &egui::Painter, app: &App, rect: Rect) {
    let centre = rect.left_bottom() + egui::vec2(40.0, -40.0);
    let view = app.camera.view_matrix();
    let mut axes = [
        (Vec3::X, "X", Color32::from_rgb(230, 80, 80)),
        (Vec3::Y, "Y", Color32::from_rgb(110, 200, 90)),
        (Vec3::Z, "Z", Color32::from_rgb(90, 140, 240)),
    ];
    // Draw the ones pointing away first.
    axes.sort_by(|a, b| {
        let za = view.transform_vector3(a.0).z;
        let zb = view.transform_vector3(b.0).z;
        za.total_cmp(&zb)
    });
    for (dir, name, color) in axes {
        let v = view.transform_vector3(dir);
        let tip = centre + egui::vec2(v.x, -v.y) * 26.0;
        painter.line_segment([centre, tip], Stroke::new(2.0, color));
        painter.text(
            tip + egui::vec2(v.x, -v.y) * 8.0,
            egui::Align2::CENTER_CENTER,
            name,
            egui::FontId::proportional(11.0),
            color,
        );
    }
}

/// The canvas: its floor with a grid (10 mm, or an inch), its box, and the X and Y axes
/// from the middle.
fn canvas_lines(bed: Vec3) -> Vec<Line> {
    let step = crate::units::current().grid();
    let mut lines = Vec::new();
    let (hx, hy) = (bed.x / 2.0, bed.y / 2.0);
    let minor = [0.24, 0.25, 0.28, 1.0];
    let mut x = 0.0;
    while x <= hx + 1e-3 {
        for sx in [x, -x] {
            lines.push(Line {
                a: Vec3::new(sx, -hy, 0.0),
                b: Vec3::new(sx, hy, 0.0),
                color: minor,
                on_top: false,
            });
        }
        x += step;
    }
    let mut y = 0.0;
    while y <= hy + 1e-3 {
        for sy in [y, -y] {
            lines.push(Line {
                a: Vec3::new(-hx, sy, 0.0),
                b: Vec3::new(hx, sy, 0.0),
                color: minor,
                on_top: false,
            });
        }
        y += step;
    }
    box_lines(
        &mut lines,
        Vec3::new(-hx, -hy, 0.0),
        Vec3::new(hx, hy, bed.z),
        [0.45, 0.47, 0.52, 0.7],
        false,
    );
    lines.push(Line {
        a: Vec3::ZERO,
        b: Vec3::new(hx.min(25.0), 0.0, 0.0),
        color: [0.85, 0.3, 0.3, 1.0],
        on_top: false,
    });
    lines.push(Line {
        a: Vec3::ZERO,
        b: Vec3::new(0.0, hy.min(25.0), 0.0),
        color: [0.4, 0.75, 0.35, 1.0],
        on_top: false,
    });
    lines
}

pub fn box_lines(lines: &mut Vec<Line>, lo: Vec3, hi: Vec3, color: [f32; 4], on_top: bool) {
    let c = |i: usize| {
        Vec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        )
    };
    for (a, b) in [
        (0, 1),
        (1, 3),
        (3, 2),
        (2, 0),
        (4, 5),
        (5, 7),
        (7, 6),
        (6, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ] {
        lines.push(Line {
            a: c(a),
            b: c(b),
            color,
            on_top,
        });
    }
}

// ----- Edit mode -----

/// The model on screen in edit mode: the preview while moving, or the
/// object's own.
fn shown(app: &App) -> Option<(Arc<PolyMesh>, Arc<Mesh>, u64)> {
    let e = app.edit.as_ref()?;
    if let Some(p) = &e.preview {
        if app.transform.is_some() || e.inset.is_some() {
            return Some((Arc::clone(&p.poly), Arc::clone(&p.mesh), p.id));
        }
    }
    let o = app.scene.objects.get(e.object)?;
    Some((Arc::clone(&o.poly), Arc::clone(&o.mesh), o.mesh_id))
}

/// Can the camera see this point on the model (not hidden behind it)?
fn seen(mesh: &Mesh, proj: &Projector, p: Vec3, slack: f32) -> bool {
    let Some(s) = proj.to_screen(p) else {
        return false;
    };
    let (origin, dir) = crate::transform::Screen::ray(proj, Vec2::new(s.x, s.y));
    let t = (p - origin).dot(dir);
    mesh.ray_hit(origin, dir).is_none_or(|h| h.t >= t - slack)
}

fn slack(mesh: &Mesh) -> f32 {
    mesh.size().max_element() * 1e-3 + 1e-4
}

/// The point, edge or face under the pointer, nearest first, and only
/// ones the camera can see.
fn edit_pick(app: &App, proj: &Projector, at: Pos2) -> Option<Pick> {
    let e = app.edit.as_ref()?;
    let o = app.scene.objects.get(e.object)?;
    let (poly, mesh) = (&o.poly, &o.mesh);
    let slack = slack(mesh);
    match e.sel.mode {
        Elem::Point => {
            let mut near: Vec<(f32, u32)> = poly
                .positions
                .iter()
                .enumerate()
                .filter_map(|(i, &p)| Some((proj.to_screen(p)?.distance(at), i as u32)))
                .filter(|(d, _)| *d <= SNAP)
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            near.into_iter()
                .take(24)
                .find(|&(_, v)| seen(mesh, proj, poly.positions[v as usize], slack))
                .map(|(_, v)| Pick::Point(v))
        }
        Elem::Edge => {
            let mut near: Vec<(f32, Vec3, (u32, u32))> = poly
                .edges()
                .into_iter()
                .filter_map(|(a, b)| {
                    let (pa, pb) = (poly.positions[a as usize], poly.positions[b as usize]);
                    let (sa, sb) = (proj.to_screen(pa)?, proj.to_screen(pb)?);
                    let along = sb - sa;
                    let t = ((at - sa).dot(along) / along.length_sq().max(1e-6)).clamp(0.0, 1.0);
                    let d = (sa + along * t).distance(at);
                    (d <= SNAP * 0.8).then(|| (d, pa.lerp(pb, t), (a, b)))
                })
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            near.into_iter()
                .take(24)
                .find(|(_, p, _)| seen(mesh, proj, *p, slack))
                .map(|(_, _, e)| Pick::Edge(e))
        }
        Elem::Face => {
            let aspect = proj.rect.width() / proj.rect.height().max(1.0);
            let (origin, dir) = app.camera.ray(proj.to_ndc(at), aspect);
            let hit = mesh.ray_hit(origin, dir)?;
            o.face_of.get(hit.triangle).map(|&f| Pick::Face(f as usize))
        }
    }
}

/// Everything of the current kind inside a box on screen that the camera
/// can see.
fn edit_in_box(app: &App, proj: &Projector, area: Rect) -> Vec<Pick> {
    let Some(e) = app.edit.as_ref() else {
        return Vec::new();
    };
    let Some(o) = app.scene.objects.get(e.object) else {
        return Vec::new();
    };
    let (poly, mesh) = (&o.poly, &o.mesh);
    let slack = slack(mesh);
    let inside = |p: Vec3| proj.to_screen(p).is_some_and(|s| area.contains(s));
    let ok = |p: Vec3| inside(p) && seen(mesh, proj, p, slack);
    match e.sel.mode {
        Elem::Point => (0..poly.positions.len() as u32)
            .filter(|&v| ok(poly.positions[v as usize]))
            .map(Pick::Point)
            .collect(),
        Elem::Edge => poly
            .edges()
            .into_iter()
            .filter(|&(a, b)| {
                let (pa, pb) = (poly.positions[a as usize], poly.positions[b as usize]);
                inside(pa) && inside(pb) && seen(mesh, proj, (pa + pb) / 2.0, slack)
            })
            .map(Pick::Edge)
            .collect(),
        Elem::Face => (0..poly.faces.len())
            .filter(|&f| ok(poly.centre(f)))
            .map(Pick::Face)
            .collect(),
    }
}

/// The edited object, its edges, and the selected faces on top.
fn edit_drawing(app: &mut App, items: &mut Vec<Item>, lines: &mut Vec<Line>) {
    let Some((poly, mesh, id)) = shown(app) else {
        return;
    };
    let Some(e) = app.edit.as_mut() else {
        return;
    };
    let sym = app.scene.objects[e.object].symmetry;
    let fresh = e
        .drawn
        .as_ref()
        .is_some_and(|d| d.mesh_id == id && d.sel == e.sel);
    if !fresh {
        let faces = e.sel.face_set(&poly);
        let mut overlay = PolyMesh {
            positions: poly.positions.clone(),
            faces: faces.iter().map(|&f| poly.faces[f].clone()).collect(),
        };
        // Faces with nothing selected would make an empty mesh; fine.
        overlay.faces.retain(|f| f.len() >= 3);
        let picked = e.sel.edge_set(&poly);
        let at = |v: u32| poly.positions[v as usize];
        let all = poly.edges();
        e.drawn = Some(Drawn {
            mesh_id: id,
            sel: e.sel.clone(),
            faces: Arc::new(overlay.triangulate()),
            faces_id: crate::scene::next_mesh_id(),
            edges: all.iter().map(|&(a, b)| (at(a), at(b))).collect(),
            mirror_edges: sym.map_or(Vec::new(), |m| {
                all.iter()
                    .map(|&(a, b)| (m.reflect(at(a)), m.reflect(at(b))))
                    .collect()
            }),
            selected_edges: picked
                .iter()
                .filter(|e| all.contains(e))
                .map(|&(a, b)| (at(a), at(b)))
                .collect(),
        });
    }
    let Some(d) = &e.drawn else {
        return;
    };
    let o = &app.scene.objects[e.object];
    let color = if o.reference { REFERENCE } else { PART };
    items.push(Item {
        id,
        mesh,
        color,
        model: Mat4::IDENTITY,
    });
    if !d.faces.triangles.is_empty() && e.sel.mode == Elem::Face {
        items.push(Item {
            id: d.faces_id,
            mesh: Arc::clone(&d.faces),
            color: PICKED_FACE,
            model: Mat4::IDENTITY,
        });
    }
    for &(a, b) in &d.edges {
        lines.push(Line {
            a,
            b,
            color: WIRE,
            on_top: false,
        });
    }
    for &(a, b) in &d.mirror_edges {
        lines.push(Line {
            a,
            b,
            color: MIRROR_WIRE,
            on_top: false,
        });
    }
    for &(a, b) in &d.selected_edges {
        lines.push(Line {
            a,
            b,
            color: PICKED,
            on_top: false,
        });
    }
}

/// Dots on the corners, and what's under the pointer, drawn over the view.
fn edit_marks(app: &App, proj: &Projector, painter: &egui::Painter) {
    let Some((poly, mesh, _)) = shown(app) else {
        return;
    };
    let Some(e) = app.edit.as_ref() else {
        return;
    };
    let orange = Color32::from_rgb(255, 140, 40);
    let slack = slack(&mesh);
    if e.sel.mode == Elem::Point {
        let check = poly.positions.len() * mesh.triangles.len() <= DOTS_BUDGET;
        for (i, &p) in poly.positions.iter().enumerate() {
            let picked = e.sel.points.contains(&(i as u32));
            if !picked && !check {
                continue;
            }
            if check && !seen(&mesh, proj, p, slack) {
                continue;
            }
            if let Some(s) = proj.to_screen(p) {
                if picked {
                    painter.circle_filled(s, 4.0, orange);
                } else {
                    painter.circle_filled(s, 2.5, Color32::from_gray(20));
                }
            }
        }
    }
    let white = Stroke::new(2.0, Color32::WHITE);
    let screen = |v: u32| proj.to_screen(poly.positions.get(v as usize).copied()?);
    match e.hover {
        Some(Pick::Point(v)) => {
            if let Some(s) = screen(v) {
                painter.circle_stroke(s, 6.0, white);
            }
        }
        Some(Pick::Edge((a, b))) => {
            if let (Some(sa), Some(sb)) = (screen(a), screen(b)) {
                painter.line_segment([sa, sb], white);
            }
        }
        Some(Pick::Face(f)) => {
            if let Some(face) = poly.faces.get(f) {
                let pts: Option<Vec<Pos2>> = face.iter().map(|&v| screen(v)).collect();
                if let Some(mut pts) = pts {
                    pts.push(pts[0]);
                    painter.add(egui::Shape::line(pts, Stroke::new(1.5, Color32::WHITE)));
                }
            }
        }
        None => {}
    }
}

/// The moving corner nearest the pointer when a move starts: the one that
/// Holding V snaps onto other corners.
fn grab_point(app: &App, proj: &Projector, at: Vec2) -> Option<Vec3> {
    let at = Pos2::new(at.x, at.y);
    let candidates: Vec<Vec3> = match &app.edit {
        Some(e) => {
            let poly = &app.scene.objects.get(e.object)?.poly;
            e.sel
                .point_set(poly)
                .iter()
                .map(|&v| poly.positions[v as usize])
                .collect()
        }
        None => app.scene.selected()?.mesh.positions.clone(),
    };
    candidates
        .into_iter()
        .filter_map(|p| Some((p, proj.to_screen(p)?.distance(at))))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(p, _)| p)
}

/// A corner of something else near the pointer, to snap onto.
fn snap_point(app: &App, proj: &Projector, at: Pos2) -> Option<Vec3> {
    let moving_object = app.scene.selected;
    let mut best: Option<(Vec3, f32)> = None;
    for (i, o) in app.scene.objects.iter().enumerate() {
        if !o.visible {
            continue;
        }
        let skip: std::collections::BTreeSet<u32> = match &app.edit {
            Some(e) if e.object == i => e.sel.point_set(&o.poly),
            None if moving_object == Some(i) => continue,
            _ => Default::default(),
        };
        for (v, &p) in o.mesh.positions.iter().enumerate() {
            if skip.contains(&(v as u32)) {
                continue;
            }
            let Some(s) = proj.to_screen(p) else { continue };
            let d = s.distance(at);
            if d <= SNAP && best.is_none_or(|(_, b)| d < b) {
                best = Some((p, d));
            }
        }
    }
    best.map(|(p, _)| p)
}

/// The loop under the pointer: the edge loop through an edge, or the ring
/// of faces across the face's edge nearest the pointer.
fn loop_at(app: &App, proj: &Projector, at: Pos2) -> Option<crate::edit_mode::Picked> {
    let e = app.edit.as_ref()?;
    let poly = &app.scene.objects.get(e.object)?.poly;
    match edit_pick(app, proj, at)? {
        Pick::Edge(x) => Some(crate::edit_mode::Picked::Edges(crate::edit::edge_loop(
            poly, x,
        ))),
        Pick::Point(_) => None,
        Pick::Face(f) => {
            let face = &poly.faces[f];
            let near = PolyMesh::face_edges(face).min_by(|&(a, b), &(c, d)| {
                let dist = |a: u32, b: u32| {
                    let (Some(sa), Some(sb)) = (
                        proj.to_screen(poly.positions[a as usize]),
                        proj.to_screen(poly.positions[b as usize]),
                    ) else {
                        return f32::MAX;
                    };
                    let along = sb - sa;
                    let t = ((at - sa).dot(along) / along.length_sq().max(1e-6)).clamp(0.0, 1.0);
                    (sa + along * t).distance(at)
                };
                dist(a, b).total_cmp(&dist(c, d))
            })?;
            // Like Blender: the ring of faces across the nearest edge.
            let across = crate::poly::edge(near.0, near.1);
            let mut ring = crate::edit::face_loop(poly, across);
            ring.insert(f);
            Some(crate::edit_mode::Picked::Faces(ring))
        }
    }
}
