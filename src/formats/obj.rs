//! OBJ: text, shared corners, named objects, no units. Blender reads and
//! writes it with Y up, so it's turned to Z up on the way in and back on
//! the way out; a part made here lands the right way up in Blender.

use std::fmt::Write;

use glam::Vec3;

use super::Part;
use crate::mesh::Mesh;

/// OBJ (Y up) to the app (Z up).
fn from_y_up(v: Vec3) -> Vec3 {
    Vec3::new(v.x, -v.z, v.y)
}

fn to_y_up(v: Vec3) -> Vec3 {
    Vec3::new(v.x, v.z, -v.y)
}

pub fn read(bytes: &[u8], file_name: &str) -> Result<Vec<Part>, String> {
    let text = String::from_utf8_lossy(bytes);
    let mut positions: Vec<Vec3> = Vec::new();
    // Faces are gathered per object as loose triangles, then welded, so
    // each part only keeps the corners it uses.
    let mut parts: Vec<(String, Vec<[Vec3; 3]>)> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let bad = || format!("This OBJ file has a bad line {}: {}", n + 1, line.trim());
        let mut words = line.split_whitespace();
        match words.next() {
            Some("v") => {
                let mut f = words.map(|w| w.parse::<f32>());
                match (f.next(), f.next(), f.next()) {
                    (Some(Ok(x)), Some(Ok(y)), Some(Ok(z))) => {
                        positions.push(from_y_up(Vec3::new(x, y, z)))
                    }
                    _ => return Err(bad()),
                }
            }
            Some("o") | Some("g") => {
                let name = words.collect::<Vec<_>>().join(" ");
                // A new name only starts a new part once the last one has
                // faces; files often say "o" and then "g" for the same thing.
                match parts.last_mut() {
                    Some((last, faces)) if faces.is_empty() => *last = name,
                    _ => parts.push((name, Vec::new())),
                }
            }
            Some("f") => {
                let mut corners = Vec::new();
                for w in words {
                    // "7", "7/1", "7//3" or "7/1/3"; negative counts back.
                    let i: i64 = w
                        .split('/')
                        .next()
                        .unwrap_or("")
                        .parse()
                        .map_err(|_| bad())?;
                    let index = if i < 0 {
                        positions.len() as i64 + i
                    } else {
                        i - 1
                    };
                    corners.push(*positions.get(index as usize).ok_or_else(bad)?);
                }
                if corners.len() < 3 {
                    return Err(bad());
                }
                if parts.is_empty() {
                    parts.push((String::new(), Vec::new()));
                }
                let faces = &mut parts.last_mut().unwrap().1;
                // Polygons become a fan of triangles.
                for k in 1..corners.len() - 1 {
                    faces.push([corners[0], corners[k], corners[k + 1]]);
                }
            }
            _ => {}
        }
    }
    let count = parts.len();
    Ok(parts
        .into_iter()
        .enumerate()
        .map(|(i, (name, faces))| Part {
            name: match (name.is_empty(), count) {
                (false, _) => name,
                (true, 1) => file_name.to_string(),
                (true, _) => format!("{file_name} {}", i + 1),
            },
            mesh: Mesh::from_triangles(faces),
        })
        .collect())
}

pub fn write(parts: &[Part]) -> Vec<u8> {
    let mut out = String::from("# tres-diez\n");
    let mut offset = 1;
    for part in parts {
        let _ = writeln!(out, "o {}", part.name);
        for &p in &part.mesh.positions {
            let p = to_y_up(p);
            let _ = writeln!(out, "v {} {} {}", p.x, p.y, p.z);
        }
        for t in &part.mesh.triangles {
            let _ = writeln!(
                out,
                "f {} {} {}",
                t[0] + offset,
                t[1] + offset,
                t[2] + offset
            );
        }
        offset += part.mesh.positions.len() as u32;
    }
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_quads_negative_indices_and_slashes() {
        let text = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf -4/1/1 -3/2/1 -2//1 -1\n";
        let parts = read(text.as_bytes(), "sq").unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].name, "sq");
        assert_eq!(parts[0].mesh.triangles.len(), 2);
        // Y up in the file is Z up here.
        assert!(parts[0].mesh.positions.iter().any(|p| p.z == 1.0));
    }

    #[test]
    fn bad_index_is_an_error() {
        assert!(read(b"v 0 0 0\nf 1 2 3\n", "x").is_err());
    }
}
