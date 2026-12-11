use glam::Vec3;
use crate::camera::Camera;
use crate::film::Film;
use crate::scene::Scene;
use crate::shapes::Hit;
use rand::{RngExt, SeedableRng, rngs::StdRng};
use std::f32::consts::PI;

//to prevent shadow acne
pub const EPS: f32 = 1e-3;


//adding max_depth
//how many nouces a path may take(lecture 9), 1 = camera rays only, so mirrors
//and glass come out black
//spp: samples(rays) per pixel, averaged 
pub fn render(cam: &Camera, scene: &Scene, film: &mut Film, max_depth: u32, spp: u32){

    use rayon::prelude::*;

    let w = film.width;
    let hei = film.height;


    film.pixels.par_chunks_mut(w as usize).enumerate().for_each(|(y,row)|{

        //one random generator per row. Rows run on different threads, so each
        //will own its own. 
        let mut rng= StdRng::seed_from_u64(y as u64);
        for (x, px) in row.iter_mut().enumerate(){
            
            //average spp rays through random points inside the pixel
            //used to be one ray through the center
            let mut sum = Vec3::ZERO;
            
            for _ in 0..spp{
                let s = (x as f32 + rng.random::<f32>()) / w as f32;
                let t = 1.0 - ( y as f32 + rng.random::<f32>()) / hei as f32;

                let pix_ray = cam.ray(s,t);

                //closest hit/ shagde / miss logic has been moved into trace, 
                //thi si sso reflection adn refraction rays can reuse it 
                sum += trace(pix_ray.origin(), pix_ray.direction(), scene, 0, max_depth, &mut rng);

            }
            
            *px = sum / spp as f32;
        }
    });
}

//color(ray, depth) from lecture 10 slide 22: the light arriving along the ray e + t
//calls itself for mirror and glass hits, one level deeper each time
pub fn trace(e: Vec3, d: Vec3, scene: &Scene, depth: u32, max_depth: u32, rng: &mut StdRng) -> Vec3{

    if depth >= max_depth {return Vec3::ZERO; }         // out of depth : black

    let d = d.normalize();                              //refelct / refract / Schlick assume a unit d 

    let hit = match scene.closest_hit(e, d, EPS, f32::INFINITY){
        Some(h) => h,
        None => return scene.miss(d),
    };

    shade(&hit, d, scene, depth, max_depth, rng)

}

fn shade(hit: &Hit, d: Vec3, scene: &Scene, depth: u32, max_depth: u32, rng: &mut StdRng) -> Vec3{

    //local shading: ambient + lights (black for pure mirror and galss, kd = 0)
    //with an environment map, the map is the only light, so old point-light / ambient 
    //will now be skipped
    let lit_by_map = scene.env.is_some();

    //local shading: ambient + lights (black for pure mirror)
    let mut color = if lit_by_map {Vec3::ZERO} else {shade_pixel(hit, scene, d)};

    //matte surface lit by map (lecture 17 slides 14-16)

    let kd = albedo(hit);
    if lit_by_map && kd != Vec3::ZERO{
        color += shade_diffuse(hit, kd, scene, depth, max_depth, rng);
    }

    if hit.mat.is_glass(){
        color += shade_glass(hit, d, scene, depth, max_depth, rng);
    }
    else if hit.mat.is_mirror(){
        // L += km * color(reflection ray)    lecture 9 slide 15
        let r = reflect(d, hit.n);
        color += hit.mat.km * trace(hit.p, r, scene, depth + 1, max_depth, rng);
    }
    color

}

//The light matte surface refelcts all math comes from slides and papers
fn shade_diffuse(hit: &Hit, kd: Vec3, scene: &Scene, depth: u32, max_depth: u32, rng: &mut StdRng) -> Vec3{

    // 5b: cosine sampling only (kept for the before/after comparison)
    if !scene.importance_sampling {
        let w = cosine_sample_hemisphere(hit.n, rng);
        let l_in = trace(hit.p, w, scene, depth + 1, max_depth, rng);
        // phase 5c: firefly clamp (lecture 17 slide 20)
        return kd * clamp_luminance(l_in, scene.firefly_clamp);
    }

    // phase 5e: two samples, blended by multiple importance sampling (Veach & Guibas 1995)
    let env = scene.env.as_ref().expect("diffuse map lighting needs a map");
    let n = hit.n;
    let brdf = kd / PI;                          // a matte surface reflects kd / pi in every direction
    let mut l = Vec3::ZERO;

    // 1. LIGHT SAMPLE: aim at the map's bright parts (phase 5d), check nothing is in the way
    let (wl, pdf_light) = env.sample(rng.random(), rng.random());
    let cos_l = n.dot(wl);
    if cos_l > 0.0 && pdf_light > 0.0 && !scene.any_hit(hit.p, wl, EPS, f32::INFINITY) {
        let pdf_cos = cos_l / PI;                // how likely the cosine sampler was to pick wl
        let weight = power_heuristic(pdf_light, pdf_cos);
        l += brdf * env.light_from(wl) * cos_l / pdf_light * weight;
    }

    // 2. COSINE SAMPLE: a 5b-style bounce, for light from other surfaces too
    let wb = cosine_sample_hemisphere(n, rng);
    if depth + 1 < max_depth {
        match scene.closest_hit(hit.p, wb, EPS, f32::INFINITY) {

            // escaped to the map: the light sample could have found this direction too,
            // so it gets the matching weight (the two weights for one direction sum to 1)
            None => {
                let pdf_cos = n.dot(wb) / PI;
                let weight = power_heuristic(pdf_cos, env.pdf(wb));
                // (kd / pi) * L * cos / (cos / pi) = kd * L, as in 5b
                l += kd * env.light_from(wb) * weight;
            }

            // hit another surface: light bounced off it (the light sample can't aim
            // at that), clamped as in 5c
            Some(next) => {
                let l_in = shade(&next, wb, scene, depth + 1, max_depth, rng);
                l += kd * clamp_luminance(l_in, scene.firefly_clamp);
            }
        }
    }

    l

}

pub fn power_heuristic(pdf_a: f32, pdf_b: f32) -> f32{

    let (a2, b2) = (pdf_a * pdf_a, pdf_b * pdf_b);
    if a2 + b2 > 0.0 {a2 / (a2 + b2)} else {0.0}
}

pub fn luminance(c: Vec3) -> f32{

    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))

}

//if a sample is brighter than max, scale it down to max, keeping its color
//hides fireflies, but it is biased: throws away real light, image gets darker
pub fn clamp_luminance(c: Vec3, max: f32) -> Vec3{

    let l = luminance(c); 
    if l > max {c *(max / l)} else { c }
}

pub fn cosine_sample_hemisphere(n: Vec3, rng: &mut StdRng) -> Vec3{

    let (u1, u2) = (rng.random::<f32>(), rng.random::<f32>());
    let r = u1.sqrt();
    let phi = std::f32::consts::TAU * u2;

    // two directions perpendicular to n and to each other: n's own x and y axes
    let (tx, ty) = n.any_orthonormal_pair();

    let x = r * phi.cos();
    let y = r * phi.sin();
    let z = (1.0 - u1).max(0.0).sqrt();         // height above the disk = cos(theta)

    x * tx + y * ty + z * n

}

// The surface color at a hit: the material's diffuse color * its texture if there is any
fn albedo(hit: &Hit) -> Vec3{
    
    match (&hit.mat.texture, hit.uv){
        (Some(tex), Some(uv)) => hit.mat.diffuse * tex.sample_nearest(uv),
        _ => hit.mat.diffuse,
    }

}

//Glass hit makes two rays (lecture 10 slide 20), a refleciton ray weighted by the Fresnel 
//reflectance R, and a refraction ray weighted by 1 - R 
fn shade_glass(hit: &Hit, d: Vec3, scene: &Scene, depth: u32, max_depth: u32, rng: &mut StdRng) -> Vec3{
    
    let n = hit.n;                      //face that incomign ray
    let ior = hit.mat.ior;

    //entering: air -> glass, eta = 1 / 1.5; leaving: glass -> air eta = 1.5
    //n is flipped for us when leaving

    let eta = if hit.front_face{1.0/ior} else {ior};

    let r_dir = reflect(d, n);

    match refract(d, n, eta){

        //total internal reflection: no refracted ray R = 1
        None => trace(hit.p, r_dir, scene, depth + 1, max_depth, rng), 

        Some(t_dir) => {
            //Schlick needs the cosine on the AIR side
            let cos_air = if hit.front_face {-d.dot(n)} else {-t_dir.dot(n)};
            let r = schlick(cos_air, ior);

            if rng.random::<f32>() < r {
                trace(hit.p, r_dir, scene, depth + 1, max_depth, rng)
            } else {
                hit.mat.kt * trace(hit.p, t_dir, scene, depth + 1, max_depth, rng)
            }
        }
    }
}

pub fn reflect(d: Vec3, n: Vec3) -> Vec3{

    d - 2.0 * d.dot(n) * n
}

//refracted direction (lect. 10 slides 12-13)
// all math and equations came from there along with Marshner & Shirley eq. 13.1
pub fn refract(d: Vec3, n: Vec3, eta: f32)-> Option<Vec3>{
    
    let cos_theta = -d.dot(n);
    let k = 1.0 - eta * eta * (1.0 - cos_theta * cos_theta);
    if k < 0.0 {return None; }

    Some(eta * d + (eta * cos_theta - k.sqrt()) * n)
}

//Schlick's approximation of the Fresnel refelctance (lecture 10 slide 16)
//all math has been taken from there 
pub fn schlick(cos_theta: f32, n_t: f32) -> f32{

    let r0 = ((n_t - 1.0) / (n_t + 1.0)).powi(2);       //0.04 for glass
    r0 + (1.0 - r0) * (1.0 - cos_theta).powi(5)
}

fn shade_pixel(hit: &Hit, scene: &Scene, d: Vec3) -> Vec3{


    // calculating v
    let v = -d.normalize();

    let kd = match (&hit.mat.texture, hit.uv){
        (Some(tex), Some(uv)) => hit.mat.diffuse * tex.sample_nearest(uv), 
        _=> hit.mat.diffuse,
    };

    let mut color = kd * scene.ambient;

    for light in &scene.lights {

        let direc = light.position - hit.p;
        let direc_length = direc.length();
        let l = direc.normalize();

        //new work for shadow

        if scene.any_hit(hit.p, l, EPS, direc_length){

            continue; 
            
        }

        let diffuse_fac = hit.n.dot(l).max(0.0);

        let h = (v + l).normalize();

        let spec_fac = hit.n.dot(h).max(0.0).powf(hit.mat.shininess);
        
        color += (kd * light.intensity * diffuse_fac) + 
            (hit.mat.specular * light.intensity * spec_fac);

        
    }

    color

}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::Material;
    use crate::plane::Plane;
    use crate::sphere::Sphere;
    use crate::transform::Transform;
    use glam::Quat;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-5
    }

    fn rng() -> StdRng { StdRng::seed_from_u64(1) }

    // ---------- reflect ----------

    #[test]
    fn reflect_flips_the_normal_part_only() {
        let d = Vec3::new(1.0, -1.0, 0.0).normalize();
        assert!(close(reflect(d, Vec3::Y), Vec3::new(1.0, 1.0, 0.0).normalize()));
    }

    #[test]
    fn reflect_head_on_comes_straight_back() {
        assert!(close(reflect(-Vec3::Y, Vec3::Y), Vec3::Y));
    }

    // ---------- refract ----------

    #[test]
    fn refract_head_on_does_not_bend() {
        let t = refract(-Vec3::Y, Vec3::Y, 1.0 / 1.5).unwrap();
        assert!(close(t, -Vec3::Y));
    }

    #[test]
    fn refract_with_eta_one_does_not_bend() {
        let d = Vec3::new(0.6, -0.8, 0.0);
        assert!(close(refract(d, Vec3::Y, 1.0).unwrap(), d));
    }

    #[test]
    fn refract_obeys_snells_law() {
        // air -> glass at 45 deg: sin(phi) = sin(45) / 1.5
        let d = Vec3::new(1.0, -1.0, 0.0).normalize();
        let t = refract(d, Vec3::Y, 1.0 / 1.5).unwrap();
        let sin_phi = t.x;                          // tangent part of a unit vector
        assert!((sin_phi - (45f32.to_radians().sin() / 1.5)).abs() < 1e-5);
        assert!((t.length() - 1.0).abs() < 1e-5, "refracted ray is unit");
        assert!(t.y < 0.0, "still going into the glass");
    }

    #[test]
    fn total_internal_reflection_past_the_critical_angle() {
        // glass -> air: critical angle asin(1/1.5) = 41.8 deg
        let n = Vec3::Y;                                // facing the ray (inside the glass)
        let at = |deg: f32| {
            let r = deg.to_radians();
            Vec3::new(r.sin(), -r.cos(), 0.0)
        };
        assert!(refract(at(40.0), n, 1.5).is_some(), "just under: escapes");
        assert!(refract(at(43.0), n, 1.5).is_none(), "just over: TIR");
    }

    // ---------- schlick ----------

    #[test]
    fn schlick_head_on_and_grazing() {
        assert!((schlick(1.0, 1.5) - 0.04).abs() < 1e-6);   // R0 for glass
        assert!((schlick(0.0, 1.5) - 1.0).abs() < 1e-6);    // grazing: all reflects
    }

    // ---------- trace ----------

    fn sky() -> Vec3 { Vec3::new(0.2, 0.4, 0.8) }

    #[test]
    fn trace_miss_returns_the_background() {
        let scene = Scene::new(sky(), Vec3::ZERO);
        assert!(close(trace(Vec3::ZERO, Vec3::Z, &scene, 0, 5, &mut rng()), sky()));
    }

    #[test]
    fn mirror_floor_shows_the_sky_tinted_by_km() {
        let mut scene = Scene::new(sky(), Vec3::ZERO);
        let km = Vec3::new(0.9, 0.8, 0.5);
        scene.add(Plane::new(Transform::new(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE), Material::mirror(km)));
        let c = trace(Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, -1.0, 0.0), &scene, 0, 5, &mut rng());
        assert!(close(c, km * sky()), "got {c:?}");
    }

    #[test]
    fn at_depth_one_mirrors_are_black() {
        // lecture 9 slide 18: the reflection ray is already out of depth
        let mut scene = Scene::new(sky(), Vec3::ZERO);
        scene.add(Plane::new(Transform::new(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE), Material::mirror(Vec3::ONE)));
        let c = trace(Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, -1.0, 0.0), &scene, 0, 1, &mut rng());
        assert_eq!(c, Vec3::ZERO);
    }

    #[test]
    fn facing_mirrors_stop_at_the_depth_limit() {
        // two mirrors facing each other: without a limit this never returns
        let mut scene = Scene::new(sky(), Vec3::ZERO);
        let m = Material::mirror(Vec3::splat(0.5));
        scene.add(Plane::new(Transform::new(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE), m.clone()));
        scene.add(Plane::new(Transform::new(Vec3::new(0.0, 2.0, 0.0), Quat::IDENTITY, Vec3::ONE), m));
        let c = trace(Vec3::new(0.0, 1.0, 0.0), Vec3::Y, &scene, 0, 10, &mut rng());
        assert!(c.is_finite());
    }

    #[test]
    fn clear_glass_ball_head_on_shows_mostly_what_is_behind() {
        // straight through the center: two boundaries, each passes 1 - 0.04
        let mut scene = Scene::new(sky(), Vec3::ZERO);
        let s = Transform::new(Vec3::new(0.0, 0.0, -5.0), Quat::IDENTITY, Vec3::ONE);
        scene.add(Sphere::new(s, Material::glass(1.5, Vec3::ONE)));
        let c = trace(Vec3::ZERO, -Vec3::Z, &scene, 0, 8, &mut rng());
        // everything ends in the sky; nearly all light gets through, none is lost
        assert!((c - sky()).length() < 0.02, "got {c:?}");
    }

    // ---------- render (phase 5a) ----------

    #[test]
    fn many_samples_of_a_flat_background_average_to_it() {
        use crate::camera::Camera;
        let scene = Scene::new(sky(), Vec3::ZERO);
        let cam = Camera::new(Vec3::ZERO, -Vec3::Z, Vec3::Y, 60.0, 1.0);
        let mut film = Film::new(8, 8);
        render(&cam, &scene, &mut film, 5, 16);
        assert!(film.pixels.iter().all(|&p| close(p, sky())));
    }

    #[test]
    fn same_scene_renders_identically_twice() {
        // per-row seeds: the random jitter repeats exactly
        use crate::camera::Camera;
        let mut scene = Scene::new(sky(), Vec3::ZERO);
        scene.add(Sphere::new(Transform::new(Vec3::new(0.0, 0.0, -4.0), Quat::IDENTITY, Vec3::ONE),
            Material::glass(1.5, Vec3::ONE)));
        let cam = Camera::new(Vec3::ZERO, -Vec3::Z, Vec3::Y, 40.0, 1.0);
        let (mut a, mut b) = (Film::new(16, 16), Film::new(16, 16));
        render(&cam, &scene, &mut a, 8, 4);
        render(&cam, &scene, &mut b, 8, 4);
        assert_eq!(a.pixels, b.pixels);
    }


        // ---------- diffuse lighting from the map (phase 5b) ----------

    #[test]
    fn cosine_samples_stay_above_the_surface_and_favor_the_normal() {
        let mut r = rng();
        let n = Vec3::new(0.3, 0.9, -0.2).normalize();
        let mut sum_cos = 0.0;
        let count = 20_000;
        for _ in 0..count {
            let w = cosine_sample_hemisphere(n, &mut r);
            assert!((w.length() - 1.0).abs() < 1e-4, "unit length");
            assert!(w.dot(n) >= 0.0, "never below the surface");
            sum_cos += w.dot(n);
        }
        // for pdf = cos / pi, the average cosine is exactly 2/3
        let mean = sum_cos / count as f32;
        assert!((mean - 2.0 / 3.0).abs() < 0.01, "mean cos = {mean}");
    }

    #[test]
    fn white_furnace_matte_ball_in_uniform_light_shows_its_color() {
        // "furnace test": a convex matte ball inside a map that is 1.0 everywhere.
        // Every bounce ray escapes and sees 1.0, so every sample is exactly kd.
        use crate::env::EnvMap;
        use crate::texture::Texture;
        let mut scene = Scene::new(Vec3::ZERO, Vec3::ZERO);
        scene.set_env(EnvMap::new(Texture { w: 4, h: 2, texels: vec![Vec3::ONE; 8] }, 0.0));
        scene.importance_sampling = false;      // 5b's estimator: exactly kd every sample
        let kd = Vec3::new(0.5, 0.3, 0.8);
        scene.add(Sphere::new(Transform::new(Vec3::new(0.0, 0.0, -5.0), Quat::IDENTITY, Vec3::ONE),
            Material::lambert(kd)));
        let mut r = rng();
        for _ in 0..100 {
            let c = trace(Vec3::ZERO, -Vec3::Z, &scene, 0, 8, &mut r);
            assert!(close(c, kd), "got {c:?}");
        }
    }

    #[test]
    fn with_a_map_point_lights_are_ignored() {
        // the map is the only light: adding a point light changes nothing
        use crate::env::EnvMap;
        use crate::light::Light;
        use crate::texture::Texture;
        let make = |with_light: bool| {
            let mut scene = Scene::new(Vec3::ZERO, Vec3::splat(0.5));
            scene.set_env(EnvMap::new(Texture { w: 4, h: 2, texels: vec![Vec3::ONE; 8] }, 0.0));
            scene.add(Sphere::new(Transform::new(Vec3::new(0.0, 0.0, -5.0), Quat::IDENTITY, Vec3::ONE),
                Material::lambert(Vec3::splat(0.5))));
            if with_light { scene.add_lights(Light::new(Vec3::new(0.0, 5.0, 0.0), Vec3::splat(10.0))); }
            trace(Vec3::ZERO, -Vec3::Z, &scene, 0, 8, &mut rng())
        };
        assert_eq!(make(false), make(true));
    }

        // ---------- firefly clamp (phase 5c) ----------

    #[test]
    fn clamp_caps_brightness_but_keeps_the_color() {
        let sun = Vec3::new(60_000.0, 55_000.0, 40_000.0);
        let c = clamp_luminance(sun, 10.0);
        assert!((luminance(c) - 10.0).abs() < 1e-3);
        // same ratio between the channels: same hue, just dimmer
        assert!(((c.x / c.z) - (sun.x / sun.z)).abs() < 1e-4);
    }

    #[test]
    fn clamp_leaves_ordinary_light_alone() {
        let sky = Vec3::new(0.6, 0.8, 1.2);
        assert_eq!(clamp_luminance(sky, 10.0), sky);
        assert_eq!(clamp_luminance(sky, f32::INFINITY), sky);
    }

    // ---------- importance sampling in the shading (phase 5e) ----------

    #[test]
    fn power_heuristic_weights_for_one_direction_sum_to_one() {
        for (a, b) in [(1.0, 1.0), (5.0, 0.1), (0.0, 3.0), (1e-6, 2.0)] {
            assert!((power_heuristic(a, b) + power_heuristic(b, a) - 1.0).abs() < 1e-6);
        }
        assert_eq!(power_heuristic(0.0, 0.0), 0.0, "no NaN when neither could pick it");
    }

    // A matte floor under a dim sky with one tiny, very bright "sun" pixel.
    fn sunny_floor(importance: bool) -> Scene {
        use crate::env::EnvMap;
        use crate::texture::Texture;
        let (w, h) = (32, 16);
        let mut texels = vec![Vec3::splat(0.2); w * h];
        texels[5 * w + 20] = Vec3::splat(5000.0);       // the sun, above the horizon
        let mut scene = Scene::new(Vec3::ZERO, Vec3::ZERO);
        scene.set_env(EnvMap::new(Texture { w, h, texels }, 0.0));
        scene.add(Plane::new(Transform::new(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE),
            Material::lambert(Vec3::splat(0.5))));
        scene.importance_sampling = importance;
        scene
    }

    // mean and variance of the floor's brightness over n samples
    fn floor_stats(scene: &Scene, n: usize) -> (f64, f64) {
        let mut r = rng();
        let (mut sum, mut sum_sq) = (0.0f64, 0.0f64);
        for _ in 0..n {
            let v = luminance(trace(Vec3::new(0.0, 1.0, 0.0), -Vec3::Y, scene, 0, 4, &mut r)) as f64;
            sum += v;
            sum_sq += v * v;
        }
        let mean = sum / n as f64;
        (mean, sum_sq / n as f64 - mean * mean)
    }

    #[test]
    fn importance_sampling_agrees_with_cosine_but_is_far_less_noisy() {
        // same answer (both are unbiased), very different noise
        let (mean_cos, var_cos) = floor_stats(&sunny_floor(false), 400_000);
        let (mean_mis, var_mis) = floor_stats(&sunny_floor(true), 40_000);
        let rel = (mean_mis - mean_cos).abs() / mean_cos;
        eprintln!("cosine: mean {mean_cos:.3} var {var_cos:.1} | mis: mean {mean_mis:.3} var {var_mis:.1} | {:.0}x less variance",
            var_cos / var_mis);
        assert!(rel < 0.05, "means differ: cosine {mean_cos}, mis {mean_mis}");
        assert!(var_mis * 20.0 < var_cos, "variance: cosine {var_cos}, mis {var_mis}");
    }

    #[test]
    fn white_furnace_still_averages_to_kd_with_importance_sampling() {
        use crate::env::EnvMap;
        use crate::texture::Texture;
        let mut scene = Scene::new(Vec3::ZERO, Vec3::ZERO);
        scene.set_env(EnvMap::new(Texture { w: 8, h: 4, texels: vec![Vec3::ONE; 32] }, 0.0));
        let kd = Vec3::splat(0.5);
        scene.add(Sphere::new(Transform::new(Vec3::new(0.0, 0.0, -5.0), Quat::IDENTITY, Vec3::ONE),
            Material::lambert(kd)));
        let mut r = rng();
        let n = 20_000;
        let mut sum = Vec3::ZERO;
        for _ in 0..n { sum += trace(Vec3::ZERO, -Vec3::Z, &scene, 0, 8, &mut r); }
        let mean = sum / n as f32;
        assert!((mean - kd).length() < 0.01, "got {mean:?}");
    }

    #[test]
    fn a_blocked_sun_casts_a_shadow() {
        // a big box (sphere) between the floor point and the sun: the light sample is blocked
        let open = sunny_floor(true);
        let mut shaded = sunny_floor(true);
        shaded.add(Sphere::new(Transform::new(Vec3::new(0.0, 3.0, 0.0), Quat::IDENTITY, Vec3::splat(2.5)),
            Material::lambert(Vec3::ZERO)));
        let (lit, _) = floor_stats(&open, 4_000);
        let (dark, _) = floor_stats(&shaded, 4_000);
        assert!(dark < lit * 0.2, "lit {lit}, under the blocker {dark}");
    }
}