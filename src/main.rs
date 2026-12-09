mod ray;
mod camera;
mod film;
mod sphere;
mod render;
mod material; 
mod transform;
mod shapes;
mod plane;
mod scene;
mod light;
mod polymesh;
mod obj;
mod texture;
mod env;
mod bvh;
mod instance;
mod lathe;
use glam::{Vec3, Quat, Vec2};
use crate::camera::Camera;
use crate::film::Film;
use crate::sphere::Sphere;
use crate::render::render;
use crate::material::Material;
use crate::transform::Transform;
use crate::plane::Plane;
use crate::scene::Scene;
use crate::light::Light;
use crate::polymesh::PolyMesh;
use crate::obj::load_obj;
use crate::texture::Texture;
use crate::env::EnvMap;
use crate::instance::Instance;
use crate::lathe::{lathe, pawn_profile};
use crate::bvh::USE_BVH;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use rand::{RngExt, SeedableRng, rngs::StdRng};
use std::f32::consts::TAU;


use std::f32::consts::PI;

// Phase 1 check: the park map as the background, seen from two directions,
// and the same render saved two ways (clipped vs tone mapped, slide 12).
fn phase1_env_demo() {

    let env = EnvMap::load("assets/green_point_park_4k.exr", 0.0);

    // the sun: the brightest pixel of this map is at (2386, 641) of 4096 x 2048
    let sun_uv = Vec2::new(2386.5 / 4096.0, 641.5 / 2048.0);
    let sun_dir = env.uv_to_dir(sun_uv);
    eprintln!("sun direction {sun_dir}, elevation {:.1} deg",
        sun_dir.y.asin().to_degrees());

    let mut scene = Scene::new(Vec3::ZERO, Vec3::splat(0.1));
    scene.set_env(env);

    let mut film = Film::new(1024, 576);
    let eye = Vec3::ZERO;

    // looking straight ahead (-z): the center of the map
    let ahead = Camera::new(eye, -Vec3::Z, Vec3::Y, 70.0, film.aspect());
    render(&ahead, &scene, &mut film, 5);
    film.save_tonemapped("phase1_ahead.png", 1.0);
    film.save("phase1_ahead_clipped.png");          // no tone map: everything > 1 goes white

    // looking toward the sun, to check the lookup puts it where the map says
    let at_sun = Camera::new(eye, sun_dir, Vec3::Y, 70.0, film.aspect());
    let start = std::time::Instant::now();
    render(&at_sun, &scene, &mut film, 5);
    eprintln!("env render: {:?}", start.elapsed());
    film.save_tonemapped("phase1_sun.png", 1.0);
}

// Phase 2 check: chrome, glass and matte balls in the park (lecture 17 slide 3),
// plus the same glass ball at four depth limits (lecture 10 slide 21).
fn phase2_mirror_glass_demo() {

    let env = EnvMap::load("assets/green_point_park_4k.exr", 0.0);
    let sun_dir = env.uv_to_dir(Vec2::new(2386.5 / 4096.0, 641.5 / 2048.0));

    let mut scene = Scene::new(Vec3::ZERO, Vec3::splat(0.15));
    scene.set_env(env);

    // until phase 5 lights the matte ball from the map, a far point light
    // in the sun's direction stands in for the sun
    scene.add_lights(Light::new(sun_dir * 100.0, Vec3::splat(1.0)));

    let ball = |x: f32| Transform::new(Vec3::new(x, 0.0, 0.0), Quat::IDENTITY, Vec3::splat(0.8));
    scene.add(Sphere::new(ball(-1.8), Material::mirror(Vec3::splat(0.95))));     // chrome
    scene.add(Sphere::new(ball(0.0), Material::glass(1.5, Vec3::ONE)));          // clear glass
    scene.add(Sphere::new(ball(1.8), Material::new(Vec3::splat(0.6), Vec3::splat(0.3), 40.0))); // matte

    let mut film = Film::new(1024, 576);
    let cam = Camera::new(Vec3::new(0.0, 0.4, 5.5), Vec3::ZERO, Vec3::Y, 38.0, film.aspect());

    let start = std::time::Instant::now();
    render(&cam, &scene, &mut film, 8);
    eprintln!("phase 2 render: {:?}", start.elapsed());
    film.save_tonemapped("phase2_balls.png", 1.0);

    // depth strip: close-up on the glass ball
    let close_up = Camera::new(Vec3::new(0.0, 0.2, 3.0), Vec3::ZERO, Vec3::Y, 35.0, 1.0);
    let mut small = Film::new(400, 400);
    for depth in [1, 2, 3, 8] {
        render(&close_up, &scene, &mut small, depth);
        small.save_tonemapped(&format!("phase2_glass_depth_{depth}.png"), 1.0);
    }
}

fn phase3_bvh_demo() {

    let env = EnvMap::load("assets/green_point_park_4k.exr", 0.0);
    let mut scene = Scene::new(Vec3::ZERO, Vec3::ZERO);
    scene.set_env(env);

    // one mesh, shared by every instance through the Arc
    let pawn = Arc::new(lathe(&pawn_profile(), 128, Material::lambert(Vec3::ONE)));
    eprintln!("pawn mesh: {} triangles", pawn.num_tri());

    for row in 0..4 {
        for col in 0..4 {
            let place = Transform::new(Vec3::new(col as f32 - 1.5, 0.0, row as f32 - 1.5), Quat::IDENTITY, Vec3::ONE);
            let mat = if (row + col) % 2 == 0 { Material::glass(1.5, Vec3::ONE) }
                      else { Material::mirror(Vec3::splat(0.9)) };
            scene.add(Instance::new(Arc::clone(&pawn), place, mat));
        }
    }
    eprintln!("16 instances = {} triangles drawn, {} stored", 16 * pawn.num_tri(), pawn.num_tri());

    let mut film = Film::new(640, 360);
    let cam = Camera::new(Vec3::new(0.0, 3.2, 4.8), Vec3::new(0.0, 0.3, 0.0), Vec3::Y, 40.0, film.aspect());

    for (label, on) in [("bvh", true), ("brute", false)] {
        USE_BVH.store(on, Ordering::Relaxed);
        let start = std::time::Instant::now();
        render(&cam, &scene, &mut film, 8);
        eprintln!("{label:>5}: {:?}", start.elapsed());
        film.save_tonemapped(&format!("phase3_pawns_{label}.png"), 1.0);
    }
    USE_BVH.store(true, Ordering::Relaxed);
}

fn earth_demo() {
   
    //setting the color of the background 
    let background = Vec3::new(0.2,0.2,0.2);

    //creating the scene based on our background
    let mut scenes = Scene::new(background, Vec3::splat(0.1));
    let mut scene2 = Scene::new(background, Vec3::splat(0.2));
    let mut scene3 = Scene::new(background, Vec3::splat(0.15));
    let mut text_scene = Scene::new(Vec3::ZERO, Vec3::splat(0.1));
    
    //creating the light or lights that will be used in the image
    let light1 = Light::new(Vec3::new(3.0, 3.0, 5.0),   Vec3::splat(0.8));
    let light2 = Light::new(Vec3::new(-5.0, 3.0, -2.0), Vec3::splat(0.8));
    let light3 = Light::new(Vec3::new(4.0, 2.0, -4.0), Vec3::splat(0.8));

    scenes.add_lights(light1);
    scenes.add_lights(light2);

    scene2.add_lights(light3);
    scene2.add_lights(light1);

    scene3.add_lights(light2);
    scene3.add_lights(light3);

    text_scene.add_lights(light1);
    text_scene.add_lights(light2);
    text_scene.add_lights(light3);

    //creating the film 
    let mut film = Film::new(1024, 768);
    let mut film1 = Film::new(256, 192);

    let earth_tex = Arc::new(Texture::load("textures/earth-map.jpg"));
    let tex_mat = Material::textured(earth_tex, Vec3::splat(0.3), 50.0);
    let earth = Sphere::new(Transform::new(Vec3::ZERO, Quat::IDENTITY, Vec3::splat(1.0)), tex_mat);

    //adding the stars 
    let mut rng = StdRng::seed_from_u64(7);
    let ambient = 0.1;

    for _ in 0..500{

        let z: f32 = rng.random_range(-1.0..1.0);
        let phi: f32 = rng.random_range(0.0..TAU);
        let r = (1.0 - z * z).sqrt();
        let dir = Vec3::new(r * phi.cos(), z, r * phi.sin());

        let dist: f32 = rng.random_range(40.0..60.0);          // well past the lights
        let size: f32 = rng.random_range(0.06..0.15);

        // diffuse * ambient >= 1, so every side of the star is full white;
        // a small random tint gives bluish and yellowish stars
        let tint = Vec3::new(
            rng.random_range(0.8..1.0),
            rng.random_range(0.85..1.0),
            rng.random_range(0.8..1.0),
        );
        let star_mat = Material::lambert(tint * (1.0 / ambient));

        text_scene.add(Sphere::new(
            Transform::new(dir * dist, Quat::IDENTITY, Vec3::splat(size)),
            star_mat,
        ));
    }

    text_scene.add(earth);

    //different camera angles to view the mesh from 
    let cam = Camera::new(Vec3::new(0.0, 1.2, 4.5), Vec3::ZERO, Vec3::Y, 
    35.0, film.aspect());
    let cam1 = Camera::new(Vec3::new(-4.5, 0.8, 0.5), Vec3::ZERO, Vec3::Y, 
    35.0, film.aspect());
    let cam2 = Camera::new(Vec3::new(1.2, 0.5, -4.6), Vec3::ZERO, Vec3::Y, 
    35.0, film.aspect());

    //render the images, showing all the hits and ray intersects
    let start = std::time::Instant::now();

    render(&cam, &text_scene, &mut film, 5);
    eprintln!("spot render: {:?}", start.elapsed());
    film.save("earth.png");
    


    render(&cam1, &text_scene, &mut film, 5);
    film.save("earth1.png");


    render(&cam2, &text_scene, &mut film, 5);
    film.save("earth2.png")
    
    
}

fn main() {

    match std::env::args().nth(1).as_deref() {
        Some("earth") => earth_demo(),
        Some("phase1") => phase1_env_demo(),
        Some("phase2") => phase2_mirror_glass_demo(),
        _ => phase3_bvh_demo(),
    }
}