//! Handles on the selection, to drag with the pointer like in other
//! modelers: arrows to move along an axis, rings to turn around one, and
//! cubes to stretch along one. The square in the middle moves freely (or
//! scales evenly). They keep the same size on screen however far away.

use glam::{Vec2, Vec3};

use crate::commands::Axis;
use crate::render::Line;
use crate::transform::{Kind, Screen};

/// How long the arrows are, in screen points.
pub const LENGTH: f32 = 90.0;
/// How close the pointer has to be to grab one, in screen points.
const REACH: f32 = 9.0;
const SEGMENTS: usize = 64;

/// The part of the handles under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Axis(Axis),
    /// The square in the middle.
    Middle,
}

pub struct Handles {
    pub kind: Kind,
    pub origin: Vec3,
    /// Millimetres per screen point at the origin.
    pub mm_per_point: f32,
    /// The camera's right and up, for the square in the middle.
    pub right: Vec3,
    pub up: Vec3,
}

const AXES: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];

fn dir(a: Axis) -> Vec3 {
    [Vec3::X, Vec3::Y, Vec3::Z][a.index()]
}

fn color(a: Axis) -> [f32; 4] {
    [
        [0.93, 0.32, 0.32, 1.0],
        [0.45, 0.82, 0.38, 1.0],
        [0.38, 0.58, 0.98, 1.0],
    ][a.index()]
}

const HOT: [f32; 4] = [1.0, 0.85, 0.25, 1.0];
const MIDDLE: [f32; 4] = [0.9, 0.9, 0.92, 1.0];

/// Two directions square to an axis, for its ring.
fn across(a: Axis) -> (Vec3, Vec3) {
    match a {
        Axis::X => (Vec3::Y, Vec3::Z),
        Axis::Y => (Vec3::Z, Vec3::X),
        Axis::Z => (Vec3::X, Vec3::Y),
    }
}

/// How far a point is from a segment, on screen.
fn to_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = if ab.length_squared() < 1e-9 {
        0.0
    } else {
        ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
    };
    p.distance(a + ab * t)
}

impl Handles {
    fn size(&self) -> f32 {
        LENGTH * self.mm_per_point
    }

    fn tip(&self, a: Axis) -> Vec3 {
        self.origin + dir(a) * self.size()
    }

    fn ring(&self, a: Axis) -> Vec<Vec3> {
        let (u, v) = across(a);
        let r = self.size() * 0.85;
        (0..=SEGMENTS)
            .map(|i| {
                let t = i as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
                self.origin + (u * t.cos() + v * t.sin()) * r
            })
            .collect()
    }

    /// The square in the middle, as its four corners.
    fn square(&self) -> [Vec3; 4] {
        let s = 7.0 * self.mm_per_point;
        let (r, u) = (self.right * s, self.up * s);
        let o = self.origin;
        [o - r - u, o + r - u, o + r + u, o - r + u]
    }

    /// The handle under a screen point, if any.
    pub fn hit(&self, screen: &impl Screen, at: Vec2) -> Option<Part> {
        let o = screen.to_screen(self.origin)?;
        if at.distance(o) < REACH {
            return Some(Part::Middle);
        }
        let mut best: Option<(f32, Part)> = None;
        let mut consider = |d: f32, part: Part| {
            if d < REACH && best.is_none_or(|(b, _)| d < b) {
                best = Some((d, part));
            }
        };
        for a in AXES {
            match self.kind {
                Kind::Move => {
                    if let Some(t) = screen.to_screen(self.tip(a)) {
                        consider(to_segment(at, o, t), Part::Axis(a));
                    }
                }
                Kind::Scale => {
                    if let Some(t) = screen.to_screen(self.tip(a)) {
                        // The cube at the end is the easy bit to grab.
                        consider(at.distance(t) * 0.7, Part::Axis(a));
                        consider(to_segment(at, o, t), Part::Axis(a));
                    }
                }
                Kind::Rotate => {
                    let ring: Vec<Vec2> = self
                        .ring(a)
                        .iter()
                        .filter_map(|&p| screen.to_screen(p))
                        .collect();
                    for w in ring.windows(2) {
                        consider(to_segment(at, w[0], w[1]), Part::Axis(a));
                    }
                }
            }
        }
        best.map(|(_, p)| p)
    }

    /// Lines to draw: `hot` is the part under the pointer or being dragged.
    pub fn lines(&self, hot: Option<Part>) -> Vec<Line> {
        let mut lines = Vec::new();
        // Lines are one pixel thin: a few side by side make them bolder.
        let thick = |lines: &mut Vec<Line>, a: Vec3, b: Vec3, color: [f32; 4], side: Vec3| {
            let d = side * self.mm_per_point * 0.6;
            for o in [-d, Vec3::ZERO, d] {
                lines.push(Line {
                    a: a + o,
                    b: b + o,
                    color,
                    on_top: true,
                });
            }
        };
        let pick = |a: Axis| {
            if hot == Some(Part::Axis(a)) {
                HOT
            } else {
                color(a)
            }
        };
        for a in AXES {
            let c = pick(a);
            let d = dir(a);
            // A side to thicken towards: across the axis on screen.
            let side = {
                let s = d.cross(self.right.cross(self.up));
                if s.length_squared() < 1e-6 {
                    self.right
                } else {
                    s.normalize()
                }
            };
            match self.kind {
                Kind::Move | Kind::Scale => {
                    let end = if self.kind == Kind::Move {
                        self.origin + d * self.size() * 0.82
                    } else {
                        self.tip(a)
                    };
                    thick(&mut lines, self.origin, end, c, side);
                    if self.kind == Kind::Move {
                        // An arrowhead: a cone of lines.
                        let tip = self.tip(a);
                        let (u, v) = across(a);
                        let r = 6.0 * self.mm_per_point;
                        let base = self.origin + d * self.size() * 0.78;
                        let ring: Vec<Vec3> = (0..=12)
                            .map(|i| {
                                let t = i as f32 / 12.0 * std::f32::consts::TAU;
                                base + (u * t.cos() + v * t.sin()) * r
                            })
                            .collect();
                        for w in ring.windows(2) {
                            for (p, q) in [(tip, w[0]), (w[0], w[1])] {
                                lines.push(Line {
                                    a: p,
                                    b: q,
                                    color: c,
                                    on_top: true,
                                });
                            }
                        }
                    } else {
                        // A small cube, drawn a few times over to look solid.
                        for k in 1..=4 {
                            let s = k as f32 * 1.5 * self.mm_per_point;
                            let t = self.tip(a);
                            crate::viewport::box_lines(
                                &mut lines,
                                t - Vec3::splat(s),
                                t + Vec3::splat(s),
                                c,
                                true,
                            );
                        }
                    }
                }
                Kind::Rotate => {
                    let ring = self.ring(a);
                    let normal = d;
                    for w in ring.windows(2) {
                        // Thicken outwards from the middle.
                        let out = ((w[0] - self.origin).cross(normal)).cross(normal);
                        let out = out.try_normalize().unwrap_or(Vec3::Z);
                        thick(&mut lines, w[0], w[1], c, out);
                    }
                }
            }
        }
        // The square in the middle.
        let c = if hot == Some(Part::Middle) {
            HOT
        } else {
            MIDDLE
        };
        let sq = self.square();
        for i in 0..4 {
            lines.push(Line {
                a: sq[i],
                b: sq[(i + 1) % 4],
                color: c,
                on_top: true,
            });
        }
        lines
    }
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

    fn handles(kind: Kind) -> Handles {
        Handles {
            kind,
            origin: Vec3::ZERO,
            mm_per_point: 1.0,
            right: Vec3::X,
            up: Vec3::Y,
        }
    }

    #[test]
    fn grabbing_the_right_part() {
        let h = handles(Kind::Move);
        assert_eq!(h.hit(&TopDown, Vec2::new(100.0, 100.0)), Some(Part::Middle));
        assert_eq!(
            h.hit(&TopDown, Vec2::new(160.0, 102.0)),
            Some(Part::Axis(Axis::X))
        );
        assert_eq!(
            h.hit(&TopDown, Vec2::new(98.0, 50.0)),
            Some(Part::Axis(Axis::Y))
        );
        assert_eq!(h.hit(&TopDown, Vec2::new(150.0, 50.0)), None);
        // The Z ring is a circle seen from above.
        let r = handles(Kind::Rotate);
        let edge = LENGTH * 0.85;
        assert_eq!(
            r.hit(
                &TopDown,
                Vec2::new(
                    100.0 + edge * std::f32::consts::FRAC_1_SQRT_2,
                    100.0 - edge * std::f32::consts::FRAC_1_SQRT_2
                )
            ),
            Some(Part::Axis(Axis::Z))
        );
        assert_eq!(r.hit(&TopDown, Vec2::new(130.0, 70.0)), None);
        let s = handles(Kind::Scale);
        assert_eq!(
            s.hit(&TopDown, Vec2::new(100.0 + LENGTH, 100.0)),
            Some(Part::Axis(Axis::X))
        );
    }
}
