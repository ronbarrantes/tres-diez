//! What's in the scene: the objects, which one is selected, and undo.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use glam::{Mat4, Vec3};

use crate::formats::Part;
use crate::mesh::Mesh;
use crate::poly::PolyMesh;

/// Every mesh gets its own number, so the 3D view knows when one changed.
pub fn next_mesh_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone)]
pub struct Object {
    pub name: String,
    /// The editable shape: faces with any number of sides.
    pub poly: Arc<PolyMesh>,
    /// The same shape in triangles, for drawing, picking and exporting.
    pub mesh: Arc<Mesh>,
    /// Which face each triangle of `mesh` belongs to.
    pub face_of: Arc<Vec<u32>>,
    pub mesh_id: u64,
    /// A reference shows see-through, is never exported, and is there to
    /// build around (e.g. a drone to make a case for).
    pub reference: bool,
    pub visible: bool,
    /// Edges without exactly two faces; 0 means watertight.
    pub open_edges: usize,
}

impl Object {
    pub fn new(name: String, poly: PolyMesh) -> Object {
        let (mesh, face_of) = poly.triangulate_mapped();
        Object {
            name,
            open_edges: mesh.open_edges(),
            poly: Arc::new(poly),
            mesh: Arc::new(mesh),
            face_of: Arc::new(face_of),
            mesh_id: next_mesh_id(),
            reference: false,
            visible: true,
        }
    }

    pub fn set_poly(&mut self, poly: PolyMesh) {
        let (mesh, face_of) = poly.triangulate_mapped();
        self.open_edges = mesh.open_edges();
        self.poly = Arc::new(poly);
        self.mesh = Arc::new(mesh);
        self.face_of = Arc::new(face_of);
        self.mesh_id = next_mesh_id();
    }

    pub fn transform(&mut self, m: Mat4) {
        let mut poly = (*self.poly).clone();
        poly.transform(m);
        // Moving and turning don't change which edges are open.
        let open = self.open_edges;
        self.set_poly(poly);
        self.open_edges = open;
    }
}

#[derive(Default)]
pub struct Scene {
    pub objects: Vec<Object>,
    pub selected: Option<usize>,
    undo: Vec<(Vec<Object>, Option<usize>)>,
    redo: Vec<(Vec<Object>, Option<usize>)>,
}

const UNDO_STEPS: usize = 100;

impl Scene {
    /// Call before every change, so it can be undone.
    pub fn checkpoint(&mut self) {
        self.undo.push((self.objects.clone(), self.selected));
        if self.undo.len() > UNDO_STEPS {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn undo(&mut self) -> bool {
        let Some(state) = self.undo.pop() else {
            return false;
        };
        let now = self.restore(state);
        self.redo.push(now);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(state) = self.redo.pop() else {
            return false;
        };
        let now = self.restore(state);
        self.undo.push(now);
        true
    }

    /// Drops the last change without a redo (a cancelled extrude).
    pub fn undo_discard(&mut self) {
        if let Some(state) = self.undo.pop() {
            self.restore(state);
        }
    }

    fn restore(
        &mut self,
        (objects, selected): (Vec<Object>, Option<usize>),
    ) -> (Vec<Object>, Option<usize>) {
        (
            std::mem::replace(&mut self.objects, objects),
            std::mem::replace(&mut self.selected, selected),
        )
    }

    /// Adds imported parts and selects the last one.
    pub fn add_parts(&mut self, parts: Vec<Part>) {
        self.checkpoint();
        for p in parts {
            let name = self.unique_name(&p.name);
            self.objects
                .push(Object::new(name, PolyMesh::from_mesh(&p.mesh)));
        }
        self.selected = self.objects.len().checked_sub(1);
    }

    /// Adds one new object (e.g. a starting shape) and selects it.
    pub fn add(&mut self, name: &str, poly: PolyMesh) {
        self.checkpoint();
        let name = self.unique_name(name);
        self.objects.push(Object::new(name, poly));
        self.selected = Some(self.objects.len() - 1);
    }

    fn unique_name(&self, name: &str) -> String {
        let base = if name.trim().is_empty() {
            "Object"
        } else {
            name.trim()
        };
        let taken = |n: &str| self.objects.iter().any(|o| o.name == n);
        if !taken(base) {
            return base.to_string();
        }
        (2..)
            .map(|i| format!("{base} {i}"))
            .find(|n| !taken(n))
            .unwrap()
    }

    pub fn selected(&self) -> Option<&Object> {
        self.objects.get(self.selected?)
    }

    pub fn selected_mut(&mut self) -> Option<&mut Object> {
        self.objects.get_mut(self.selected?)
    }

    pub fn delete_selected(&mut self) -> Option<String> {
        let i = self.selected?;
        self.checkpoint();
        let gone = self.objects.remove(i);
        self.selected = if self.objects.is_empty() {
            None
        } else {
            Some(i.min(self.objects.len() - 1))
        };
        Some(gone.name)
    }

    /// Steps the selection through the objects (Tab / Shift+Tab).
    pub fn cycle(&mut self, forward: bool) {
        let n = self.objects.len();
        if n == 0 {
            return;
        }
        self.selected = Some(match (self.selected, forward) {
            (None, true) => 0,
            (None, false) => n - 1,
            (Some(i), true) => (i + 1) % n,
            (Some(i), false) => (i + n - 1) % n,
        });
    }

    /// The box around every visible object.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        self.objects
            .iter()
            .filter(|o| o.visible)
            .filter_map(|o| o.mesh.bounds())
            .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
    }

    /// What gets exported: visible objects that aren't references.
    pub fn exportable(&self) -> Vec<Part> {
        self.objects
            .iter()
            .filter(|o| o.visible && !o.reference)
            .map(|o| Part {
                name: o.name.clone(),
                mesh: (*o.mesh).clone(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::unit_cube;

    fn part(name: &str) -> Part {
        Part {
            name: name.into(),
            mesh: unit_cube(),
        }
    }

    #[test]
    fn names_stay_unique() {
        let mut s = Scene::default();
        s.add_parts(vec![part("a"), part("a"), part("")]);
        let names: Vec<&str> = s.objects.iter().map(|o| o.name.as_str()).collect();
        assert_eq!(names, ["a", "a 2", "Object"]);
    }

    #[test]
    fn undo_and_redo() {
        let mut s = Scene::default();
        s.add_parts(vec![part("a")]);
        s.add_parts(vec![part("b")]);
        s.delete_selected();
        assert_eq!(s.objects.len(), 1);
        assert!(s.undo());
        assert_eq!(s.objects.len(), 2);
        assert!(s.redo());
        assert_eq!(s.objects.len(), 1);
        assert!(s.undo() && s.undo() && s.undo());
        assert!(s.objects.is_empty());
        assert!(!s.undo());
    }

    #[test]
    fn references_are_not_exported() {
        let mut s = Scene::default();
        s.add_parts(vec![part("drone"), part("case")]);
        s.objects[0].reference = true;
        let out = s.exportable();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].name, "case");
    }
}
