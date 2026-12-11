//! Starting shapes. Each sits on the canvas floor (Z from 0), centred on
//! the middle, with the size given in mm.

use std::f32::consts::TAU;

use glam::Vec3;

use crate::poly::PolyMesh;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// Width (X), depth (Y), height (Z).
    Box(Vec3),
    /// Diameter, height, sides.
    Cylinder(f32, f32, u32),
    /// Diameter, sides around.
    Sphere(f32, u32),
    /// Diameter at the base, height, sides.
    Cone(f32, f32, u32),
    /// Width, depth: a single flat face.
    Plane(f32, f32),
    /// Outer diameter, tube diameter, sides.
    Torus(f32, f32, u32),
}

impl Shape {
    /// The shapes with their default sizes, for the Add menu.
    pub const DEFAULTS: [Shape; 6] = [
        Shape::Box(Vec3::splat(20.0)),
        Shape::Cylinder(20.0, 20.0, 48),
        Shape::Sphere(20.0, 32),
        Shape::Cone(20.0, 20.0, 48),
        Shape::Plane(40.0, 40.0),
        Shape::Torus(30.0, 8.0, 48),
    ];

    pub fn name(self) -> &'static str {
        match self {
            Shape::Box(_) => "Box",
            Shape::Cylinder(..) => "Cylinder",
            Shape::Sphere(..) => "Sphere",
            Shape::Cone(..) => "Cone",
            Shape::Plane(..) => "Plane",
            Shape::Torus(..) => "Torus",
        }
    }

    /// The command that makes it, e.g. "box 20 20 20".
    /// The command that makes it, with lengths in the chosen unit.
    pub fn command(self) -> String {
        let u = crate::units::current();
        let l = |mm: f32| {
            let s = format!("{:.*}", u.decimals(), mm / u.mm());
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        };
        match self {
            Shape::Box(s) => format!("box {} {} {}", l(s.x), l(s.y), l(s.z)),
            Shape::Cylinder(d, h, n) => format!("cylinder {} {} {n}", l(d), l(h)),
            Shape::Sphere(d, n) => format!("sphere {} {n}", l(d)),
            Shape::Cone(d, h, n) => format!("cone {} {} {n}", l(d), l(h)),
            Shape::Plane(w, d) => format!("plane {} {}", l(w), l(d)),
            Shape::Torus(d, t, n) => format!("torus {} {} {n}", l(d), l(t)),
        }
    }

    /// What the numbers mean, for help and mistakes.
    pub fn usage(self) -> &'static str {
        match self {
            Shape::Box(_) => "box width depth height",
            Shape::Cylinder(..) => "cylinder diameter height [sides]",
            Shape::Sphere(..) => "sphere diameter [sides]",
            Shape::Cone(..) => "cone diameter height [sides]",
            Shape::Plane(..) => "plane width depth",
            Shape::Torus(..) => "torus outer-diameter tube-diameter [sides]",
        }
    }

    pub fn build(self) -> PolyMesh {
        match self {
            Shape::Box(s) => cuboid(s),
            Shape::Cylinder(d, h, n) => cylinder(d / 2.0, d / 2.0, h, n.max(3)),
            Shape::Sphere(d, n) => sphere(d / 2.0, n.max(4)),
            Shape::Cone(d, h, n) => cylinder(d / 2.0, 0.0, h, n.max(3)),
            Shape::Plane(w, d) => plane(w, d),
            Shape::Torus(d, t, n) => torus(d, t, n.max(3)),
        }
    }
}

pub fn cuboid(size: Vec3) -> PolyMesh {
    let (hx, hy) = (size.x / 2.0, size.y / 2.0);
    let positions = (0..8)
        .map(|i| {
            Vec3::new(
                if i & 1 == 0 { -hx } else { hx },
                if i & 2 == 0 { -hy } else { hy },
                if i & 4 == 0 { 0.0 } else { size.z },
            )
        })
        .collect();
    let faces = [
        [0, 2, 3, 1], // bottom
        [4, 5, 7, 6], // top
        [0, 1, 5, 4], // front
        [3, 2, 6, 7], // back
        [1, 3, 7, 5], // right
        [2, 0, 4, 6], // left
    ];
    PolyMesh {
        positions,
        faces: faces.iter().map(|f| f.to_vec()).collect(),
    }
}

/// A cylinder, or a cone when the top radius is 0.
pub fn cylinder(bottom: f32, top: f32, h: f32, n: u32) -> PolyMesh {
    let ring = |r: f32, z: f32| {
        (0..n).map(move |i| {
            let a = TAU * i as f32 / n as f32;
            Vec3::new(r * a.cos(), r * a.sin(), z)
        })
    };
    let mut positions: Vec<Vec3> = ring(bottom, 0.0).collect();
    let mut faces = vec![(0..n).rev().collect::<Vec<u32>>()];
    if top > 0.0 {
        positions.extend(ring(top, h));
        faces.push((n..2 * n).collect());
        for i in 0..n {
            let j = (i + 1) % n;
            faces.push(vec![i, j, n + j, n + i]);
        }
    } else {
        positions.push(Vec3::new(0.0, 0.0, h));
        for i in 0..n {
            faces.push(vec![i, (i + 1) % n, n]);
        }
    }
    PolyMesh { positions, faces }
}

fn sphere(r: f32, n: u32) -> PolyMesh {
    let rings = (n / 2).max(2);
    let mut positions = vec![Vec3::new(0.0, 0.0, 0.0)]; // bottom pole
    for k in 1..rings {
        let polar = std::f32::consts::PI * k as f32 / rings as f32;
        let (z, rr) = (-r * polar.cos(), r * polar.sin());
        for i in 0..n {
            let a = TAU * i as f32 / n as f32;
            positions.push(Vec3::new(rr * a.cos(), rr * a.sin(), z + r));
        }
    }
    positions.push(Vec3::new(0.0, 0.0, 2.0 * r)); // top pole
    let top = positions.len() as u32 - 1;
    let at = |ring: u32, i: u32| 1 + ring * n + i % n;
    let mut faces = Vec::new();
    for i in 0..n {
        faces.push(vec![0, at(0, i + 1), at(0, i)]);
    }
    for ring in 0..rings - 2 {
        for i in 0..n {
            faces.push(vec![
                at(ring, i),
                at(ring, i + 1),
                at(ring + 1, i + 1),
                at(ring + 1, i),
            ]);
        }
    }
    for i in 0..n {
        faces.push(vec![at(rings - 2, i), at(rings - 2, i + 1), top]);
    }
    PolyMesh { positions, faces }
}

pub fn plane(w: f32, d: f32) -> PolyMesh {
    let (hx, hy) = (w / 2.0, d / 2.0);
    PolyMesh {
        positions: vec![
            Vec3::new(-hx, -hy, 0.0),
            Vec3::new(hx, -hy, 0.0),
            Vec3::new(hx, hy, 0.0),
            Vec3::new(-hx, hy, 0.0),
        ],
        faces: vec![vec![0, 1, 2, 3]],
    }
}

fn torus(outer: f32, tube: f32, n: u32) -> PolyMesh {
    let minor = (n / 2).max(3);
    let (big, small) = ((outer - tube) / 2.0, tube / 2.0);
    let mut positions = Vec::new();
    for i in 0..n {
        let a = TAU * i as f32 / n as f32;
        let dir = Vec3::new(a.cos(), a.sin(), 0.0);
        for j in 0..minor {
            let b = TAU * j as f32 / minor as f32;
            positions
                .push(dir * (big + small * b.cos()) + Vec3::new(0.0, 0.0, small + small * b.sin()));
        }
    }
    let at = |i: u32, j: u32| (i % n) * minor + j % minor;
    let mut faces = Vec::new();
    for i in 0..n {
        for j in 0..minor {
            faces.push(vec![at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    PolyMesh { positions, faces }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_are_closed_right_side_out_and_sized() {
        for shape in Shape::DEFAULTS {
            let mesh = shape.build().triangulate();
            let size = mesh.size();
            let (lo, _) = mesh.bounds().unwrap();
            assert!(lo.z.abs() < 1e-4, "{shape:?} sits on the floor");
            if let Shape::Plane(..) = shape {
                assert_eq!(size, Vec3::new(40.0, 40.0, 0.0));
                continue;
            }
            assert_eq!(mesh.open_edges(), 0, "{shape:?}");
            assert!(mesh.volume() > 0.0, "{shape:?} is inside out");
        }
    }

    #[test]
    fn volumes_are_close_to_the_maths() {
        use std::f32::consts::PI;
        let close = |shape: Shape, want: f32| {
            let v = shape.build().triangulate().volume();
            assert!((v - want).abs() / want < 0.02, "{shape:?}: {v} vs {want}");
        };
        close(Shape::Box(Vec3::new(10.0, 20.0, 30.0)), 6000.0);
        close(Shape::Cylinder(20.0, 10.0, 128), PI * 100.0 * 10.0);
        close(Shape::Sphere(20.0, 128), 4.0 / 3.0 * PI * 1000.0);
        close(Shape::Cone(20.0, 30.0, 128), PI * 100.0 * 30.0 / 3.0);
        close(Shape::Torus(30.0, 10.0, 128), 2.0 * PI * PI * 10.0 * 25.0);
    }
}
