use glam::Vec3;
use crate::camera::Camera;
use crate::film::Film;
use crate::scene::Scene;
use crate::shapes::Hit;

//to prevent shadow acne
pub const EPS: f32 = 1e-3;


//adding max_depth
//how many nouces a path may take(lecture 9), 1 = camera rays only, so mirrors
//and glass come out black
pub fn render(cam: &Camera, scene: &Scene, film: &mut Film, max_depth: u32){

    use rayon::prelude::*;

    let w = film.width;
    let hei = film.height;


    film.pixels.par_chunks_mut(w as usize).enumerate().for_each(|(y,row)|{
        for (x, px) in row.iter_mut().enumerate(){
            
            let s = (x as f32 + 0.5) / w as f32;
            let t = 1.0 - ( y as f32 + 0.5) / hei as f32;

            let pix_ray = cam.ray(s,t);

            //closest hit/ shagde / miss logic has been moved into trace, 
            //thi si sso reflection adn refraction rays can reuse it 
            *px = trace(pix_ray.origin(), pix_ray.direction(), scene, 0, max_depth);
        }
    });
}

//color(ray, depth) from lecture 10 slide 22: the light arriving along the ray e + t
//calls itself for mirror and glass hits, one level deeper each time
pub fn trace(e: Vec3, d: Vec3, scene: &Scene, depth: u32, max_depth: u32) -> Vec3{

    if depth >= max_depth {return Vec3::ZERO; }         // out of depth : black

    let d = d.normalize();                              //refelct / refract / Schlick assume a unit d 

    let hit = match scene.closest_hit(e, d, EPS, f32::INFINITY){
        Some(h) => h,
        None => return scene.miss(d),
    };

    //local shading: ambient + lights (black for pure mirror and galss, kd = 0)
    let mut color = shade_pixel(&hit, scene, d);

    if hit.mat.is_glass(){
        color += shade_glass(&hit, d, scene, depth, max_depth);
    }
    else if hit.mat.is_mirror(){
        // L += km * color(reflection ray)    lecture 9 slide 15
        let r = reflect(d, hit.n);
        color += hit.mat.km * trace(hit.p, r, scene, depth + 1, max_depth);
    }
    color
}

//Glass hit makes two rays (lecture 10 slide 20), a refleciton ray weighted by the Fresnel 
//reflectance R, and a refraction ray weighted by 1 - R 
fn shade_glass(hit: &Hit, d: Vec3, scene: &Scene, depth: u32, max_depth: u32) -> Vec3{
    
    let n = hit.n;                      //face that incomign ray
    let ior = hit.mat.ior;

    //entering: air -> glass, eta = 1 / 1.5; leaving: glass -> air eta = 1.5
    //n is flipped for us when leaving

    let eta = if hit.front_face{1.0/ior} else {ior};

    let r_dir = reflect(d, n);

    match refract(d, n, eta){

        //total internal reflection: no refracted ray R = 1
        None => trace(hit.p, r_dir, scene, depth + 1, max_depth), 

        Some(t_dir) => {
            //Schlick needs the cosine on the AIR side
            let cos_air = if hit.front_face {-d.dot(n)} else {-t_dir.dot(n)};
            let r = schlick(cos_air, ior);

            let reflected = trace(hit.p, r_dir, scene, depth + 1, max_depth);
            let refracted = trace(hit.p, t_dir, scene, depth + 1, max_depth);

            r * reflected + (1.0 - r) * hit.mat.kt * refracted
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
        assert!(close(trace(Vec3::ZERO, Vec3::Z, &scene, 0, 5), sky()));
    }

    #[test]
    fn mirror_floor_shows_the_sky_tinted_by_km() {
        let mut scene = Scene::new(sky(), Vec3::ZERO);
        let km = Vec3::new(0.9, 0.8, 0.5);
        scene.add(Plane::new(Transform::new(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE), Material::mirror(km)));
        let c = trace(Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, -1.0, 0.0), &scene, 0, 5);
        assert!(close(c, km * sky()), "got {c:?}");
    }

    #[test]
    fn at_depth_one_mirrors_are_black() {
        // lecture 9 slide 18: the reflection ray is already out of depth
        let mut scene = Scene::new(sky(), Vec3::ZERO);
        scene.add(Plane::new(Transform::new(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE), Material::mirror(Vec3::ONE)));
        let c = trace(Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, -1.0, 0.0), &scene, 0, 1);
        assert_eq!(c, Vec3::ZERO);
    }

    #[test]
    fn facing_mirrors_stop_at_the_depth_limit() {
        // two mirrors facing each other: without a limit this never returns
        let mut scene = Scene::new(sky(), Vec3::ZERO);
        let m = Material::mirror(Vec3::splat(0.5));
        scene.add(Plane::new(Transform::new(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE), m.clone()));
        scene.add(Plane::new(Transform::new(Vec3::new(0.0, 2.0, 0.0), Quat::IDENTITY, Vec3::ONE), m));
        let c = trace(Vec3::new(0.0, 1.0, 0.0), Vec3::Y, &scene, 0, 10);
        assert!(c.is_finite());
    }

    #[test]
    fn clear_glass_ball_head_on_shows_mostly_what_is_behind() {
        // straight through the center: two boundaries, each passes 1 - 0.04
        let mut scene = Scene::new(sky(), Vec3::ZERO);
        let s = Transform::new(Vec3::new(0.0, 0.0, -5.0), Quat::IDENTITY, Vec3::ONE);
        scene.add(Sphere::new(s, Material::glass(1.5, Vec3::ONE)));
        let c = trace(Vec3::ZERO, -Vec3::Z, &scene, 0, 8);
        // everything ends in the sky; nearly all light gets through, none is lost
        assert!((c - sky()).length() < 0.02, "got {c:?}");
    }
}