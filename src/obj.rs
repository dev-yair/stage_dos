use glam::Vec3;
use crate::material::Material;
use crate::polymesh::PolyMesh;

pub fn load_obj(path: &str, mat: Material)  -> PolyMesh{

    let mut positions: Vec<Vec3> = Vec::new();
    let mut normals: Vec<Vec3> = Vec::new();
    let mut pos_index: Vec<[usize; 3]> = Vec::new();
    let mut norm_index: Vec<[usize; 3]> = Vec::new();
    let mut needs_flat: Vec<usize> = Vec::new();    // triangles whose face had no normals

    let text = std::fs::read_to_string(path).expect("couldn't read obj file");

    for line in text.lines() {

        let mut parts = line.split_whitespace();

        match parts.next() {
            Some("v") => {let p: Vec<f32> =  parts.map(|s| s.parse().unwrap()).collect();
            positions.push(Vec3::new(p[0], p[1], p[2]));
            }
            Some("f") => {
                // phase 3: downloaded models have quads and n-gons, not just triangles.
                // Read every corner as (position index, normal index if any)...
                let corners: Vec<(usize, Option<usize>)> = parts.map(|token| {
                    let fields: Vec<&str> = token.split('/').collect();
                    let p = obj_index(fields[0], positions.len());
                    // "v", "v/vt" or "v//vn": the normal is the 3rd field, maybe missing or empty
                    let n = fields.get(2).filter(|s| !s.is_empty()).map(|s| obj_index(s, normals.len()));
                    (p, n)
                }).collect();

                // ...then split the face into a fan: (0,1,2), (0,2,3), (0,3,4), ...
                for k in 1..corners.len().saturating_sub(1) {
                    let (a, b, c) = (corners[0], corners[k], corners[k + 1]);
                    pos_index.push([a.0, b.0, c.0]);
                    match (a.1, b.1, c.1) {
                        (Some(na), Some(nb), Some(nc)) => norm_index.push([na, nb, nc]),
                        _ => {
                            // no normals for this face: filled in with a flat normal below
                            needs_flat.push(pos_index.len() - 1);
                            norm_index.push([0, 0, 0]);
                        }
                    }
                }
            }
            Some("vn") => {let p: Vec<f32> =  parts.map(|s| s.parse().unwrap()).collect();
            normals.push(Vec3::new(p[0], p[1], p[2]));

            }
            _=> {}      // everything else: ignore
            
        }
    }    

    //case where the .obj file (or just some faces) did not have any normals:
    //give each such triangle its own flat normal
    for &k in &needs_flat {

        let [a, b, c] = pos_index[k];
        let u = (positions[b] - positions[a]).cross(positions[c] - positions[a]).normalize();
        normals.push(u);
        let i = normals.len() - 1;
        norm_index[k] = [i, i, i];
    }

    //positions for camera angles  

    let mut low = Vec3::splat(f32::INFINITY);
    let mut high = Vec3::splat(f32::NEG_INFINITY);

    for &p in &positions{
        low = low.min(p);
        high = high.max(p);
    }

    println!("{} positions, {} triangles, box {low} to {high}", positions.len(), pos_index.len());


    
    PolyMesh::new(positions, normals, pos_index, norm_index, mat)

}

// OBJ indices start at 1, and a negative index counts back from the end of the
// list so far (-1 = the most recent vertex). Both become a 0-based index.
fn obj_index(token: &str, count_so_far: usize) -> usize {

    let i: i64 = token.parse().expect("bad index in obj face");
    if i < 0 { (count_so_far as i64 + i) as usize } else { (i - 1) as usize }

}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::Shape;

    // write an obj to a temp file and load it
    fn load_text(name: &str, text: &str) -> PolyMesh {
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, text).unwrap();
        let m = load_obj(path.to_str().unwrap(), Material::lambert(Vec3::ONE));
        std::fs::remove_file(&path).ok();
        m
    }

    #[test]
    fn quad_becomes_two_triangles() {
        let m = load_text("quad.obj", "v -1 -1 0\nv 1 -1 0\nv 1 1 0\nv -1 1 0\nf 1 2 3 4\n");
        assert_eq!(m.num_tri(), 2);
        // the whole quad is solid: a ray through the 4th corner's half still hits
        assert!(m.hit(Vec3::new(-0.5, 0.5, 5.0), -Vec3::Z, 1e-3, f32::INFINITY).is_some());
    }

    #[test]
    fn pentagon_becomes_a_fan_of_three() {
        let m = load_text("penta.obj", "v 0 1 0\nv -1 0 0\nv -0.5 -1 0\nv 0.5 -1 0\nv 1 0 0\nf 1 2 3 4 5\n");
        assert_eq!(m.num_tri(), 3);
    }

    #[test]
    fn negative_indices_count_from_the_end() {
        let m = load_text("neg.obj", "v -1 -1 0\nv 1 -1 0\nv 0 1 0\nf -3 -2 -1\n");
        let ([a, b, c], _) = m.fetch_tri(0);
        assert_eq!((a, b, c), (Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, -1.0, 0.0), Vec3::new(0.0, 1.0, 0.0)));
    }

    #[test]
    fn slashes_with_texture_coords_and_normals() {
        let m = load_text("vtn.obj", "v -1 -1 0\nv 1 -1 0\nv 0 1 0\nvt 0 0\nvn 0 0 1\nf 1/1/1 2/1/1 3/1/1\n");
        let (_, [na, _, _]) = m.fetch_tri(0);
        assert_eq!(na, Vec3::Z);
    }

    #[test]
    fn faces_without_normals_get_flat_ones_even_in_a_file_with_normals() {
        // first face has normals (pointing +y, on purpose), second face has none
        let text = "v -1 -1 0\nv 1 -1 0\nv 0 1 0\nv -1 -1 -2\nv 1 -1 -2\nv 0 1 -2\nvn 0 1 0\n\
                    f 1//1 2//1 3//1\nf 4 5 6\n";
        let m = load_text("mixed.obj", text);
        let (_, [n0, _, _]) = m.fetch_tri(0);
        let (_, [n1, _, _]) = m.fetch_tri(1);
        assert_eq!(n0, Vec3::Y, "kept the file's normal");
        assert!((n1 - Vec3::Z).length() < 1e-6, "flat normal from the corners: {n1:?}");
    }
}
