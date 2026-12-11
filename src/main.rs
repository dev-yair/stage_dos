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
mod demos;

// Pick an image to render:  cargo run --release -- <name>
fn main() {

    match std::env::args().nth(1).as_deref() {
        Some("final") => demos::chess_final_render(),      // the hero image (optional: spp, default 256)
        Some("before_after") => demos::before_after_demo(), // point lights vs the map, same camera
        Some("bug") => demos::phase5b_diffuse_demo(),      // known artifact: fireflies (cosine sampling)
        Some("clamp") => demos::phase5c_clamp_demo(),      // the biased quick fix: firefly clamp
        Some("fix") => demos::phase5e_mis_demo(),          // the real fix: importance sampling + MIS
        Some("noise") => demos::phase5f_noise_demo(),      // measurement: RMSE vs samples, both methods
        Some("samples") => demos::phase5d_sampling_demo(), // where importance samples land on the map
        Some("bvh") => demos::phase3_bvh_demo(),           // BVH vs brute force timing
        Some("spp") => demos::phase5a_spp_demo(),          // 1 vs 16 samples per pixel
        Some("glass") => demos::phase2_mirror_glass_demo(),// mirror + glass, glass at depths 1, 2, 3, 8
        Some("map") => demos::phase1_env_demo(),           // the HDR map, clipped vs tone mapped
        Some("earth") => demos::earth_demo(),              // stage 2 scene (point lights, no map)
        _ => demos::balls_showcase(),                      // IBL works: 3 views, glasshouse map, 256 spp
    }
}