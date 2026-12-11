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
use crate::obj::{load_obj, load_obj_groups};
use crate::shapes::Shape;


// Phase 1 check: the park map as the background, seen from two directions,
// and the same render saved two ways (clipped vs tone mapped, slide 12).
pub fn phase1_env_demo() {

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
    render(&ahead, &scene, &mut film, 5,1);
    film.save_tonemapped("phase1_ahead.png", 1.0);
    film.save("phase1_ahead_clipped.png");          // no tone map: everything > 1 goes white

    // looking toward the sun, to check the lookup puts it where the map says
    let at_sun = Camera::new(eye, sun_dir, Vec3::Y, 70.0, film.aspect());
    let start = std::time::Instant::now();
    render(&at_sun, &scene, &mut film, 5,1);
    eprintln!("env render: {:?}", start.elapsed());
    film.save_tonemapped("phase1_sun.png", 1.0);
}

// Phase 2 check: chrome, glass and matte balls in the park (lecture 17 slide 3),
// plus the same glass ball at four depth limits (lecture 10 slide 21).
pub fn phase2_mirror_glass_demo() {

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
    render(&cam, &scene, &mut film, 8,1);
    eprintln!("phase 2 render: {:?}", start.elapsed());
    film.save_tonemapped("phase2_balls.png", 1.0);

    // depth strip: close-up on the glass ball
    let close_up = Camera::new(Vec3::new(0.0, 0.2, 3.0), Vec3::ZERO, Vec3::Y, 35.0, 1.0);
    let mut small = Film::new(400, 400);
    for depth in [1, 2, 3, 8] {
        render(&close_up, &scene, &mut small, depth,1);
        small.save_tonemapped(&format!("phase2_glass_depth_{depth}.png"), 1.0);
    }
}

pub fn phase3_bvh_demo() {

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
        render(&cam, &scene, &mut film, 8,1);
        eprintln!("{label:>5}: {:?}", start.elapsed());
        film.save_tonemapped(&format!("phase3_pawns_{label}.png"), 1.0);
    }
    USE_BVH.store(true, Ordering::Relaxed);
}

pub fn phase5a_spp_demo() {

    let scene = balls_scene();
    let mut film = Film::new(1024, 576);
    let cam = Camera::new(Vec3::new(0.0, 0.4, 5.5), Vec3::ZERO, Vec3::Y, 38.0, film.aspect());

    for spp in [1, 16] {
        let start = std::time::Instant::now();
        render(&cam, &scene, &mut film, 8, spp);
        eprintln!("{spp:>2} spp: {:?}", start.elapsed());
        film.save_tonemapped(&format!("phase5a_balls_{spp}spp.png"), 1.0);
    }
}

// phase 5b: the three balls standing on a matte floor, lit only by the map.
// (the point light from balls_scene is ignored once there is a map)
pub fn balls_on_floor_scene() -> Scene {

    let mut scene = balls_scene();
    // floor at the bottom of the balls (radius 0.8, centers at y = 0)
    let floor = Transform::new(Vec3::new(0.0, -0.8, 0.0), Quat::IDENTITY, Vec3::ONE);
    scene.add(Plane::new(floor, Material::lambert(Vec3::splat(0.5))));
    scene
}

// Phase 5b check: diffuse lighting from the map, cosine-weighted sampling.
pub fn phase5b_diffuse_demo() {

    let mut scene = balls_on_floor_scene();
    scene.importance_sampling = false;
    let mut film = Film::new(1024, 576);
    let cam = Camera::new(Vec3::new(0.0, 0.9, 5.5), Vec3::new(0.0, -0.2, 0.0), Vec3::Y, 38.0, film.aspect());

    let start = std::time::Instant::now();
    render(&cam, &scene, &mut film, 8, 16);
    eprintln!("5b, 16 spp: {:?}", start.elapsed());
    film.save_tonemapped("phase5b_cosine_16spp.png", 1.0);
}

// Phase 5c check: the same scene with the firefly clamp on.
pub fn phase5c_clamp_demo() {

    let mut scene = balls_on_floor_scene();
    scene.firefly_clamp = 10.0;      // the map's sky is about 1, the sun about 59,000
    scene.importance_sampling = false;

    let mut film = Film::new(1024, 576);
    let cam = Camera::new(Vec3::new(0.0, 0.9, 5.5), Vec3::new(0.0, -0.2, 0.0), Vec3::Y, 38.0, film.aspect());

    let start = std::time::Instant::now();
    render(&cam, &scene, &mut film, 8, 16);
    eprintln!("5c, 16 spp, clamp 10: {:?}", start.elapsed());
    film.save_tonemapped("phase5c_clamped_16spp.png", 1.0);

}

pub fn phase5e_mis_demo() {

    let mut scene = balls_on_floor_scene();
    scene.firefly_clamp = 10.0;

    let mut film = Film::new(1024, 576);
    let cam = Camera::new(Vec3::new(0.0, 0.9, 5.5), Vec3::new(0.0, -0.2, 0.0), Vec3::Y, 38.0, film.aspect());

    let start = std::time::Instant::now();
    render(&cam, &scene, &mut film, 8, 16);
    eprintln!("5e, 16 spp, importance + MIS: {:?}", start.elapsed());
    film.save_tonemapped("phase5e_mis_16spp.png", 1.0);
}

// Phase 5d check: importance sampling on the real park map.
// How often does a sample land on the sun, importance vs uniform?
// And a picture of where 20,000 importance samples land on the map.
pub fn phase5d_sampling_demo() {

    let start = std::time::Instant::now();
    let env = EnvMap::load("assets/green_point_park_4k.exr", 0.0);
    eprintln!("load + build tables: {:?}", start.elapsed());

    let sun_dir = env.uv_to_dir(Vec2::new(2386.5 / 4096.0, 641.5 / 2048.0));
    let near_sun = |d: Vec3| d.dot(sun_dir) > 2f32.to_radians().cos();   // within 2 degrees

    let mut rng = StdRng::seed_from_u64(5);
    let n = 100_000;
    let (mut hits_importance, mut hits_uniform) = (0, 0);
    for _ in 0..n {
        let (d, _) = env.sample(rng.random(), rng.random());
        if near_sun(d) { hits_importance += 1; }

        // a uniformly random direction on the sphere, for comparison
        let z: f32 = rng.random_range(-1.0..1.0);
        let phi: f32 = rng.random_range(0.0..TAU);
        let r = (1.0 - z * z).sqrt();
        if near_sun(Vec3::new(r * phi.cos(), z, r * phi.sin())) { hits_uniform += 1; }
    }
    eprintln!("samples within 2 deg of the sun: importance {:.2}%, uniform {:.3}%",
        100.0 * hits_importance as f32 / n as f32, 100.0 * hits_uniform as f32 / n as f32);

    // picture: the map, darkened, with a red dot where each sample landed
    let (w, h) = (1024u32, 512u32);
    let mut film = Film::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let uv = Vec2::new((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
            let c = env.environment(env.uv_to_dir(uv));
            film.set_pixel(x, y, crate::film::tone_map(c, 1.0) * 0.35);
        }
    }
    for _ in 0..20_000 {
        let (d, _) = env.sample(rng.random(), rng.random());
        let uv = env.dir_to_uv(d);
        let x = ((uv.x * w as f32) as u32).min(w - 1);
        let y = ((uv.y * h as f32) as u32).min(h - 1);
        film.set_pixel(x, y, Vec3::new(1.0, 0.1, 0.1));
    }
    film.save("phase5d_where_samples_land.png");
}

// Phase 5f measurement: how noisy is each method at each sample count?
// Noise = RMSE (root mean square error) against a 1024-spp reference render,
// compared on tone-mapped values (what you actually see). Same scene, camera,
// resolution and seed for every run; only the sampling method and spp change.
pub fn phase5f_noise_demo() {

    let (w, h) = (512, 288);
    let cam_for = |film: &Film| Camera::new(Vec3::new(0.0, 0.9, 5.5), Vec3::new(0.0, -0.2, 0.0), Vec3::Y, 38.0, film.aspect());

    let render_with = |importance: bool, spp: u32| -> (Film, std::time::Duration) {
        let mut scene = balls_on_floor_scene();
        scene.importance_sampling = importance;
        scene.firefly_clamp = 10.0;
        let mut film = Film::new(w, h);
        let cam = cam_for(&film);
        let start = std::time::Instant::now();
        render(&cam, &scene, &mut film, 8, spp);
        (film, start.elapsed())
    };

    let (reference, t_ref) = render_with(true, 1024);
    eprintln!("reference (importance + MIS, 1024 spp): {t_ref:?}");
    reference.save_tonemapped("phase5f_reference_1024spp.png", 1.0);

    let rmse = |a: &Film, b: &Film| -> f32 {
        let sum: f32 = a.pixels.iter().zip(&b.pixels)
            .map(|(&p, &q)| (crate::film::tone_map(p, 1.0) - crate::film::tone_map(q, 1.0)).length_squared())
            .sum();
        (sum / (3 * a.pixels.len()) as f32).sqrt()
    };

    eprintln!("method          spp    time      RMSE vs reference");
    for (label, importance) in [("cosine", false), ("importance+MIS", true)] {
        for spp in [16, 64, 256] {
            let (film, t) = render_with(importance, spp);
            eprintln!("{label:<15} {spp:>4}  {:>7.2}s   {:.4}", t.as_secs_f32(), rmse(&film, &reference));
            film.save_tonemapped(&format!("phase5f_{label}_{spp}spp.png"), 1.0);
        }
    }
}

// The project's before/after pair: the same camera, balls and floor, lit two ways.
//   before: the renderer before this project: no map, a flat gray background,
//           two point lights, Phong shading (plus phase 2's mirror and glass)
//   after:  lit only by the HDR park map (importance sampling + MIS, 256 spp)
pub fn before_after_demo() {

    let mut film = Film::new(1024, 576);
    let cam = Camera::new(Vec3::new(0.0, 0.9, 5.5), Vec3::new(0.0, -0.2, 0.0), Vec3::Y, 38.0, film.aspect());

    // BEFORE: point lights and a flat background
    let mut before = Scene::new(Vec3::splat(0.5), Vec3::splat(0.1));
    before.add_lights(Light::new(Vec3::new(-4.0, 6.0, 5.0), Vec3::splat(0.8)));
    before.add_lights(Light::new(Vec3::new(5.0, 5.0, 2.0), Vec3::splat(0.5)));
    add_balls_and_floor(&mut before);

    let start = std::time::Instant::now();
    render(&cam, &before, &mut film, 8, 64);
    eprintln!("before (point lights, 64 spp): {:?}", start.elapsed());
    film.save_tonemapped("before_point_lights.png", 1.0);

    // AFTER: the same geometry, lit only by the map
    let mut after = Scene::new(Vec3::ZERO, Vec3::ZERO);
    after.set_env(EnvMap::load("assets/green_point_park_4k.exr", 0.0));
    after.firefly_clamp = 10.0;
    add_balls_and_floor(&mut after);

    let start = std::time::Instant::now();
    render(&cam, &after, &mut film, 8, 256);
    eprintln!("after (park map, 256 spp): {:?}", start.elapsed());
    film.save_tonemapped("after_park_map.png", 1.0);
}

// The chess scene. Glass_Chess.obj has the board and all 32 pieces in place,
// as named groups; each group becomes an Instance with its own material.
// map + yaw_deg: which HDR map lights it, and how far it is turned.
pub fn chess_scene(map: &str, yaw_deg: f32) -> Scene {

    let mut scene = Scene::new(Vec3::ZERO, Vec3::ZERO);
    scene.set_env(EnvMap::load(map, yaw_deg));
    scene.firefly_clamp = 10.0;

    // the model is in 3ds Max units: one square is 635 wide. Scale so a square is 1,
    // and lower it so the board's playing surface (y = 434) sits at y = 0
    let s = 1.0 / 635.0;
    let place = Transform::new(Vec3::new(0.0, -434.0 * s, 0.0), Quat::IDENTITY, Vec3::splat(s));

    let white = Material::glass(1.5, Vec3::splat(0.97));        // white pieces: clear glass
    let black = Material::mirror(Vec3::splat(0.3));             // black pieces: dark (black) chrome
    let light_square = Material::lambert(Vec3::new(0.80, 0.77, 0.70));
    let dark_square = Material::lambert(Vec3::new(0.10, 0.10, 0.11));
    let base = Material::lambert(Vec3::new(0.12, 0.06, 0.03));  // dark walnut frame

    for (name, mesh) in load_obj_groups("assets/Glass_Chess.obj") {
        let center = mesh.bounds().unwrap().centroid();
        let mat = if name == "Box01" {
            base.clone()
        } else if name.starts_with("Object") {
            // squares come in two kinds: raised boxes (5 quads = 10 triangles) and flat tops
            if mesh.num_tri() > 2 { dark_square.clone() } else { light_square.clone() }
        } else if center.z > 0.0 {
            white.clone()                                       // the side nearer the camera
        } else {
            black.clone()
        };
        scene.add(Instance::new(Arc::new(mesh), place, mat));
    }

    // the table, modeled in Blender (tableForImage.obj): its top surface is at
    // y = 0 in the file, so move it down to sit right under the board's frame,
    // whose bottom is at y = -0.39 after scaling
    let wood = Material::lambert(Vec3::new(0.28, 0.15, 0.07));       // oak, lighter than the frame
    let table = load_obj("assets/tableForImage.obj", wood.clone());
    let under_board = Transform::new(Vec3::new(0.0, -0.39, 0.0), Quat::IDENTITY, Vec3::ONE);
    scene.add(Instance::new(Arc::new(table), under_board, wood));

    scene
}

// The hero image: the chess scene at full size. Takes a while: run it once,
// at the end. Usage: cargo run --release -- final [spp]   (default 256)
pub fn chess_final_render() {

    let spp: u32 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(256);
    let scene = chess_scene("assets/glasshouse_sunset_4k.exr", 60.0);
    let mut film = Film::new(1920, 1080);
    let cam = Camera::new(Vec3::new(2.0, 5.5, 15.0), Vec3::new(0.0, 0.9, -0.5), Vec3::Y, 42.0, film.aspect());

    eprintln!("rendering 1920x1080 at {spp} spp...");
    let start = std::time::Instant::now();
    render(&cam, &scene, &mut film, 8, spp);
    eprintln!("hero render: {:?}", start.elapsed());
    film.save_tonemapped(&format!("hero_chess_{spp}spp.png"), 1.0);
}


pub fn earth_demo() {
   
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

    render(&cam, &text_scene, &mut film, 5,1);
    eprintln!("spot render: {:?}", start.elapsed());
    film.save("earth.png");
    


    render(&cam1, &text_scene, &mut film, 5,1);
    film.save("earth1.png");


    render(&cam2, &text_scene, &mut film, 5,1);
    film.save("earth2.png")
    
    
}

pub fn balls_scene() -> Scene {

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

    scene
}

// the same three balls in any map, turned by yaw_deg
pub fn balls_scene_in(map: &str, yaw_deg: f32) -> Scene {

    // the map is the only light: no point lights, no ambient
    let mut scene = Scene::new(Vec3::ZERO, Vec3::ZERO);
    scene.set_env(EnvMap::load(map, yaw_deg));

    let ball = |x: f32| Transform::new(Vec3::new(x, 0.0, 0.0), Quat::IDENTITY, Vec3::splat(0.8));
    scene.add(Sphere::new(ball(-1.8), Material::mirror(Vec3::splat(0.95))));     // chrome
    scene.add(Sphere::new(ball(0.0), Material::glass(1.5, Vec3::ONE)));          // clear glass
    scene.add(Sphere::new(ball(1.8), Material::new(Vec3::splat(0.6), Vec3::splat(0.3), 40.0))); // matte

    scene
}

pub fn balls_showcase() {

    let mut scene = balls_scene_in("assets/glasshouse_sunset_4k.exr", 0.0);
    scene.firefly_clamp = 10.0;

    let mut film = Film::new(1024, 576);
    let views = [
        ("front", Vec3::new(0.0, 0.9, 5.5), Vec3::new(0.0, -0.2, 0.0)),
        ("high_left", Vec3::new(-4.5, 2.8, 3.8), Vec3::new(0.0, -0.3, 0.0)),
        ("low_right", Vec3::new(3.2, -0.25, 3.0), Vec3::new(-0.6, 0.0, 0.0)),
    ];
    for (name, eye, target) in views {
        let cam = Camera::new(eye, target, Vec3::Y, 38.0, film.aspect());
        let start = std::time::Instant::now();
        render(&cam, &scene, &mut film, 8, 256);
        eprintln!("{name}: {:?}", start.elapsed());
        film.save_tonemapped(&format!("showcase_balls_{name}_256spp.png"), 1.0);
    }
}


// chrome, glass and matte balls on a matte floor (the geometry both halves share)
fn add_balls_and_floor(scene: &mut Scene) {

    let ball = |x: f32| Transform::new(Vec3::new(x, 0.0, 0.0), Quat::IDENTITY, Vec3::splat(0.8));
    scene.add(Sphere::new(ball(-1.8), Material::mirror(Vec3::splat(0.95))));     // chrome
    scene.add(Sphere::new(ball(0.0), Material::glass(1.5, Vec3::ONE)));          // clear glass
    scene.add(Sphere::new(ball(1.8), Material::new(Vec3::new(0.10, 0.25, 0.70), Vec3::splat(0.3), 40.0))); // matte blue

    let floor = Transform::new(Vec3::new(0.0, -0.8, 0.0), Quat::IDENTITY, Vec3::ONE);
    scene.add(Plane::new(floor, Material::lambert(Vec3::new(0.30, 0.17, 0.08))));    // coffee brown
}


