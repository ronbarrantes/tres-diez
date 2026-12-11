//! The units lengths are shown and typed in. Inside, everything stays in
//! millimetres; only what's on screen and what's typed changes. Files
//! for printers are always millimetres.

use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    #[default]
    #[serde(rename = "mm")]
    Mm,
    #[serde(rename = "cm")]
    Cm,
    #[serde(rename = "in")]
    Inch,
}

impl Unit {
    pub const ALL: [Unit; 3] = [Unit::Mm, Unit::Cm, Unit::Inch];

    /// How many millimetres one of these is.
    pub fn mm(self) -> f32 {
        match self {
            Unit::Mm => 1.0,
            Unit::Cm => 10.0,
            Unit::Inch => 25.4,
        }
    }

    pub fn suffix(self) -> &'static str {
        match self {
            Unit::Mm => "mm",
            Unit::Cm => "cm",
            Unit::Inch => "in",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Unit::Mm => "Millimetres",
            Unit::Cm => "Centimetres",
            Unit::Inch => "Inches",
        }
    }

    /// Digits after the point: about a hundredth of a millimetre.
    pub fn decimals(self) -> usize {
        match self {
            Unit::Mm => 2,
            Unit::Cm | Unit::Inch => 3,
        }
    }

    /// The grid's spacing in mm.
    pub fn grid(self) -> f32 {
        match self {
            Unit::Inch => 25.4,
            _ => 10.0,
        }
    }

    /// A unit typed after a number: "5mm", "2cm", "1.5in", "1\"".
    pub fn parse(word: &str) -> Option<Unit> {
        match word {
            "mm" => Some(Unit::Mm),
            "cm" => Some(Unit::Cm),
            "in" | "inch" | "inches" | "\"" => Some(Unit::Inch),
            _ => None,
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// The unit lengths are shown and typed in right now.
pub fn current() -> Unit {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Unit::Cm,
        2 => Unit::Inch,
        _ => Unit::Mm,
    }
}

pub fn set(unit: Unit) {
    CURRENT.store(
        match unit {
            Unit::Mm => 0,
            Unit::Cm => 1,
            Unit::Inch => 2,
        },
        Ordering::Relaxed,
    );
}

/// A length in mm as a bare number in the current unit: "12.50".
pub fn num(mm: f32) -> String {
    let u = current();
    let v = mm / u.mm();
    // No "-0.00" for a hair below zero.
    let v = if v.abs() < 0.5 * 10f32.powi(-(u.decimals() as i32)) {
        0.0
    } else {
        v
    };
    format!("{v:.*}", u.decimals())
}

/// A length in mm in the current unit: "12.50 mm", "0.492 in".
pub fn len(mm: f32) -> String {
    format!("{} {}", num(mm), current().suffix())
}

/// The current unit's short name: "mm".
pub fn suffix() -> &'static str {
    current().suffix()
}

/// "20.00 × 10.00 × 5.00 mm"
pub fn dims(v: glam::Vec3) -> String {
    format!("{} × {} × {} {}", num(v.x), num(v.y), num(v.z), suffix())
}

/// "x 1.00, y 0.00, z 2.50 mm"
pub fn xyz(v: glam::Vec3) -> String {
    format!(
        "x {}, y {}, z {} {}",
        num(v.x),
        num(v.y),
        num(v.z),
        suffix()
    )
}

/// "100 × 120 × 100 mm", without needless zeros.
pub fn dims_short(v: glam::Vec3) -> String {
    let u = current();
    let n = |f: f32| {
        let s = format!("{:.2}", f / u.mm());
        let s = s.trim_end_matches('0').trim_end_matches('.');
        s.to_string()
    };
    format!("{} × {} × {} {}", n(v.x), n(v.y), n(v.z), u.suffix())
}

/// A volume in mm³ the way people say it: cm³, or in³ with inches.
pub fn volume(mm3: f32) -> String {
    match current() {
        Unit::Inch => format!("{:.3} in³", mm3 / 25.4f32.powi(3)),
        _ => format!("{:.2} cm³", mm3 / 1000.0),
    }
}

/// A typed length, with or without a unit after it, in mm. Without one
/// it's in `default`.
pub fn parse_length(word: &str, default: Unit) -> Option<f32> {
    let word = word.trim();
    let split = word
        .find(|c: char| c.is_ascii_alphabetic() || c == '"')
        .unwrap_or(word.len());
    let (number, unit) = word.split_at(split);
    let unit = if unit.is_empty() {
        default
    } else {
        Unit::parse(unit)?
    };
    let v = number.parse::<f32>().ok().filter(|v| v.is_finite())?;
    Some(v * unit.mm())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_lengths() {
        assert_eq!(parse_length("5", Unit::Mm), Some(5.0));
        assert_eq!(parse_length("5mm", Unit::Inch), Some(5.0));
        assert_eq!(parse_length("2cm", Unit::Mm), Some(20.0));
        assert_eq!(parse_length("1in", Unit::Mm), Some(25.4));
        assert_eq!(parse_length("1\"", Unit::Mm), Some(25.4));
        assert_eq!(parse_length("2", Unit::Inch), Some(50.8));
        assert_eq!(parse_length("-1.5cm", Unit::Mm), Some(-15.0));
        assert_eq!(parse_length("3km", Unit::Mm), None);
        assert_eq!(parse_length("x", Unit::Mm), None);
    }
}
