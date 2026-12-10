//! The orbit camera: it circles a target point, with Z up.

use glam::{Mat4, Vec2, Vec3, Vec4};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// The point the camera looks at and orbits around.
    pub target: Vec3,
    /// Turn around Z, in radians. 0 looks along +Y (from the front).
    pub yaw: f32,
    /// Tilt, in radians: positive looks down from above.
    pub pitch: f32,
    /// How far the camera is from the target, in mm.
    pub distance: f32,
    /// Flat (orthographic) instead of perspective: sizes don't shrink with
    /// distance, handy for lining things up in front, side and top views.
    pub ortho: bool,
}

const FOV_Y: f32 = 35.0 * std::f32::consts::PI / 180.0;
const MAX_PITCH: f32 = 89.9 * std::f32::consts::PI / 180.0;

/// The fixed views, like on a drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Front,
    Back,
    Right,
    Left,
    Top,
    Bottom,
    Home,
}

impl View {
    pub fn label(self) -> &'static str {
        match self {
            View::Front => "Front",
            View::Back => "Back",
            View::Right => "Right",
            View::Left => "Left",
            View::Top => "Top",
            View::Bottom => "Bottom",
            View::Home => "Home",
        }
    }

    pub fn parse(word: &str) -> Option<View> {
        Some(match word {
            "front" => View::Front,
            "back" => View::Back,
            "right" => View::Right,
            "left" => View::Left,
            "top" => View::Top,
            "bottom" => View::Bottom,
            "home" | "iso" => View::Home,
            _ => return None,
        })
    }
}

impl Default for Camera {
    fn default() -> Self {
        let mut c = Camera {
            target: Vec3::new(0.0, 0.0, 15.0),
            yaw: 0.0,
            pitch: 0.0,
            distance: 260.0,
            ortho: false,
        };
        c.set_view(View::Home);
        c
    }
}

impl Camera {
    /// From the target towards the camera.
    pub fn back(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(sy * cp, -cy * cp, sp)
    }

    pub fn eye(&self) -> Vec3 {
        self.target + self.back() * self.distance
    }

    pub fn right(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        Vec3::new(cy, sy, 0.0)
    }

    pub fn up(&self) -> Vec3 {
        self.back().cross(self.right())
    }

    pub fn view_matrix(&self) -> Mat4 {
        look_at(self.eye(), self.target, self.up())
    }

    /// The half-height of what's in view at the target, in mm.
    fn half_height(&self) -> f32 {
        self.distance * (FOV_Y / 2.0).tan()
    }

    pub fn projection(&self, aspect: f32) -> Mat4 {
        let near = self.distance * 0.01;
        let far = self.distance * 100.0;
        if self.ortho {
            let h = self.half_height();
            let w = h * aspect;
            orthographic(w, h, -far, far)
        } else {
            perspective(FOV_Y, aspect, near, far)
        }
    }

    /// A ray from the camera through a point on screen, given as -1..1 on
    /// both axes (y up). Returns (origin, direction).
    pub fn ray(&self, ndc: Vec2, aspect: f32) -> (Vec3, Vec3) {
        let h = self.half_height();
        let (right, up) = (self.right(), self.up());
        let offset = right * (ndc.x * h * aspect) + up * (ndc.y * h);
        if self.ortho {
            // Start well behind, so things behind the target can be hit.
            let origin = self.target + offset + self.back() * self.distance * 50.0;
            (origin, -self.back())
        } else {
            let eye = self.eye();
            ((eye), (self.target + offset - eye).normalize())
        }
    }

    /// Turns the camera around the target.
    pub fn orbit(&mut self, yaw: f32, pitch: f32) {
        self.yaw = (self.yaw + yaw).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + pitch).clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// Slides the view; `delta` is in screen points, `height` the view's
    /// height in points, so things follow the fingers.
    pub fn pan(&mut self, delta: Vec2, height: f32) {
        let per_point = 2.0 * self.half_height() / height.max(1.0);
        self.target += (-self.right() * delta.x + self.up() * delta.y) * per_point;
    }

    /// Zooms in (factor > 1) or out (factor < 1).
    pub fn zoom(&mut self, factor: f32) {
        self.distance = (self.distance / factor).clamp(0.5, 50_000.0);
    }

    pub fn set_view(&mut self, view: View) {
        use std::f32::consts::{FRAC_PI_2, PI};
        let (yaw, pitch) = match view {
            View::Front => (0.0, 0.0),
            View::Back => (PI, 0.0),
            View::Right => (FRAC_PI_2, 0.0),
            View::Left => (-FRAC_PI_2, 0.0),
            View::Top => (0.0, MAX_PITCH),
            View::Bottom => (0.0, -MAX_PITCH),
            View::Home => (PI / 6.0, 0.5),
        };
        self.yaw = yaw;
        self.pitch = pitch;
    }

    /// Moves so a box fits in view, keeping the direction.
    pub fn frame(&mut self, lo: Vec3, hi: Vec3) {
        self.target = (lo + hi) / 2.0;
        let radius = ((hi - lo).length() / 2.0).max(1.0);
        self.distance = radius / (FOV_Y / 2.0).sin() * 1.1;
    }
}

/// The usual OpenGL matrices (right-handed, depth -1..1).
fn look_at(eye: Vec3, centre: Vec3, up: Vec3) -> Mat4 {
    let f = (centre - eye).normalize();
    let s = f.cross(up).normalize();
    let u = s.cross(f);
    Mat4::from_cols(
        Vec4::new(s.x, u.x, -f.x, 0.0),
        Vec4::new(s.y, u.y, -f.y, 0.0),
        Vec4::new(s.z, u.z, -f.z, 0.0),
        Vec4::new(-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0),
    )
}

fn perspective(fov_y: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
    let f = 1.0 / (fov_y / 2.0).tan();
    Mat4::from_cols(
        Vec4::new(f / aspect, 0.0, 0.0, 0.0),
        Vec4::new(0.0, f, 0.0, 0.0),
        Vec4::new(0.0, 0.0, (far + near) / (near - far), -1.0),
        Vec4::new(0.0, 0.0, 2.0 * far * near / (near - far), 0.0),
    )
}

/// Half-width and half-height, centred.
fn orthographic(w: f32, h: f32, near: f32, far: f32) -> Mat4 {
    Mat4::from_cols(
        Vec4::new(1.0 / w, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 1.0 / h, 0.0, 0.0),
        Vec4::new(0.0, 0.0, -2.0 / (far - near), 0.0),
        Vec4::new(0.0, 0.0, -(far + near) / (far - near), 1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn front_view_looks_along_y() {
        let mut c = Camera::default();
        c.set_view(View::Front);
        assert!(c.back().abs_diff_eq(Vec3::NEG_Y, 1e-6));
        assert!(c.right().abs_diff_eq(Vec3::X, 1e-6));
        assert!(c.up().abs_diff_eq(Vec3::Z, 1e-6));
    }

    #[test]
    fn centre_ray_hits_target() {
        for ortho in [false, true] {
            let c = Camera {
                ortho,
                ..Camera::default()
            };
            let (o, d) = c.ray(Vec2::ZERO, 1.5);
            let to_target = c.target - o;
            assert!(to_target.normalize().abs_diff_eq(d, 1e-4), "ortho {ortho}");
        }
    }

    #[test]
    fn ray_matches_projection() {
        let c = Camera::default();
        let aspect = 1.6;
        let p = Vec3::new(20.0, -10.0, 30.0);
        let clip = c.projection(aspect) * c.view_matrix() * p.extend(1.0);
        let ndc = Vec2::new(clip.x, clip.y) / clip.w;
        let (o, d) = c.ray(ndc, aspect);
        let closest = o + d * (p - o).dot(d);
        assert!(closest.distance(p) < 1e-2, "{closest} vs {p}");
    }
}
