//! The editable model: corners and faces with any number of sides, like
//! Maya or Blender. Boxes are made of squares, not triangles, so edit tools
//! (extrude, cut, bevel) work the way you'd expect. It's turned into
//! triangles for drawing and exporting.

use std::collections::BTreeSet;

use glam::{Mat4, Vec2, Vec3};

use crate::mesh::Mesh;

/// An edge, by its two corners, smaller number first.
pub type Edge = (u32, u32);

pub fn edge(a: u32, b: u32) -> Edge {
    (a.min(b), a.max(b))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PolyMesh {
    pub positions: Vec<Vec3>,
    /// Each face lists its corners counter-clockwise, seen from outside.
    pub faces: Vec<Vec<u32>>,
}

impl PolyMesh {
    /// From triangles (as files store them): each triangle is a face.
    pub fn from_mesh(mesh: &Mesh) -> PolyMesh {
        PolyMesh {
            positions: mesh.positions.clone(),
            faces: mesh.triangles.iter().map(|t| t.to_vec()).collect(),
        }
    }

    /// Triangles for drawing and exporting.
    pub fn triangulate(&self) -> Mesh {
        self.triangulate_mapped().0
    }

    /// Triangles, and which face each one came from (for picking faces).
    pub fn triangulate_mapped(&self) -> (Mesh, Vec<u32>) {
        let mut triangles = Vec::with_capacity(self.faces.len() * 2);
        let mut from = Vec::with_capacity(self.faces.len() * 2);
        for (i, f) in self.faces.iter().enumerate() {
            let before = triangles.len();
            self.triangulate_face(f, &mut triangles);
            from.extend(std::iter::repeat_n(i as u32, triangles.len() - before));
        }
        let mesh = Mesh {
            positions: self.positions.clone(),
            triangles,
        };
        (mesh, from)
    }

    /// Flat, convex faces are cut into a fan; others (after cuts and
    /// fills) are cut ear by ear, so dents come out right.
    fn triangulate_face(&self, f: &[u32], out: &mut Vec<[u32; 3]>) {
        if f.len() < 3 {
            return;
        }
        let fan = |out: &mut Vec<[u32; 3]>| {
            for k in 1..f.len() - 1 {
                out.push([f[0], f[k], f[k + 1]]);
            }
        };
        let n = self.normal_of(f);
        if f.len() == 3 || n.length_squared() < 1e-20 {
            return fan(out);
        }
        // Flatten onto the face's plane; counter-clockwise stays so.
        let n = n.normalize();
        let u = n.any_orthonormal_vector();
        let v = n.cross(u);
        let pts: Vec<Vec2> = f
            .iter()
            .map(|&i| {
                let p = self.positions[i as usize];
                Vec2::new(p.dot(u), p.dot(v))
            })
            .collect();
        let m = pts.len();
        let emit = |tris: Vec<[usize; 3]>, out: &mut Vec<[u32; 3]>| {
            out.extend(tris.iter().map(|t| t.map(|i| f[i])));
        };
        let turn = |a: usize, b: usize, c: usize| (pts[b] - pts[a]).perp_dot(pts[c] - pts[b]);
        // A real corner, not a point along a straight edge (cutting an
        // ear there would lay a triangle along the edge).
        let corner_at = |a: usize, b: usize, c: usize| {
            turn(a, b, c) > 1e-6 * (pts[b] - pts[a]).length() * (pts[c] - pts[b]).length()
        };
        let mut tris: Vec<[usize; 3]> = Vec::with_capacity(m - 2);
        if (0..m).all(|k| corner_at((k + m - 1) % m, k, (k + 1) % m)) {
            tris.extend((1..m - 1).map(|k| [0, k, k + 1]));
            return emit(unsliver(&pts, tris), out);
        }
        let mut left: Vec<usize> = (0..m).collect();
        while left.len() > 3 {
            let m = left.len();
            let corner = |k: usize| (left[(k + m - 1) % m], left[k], left[(k + 1) % m]);
            let is_ear = |k: usize| {
                let (a, b, c) = corner(k);
                corner_at(a, b, c)
                    && !left.iter().any(|&j| {
                        j != a && j != b && j != c && inside(pts[j], pts[a], pts[b], pts[c])
                    })
            };
            // The best-shaped ear (not a sliver along a nearly straight
            // run, which the face next door might cut too). No clean ear
            // means a twisted face: take the sharpest corner.
            let shape = |k: usize| {
                let (a, b, c) = corner(k);
                let sides = (pts[b] - pts[a]).length_squared()
                    + (pts[c] - pts[b]).length_squared()
                    + (pts[a] - pts[c]).length_squared();
                turn(a, b, c) / sides.max(1e-30)
            };
            let best = (0..m)
                .filter(|&k| is_ear(k))
                .max_by(|&x, &y| shape(x).total_cmp(&shape(y)));
            let k = best.unwrap_or_else(|| {
                (0..m)
                    .max_by(|&x, &y| {
                        let (a, b, c) = corner(x);
                        let (d, e, g) = corner(y);
                        turn(a, b, c).total_cmp(&turn(d, e, g))
                    })
                    .unwrap_or(0)
            });
            let (a, b, c) = corner(k);
            tris.push([a, b, c]);
            left.remove(k);
        }
        tris.push([left[0], left[1], left[2]]);
        emit(unsliver(&pts, tris), out);
    }

    /// A face's normal, as long as twice its area (Newell's method, so it
    /// works for faces that aren't quite flat).
    pub fn normal_of(&self, f: &[u32]) -> Vec3 {
        let mut n = Vec3::ZERO;
        for k in 0..f.len() {
            let a = self.positions[f[k] as usize];
            let b = self.positions[f[(k + 1) % f.len()] as usize];
            n += Vec3::new(
                (a.y - b.y) * (a.z + b.z),
                (a.z - b.z) * (a.x + b.x),
                (a.x - b.x) * (a.y + b.y),
            );
        }
        n
    }

    pub fn normal(&self, face: usize) -> Vec3 {
        self.normal_of(&self.faces[face]).normalize_or_zero()
    }

    /// The middle of a face (the average of its corners).
    pub fn centre(&self, face: usize) -> Vec3 {
        let f = &self.faces[face];
        f.iter().map(|&i| self.positions[i as usize]).sum::<Vec3>() / f.len().max(1) as f32
    }

    /// A face's edges, in order: (corner, next corner).
    pub fn face_edges(f: &[u32]) -> impl Iterator<Item = (u32, u32)> + '_ {
        (0..f.len()).map(move |k| (f[k], f[(k + 1) % f.len()]))
    }

    /// Every edge, once.
    pub fn edges(&self) -> BTreeSet<Edge> {
        self.faces
            .iter()
            .flat_map(|f| PolyMesh::face_edges(f).map(|(a, b)| edge(a, b)))
            .collect()
    }

    /// Tidies faces after corners were merged: no corner twice in a row,
    /// no faces left with fewer than three corners.
    pub fn clean_faces(&mut self) {
        for f in &mut self.faces {
            f.dedup();
            while f.len() > 1 && f.first() == f.last() {
                f.pop();
            }
        }
        self.faces.retain(|f| f.len() >= 3);
    }

    /// Drops corners no face uses. Returns where each old corner went
    /// (`u32::MAX` for gone).
    pub fn compact(&mut self) -> Vec<u32> {
        let mut used = vec![false; self.positions.len()];
        for &i in self.faces.iter().flatten() {
            used[i as usize] = true;
        }
        let mut map = vec![u32::MAX; self.positions.len()];
        let mut kept = Vec::with_capacity(self.positions.len());
        for (i, p) in self.positions.iter().enumerate() {
            if used[i] {
                map[i] = kept.len() as u32;
                kept.push(*p);
            }
        }
        self.positions = kept;
        for i in self.faces.iter_mut().flatten() {
            *i = map[*i as usize];
        }
        map
    }

    pub fn transform(&mut self, m: Mat4) {
        for p in &mut self.positions {
            *p = m.transform_point3(*p);
        }
        // A mirror turns it inside out; flip it back.
        if m.determinant() < 0.0 {
            for f in &mut self.faces {
                f.reverse();
            }
        }
    }
}

/// Thin triangles along a face's edge, at a corner that's nearly
/// straight, leave a diagonal right along that edge, which the face
/// next door may lay too (and then the edge has four triangles). Flips
/// each such diagonal over to the corner instead.
fn unsliver(pts: &[Vec2], mut tris: Vec<[usize; 3]>) -> Vec<[usize; 3]> {
    let m = pts.len();
    let turn = |a: usize, b: usize, c: usize| (pts[b] - pts[a]).perp_dot(pts[c] - pts[b]);
    let thin = |a: usize, b: usize, c: usize| {
        turn(a, b, c).abs() < 0.25 * (pts[b] - pts[a]).length() * (pts[c] - pts[b]).length()
    };
    for _ in 0..m {
        let mut flipped = false;
        for t in 0..tris.len() {
            // Rotate so the corner on the face's edge is in the middle.
            let Some(r) = (0..3).find(|&r| {
                let (a, b, c) = (tris[t][r], tris[t][(r + 1) % 3], tris[t][(r + 2) % 3]);
                b == (a + 1) % m && c == (b + 1) % m && thin(a, b, c)
            }) else {
                continue;
            };
            let (a, b, c) = (tris[t][r], tris[t][(r + 1) % 3], tris[t][(r + 2) % 3]);
            // The triangle on the other side of c to a.
            let Some(u) = (0..tris.len())
                .find(|&u| u != t && (0..3).any(|q| tris[u][q] == a && tris[u][(q + 1) % 3] == c))
            else {
                continue;
            };
            let x = tris[u].iter().copied().find(|&v| v != a && v != c).unwrap();
            if turn(a, b, x) > 0.0 && turn(b, c, x) > 0.0 {
                tris[t] = [a, b, x];
                tris[u] = [b, c, x];
                flipped = true;
            }
        }
        if !flipped {
            break;
        }
    }
    tris
}

/// Inside or on the edge of a counter-clockwise triangle (but not on one
/// of its corners).
fn inside(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    p != a
        && p != b
        && p != c
        && (b - a).perp_dot(p - a) >= 0.0
        && (c - b).perp_dot(p - b) >= 0.0
        && (a - c).perp_dot(p - c) >= 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quads_become_two_triangles_each() {
        let p = crate::shapes::cuboid(Vec3::new(2.0, 3.0, 4.0));
        assert_eq!(p.faces.len(), 6);
        let m = p.triangulate();
        assert_eq!(m.triangles.len(), 12);
        assert_eq!(m.open_edges(), 0);
        assert!((m.volume() - 24.0).abs() < 1e-4);
    }

    #[test]
    fn mirroring_keeps_it_right_side_out() {
        let mut p = crate::shapes::cuboid(Vec3::ONE);
        p.transform(Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0)));
        assert!(p.triangulate().volume() > 0.0);
    }

    #[test]
    fn dented_faces_are_cut_right() {
        // An L shape, flat on the floor: 3 square units.
        let pts = [(0, 0), (2, 0), (2, 1), (1, 1), (1, 2), (0, 2)];
        let p = PolyMesh {
            positions: pts
                .iter()
                .map(|&(x, y)| Vec3::new(x as f32, y as f32, 0.0))
                .collect(),
            faces: vec![(0..6).collect()],
        };
        let (m, from) = p.triangulate_mapped();
        assert_eq!(m.triangles.len(), 4);
        assert_eq!(from, [0, 0, 0, 0]);
        let area: f32 = (0..4)
            .map(|i| {
                let [a, b, c] = m.corners(i);
                (b - a).cross(c - a).z / 2.0
            })
            .sum();
        assert!((area - 3.0).abs() < 1e-5, "{area}");
        assert!((0..4).all(|i| {
            let [a, b, c] = m.corners(i);
            (b - a).cross(c - a).z > 0.0
        }));
    }

    #[test]
    fn compacting_drops_unused_corners() {
        let mut p = crate::shapes::cuboid(Vec3::ONE);
        p.positions.insert(0, Vec3::splat(9.0));
        for i in p.faces.iter_mut().flatten() {
            *i += 1;
        }
        let map = p.compact();
        assert_eq!(map[0], u32::MAX);
        assert_eq!(p.positions.len(), 8);
        assert_eq!(p.triangulate().open_edges(), 0);
    }
}
