//! The editable model: corners and faces with any number of sides, like
//! Maya or Blender. Boxes are made of squares, not triangles, so edit tools
//! (extrude, cut, bevel) work the way you'd expect. It's turned into
//! triangles for drawing and exporting.

use glam::{Mat4, Vec3};

use crate::mesh::Mesh;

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

    /// Triangles for drawing and exporting. Faces are cut into a fan from
    /// their first corner, which is right for flat, convex faces (all the
    /// starting shapes make).
    pub fn triangulate(&self) -> Mesh {
        let mut triangles = Vec::with_capacity(self.faces.len() * 2);
        for f in &self.faces {
            for k in 1..f.len().saturating_sub(1) {
                triangles.push([f[0], f[k], f[k + 1]]);
            }
        }
        Mesh {
            positions: self.positions.clone(),
            triangles,
        }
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
}
