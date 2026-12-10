//! What's in the scene: the objects, which one is selected, and undo.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use glam::{Mat4, Vec3};

use crate::edit::{self, Mirror};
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
    /// Symmetry: `poly` is one half, and `mesh` is it plus its reflection.
    pub symmetry: Option<Mirror>,
}

impl Object {
    pub fn new(name: String, poly: PolyMesh) -> Object {
        let mut o = Object {
            name,
            open_edges: 0,
            poly: Arc::new(PolyMesh::default()),
            mesh: Arc::new(Mesh::default()),
            face_of: Arc::new(Vec::new()),
            mesh_id: 0,
            reference: false,
            visible: true,
            symmetry: None,
        };
        o.set_poly(poly);
        o
    }

    pub fn set_poly(&mut self, poly: PolyMesh) {
        let (mesh, face_of) = full_mesh(&poly, self.symmetry.as_ref());
        self.open_edges = mesh.open_edges();
        self.poly = Arc::new(poly);
        self.mesh = Arc::new(mesh);
        self.face_of = Arc::new(face_of);
        self.mesh_id = next_mesh_id();
    }

    /// Turns symmetry on (cutting away the far side) or, with `None`, off
    /// (making the mirrored side real).
    pub fn set_symmetry(&mut self, mirror: Option<Mirror>) {
        let poly = match (self.symmetry, mirror) {
            (Some(old), None) => edit::mirrored(&self.poly, &old).0,
            (_, Some(m)) => {
                let base = match self.symmetry {
                    Some(old) => edit::mirrored(&self.poly, &old).0,
                    None => (*self.poly).clone(),
                };
                edit::bisect(&base, &m)
            }
            (None, None) => return,
        };
        self.symmetry = mirror;
        self.set_poly(poly);
    }

    pub fn transform(&mut self, m: Mat4) {
        self.symmetry = self.symmetry.map(|s| s.transform(m));
        let mut poly = (*self.poly).clone();
        poly.transform(m);
        // Moving and turning don't change which edges are open.
        let open = self.open_edges;
        self.set_poly(poly);
        self.open_edges = open;
    }
}

/// The triangles to draw and export: the shape, and its mirror image
/// with symmetry on. Also which face of `poly` each triangle shows.
pub fn full_mesh(poly: &PolyMesh, symmetry: Option<&Mirror>) -> (Mesh, Vec<u32>) {
    match symmetry {
        None => poly.triangulate_mapped(),
        Some(m) => {
            let (whole, from) = edit::mirrored(poly, m);
            let (mesh, face_of) = whole.triangulate_mapped();
            let face_of = face_of.into_iter().map(|f| from[f as usize]).collect();
            (mesh, face_of)
        }
    }
}

/// "Box 2" copies as "Box 3", not "Box 2 2".
fn copy_base(name: &str) -> &str {
    match name.rsplit_once(' ') {
        Some((base, n)) if !base.is_empty() && n.parse::<u32>().is_ok() => base,
        _ => name,
    }
}

#[derive(Default)]
pub struct Scene {
    pub objects: Vec<Object>,
    pub selected: Option<usize>,
    undo: Vec<(Vec<Object>, Option<usize>)>,
    redo: Vec<(Vec<Object>, Option<usize>)>,
    /// Goes up with every change, so saving knows what's new.
    pub version: u64,
}

const UNDO_STEPS: usize = 100;

impl Scene {
    /// Call before every change, so it can be undone.
    pub fn checkpoint(&mut self) {
        self.version += 1;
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
        self.version += 1;
        (
            std::mem::replace(&mut self.objects, objects),
            std::mem::replace(&mut self.selected, selected),
        )
    }

    /// Swaps in a whole scene (opening a saved one), with undo.
    pub fn replace(&mut self, objects: Vec<Object>) {
        self.checkpoint();
        self.objects = objects;
        self.selected = None;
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

    /// Copies the selected object and selects the copy.
    pub fn duplicate_selected(&mut self) -> Option<String> {
        let o = self.selected()?.clone();
        self.checkpoint();
        let mut copy = o;
        copy.name = self.unique_name(copy_base(&copy.name));
        copy.mesh_id = next_mesh_id();
        let name = copy.name.clone();
        self.objects.push(copy);
        self.selected = Some(self.objects.len() - 1);
        Some(name)
    }

    /// Adds copies of the selected object, each changed by its matrix,
    /// as one undo step.
    pub fn add_copies(&mut self, changes: &[Mat4]) {
        let Some(o) = self.selected().cloned() else {
            return;
        };
        self.checkpoint();
        for &m in changes {
            let mut copy = o.clone();
            copy.name = self.unique_name(copy_base(&o.name));
            copy.transform(m);
            self.objects.push(copy);
        }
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

    /// Gives object `keep` a new shape made with object `gone` (a join or
    /// a cut), and removes `gone`, as one undo step.
    pub fn combine(&mut self, keep: usize, gone: usize, poly: PolyMesh) {
        if keep == gone || keep >= self.objects.len() || gone >= self.objects.len() {
            return;
        }
        self.checkpoint();
        let o = &mut self.objects[keep];
        o.symmetry = None;
        o.set_poly(poly);
        self.objects.remove(gone);
        self.selected = Some(if gone < keep { keep - 1 } else { keep });
    }

    /// Replaces the selected object with two parts (cut in two), as one
    /// undo step. Selects the first.
    pub fn split_selected(&mut self, parts: [(String, PolyMesh); 2]) {
        let Some(i) = self.selected.filter(|&i| i < self.objects.len()) else {
            return;
        };
        self.checkpoint();
        let old = self.objects.remove(i);
        for (k, (name, poly)) in parts.into_iter().enumerate() {
            let mut o = Object::new(self.unique_name(&name), poly);
            o.reference = old.reference;
            self.objects.insert(i + k, o);
        }
        self.selected = Some(i);
    }

    /// An object by number (from 1) or name (whole, or part of it).
    pub fn find(&self, name: &str) -> Option<usize> {
        let lower = name.trim().to_lowercase();
        name.trim()
            .parse::<usize>()
            .ok()
            .and_then(|n| n.checked_sub(1))
            .filter(|&i| i < self.objects.len())
            .or_else(|| {
                self.objects
                    .iter()
                    .position(|o| o.name.to_lowercase() == lower)
            })
            .or_else(|| {
                self.objects
                    .iter()
                    .position(|o| o.name.to_lowercase().contains(&lower))
            })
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

    #[test]
    fn duplicates_and_copies() {
        let mut s = Scene::default();
        s.add("Box", crate::shapes::cuboid(Vec3::ONE));
        assert_eq!(s.duplicate_selected().as_deref(), Some("Box 2"));
        assert_ne!(s.objects[0].mesh_id, s.objects[1].mesh_id);
        s.add_copies(&[Mat4::from_translation(Vec3::X * 3.0); 2]);
        assert_eq!(s.objects.len(), 4);
        assert_eq!(s.objects[3].name, "Box 4");
        assert!(s.undo());
        assert_eq!(s.objects.len(), 2);
    }

    #[test]
    fn symmetry_keeps_the_shape_and_moves_with_it() {
        let mut o = Object::new("Box".into(), crate::shapes::cuboid(Vec3::splat(10.0)));
        o.set_symmetry(Some(Mirror {
            point: Vec3::ZERO,
            normal: Vec3::X,
        }));
        assert_eq!(o.open_edges, 0);
        assert!((o.mesh.volume() - 1000.0).abs() < 1e-2);
        assert!(o.poly.positions.iter().all(|p| p.x >= -1e-4));
        // Faces on the far side pick as the face they mirror.
        assert_eq!(o.face_of.len(), o.mesh.triangles.len());
        assert!(o.face_of.iter().all(|&f| (f as usize) < o.poly.faces.len()));
        o.transform(Mat4::from_translation(Vec3::X * 20.0));
        let (lo, hi) = o.mesh.bounds().unwrap();
        assert!((lo.x - 15.0).abs() < 1e-4 && (hi.x - 25.0).abs() < 1e-4);
        o.set_symmetry(None);
        assert!(o.symmetry.is_none());
        assert_eq!(o.open_edges, 0);
        assert!((o.mesh.volume() - 1000.0).abs() < 1e-2);
    }
}
