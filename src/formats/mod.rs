//! Reading and writing 3D files. Everything inside the app is millimetres
//! with Z up; each format converts on the way in and out.

mod obj;
mod stl;
pub mod threemf;

use crate::mesh::Mesh;

/// One named shape read from, or written to, a file.
#[derive(Clone, Debug)]
pub struct Part {
    pub name: String,
    pub mesh: Mesh,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Stl,
    Obj,
    ThreeMf,
}

impl Format {
    pub const ALL: [Format; 3] = [Format::Stl, Format::ThreeMf, Format::Obj];

    pub fn extension(self) -> &'static str {
        match self {
            Format::Stl => "stl",
            Format::Obj => "obj",
            Format::ThreeMf => "3mf",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Format::Stl => "STL (3D printers)",
            Format::ThreeMf => "3MF (3D printers, keeps parts apart)",
            Format::Obj => "OBJ (Blender, ZBrush...)",
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn mime(self) -> &'static str {
        match self {
            Format::Stl => "model/stl",
            Format::Obj => "model/obj",
            Format::ThreeMf => "model/3mf",
        }
    }

    pub fn from_name(name: &str) -> Option<Format> {
        let ext = name.rsplit('.').next()?.to_ascii_lowercase();
        Format::ALL.into_iter().find(|f| f.extension() == ext)
    }
}

/// The file types the app can open, for file pickers.
pub const EXTENSIONS: [&str; 3] = ["stl", "3mf", "obj"];

/// Reads a file into parts. `name` is the file name, used for the type
/// and to name parts that have no name of their own.
pub fn import(name: &str, bytes: &[u8]) -> Result<Vec<Part>, String> {
    let format = Format::from_name(name)
        .ok_or_else(|| format!("{name}: can't open this kind of file (try STL, 3MF or OBJ)"))?;
    let stem = file_stem(name);
    let parts = match format {
        Format::Stl => vec![Part {
            name: stem.to_string(),
            mesh: stl::read(bytes)?,
        }],
        Format::Obj => obj::read(bytes, stem)?,
        Format::ThreeMf => threemf::read(bytes, stem)?,
    };
    let parts: Vec<Part> = parts.into_iter().filter(|p| !p.mesh.is_empty()).collect();
    if parts.is_empty() {
        return Err(format!("{name}: no shapes found in the file"));
    }
    Ok(parts)
}

/// Writes parts to a file of the given format.
pub fn export(format: Format, parts: &[Part]) -> Result<Vec<u8>, String> {
    match format {
        Format::Stl => {
            let mut all = Mesh::default();
            for p in parts {
                all.append(&p.mesh);
            }
            Ok(stl::write(&all))
        }
        Format::Obj => Ok(obj::write(parts)),
        Format::ThreeMf => threemf::write(parts),
    }
}

pub fn file_stem(name: &str) -> &str {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    base.rsplit_once('.').map_or(base, |(stem, _)| stem)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::unit_cube;

    fn round_trip(format: Format) -> Vec<Part> {
        let parts = vec![
            Part {
                name: "a".into(),
                mesh: unit_cube(),
            },
            Part {
                name: "b".into(),
                mesh: {
                    let mut m = unit_cube();
                    m.transform(glam::Mat4::from_translation(glam::Vec3::new(3.0, 0.0, 0.0)));
                    m
                },
            },
        ];
        let bytes = export(format, &parts).unwrap();
        import(&format!("test.{}", format.extension()), &bytes).unwrap()
    }

    #[test]
    fn every_format_round_trips() {
        for format in Format::ALL {
            let back = round_trip(format);
            let mut all = Mesh::default();
            for p in &back {
                all.append(&p.mesh);
                assert_eq!(p.mesh.open_edges(), 0, "{format:?}");
            }
            assert_eq!(all.triangles.len(), 24, "{format:?}");
            let (lo, hi) = all.bounds().unwrap();
            assert!(lo.abs_diff_eq(glam::Vec3::ZERO, 1e-5), "{format:?} {lo}");
            assert!(
                hi.abs_diff_eq(glam::Vec3::new(4.0, 1.0, 1.0), 1e-5),
                "{format:?} {hi}"
            );
            // Still solid, and not turned inside out.
            assert!((all.volume() - 2.0).abs() < 1e-4, "{format:?}");
        }
    }

    #[test]
    fn parts_keep_names_where_the_format_can() {
        for format in [Format::Obj, Format::ThreeMf] {
            let names: Vec<String> = round_trip(format).into_iter().map(|p| p.name).collect();
            assert_eq!(names, ["a", "b"], "{format:?}");
        }
    }

    #[test]
    fn names_and_types() {
        assert_eq!(file_stem("C:\\x\\Drone.v2.STL"), "Drone.v2");
        assert_eq!(Format::from_name("a.STL"), Some(Format::Stl));
        assert_eq!(Format::from_name("a.3mf"), Some(Format::ThreeMf));
        assert!(import("a.blend", b"").is_err());
    }
}
