use glam::Vec3;
use std::sync::Arc;
use crate::texture::Texture;

#[derive(Debug, Clone)]
pub struct Material{

    pub diffuse: Vec3, 
    pub specular: Vec3, 
    pub shininess: f32,              //this is the phong exponent
    pub texture: Option<Arc<Texture>>,

    //lecture 9 slide 15 and lecture 10 slide 24
    pub km: Vec3,                   //mirror coefficeitn    (0 = not mirror)
    pub kt: Vec3,                   //transperancy          (0 = opaque)
    pub ior: f32,                   //index of refraction   (1.0 = air, 1.5 = glass)

}

impl Material{

    pub fn new(diffuse: Vec3, specular: Vec3, shininess: f32) -> Self{
        
        Self{diffuse, specular, shininess, texture: None,
            km: Vec3::ZERO, kt: Vec3::ZERO, ior: 1.0}  
    }

    pub fn lambert(diffuse: Vec3) -> Self{

        Self::new(diffuse, Vec3::ZERO, 1.0)

    }

    pub fn textured(tex: Arc<Texture>, specular: Vec3, shininess: f32) -> Self{

        Self{diffuse: Vec3::ONE, specular, shininess, texture: Some(tex), 
            km: Vec3::ZERO, kt: Vec3::ZERO, ior: 1.0}

    }

    // a perfect mirror tinted by km: (1,1,1) = chrome, a warm tint = gold.
    // no diffuse color, so everything it shows comes from the reflection ray
    pub fn mirror(km: Vec3) -> Self{

        Self{km, ..Self::lambert(Vec3::ZERO)}

    }

    // clear or tinted glass: kt = how much light passes through per channel,
    // ior = how much it bends (1.5 for window glass)
    pub fn glass(ior: f32, kt: Vec3) -> Self{

        Self{kt, ior, ..Self::lambert(Vec3::ZERO)}

    }

    //will allow the tracer to answer what type of serfice its looking at just by the material
    //looks at the material on the hit record
    pub fn is_glass(&self) -> bool{

        self.kt != Vec3::ZERO

    }

    pub fn is_mirror(&self) -> bool{

        self.km != Vec3::ZERO

    }


}