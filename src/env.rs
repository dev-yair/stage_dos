use glam::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use crate::texture::Texture;

/**
An HDR environment map: a photograph of the light arriving form every direction, 
stored as an equirectengular(lattitude / longitude) image. 
Assumption(Lecture 17, slide 5): the map is infinitely far way, so only a ray's 
DIRECTION matters, never where it starts
*/

pub struct EnvMap{
    
    pub tex: Texture,       //HDR texels: real light leves, can be far above 1 
    pub yaw: f32,           //radians, spins the map around +y to move the sun
}

impl EnvMap{

    //takes in degrees becuase it is easier to just conver it once after main 
    pub fn load(path: &str, yaw_deg: f32) -> Self{
        
        Self{tex: Texture::load(path), yaw: yaw_deg.to_radians()}
    }

    pub fn dir_to_uv(&self, d: Vec3) -> Vec2{

        let phi     = d.x.atan2(-d.z) - self.yaw;        //-pi .. = pi before yaw
        let u       = (phi / TAU + 0.5).rem_euclid(1.0);  //0.. = 1, left to right
        let theta   = d.y.clamp(-1.0, 1.0).acos();    //0.. = pi    
        let v       = theta / PI;                         //0.. = top row 

        Vec2::new(u, v)
    }

    // undoes each step in reverse of the dir_to_uv
    pub fn uv_to_dir(&self, uv: Vec2) -> Vec3{

        let phi = (uv.x - 0.5) * TAU + self.yaw;
        let theta = uv.y * PI;
        let (sin_t, cos_t) = theta.sin_cos();

        // matches dir_to_uv: d.x = sin(theta) sin(phi), -d.z = sin(theta) cos(phi)
        Vec3::new(sin_t * phi.sin(), cos_t, -sin_t * phi.cos())
    }

    //what gets returned on a miss
    //normalizes first because our camera rays are not unit length, they get fed 
    //into functions that assumes they are, this is more for consistency
    pub fn environment(&self, d: Vec3) -> Vec3{

        self.tex.sample_bilinear(self.dir_to_uv(d.normalize()))

    }


}

 #[cfg(test)]
mod tests {
    use super::*;

    fn env(yaw_deg: f32) -> EnvMap {
        // 8 x 4 dummy map; these tests only check the direction math
        let tex = Texture { w: 8, h: 4, texels: vec![Vec3::ZERO; 32] };
        EnvMap { tex, yaw: yaw_deg.to_radians() }
    }

    fn close(a: Vec2, b: Vec2) -> bool {
        (a - b).length() < 1e-5
    }

    #[test]
    fn straight_ahead_is_the_center_of_the_map() {
        assert!(close(env(0.0).dir_to_uv(-Vec3::Z), Vec2::new(0.5, 0.5)));
    }

    #[test]
    fn up_is_the_top_row_and_down_the_bottom() {
        assert!((env(0.0).dir_to_uv(Vec3::Y).y - 0.0).abs() < 1e-6);
        assert!((env(0.0).dir_to_uv(-Vec3::Y).y - 1.0).abs() < 1e-6);
    }

    #[test]
    fn plus_x_is_right_of_center_not_left() {
        // the "mirrored world" bug (slide 19) would put +x at u = 0.25
        assert!(close(env(0.0).dir_to_uv(Vec3::X), Vec2::new(0.75, 0.5)));
        assert!(close(env(0.0).dir_to_uv(-Vec3::X), Vec2::new(0.25, 0.5)));
    }

    #[test]
    fn y_slightly_above_one_is_not_nan() {
        let uv = env(0.0).dir_to_uv(Vec3::new(0.0, 1.000_000_1, 0.0));
        assert!(uv.x.is_finite() && uv.y.is_finite());
    }

    #[test]
    fn uv_to_dir_inverts_dir_to_uv() {
        for yaw in [0.0, 37.0, -120.0] {
            let e = env(yaw);
            for d in [Vec3::new(0.3, 0.5, -0.8), Vec3::new(-0.9, -0.1, 0.4), Vec3::new(0.0, 0.2, 1.0)] {
                let d = d.normalize();
                let back = e.uv_to_dir(e.dir_to_uv(d));
                assert!((back - d).length() < 1e-4, "yaw {yaw}: {d:?} -> {back:?}");
            }
        }
    }

    #[test]
    fn yaw_spins_the_map() {
        // turning the map by +90 deg brings what was straight ahead to +x
        let e = env(90.0);
        assert!(close(e.dir_to_uv(Vec3::X), Vec2::new(0.5, 0.5)));
    }
}