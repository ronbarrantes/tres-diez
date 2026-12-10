//! Booleans: join two solids, cut one out of another, or keep where they
//! overlap; and cutting a solid in two along a plane, with both halves
//! closed. Done with BSP trees (like csg.js) in double precision, then
//! tidied back into a watertight model with flat faces merged.

use std::collections::{BTreeSet, HashMap};

use glam::{DVec3, Vec3};

use crate::mesh::Mesh;
use crate::poly::PolyMesh;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// Both, as one.
    Join,
    /// The first, with the second taken out of it.
    Cut,
    /// Only where they overlap.
    Overlap,
}

/// Points this close to a plane count as on it (mm).
const EPS: f64 = 1e-5;
/// Corners closer than this become one (mm).
const WELD: f32 = 1e-3;
/// A corner this close to an edge sits on it (mm, squared).
const ON_EDGE: f32 = 1e-6;

#[derive(Clone, Copy, Debug)]
struct Plane {
    normal: DVec3,
    w: f64,
}

impl Plane {
    fn through(a: DVec3, b: DVec3, c: DVec3) -> Option<Plane> {
        let n = (b - a).cross(c - a);
        let len = n.length();
        if len < 1e-12 {
            return None;
        }
        let normal = n / len;
        Some(Plane {
            normal,
            w: normal.dot(a),
        })
    }

    fn flip(&mut self) {
        self.normal = -self.normal;
        self.w = -self.w;
    }
}

#[derive(Clone, Debug)]
struct Polygon {
    points: Vec<DVec3>,
    plane: Plane,
}

impl Polygon {
    fn flip(&mut self) {
        self.points.reverse();
        self.plane.flip();
    }
}

const COPLANAR: u8 = 0;
const FRONT: u8 = 1;
const BACK: u8 = 2;
const SPANNING: u8 = 3;

/// Where each piece of a polygon goes, split by a plane.
#[derive(Default)]
struct Split {
    coplanar_front: Vec<Polygon>,
    coplanar_back: Vec<Polygon>,
    front: Vec<Polygon>,
    back: Vec<Polygon>,
}

fn split(plane: &Plane, polygon: Polygon, out: &mut Split) {
    let kinds: Vec<u8> = polygon
        .points
        .iter()
        .map(|p| {
            let t = plane.normal.dot(*p) - plane.w;
            if t < -EPS {
                BACK
            } else if t > EPS {
                FRONT
            } else {
                COPLANAR
            }
        })
        .collect();
    match kinds.iter().fold(0, |a, k| a | k) {
        COPLANAR => {
            if plane.normal.dot(polygon.plane.normal) > 0.0 {
                out.coplanar_front.push(polygon);
            } else {
                out.coplanar_back.push(polygon);
            }
        }
        FRONT => out.front.push(polygon),
        BACK => out.back.push(polygon),
        _ => {
            let (mut f, mut b) = (Vec::new(), Vec::new());
            let n = polygon.points.len();
            for i in 0..n {
                let j = (i + 1) % n;
                let (ti, tj) = (kinds[i], kinds[j]);
                let (vi, vj) = (polygon.points[i], polygon.points[j]);
                if ti != BACK {
                    f.push(vi);
                }
                if ti != FRONT {
                    b.push(vi);
                }
                if ti | tj == SPANNING {
                    let t = (plane.w - plane.normal.dot(vi)) / plane.normal.dot(vj - vi);
                    let v = vi.lerp(vj, t);
                    f.push(v);
                    b.push(v);
                }
            }
            if f.len() >= 3 {
                out.front.push(Polygon {
                    points: f,
                    plane: polygon.plane,
                });
            }
            if b.len() >= 3 {
                out.back.push(Polygon {
                    points: b,
                    plane: polygon.plane,
                });
            }
        }
    }
}

#[derive(Default)]
struct Node {
    plane: Option<Plane>,
    front: Option<usize>,
    back: Option<usize>,
    polygons: Vec<Polygon>,
}

/// A BSP tree, its nodes kept in a list so nothing recurses (deep trees
/// would overflow the stack, especially in the browser).
struct Tree {
    nodes: Vec<Node>,
}

impl Tree {
    fn new(polygons: Vec<Polygon>) -> Tree {
        let mut tree = Tree {
            nodes: vec![Node::default()],
        };
        tree.build(polygons);
        tree
    }

    fn invert(&mut self) {
        for node in &mut self.nodes {
            for p in &mut node.polygons {
                p.flip();
            }
            if let Some(plane) = &mut node.plane {
                plane.flip();
            }
            std::mem::swap(&mut node.front, &mut node.back);
        }
    }

    /// Takes away the parts of `polygons` inside this solid.
    fn clip(&self, polygons: Vec<Polygon>) -> Vec<Polygon> {
        let mut kept = Vec::new();
        let mut todo = vec![(0, polygons)];
        while let Some((i, polygons)) = todo.pop() {
            let node = &self.nodes[i];
            let Some(plane) = node.plane else {
                kept.extend(polygons);
                continue;
            };
            let mut s = Split::default();
            for p in polygons {
                split(&plane, p, &mut s);
            }
            let mut front = s.front;
            front.extend(s.coplanar_front);
            let mut back = s.back;
            back.extend(s.coplanar_back);
            match node.front {
                Some(f) => todo.push((f, front)),
                None => kept.extend(front),
            }
            if let Some(b) = node.back {
                todo.push((b, back));
            }
        }
        kept
    }

    /// Takes away the parts of this tree's polygons inside `other`.
    fn clip_to(&mut self, other: &Tree) {
        for node in &mut self.nodes {
            let polygons = std::mem::take(&mut node.polygons);
            node.polygons = other.clip(polygons);
        }
    }

    fn polygons(&self) -> Vec<Polygon> {
        self.nodes
            .iter()
            .flat_map(|n| n.polygons.iter().cloned())
            .collect()
    }

    fn build(&mut self, polygons: Vec<Polygon>) {
        let mut todo = vec![(0, polygons)];
        while let Some((i, polygons)) = todo.pop() {
            if polygons.is_empty() {
                continue;
            }
            let plane = *self.nodes[i].plane.get_or_insert(polygons[0].plane);
            let mut s = Split::default();
            for p in polygons {
                split(&plane, p, &mut s);
            }
            self.nodes[i].polygons.extend(s.coplanar_front);
            self.nodes[i].polygons.extend(s.coplanar_back);
            for (front, list) in [(true, s.front), (false, s.back)] {
                if list.is_empty() {
                    continue;
                }
                let child = if front {
                    self.nodes[i].front
                } else {
                    self.nodes[i].back
                };
                let child = child.unwrap_or_else(|| {
                    self.nodes.push(Node::default());
                    let c = self.nodes.len() - 1;
                    if front {
                        self.nodes[i].front = Some(c);
                    } else {
                        self.nodes[i].back = Some(c);
                    }
                    c
                });
                todo.push((child, list));
            }
        }
    }
}

fn polygons_of(mesh: &Mesh) -> Vec<Polygon> {
    mesh.triangles
        .iter()
        .filter_map(|t| {
            let p = t.map(|i| mesh.positions[i as usize].as_dvec3());
            Plane::through(p[0], p[1], p[2]).map(|plane| Polygon {
                points: p.to_vec(),
                plane,
            })
        })
        .collect()
}

/// Joins, cuts or overlaps two closed solids.
pub fn boolean(a: &Mesh, b: &Mesh, op: Op) -> Result<PolyMesh, String> {
    if a.open_edges() > 0 || b.open_edges() > 0 {
        return Err("Both need to be closed (watertight): try fill first".into());
    }
    let mut a = Tree::new(polygons_of(a));
    let mut b = Tree::new(polygons_of(b));
    let polygons = match op {
        Op::Join => {
            a.clip_to(&b);
            b.clip_to(&a);
            b.invert();
            b.clip_to(&a);
            b.invert();
            a.build(b.polygons());
            a.polygons()
        }
        Op::Cut => {
            a.invert();
            a.clip_to(&b);
            b.clip_to(&a);
            b.invert();
            b.clip_to(&a);
            b.invert();
            a.build(b.polygons());
            a.invert();
            a.polygons()
        }
        Op::Overlap => {
            a.invert();
            b.clip_to(&a);
            b.invert();
            a.clip_to(&b);
            b.clip_to(&a);
            a.build(b.polygons());
            a.invert();
            a.polygons()
        }
    };
    let out = tidy(&polygons);
    if out.faces.is_empty() {
        return Err(match op {
            Op::Overlap => "They don't overlap".into(),
            _ => "Nothing is left".into(),
        });
    }
    Ok(out)
}

/// Cuts a closed solid in two across an axis at `at`: the part below
/// and the part above, each closed where it was cut.
pub fn split_at(mesh: &Mesh, axis: usize, at: f32) -> Result<(PolyMesh, PolyMesh), String> {
    let (lo, hi) = mesh.bounds().ok_or("Nothing to cut")?;
    if at <= lo[axis] + 1e-3 || at >= hi[axis] - 1e-3 {
        return Err(format!(
            "That misses it: it goes from {:.2} to {:.2}",
            lo[axis], hi[axis]
        ));
    }
    let (lo, hi) = (lo - Vec3::splat(10.0), hi + Vec3::splat(10.0));
    let (mut below_hi, mut above_lo) = (hi, lo);
    below_hi[axis] = at;
    above_lo[axis] = at;
    let below = boolean(mesh, &block(lo, below_hi), Op::Overlap)?;
    let above = boolean(mesh, &block(above_lo, hi), Op::Overlap)?;
    Ok((below, above))
}

/// A box from `lo` to `hi`, as triangles.
fn block(lo: Vec3, hi: Vec3) -> Mesh {
    let mut p = crate::shapes::cuboid(hi - lo);
    let shift = Vec3::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z);
    for v in &mut p.positions {
        *v += shift;
    }
    p.triangulate()
}

/// Polygons back into a model: corners joined, T-junctions mended (a
/// corner sitting along another face's edge), flat neighbours merged.
/// Where corners nearly touch it can come out with a crack: then it
/// tries joining corners a little further apart or closer.
fn tidy(polygons: &[Polygon]) -> PolyMesh {
    let open = |p: &PolyMesh| p.triangulate().open_edges();
    let mut best = tidy_with(polygons, WELD);
    for weld in [WELD * 5.0, WELD / 5.0] {
        if open(&best) == 0 {
            break;
        }
        let next = tidy_with(polygons, weld);
        if open(&next) < open(&best) {
            best = next;
        }
    }
    best
}

fn tidy_with(polygons: &[Polygon], weld: f32) -> PolyMesh {
    let mut out = PolyMesh {
        positions: Vec::new(),
        faces: Vec::new(),
    };
    let mut index: HashMap<[i64; 3], u32> = HashMap::new();
    for p in polygons {
        let mut face = Vec::new();
        for v in &p.points {
            let key = (*v * 1e4).round().as_i64vec3().to_array();
            let i = *index.entry(key).or_insert_with(|| {
                out.positions.push(v.as_vec3());
                (out.positions.len() - 1) as u32
            });
            face.push(i);
        }
        out.faces.push(face);
    }
    out.clean_faces();
    let (mut out, _) = crate::edit::weld(&out, weld);
    out.clean_faces();
    mend_t_junctions(&mut out);
    remove_spikes(&mut out);
    close_gaps(&mut out);
    out.clean_faces();
    // Flat neighbours merged are nicer to edit, but big faces are harder
    // to cut into triangles: keep the merge only if it stays watertight.
    let mut merged = out.clone();
    merge_flat(&mut merged);
    remove_spikes(&mut merged);
    merged.clean_faces();
    let open = |p: &PolyMesh| p.triangulate().open_edges();
    if open(&merged) <= open(&out) {
        out = merged;
    }
    out.compact();
    out
}

/// Takes out there-and-back corners (a, b, a), which cover nothing.
fn remove_spikes(poly: &mut PolyMesh) {
    for f in &mut poly.faces {
        let mut changed = true;
        while changed && f.len() >= 3 {
            changed = false;
            let n = f.len();
            for k in 0..n {
                if f[k] == f[(k + 2) % n] {
                    // Drop the tip and one of the two copies.
                    let (tip, copy) = ((k + 1) % n, (k + 2) % n);
                    let (hi, lo) = (tip.max(copy), tip.min(copy));
                    f.remove(hi);
                    f.remove(lo);
                    changed = true;
                    break;
                }
            }
        }
    }
    poly.clean_faces();
}

/// Closes slivers of gap left where corners nearly met: each loop of
/// open edges gets a face (two loops can share a corner).
fn close_gaps(poly: &mut PolyMesh) {
    let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
    for (a, b) in open_edges(poly) {
        // The new face runs the other way: b to a.
        next.entry(b).or_default().push(a);
    }
    let mut starts: Vec<u32> = next.keys().copied().collect();
    starts.sort_unstable();
    for start in starts {
        while next.get(&start).is_some_and(|n| !n.is_empty()) {
            let mut lp = vec![start];
            let mut v = start;
            while let Some(n) = next.get_mut(&v).and_then(|n| n.pop()) {
                if n == start {
                    if lp.len() >= 3 {
                        poly.faces.push(lp.clone());
                    }
                    break;
                }
                // Back at a corner already in the loop: close that part.
                if let Some(i) = lp.iter().position(|&x| x == n) {
                    let part: Vec<u32> = lp.drain(i + 1..).collect();
                    let mut face = vec![n];
                    face.extend(part);
                    if face.len() >= 3 {
                        poly.faces.push(face);
                    }
                    v = n;
                    continue;
                }
                lp.push(n);
                v = n;
            }
        }
    }
}

/// Edges used one way only, by face.
fn open_edges(poly: &PolyMesh) -> Vec<(u32, u32)> {
    let mut used: HashMap<(u32, u32), i32> = HashMap::new();
    for f in &poly.faces {
        for (a, b) in PolyMesh::face_edges(f) {
            *used.entry((a, b)).or_default() += 1;
        }
    }
    used.keys()
        .filter(|(a, b)| !used.contains_key(&(*b, *a)))
        .copied()
        .collect()
}

/// Puts corners that sit along an open edge into that edge.
fn mend_t_junctions(poly: &mut PolyMesh) {
    for _ in 0..8 {
        let open = open_edges(poly);
        if open.is_empty() {
            return;
        }
        let corners: BTreeSet<u32> = open.iter().flat_map(|&(a, b)| [a, b]).collect();
        let mut inserts: HashMap<(u32, u32), Vec<(f32, u32)>> = HashMap::new();
        for &(a, b) in &open {
            let (pa, pb) = (poly.positions[a as usize], poly.positions[b as usize]);
            let d = pb - pa;
            let len2 = d.length_squared();
            if len2 < 1e-12 {
                continue;
            }
            for &c in &corners {
                if c == a || c == b {
                    continue;
                }
                let pc = poly.positions[c as usize];
                let t = (pc - pa).dot(d) / len2;
                if t <= 1e-6 || t >= 1.0 - 1e-6 {
                    continue;
                }
                if (pa + d * t).distance_squared(pc) < ON_EDGE {
                    inserts.entry((a, b)).or_default().push((t, c));
                }
            }
        }
        if inserts.is_empty() {
            return;
        }
        for f in &mut poly.faces {
            let mut next = Vec::with_capacity(f.len());
            for (a, b) in PolyMesh::face_edges(f) {
                next.push(a);
                if let Some(list) = inserts.get_mut(&(a, b)) {
                    list.sort_by(|x, y| x.0.total_cmp(&y.0));
                    next.extend(list.iter().map(|x| x.1));
                }
            }
            *f = next;
        }
    }
}

/// `f` and `g` as one face, where they meet along one unbroken run of
/// edges through `a` (and nowhere else, so there's no hole or pinch).
fn merged_face(f: &[u32], g: &[u32], a: u32) -> Option<Vec<u32>> {
    let (nf, ng) = (f.len(), g.len());
    let theirs: BTreeSet<(u32, u32)> = PolyMesh::face_edges(g).collect();
    let shared = |i: usize| theirs.contains(&(f[(i + 1) % nf], f[i]));
    let ia = f.iter().position(|&v| v == a)?;
    // The run of shared edges: from corner s to corner e, going round f.
    let (mut s, mut e) = (ia, ia);
    let mut run = 0;
    while shared((s + nf - 1) % nf) && run < nf {
        s = (s + nf - 1) % nf;
        run += 1;
    }
    while shared(e) && run < nf {
        e = (e + 1) % nf;
        run += 1;
    }
    if run == 0 || run >= nf || run >= ng {
        return None;
    }
    let common = f.iter().filter(|v| g.contains(v)).count();
    if common != run + 1 {
        return None;
    }
    // f from e round to s, then g from s round to e (it runs the other way).
    let mut face: Vec<u32> = (0..=(nf - run)).map(|k| f[(e + k) % nf]).collect();
    let js = g.iter().position(|&v| v == f[s])?;
    face.extend((1..ng - run).map(|k| g[(js + k) % ng]));
    Some(face)
}

/// Merges neighbouring faces that lie in one plane.
fn merge_flat(poly: &mut PolyMesh) {
    let plane = |poly: &PolyMesh, f: usize| {
        let n = poly.normal(f);
        (n, n.dot(poly.positions[poly.faces[f][0] as usize]))
    };
    loop {
        let mut by_edge: HashMap<(u32, u32), usize> = HashMap::new();
        for (i, f) in poly.faces.iter().enumerate() {
            for e in PolyMesh::face_edges(f) {
                by_edge.insert(e, i);
            }
        }
        let mut gone = vec![false; poly.faces.len()];
        let mut merged = 0;
        for f in 0..poly.faces.len() {
            if gone[f] {
                continue;
            }
            let (nf, wf) = plane(poly, f);
            let edges: Vec<(u32, u32)> = PolyMesh::face_edges(&poly.faces[f]).collect();
            for (a, b) in edges {
                let Some(&g) = by_edge.get(&(b, a)) else {
                    continue;
                };
                if g == f || gone[g] {
                    continue;
                }
                let (ng, wg) = plane(poly, g);
                if nf.dot(ng) < 0.99999 || (wf - wg).abs() > 1e-4 {
                    continue;
                }
                let Some(face) = merged_face(&poly.faces[f], &poly.faces[g], a) else {
                    continue;
                };
                poly.faces[f] = face;
                gone[g] = true;
                merged += 1;
                break;
            }
        }
        if merged == 0 {
            break;
        }
        let mut i = 0;
        poly.faces.retain(|_| {
            i += 1;
            !gone[i - 1]
        });
    }
    // Corners in the middle of a straight edge, in every face they're
    // in: not needed (and two faces cutting across one would overlap).
    let straight = |poly: &PolyMesh, p: u32, v: u32, q: u32| {
        let at = |i: u32| poly.positions[i as usize];
        let (a, b) = (at(v) - at(p), at(q) - at(v));
        a.dot(b) > 0.0 && a.cross(b).length() <= 1e-5 * a.length() * b.length()
    };
    let mut keep = vec![false; poly.positions.len()];
    for f in &poly.faces {
        let n = f.len();
        for k in 0..n {
            if !straight(poly, f[(k + n - 1) % n], f[k], f[(k + 1) % n]) {
                keep[f[k] as usize] = true;
            }
        }
    }
    for f in &mut poly.faces {
        let trimmed: Vec<u32> = f.iter().copied().filter(|&v| keep[v as usize]).collect();
        if trimmed.len() >= 3 {
            *f = trimmed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::cuboid;

    fn moved(mut p: PolyMesh, by: Vec3) -> Mesh {
        for v in &mut p.positions {
            *v += by;
        }
        p.triangulate()
    }

    fn check(p: &PolyMesh, volume: f32) {
        let m = p.triangulate();
        assert_eq!(m.open_edges(), 0, "not watertight");
        assert!(
            (m.volume() - volume).abs() < 1e-2,
            "volume {} not {volume}",
            m.volume()
        );
    }

    #[test]
    fn boxes() {
        let a = moved(cuboid(Vec3::splat(10.0)), Vec3::ZERO);
        // Overlapping by 5 mm along X.
        let b = moved(cuboid(Vec3::splat(10.0)), Vec3::new(5.0, 0.0, 0.0));
        let join = boolean(&a, &b, Op::Join).unwrap();
        check(&join, 1500.0);
        // Flat faces merge back: an L-free 15 x 10 x 10 block has 6.
        assert_eq!(join.faces.len(), 6);
        check(&boolean(&a, &b, Op::Cut).unwrap(), 500.0);
        check(&boolean(&a, &b, Op::Overlap).unwrap(), 500.0);
        // A hole through: a thin bar through the middle.
        let bar = moved(cuboid(Vec3::new(2.0, 2.0, 20.0)), Vec3::new(0.0, 0.0, -5.0));
        let holed = boolean(&a, &bar, Op::Cut).unwrap();
        check(&holed, 1000.0 - 40.0);
        let apart = moved(cuboid(Vec3::splat(2.0)), Vec3::new(50.0, 0.0, 0.0));
        assert!(boolean(&a, &apart, Op::Overlap).is_err());
    }

    #[test]
    fn round_things() {
        let a = moved(cuboid(Vec3::new(20.0, 20.0, 10.0)), Vec3::ZERO);
        let c = crate::shapes::cylinder(4.0, 4.0, 30.0, 24).triangulate();
        let mut c = c;
        c.transform(glam::Mat4::from_translation(Vec3::new(0.0, 0.0, -10.0)));
        let cut = boolean(&a, &c, Op::Cut).unwrap();
        let m = cut.triangulate();
        assert_eq!(m.open_edges(), 0);
        // 24 sides of radius 4: area 24 / 2 x 16 x sin 15deg.
        let hole = 12.0 * 16.0 * (15f32).to_radians().sin() * 10.0;
        assert!(
            (m.volume() - (4000.0 - hole)).abs() < 0.05,
            "{}",
            m.volume()
        );
    }

    #[test]
    fn cutting_in_two() {
        let a = moved(cuboid(Vec3::new(10.0, 10.0, 20.0)), Vec3::ZERO);
        let (below, above) = split_at(&a, 2, 5.0).unwrap();
        check(&below, 500.0);
        check(&above, 1500.0);
        assert_eq!(below.faces.len(), 6);
        assert!(split_at(&a, 2, 25.0).is_err());
    }

    #[test]
    fn awkward_shapes_stay_watertight() {
        let ball = crate::shapes::Shape::Sphere(16.0, 24).build().triangulate();
        let mut rod = crate::shapes::cylinder(3.0, 3.0, 40.0, 16).triangulate();
        rod.transform(
            glam::Mat4::from_translation(Vec3::new(0.0, -20.0, 7.0))
                * glam::Mat4::from_rotation_x(-1.2)
                * glam::Mat4::from_rotation_z(0.3),
        );
        let block = moved(cuboid(Vec3::new(9.0, 7.0, 6.0)), Vec3::new(3.0, 2.0, 5.0));
        for (i, (a, b)) in [(&ball, &rod), (&ball, &block), (&rod, &block)]
            .into_iter()
            .enumerate()
        {
            for op in [Op::Join, Op::Cut, Op::Overlap] {
                if let Ok(out) = boolean(a, b, op) {
                    let m = out.triangulate();
                    assert_eq!(m.open_edges(), 0, "{i} {op:?} not watertight");
                    assert!(m.volume() > 0.0);
                }
            }
        }
        let (below, above) = split_at(&ball, 0, 2.5).unwrap();
        let (vb, va) = (below.triangulate().volume(), above.triangulate().volume());
        assert_eq!(below.triangulate().open_edges(), 0);
        assert_eq!(above.triangulate().open_edges(), 0);
        assert!((vb + va - ball.volume()).abs() < 0.05);
    }

    /// Many random overlaps (cargo test --release stress -- --ignored).
    #[test]
    #[ignore]
    fn stress() {
        let shapes = [
            crate::shapes::Shape::Sphere(16.0, 24).build().triangulate(),
            crate::shapes::cylinder(3.0, 3.0, 40.0, 16).triangulate(),
            cuboid(Vec3::new(9.0, 7.0, 6.0)).triangulate(),
            crate::shapes::cylinder(6.0, 0.0, 12.0, 20).triangulate(),
        ];
        let mut seed = 12345u64;
        let mut rnd = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) as f32) / (1u64 << 31) as f32
        };
        // SQUARE=1: only turned by right angles, like most modelling.
        let square = std::env::var("SQUARE").is_ok();
        let angle = |r: f32| {
            if square {
                (r * 4.0).floor() * std::f32::consts::FRAC_PI_2
            } else {
                r * 3.0
            }
        };
        let (mut bad, mut total) = (0, 0);
        for _ in 0..200 {
            let a = &shapes[(rnd() * 4.0) as usize % 4];
            let mut b = shapes[(rnd() * 4.0) as usize % 4].clone();
            b.transform(
                glam::Mat4::from_translation(Vec3::new(
                    rnd() * 10.0 - 5.0,
                    rnd() * 10.0 - 5.0,
                    rnd() * 10.0 - 2.0,
                )) * glam::Mat4::from_rotation_x(angle(rnd()))
                    * glam::Mat4::from_rotation_y(angle(rnd())),
            );
            for op in [Op::Join, Op::Cut, Op::Overlap] {
                if let Ok(out) = boolean(a, &b, op) {
                    total += 1;
                    let m = out.triangulate();
                    if m.open_edges() != 0 {
                        bad += 1;
                    }
                }
            }
        }
        // Shapes that nearly touch at odd angles can leave a crack of a
        // few microns now and then (fill closes it).
        eprintln!("{bad} of {total} not watertight");
        assert!(bad * 100 <= total, "{bad} of {total} not watertight");
    }

    #[test]
    #[ignore]
    fn timing() {
        let ball = crate::shapes::Shape::Sphere(20.0, 128)
            .build()
            .triangulate();
        let mut rod = crate::shapes::cylinder(4.0, 4.0, 40.0, 64).triangulate();
        rod.transform(glam::Mat4::from_translation(Vec3::new(3.0, 0.0, -10.0)));
        let t = std::time::Instant::now();
        let out = boolean(&ball, &rod, Op::Cut).unwrap();
        eprintln!(
            "{} triangles in, {} faces out, {:?}",
            ball.triangles.len() + rod.triangles.len(),
            out.faces.len(),
            t.elapsed()
        );
    }
}
