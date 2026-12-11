use glam::Vec3;
use crate::shapes::{Hit, Shape};
use crate::light::Light;
use crate::env::EnvMap;

pub struct Scene{

    shapes: Vec<Box<dyn Shape>>, 
    pub lights: Vec<Light>,
    pub ambient: Vec3, 
    pub background: Vec3,
    pub env: Option<EnvMap>,    //None = old flat background color
    pub firefly_clamp: f32,     //phase 5c: brightest a boucne sample may be
    pub importance_sampling: bool, //aim at the map's bright parts 


}

impl Scene{

    pub fn new(background: Vec3, ambient: Vec3) -> Self{

        Self{shapes: Vec::new(), lights: Vec::new(), background, ambient, 
            env: None, firefly_clamp: f32::INFINITY, importance_sampling: true}

    }

    pub fn add(&mut self, shape: impl Shape + 'static){

       self.shapes.push(Box::new(shape));

    }

    pub fn add_lights(&mut self, light: Light){
        
        self.lights.push(light);

    }

     pub fn closest_hit(&self, e: Vec3, d: Vec3, t_min: f32, t_max: f32,) -> Option<Hit<'_>>{

        let mut closest = t_max; 
        let mut best : Option<Hit> = None;
        let inv_d = d.recip();          // phase 3: for the box tests below

        for shape in &self.shapes{
            // shape is a &Box<dyn Shape> 

            // phase 3: skip the shape with one box test if the ray misses its bounds
            if let Some(b) = shape.bounds() {
                if !b.hit(e, inv_d, t_min, closest) { continue; }
            }

            if let Some(h) = shape.hit(e, d, t_min, closest){

                closest = h.t;
                best = Some(h);

            }
        }

        best

    }

    pub fn any_hit(&self, e: Vec3, d:Vec3, t_min: f32, t_max: f32) -> bool{


        let inv_d = d.recip();

        for shape in &self.shapes{

            if let Some(b) = shape.bounds() {
                if !b.hit(e, inv_d, t_min, t_max) { continue; }
            }

            if shape.hit(e, d, t_min, t_max).is_some(){
                return true;
            }

        }

        false
    }

    //scene will take ownership of the map so it won't be copied
    pub fn set_env(&mut self, env: EnvMap){

        self.env = Some(env);

    }


    // What a ray sees when it hits nothing (Lecture 17)
    // with a map, the light from direction d; without one the flat background
    pub fn miss(&self, d: Vec3) -> Vec3{

        match &self.env{
            Some(env) => env.environment(d), 
            None => self.background,
        }
    }

}