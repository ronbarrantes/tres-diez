//! The command line: everything can be typed, like AutoCAD. Sizes are in
//! millimetres and angles in degrees.

use crate::camera::View;
use crate::formats::Format;
use crate::shapes::Shape;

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
    Rename(String),
    Canvas([f32; 3]),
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
    ("open", "open STL, 3MF or OBJ files (Ctrl+O)"),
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
        "set the canvas size in mm, e.g. your printer's",
    ),
    ("undo / redo", "Ctrl+Z / Ctrl+Shift+Z"),
    ("help", "show keys and commands (F1)"),
];

pub fn parse(line: &str) -> Result<Command, String> {
    let lower = line.trim().to_lowercase();
    let mut words = lower.split_whitespace();
    let Some(verb) = words.next() else {
        return Err("Type a command, e.g. help".into());
    };
    let rest: Vec<&str> = words.collect();
    let numbers = || -> Result<Vec<f32>, String> {
        rest.iter()
            .map(|w| {
                w.trim_end_matches("mm")
                    .parse::<f32>()
                    .ok()
                    .filter(|n| n.is_finite())
                    .ok_or_else(|| format!("'{w}' isn't a number"))
            })
            .collect()
    };
    let one = |what: &str| -> Result<f32, String> {
        match numbers()?.as_slice() {
            [n] => Ok(*n),
            _ => Err(format!("{verb} needs one number: {what}")),
        }
    };
    let axis_and_number = |what: &str| -> Result<(Axis, f32), String> {
        let usage = || format!("{verb} needs an axis and a number, e.g. {what}");
        let [a, n] = rest.as_slice() else {
            return Err(usage());
        };
        let axis = Axis::parse(a).ok_or_else(usage)?;
        let n = n
            .trim_end_matches("mm")
            .parse::<f32>()
            .ok()
            .filter(|n| n.is_finite())
            .ok_or_else(usage)?;
        Ok((axis, n))
    };
    // The original text after the verb, for names.
    let text = || {
        let t = line.trim();
        t[t.find(char::is_whitespace).unwrap_or(t.len())..]
            .trim()
            .to_string()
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
        "export" | "save" | "e" => match rest.as_slice() {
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
            let (axis, n) = axis_and_number("size x 65")?;
            Command::Size(axis, positive(n)?)
        }
        "fix" | "calibrate" => Command::Fix(positive(one("the real size in mm, e.g. fix 31.5")?)?),
        "move" | "mv" => {
            if let Ok((axis, n)) = axis_and_number("move z 5") {
                let mut d = [0.0; 3];
                d[axis.index()] = n;
                Command::Move(d)
            } else {
                match numbers()?.as_slice() {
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
        "canvas" | "bed" => match numbers()?.as_slice() {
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
        | "plane" | "torus" | "ring" | "donut" => Command::Add(shape(verb, &numbers()?)?),
        "ref" | "reference" => Command::Reference,
        "hide" | "show" => Command::Hide,
        "delete" | "del" | "remove" | "rm" => Command::Delete,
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
        "undo" | "u" => Command::Undo,
        "redo" => Command::Redo,
        "help" | "?" => Command::Help,
        _ => return Err(format!("Don't know '{verb}'. Type help for the list.")),
    })
}

/// A starting shape from its name and numbers; missing numbers take the
/// default size.
fn shape(word: &str, n: &[f32]) -> Result<Shape, String> {
    let default = match word {
        "box" | "cube" | "cuboid" => Shape::DEFAULTS[0],
        "cylinder" | "cyl" | "tube" => Shape::DEFAULTS[1],
        "sphere" | "ball" => Shape::DEFAULTS[2],
        "cone" => Shape::DEFAULTS[3],
        "plane" => Shape::DEFAULTS[4],
        _ => Shape::DEFAULTS[5],
    };
    let usage = || format!("Try: {}", default.usage());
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
    fn explains_mistakes() {
        assert!(parse("scale").is_err());
        assert!(parse("scale -2").is_err());
        assert!(parse("scale lots").is_err());
        assert!(parse("export png").is_err());
        assert!(parse("wibble").unwrap_err().contains("help"));
        assert!(parse("").is_err());
    }
}
