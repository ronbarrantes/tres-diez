//! The 3D view: moving around with a trackpad, mouse or keys, clicking to
//! select and measure, and what gets drawn.

use std::sync::Arc;

use eframe::egui;
use egui::{Color32, Pos2, Rect, Sense, Stroke};
use glam::{Mat4, Vec2, Vec3};

use crate::app::{App, ScrollMode};
use crate::render::{Frame, Item, Line};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tool {
    Select,
    /// Measuring: waiting for the first point, or the second.
    Measure {
        first: Option<Vec3>,
    },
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

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let aspect = rect.width() / rect.height().max(1.0);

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
    let drag = response.drag_delta();
    if drag != egui::Vec2::ZERO {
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
    let proj = Projector {
        rect,
        matrix: projection * view,
        camera: app.camera,
    };

    // ----- Moving, turning, scaling -----
    let pointer = response
        .hover_pos()
        .or_else(|| ui.input(|i| i.pointer.latest_pos()))
        .map(|p| Vec2::new(p.x, p.y));
    let mut transforming = false;
    if let Some(t) = app.transform.as_mut() {
        transforming = true;
        if t.start.is_none() {
            t.start = pointer;
        }
        let t = t.clone();
        app.preview = t.compute(pointer, &app.camera, &proj, rect.height(), app.snap);
        ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
        if response.clicked() {
            app.apply_transform();
        } else if response.secondary_clicked() {
            app.cancel_transform();
        }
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
    if response.clicked() && !transforming {
        if let Some(at) = response.interact_pointer_pos() {
            let picked = pick(app, &proj, aspect, at);
            match app.tool {
                Tool::Select => {
                    app.scene.selected = picked.map(|(i, _)| i);
                    if let Some(o) = app.scene.selected() {
                        let text = format!("{}: {} mm", o.name, crate::app::dims(o.mesh.size()));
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
                            "{:.2} mm  (x {:.2}, y {:.2}, z {:.2}). Click again for another, Esc to stop",
                            d.length(),
                            d.x.abs(),
                            d.y.abs(),
                            d.z.abs()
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
    for (i, o) in app.scene.objects.iter().enumerate() {
        if !o.visible {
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
    let mut lines = canvas_lines(app.canvas.size);
    if let Some(o) = app.scene.selected().filter(|o| o.visible) {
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
                &format!("{:.2} mm", a.distance(b)),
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
                    &format!("{:.2} mm", a.distance(b)),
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
        format!("{mode}  ·  grid 10 mm"),
        egui::FontId::proportional(12.0),
        Color32::from_gray(140),
    );
    axis_gizmo(&painter, app, rect);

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

/// The canvas: its floor with a 10 mm grid, its box, and the X and Y axes
/// from the middle.
fn canvas_lines(bed: Vec3) -> Vec<Line> {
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
        x += 10.0;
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
        y += 10.0;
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

fn box_lines(lines: &mut Vec<Line>, lo: Vec3, hi: Vec3, color: [f32; 4], on_top: bool) {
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
