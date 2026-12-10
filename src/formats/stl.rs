//! STL: loose triangles, no units (millimetres by custom), Z up. Comes as
//! binary (most files) or text.

use glam::Vec3;

use crate::mesh::Mesh;

pub fn read(bytes: &[u8]) -> Result<Mesh, String> {
    if is_binary(bytes) {
        read_binary(bytes)
    } else if let Ok(text) = std::str::from_utf8(bytes) {
        read_text(text)
    } else {
        read_binary(bytes)
    }
}

/// Binary STL has a size that matches its triangle count. Text files start
/// with "solid", but so do some binary ones, so the size decides first.
fn is_binary(bytes: &[u8]) -> bool {
    if bytes.len() >= 84 {
        let count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
        if count.checked_mul(50).and_then(|n| n.checked_add(84)) == Some(bytes.len()) {
            return true;
        }
    }
    !bytes.trim_ascii_start().starts_with(b"solid")
}

fn read_binary(bytes: &[u8]) -> Result<Mesh, String> {
    let bad = || "This STL file is damaged or cut short".to_string();
    let count = u32::from_le_bytes(bytes.get(80..84).ok_or_else(bad)?.try_into().unwrap());
    let body = bytes.get(84..).ok_or_else(bad)?;
    if body.len() / 50 < count as usize {
        return Err(bad());
    }
    let float = |b: &[u8], i: usize| f32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    let tris = body
        .as_chunks::<50>()
        .0
        .iter()
        .take(count as usize)
        .map(|t| {
            // Skip the stored normal (12 bytes); it's worked out again.
            let corner = |k: usize| {
                let o = 12 + k * 12;
                Vec3::new(float(t, o), float(t, o + 4), float(t, o + 8))
            };
            [corner(0), corner(1), corner(2)]
        });
    Ok(Mesh::from_triangles(tris))
}

fn read_text(text: &str) -> Result<Mesh, String> {
    let mut corners = Vec::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        if words.next() == Some("vertex") {
            let mut n = words.map(|w| w.parse::<f32>());
            match (n.next(), n.next(), n.next()) {
                (Some(Ok(x)), Some(Ok(y)), Some(Ok(z))) => corners.push(Vec3::new(x, y, z)),
                _ => return Err(format!("This STL file has a bad line: {}", line.trim())),
            }
        }
    }
    if corners.len() % 3 != 0 {
        return Err("This STL file is damaged or cut short".into());
    }
    Ok(Mesh::from_triangles(
        corners.as_chunks::<3>().0.iter().copied(),
    ))
}

/// Writes binary STL, the kind every slicer reads.
pub fn write(mesh: &Mesh) -> Vec<u8> {
    let mut out = Vec::with_capacity(84 + mesh.triangles.len() * 50);
    // Any text but "solid", which would make it look like a text STL.
    let mut header = [b' '; 80];
    header[..9].copy_from_slice(b"tres-diez");
    out.extend_from_slice(&header);
    out.extend_from_slice(&(mesh.triangles.len() as u32).to_le_bytes());
    for i in 0..mesh.triangles.len() {
        for v in std::iter::once(mesh.normal(i)).chain(mesh.corners(i)) {
            for f in v.to_array() {
                out.extend_from_slice(&f.to_le_bytes());
            }
        }
        out.extend_from_slice(&[0, 0]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_text_stl() {
        let text = "solid t\n facet normal 0 0 1\n  outer loop\n   vertex 0 0 0\n   vertex 1 0 0\n   vertex 0 1 0\n  endloop\n endfacet\nendsolid t\n";
        let mesh = read(text.as_bytes()).unwrap();
        assert_eq!(mesh.triangles.len(), 1);
        assert_eq!(mesh.normal(0), Vec3::Z);
    }

    #[test]
    fn binary_starting_with_solid_is_binary() {
        let mut bytes = write(&crate::mesh::unit_cube());
        bytes[..5].copy_from_slice(b"solid");
        assert_eq!(read(&bytes).unwrap().triangles.len(), 12);
    }

    #[test]
    fn short_file_is_an_error() {
        let bytes = write(&crate::mesh::unit_cube());
        assert!(read(&bytes[..200]).is_err());
    }
}
