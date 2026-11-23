use glam::Vec3;
use std::sync::Arc;
use crate::texture::Texture;

#[derive(Debug, Clone)]
pub struct Material{

    pub diffuse: Vec3, 
    pub specular: Vec3, 
    pub shininess: f32,              //this is the phong exponent
    pub texture: Option<Arc<Texture>> 

}

impl Material{

    pub fn new(diffuse: Vec3, specular: Vec3, shininess: f32) -> Self{
        
        Self{diffuse, specular, shininess, texture: None}  
    }

    pub fn lambert(diffuse: Vec3) -> Self{

        Self::new(diffuse, Vec3::ZERO, 1.0)

    }

    pub fn textured(tex: Arc<Texture>, specular: Vec3, shininess: f32) -> Self{

        Self{diffuse: Vec3::ONE, specular, shininess, texture: Some(tex)}

    }


}