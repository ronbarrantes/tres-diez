//! 3MF: a zip holding an XML model, with units, named objects and their
//! placement on the bed. What modern slicers save and like best.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{Cursor, Read, Write};

use glam::{Mat4, Vec3, Vec4};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use super::Part;
use crate::mesh::Mesh;

const MODEL_PATH: &str = "3D/3dmodel.model";

#[derive(Default)]
struct Object {
    name: String,
    mesh: Mesh,
    /// Other objects this one is made of, each placed by a transform.
    components: Vec<(u32, Mat4)>,
}

pub fn read(bytes: &[u8], file_name: &str) -> Result<Vec<Part>, String> {
    let not_3mf = |_| "This doesn't look like a 3MF file".to_string();
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(not_3mf)?;
    let path = model_path(&mut zip);
    let mut xml = String::new();
    zip.by_name(&path)
        .map_err(|_| format!("This 3MF file has no model ({path})"))?
        .read_to_string(&mut xml)
        .map_err(|_| "This 3MF file is damaged".to_string())?;
    parse_model(&xml, file_name)
}

/// Where the model is: named in `_rels/.rels`, usually `3D/3dmodel.model`.
fn model_path(zip: &mut zip::ZipArchive<Cursor<&[u8]>>) -> String {
    let mut rels = String::new();
    if let Ok(mut f) = zip.by_name("_rels/.rels") {
        let _ = f.read_to_string(&mut rels);
    }
    let mut reader = Reader::from_str(&rels);
    while let Ok(event) = reader.read_event() {
        match event {
            Event::Empty(e) | Event::Start(e) if e.local_name().as_ref() == "Relationship" => {
                let kind = attr(&e, "Type").unwrap_or_default();
                if kind.ends_with("/3dmodel") {
                    if let Some(target) = attr(&e, "Target") {
                        return target.trim_start_matches('/').to_string();
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if zip.by_name(MODEL_PATH).is_ok() {
        return MODEL_PATH.into();
    }
    zip.file_names()
        .find(|n| n.ends_with(".model"))
        .unwrap_or(MODEL_PATH)
        .to_string()
}

fn attr(e: &BytesStart, name: &str) -> Option<String> {
    let a = e
        .attributes()
        .flatten()
        .find(|a| a.key.local_name().as_ref() == name)?;
    let raw: &str = &a.value;
    Some(
        quick_xml::escape::unescape(raw)
            .map(|s| s.into_owned())
            .unwrap_or_else(|_| raw.to_string()),
    )
}

fn num(e: &BytesStart, name: &str) -> Result<f32, String> {
    attr(e, name)
        .and_then(|v| v.trim().parse().ok())
        .ok_or_else(|| "This 3MF file has a bad number in it".to_string())
}

fn index(e: &BytesStart, name: &str) -> Result<u32, String> {
    attr(e, name)
        .and_then(|v| v.trim().parse().ok())
        .ok_or_else(|| "This 3MF file has a bad index in it".to_string())
}

/// 3MF transforms are 12 numbers, rows of a 4 × 3 matrix applied to
/// [x y z 1] on the left.
fn transform(e: &BytesStart) -> Result<Mat4, String> {
    let Some(text) = attr(e, "transform") else {
        return Ok(Mat4::IDENTITY);
    };
    let m: Vec<f32> = text
        .split_whitespace()
        .map(|w| w.parse::<f32>())
        .collect::<Result<_, _>>()
        .map_err(|_| "This 3MF file has a bad transform".to_string())?;
    if m.len() != 12 {
        return Err("This 3MF file has a bad transform".into());
    }
    Ok(Mat4::from_cols(
        Vec4::new(m[0], m[1], m[2], 0.0),
        Vec4::new(m[3], m[4], m[5], 0.0),
        Vec4::new(m[6], m[7], m[8], 0.0),
        Vec4::new(m[9], m[10], m[11], 1.0),
    ))
}

fn unit_scale(unit: &str) -> f32 {
    match unit {
        "micron" => 0.001,
        "centimeter" => 10.0,
        "inch" => 25.4,
        "foot" => 304.8,
        "meter" => 1000.0,
        _ => 1.0, // millimeter, the default
    }
}

fn parse_model(xml: &str, file_name: &str) -> Result<Vec<Part>, String> {
    let mut reader = Reader::from_str(xml);
    let mut scale = 1.0;
    let mut objects: HashMap<u32, Object> = HashMap::new();
    let mut order: Vec<u32> = Vec::new();
    let mut current: Option<u32> = None;
    let mut items: Vec<(u32, Mat4)> = Vec::new();
    loop {
        let event = reader
            .read_event()
            .map_err(|e| format!("This 3MF file's model is damaged: {e}"))?;
        let (e, _empty) = match &event {
            Event::Start(e) => (e, false),
            Event::Empty(e) => (e, true),
            Event::End(e) => {
                if e.local_name().as_ref() == "object" {
                    current = None;
                }
                continue;
            }
            Event::Eof => break,
            _ => continue,
        };
        let object = current.and_then(|id| objects.get_mut(&id));
        match e.local_name().as_ref() {
            "model" => scale = unit_scale(&attr(e, "unit").unwrap_or_default()),
            "object" => {
                let id = index(e, "id")?;
                objects.insert(
                    id,
                    Object {
                        name: attr(e, "name").unwrap_or_default(),
                        ..Default::default()
                    },
                );
                order.push(id);
                current = Some(id);
            }
            "vertex" => {
                if let Some(o) = object {
                    o.mesh
                        .positions
                        .push(Vec3::new(num(e, "x")?, num(e, "y")?, num(e, "z")?));
                }
            }
            "triangle" => {
                if let Some(o) = object {
                    o.mesh
                        .triangles
                        .push([index(e, "v1")?, index(e, "v2")?, index(e, "v3")?]);
                }
            }
            "component" => {
                if let Some(o) = object {
                    o.components.push((index(e, "objectid")?, transform(e)?));
                }
            }
            "item" => items.push((index(e, "objectid")?, transform(e)?)),
            _ => {}
        }
    }
    for o in objects.values() {
        let n = o.mesh.positions.len() as u32;
        if o.mesh.triangles.iter().flatten().any(|&i| i >= n) {
            return Err("This 3MF file has a triangle pointing at a missing corner".into());
        }
    }
    // No build list: show every object as it is.
    if items.is_empty() {
        items = order.iter().map(|&id| (id, Mat4::IDENTITY)).collect();
    }
    let units = Mat4::from_scale(Vec3::splat(scale));
    let count = items.len();
    let mut parts = Vec::new();
    for (i, (id, m)) in items.into_iter().enumerate() {
        let mut mesh = Mesh::default();
        flatten(&objects, id, m, &mut mesh, 0)?;
        mesh.transform(units);
        // Weld again, so parts made of pieces are one clean mesh.
        let mesh = Mesh::from_triangles((0..mesh.triangles.len()).map(|t| mesh.corners(t)));
        let name = objects.get(&id).map(|o| o.name.clone()).unwrap_or_default();
        let name = match (name.is_empty(), count) {
            (false, _) => name,
            (true, 1) => file_name.to_string(),
            (true, _) => format!("{file_name} {}", i + 1),
        };
        parts.push(Part { name, mesh });
    }
    Ok(parts)
}

/// Puts an object, and every object it's made of, into one mesh.
fn flatten(
    objects: &HashMap<u32, Object>,
    id: u32,
    m: Mat4,
    out: &mut Mesh,
    depth: u32,
) -> Result<(), String> {
    if depth > 32 {
        return Err("This 3MF file has objects made of themselves".into());
    }
    let o = objects
        .get(&id)
        .ok_or_else(|| format!("This 3MF file refers to a missing object ({id})"))?;
    let mut mesh = o.mesh.clone();
    mesh.transform(m);
    out.append(&mesh);
    for &(child, cm) in &o.components {
        flatten(objects, child, m * cm, out, depth + 1)?;
    }
    Ok(())
}

pub fn write(parts: &[Part]) -> Result<Vec<u8>, String> {
    write_with(parts, &[])
}

/// A file inside a 3MF, if it's there (e.g. tres-diez's own scene data).
pub fn read_extra(bytes: &[u8], path: &str) -> Option<String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
    let mut text = String::new();
    zip.by_name(path).ok()?.read_to_string(&mut text).ok()?;
    Some(text)
}

/// A 3MF with extra files alongside the model; slicers ignore them.
pub fn write_with(parts: &[Part], extra: &[(&str, &str)]) -> Result<Vec<u8>, String> {
    let mut model = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <model unit=\"millimeter\" xml:lang=\"en-US\" \
         xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n\
         <metadata name=\"Application\">tres-diez</metadata>\n<resources>\n",
    );
    for (i, part) in parts.iter().enumerate() {
        let name = quick_xml::escape::escape(&part.name);
        let _ = writeln!(
            model,
            "<object id=\"{}\" name=\"{name}\" type=\"model\"><mesh><vertices>",
            i + 1
        );
        for p in &part.mesh.positions {
            let _ = writeln!(model, "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>", p.x, p.y, p.z);
        }
        model.push_str("</vertices><triangles>\n");
        for t in &part.mesh.triangles {
            let _ = writeln!(
                model,
                "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>",
                t[0], t[1], t[2]
            );
        }
        model.push_str("</triangles></mesh></object>\n");
    }
    model.push_str("</resources>\n<build>\n");
    for i in 0..parts.len() {
        let _ = writeln!(model, "<item objectid=\"{}\"/>", i + 1);
    }
    model.push_str("</build>\n</model>\n");

    let content_types = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
        <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
        <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
        <Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/>\
        </Types>\n";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" \
        Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/>\
        </Relationships>\n";

    let fail = |e: zip::result::ZipError| format!("Couldn't write the 3MF file: {e}");
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let files = [
        ("[Content_Types].xml", content_types),
        ("_rels/.rels", rels),
        (MODEL_PATH, model.as_str()),
    ];
    for &(path, text) in files.iter().chain(extra) {
        zip.start_file(path, options).map_err(fail)?;
        zip.write_all(text.as_bytes())
            .map_err(|e| format!("Couldn't write the 3MF file: {e}"))?;
    }
    Ok(zip.finish().map_err(fail)?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_components_and_build_transforms() {
        let xml = r#"<?xml version="1.0"?>
<model unit="centimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
 <resources>
  <object id="1" type="model"><mesh>
   <vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices>
   <triangles><triangle v1="0" v2="1" v3="2"/></triangles>
  </mesh></object>
  <object id="2" name="Pair &amp; more" type="model"><components>
   <component objectid="1"/>
   <component objectid="1" transform="1 0 0 0 1 0 0 0 1 5 0 0"/>
  </components></object>
 </resources>
 <build><item objectid="2" transform="1 0 0 0 1 0 0 0 1 0 0 2"/></build>
</model>"#;
        let parts = parse_model(xml, "f").unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].name, "Pair & more");
        let (lo, hi) = parts[0].mesh.bounds().unwrap();
        // Centimetres become millimetres; the item lifts it 2 cm.
        assert_eq!(lo, Vec3::new(0.0, 0.0, 20.0));
        assert_eq!(hi, Vec3::new(60.0, 10.0, 20.0));
        assert_eq!(parts[0].mesh.triangles.len(), 2);
    }

    #[test]
    fn missing_corner_is_an_error() {
        let xml = r#"<model><resources><object id="1"><mesh><vertices><vertex x="0" y="0" z="0"/></vertices>
            <triangles><triangle v1="0" v2="1" v3="2"/></triangles></mesh></object></resources></model>"#;
        assert!(parse_model(xml, "f").is_err());
    }
}
