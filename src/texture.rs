//all changes made for the project will now be commented

use glam::{Vec3, Vec2};

#[derive(Debug)]
pub struct Texture{

    pub w: usize, 
    pub h: usize, 
    pub texels: Vec<Vec3>

}

impl Texture{

    //load now needs to keep real light values
    pub fn load(path: &str) -> Self{

        //change from rgb9 -> rgb32f
        //reaosn for this bieng that anything brighter than a 1.0 gets cut off at 
        //255, park map that I am using has a sun of 59,000, it would just get cut off
        let dynamic = image::open(path).expect("could not read texture file");
        let rgb_image = dynamic.to_rgb32f();
        let (w, h) = rgb_image.dimensions();

        let mut pixels: Vec<Vec3> = Vec::new();


        for p in rgb_image.pixels(){

            let [r, g, b] = p.0;
            pixels.push(Vec3::new(r, g, b));


        }

        Self{w: w as usize, h: h as usize, texels: pixels}
    }

    pub fn texel(&self, x:i32, y:i32) -> Vec3{

        let x = x.rem_euclid(self.w as i32) as usize;
        let y = y.rem_euclid(self.h as i32) as usize;

        let i = y * self.w + x;
        
        self.texels[i]
    }

    pub fn sample_nearest(&self, uv: Vec2) -> Vec3{

        let col = (uv.x * self.w as f32).floor() as i32;
        let row = (uv.y * self.h as f32).floor() as i32;

        self.texel(col, row)

    }

    /**
    bilinear lookup: blend teh 4 texels around uv by how close uv is to each. 
    Texel (x, y) has its center at ((x + .5) / w, (y + .5) / h). we subtract .5 
    to find which 4 centers surrond the point. we clamp the rows so tha tthe top row
    never blands with the bottom row at the poles   
    */
    pub fn sample_bilinear(&self, uv: Vec2) -> Vec3{

        let fx = uv.x * self.w as f32 - 0.5;
        let fy = uv.y * self.h as f32 - 0.5;
        
        let x0 = fx.floor();
        let y0 = fy.floor();
        let tx = fx - x0;           //0..1 how far toward the right texel
        let ty = fy - y0;           //0..1 how for toward the lower texel

        let x0 = x0 as i32;
        let max_row = self.h as i32 -1;
        let y0c = (y0 as i32).clamp(0, max_row);
        let y1c = (y0 as i32 + 1).clamp(0, max_row);
        
        let top     = self.texel(x0, y0c).lerp(self.texel(x0 + 1, y0c), tx);
        let bottom  = self.texel(x0, y1c).lerp(self.texel(x0 + 1, y1c), tx);
        
        top.lerp(bottom, ty)

    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 4 x 2 texture where every texel has a unique color:
    // red channel = column / 10, green channel = row / 10.
    // So texel (x, y) is Vec3(x / 10, y / 10, 0) and any mix-up shows in the numbers.
    fn grid() -> Texture {
        let (w, h) = (4, 2);
        let mut texels = Vec::new();
        for y in 0..h {
            for x in 0..w {
                texels.push(Vec3::new(x as f32 / 10.0, y as f32 / 10.0, 0.0));
            }
        }
        Texture { w, h, texels }
    }

    fn at(x: usize, y: usize) -> Vec3 {
        Vec3::new(x as f32 / 10.0, y as f32 / 10.0, 0.0)
    }

    // ---------- load ----------

    #[test]
    fn load_reads_size_order_and_colors() {
        // 2 x 2 PNG: top row red, green; bottom row blue, white
        let mut img = image::RgbImage::new(2, 2);
        img.put_pixel(0, 0, image::Rgb([255, 0, 0]));
        img.put_pixel(1, 0, image::Rgb([0, 255, 0]));
        img.put_pixel(0, 1, image::Rgb([0, 0, 255]));
        img.put_pixel(1, 1, image::Rgb([255, 255, 255]));
        let path = std::env::temp_dir().join("texture_load_test.png");
        img.save(&path).unwrap();

        let t = Texture::load(path.to_str().unwrap());
        assert_eq!((t.w, t.h), (2, 2));
        assert_eq!(t.texels.len(), 4);
        assert_eq!(t.texels[0], Vec3::new(1.0, 0.0, 0.0)); // row 0 = top of the image
        assert_eq!(t.texels[1], Vec3::new(0.0, 1.0, 0.0));
        assert_eq!(t.texels[2], Vec3::new(0.0, 0.0, 1.0));
        assert_eq!(t.texels[3], Vec3::ONE);                // 255 -> exactly 1.0
        std::fs::remove_file(&path).ok();
    }

    #[test]
    #[should_panic]
    fn load_missing_file_panics() {
        Texture::load("no/such/texture.png");
    }

    // ---------- texel ----------

    #[test]
    fn texel_is_row_major() {
        let t = grid();
        assert_eq!(t.texel(0, 0), at(0, 0));
        assert_eq!(t.texel(3, 0), at(3, 0)); // end of the top row
        assert_eq!(t.texel(0, 1), at(0, 1)); // start of the next row, not (1, 0)
        assert_eq!(t.texel(2, 1), at(2, 1));
    }

    #[test]
    fn texel_wraps_past_the_end() {
        let t = grid();
        assert_eq!(t.texel(4, 0), at(0, 0)); // x == w wraps to column 0
        assert_eq!(t.texel(5, 1), at(1, 1));
        assert_eq!(t.texel(1, 2), at(1, 0)); // y == h wraps to row 0
    }

    #[test]
    fn texel_wraps_negative_indices() {
        // rem_euclid, not %: -1 must become the LAST column/row
        let t = grid();
        assert_eq!(t.texel(-1, 0), at(3, 0));
        assert_eq!(t.texel(0, -1), at(0, 1));
        assert_eq!(t.texel(-5, -3), at(3, 1));
    }

    // ---------- sample_nearest ----------

    #[test]
    fn sample_origin_is_top_left() {
        assert_eq!(grid().sample_nearest(Vec2::new(0.0, 0.0)), at(0, 0));
    }

    #[test]
    fn sample_texel_centers_round_trip() {
        // the same (x + 0.5) / w lookup the Film round-trip check uses
        let t = grid();
        for y in 0..t.h {
            for x in 0..t.w {
                let uv = Vec2::new((x as f32 + 0.5) / t.w as f32, (y as f32 + 0.5) / t.h as f32);
                assert_eq!(t.sample_nearest(uv), at(x, y), "texel ({x}, {y})");
            }
        }
    }

    #[test]
    fn sample_floors_inside_a_cell() {
        // u = 0.49 -> 0.49 * 4 = 1.96 -> column 1 (floor, not round)
        let t = grid();
        assert_eq!(t.sample_nearest(Vec2::new(0.49, 0.1)), at(1, 0));
        // v = 0.5 is exactly the start of row 1
        assert_eq!(t.sample_nearest(Vec2::new(0.1, 0.5)), at(0, 1));
    }

    #[test]
    fn sample_u_one_wraps_instead_of_panicking() {
        // u = 1.0 -> column w, which must wrap to 0 (same longitude on a globe)
        let t = grid();
        assert_eq!(t.sample_nearest(Vec2::new(1.0, 0.0)), at(0, 0));
        assert_eq!(t.sample_nearest(Vec2::new(1.0, 1.0)), at(0, 0));
    }

    #[test]
    fn sample_just_below_one_is_last_texel() {
        let t = grid();
        assert_eq!(t.sample_nearest(Vec2::new(0.999, 0.999)), at(3, 1));
    }

    #[test]
    fn sample_outside_unit_square_repeats() {
        let t = grid();
        assert_eq!(t.sample_nearest(Vec2::new(1.3, 0.2)), t.sample_nearest(Vec2::new(0.3, 0.2)));
        assert_eq!(t.sample_nearest(Vec2::new(-0.1, 0.2)), at(3, 0)); // just left of 0 = last column
    }

    #[test]
    fn sample_nan_does_not_panic() {
        // NaN as i32 is 0, so a bad uv shows up as texel (0, 0) instead of a crash
        assert_eq!(grid().sample_nearest(Vec2::new(f32::NAN, f32::NAN)), at(0, 0));
    }

        // ---------- sample_bilinear ----------

    #[test]
    fn bilinear_at_texel_center_is_that_texel() {
        let t = grid();
        let uv = Vec2::new(2.5 / 4.0, 0.5 / 2.0);       // center of texel (2, 0)
        assert!((t.sample_bilinear(uv) - at(2, 0)).length() < 1e-6);
    }

    #[test]
    fn bilinear_halfway_is_the_average() {
        // the boundary between texel (1,0) and (2,0) is u = 2/4, at row 0's center
        let t = grid();
        let got = t.sample_bilinear(Vec2::new(2.0 / 4.0, 0.5 / 2.0));
        let want = (at(1, 0) + at(2, 0)) * 0.5;
        assert!((got - want).length() < 1e-6, "got {got:?}");
    }

    #[test]
    fn bilinear_wraps_columns_but_clamps_rows() {
        let t = grid();
        // u = 0 sits between the last column and the first: blend of the two
        let got = t.sample_bilinear(Vec2::new(0.0, 0.5 / 2.0));
        assert!((got - (at(3, 0) + at(0, 0)) * 0.5).length() < 1e-6);
        // v = 0 (the pole) must NOT pull in the bottom row
        let got = t.sample_bilinear(Vec2::new(0.5 / 4.0, 0.0));
        assert!((got - at(0, 0)).length() < 1e-6, "got {got:?}");
    }
}