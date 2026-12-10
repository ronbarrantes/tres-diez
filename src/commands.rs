//! The command line: everything can be typed, like AutoCAD. Sizes are in
//! millimetres and angles in degrees.

use crate::camera::View;
use crate::formats::Format;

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
    /// Put it on the bed: centred, resting on it.
    Drop,
    Reference,
    Hide,
    Delete,
    Select(String),
    Rename(String),
    Bed([f32; 3]),
    Undo,
    Redo,
    Help,
}

/// What each command does, for the help and for typos.
pub const LIST: &[(&str, &str)] = &[
    ("open", "open STL, 3MF or OBJ files (Ctrl+O)"),
    (
        "export [stl|3mf|obj]",
        "save the parts for a printer or another program (Ctrl+E)",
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
    ("drop", "put it on the bed, centred (B)"),
    ("ref", "make it a reference, or a part again (R)"),
    ("hide", "hide or show it (H)"),
    ("delete", "remove it (Delete)"),
    ("select drone", "select an object by name or number"),
    ("rename case", "rename the selected object"),
    ("bed 100 120 100", "set the printer's build size in mm"),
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
        "drop" | "bed" if rest.is_empty() => Command::Drop,
        "bed" => match numbers()?.as_slice() {
            [x, y, z] => Command::Bed([positive(*x)?, positive(*y)?, positive(*z)?]),
            _ => return Err("bed needs width depth height, e.g. bed 100 120 100".into()),
        },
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
        assert_eq!(parse("bed"), Ok(Command::Drop));
        assert_eq!(
            parse("bed 100 120 100"),
            Ok(Command::Bed([100.0, 120.0, 100.0]))
        );
        assert_eq!(
            parse("rename My Case"),
            Ok(Command::Rename("My Case".into()))
        );
        assert_eq!(parse("fix 31.5"), Ok(Command::Fix(31.5)));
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
