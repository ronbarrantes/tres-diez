//! A triangle mesh: the shape of every object in the scene. Sizes are in
//! millimetres, Z is up (like slicers and 3D printers).

use std::collections::HashMap;

use glam::{Mat4, Vec3};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<Vec3>,
    /// Corners in counter-clockwise order seen from outside.
    pub triangles: Vec<[u32; 3]>,
}

/// Where a ray hit a mesh.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    /// Distance along the ray.
    pub t: f32,
    pub point: Vec3,
    pub triangle: usize,
}

impl Mesh {
    /// Builds a mesh from loose triangles (as STL stores them), joining
    /// corners that sit at exactly the same spot.
    pub fn from_triangles(triangles: impl IntoIterator<Item = [Vec3; 3]>) -> Mesh {
        let mut mesh = Mesh::default();
        let mut index: HashMap<[u32; 3], u32> = HashMap::new();
        for tri in triangles {
            let mut ids = [0u32; 3];
            for (id, p) in ids.iter_mut().zip(tri) {
                // +0.0 and -0.0 are the same spot.
                let key = [p.x + 0.0, p.y + 0.0, p.z + 0.0].map(f32::to_bits);
                *id = *index.entry(key).or_insert_with(|| {
                    mesh.positions.push(p);
                    mesh.positions.len() as u32 - 1
                });
            }
            // Drop triangles that collapsed to a line or a point.
            if ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2] {
                mesh.triangles.push(ids);
            }
        }
        mesh
    }

    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    pub fn corners(&self, triangle: usize) -> [Vec3; 3] {
        self.triangles[triangle].map(|i| self.positions[i as usize])
    }

    /// The triangle's outward direction (zero for a degenerate one).
    pub fn normal(&self, triangle: usize) -> Vec3 {
        let [a, b, c] = self.corners(triangle);
        (b - a).cross(c - a).normalize_or_zero()
    }

    /// The smallest box around the mesh: (min, max).
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let first = *self.positions.first()?;
        Some(
            self.positions
                .iter()
                .fold((first, first), |(lo, hi), &p| (lo.min(p), hi.max(p))),
        )
    }

    pub fn size(&self) -> Vec3 {
        self.bounds().map_or(Vec3::ZERO, |(lo, hi)| hi - lo)
    }

    pub fn transform(&mut self, m: Mat4) {
        for p in &mut self.positions {
            *p = m.transform_point3(*p);
        }
        // A mirror turns the mesh inside out; flip it back.
        if m.determinant() < 0.0 {
            for t in &mut self.triangles {
                t.swap(1, 2);
            }
        }
    }

    pub fn append(&mut self, other: &Mesh) {
        let offset = self.positions.len() as u32;
        self.positions.extend_from_slice(&other.positions);
        self.triangles
            .extend(other.triangles.iter().map(|t| t.map(|i| i + offset)));
    }

    /// Edges that don't have exactly two triangles on them. Zero means the
    /// mesh is watertight, which slicers need to know what's inside.
    pub fn open_edges(&self) -> usize {
        let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
        for t in &self.triangles {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *edges.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        edges.values().filter(|&&n| n != 2).count()
    }

    /// How much space it takes up, in mm³ (only right for a watertight
    /// mesh). Negative means it's inside out.
    pub fn volume(&self) -> f32 {
        let sum: f64 = (0..self.triangles.len())
            .map(|i| {
                let [a, b, c] = self.corners(i).map(|v| v.as_dvec3());
                a.dot(b.cross(c))
            })
            .sum();
        (sum / 6.0) as f32
    }

    /// The nearest triangle a ray hits, if any.
    pub fn ray_hit(&self, origin: Vec3, dir: Vec3) -> Option<Hit> {
        let mut best: Option<Hit> = None;
        for i in 0..self.triangles.len() {
            let [a, b, c] = self.corners(i);
            if let Some(t) = ray_triangle(origin, dir, a, b, c) {
                if best.is_none_or(|h| t < h.t) {
                    best = Some(Hit {
                        t,
                        point: origin + dir * t,
                        triangle: i,
                    });
                }
            }
        }
        best
    }
}

/// Möller–Trumbore: how far along the ray it crosses the triangle (either
/// side counts).
fn ray_triangle(origin: Vec3, dir: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let (e1, e2) = (b - a, c - a);
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = origin - a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t > 0.0).then_some(t)
}

/// A 1 × 1 × 1 cube from the origin, for tests.
#[cfg(test)]
pub fn unit_cube() -> Mesh {
    let p = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
    let v = [
        p(0., 0., 0.),
        p(1., 0., 0.),
        p(1., 1., 0.),
        p(0., 1., 0.),
        p(0., 0., 1.),
        p(1., 0., 1.),
        p(1., 1., 1.),
        p(0., 1., 1.),
    ];
    let quads = [
        [0, 3, 2, 1], // bottom
        [4, 5, 6, 7], // top
        [0, 1, 5, 4], // front
        [2, 3, 7, 6], // back
        [1, 2, 6, 5], // right
        [3, 0, 4, 7], // left
    ];
    Mesh::from_triangles(
        quads
            .iter()
            .flat_map(|q| [[v[q[0]], v[q[1]], v[q[2]]], [v[q[0]], v[q[2]], v[q[3]]]]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_is_watertight_and_welded() {
        let cube = unit_cube();
        assert_eq!(cube.positions.len(), 8);
        assert_eq!(cube.triangles.len(), 12);
        assert_eq!(cube.open_edges(), 0);
        assert_eq!(cube.size(), Vec3::ONE);
        assert!((cube.volume() - 1.0).abs() < 1e-6);
        // Normals point out.
        let bottom = cube.normal(0);
        assert!(bottom.z < -0.9, "{bottom}");
    }

    #[test]
    fn open_box_has_open_edges() {
        let mut cube = unit_cube();
        cube.triangles.truncate(10);
        assert_eq!(cube.open_edges(), 4);
    }

    #[test]
    fn mirror_keeps_normals_outward() {
        let mut cube = unit_cube();
        cube.transform(Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0)));
        assert!(cube.normal(0).z < -0.9);
        assert!((cube.volume() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn ray_hits_nearest_face() {
        let cube = unit_cube();
        let hit = cube.ray_hit(Vec3::new(0.5, 0.5, 5.0), Vec3::NEG_Z).unwrap();
        assert!((hit.point.z - 1.0).abs() < 1e-6);
        assert!(cube
            .ray_hit(Vec3::new(5.0, 5.0, 5.0), Vec3::NEG_Z)
            .is_none());
    }
}
