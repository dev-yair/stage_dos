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

    //importance sampling tables, built once in new()
    row_cdf: Vec<f32>,      //h + 1 entries: picks a row by its share of the light
    col_cdf: Vec<f32>,      // h rows of (w + 1) entries: picks a pixel within its row
    total_weight: f32,      // sum of every pixel's weight
    all_black: bool,        //nothing to aim at, every direction equally likely
}

impl EnvMap{

    //takes in degrees becuase it is easier to just conver it once after main 
    pub fn load(path: &str, yaw_deg: f32) -> Self{
        
        Self::new(Texture::load(path), yaw_deg)
    }

    //build the importance sampling tables(lecture 17 slide 20 "sample bright areas")
    //weight of pixel is how bright it is x how much of the sphere it covers
    //rows near poles squeezed together
    pub fn new(tex: Texture, yaw_deg: f32) -> Self{
        
        let (w, h) = (tex.w, tex.h);

        //an all-black map has nothign to aim at
        let all_black = tex.texels.iter().all(|&c| luminance(c) <= 0.0);

        let mut weights = vec![0f32; w * h];
        for y in 0..h{
            for x in 0..w{
                weights[y * w + x] = pixel_weight(&tex, x, y, all_black);
            }
        }

        //per row: sum of its pixels, divided by the row total
        let mut col_cdf = vec![0f32; h * (w + 1)];
        let mut row_sum = vec![0f64; h];

        for y in 0..h{
            let cdf = &mut col_cdf[y * (w + 1)..(y + 1) * (w + 1)];
            let mut run = 0f64;
            for x in 0..w{
                run += weights[y * w + x] as f64;
                cdf[x + 1] = run as f32;
            }
            row_sum[y] = run;
            for c in cdf.iter_mut(){
                // a black row is never picked
                *c = if run > 0.0 {*c / run as f32} else { 0.0 };
            }
            if run <= 0.0 { for x in 0..=w{cdf[x] = x as f32 / w as f32}}
        }

        //rows running sum of row totals 
        let total: f64 = row_sum.iter().sum();
        let mut row_cdf = vec![0f32; h + 1];
        let mut run = 0f64;
        for y in 0..h {
            run += row_sum[y];
            row_cdf[y + 1] = (run / total) as f32;
        }

        Self{tex, yaw: yaw_deg.to_radians(), row_cdf, col_cdf, total_weight: total as f32, all_black}
    }

    //pick a direction, brighter direction more often
    pub fn sample(&self, u1: f32, u2: f32) -> (Vec3, f32){
        //1. a row, by its share of the light 
        let (y, fy) = pick(&self.row_cdf, u1);

        //a pixel within that row, the same way 
        let w = self.tex.w;
        let (x, fx) = pick(&self.col_cdf[y * (w + 1)..(y + 1) * (w + 1)], u2);

        //that pixel's direction
        let uv = Vec2::new((x as f32 + fx) / w as f32, (y as f32 + fy) / self.tex.h as f32);
        let d = self.uv_to_dir(uv);

        (d, self.pdf_of_pixel(x, y, d))
    }

    // How likely sample() is to return direction d (per solid angle)
    pub fn pdf(&self, d: Vec3) -> f32{

        let d = d.normalize();
        let uv = self.dir_to_uv(d);
        let x = ((uv.x * self.tex.w as f32) as usize).min(self.tex.w - 1);
        let y = ((uv.y * self.tex.h as f32) as usize).min(self.tex.h - 1);
        self.pdf_of_pixel(x, y, d)
    }

    //pdf per pixel area of the (u, v square)
    fn pdf_of_pixel(&self, x: usize, y: usize, d: Vec3) -> f32{

        let sin_theta = (1.0 - d.y * d.y).max(0.0).sqrt();
        if sin_theta <= 0.0 {return 0.0; }

        let weight = pixel_weight(&self.tex, x, y, self.all_black);
        let p_uv = weight / self.total_weight * (self.tex.w * self.tex.h) as f32;
        p_uv / (2.0 * PI * PI * sin_theta)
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

    //hte map's light from d exaclty as the sampling see's it
    pub fn light_from(&self, d: Vec3) -> Vec3{

        self.tex.sample_nearest(self.dir_to_uv(d.normalize()))
        
    }


}

//Inverse CDF lookup
fn pick(cdf: &[f32], u: f32) -> (usize, f32){

    let n = cdf.len() - 1;
    let i = cdf.partition_point(|&c| c <= u).saturating_sub(1).min(n -1);
    let width = cdf[i + 1] - cdf[i];
    let frac = if width > 0.0 { ((u - cdf[i]) / width).clamp(0.0, 1.0)} else {0.5};
    (i, frac)
}

// A pixel's sampling weight: brightness x sin(theta of its row's center).
// Used by new() to build the tables and by pdf() to answer "how likely",
// so the two always agree.
fn pixel_weight(tex: &Texture, x: usize, y: usize, all_black: bool) -> f32{

    let sin_theta = ((y as f32 + 0.5) / tex.h as f32 * PI).sin();
    if all_black { sin_theta } else { luminance(tex.texels[y * tex.w + x]) * sin_theta }

}

// Brightness as the eye sees it (the same weights as render.rs's luminance).
fn luminance(c: Vec3) -> f32{

    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))

}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(yaw_deg: f32) -> EnvMap {
        // 8 x 4 dummy map; these tests only check the direction math
        let tex = Texture { w: 8, h: 4, texels: vec![Vec3::ZERO; 32] };
        EnvMap::new(tex, yaw_deg)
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

    // ---------- importance sampling (phase 5d) ----------

    // w x h map, black except a few pixels set to `hot`
    fn map_with(w: usize, h: usize, hot: &[(usize, usize, f32)]) -> EnvMap {
        let mut texels = vec![Vec3::splat(0.01); w * h];
        for &(x, y, v) in hot { texels[y * w + x] = Vec3::splat(v); }
        EnvMap::new(Texture { w, h, texels }, 0.0)
    }

    #[test]
    fn pdf_integrates_to_one_over_the_sphere() {
        // sum of pdf * (area of each patch) over a fine grid of the sphere = 1
        let e = map_with(64, 32, &[(40, 10, 500.0), (5, 20, 50.0)]);
        let (nt, np) = (1024, 2048);
        let mut total = 0.0f64;
        for i in 0..nt {
            let theta = (i as f32 + 0.5) / nt as f32 * PI;
            for j in 0..np {
                let phi = (j as f32 + 0.5) / np as f32 * TAU;
                let d = Vec3::new(theta.sin() * phi.sin(), theta.cos(), -theta.sin() * phi.cos());
                let area = theta.sin() * (PI / nt as f32) * (TAU / np as f32);
                total += (e.pdf(d) * area) as f64;
            }
        }
        assert!((total - 1.0).abs() < 0.01, "integral of pdf = {total}");
    }

    #[test]
    fn sample_reports_the_same_pdf_as_pdf_of_its_direction() {
        let e = map_with(64, 32, &[(40, 10, 500.0), (5, 20, 50.0)]);
        for k in 0..200 {
            let (u1, u2) = ((k as f32 * 0.618).fract(), (k as f32 * 0.414).fract());
            let (d, p) = e.sample(u1, u2);
            assert!((d.length() - 1.0).abs() < 1e-4);
            assert!((p - e.pdf(d)).abs() <= 1e-3 * p.max(1.0), "{p} vs {}", e.pdf(d));
        }
    }

    #[test]
    fn samples_land_on_bright_pixels_in_proportion() {
        // two equally sized hot pixels on the same row, one 3x brighter:
        // nearly all samples go to them, 3 : 1
        let e = map_with(64, 32, &[(10, 16, 100.0), (50, 16, 300.0)]);
        let (mut a, mut b, n) = (0, 0, 20_000);
        for k in 0..n {
            let u1 = (k as f32 + 0.5) / n as f32;
            let u2 = ((k as f32) * 0.754_877_7).fract();
            let (d, _) = e.sample(u1, u2);
            let uv = e.dir_to_uv(d);
            let x = (uv.x * 64.0) as usize;
            if x == 10 { a += 1; } else if x == 50 { b += 1; }
        }
        assert!(a + b > n * 9 / 10, "most samples hit the hot pixels ({a} + {b})");
        let ratio = b as f32 / a as f32;
        assert!((ratio - 3.0).abs() < 0.3, "3:1 expected, got {ratio}");
    }

    #[test]
    fn all_black_map_still_samples_safely() {
        let e = EnvMap::new(Texture { w: 8, h: 4, texels: vec![Vec3::ZERO; 32] }, 0.0);
        let (d, p) = e.sample(0.3, 0.7);
        assert!(d.is_finite() && p > 0.0);
        // every direction equally likely: 1 / (4 pi) everywhere, give or take the pixel grid
        assert!((p - 1.0 / (4.0 * PI)).abs() < 0.02, "{p}");
        assert!((e.pdf(d) - p).abs() < 1e-4);
    }
}