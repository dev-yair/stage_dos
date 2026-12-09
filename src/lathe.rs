// Surface of revolution ("lathe"): spin a 2D profile around the y axis.
// Used to make simple chess pieces in code, and a heavy mesh to time the BVH.
// Supporting code, not the project's focus.

use glam::{Vec2, Vec3};
use std::f32::consts::TAU;
use crate::material::Material;
use crate::polymesh::PolyMesh;

// profile: (radius, height) points from the bottom center to the top center.
// segments: how many slices around the axis.
pub fn lathe(profile: &[Vec2], segments: usize, mat: Material) -> PolyMesh {

    // outward 2D normal of each profile segment: tangent (dr, dy) -> normal (dy, -dr)
    let seg_normal: Vec<Vec2> = profile.windows(2)
        .map(|w| { let t = w[1] - w[0]; Vec2::new(t.y, -t.x).normalize_or_zero() })
        .collect();

    // a corner sharper than 30 degrees keeps both normals (crisp edge);
    // a gentler one averages them (smooth curve)
    let smooth = |a: Vec2, b: Vec2| if a.dot(b) > 30f32.to_radians().cos() { (a + b).normalize() } else { b };

    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut tris = Vec::new();

    for s in 0..seg_normal.len() {
        let n = seg_normal[s];
        let n_start = if s > 0 { smooth(seg_normal[s - 1], n) } else { n };
        let n_end = if s + 1 < seg_normal.len() { smooth(seg_normal[s + 1], n) } else { n };

        // two rings of vertices for this segment, each with its own normals
        let base = positions.len();
        for (p, pn) in [(profile[s], n_start), (profile[s + 1], n_end)] {
            for j in 0..segments {
                let phi = j as f32 / segments as f32 * TAU;
                let (sin, cos) = phi.sin_cos();
                positions.push(Vec3::new(p.x * cos, p.y, p.x * sin));
                normals.push(Vec3::new(pn.x * cos, pn.y, pn.x * sin).normalize_or_zero());
            }
        }

        // a quad between the rings for each slice, as two triangles;
        // at the axis (radius 0) one of the two is degenerate, so skip it
        for j in 0..segments {
            let j1 = (j + 1) % segments;
            let (a, b) = (base + j, base + j1);                       // lower ring
            let (c, d) = (base + segments + j, base + segments + j1); // upper ring
            if profile[s].x > 0.0 { tris.push([a, c, b]); }
            if profile[s + 1].x > 0.0 { tris.push([b, c, d]); }
        }
    }

    PolyMesh::new(positions, normals, tris.clone(), tris, mat)
}

// Add an arc of a circle to a profile: center c, radius r, from angle a0 to a1
// (degrees, 0 = pointing out along +radius, 90 = straight up).
pub fn arc(profile: &mut Vec<Vec2>, c: Vec2, r: f32, a0: f32, a1: f32, steps: usize) {
    for i in 0..=steps {
        let a = (a0 + (a1 - a0) * i as f32 / steps as f32).to_radians();
        profile.push(c + r * Vec2::new(a.cos(), a.sin()));
    }
}

// A Staunton-style pawn, about 0.9 tall, base radius 0.36 (fits a 1 x 1 square).
pub fn pawn_profile() -> Vec<Vec2> {
    let mut p = vec![
        Vec2::new(0.0, 0.0), Vec2::new(0.36, 0.0), Vec2::new(0.36, 0.05),
        Vec2::new(0.31, 0.09), Vec2::new(0.31, 0.12), Vec2::new(0.25, 0.16),
    ];
    arc(&mut p, Vec2::new(0.40, 0.33), 0.25, 225.0, 180.0, 8);   // waist curving in
    p.extend([Vec2::new(0.15, 0.48), Vec2::new(0.21, 0.51), Vec2::new(0.21, 0.54), Vec2::new(0.11, 0.57)]);
    arc(&mut p, Vec2::new(0.0, 0.72), 0.17, -50.0, 90.0, 24);    // the head
    p.last_mut().unwrap().x = 0.0;                              // close exactly on the axis
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::Shape;

    #[test]
    fn lathe_cylinder_is_hit_on_its_side_with_an_outward_normal() {
        let profile = [Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0), Vec2::new(1.0, 2.0), Vec2::new(0.0, 2.0)];
        let m = lathe(&profile, 64, Material::lambert(Vec3::ONE));
        let h = m.hit(Vec3::new(5.0, 1.0, 0.0), -Vec3::X, 1e-3, f32::INFINITY).unwrap();
        assert!((h.p.x - 1.0).abs() < 1e-3);
        assert!((h.n - Vec3::X).length() < 1e-3, "side normal points out: {:?}", h.n);
        assert!(h.front_face);
        // top cap: flat normal straight up (the corner is sharp, so not averaged)
        let top = m.hit(Vec3::new(0.3, 5.0, 0.2), -Vec3::Y, 1e-3, f32::INFINITY).unwrap();
        assert!((top.n - Vec3::Y).length() < 1e-5, "{:?}", top.n);
    }

    #[test]
    fn pawn_is_closed_so_a_ray_through_it_hits_twice() {
        let m = lathe(&pawn_profile(), 48, Material::lambert(Vec3::ONE));
        let e = Vec3::new(0.0, 0.3, 5.0);
        let enter = m.hit(e, -Vec3::Z, 1e-3, f32::INFINITY).unwrap();
        assert!(enter.front_face);
        let exit = m.hit(enter.p, -Vec3::Z, 1e-3, f32::INFINITY).unwrap();
        assert!(!exit.front_face, "the way out is a back face");
    }
}
