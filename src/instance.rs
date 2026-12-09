// Instancing: one mesh, many placements.
// Supporting infrastructure for memory and scene layout, not the project's focus.
//
// 8 pawns share ONE pawn mesh (and its BVH). Each Instance only stores where
// the copy goes and what it is made of. To hit it, we move the RAY into the
// mesh's own space instead of moving the mesh's triangles into the world.

use glam::{Mat3, Mat4, Vec3};
use std::sync::Arc;
use crate::bvh::Aabb;
use crate::material::Material;
use crate::polymesh::PolyMesh;
use crate::shapes::{Hit, Shape};
use crate::transform::Transform;

pub struct Instance{

    mesh: Arc<PolyMesh>,        // shared: cloning an Arc copies a pointer, not the triangles
    to_object: Mat4,            // world -> mesh space (inverse of the placement)
    normal_to_world: Mat3,      // inverse transpose: keeps normals perpendicular
    mat: Material,              // overrides the mesh's own material
    bounds: Aabb,               // the mesh's box, moved into the world

}

impl Instance{

    pub fn new(mesh: Arc<PolyMesh>, place: Transform, mat: Material) -> Self{

        let to_world = Mat4::from_scale_rotation_translation(place.scale, place.rotate, place.translate);
        let to_object = to_world.inverse();

        // normals transform by the inverse transpose of the upper 3x3
        // (with only uniform scale + rotation it equals the rotation, but this is always right)
        let normal_to_world = Mat3::from_mat4(to_object).transpose();

        let bounds = mesh.bounds().expect("a mesh always has bounds").transformed(to_world);

        Self{mesh, to_object, normal_to_world, mat, bounds}
    }
}

impl Shape for Instance{

    fn hit(&self, e: Vec3, d: Vec3, t_min: f32, t_max: f32) -> Option<Hit<'_>>{

        // ray into mesh space. d is NOT normalized afterwards: then the
        // mesh's t is the same t as in world space, and t_min / t_max still mean the same
        let e_obj = self.to_object.transform_point3(e);
        let d_obj = self.to_object.transform_vector3(d);

        let h = self.mesh.hit(e_obj, d_obj, t_min, t_max)?;

        // back to world space: the point from the WORLD ray, the normal by the normal matrix
        Some(Hit{
            t: h.t,
            p: e + h.t * d,
            n: (self.normal_to_world * h.n).normalize(),
            mat: &self.mat,
            uv: h.uv,
            front_face: h.front_face,
        })
    }

    fn bounds(&self) -> Option<Aabb>{

        Some(self.bounds)

    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    // one triangle in the z = 0 plane facing +z, around the origin
    fn tri_mesh() -> Arc<PolyMesh> {
        let positions = vec![Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, -1.0, 0.0), Vec3::new(0.0, 1.0, 0.0)];
        Arc::new(PolyMesh::new(positions, vec![Vec3::Z], vec![[0, 1, 2]], vec![[0, 0, 0]],
            Material::lambert(Vec3::ONE)))
    }

    #[test]
    fn moved_instance_is_hit_where_it_was_placed() {
        let inst = Instance::new(tri_mesh(),
            Transform::new(Vec3::new(5.0, 0.0, -10.0), Quat::IDENTITY, Vec3::ONE),
            Material::mirror(Vec3::ONE));
        let h = inst.hit(Vec3::new(5.0, 0.0, 0.0), -Vec3::Z, 1e-3, f32::INFINITY).unwrap();
        assert!((h.t - 10.0).abs() < 1e-5);
        assert!((h.p - Vec3::new(5.0, 0.0, -10.0)).length() < 1e-5);
        assert!(h.mat.is_mirror(), "the instance's material, not the mesh's");
        // the original spot is empty now
        assert!(inst.hit(Vec3::ZERO + Vec3::Z, -Vec3::Z, 1e-3, f32::INFINITY).is_none());
    }

    #[test]
    fn scaled_instance_keeps_world_t() {
        // scale 2 then move to z = -10: t must still be the WORLD distance
        let inst = Instance::new(tri_mesh(),
            Transform::new(Vec3::new(0.0, 0.0, -10.0), Quat::IDENTITY, Vec3::splat(2.0)),
            Material::lambert(Vec3::ONE));
        let h = inst.hit(Vec3::new(1.5, -1.5, 0.0), -Vec3::Z, 1e-3, f32::INFINITY)
            .expect("(1.5, -1.5) is inside the triangle only after scaling by 2");
        assert!((h.t - 10.0).abs() < 1e-4);
    }

    #[test]
    fn rotated_instance_turns_its_normal() {
        // turn the triangle 90 deg about y: it now faces +x
        let inst = Instance::new(tri_mesh(),
            Transform::new(Vec3::ZERO, Quat::from_rotation_y(90f32.to_radians()), Vec3::ONE),
            Material::lambert(Vec3::ONE));
        let h = inst.hit(Vec3::new(5.0, 0.0, 0.0), -Vec3::X, 1e-3, f32::INFINITY).unwrap();
        assert!((h.n - Vec3::X).length() < 1e-5, "got {:?}", h.n);
        assert!(h.front_face);
    }

    #[test]
    fn bounds_follow_the_placement() {
        let inst = Instance::new(tri_mesh(),
            Transform::new(Vec3::new(0.0, 3.0, 0.0), Quat::IDENTITY, Vec3::ONE),
            Material::lambert(Vec3::ONE));
        let b = inst.bounds().unwrap();
        assert!((b.min.y - 2.0).abs() < 1e-5 && (b.max.y - 4.0).abs() < 1e-5);
    }
}
