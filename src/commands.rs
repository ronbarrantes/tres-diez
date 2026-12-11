//! The command line: everything can be typed, like AutoCAD. Sizes are in
//! the chosen unit (or say one: 5mm, 2cm, 1in) and angles in degrees.

use crate::camera::View;
use crate::formats::Format;
use crate::shapes::Shape;
use crate::units::{parse_length, Unit};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub fn index(self) -> usize {
        self as usize
    }

    fn parse(word: &str) -> Option<Axis> {
        match word {
            "x" | "w" | "width" => Some(Axis::X),
            "y" | "d" | "depth" => Some(Axis::Y),
            "z" | "h" | "height" => Some(Axis::Z),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Open,
    Export(Option<Format>),
    View(View),
    Frame,
    Ortho,
    Measure,
    /// Scale the selected object by a factor.
    Scale(f32),
    /// Scale it evenly so its size along an axis becomes this many mm.
    Size(Axis, f32),
    /// Scale it so the last measurement becomes this many mm.
    Fix(f32),
    Move([f32; 3]),
    Rotate(Axis, f32),
    /// Put it on the canvas floor, in the middle.
    Drop,
    /// Add a starting shape.
    Add(Shape),
    Reference,
    Hide,
    Delete,
    Select(String),
    /// Join, subtract or overlap the selected object with another one (by
    /// name; empty: the only other part). The other one is used up.
    Combine(crate::boolean::Op, String),
    /// Cut the selected object in two across an axis, at a position
    /// (none: through its middle). Both halves are closed.
    Split(Axis, Option<f32>),
    Rename(String),
    Canvas([f32; 3]),
    /// Show and type lengths in mm, cm or inches.
    Units(Unit),
    /// Edit mode: points, edges and faces (Tab).
    Edit,
    /// Select everything in edit mode, or nothing (A).
    SelectAll,
    /// Extrude the selected faces or edges; with a number, exactly that far.
    Extrude(Option<f32>),
    /// Shrink the selected faces into themselves, with a ring around.
    Inset(Option<f32>),
    /// Bevel the selected edges (or every sharp edge): width in mm, and
    /// how many steps round. No width: with the pointer.
    Bevel(Option<f32>, u32),
    /// Loop cut across the selected edge, this many times.
    LoopCut(u32),
    Knife,
    Merge,
    /// Merge corners closer than this many mm.
    Weld(f32),
    Fill,
    Bridge,
    /// Cut every face in four, keeping the shape, this many times.
    Subdivide(u32),
    /// Cut every face in four and round it off, this many times.
    Smooth(u32),
    /// Even out the selected points.
    Relax(u32),
    Flip,
    /// Copy the selected object, or the selected faces, and move the copy.
    Duplicate,
    /// Flip the selected object (or selection) across its middle.
    Mirror(Axis),
    /// Model one half; the other follows. `None` makes both halves real.
    Symmetry(Option<Axis>),
    /// Copies in a row: how many in all, along which axis, how far apart
    /// (mm), each scaled by a factor and turned (degrees, around Z).
    Array {
        count: u32,
        axis: Axis,
        step: f32,
        scale: f32,
        turn: f32,
    },
    /// Walls this thick (mm), inward; negative goes outward.
    Shell(f32),
    /// Put things exactly: x, y and/or z.
    At([Option<f32>; 3]),
    /// Select whole loops through the selected edges or faces.
    Loop,
    /// Select one step further out, or in.
    Grow(bool),
    /// Save the scene; `true` asks where (save as).
    Save(bool),
    /// Start again with an empty scene.
    New,
    Undo,
    Redo,
    Help,
}

/// What each command does, for the help and for typos.
pub const LIST: &[(&str, &str)] = &[
    (
        "box 40 20 5",
        "add a box: width depth height (Shift+A for all shapes)",
    ),
    ("cylinder 10 20", "add a cylinder: diameter height [sides]"),
    ("sphere 20", "add a sphere: diameter [sides]"),
    ("cone 20 30", "add a cone: diameter height [sides]"),
    ("plane 40 40", "add a flat face: width depth"),
    (
        "torus 30 8",
        "add a ring: outer diameter, tube diameter [sides]",
    ),
    (
        "open",
        "open STL, 3MF or OBJ files, or a saved scene (Ctrl+O)",
    ),
    (
        "save / saveas",
        "save the scene as a 3MF file (Ctrl+S / Ctrl+Shift+S)",
    ),
    (
        "new",
        "start again with an empty scene (Ctrl+Z brings it back)",
    ),
    (
        "export [stl|3mf|obj]",
        "save for a slicer or another program (Ctrl+E)",
    ),
    (
        "view front|back|left|right|top|bottom|home",
        "look from a side (1 3 7, 9 flips, 0 home)",
    ),
    (
        "frame",
        "fit everything, or the selected object, in view (F)",
    ),
    ("ortho", "switch between flat and perspective view (5)"),
    ("measure", "click two points to measure between them (M)"),
    (
        "scale 25.4",
        "scale the selected object (25.4 turns inches into mm)",
    ),
    (
        "size x 65",
        "scale it evenly so it's 65 mm along X (or y, z)",
    ),
    ("fix 31.5", "scale it so the last measurement is 31.5 mm"),
    ("move 10 0 0", "move it by x y z mm (or: move z 5)"),
    ("rotate x 90", "turn it around an axis, in degrees"),
    ("drop", "put it on the floor, in the middle (B)"),
    ("ref", "make it a reference, or a part again (Shift+R)"),
    ("hide", "hide or show it (H)"),
    ("delete", "remove it (Delete)"),
    ("select drone", "select an object by name or number"),
    ("rename case", "rename the selected object"),
    (
        "canvas 100 120 100",
        "set the canvas size, e.g. your printer's",
    ),
    (
        "units in",
        "show and type lengths in mm, cm or in (5mm, 2cm, 1in work anywhere)",
    ),
    ("edit", "edit mode: points, edges, faces (Tab)"),
    ("all", "edit mode: select all, or nothing (A)"),
    (
        "extrude 5",
        "pull the selected faces out 5 mm (Shift+E: with the pointer)",
    ),
    (
        "inset 2",
        "shrink the selected faces 2 mm into themselves (Shift+I)",
    ),
    (
        "bevel 1 [4]",
        "bevel the selected edges 1 mm, rounded in 4 steps (Ctrl+B); outside edit mode, every sharp edge",
    ),
    ("round 2", "same as bevel 2 6: a smooth round"),
    (
        "join Cylinder",
        "join the selected object and Cylinder into one",
    ),
    (
        "subtract Cylinder",
        "cut Cylinder out of the selected object (a hole, a pocket)",
    ),
    (
        "overlap Cylinder",
        "keep only where the selected object and Cylinder overlap",
    ),
    (
        "split z 5",
        "cut the selected object in two at z 5, both halves closed (no number: the middle)",
    ),
    ("cut [2]", "loop cut across the selected edge, 2 times (L)"),
    ("knife", "cut a face between two points or edges (K)"),
    ("merge", "merge the selected points into one (Shift+M)"),
    ("weld 0.01", "merge points closer than 0.01 mm"),
    (
        "shell 1.6",
        "walls 1.6 mm thick, inward; selected faces become the opening",
    ),
    (
        "at z 0",
        "put it there: the selected points, or the object's middle (z: bottom)",
    ),
    (
        "loop",
        "edit mode: select whole loops (or double-click an edge)",
    ),
    (
        "grow / shrink",
        "edit mode: select a step further out or in (] [)",
    ),
    (
        "fill",
        "fill holes, or make a face through 3+ points (Shift+F)",
    ),
    (
        "bridge",
        "join two faces with a tube, e.g. a hole through (Shift+B)",
    ),
    ("subdivide [2]", "cut every face in four, same shape"),
    (
        "smooth [2]",
        "cut every face in four and round it off (Shift+S)",
    ),
    ("relax [3]", "even out the selected points"),
    ("flip", "turn the selected faces (or object) inside out"),
    (
        "duplicate",
        "copy the object or selected faces, then move it (Shift+D)",
    ),
    (
        "mirror x",
        "flip the object (or selection) across its middle",
    ),
    (
        "symmetry x",
        "model one half, the other follows (symmetry off: make it real)",
    ),
    (
        "array 10 x 12",
        "10 copies in a row, 12 mm apart along X [scale 0.95] [turn 10]",
    ),
    ("undo / redo", "Ctrl+Z / Ctrl+Shift+Z"),
    ("help", "show keys and commands (F1)"),
];

/// Lengths without a unit are in the unit chosen in the app.
pub fn parse(line: &str) -> Result<Command, String> {
    parse_in(line, crate::units::current())
}

/// Lengths without a unit are in `unit`; with one (5mm, 2cm, 1in) in that.
/// Commands always hold millimetres.
pub fn parse_in(line: &str, unit: Unit) -> Result<Command, String> {
    let lower = line.trim().to_lowercase();
    let mut words = lower.split_whitespace();
    let Some(verb) = words.next() else {
        return Err("Type a command, e.g. help".into());
    };
    let rest: Vec<&str> = words.collect();
    // A plain number: a factor, degrees, a count.
    let plain = |w: &str| -> Result<f32, String> {
        w.trim_end_matches('°')
            .parse::<f32>()
            .ok()
            .filter(|n| n.is_finite())
            .ok_or_else(|| format!("'{w}' isn't a number"))
    };
    // A length, in mm.
    let length = |w: &str| -> Result<f32, String> {
        parse_length(w, unit).ok_or_else(|| format!("'{w}' isn't a length: try 5, 5mm, 2cm or 1in"))
    };
    let numbers = || -> Result<Vec<f32>, String> { rest.iter().map(|w| plain(w)).collect() };
    let lengths = || -> Result<Vec<f32>, String> { rest.iter().map(|w| length(w)).collect() };
    let one = |what: &str| -> Result<f32, String> {
        match numbers()?.as_slice() {
            [n] => Ok(*n),
            _ => Err(format!("{verb} needs one number: {what}")),
        }
    };
    let one_length = |what: &str| -> Result<f32, String> {
        match lengths()?.as_slice() {
            [n] => Ok(*n),
            _ => Err(format!("{verb} needs one length: {what}")),
        }
    };
    let axis_and = |what: &str, convert: &dyn Fn(&str) -> Result<f32, String>| {
        let usage = || format!("{verb} needs an axis and a number, e.g. {what}");
        let [a, n] = rest.as_slice() else {
            return Err(usage());
        };
        let axis = Axis::parse(a).ok_or_else(usage)?;
        let n = convert(n).map_err(|_| usage())?;
        Ok((axis, n))
    };
    let axis_and_number = |what: &str| axis_and(what, &plain);
    let axis_and_length = |what: &str| axis_and(what, &length);
    // The original text after the verb, for names.
    let text = || {
        let t = line.trim();
        t[t.find(char::is_whitespace).unwrap_or(t.len())..]
            .trim()
            .to_string()
    };
    // An optional whole number, e.g. how many cuts.
    let count = |default: u32, max: u32| -> Result<u32, String> {
        match numbers()?.as_slice() {
            [] => Ok(default),
            [n] if n.fract() == 0.0 && *n >= 1.0 && *n <= max as f32 => Ok(*n as u32),
            _ => Err(format!("{verb} takes a whole number from 1 to {max}")),
        }
    };
    let positive = |n: f32| -> Result<f32, String> {
        if n > 0.0 {
            Ok(n)
        } else {
            Err("That needs to be more than 0".into())
        }
    };

    Ok(match verb {
        "open" | "import" | "o" => Command::Open,
        "save" | "s" => Command::Save(false),
        "saveas" => Command::Save(true),
        "new" | "clear" => Command::New,
        "export" | "e" => match rest.as_slice() {
            [] => Command::Export(None),
            [f] => Command::Export(Some(
                Format::from_name(&format!("x.{f}"))
                    .ok_or_else(|| format!("Can't export {f}: try stl, 3mf or obj"))?,
            )),
            _ => return Err("export takes one format: stl, 3mf or obj".into()),
        },
        "view" | "v" => {
            let [w] = rest.as_slice() else {
                return Err(
                    "view needs a side: front, back, left, right, top, bottom or home".into(),
                );
            };
            Command::View(View::parse(w).ok_or_else(|| format!("There's no '{w}' view"))?)
        }
        "front" | "back" | "left" | "right" | "top" | "bottom" | "home" | "iso" => {
            Command::View(View::parse(verb).unwrap())
        }
        "frame" | "f" | "fit" | "zoom" => Command::Frame,
        "ortho" | "persp" | "perspective" | "flat" => Command::Ortho,
        "measure" | "m" | "dist" | "distance" => Command::Measure,
        "scale" => Command::Scale(positive(one("e.g. scale 25.4")?)?),
        "size" => {
            let (axis, n) = axis_and_length("size x 65")?;
            Command::Size(axis, positive(n)?)
        }
        "fix" | "calibrate" => Command::Fix(positive(one_length("the real size, e.g. fix 31.5")?)?),
        "move" | "mv" => {
            if let Ok((axis, n)) = axis_and_length("move z 5") {
                let mut d = [0.0; 3];
                d[axis.index()] = n;
                Command::Move(d)
            } else {
                match lengths()?.as_slice() {
                    [x, y, z] => Command::Move([*x, *y, *z]),
                    [x, y] => Command::Move([*x, *y, 0.0]),
                    _ => return Err("move needs x y z, e.g. move 10 0 0, or move z 5".into()),
                }
            }
        }
        "rotate" | "rot" => {
            let (axis, n) = axis_and_number("rotate x 90")?;
            Command::Rotate(axis, n)
        }
        "drop" | "floor" => Command::Drop,
        "canvas" | "bed" => match lengths()?.as_slice() {
            [x, y, z] => Command::Canvas([positive(*x)?, positive(*y)?, positive(*z)?]),
            [x] => Command::Canvas([positive(*x)?; 3]),
            _ => return Err("canvas needs width depth height, e.g. canvas 100 120 100".into()),
        },
        "add" => {
            let Some((_, shape_line)) = lower.trim().split_once(char::is_whitespace) else {
                return Err("add what? box, cylinder, sphere, cone, plane or torus".into());
            };
            return parse(shape_line);
        }
        "box" | "cube" | "cuboid" | "cylinder" | "cyl" | "tube" | "sphere" | "ball" | "cone"
        | "plane" | "torus" | "ring" | "donut" => Command::Add(shape(verb, &rest, unit)?),
        "units" | "unit" => match rest.as_slice() {
            [u] => Command::Units(Unit::parse(u).ok_or("units can be mm, cm or in")?),
            _ => return Err("units needs mm, cm or in, e.g. units in".into()),
        },
        "ref" | "reference" => Command::Reference,
        "hide" | "show" => Command::Hide,
        "delete" | "del" | "remove" | "rm" => Command::Delete,
        "join" | "union" | "merge-with" => Command::Combine(crate::boolean::Op::Join, text()),
        "subtract" | "minus" | "difference" | "carve" | "drill" => {
            Command::Combine(crate::boolean::Op::Cut, text())
        }
        "overlap" | "intersect" | "common" => Command::Combine(crate::boolean::Op::Overlap, text()),
        "split" | "halve" | "slice" => match rest.as_slice() {
            [] => Command::Split(Axis::Z, None),
            [a] if Axis::parse(a).is_some() => Command::Split(Axis::parse(a).unwrap(), None),
            [n] => Command::Split(Axis::Z, Some(length(n)?)),
            [a, n] if Axis::parse(a).is_some() => {
                Command::Split(Axis::parse(a).unwrap(), Some(length(n)?))
            }
            _ => return Err("split takes an axis and where, e.g. split z 5".into()),
        },
        "select" | "sel" => {
            let name = text();
            if name.is_empty() {
                return Err("select needs a name or number".into());
            }
            Command::Select(name)
        }
        "rename" | "name" => {
            let name = text();
            if name.is_empty() {
                return Err("rename needs a new name".into());
            }
            Command::Rename(name)
        }
        "edit" | "tab" => Command::Edit,
        "all" | "selectall" | "none" => Command::SelectAll,
        "extrude" | "ex" => match lengths()?.as_slice() {
            [] => Command::Extrude(None),
            [n] => Command::Extrude(Some(*n)),
            _ => return Err("extrude takes one length: how far".into()),
        },
        "inset" => match lengths()?.as_slice() {
            [] => Command::Inset(None),
            [n] => Command::Inset(Some(positive(*n)?)),
            _ => return Err("inset takes one length: how far in".into()),
        },
        "bevel" | "chamfer" | "fillet" | "round" => {
            let steps = if verb == "round" || verb == "fillet" {
                6
            } else {
                1
            };
            let usage = "bevel takes a width, then how many steps (1 to 32)";
            match rest.as_slice() {
                [] => Command::Bevel(None, steps),
                [w] => Command::Bevel(Some(positive(length(w)?)?), steps),
                [w, n] => match plain(n) {
                    Ok(n) if n.fract() == 0.0 && (1.0..=32.0).contains(&n) => {
                        Command::Bevel(Some(positive(length(w)?)?), n as u32)
                    }
                    _ => return Err(usage.into()),
                },
                _ => return Err(usage.into()),
            }
        }
        "cut" | "loopcut" => Command::LoopCut(count(1, 64)?),
        "loop" | "loops" => Command::Loop,
        "grow" | "more" => Command::Grow(true),
        "shrink" | "less" => Command::Grow(false),
        "shell" | "solidify" | "hollow" | "walls" => {
            let n = one_length("the wall thickness, e.g. shell 1.6")?;
            if n == 0.0 {
                return Err("The walls need some thickness".into());
            }
            Command::Shell(n)
        }
        "at" | "place" | "put" => {
            if let Ok((axis, n)) = axis_and_length("at z 0") {
                let mut at = [None; 3];
                at[axis.index()] = Some(n);
                Command::At(at)
            } else {
                match lengths()?.as_slice() {
                    [x, y, z] => Command::At([Some(*x), Some(*y), Some(*z)]),
                    _ => return Err("at needs x y z, or an axis: at 10 0 0, at z 0".into()),
                }
            }
        }
        "knife" | "connect" | "k" => Command::Knife,
        "merge" => Command::Merge,
        "weld" => match lengths()?.as_slice() {
            [] => Command::Weld(0.01),
            [n] => Command::Weld(positive(*n)?),
            _ => return Err("weld takes one length: how close".into()),
        },
        "fill" | "face" => Command::Fill,
        "bridge" => Command::Bridge,
        "subdivide" | "subdiv" | "divide" => Command::Subdivide(count(1, 4)?),
        "smooth" => Command::Smooth(count(1, 4)?),
        "relax" => Command::Relax(count(1, 100)?),
        "flip" => Command::Flip,
        "duplicate" | "dup" | "copy" => Command::Duplicate,
        "mirror" => {
            let [a] = rest.as_slice() else {
                return Err("mirror needs an axis: mirror x".into());
            };
            Command::Mirror(Axis::parse(a).ok_or("mirror needs an axis: x, y or z")?)
        }
        "symmetry" | "sym" => match rest.as_slice() {
            ["off" | "apply" | "none"] => Command::Symmetry(None),
            [a] => Command::Symmetry(Some(
                Axis::parse(a).ok_or("symmetry needs an axis (x, y, z) or off")?,
            )),
            [] => Command::Symmetry(Some(Axis::X)),
            _ => return Err("symmetry takes an axis or off: symmetry x".into()),
        },
        "array" => {
            let usage = || "Try: array 10 x 12, then optionally scale 0.95 and turn 10".to_string();
            let [n, a, step, more @ ..] = rest.as_slice() else {
                return Err(usage());
            };
            let num = |w: &str| plain(w).map_err(|_| usage());
            let count = num(n)?;
            if count.fract() != 0.0 || !(2.0..=500.0).contains(&count) {
                return Err("array makes 2 to 500 copies in all".into());
            }
            let axis = Axis::parse(a).ok_or_else(usage)?;
            let (mut scale, mut turn) = (1.0, 0.0);
            for pair in more.chunks(2) {
                match pair {
                    ["scale", v] => scale = positive(num(v)?)?,
                    ["turn" | "rotate", v] => turn = num(v)?,
                    _ => return Err(usage()),
                }
            }
            Command::Array {
                count: count as u32,
                axis,
                step: length(step).map_err(|_| usage())?,
                scale,
                turn,
            }
        }
        "undo" | "u" => Command::Undo,
        "redo" => Command::Redo,
        "help" | "?" => Command::Help,
        _ => return Err(format!("Don't know '{verb}'. Type help for the list.")),
    })
}

/// A starting shape from its name and numbers; missing numbers take the
/// default size.
fn shape(word: &str, words: &[&str], unit: Unit) -> Result<Shape, String> {
    let default = match word {
        "box" | "cube" | "cuboid" => Shape::DEFAULTS[0],
        "cylinder" | "cyl" | "tube" => Shape::DEFAULTS[1],
        "sphere" | "ball" => Shape::DEFAULTS[2],
        "cone" => Shape::DEFAULTS[3],
        "plane" => Shape::DEFAULTS[4],
        _ => Shape::DEFAULTS[5],
    };
    let usage = || format!("Try: {}", default.usage());
    // Which number is the count of sides; the rest are lengths.
    let sides_at = match default {
        Shape::Sphere(..) => Some(1),
        Shape::Cylinder(..) | Shape::Cone(..) | Shape::Torus(..) => Some(2),
        _ => None,
    };
    let n = words
        .iter()
        .enumerate()
        .map(|(i, w)| {
            if Some(i) == sides_at {
                w.parse::<f32>().ok().filter(|v| v.is_finite())
            } else {
                parse_length(w, unit)
            }
            .ok_or_else(|| format!("'{w}' isn't a number. {}", usage()))
        })
        .collect::<Result<Vec<f32>, String>>()?;
    if n.iter().any(|&v| v <= 0.0) {
        return Err(format!("Sizes need to be more than 0. {}", usage()));
    }
    let sides = |v: Option<&f32>, d: u32| -> Result<u32, String> {
        match v {
            None => Ok(d),
            Some(&v) if v.fract() == 0.0 && (3.0..=512.0).contains(&v) => Ok(v as u32),
            Some(_) => Err("Sides is a whole number from 3 to 512".into()),
        }
    };
    let at = |i: usize, d: f32| n.get(i).copied().unwrap_or(d);
    Ok(match default {
        Shape::Box(d) => match n.len() {
            // One number makes a cube.
            1 => Shape::Box(glam::Vec3::splat(n[0])),
            0 | 3 => Shape::Box(glam::Vec3::new(at(0, d.x), at(1, d.y), at(2, d.z))),
            _ => return Err(usage()),
        },
        Shape::Cylinder(d, h, s) if n.len() <= 3 => {
            Shape::Cylinder(at(0, d), at(1, h), sides(n.get(2), s)?)
        }
        Shape::Sphere(d, s) if n.len() <= 2 => Shape::Sphere(at(0, d), sides(n.get(1), s)?),
        Shape::Cone(d, h, s) if n.len() <= 3 => {
            Shape::Cone(at(0, d), at(1, h), sides(n.get(2), s)?)
        }
        Shape::Plane(w, d) if n.len() <= 2 => Shape::Plane(at(0, w), at(1, d)),
        Shape::Torus(d, t, s) if n.len() <= 3 => {
            let (d, t) = (at(0, d), at(1, t));
            if t >= d {
                return Err("The tube has to be thinner than the ring".into());
            }
            Shape::Torus(d, t, sides(n.get(2), s)?)
        }
        _ => return Err(usage()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_examples() {
        assert_eq!(parse("scale 25.4"), Ok(Command::Scale(25.4)));
        assert_eq!(parse("size x 65"), Ok(Command::Size(Axis::X, 65.0)));
        assert_eq!(parse("Size H 20mm"), Ok(Command::Size(Axis::Z, 20.0)));
        assert_eq!(parse("move 10 0 0"), Ok(Command::Move([10.0, 0.0, 0.0])));
        assert_eq!(parse("move z 5"), Ok(Command::Move([0.0, 0.0, 5.0])));
        assert_eq!(parse("rotate x 90"), Ok(Command::Rotate(Axis::X, 90.0)));
        assert_eq!(
            parse("export 3mf"),
            Ok(Command::Export(Some(Format::ThreeMf)))
        );
        assert_eq!(parse("view top"), Ok(Command::View(View::Top)));
        assert_eq!(parse("top"), Ok(Command::View(View::Top)));
        assert_eq!(parse("drop"), Ok(Command::Drop));
        assert_eq!(
            parse("bed 100 120 100"),
            Ok(Command::Canvas([100.0, 120.0, 100.0]))
        );
        assert_eq!(
            parse("rename My Case"),
            Ok(Command::Rename("My Case".into()))
        );
        assert_eq!(parse("fix 31.5"), Ok(Command::Fix(31.5)));
        assert_eq!(
            parse("box 40 20 5"),
            Ok(Command::Add(Shape::Box(glam::Vec3::new(40.0, 20.0, 5.0))))
        );
        assert_eq!(
            parse("cube 10"),
            Ok(Command::Add(Shape::Box(glam::Vec3::splat(10.0))))
        );
        assert_eq!(
            parse("add cylinder 10 20"),
            Ok(Command::Add(Shape::Cylinder(10.0, 20.0, 48)))
        );
        assert_eq!(
            parse("sphere 12 64"),
            Ok(Command::Add(Shape::Sphere(12.0, 64)))
        );
        assert_eq!(parse("cone"), Ok(Command::Add(Shape::DEFAULTS[3])));
        assert!(parse("sphere 12 3.5").is_err());
        assert!(parse("torus 10 20").is_err());
        assert!(parse("box 1 2").is_err());
    }

    #[test]
    fn parses_edit_tools() {
        assert_eq!(parse("extrude 5"), Ok(Command::Extrude(Some(5.0))));
        assert_eq!(parse("extrude -2"), Ok(Command::Extrude(Some(-2.0))));
        assert_eq!(parse("extrude"), Ok(Command::Extrude(None)));
        assert_eq!(parse("inset 1.5"), Ok(Command::Inset(Some(1.5))));
        assert_eq!(parse("cut"), Ok(Command::LoopCut(1)));
        assert_eq!(parse("cut 3"), Ok(Command::LoopCut(3)));
        assert!(parse("cut 1.5").is_err());
        assert_eq!(parse("weld"), Ok(Command::Weld(0.01)));
        assert_eq!(parse("smooth 2"), Ok(Command::Smooth(2)));
        assert!(parse("smooth 9").is_err());
        assert_eq!(parse("edit"), Ok(Command::Edit));
        assert_eq!(parse("mirror y"), Ok(Command::Mirror(Axis::Y)));
        assert_eq!(parse("symmetry x"), Ok(Command::Symmetry(Some(Axis::X))));
        assert_eq!(parse("symmetry off"), Ok(Command::Symmetry(None)));
        assert_eq!(
            parse("array 10 x 12 scale 0.95 turn 5"),
            Ok(Command::Array {
                count: 10,
                axis: Axis::X,
                step: 12.0,
                scale: 0.95,
                turn: 5.0
            })
        );
        assert!(parse("array 1 x 12").is_err());
        assert_eq!(parse("shell 1.6"), Ok(Command::Shell(1.6)));
        assert_eq!(parse("bevel 1"), Ok(Command::Bevel(Some(1.0), 1)));
        assert_eq!(parse("bevel 0.5 4"), Ok(Command::Bevel(Some(0.5), 4)));
        assert_eq!(parse("round 2"), Ok(Command::Bevel(Some(2.0), 6)));
        use crate::boolean::Op;
        assert_eq!(
            parse("subtract Cylinder 2"),
            Ok(Command::Combine(Op::Cut, "Cylinder 2".into()))
        );
        assert_eq!(parse("join"), Ok(Command::Combine(Op::Join, String::new())));
        assert_eq!(parse("split"), Ok(Command::Split(Axis::Z, None)));
        assert_eq!(parse("split x 2.5"), Ok(Command::Split(Axis::X, Some(2.5))));
        assert_eq!(parse("split 4"), Ok(Command::Split(Axis::Z, Some(4.0))));
        assert_eq!(parse("bevel"), Ok(Command::Bevel(None, 1)));
        assert!(parse("bevel 1 0").is_err());
        assert_eq!(parse("at z 0"), Ok(Command::At([None, None, Some(0.0)])));
        assert_eq!(
            parse("at 1 2 3"),
            Ok(Command::At([Some(1.0), Some(2.0), Some(3.0)]))
        );
        assert_eq!(parse("loop"), Ok(Command::Loop));
        assert!(parse("array 5 x 12 scale").is_err());
    }

    #[test]
    fn lengths_take_units() {
        let inch = |l: &str| parse_in(l, Unit::Inch).unwrap();
        assert_eq!(inch("move x 1"), Command::Move([25.4, 0.0, 0.0]));
        assert_eq!(inch("move x 5mm"), Command::Move([5.0, 0.0, 0.0]));
        assert_eq!(parse("size z 2cm").unwrap(), Command::Size(Axis::Z, 20.0));
        // Sides stay a count; angles and factors have no unit.
        assert_eq!(
            inch("cylinder 1 2 32"),
            Command::Add(Shape::Cylinder(25.4, 50.8, 32))
        );
        assert_eq!(inch("rotate z 90"), Command::Rotate(Axis::Z, 90.0));
        assert_eq!(inch("scale 2"), Command::Scale(2.0));
        assert_eq!(inch("bevel 0.1 4"), Command::Bevel(Some(2.54), 4));
        assert_eq!(parse("units in").unwrap(), Command::Units(Unit::Inch));
        assert!(parse("move x 3km").is_err());
    }

    #[test]
    fn explains_mistakes() {
        assert!(parse("scale").is_err());
        assert!(parse("scale -2").is_err());
        assert!(parse("scale lots").is_err());
        assert!(parse("export png").is_err());
        assert!(parse("wibble").unwrap_err().contains("help"));
        assert!(parse("").is_err());
    }
}
