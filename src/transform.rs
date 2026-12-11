//! Move, rotate and scale, like Maya (W, E, R): the object follows the
//! pointer, X / Y / Z locks it to an axis, typing a number makes it exact,
//! and Enter or a click applies it.

use glam::{Mat4, Vec2, Vec3};

use crate::camera::Camera;
use crate::commands::Axis;
use crate::units;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Move,
    Rotate,
    Scale,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Move => "Move",
            Kind::Rotate => "Rotate",
            Kind::Scale => "Scale",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Transform {
    pub kind: Kind,
    pub axis: Option<Axis>,
    /// A number being typed; when it parses, it wins over the pointer.
    pub typed: String,
    /// Where the pointer was when it started, in screen points.
    pub start: Option<Vec2>,
    /// What it turns and scales around.
    pub pivot: Vec3,
    /// A direction a move follows when no axis is locked (an extrude
    /// follows the faces' outward direction).
    pub along: Option<Vec3>,
    /// It's the second half of an extrude: cancelling takes the extrude
    /// back too.
    pub extrude: bool,
    /// Cancelling also takes back what started it (an extrude or a
    /// duplicate).
    pub undo_on_cancel: bool,
    /// The corner it's held by: holding V, this lands exactly on a corner
    /// under the pointer.
    pub anchor: Option<Vec3>,
    /// Started from a button or menu (the pointer wasn't in the view): it
    /// waits for a drag instead of following the pointer. Unknown until
    /// the view first sees it.
    pub by_drag: Option<bool>,
}

/// Turns world points into screen points and back, for working out drags.
pub trait Screen {
    fn to_screen(&self, p: Vec3) -> Option<Vec2>;
    /// The ray from the camera through a screen point: (origin, direction).
    fn ray(&self, p: Vec2) -> (Vec3, Vec3);
}

/// Where a ray crosses the flat plane at height `z`, if it does in front.
fn on_level(ray: (Vec3, Vec3), z: f32) -> Option<Vec3> {
    let (o, d) = ray;
    if d.z.abs() < 1e-4 {
        return None;
    }
    let t = (z - o.z) / d.z;
    (t > 0.0).then(|| o + d * t)
}

/// Close enough to the camera for following the floor to feel right.
fn near(camera: &Camera, p: Vec3) -> bool {
    p.distance(camera.eye()) < camera.distance * 4.0
}

impl Transform {
    pub fn new(kind: Kind, bounds: (Vec3, Vec3)) -> Transform {
        let (lo, hi) = bounds;
        let centre = (lo + hi) / 2.0;
        // Scaling keeps the base where it sits; turning is about the middle.
        Transform::around(
            kind,
            match kind {
                Kind::Scale => Vec3::new(centre.x, centre.y, lo.z),
                _ => centre,
            },
        )
    }

    pub fn around(kind: Kind, pivot: Vec3) -> Transform {
        Transform {
            kind,
            axis: None,
            typed: String::new(),
            start: None,
            pivot,
            along: None,
            extrude: false,
            undo_on_cancel: false,
            anchor: None,
            by_drag: None,
        }
    }

    pub fn label(&self) -> &'static str {
        if self.extrude {
            "Extrude"
        } else {
            self.kind.label()
        }
    }

    /// Picks an axis; the same one again frees it.
    pub fn toggle_axis(&mut self, axis: Axis) {
        self.axis = if self.axis == Some(axis) {
            None
        } else {
            Some(axis)
        };
    }

    pub fn type_char(&mut self, c: char) {
        let ok = c.is_ascii_digit()
            || (c == '.' && !self.typed.contains('.'))
            || (c == '-' && self.typed.is_empty());
        if ok {
            self.typed.push(c);
        }
    }

    fn typed_value(&self) -> Option<f32> {
        self.typed.parse::<f32>().ok().filter(|v| v.is_finite())
    }

    /// The change so far, and what it is in words. `snap` rounds to whole
    /// millimetres, 15° steps or tenths; `lock` (Shift) keeps a free move
    /// to the one direction it's going most.
    pub fn compute(
        &self,
        pointer: Option<Vec2>,
        camera: &Camera,
        screen: &impl Screen,
        view_height: f32,
        snap: bool,
        lock: bool,
    ) -> (Mat4, String) {
        let axis_vec = self.axis.map(|a| [Vec3::X, Vec3::Y, Vec3::Z][a.index()]);
        let axis_name = self.axis.map_or(String::new(), |a| format!(" {a:?}"));
        let typed = self.typed_value();
        let drag = match (self.start, pointer) {
            (Some(s), Some(p)) => Some((s, p)),
            _ => None,
        };
        let about =
            |m: Mat4| Mat4::from_translation(self.pivot) * m * Mat4::from_translation(-self.pivot);
        let round = |v: f32, step: f32| (v / step).round() * step;

        match self.kind {
            Kind::Move => {
                let axis_vec = axis_vec.or(self.along);
                let d = if let Some(n) = typed {
                    // Typed lengths are in the chosen unit.
                    axis_vec.unwrap_or(Vec3::X) * n * units::current().mm()
                } else if let Some((s, p)) = drag {
                    let delta = p - s;
                    let step = if snap { 1.0 } else { 0.1 };
                    match axis_vec {
                        Some(a) => {
                            // How far the pointer went along the axis as drawn.
                            let (Some(o), Some(t)) = (
                                screen.to_screen(self.pivot),
                                screen.to_screen(self.pivot + a),
                            ) else {
                                return (Mat4::IDENTITY, String::new());
                            };
                            let along = t - o;
                            if along.length_squared() < 1e-6 {
                                Vec3::ZERO
                            } else {
                                a * round(delta.dot(along) / along.length_squared(), step)
                            }
                        }
                        None => {
                            // Slide along the floor's level under the pointer,
                            // so things stay at their height (Z lifts them).
                            let level = (
                                on_level(screen.ray(s), self.pivot.z),
                                on_level(screen.ray(p), self.pivot.z),
                            );
                            let d = match level {
                                // Looking nearly flat along the floor: follow the
                                // screen instead.
                                // Near the horizon a tiny step is a long way
                                // off: follow the screen there too.
                                (Some(a), Some(b))
                                    if camera.back().z.abs() > 0.12
                                        && near(camera, a)
                                        && near(camera, b) =>
                                {
                                    b - a
                                }
                                _ => {
                                    let per_point = camera_mm_per_point(camera, view_height);
                                    (camera.right() * delta.x - camera.up() * delta.y) * per_point
                                }
                            };
                            let mut d =
                                Vec3::new(round(d.x, step), round(d.y, step), round(d.z, step));
                            if lock {
                                let most = d.abs().max_element();
                                for i in 0..3 {
                                    if d[i].abs() < most {
                                        d[i] = 0.0;
                                    }
                                }
                            }
                            d
                        }
                    }
                } else {
                    Vec3::ZERO
                };
                let text = match axis_vec {
                    Some(a) if self.extrude && self.axis.is_none() => {
                        format!("Extrude {}", units::len(d.dot(a)))
                    }
                    Some(a) => format!("{}{axis_name} {}", self.label(), units::len(d.dot(a))),
                    None => format!("Move {}", units::xyz(d)),
                };
                (Mat4::from_translation(d), text)
            }
            Kind::Rotate => {
                let a = axis_vec.unwrap_or(Vec3::Z);
                let degrees = if let Some(n) = typed {
                    n
                } else if let (Some((s, p)), Some(c)) = (drag, screen.to_screen(self.pivot)) {
                    let angle = |v: Vec2| (-v.y).atan2(v.x);
                    let mut d = (angle(p - c) - angle(s - c)).to_degrees();
                    d = (d + 540.0).rem_euclid(360.0) - 180.0;
                    // Seen from behind the axis, the turn goes the other way.
                    if a.dot(camera.back()) < 0.0 {
                        d = -d;
                    }
                    round(d, if snap { 15.0 } else { 1.0 })
                } else {
                    0.0
                };
                let name = if self.axis.is_none() {
                    " Z"
                } else {
                    &axis_name
                };
                (
                    about(Mat4::from_axis_angle(a, degrees.to_radians())),
                    format!("Rotate{name} {degrees:.1}°"),
                )
            }
            Kind::Scale => {
                let f = if let Some(n) = typed {
                    n
                } else if let (Some((s, p)), Some(c)) = (drag, screen.to_screen(self.pivot)) {
                    let from = (s - c).length().max(1.0);
                    round((p - c).length() / from, if snap { 0.1 } else { 0.01 })
                } else {
                    1.0
                };
                let f = if f.abs() < 1e-4 { 1e-4 } else { f };
                let v = match axis_vec {
                    Some(a) => Vec3::ONE + a * (f - 1.0),
                    None => Vec3::splat(f),
                };
                (
                    about(Mat4::from_scale(v)),
                    format!("Scale{axis_name} ×{f:.3}"),
                )
            }
        }
    }
}

/// How many mm one screen point covers at the camera's target.
pub fn camera_mm_per_point(camera: &Camera, view_height: f32) -> f32 {
    let mut probe = *camera;
    let before = probe.target;
    probe.pan(Vec2::new(0.0, 1.0), view_height);
    (probe.target - before).length()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A straight-down view, 1 mm per point, origin at (100, 100).
    struct TopDown;
    impl Screen for TopDown {
        fn to_screen(&self, p: Vec3) -> Option<Vec2> {
            Some(Vec2::new(100.0 + p.x, 100.0 - p.y))
        }
        fn ray(&self, p: Vec2) -> (Vec3, Vec3) {
            (Vec3::new(p.x - 100.0, 100.0 - p.y, 500.0), Vec3::NEG_Z)
        }
    }

    fn run(t: &Transform, pointer: Vec2) -> (Mat4, String) {
        let mut cam = Camera::default();
        cam.set_view(crate::camera::View::Top);
        t.compute(Some(pointer), &cam, &TopDown, 600.0, false, false)
    }

    #[test]
    fn typed_numbers_are_exact() {
        let mut t = Transform::new(Kind::Move, (Vec3::ZERO, Vec3::ONE));
        t.toggle_axis(Axis::Z);
        for c in "12.5".chars() {
            t.type_char(c);
        }
        let (m, text) = run(&t, Vec2::ZERO);
        assert_eq!(m.transform_point3(Vec3::ZERO), Vec3::new(0.0, 0.0, 12.5));
        assert_eq!(text, "Move Z 12.50 mm");
    }

    #[test]
    fn shift_keeps_one_direction() {
        let mut t = Transform::new(Kind::Move, (Vec3::ZERO, Vec3::ZERO));
        t.start = Some(Vec2::new(100.0, 100.0));
        let mut cam = Camera::default();
        cam.set_view(crate::camera::View::Top);
        let p = Some(Vec2::new(130.0, 90.0));
        let (m, _) = t.compute(p, &cam, &TopDown, 600.0, false, true);
        assert_eq!(m.transform_point3(Vec3::ZERO), Vec3::new(30.0, 0.0, 0.0));
        let (m, _) = t.compute(p, &cam, &TopDown, 600.0, false, false);
        assert_eq!(m.transform_point3(Vec3::ZERO), Vec3::new(30.0, 10.0, 0.0));
    }

    #[test]
    fn dragging_along_an_axis() {
        let mut t = Transform::new(Kind::Move, (Vec3::ZERO, Vec3::ZERO));
        t.toggle_axis(Axis::X);
        t.start = Some(Vec2::new(100.0, 100.0));
        let (m, _) = run(&t, Vec2::new(130.0, 80.0));
        assert!(m
            .transform_point3(Vec3::ZERO)
            .abs_diff_eq(Vec3::new(30.0, 0.0, 0.0), 1e-4));
    }

    #[test]
    fn free_moves_stay_level() {
        let mut t = Transform::new(Kind::Move, (Vec3::ZERO, Vec3::ONE));
        t.start = Some(Vec2::new(100.0, 100.0));
        let (m, _) = run(&t, Vec2::new(120.0, 90.0));
        let p = m.transform_point3(Vec3::ZERO);
        assert!(p.abs_diff_eq(Vec3::new(20.0, 10.0, 0.0), 1e-4), "{p}");
    }

    #[test]
    fn rotating_a_quarter_turn_from_above() {
        let mut t = Transform::new(Kind::Rotate, (Vec3::ZERO, Vec3::ZERO));
        t.start = Some(Vec2::new(150.0, 100.0)); // right of the middle
        let (m, _) = run(&t, Vec2::new(100.0, 50.0)); // above it
        let p = m.transform_point3(Vec3::X);
        assert!(p.abs_diff_eq(Vec3::Y, 1e-4), "{p}");
    }

    #[test]
    fn scaling_keeps_the_base_down() {
        let mut t = Transform::new(Kind::Scale, (Vec3::ZERO, Vec3::splat(10.0)));
        t.type_char('2');
        let (m, _) = run(&t, Vec2::ZERO);
        assert!(m
            .transform_point3(Vec3::new(5.0, 5.0, 0.0))
            .abs_diff_eq(Vec3::new(5.0, 5.0, 0.0), 1e-4));
        assert!(m
            .transform_point3(Vec3::new(10.0, 10.0, 10.0))
            .abs_diff_eq(Vec3::new(15.0, 15.0, 20.0), 1e-4));
    }

    #[test]
    fn only_numbers_can_be_typed() {
        let mut t = Transform::new(Kind::Move, (Vec3::ZERO, Vec3::ZERO));
        for c in "-1.2.3x-".chars() {
            t.type_char(c);
        }
        assert_eq!(t.typed, "-1.23");
    }
}
