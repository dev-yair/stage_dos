use glam::Vec3;
use crate::camera::Camera;
use crate::film::Film;
use crate::scene::Scene;
use crate::shapes::Hit;



pub fn render(cam: &Camera, scene: &Scene, film: &mut Film){

    use rayon::prelude::*;

    let w = film.width;
    let hei = film.height;


    film.pixels.par_chunks_mut(w as usize).enumerate().for_each(|(y,row)|{
        for (x, px) in row.iter_mut().enumerate(){
            
            let s = (x as f32 + 0.5) / w as f32;
            let t = 1.0 - ( y as f32 + 0.5) / hei as f32;

            let pix_ray = cam.ray(s,t);

            let maybe_hit = scene.closest_hit(pix_ray.origin(), 
                    pix_ray.direction(), 1e-3, f32::INFINITY);

            let color = match maybe_hit{
                Some(h) => shade_pixel(&h, scene, pix_ray.direction()),
                None => scene.miss(pix_ray.direction()), // was: scene.background
            };

            *px = color;
        }
    });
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

        if scene.any_hit(hit.p, l, 1e-3, direc_length){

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