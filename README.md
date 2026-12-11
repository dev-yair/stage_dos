Image Based Lghting with HDR Environment Maps

CS116A final project, Project G, Yair Sanchez Banos

Hero Image: Chess set at the edge of a cliff at sunset, lit only by a high-dynamic-range photo of 
that place. There are no point lights. The white pieces are clear glass and the black pieces are 
dark chome. Every reflection, every refraction and all the soft light on the matte table come from the 
photo. 

Challenge: Importance sampling the environment map by luminance, combined with cosine 
sampling by multiple importance sampling(MIS)

Hero Image is 1920x1080, 256 samples per pixel, max depth 8, glasshouse_sunset map turned 60 degrees



Build and run
Rust(edition 2024) and cargo are needed. Dependencies: glam, image, (also reads .exr), rand, rayon.

COMMANDS: 
cargo test                          #143 unit test
cargo run --release -- final       #Hero image (256 ssp)
cargo run --release -- final 4     #Quick 4-spp preview of the Hero

Always build with --release: the debug build is many times slower. There is no space in 
--realease. Everything after -- goes into the program. 


cargo run --release -- "?"          What it renders 
final [spp]                     Hero image, hero_chess_{spp}spp.png(default is 256)
before_after                    The Before/After pair, same camera: point lights vs. the HDR map
bug                             The artifact: fireflies from cosine-only sampling(16spp)
clamp                           Quick, biased fix, firefly clamp(16spp)
fix                             Real fix: importance sampling + MIS (16spp)
noise                           The measurment: RMSE vs. a 1024-spp reference, both methods 
samples                         where 20,000 importance samples land on the map 
bvh                             BVH vs brute-force timing 
spp                             1 vs. 16 samples per pixel 
glass                           Mirror + glass balls, and glass at depth limits 1, 2, 3,8
map                             The HDR map as background, clipped vs tone mapped
earth                           The stage 2 scene(point lights, no map)
(nothing)                       Chrome, glass, and matte balls in the glasshouse map, 3 views

Images get written next to the project folder

ASSETS
Place these in assets/: 
glasshouse_sunset_4k.exr from Poly Haven, CC0: https://polyhaven.com/a/glasshouse_sunset
green_point_park_4k.exr from Poly Haven, CC0: https://polyhaven.com/a/green_point_park
Glass_Chess.obj: the chess board and 32 pieces. Source: Open3DModel.com : https://open3dmodel.com/3d-models/3d-model-chess-table_178632.html
tableForImage.obj: the table, which I modeled in Blender.

WHAT WAS BUILT
1) HDR MAPS 
- Load .exr as linear floats. Equirectangluar lookup (direaction (u,v)) with yaw. Bilinear filtering. Reinghard tone mapping + exposure + gamma 1/2.2
- Location: env.rs, texture.rs, film.rs

2) Mirro and glass 
- Recursive Whitted tracing with a depth limit. Reflection, Snell refraction with total internal refelction, Shlick's Fresnel Entering vs. leaving glass(front_face)
- Location: render.rs, material.rs

3) Big meshes (Provided by Claude Opus 5.5 since it is not the main purpose of the project and was done so that more images could be rendered for sake of time)
- BVH BVH (median split, flat node array, slab test, near child first). Instancing: one shared mesh, many placements (Arc<PolyMesh>, ray moved into object space, normals by the inverse transpose). Robust OBJ loader (n-gons, negative indices, missing normals).
- Location: bvh.rs, instance.rs, polymesh.rs, obj.rs

4) Chess scene
- Obj groups -> one mesh per piece/square, each with its own material. Stochastic Fresnel: glass follows one ray(reflect with probability R), not two 
- Locatio : obj.rs, render.rs, demos.rs

5) Map as the light 
- Sampels per pixel. Cosine-weighted hemispher sampling for mattee surfaces. Firefly clamp. Luminance importact sampling(marginal/conditional CDF's, weight = luminace x sin theta), Ligght sample + cosine sample combined by MIS(power heuristic) with a shadow ray

6) All test for the project were also provided by Claude Opus 5.5

BEFORE / AFTER 
before: two lights, flat brown background |||| After: lit only by the HDR map
Before: 64 spp. After: 256 spp, importance sampling + MIS, firefly clamp 10. The chrome ball now reflects the park, the glass ball shows it upside down, and the floor has a soft sun shadow and sky light instead of hard-edged highlights.


Artifact and fix: fireflies

The park map's sun is about 59,000 times brighter than the sky, in a tiny patch. With cosine sampling, a matte surface almost never sends a ray at the sun. When one does, that single sample is enormous, and the pixel turns into a white speck (a "firefly").

Bug was only cosine sampling, fix was a clamp, real fix was the importance sampling 

All 16 spp, same camera.

Clamp: caps each sample's luminance at 10. The specks go away, but it's biased: it throws away real sunlight, so the image is too dark and shadows lose contrast.
Importance sampling + MIS: send some rays straight at the bright parts of the map, and weight each sample by how likely both methods were to pick that direction (Veach & Guibas' power heuristic). This is unbiased, with no specks and correct brightness.

A second bug I found along the way: at first, the MIS version was only 4.6× less noisy, not thousands. The light sample's pdf was computed per map pixel, but the light value was read with bilinear filtering, which blends in neighboring pixels. Next to the sun those disagree a lot. Reading the light with a nearest lookup (light_from) makes value and pdf match, and the variance reduction went from 4.6× to 4,282×.

Measurements

The conditions are listed with each one. The times depend on the machine; the ratios are what matter.

1. Importance sampling aims at the sun. Out of 100,000 directions on the park map, the share that land within 2° of the sun:

Importance sampling	Uniform sphere
59.1 %	0.024 %

2. Variance, MIS vs. cosine. Test scene in render.rs: a matte floor under a dim sky with one tiny sun pixel at 5,000. Floor brightness over many samples:

	                                Mean	Variance
Cosine sampling (400,000 samples)	12.86	4,282× higher
Importance + MIS (40,000 samples)	12.77	1×

The means agree, so both are unbiased, but the variance is very different. cargo test importance_sampling -- --nocapture

3. Noise vs. samples per pixel. RMSE of tone-mapped pixels against a 1024-spp importance + MIS reference. Balls on a floor in the park map, 512×288, max depth 8, clamp 10, same seed for every run:

reference (importance + MIS, 1024 spp): 5.8671421s
method          spp    time      RMSE vs reference
cosine            16     0.05s   0.1283
cosine            64     0.20s   0.1212
cosine           256     0.87s   0.1187
importance+MIS    16     0.10s   0.0244
importance+MIS    64     0.39s   0.0128
importance+MIS   256     1.43s   0.0070

Importance + MIS at 16 spp has about 5× less error than cosine at 256 spp. Cosine barely improves because its clamped fireflies make it converge to a darker, biased image. cargo run --release -- noise

4. BVH speed-up. 16 instanced lathe pawns (glass and chrome) in the park map, 640×360, 1 spp, max depth 8:

pawn mesh: 10752 triangles
16 instances = 172032 triangles drawn, 10752 stored
bvh: 31.8579ms
brute: 4.8165911s

5. Hero render time. 1920×1080, 256 spp, max depth 8, about 87,000 triangles (96 meshes, each with its own BVH), importance sampling + MIS: 124 seconds: On 12th Gen Intel(R) Core(TM) i7-12700, 2100Mhz, 12 Cores . Rows are rendered in parallel with rayon.

CODE MAP

src/
  main.rs       picks a demo from the command line
  demos.rs      every scene and camera: the hero, before/after, bug/fix, measurements
  render.rs     render loop (spp, rayon), trace/shade, glass, mirror, diffuse + MIS
  env.rs        EnvMap: lookup, yaw, importance-sampling CDFs, sample(), pdf()
  texture.rs    image loading (incl. .exr), nearest and bilinear lookup
  film.rs       pixel buffer, Reinhard tone map, PNG output
  scene.rs      shapes, lights, map, closest_hit / any_hit (shadow rays)
  material.rs   lambert, phong, mirror (km), glass (ior, kt)
  bvh.rs        bounding volume hierarchy
  instance.rs   one mesh, many placements
  polymesh.rs   triangle mesh + its BVH
  obj.rs        OBJ loader: n-gons, negative indices, flat normals, groups
  lathe.rs      surface of revolution (the pawns in the BVH demo)
  sphere.rs, plane.rs, shapes.rs, camera.rs, transform.rs, light.rs, ray.rs

References
1. J. F. Blinn and M. E. Newell. "Texture and Reflection in Computer Generated Images." Communications of the ACM 19(10), 1976. (environment/reflection mapping)
2. P. S. Heckbert. "Survey of Texture Mapping." IEEE Computer Graphics and Applications 6(11), 1986. (texture lookup and filtering)
3. P. Debevec. "Rendering Synthetic Objects into Real Scenes: Bridging Traditional and Image-Based Graphics with Global Illumination and High Dynamic Range Photography." SIGGRAPH 98. (image-based lighting with HDR maps)
4. E. Reinhard, M. Stark, P. Shirley and J. Ferwerda. "Photographic Tone Reproduction for Digital Images." ACM Transactions on Graphics 21(3), SIGGRAPH 2002. (tone mapping)
5. T. Whitted. "An Improved Illumination Model for Shaded Display." Communications of the ACM 23(6), 1980. (recursive reflection and refraction)
6. C. Schlick. "An Inexpensive BRDF Model for Physically-based Rendering." Computer Graphics Forum 13(3), 1994. (Fresnel approximation)
7. T. L. Kay and J. T. Kajiya. "Ray Tracing Complex Scenes." SIGGRAPH 86. doi:10.1145/15886.15916 (bounding volumes, slab test)
8. E. Veach and L. J. Guibas. "Optimally Combining Sampling Techniques for Monte Carlo Rendering." SIGGRAPH 95. doi:10.1145/218380.218498 (multiple importance sampling, power heuristic)
9. M. Pharr, W. Jakob and G. Humphreys. Physically Based Rendering: From Theory to Implementation, 4th ed. MIT Press, 2023. (environment-map importance sampling, cosine sampling, BVH)

Also: CS 116A lecture slides (lectures 9, 10 and 17), and S. Marschner and P. Shirley, Fundamentals of Computer Graphics.

Credits
HDR maps: Poly Haven (CC0).
Chess model: open3dmodel.com.
Table: modeled by me in Blender.

Thank you very much for a great course, and truly great environment to learn, building this renderer along with the projec has been some of the most fun I have had coding and problem sovling in a long while