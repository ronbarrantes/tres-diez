//! Edit mode's tools, on the faces-and-corners model: what's selected
//! (points, edges or faces), and extrude, inset, loop cut, knife, merge,
//! fill, bridge, smooth. Each tool takes the model and the selection and
//! gives back new ones, so it can be undone and tested on its own.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use glam::{Mat4, Vec3};

use crate::poly::{edge, Edge, PolyMesh};

/// What clicks pick in edit mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elem {
    Point,
    Edge,
    Face,
}

impl Elem {
    pub fn label(self) -> &'static str {
        match self {
            Elem::Point => "points",
            Elem::Edge => "edges",
            Elem::Face => "faces",
        }
    }
}

/// One thing under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    Point(u32),
    Edge(Edge),
    Face(usize),
}

/// What's selected. Only the set for the current kind counts; switching
/// kinds converts it.
#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    pub mode: Elem,
    pub points: BTreeSet<u32>,
    pub edges: BTreeSet<Edge>,
    pub faces: BTreeSet<usize>,
}

impl Selection {
    pub fn new(mode: Elem) -> Selection {
        Selection {
            mode,
            points: BTreeSet::new(),
            edges: BTreeSet::new(),
            faces: BTreeSet::new(),
        }
    }

    pub fn count(&self) -> usize {
        match self.mode {
            Elem::Point => self.points.len(),
            Elem::Edge => self.edges.len(),
            Elem::Face => self.faces.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.count() == 0
    }

    pub fn clear(&mut self) {
        *self = Selection::new(self.mode);
    }

    /// Everything, or nothing if everything is already selected.
    pub fn toggle_all(&mut self, poly: &PolyMesh) {
        let all = match self.mode {
            Elem::Point => poly.positions.len(),
            Elem::Edge => poly.edges().len(),
            Elem::Face => poly.faces.len(),
        };
        let mode = self.mode;
        if self.count() >= all {
            self.clear();
        } else {
            *self = Selection::new(Elem::Point);
            self.points = (0..poly.positions.len() as u32).collect();
            self.set_mode(mode, poly);
        }
    }

    /// The corners the selection moves.
    pub fn point_set(&self, poly: &PolyMesh) -> BTreeSet<u32> {
        match self.mode {
            Elem::Point => self.points.clone(),
            Elem::Edge => self.edges.iter().flat_map(|&(a, b)| [a, b]).collect(),
            Elem::Face => self
                .faces
                .iter()
                .filter_map(|&f| poly.faces.get(f))
                .flatten()
                .copied()
                .collect(),
        }
    }

    pub fn edge_set(&self, poly: &PolyMesh) -> BTreeSet<Edge> {
        match self.mode {
            Elem::Point => poly
                .edges()
                .into_iter()
                .filter(|(a, b)| self.points.contains(a) && self.points.contains(b))
                .collect(),
            Elem::Edge => self.edges.clone(),
            Elem::Face => self
                .faces
                .iter()
                .filter_map(|&f| poly.faces.get(f))
                .flat_map(|f| PolyMesh::face_edges(f).map(|(a, b)| edge(a, b)))
                .collect(),
        }
    }

    pub fn face_set(&self, poly: &PolyMesh) -> BTreeSet<usize> {
        let all = |keep: &dyn Fn(&Vec<u32>) -> bool| {
            (0..poly.faces.len())
                .filter(|&f| keep(&poly.faces[f]))
                .collect()
        };
        match self.mode {
            Elem::Point => all(&|f| f.iter().all(|v| self.points.contains(v))),
            Elem::Edge => {
                all(&|f| PolyMesh::face_edges(f).all(|(a, b)| self.edges.contains(&edge(a, b))))
            }
            Elem::Face => self.faces.clone(),
        }
    }

    pub fn set_mode(&mut self, mode: Elem, poly: &PolyMesh) {
        if mode == self.mode {
            return;
        }
        let mut next = Selection::new(mode);
        match mode {
            Elem::Point => next.points = self.point_set(poly),
            Elem::Edge => next.edges = self.edge_set(poly),
            Elem::Face => next.faces = self.face_set(poly),
        }
        *self = next;
    }

    /// A click: picks just this, or with Shift adds or removes it.
    pub fn click(&mut self, pick: Option<Pick>, add: bool) {
        if !add {
            self.clear();
        }
        fn flip<T: Ord>(set: &mut BTreeSet<T>, item: T) {
            if !set.remove(&item) {
                set.insert(item);
            }
        }
        match pick {
            Some(Pick::Point(v)) => flip(&mut self.points, v),
            Some(Pick::Edge(e)) => flip(&mut self.edges, e),
            Some(Pick::Face(f)) => flip(&mut self.faces, f),
            None => {}
        }
    }

    /// Drops anything the model no longer has (after undo).
    pub fn sanitize(&mut self, poly: &PolyMesh) {
        let n = poly.positions.len() as u32;
        self.points.retain(|&v| v < n);
        let edges = poly.edges();
        self.edges.retain(|e| edges.contains(e));
        self.faces.retain(|&f| f < poly.faces.len());
    }
}

/// A tool's result: the new model and what's selected after.
pub type Done = Result<(PolyMesh, Selection), String>;

/// Moves, turns or scales the selected corners.
pub fn transform_points(poly: &PolyMesh, points: &BTreeSet<u32>, m: Mat4) -> PolyMesh {
    let mut out = poly.clone();
    for &v in points {
        if let Some(p) = out.positions.get_mut(v as usize) {
            *p = m.transform_point3(*p);
        }
    }
    out
}

/// Removes the selection: faces, or every face touching selected edges or
/// points.
pub fn delete(poly: &PolyMesh, sel: &Selection) -> Done {
    let gone: HashSet<usize> = match sel.mode {
        Elem::Face => sel.faces.iter().copied().collect(),
        Elem::Edge => (0..poly.faces.len())
            .filter(|&f| {
                PolyMesh::face_edges(&poly.faces[f]).any(|(a, b)| sel.edges.contains(&edge(a, b)))
            })
            .collect(),
        Elem::Point => (0..poly.faces.len())
            .filter(|&f| poly.faces[f].iter().any(|v| sel.points.contains(v)))
            .collect(),
    };
    if gone.is_empty() {
        return Err("Select something to delete first".into());
    }
    let mut out = poly.clone();
    out.faces = (0..poly.faces.len())
        .filter(|f| !gone.contains(f))
        .map(|f| poly.faces[f].clone())
        .collect();
    out.compact();
    Ok((out, Selection::new(sel.mode)))
}

/// How the selection extrudes: faces push out as a block, edges grow a
/// strip of new faces.
pub fn extrude(
    poly: &PolyMesh,
    sel: &Selection,
) -> Result<(PolyMesh, Selection, Option<Vec3>), String> {
    let faces = sel.face_set(poly);
    if !faces.is_empty() {
        let (out, normal) = extrude_faces(poly, &faces);
        let mut next = Selection::new(Elem::Face);
        next.faces = faces;
        let mut next_mode = next.clone();
        next_mode.set_mode(sel.mode, &out);
        return Ok((out, next_mode, Some(normal)));
    }
    let edges = sel.edge_set(poly);
    if !edges.is_empty() {
        let (out, new_edges) = extrude_edges(poly, &edges);
        let mut next = Selection::new(Elem::Edge);
        next.edges = new_edges;
        next.set_mode(sel.mode, &out);
        return Ok((out, next, None));
    }
    Err("Select faces or edges to extrude".into())
}

/// Pulls a group of faces out: the group is copied, the copy stays
/// selected, and walls join it to where it was. Returns the group's
/// average outward direction.
fn extrude_faces(poly: &PolyMesh, faces: &BTreeSet<usize>) -> (PolyMesh, Vec3) {
    let mut out = poly.clone();
    let mut uses: HashMap<Edge, u32> = HashMap::new();
    for &f in faces {
        for (a, b) in PolyMesh::face_edges(&poly.faces[f]) {
            *uses.entry(edge(a, b)).or_default() += 1;
        }
    }
    let mut copy: HashMap<u32, u32> = HashMap::new();
    let mut walls = Vec::new();
    let mut normal = Vec3::ZERO;
    for &f in faces {
        let old = poly.faces[f].clone();
        normal += poly.normal_of(&old);
        let mut dup = |v: u32| {
            *copy.entry(v).or_insert_with(|| {
                out.positions.push(poly.positions[v as usize]);
                out.positions.len() as u32 - 1
            })
        };
        for (a, b) in PolyMesh::face_edges(&old) {
            // An edge of the group's outline gets a wall.
            if uses[&edge(a, b)] == 1 {
                walls.push(vec![a, b, dup(b), dup(a)]);
            }
        }
        out.faces[f] = old.iter().map(|&v| dup(v)).collect();
    }
    out.faces.extend(walls);
    out.compact();
    (out, normal.try_normalize().unwrap_or(Vec3::Z))
}

/// Grows a face off each selected edge; the new outer edges are selected.
fn extrude_edges(poly: &PolyMesh, edges: &BTreeSet<Edge>) -> (PolyMesh, BTreeSet<Edge>) {
    // Which way each edge runs in a face that has it.
    let mut runs: HashMap<Edge, (u32, u32)> = HashMap::new();
    for f in &poly.faces {
        for (a, b) in PolyMesh::face_edges(f) {
            runs.entry(edge(a, b)).or_insert((a, b));
        }
    }
    let mut out = poly.clone();
    let mut copy: HashMap<u32, u32> = HashMap::new();
    let mut new_edges = BTreeSet::new();
    for &e in edges {
        let (a, b) = runs.get(&e).copied().unwrap_or(e);
        let mut dup = |v: u32| {
            *copy.entry(v).or_insert_with(|| {
                out.positions.push(poly.positions[v as usize]);
                out.positions.len() as u32 - 1
            })
        };
        let (a2, b2) = (dup(a), dup(b));
        out.faces.push(vec![b, a, a2, b2]);
        new_edges.insert(edge(a2, b2));
    }
    (out, new_edges)
}

/// Shrinks each selected face into itself by `by` mm, with a ring of new
/// faces around it. The inner faces stay selected.
pub fn inset(poly: &PolyMesh, sel: &Selection, by: f32) -> Done {
    let faces = sel.face_set(poly);
    if faces.is_empty() {
        return Err("Select faces to inset".into());
    }
    let mut out = poly.clone();
    for &f in &faces {
        let face = poly.faces[f].clone();
        let n = poly.normal(f);
        let pts: Vec<Vec3> = face.iter().map(|&v| poly.positions[v as usize]).collect();
        let m = pts.len();
        // Never further than the face is wide, so it can't turn inside out.
        let centre = poly.centre(f);
        let room = (0..m)
            .map(|k| {
                let (a, b) = (pts[k], pts[(k + 1) % m]);
                let along = (b - a).normalize_or_zero();
                let to = centre - a;
                (to - along * to.dot(along)).length()
            })
            .fold(f32::INFINITY, f32::min);
        let d = by.clamp(0.0, room * 0.98);
        let inner: Vec<u32> = (0..m)
            .map(|k| {
                let (prev, here, next) = (pts[(k + m - 1) % m], pts[k], pts[(k + 1) % m]);
                // Inward, in the face's plane, from both edges.
                let n1 = n.cross((here - prev).normalize_or_zero());
                let n2 = n.cross((next - here).normalize_or_zero());
                let bend = 1.0 + n1.dot(n2);
                let offset = if bend > 1e-3 {
                    (n1 + n2) * d / bend
                } else {
                    n1 * d
                };
                out.positions.push(here + offset);
                out.positions.len() as u32 - 1
            })
            .collect();
        for k in 0..m {
            let k2 = (k + 1) % m;
            out.faces.push(vec![face[k], face[k2], inner[k2], inner[k]]);
        }
        out.faces[f] = inner;
    }
    let mut next = Selection::new(Elem::Face);
    next.faces = faces;
    next.set_mode(sel.mode, &out);
    Ok((out, next))
}

/// Faces on each edge.
fn faces_by_edge(poly: &PolyMesh) -> HashMap<Edge, Vec<usize>> {
    let mut map: HashMap<Edge, Vec<usize>> = HashMap::new();
    for (i, f) in poly.faces.iter().enumerate() {
        for (a, b) in PolyMesh::face_edges(f) {
            map.entry(edge(a, b)).or_default().push(i);
        }
    }
    map
}

/// The ring across edges: the edges, and each four-sided face crossed
/// with the position of the crossed edge in it.
type Ring = (BTreeSet<Edge>, HashMap<usize, usize>);

fn ring(
    poly: &PolyMesh,
    by_edge: &HashMap<Edge, Vec<usize>>,
    start: BTreeSet<Edge>,
) -> Result<Ring, String> {
    let mut ring: BTreeSet<Edge> = BTreeSet::new();
    let mut crossed: HashMap<usize, usize> = HashMap::new();
    let mut todo: Vec<Edge> = start.into_iter().collect();
    while let Some(e) = todo.pop() {
        if !ring.insert(e) {
            continue;
        }
        for &f in by_edge.get(&e).into_iter().flatten() {
            let face = &poly.faces[f];
            if face.len() != 4 {
                continue;
            }
            let Some(k) = (0..4).find(|&k| edge(face[k], face[(k + 1) % 4]) == e) else {
                continue;
            };
            match crossed.get(&f) {
                Some(&j) if j % 2 != k % 2 => {
                    return Err("Those cuts would cross; cut one ring at a time".into());
                }
                Some(_) => {}
                None => {
                    crossed.insert(f, k);
                    todo.push(edge(face[(k + 2) % 4], face[(k + 3) % 4]));
                }
            }
        }
    }
    Ok((ring, crossed))
}

/// Loop cut: from each selected edge, runs through the ring of four-sided
/// faces across it and cuts them all the way round, `cuts` times, evenly.
/// The new loops are selected.
pub fn loop_cut(poly: &PolyMesh, sel: &Selection, cuts: u32) -> Done {
    let start = sel.edge_set(poly);
    if start.is_empty() {
        return Err("Select an edge across the faces to cut (edges: 2)".into());
    }
    let cuts = cuts.clamp(1, 64) as usize;
    let (ring, crossed) = ring(poly, &faces_by_edge(poly), start)?;
    // New corners along each cut edge, from its smaller corner.
    let mut out = poly.clone();
    let mut points: HashMap<Edge, Vec<u32>> = HashMap::new();
    for &(a, b) in &ring {
        let (pa, pb) = (poly.positions[a as usize], poly.positions[b as usize]);
        let list = (1..=cuts)
            .map(|i| {
                out.positions
                    .push(pa.lerp(pb, i as f32 / (cuts + 1) as f32));
                out.positions.len() as u32 - 1
            })
            .collect();
        points.insert((a, b), list);
    }
    let along = |a: u32, b: u32| -> Vec<u32> {
        let mut list = points[&edge(a, b)].clone();
        if a > b {
            list.reverse();
        }
        list
    };
    let mut faces = Vec::with_capacity(poly.faces.len() + crossed.len() * cuts);
    let mut new_edges = BTreeSet::new();
    for (i, face) in poly.faces.iter().enumerate() {
        if let Some(&k) = crossed.get(&i) {
            let v = |j: usize| face[(k + j) % 4];
            let left: Vec<u32> = [v(0)]
                .into_iter()
                .chain(along(v(0), v(1)))
                .chain([v(1)])
                .collect();
            let right: Vec<u32> = [v(3)]
                .into_iter()
                .chain(along(v(3), v(2)))
                .chain([v(2)])
                .collect();
            for j in 0..=cuts {
                faces.push(vec![left[j], left[j + 1], right[j + 1], right[j]]);
                if j > 0 {
                    new_edges.insert(edge(left[j], right[j]));
                }
            }
        } else {
            // Faces at the ends of the ring get the new corners too, so
            // there are no gaps.
            let mut f = Vec::with_capacity(face.len());
            for (a, b) in PolyMesh::face_edges(face) {
                f.push(a);
                if ring.contains(&edge(a, b)) {
                    f.extend(along(a, b));
                }
            }
            faces.push(f);
        }
    }
    out.faces = faces;
    let mut next = Selection::new(Elem::Edge);
    next.edges = new_edges;
    Ok((out, next))
}

/// Knife: cuts faces in two between two selected points on them. With
/// edges selected, it cuts through their middles.
pub fn knife(poly: &PolyMesh, sel: &Selection) -> Done {
    let mut out = poly.clone();
    let points: BTreeSet<u32> = match sel.mode {
        Elem::Point => sel.points.clone(),
        Elem::Edge => {
            let mut mids = HashMap::new();
            for &(a, b) in &sel.edges {
                let p = (poly.positions[a as usize] + poly.positions[b as usize]) / 2.0;
                out.positions.push(p);
                mids.insert((a, b), out.positions.len() as u32 - 1);
            }
            for f in &mut out.faces {
                let mut g = Vec::with_capacity(f.len() + 2);
                for (a, b) in PolyMesh::face_edges(f) {
                    g.push(a);
                    if let Some(&m) = mids.get(&edge(a, b)) {
                        g.push(m);
                    }
                }
                *f = g;
            }
            mids.into_values().collect()
        }
        Elem::Face => return Err("The knife cuts between points or edges (1 or 2)".into()),
    };
    let mut new_edges = BTreeSet::new();
    let mut faces = Vec::with_capacity(out.faces.len());
    for f in &out.faces {
        let at: Vec<usize> = (0..f.len()).filter(|&k| points.contains(&f[k])).collect();
        let n = f.len();
        if let [i, j] = at[..] {
            let next_to = j - i == 1 || (i == 0 && j == n - 1);
            if !next_to {
                faces.push(f[i..=j].to_vec());
                faces.push(f[j..].iter().chain(&f[..=i]).copied().collect());
                new_edges.insert(edge(f[i], f[j]));
                continue;
            }
        }
        faces.push(f.clone());
    }
    if new_edges.is_empty() {
        return Err("Pick two points on one face, or two of its edges, to cut between".into());
    }
    out.faces = faces;
    let mut next = Selection::new(Elem::Edge);
    next.edges = new_edges;
    Ok((out, next))
}

/// Merges the selected corners into one, in their middle.
pub fn merge(poly: &PolyMesh, sel: &Selection) -> Done {
    let points = sel.point_set(poly);
    if points.len() < 2 {
        return Err("Select two or more points to merge".into());
    }
    let centre = points
        .iter()
        .map(|&v| poly.positions[v as usize])
        .sum::<Vec3>()
        / points.len() as f32;
    let keep = *points.first().unwrap();
    let mut out = poly.clone();
    out.positions[keep as usize] = centre;
    for v in out.faces.iter_mut().flatten() {
        if points.contains(v) {
            *v = keep;
        }
    }
    out.clean_faces();
    let map = out.compact();
    let mut next = Selection::new(Elem::Point);
    next.points.insert(map[keep as usize]);
    next.set_mode(sel.mode, &out);
    Ok((out, next))
}

/// Merges corners closer than `distance` mm. Returns how many went.
pub fn weld(poly: &PolyMesh, distance: f32) -> (PolyMesh, usize) {
    let d = distance.max(1e-6);
    let cell = |p: Vec3| (p / d).floor().as_ivec3();
    let mut grid: HashMap<glam::IVec3, Vec<u32>> = HashMap::new();
    let mut to: Vec<u32> = (0..poly.positions.len() as u32).collect();
    for (i, &p) in poly.positions.iter().enumerate() {
        let c = cell(p);
        let mut found = None;
        'look: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    for &j in grid
                        .get(&(c + glam::IVec3::new(dx, dy, dz)))
                        .into_iter()
                        .flatten()
                    {
                        if poly.positions[j as usize].distance(p) <= d {
                            found = Some(j);
                            break 'look;
                        }
                    }
                }
            }
        }
        match found {
            Some(j) => to[i] = j,
            None => grid.entry(c).or_default().push(i as u32),
        }
    }
    let gone = to
        .iter()
        .enumerate()
        .filter(|(i, &j)| *i as u32 != j)
        .count();
    let mut out = poly.clone();
    for v in out.faces.iter_mut().flatten() {
        *v = to[*v as usize];
    }
    out.clean_faces();
    out.compact();
    (out, gone)
}

/// Fills holes: each loop of open edges among the selected points (or
/// all of them, with nothing selected) gets a face. With three or more
/// points and no hole, makes a face through them.
pub fn fill(poly: &PolyMesh, sel: &Selection) -> Done {
    let chosen = sel.point_set(poly);
    let use_all = chosen.is_empty();
    let mut uses: HashMap<Edge, u32> = HashMap::new();
    for f in &poly.faces {
        for (a, b) in PolyMesh::face_edges(f) {
            *uses.entry(edge(a, b)).or_default() += 1;
        }
    }
    // A new face runs the other way round from the face beside it.
    let mut next_of: HashMap<u32, u32> = HashMap::new();
    for f in &poly.faces {
        for (a, b) in PolyMesh::face_edges(f) {
            let open = uses[&edge(a, b)] == 1;
            if open && (use_all || (chosen.contains(&a) && chosen.contains(&b))) {
                next_of.insert(b, a);
            }
        }
    }
    let mut out = poly.clone();
    let mut made = BTreeSet::new();
    let mut seen = HashSet::new();
    let starts: Vec<u32> = {
        let mut s: Vec<u32> = next_of.keys().copied().collect();
        s.sort_unstable();
        s
    };
    for start in starts {
        if seen.contains(&start) {
            continue;
        }
        let mut lp = vec![start];
        let mut v = start;
        let closed = loop {
            seen.insert(v);
            match next_of.get(&v) {
                Some(&n) if n == start => break true,
                Some(&n) if !seen.contains(&n) => {
                    lp.push(n);
                    v = n;
                }
                _ => break false,
            }
        };
        if closed && lp.len() >= 3 {
            out.faces.push(lp);
            made.insert(out.faces.len() - 1);
        }
    }
    if made.is_empty() {
        if chosen.len() < 3 || sel.mode != Elem::Point {
            return Err(if use_all {
                "No holes to fill: it's watertight".into()
            } else {
                "Select the points around a hole, or three or more points for a new face".into()
            });
        }
        out.faces.push(face_through(poly, &chosen));
        made.insert(out.faces.len() - 1);
    }
    let mut next = Selection::new(Elem::Face);
    next.faces = made;
    next.set_mode(sel.mode, &out);
    Ok((out, next))
}

/// A face through loose points, in order round their middle, facing away
/// from the rest of the model.
fn face_through(poly: &PolyMesh, points: &BTreeSet<u32>) -> Vec<u32> {
    let pts: Vec<(u32, Vec3)> = points
        .iter()
        .map(|&v| (v, poly.positions[v as usize]))
        .collect();
    let centre = pts.iter().map(|p| p.1).sum::<Vec3>() / pts.len() as f32;
    // The plane they lie on: the biggest turn between any two of them.
    let mut n = Vec3::ZERO;
    for i in 0..pts.len() {
        for j in i + 1..pts.len() {
            let c = (pts[i].1 - centre).cross(pts[j].1 - centre);
            if c.length_squared() > n.length_squared() {
                n = c;
            }
        }
    }
    let n = n.try_normalize().unwrap_or(Vec3::Z);
    let u = n.any_orthonormal_vector();
    let w = n.cross(u);
    let mut order: Vec<(f32, u32)> = pts
        .iter()
        .map(|&(v, p)| {
            let d = p - centre;
            (d.dot(w).atan2(d.dot(u)), v)
        })
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut face: Vec<u32> = order.into_iter().map(|(_, v)| v).collect();
    let middle = poly.positions.iter().sum::<Vec3>() / poly.positions.len().max(1) as f32;
    if n.dot(centre - middle) < 0.0 {
        face.reverse();
    }
    face
}

/// Bridge: removes two faces with the same number of corners and joins
/// their outlines with a tube, e.g. to make a hole through a part.
pub fn bridge(poly: &PolyMesh, sel: &Selection) -> Done {
    let faces: Vec<usize> = sel.face_set(poly).into_iter().collect();
    let [fa, fb] = faces[..] else {
        return Err("Select two faces to bridge (faces: 3, Shift+click)".into());
    };
    let (a, b) = (&poly.faces[fa], &poly.faces[fb]);
    if a.len() != b.len() {
        return Err(format!(
            "Those faces have {} and {} corners; bridge needs the same number",
            a.len(),
            b.len()
        ));
    }
    let n = a.len();
    let pos = |v: u32| poly.positions[v as usize];
    // B runs the other way round; line it up so the tube doesn't twist.
    let b_at = |shift: usize, i: usize| b[(shift + n - i % n) % n];
    let shift = (0..n)
        .min_by(|&s, &t| {
            let cost = |s: usize| {
                (0..n)
                    .map(|i| pos(a[i]).distance(pos(b_at(s, i))))
                    .sum::<f32>()
            };
            cost(s).total_cmp(&cost(t))
        })
        .unwrap_or(0);
    let mut out = poly.clone();
    out.faces = (0..poly.faces.len())
        .filter(|&f| f != fa && f != fb)
        .map(|f| poly.faces[f].clone())
        .collect();
    let first = out.faces.len();
    for i in 0..n {
        out.faces.push(vec![
            a[i],
            a[(i + 1) % n],
            b_at(shift, i + 1),
            b_at(shift, i),
        ]);
    }
    let mut next = Selection::new(Elem::Face);
    next.faces = (first..out.faces.len()).collect();
    next.set_mode(sel.mode, &out);
    Ok((out, next))
}

/// Cuts every face into four-sided faces (Catmull-Clark). `smooth` rounds
/// it off as it goes, like Blender's subdivision; otherwise the shape
/// stays exactly the same, with more faces to work with.
pub fn subdivide(poly: &PolyMesh, smooth: bool) -> PolyMesh {
    let nv = poly.positions.len();
    let by_edge = faces_by_edge(poly);
    let face_points: Vec<Vec3> = (0..poly.faces.len()).map(|f| poly.centre(f)).collect();
    let mut out = PolyMesh::default();
    // Corners move toward the smooth surface.
    let mut positions = poly.positions.clone();
    if smooth {
        let mut face_sum = vec![(Vec3::ZERO, 0u32); nv];
        for (f, face) in poly.faces.iter().enumerate() {
            for &v in face {
                face_sum[v as usize].0 += face_points[f];
                face_sum[v as usize].1 += 1;
            }
        }
        let mut edge_sum = vec![(Vec3::ZERO, 0u32); nv];
        let mut open_next = vec![Vec::new(); nv];
        for (&(a, b), faces) in &by_edge {
            let mid = (poly.positions[a as usize] + poly.positions[b as usize]) / 2.0;
            for v in [a, b] {
                edge_sum[v as usize].0 += mid;
                edge_sum[v as usize].1 += 1;
            }
            if faces.len() == 1 {
                open_next[a as usize].push(b);
                open_next[b as usize].push(a);
            }
        }
        for v in 0..nv {
            let p = poly.positions[v];
            positions[v] = match open_next[v][..] {
                [] => {
                    let (fs, fc) = face_sum[v];
                    let (es, ec) = edge_sum[v];
                    if fc == 0 || ec < 3 {
                        p
                    } else {
                        let n = ec as f32;
                        let f = fs / fc as f32;
                        let r = es / n;
                        (f + 2.0 * r + (n - 3.0) * p) / n
                    }
                }
                // Along an open edge: only its neighbours on the edge count.
                [a, b] => (poly.positions[a as usize] + 6.0 * p + poly.positions[b as usize]) / 8.0,
                _ => p,
            };
        }
    }
    out.positions = positions;
    out.positions.extend(&face_points);
    let mut edge_point: HashMap<Edge, u32> = HashMap::new();
    for (&(a, b), faces) in &by_edge {
        let (pa, pb) = (poly.positions[a as usize], poly.positions[b as usize]);
        let p = if smooth && faces.len() == 2 {
            (pa + pb + face_points[faces[0]] + face_points[faces[1]]) / 4.0
        } else {
            (pa + pb) / 2.0
        };
        out.positions.push(p);
        edge_point.insert((a, b), out.positions.len() as u32 - 1);
    }
    for (f, face) in poly.faces.iter().enumerate() {
        let centre = (nv + f) as u32;
        let n = face.len();
        for k in 0..n {
            let (prev, here, next) = (face[(k + n - 1) % n], face[k], face[(k + 1) % n]);
            out.faces.push(vec![
                here,
                edge_point[&edge(here, next)],
                centre,
                edge_point[&edge(prev, here)],
            ]);
        }
    }
    out
}

/// Evens out the selected corners: each moves halfway to the middle of
/// its neighbours, `times` times. Corners on open edges stay put.
pub fn relax(poly: &PolyMesh, points: &BTreeSet<u32>, times: u32) -> PolyMesh {
    let by_edge = faces_by_edge(poly);
    let mut near: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut open = HashSet::new();
    for (&(a, b), faces) in &by_edge {
        near.entry(a).or_default().push(b);
        near.entry(b).or_default().push(a);
        if faces.len() == 1 {
            open.insert(a);
            open.insert(b);
        }
    }
    let mut out = poly.clone();
    for _ in 0..times.clamp(1, 100) {
        let before = out.positions.clone();
        for &v in points {
            if open.contains(&v) {
                continue;
            }
            let Some(ns) = near.get(&v) else { continue };
            let avg = ns.iter().map(|&n| before[n as usize]).sum::<Vec3>() / ns.len() as f32;
            out.positions[v as usize] = before[v as usize].lerp(avg, 0.5);
        }
    }
    out
}

/// Turns faces the other way round (inside out).
pub fn flip(poly: &PolyMesh, faces: &BTreeSet<usize>) -> PolyMesh {
    let mut out = poly.clone();
    for &f in faces {
        if let Some(face) = out.faces.get_mut(f) {
            face.reverse();
        }
    }
    out
}

/// Gives the shape walls `thickness` mm thick, inward (negative:
/// outward). A closed shape becomes hollow inside; an open one (e.g. a
/// box without its top) gets walls and a rim, like a case.
pub fn shell(poly: &PolyMesh, thickness: f32) -> Result<PolyMesh, String> {
    if poly.faces.is_empty() {
        return Err("Nothing to shell".into());
    }
    let nv = poly.positions.len();
    // Each corner moves so it's `thickness` from every face around it, so
    // flat sides stay exactly that thick.
    let mut normals: Vec<Vec<Vec3>> = vec![Vec::new(); nv];
    for f in 0..poly.faces.len() {
        let n = poly.normal(f);
        if n == Vec3::ZERO {
            continue;
        }
        for &v in &poly.faces[f] {
            let list = &mut normals[v as usize];
            if !list.iter().any(|m| m.dot(n) > 0.9999) {
                list.push(n);
            }
        }
    }
    let mut out = poly.clone();
    let inner: Vec<u32> = (0..nv)
        .map(|v| {
            out.positions
                .push(poly.positions[v] + offset(&normals[v], thickness));
            out.positions.len() as u32 - 1
        })
        .collect();
    let mut uses: HashMap<Edge, u32> = HashMap::new();
    for f in &poly.faces {
        for (a, b) in PolyMesh::face_edges(f) {
            *uses.entry(edge(a, b)).or_default() += 1;
        }
    }
    for f in &poly.faces {
        out.faces
            .push(f.iter().rev().map(|&v| inner[v as usize]).collect());
        for (a, b) in PolyMesh::face_edges(f) {
            if uses[&edge(a, b)] == 1 {
                out.faces
                    .push(vec![b, a, inner[a as usize], inner[b as usize]]);
            }
        }
    }
    Ok(out)
}

/// The move that puts a corner `t` behind each of its faces' planes.
fn offset(normals: &[Vec3], t: f32) -> Vec3 {
    match normals {
        [] => Vec3::ZERO,
        [n] => -*n * t,
        [n1, n2] => {
            // In the plane of the two normals: o.n1 = o.n2 = -t.
            let c = n1.dot(*n2);
            let k = -t / (1.0 + c);
            (*n1 + *n2) * k
        }
        many => {
            let a = many.iter().fold(glam::Mat3::ZERO, |a, n| {
                a + glam::Mat3::from_cols(*n * n.x, *n * n.y, *n * n.z)
            });
            let b = many.iter().fold(Vec3::ZERO, |b, n| b - *n * t);
            let size = (a.x_axis.x + a.y_axis.y + a.z_axis.z) / 3.0;
            let a = if a.determinant() > 1e-3 * size.powi(3) {
                a
            } else {
                // Nearly flat around this corner: lean on the average.
                a + glam::Mat3::IDENTITY * (0.05 * size)
            };
            a.inverse() * b
        }
    }
}

/// Sets one coordinate of every selected point, e.g. to line them up on
/// a plane (`at z 0`) or put one point exactly somewhere.
pub fn set_coordinate(poly: &PolyMesh, sel: &Selection, axis: usize, value: f32) -> Done {
    let points = sel.point_set(poly);
    if points.is_empty() {
        return Err("Select points to place first".into());
    }
    let mut out = poly.clone();
    for &v in &points {
        out.positions[v as usize][axis] = value;
    }
    Ok((out, sel.clone()))
}

/// The edge loop through an edge: straight on through each corner that
/// has four edges, both ways, until it closes or ends.
pub fn edge_loop(poly: &PolyMesh, start: Edge) -> BTreeSet<Edge> {
    let by_edge = faces_by_edge(poly);
    let mut at: HashMap<u32, Vec<Edge>> = HashMap::new();
    for &e in by_edge.keys() {
        at.entry(e.0).or_default().push(e);
        at.entry(e.1).or_default().push(e);
    }
    let shares_face = |x: &Edge, y: &Edge| {
        let fx = by_edge.get(x).map_or(&[][..], |v| &v[..]);
        let fy = by_edge.get(y).map_or(&[][..], |v| &v[..]);
        fx.iter().any(|f| fy.contains(f))
    };
    let mut found = BTreeSet::from([start]);
    for first in [start.1, start.0] {
        let (mut e, mut v) = (start, first);
        loop {
            let edges = &at[&v];
            if edges.len() != 4 {
                break;
            }
            let Some(&next) = edges.iter().find(|n| **n != e && !shares_face(n, &e)) else {
                break;
            };
            if !found.insert(next) {
                break;
            }
            v = if next.0 == v { next.1 } else { next.0 };
            e = next;
        }
    }
    found
}

/// The ring of four-sided faces across an edge.
pub fn face_loop(poly: &PolyMesh, across: Edge) -> BTreeSet<usize> {
    ring(poly, &faces_by_edge(poly), BTreeSet::from([across]))
        .map(|(_, faces)| faces.into_keys().collect())
        .unwrap_or_default()
}

/// Selects one step further out (`grow`) or in.
pub fn grow(poly: &PolyMesh, sel: &Selection, grow: bool) -> Selection {
    let points = sel.point_set(poly);
    let mut near: HashMap<u32, BTreeSet<u32>> = HashMap::new();
    for (a, b) in poly.edges() {
        near.entry(a).or_default().insert(b);
        near.entry(b).or_default().insert(a);
    }
    let mut next = Selection::new(Elem::Point);
    next.points = if grow {
        points
            .iter()
            .flat_map(|v| near.get(v).into_iter().flatten().chain([v]))
            .copied()
            .collect()
    } else {
        points
            .iter()
            .filter(|v| {
                near.get(v)
                    .is_none_or(|n| n.iter().all(|u| points.contains(u)))
            })
            .copied()
            .collect()
    };
    if sel.mode == Elem::Face && !grow {
        // Faces at the edge of the selection go.
        let keep: BTreeSet<usize> = sel
            .faces
            .iter()
            .copied()
            .filter(|&f| poly.faces[f].iter().all(|v| next.points.contains(v)))
            .collect();
        let mut s = Selection::new(Elem::Face);
        s.faces = keep;
        return s;
    }
    next.set_mode(sel.mode, poly);
    next
}

/// A mirror plane: symmetry modeling keeps one side and shows the other
/// as its reflection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mirror {
    pub point: Vec3,
    /// Points to the side that's kept.
    pub normal: Vec3,
}

impl Mirror {
    pub fn distance(&self, p: Vec3) -> f32 {
        (p - self.point).dot(self.normal)
    }

    pub fn reflect(&self, p: Vec3) -> Vec3 {
        p - 2.0 * self.distance(p) * self.normal
    }

    /// Moves the plane with its object.
    pub fn transform(&self, m: Mat4) -> Mirror {
        let normal = m.inverse().transpose().transform_vector3(self.normal);
        Mirror {
            point: m.transform_point3(self.point),
            normal: normal.try_normalize().unwrap_or(self.normal),
        }
    }

    /// How close to the plane counts as on it.
    fn tolerance(poly: &PolyMesh) -> f32 {
        let (lo, hi) = poly.positions.iter().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(lo, hi), &p| (lo.min(p), hi.max(p)),
        );
        ((hi - lo).max_element().max(0.0)) * 1e-5 + 1e-5
    }
}

/// The whole shape from its half and a mirror: corners on the plane are
/// shared, faces lying flat on the plane (inside) are dropped. Also gives
/// which face of the half each face came from.
pub fn mirrored(poly: &PolyMesh, m: &Mirror) -> (PolyMesh, Vec<u32>) {
    let eps = Mirror::tolerance(poly);
    let mut out = PolyMesh::default();
    let mut on = vec![false; poly.positions.len()];
    for (i, &p) in poly.positions.iter().enumerate() {
        let d = m.distance(p);
        on[i] = d.abs() <= eps;
        out.positions.push(if on[i] { p - d * m.normal } else { p });
    }
    let other: Vec<u32> = (0..poly.positions.len())
        .map(|i| {
            if on[i] {
                i as u32
            } else {
                out.positions.push(m.reflect(poly.positions[i]));
                out.positions.len() as u32 - 1
            }
        })
        .collect();
    let mut from = Vec::with_capacity(poly.faces.len() * 2);
    let kept: Vec<usize> = (0..poly.faces.len())
        .filter(|&f| !poly.faces[f].iter().all(|&v| on[v as usize]))
        .collect();
    for &f in &kept {
        out.faces.push(poly.faces[f].clone());
        from.push(f as u32);
    }
    for &f in &kept {
        out.faces.push(
            poly.faces[f]
                .iter()
                .rev()
                .map(|&v| other[v as usize])
                .collect(),
        );
        from.push(f as u32);
    }
    (out, from)
}

/// Cuts along a plane and keeps the side the normal points to. The cut is
/// left open (`fill` closes it). Corners already on the plane stay.
pub fn bisect(poly: &PolyMesh, m: &Mirror) -> PolyMesh {
    let eps = Mirror::tolerance(poly);
    let d: Vec<f32> = poly
        .positions
        .iter()
        .map(|&p| {
            let d = m.distance(p);
            if d.abs() <= eps {
                0.0
            } else {
                d
            }
        })
        .collect();
    let mut out = poly.clone();
    for (i, p) in out.positions.iter_mut().enumerate() {
        if d[i] == 0.0 {
            *p -= m.distance(*p) * m.normal;
        }
    }
    let mut crossing: HashMap<Edge, u32> = HashMap::new();
    let mut faces = Vec::with_capacity(poly.faces.len());
    for f in &poly.faces {
        if f.iter().all(|&v| d[v as usize] <= 0.0) {
            continue;
        }
        let mut g = Vec::with_capacity(f.len() + 2);
        for (a, b) in PolyMesh::face_edges(f) {
            let (da, db) = (d[a as usize], d[b as usize]);
            if da >= 0.0 {
                g.push(a);
            }
            if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
                let v = *crossing.entry(edge(a, b)).or_insert_with(|| {
                    let (pa, pb) = (poly.positions[a as usize], poly.positions[b as usize]);
                    out.positions.push(pa.lerp(pb, da / (da - db)));
                    out.positions.len() as u32 - 1
                });
                g.push(v);
            }
        }
        if g.len() >= 3 {
            faces.push(g);
        }
    }
    out.faces = faces;
    out.compact();
    out
}

/// Copies the selected faces as a separate piece; the copy is selected.
pub fn duplicate(poly: &PolyMesh, sel: &Selection) -> Done {
    let faces = sel.face_set(poly);
    if faces.is_empty() {
        return Err("Select faces to duplicate".into());
    }
    let mut out = poly.clone();
    let mut copy: HashMap<u32, u32> = HashMap::new();
    let mut next = Selection::new(Elem::Face);
    for &f in &faces {
        let face = poly.faces[f]
            .iter()
            .map(|&v| {
                *copy.entry(v).or_insert_with(|| {
                    out.positions.push(poly.positions[v as usize]);
                    out.positions.len() as u32 - 1
                })
            })
            .collect();
        out.faces.push(face);
        next.faces.insert(out.faces.len() - 1);
    }
    next.set_mode(sel.mode, &out);
    Ok((out, next))
}

/// Flips the selected points across their middle. Faces wholly inside
/// the selection are turned round so they still face out.
pub fn mirror_points(poly: &PolyMesh, sel: &Selection, axis: usize) -> Done {
    let points = sel.point_set(poly);
    if points.is_empty() {
        return Err("Select something to mirror".into());
    }
    let ps: Vec<Vec3> = points.iter().map(|&v| poly.positions[v as usize]).collect();
    let lo = ps.iter().fold(Vec3::splat(f32::MAX), |a, &p| a.min(p));
    let hi = ps.iter().fold(Vec3::splat(f32::MIN), |a, &p| a.max(p));
    let c = (lo + hi) / 2.0;
    let mut scale = Vec3::ONE;
    scale[axis] = -1.0;
    let m = Mat4::from_translation(c) * Mat4::from_scale(scale) * Mat4::from_translation(-c);
    let mut out = transform_points(poly, &points, m);
    for f in &mut out.faces {
        if f.iter().all(|v| points.contains(v)) {
            f.reverse();
        }
    }
    Ok((out, sel.clone()))
}

/// Edges where the faces either side meet at more than `degrees`.
pub fn sharp_edges(poly: &PolyMesh, degrees: f32) -> BTreeSet<Edge> {
    let cos = degrees.to_radians().cos();
    faces_by_edge(poly)
        .into_iter()
        .filter(|(_, f)| f.len() == 2 && poly.normal(f[0]).dot(poly.normal(f[1])) < cos)
        .map(|(e, _)| e)
        .collect()
}

/// Bevels edges: each becomes a strip `width` mm in from it on both
/// faces, flat (one segment) or rounded in `segments` steps. Where
/// bevelled edges meet, the corner gets a cap. Selects the new faces.
pub fn bevel(poly: &PolyMesh, edges: &BTreeSet<Edge>, width: f32, segments: u32) -> Done {
    if width.is_nan() || width <= 0.0 {
        return Err("Bevel needs a width above 0".into());
    }
    let segments = segments.clamp(1, 32);
    let by_edge = faces_by_edge(poly);
    let sel: BTreeSet<Edge> = edges
        .iter()
        .copied()
        .filter(|e| by_edge.get(e).is_some_and(|f| f.len() == 2))
        .collect();
    if sel.is_empty() {
        return Err("Select edges to bevel (each between two faces)".into());
    }
    let is_sel = |a: u32, b: u32| sel.contains(&edge(a, b));
    let touched: BTreeSet<u32> = sel.iter().flat_map(|&(a, b)| [a, b]).collect();
    let pos = |i: u32| poly.positions[i as usize];
    // Each face's corner at a point: the points before and after it.
    let corner = |f: usize, v: u32| -> (u32, u32) {
        let face = &poly.faces[f];
        let i = face.iter().position(|&x| x == v).unwrap_or(0);
        let n = face.len();
        (face[(i + n - 1) % n], face[(i + 1) % n])
    };
    // (point, the point before it) and (point, the point after it) to face.
    let mut by_prev: HashMap<(u32, u32), usize> = HashMap::new();
    let mut by_next: HashMap<(u32, u32), usize> = HashMap::new();
    let mut first: BTreeMap<u32, usize> = BTreeMap::new();
    for (fi, f) in poly.faces.iter().enumerate() {
        let n = f.len();
        for (i, &v) in f.iter().enumerate() {
            if touched.contains(&v) {
                by_prev.insert((v, f[(i + n - 1) % n]), fi);
                by_next.insert((v, f[(i + 1) % n]), fi);
                first.entry(v).or_insert(fi);
            }
        }
    }
    // The faces round each point, in order (each one's next edge is the
    // following one's previous edge), and whether they close up.
    let mut fans: BTreeMap<u32, (Vec<usize>, bool)> = BTreeMap::new();
    for (&v, &start) in &first {
        let mut f = start;
        let mut closed = false;
        let mut steps = 0;
        while let Some(&g) = by_next.get(&(v, corner(f, v).0)) {
            if g == start || steps > 64 {
                closed = true;
                break;
            }
            f = g;
            steps += 1;
        }
        let begin = if closed { start } else { f };
        let mut fan = vec![begin];
        let mut f = begin;
        while let Some(&g) = by_prev.get(&(v, corner(f, v).1)) {
            if g == begin || fan.contains(&g) {
                break;
            }
            fan.push(g);
            f = g;
        }
        fans.insert(v, (fan, closed));
    }
    let mut out = poly.clone();
    let push = |out: &mut PolyMesh, p: Vec3| {
        out.positions.push(p);
        (out.positions.len() - 1) as u32
    };
    // Where the strips start on each face: along unselected edges, or
    // in from both edges where two bevelled edges meet.
    let mut along: BTreeMap<(u32, u32), Vec<f32>> = BTreeMap::new();
    let mut inner: HashMap<(usize, u32), u32> = HashMap::new();
    for (&v, (fan, _)) in &fans {
        for &f in fan {
            let (prev, next) = corner(f, v);
            let d1 = (pos(prev) - pos(v)).normalize_or_zero();
            let d2 = (pos(next) - pos(v)).normalize_or_zero();
            let reach = width / d1.cross(d2).length().max(0.1);
            match (is_sel(prev, v), is_sel(v, next)) {
                (true, true) => {
                    let p = push(&mut out, pos(v) + (d1 + d2) * reach);
                    inner.insert((f, v), p);
                }
                (true, false) => along.entry((v, next)).or_default().push(reach),
                (false, true) => along.entry((v, prev)).or_default().push(reach),
                (false, false) => {
                    along.entry((v, prev)).or_default();
                    along.entry((v, next)).or_default();
                }
            }
        }
    }
    let mut slid: HashMap<(u32, u32), u32> = HashMap::new();
    for ((v, u), reach) in along {
        let to = pos(u) - pos(v);
        let most = to.length() * if touched.contains(&u) { 0.49 } else { 0.98 };
        let d = if reach.is_empty() {
            width
        } else {
            reach.iter().sum::<f32>() / reach.len() as f32
        };
        let p = push(&mut out, pos(v) + to.normalize_or_zero() * d.min(most));
        slid.insert((v, u), p);
    }
    let points_of = |f: usize, v: u32| -> Vec<u32> {
        let (prev, next) = corner(f, v);
        match (is_sel(prev, v), is_sel(v, next)) {
            (true, true) => vec![inner[&(f, v)]],
            (true, false) => vec![slid[&(v, next)]],
            (false, true) => vec![slid[&(v, prev)]],
            (false, false) => vec![slid[&(v, prev)], slid[&(v, next)]],
        }
    };
    // The profile across a strip's end, from one face's point to the
    // other's: straight, or a round.
    let mut arcs: HashMap<(u32, u32, u32), Vec<u32>> = HashMap::new();
    let mut arc = |out: &mut PolyMesh, v: u32, x: u32, a: u32, b: u32, bend: f32| -> Vec<u32> {
        let key = (v, a.min(b), a.max(b));
        let chain = arcs.entry(key).or_insert_with(|| {
            let (pa, pb) = (out.positions[key.1 as usize], out.positions[key.2 as usize]);
            // The control point: on the edge (v to x), level with the ends.
            let along = (pos(x) - pos(v)).normalize_or_zero();
            let c = pos(v) + along * ((pa + pb) / 2.0 - pos(v)).dot(along);
            let w = (bend / 2.0).cos();
            let mut chain = vec![key.1];
            for k in 1..segments {
                let t = k as f32 / segments as f32;
                let (u0, u1, u2) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t) * w, t * t);
                let p = (pa * u0 + c * u1 + pb * u2) / (u0 + u1 + u2);
                out.positions.push(p);
                chain.push((out.positions.len() - 1) as u32);
            }
            chain.push(key.2);
            chain
        });
        let mut chain = chain.clone();
        if chain[0] != a {
            chain.reverse();
        }
        chain
    };
    let bend = |f: usize, g: usize| poly.normal(f).dot(poly.normal(g)).clamp(-1.0, 1.0).acos();
    // Faces lose their bevelled corners.
    let mut faces: Vec<Vec<u32>> = Vec::new();
    for (f, corners) in poly.faces.iter().enumerate() {
        let mut face = Vec::new();
        for &v in corners {
            if fans.contains_key(&v) {
                face.extend(points_of(f, v));
            } else {
                face.push(v);
            }
        }
        face.dedup();
        while face.len() > 1 && face.first() == face.last() {
            face.pop();
        }
        faces.push(face);
    }
    let mut made = BTreeSet::new();
    // A strip along each edge.
    for &(a, b) in &sel {
        let (Some(&f1), Some(&f2)) = (by_prev.get(&(b, a)), by_prev.get(&(a, b))) else {
            continue;
        };
        let bent = bend(f1, f2);
        let at_a = arc(
            &mut out,
            a,
            b,
            points_of(f1, a)[0],
            points_of(f2, a)[0],
            bent,
        );
        let at_b = arc(
            &mut out,
            b,
            a,
            points_of(f1, b)[0],
            points_of(f2, b)[0],
            bent,
        );
        for k in 0..at_a.len() - 1 {
            made.insert(faces.len());
            faces.push(vec![at_b[k], at_a[k], at_a[k + 1], at_b[k + 1]]);
        }
    }
    // A cap where bevelled edges meet.
    for (&v, (fan, closed)) in &fans {
        if !closed {
            continue;
        }
        let mut cap = Vec::new();
        // Round three bevelled edges: their three ends, whole.
        let mut sides = Vec::new();
        for (i, &f) in fan.iter().enumerate() {
            let g = fan[(i + 1) % fan.len()];
            let mine = points_of(f, v);
            cap.extend(&mine);
            let x = corner(f, v).1;
            if is_sel(v, x) {
                let theirs = points_of(g, v)[0];
                let chain = arc(&mut out, v, x, *mine.last().unwrap(), theirs, bend(f, g));
                cap.extend(&chain[1..chain.len() - 1]);
                sides.push(chain);
            }
        }
        cap.dedup();
        while cap.len() > 1 && cap.first() == cap.last() {
            cap.pop();
        }
        let unique: BTreeSet<u32> = cap.iter().copied().collect();
        if cap.len() < 3 || unique.len() != cap.len() {
            continue;
        }
        // Round the fan is clockwise from outside.
        cap.reverse();
        let at = |i: &u32| out.positions[*i as usize];
        let mid = cap.iter().map(at).sum::<Vec3>() / cap.len() as f32;
        let n = out.normal_of(&cap);
        let flat = cap
            .iter()
            .all(|i| (at(i) - mid).dot(n).abs() < 1e-3 * width);
        if segments == 1 || flat {
            made.insert(faces.len());
            faces.push(cap);
            continue;
        }
        // Rounded: a dome round the corner's inner centre.
        let normals: Vec<Vec3> = fan.iter().map(|&f| poly.normal(f)).collect();
        let inner = pos(v) + offset(&normals, width);
        let radius = cap.iter().map(|i| at(i).distance(inner)).sum::<f32>() / cap.len() as f32;
        let on_dome = |p: Vec3| inner + (p - inner).normalize_or_zero() * radius;
        let mut dome = Vec::new();
        if fan.len() == 3 && sides.len() == 3 && cap.len() == 3 * segments as usize {
            // A triangle of rows, from the first end to the far corner.
            let n = segments as usize;
            let (ab, bc, ca) = (&sides[0], &sides[1], &sides[2]);
            let mut rows = vec![ab.clone()];
            for k in 1..n {
                let (first, last) = (ca[n - k], bc[k]);
                let (pf, pl) = (out.positions[first as usize], out.positions[last as usize]);
                let mut row = vec![first];
                for j in 1..n - k {
                    let t = j as f32 / (n - k) as f32;
                    row.push(push(&mut out, on_dome(pf.lerp(pl, t))));
                }
                row.push(last);
                rows.push(row);
            }
            rows.push(vec![bc[n]]);
            for k in 0..n {
                let (a, b) = (&rows[k], &rows[k + 1]);
                for j in 0..a.len() - 1 {
                    dome.push(vec![a[j + 1], a[j], b[j]]);
                    if j + 1 < b.len() {
                        dome.push(vec![a[j + 1], b[j], b[j + 1]]);
                    }
                }
            }
        } else {
            // Any other corner: triangles to a point in the middle.
            let mid = cap.iter().map(at).sum::<Vec3>() / cap.len() as f32;
            let c = push(&mut out, on_dome(mid));
            for i in 0..cap.len() {
                dome.push(vec![cap[i], cap[(i + 1) % cap.len()], c]);
            }
        }
        for face in dome {
            made.insert(faces.len());
            faces.push(face);
        }
    }
    out.faces = faces;
    out.compact();
    let mut next = Selection::new(Elem::Face);
    next.faces = made;
    Ok((out, next))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::cuboid;

    fn faces(poly: &PolyMesh, list: &[usize]) -> Selection {
        let mut s = Selection::new(Elem::Face);
        s.faces = list.iter().copied().collect();
        let _ = poly;
        s
    }

    /// The face pointing most along `dir`.
    fn face_towards(poly: &PolyMesh, dir: Vec3) -> usize {
        (0..poly.faces.len())
            .max_by(|&a, &b| poly.normal(a).dot(dir).total_cmp(&poly.normal(b).dot(dir)))
            .unwrap()
    }

    fn check(poly: &PolyMesh, volume: f32) {
        let m = poly.triangulate();
        assert_eq!(m.open_edges(), 0, "not watertight");
        assert!(
            (m.volume() - volume).abs() < 1e-3,
            "volume {} not {volume}",
            m.volume()
        );
    }

    #[test]
    fn selections_convert() {
        let p = cuboid(Vec3::ONE);
        let top = face_towards(&p, Vec3::Z);
        let mut s = faces(&p, &[top]);
        s.set_mode(Elem::Point, &p);
        assert_eq!(s.points.len(), 4);
        s.set_mode(Elem::Edge, &p);
        assert_eq!(s.edges.len(), 4);
        s.set_mode(Elem::Face, &p);
        assert_eq!(s.faces, [top].into());
        s.toggle_all(&p);
        assert_eq!(s.count(), 6);
        s.toggle_all(&p);
        assert!(s.is_empty());
    }

    #[test]
    fn extruding_the_top_makes_it_taller() {
        let p = cuboid(Vec3::new(2.0, 3.0, 4.0));
        let top = face_towards(&p, Vec3::Z);
        let (out, sel, normal) = extrude(&p, &faces(&p, &[top])).unwrap();
        assert!(normal.unwrap().abs_diff_eq(Vec3::Z, 1e-5));
        assert_eq!(out.faces.len(), 10);
        let moved = transform_points(
            &out,
            &sel.point_set(&out),
            Mat4::from_translation(Vec3::Z * 5.0),
        );
        check(&moved, 2.0 * 3.0 * 9.0);
    }

    #[test]
    fn extruding_an_edge_grows_a_face() {
        let p = crate::shapes::plane(10.0, 10.0);
        let mut s = Selection::new(Elem::Edge);
        let e = *p.edges().iter().next().unwrap();
        s.edges.insert(e);
        let (out, sel, normal) = extrude(&p, &s).unwrap();
        assert!(normal.is_none());
        assert_eq!(out.faces.len(), 2);
        assert_eq!(sel.edges.len(), 1);
    }

    #[test]
    fn inset_then_extrude_down_makes_a_pocket() {
        let p = cuboid(Vec3::splat(10.0));
        let top = face_towards(&p, Vec3::Z);
        let (p, sel) = inset(&p, &faces(&p, &[top]), 2.0).unwrap();
        assert_eq!(p.faces.len(), 10);
        let inner = sel.point_set(&p);
        let xs: Vec<f32> = inner.iter().map(|&v| p.positions[v as usize].x).collect();
        assert!(xs.iter().all(|x| (x.abs() - 3.0).abs() < 1e-4), "{xs:?}");
        check(&p, 1000.0);
        let (p, sel, _) = extrude(&p, &sel).unwrap();
        let p = transform_points(
            &p,
            &sel.point_set(&p),
            Mat4::from_translation(Vec3::Z * -4.0),
        );
        check(&p, 1000.0 - 6.0 * 6.0 * 4.0);
    }

    #[test]
    fn insets_never_turn_inside_out() {
        let p = cuboid(Vec3::splat(10.0));
        let top = face_towards(&p, Vec3::Z);
        let (p, _) = inset(&p, &faces(&p, &[top]), 50.0).unwrap();
        check(&p, 1000.0);
    }

    #[test]
    fn loop_cut_goes_all_the_way_round() {
        let p = cuboid(Vec3::splat(10.0));
        // A vertical edge: the cut runs round the sides.
        let e = *p
            .edges()
            .iter()
            .find(|&&(a, b)| {
                let d = p.positions[a as usize] - p.positions[b as usize];
                d.x == 0.0 && d.y == 0.0
            })
            .unwrap();
        let mut s = Selection::new(Elem::Edge);
        s.edges.insert(e);
        let (out, sel) = loop_cut(&p, &s, 1).unwrap();
        assert_eq!(out.faces.len(), 10);
        assert_eq!(out.positions.len(), 12);
        assert_eq!(sel.edges.len(), 4);
        assert!(sel
            .point_set(&out)
            .iter()
            .all(|&v| (out.positions[v as usize].z - 5.0).abs() < 1e-5));
        check(&out, 1000.0);
        let (out, _) = loop_cut(&p, &s, 3).unwrap();
        assert_eq!(out.faces.len(), 6 + 4 * 3);
        check(&out, 1000.0);
    }

    #[test]
    fn loop_cuts_stop_at_caps_without_gaps() {
        let p = crate::shapes::cylinder(10.0, 10.0, 20.0, 8);
        // A rim edge: the cut crosses one side face, between the caps.
        let rim = *p
            .edges()
            .iter()
            .find(|&&(a, b)| p.positions[a as usize].z == 0.0 && p.positions[b as usize].z == 0.0)
            .unwrap();
        let mut s = Selection::new(Elem::Edge);
        s.edges.insert(rim);
        let (out, _) = loop_cut(&p, &s, 1).unwrap();
        assert_eq!(out.triangulate().open_edges(), 0);
    }

    #[test]
    fn knife_splits_a_face() {
        let p = cuboid(Vec3::splat(10.0));
        let top = face_towards(&p, Vec3::Z);
        let f = &p.faces[top];
        let mut s = Selection::new(Elem::Point);
        s.points = [f[0], f[2]].into();
        let (out, sel) = knife(&p, &s).unwrap();
        assert_eq!(out.faces.len(), 7);
        assert_eq!(sel.edges.len(), 1);
        check(&out, 1000.0);
        // Two opposite edges: a cut through their middles.
        let mut s = Selection::new(Elem::Edge);
        s.edges = [edge(f[0], f[1]), edge(f[2], f[3])].into();
        let (out, _) = knife(&p, &s).unwrap();
        assert_eq!(out.faces.len(), 7);
        check(&out, 1000.0);
    }

    #[test]
    fn merging_a_top_into_a_point_makes_a_pyramid() {
        let p = cuboid(Vec3::splat(10.0));
        let top = face_towards(&p, Vec3::Z);
        let (out, sel) = merge(&p, &faces(&p, &[top])).unwrap();
        assert_eq!(out.positions.len(), 5);
        assert_eq!(out.faces.len(), 5);
        assert!(sel.is_empty() || sel.mode == Elem::Face);
        check(&out, 1000.0 / 3.0);
    }

    #[test]
    fn welding_joins_close_corners() {
        let mut p = cuboid(Vec3::ONE);
        // Split one corner off, a hair away.
        let v = p.faces[0][0];
        p.positions
            .push(p.positions[v as usize] + Vec3::splat(0.001));
        let copy = p.positions.len() as u32 - 1;
        p.faces[0][0] = copy;
        assert!(p.triangulate().open_edges() > 0);
        let (out, gone) = weld(&p, 0.01);
        assert_eq!(gone, 1);
        check(&out, 1.0);
    }

    #[test]
    fn filling_closes_a_hole() {
        let p = cuboid(Vec3::splat(10.0));
        let top = face_towards(&p, Vec3::Z);
        let (open, _) = delete(&p, &faces(&p, &[top])).unwrap();
        assert!(open.triangulate().open_edges() > 0);
        let (closed, sel) = fill(&open, &Selection::new(Elem::Face)).unwrap();
        assert_eq!(sel.faces.len(), 1);
        check(&closed, 1000.0);
    }

    #[test]
    fn three_points_make_a_face() {
        let p = cuboid(Vec3::splat(10.0));
        let top = face_towards(&p, Vec3::Z);
        let f = p.faces[top].clone();
        let (open, _) = delete(&p, &faces(&p, &[top])).unwrap();
        // Corners keep their numbers here (all still used).
        let mut s = Selection::new(Elem::Point);
        s.points = [f[0], f[1], f[2]].into();
        let (out, _) = fill(&open, &s).unwrap();
        let n = out.normal(out.faces.len() - 1);
        assert!(n.z > 0.99, "{n}");
    }

    #[test]
    fn bridging_makes_a_hole_through() {
        let p = cuboid(Vec3::splat(10.0));
        let (top, bottom) = (face_towards(&p, Vec3::Z), face_towards(&p, -Vec3::Z));
        let (p, sel) = inset(&p, &faces(&p, &[top, bottom]), 3.0).unwrap();
        let (out, sel) = bridge(&p, &sel).unwrap();
        assert_eq!(sel.faces.len(), 4);
        check(&out, 1000.0 - 4.0 * 4.0 * 10.0);
    }

    #[test]
    fn subdividing() {
        let p = cuboid(Vec3::splat(10.0));
        let flat = subdivide(&p, false);
        assert_eq!(flat.faces.len(), 24);
        check(&flat, 1000.0);
        let round = subdivide(&p, true);
        assert_eq!(round.faces.len(), 24);
        let m = round.triangulate();
        assert_eq!(m.open_edges(), 0);
        assert!(m.volume() < 1000.0 && m.volume() > 300.0);
        // An open plane keeps its outline straight.
        let plane = subdivide(&crate::shapes::plane(10.0, 10.0), true);
        assert_eq!(plane.faces.len(), 4);
    }

    #[test]
    fn deleting_and_flipping() {
        let p = cuboid(Vec3::ONE);
        let mut s = Selection::new(Elem::Point);
        s.points.insert(0);
        let (out, _) = delete(&p, &s).unwrap();
        assert_eq!(out.faces.len(), 3);
        assert_eq!(out.positions.len(), 7);
        let all: BTreeSet<usize> = (0..6).collect();
        assert!(flip(&p, &all).triangulate().volume() < 0.0);
    }

    #[test]
    fn relaxing_keeps_open_edges() {
        let p = subdivide(&crate::shapes::plane(10.0, 10.0), false);
        let all: BTreeSet<u32> = (0..p.positions.len() as u32).collect();
        let out = relax(&p, &all, 3);
        assert_eq!(out.positions, p.positions);
    }

    #[test]
    fn half_a_box_mirrors_back_into_a_whole_one() {
        let p = cuboid(Vec3::new(20.0, 10.0, 10.0));
        let m = Mirror {
            point: Vec3::ZERO,
            normal: Vec3::X,
        };
        let half = bisect(&p, &m);
        assert!(half.positions.iter().all(|p| p.x >= -1e-5));
        assert!(half.triangulate().open_edges() > 0);
        let (whole, from) = mirrored(&half, &m);
        assert_eq!(from.len(), whole.faces.len());
        check(&whole, 2000.0);
        // Filling the cut instead makes a closed half.
        let (closed, _) = fill(&half, &Selection::new(Elem::Face)).unwrap();
        check(&closed, 1000.0);
        // A cap on the plane is inside the whole, so it's dropped.
        let (whole, _) = mirrored(&closed, &m);
        check(&whole, 2000.0);
    }

    #[test]
    fn bisecting_at_an_angle() {
        let p = cuboid(Vec3::splat(10.0));
        let m = Mirror {
            point: Vec3::new(0.0, 0.0, 5.0),
            normal: Vec3::new(1.0, 0.0, 1.0).normalize(),
        };
        let (closed, _) = fill(&bisect(&p, &m), &Selection::new(Elem::Face)).unwrap();
        // A slanted plane through the middle keeps half.
        check(&closed, 500.0);
    }

    #[test]
    fn duplicating_and_mirroring_faces() {
        let p = cuboid(Vec3::splat(10.0));
        let all: Vec<usize> = (0..6).collect();
        let (out, sel) = duplicate(&p, &faces(&p, &all)).unwrap();
        assert_eq!(out.faces.len(), 12);
        assert_eq!(out.positions.len(), 16);
        assert_eq!(sel.faces.len(), 6);
        let (flipped, _) = mirror_points(&out, &sel, 0).unwrap();
        check(&flipped, 2000.0);
    }

    #[test]
    fn mirror_planes_move_with_their_object() {
        let m = Mirror {
            point: Vec3::ZERO,
            normal: Vec3::X,
        };
        let moved = m.transform(Mat4::from_translation(Vec3::X * 5.0));
        assert!((moved.distance(Vec3::X * 5.0)).abs() < 1e-5);
        let turned = m.transform(Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2));
        assert!(turned.normal.abs_diff_eq(Vec3::Y, 1e-5));
    }

    #[test]
    fn shelling_an_open_box_makes_walls() {
        let p = cuboid(Vec3::new(20.0, 20.0, 10.0));
        let top = face_towards(&p, Vec3::Z);
        let (open, _) = delete(&p, &faces(&p, &[top])).unwrap();
        let case = shell(&open, 2.0).unwrap();
        // Outside 20 x 20 x 10, inside 16 x 16 x 8.
        check(&case, 4000.0 - 16.0 * 16.0 * 8.0);
        // A closed box goes hollow.
        let hollow = shell(&p, 1.0).unwrap();
        let m = hollow.triangulate();
        assert_eq!(m.open_edges(), 0);
        assert!((m.volume() - (4000.0 - 18.0 * 18.0 * 8.0)).abs() < 1e-2);
    }

    #[test]
    fn loops_and_rings() {
        // A box cut round twice: three rings of four side faces.
        let p = cuboid(Vec3::splat(10.0));
        let vertical = *p
            .edges()
            .iter()
            .find(|&&(a, b)| {
                let d = p.positions[a as usize] - p.positions[b as usize];
                d.x == 0.0 && d.y == 0.0
            })
            .unwrap();
        let mut s = Selection::new(Elem::Edge);
        s.edges.insert(vertical);
        let (p, cut) = loop_cut(&p, &s, 2).unwrap();
        let one = *cut.edges.iter().next().unwrap();
        let lp = edge_loop(&p, one);
        assert_eq!(lp.len(), 4);
        let z = p.positions[one.0 as usize].z;
        assert!(lp
            .iter()
            .all(|&(a, b)| p.positions[a as usize].z == z && p.positions[b as usize].z == z));
        assert_eq!(face_loop(&p, one).len(), 8);
        // Growing a face takes in its neighbours; shrinking goes back.
        let mut f = Selection::new(Elem::Point);
        f.points.insert(one.0);
        let g = grow(&p, &f, true);
        assert!(g.points.len() > 1);
        assert_eq!(grow(&p, &g, false).points.len(), 1);
    }

    #[test]
    fn placing_points_exactly() {
        let p = cuboid(Vec3::splat(10.0));
        let top = face_towards(&p, Vec3::Z);
        let (out, _) = set_coordinate(&p, &faces(&p, &[top]), 2, 25.0).unwrap();
        check(&out, 2500.0);
    }
    #[test]
    fn bevelling_edges() {
        let p = cuboid(Vec3::splat(10.0));
        let top = face_towards(&p, Vec3::Z);
        let front = face_towards(&p, -Vec3::Y);
        let shared: BTreeSet<Edge> = PolyMesh::face_edges(&p.faces[top])
            .map(|(a, b)| edge(a, b))
            .filter(|e| PolyMesh::face_edges(&p.faces[front]).any(|(a, b)| edge(a, b) == *e))
            .collect();
        assert_eq!(shared.len(), 1);
        // One edge, flat: a 1 mm triangle off along 10 mm.
        let (one, made) = bevel(&p, &shared, 1.0, 1).unwrap();
        check(&one, 1000.0 - 0.5 * 10.0);
        assert_eq!(made.faces.len(), 1);
        // Rounded: close to a quarter round.
        let (round, made) = bevel(&p, &shared, 1.0, 8).unwrap();
        assert_eq!(made.faces.len(), 8 + 2);
        let m = round.triangulate();
        assert_eq!(m.open_edges(), 0);
        let want = 1000.0 - (1.0 - std::f32::consts::FRAC_PI_4) * 10.0;
        assert!((m.volume() - want).abs() < 0.1, "{}", m.volume());
        // Every edge: 6 faces, 12 strips, 8 corner caps.
        let all = sharp_edges(&p, 30.0);
        assert_eq!(all.len(), 12);
        let (chamfered, made) = bevel(&p, &all, 1.0, 1).unwrap();
        assert_eq!(chamfered.faces.len(), 26);
        assert_eq!(made.faces.len(), 20);
        let m = chamfered.triangulate();
        assert_eq!(m.open_edges(), 0);
        assert_eq!(m.size(), Vec3::splat(10.0));
        // 12 prisms of 0.5 x 8, and a little more at the 8 corners.
        assert!(m.volume() < 1000.0 - 48.0 && m.volume() > 1000.0 - 60.0);
        let (rounded, _) = bevel(&p, &all, 2.0, 4).unwrap();
        let m = rounded.triangulate();
        assert_eq!(m.open_edges(), 0);
        let (lo, hi) = m.bounds().unwrap();
        let middle = (lo + hi) / 2.0;
        for f in 0..rounded.faces.len() {
            let c = rounded.centre(f) - middle;
            assert!(rounded.normal(f).dot(c) > 0.0, "face {f} points in");
            // Still convex: nothing sticks out past any face.
            let (n, at) = (rounded.normal(f), rounded.centre(f));
            for p in &rounded.positions {
                assert!((*p - at).dot(n) < 1e-3, "{p} sticks out past face {f}");
            }
        }
        // A box rounded 2 mm all over is about 907.7; 4 steps cut a little.
        assert!(m.volume() > 895.0 && m.volume() < 907.7, "{}", m.volume());
    }

    #[test]
    fn bevelling_with_symmetry() {
        // Half a box, open down the middle: bevel its top front edge.
        let p = cuboid(Vec3::new(20.0, 10.0, 10.0));
        let m = Mirror {
            point: Vec3::ZERO,
            normal: Vec3::X,
        };
        let half = bisect(&p, &m);
        let top = face_towards(&half, Vec3::Z);
        let front = face_towards(&half, -Vec3::Y);
        let shared: BTreeSet<Edge> = PolyMesh::face_edges(&half.faces[top])
            .map(|(a, b)| edge(a, b))
            .filter(|e| PolyMesh::face_edges(&half.faces[front]).any(|(a, b)| edge(a, b) == *e))
            .collect();
        let (out, _) = bevel(&half, &shared, 1.0, 1).unwrap();
        let (whole, _) = mirrored(&out, &m);
        check(&whole, 2000.0 - 0.5 * 20.0);
    }
}
