//! Saving and reopening a scene. A saved scene is a normal 3MF file, so
//! slicers open it too, with tres-diez's own data inside: the editable
//! faces (not just triangles), names, references, symmetry, the canvas and
//! the units it was worked in.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::edit::Mirror;
use crate::formats::threemf;
use crate::poly::PolyMesh;
use crate::scene::{Object, Scene};

/// Where tres-diez's data sits inside the 3MF file.
const DATA_PATH: &str = "Metadata/tres-diez.json";
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
pub struct SceneFile {
    pub version: u32,
    pub canvas: [f32; 3],
    /// The units it was worked in (lengths are always mm).
    #[serde(default)]
    pub units: Option<crate::units::Unit>,
    pub objects: Vec<ObjectFile>,
}

#[derive(Serialize, Deserialize)]
pub struct ObjectFile {
    pub name: String,
    #[serde(default)]
    pub reference: bool,
    #[serde(default = "yes")]
    pub visible: bool,
    /// The mirror plane: a point on it, and its direction.
    #[serde(default)]
    pub symmetry: Option<([f32; 3], [f32; 3])>,
    pub positions: Vec<[f32; 3]>,
    pub faces: Vec<Vec<u32>>,
}

fn yes() -> bool {
    true
}

impl SceneFile {
    pub fn from_scene(scene: &Scene, canvas: Vec3) -> SceneFile {
        SceneFile {
            version: VERSION,
            canvas: canvas.into(),
            units: Some(crate::units::current()),
            objects: scene
                .objects
                .iter()
                .map(|o| ObjectFile {
                    name: o.name.clone(),
                    reference: o.reference,
                    visible: o.visible,
                    symmetry: o.symmetry.map(|m| (m.point.into(), m.normal.into())),
                    positions: o.poly.positions.iter().map(|&p| p.into()).collect(),
                    faces: o.poly.faces.clone(),
                })
                .collect(),
        }
    }

    /// The objects, checked so a damaged file can't crash the app.
    pub fn objects(&self) -> Result<Vec<Object>, String> {
        self.objects
            .iter()
            .map(|f| {
                let n = f.positions.len() as u32;
                if f.faces.iter().flatten().any(|&v| v >= n) {
                    return Err(format!("{}: a face uses a corner that isn't there", f.name));
                }
                let poly = PolyMesh {
                    positions: f.positions.iter().map(|&p| Vec3::from(p)).collect(),
                    faces: f.faces.iter().filter(|f| f.len() >= 3).cloned().collect(),
                };
                let mut o = Object::new(f.name.clone(), PolyMesh::default());
                o.reference = f.reference;
                o.visible = f.visible;
                o.symmetry = f.symmetry.map(|(p, n)| Mirror {
                    point: p.into(),
                    normal: Vec3::from(n).try_normalize().unwrap_or(Vec3::X),
                });
                o.set_poly(poly);
                Ok(o)
            })
            .collect()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Result<SceneFile, String> {
        let file: SceneFile =
            serde_json::from_str(text).map_err(|e| format!("The saved scene is damaged: {e}"))?;
        if file.version > VERSION {
            return Err("This scene was saved by a newer tres-diez; update to open it".into());
        }
        Ok(file)
    }

    /// A 3MF file: the exportable parts for slicers, and the whole scene
    /// for tres-diez.
    pub fn to_3mf(&self, scene: &Scene) -> Result<Vec<u8>, String> {
        threemf::write_with(&scene.exportable(), &[(DATA_PATH, &self.to_json())])
    }

    /// A scene saved by tres-diez, if this 3MF file holds one.
    pub fn from_3mf(bytes: &[u8]) -> Option<Result<SceneFile, String>> {
        threemf::read_extra(bytes, DATA_PATH).map(|t: String| SceneFile::from_json(&t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenes_round_trip_through_3mf() {
        let mut scene = Scene::default();
        scene.add("Case", crate::shapes::cuboid(Vec3::splat(10.0)));
        scene.add("Drone", crate::shapes::cuboid(Vec3::ONE));
        scene.objects[1].reference = true;
        scene.objects[0].set_symmetry(Some(Mirror {
            point: Vec3::ZERO,
            normal: Vec3::X,
        }));
        let file = SceneFile::from_scene(&scene, Vec3::new(100.0, 120.0, 90.0));
        let bytes = file.to_3mf(&scene).unwrap();

        // Slicers see the part, not the reference.
        let parts = crate::formats::import("x.3mf", &bytes).unwrap();
        assert_eq!(parts.len(), 1);
        assert!((parts[0].mesh.volume() - 1000.0).abs() < 0.1);

        let back = SceneFile::from_3mf(&bytes).unwrap().unwrap();
        assert_eq!(back.canvas, [100.0, 120.0, 90.0]);
        let objects = back.objects().unwrap();
        assert_eq!(objects.len(), 2);
        assert_eq!(objects[0].poly.faces, scene.objects[0].poly.faces);
        assert!(objects[0].symmetry.is_some());
        assert!(objects[1].reference);
        assert!((objects[0].mesh.volume() - 1000.0).abs() < 0.1);
    }

    #[test]
    fn plain_3mf_files_have_no_scene() {
        let parts = vec![crate::formats::Part {
            name: "a".into(),
            mesh: crate::mesh::unit_cube(),
        }];
        let bytes = threemf::write(&parts).unwrap();
        assert!(SceneFile::from_3mf(&bytes).is_none());
    }

    #[test]
    fn damaged_scenes_are_refused() {
        assert!(SceneFile::from_json("{").is_err());
        let bad = r#"{"version":1,"canvas":[1,1,1],"objects":[{"name":"x","positions":[[0,0,0]],"faces":[[0,1,2]]}]}"#;
        assert!(SceneFile::from_json(bad).unwrap().objects().is_err());
    }
}
