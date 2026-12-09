use glam::{Vec3, Vec2};
use crate::material::Material;

pub struct Hit<'a>{

    pub t: f32,             // ray parameter at the hit 
    pub p: Vec3,            // hit point = e + t * d    
    pub n: Vec3,            // unit surface normal at p 
    pub mat: &'a Material,   // from the shape that gets hit
    pub uv: Option<Vec2>,
    pub front_face: bool,   //true: the ray hit the OUTSIDE(entering the object)
                            //false: it hit from INSIDE(leaving it), so n was flipped
                            //have to know air-> glass or glass-> air lecture 10
}


//every shpae answers the same question, the same way

pub trait Shape: Sync{

    fn hit(&self, e: Vec3, d: Vec3, 
        t_min: f32, t_max: f32,) -> Option<Hit<'_>>;

}

//None = miss, Some(hit) = hit