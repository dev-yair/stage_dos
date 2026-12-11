use glam::Vec3;
use crate::material::Material;
use crate::polymesh::PolyMesh;

// Everything read from an .obj file, before it is turned into meshes
struct ObjData{

    positions:      Vec<Vec3>, 
    normals:        Vec<Vec3>, 
    pos_index:      Vec<[usize; 3]>, 
    norm_index:     Vec<[usize; 3]>,
    tri_group:      Vec<usize>,                   // phase 4: which group ("g" / "o" line )
    group_names:    Vec<String>,

}

pub fn load_obj(path: &str, mat: Material)  -> PolyMesh{

    let ObjData{positions, normals, pos_index, norm_index, ..} = parse_obj(path);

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

// Read the file: vertices, normals, faces (split into triangles), and groups.
fn parse_obj(path: &str) -> ObjData{

    let mut positions: Vec<Vec3> = Vec::new();
    let mut normals: Vec<Vec3> = Vec::new();
    let mut pos_index: Vec<[usize; 3]> = Vec::new();
    let mut norm_index: Vec<[usize; 3]> = Vec::new();
    let mut needs_flat: Vec<usize> = Vec::new();    // triangles whose face had no normals
    let mut tri_group: Vec<usize> = Vec::new();
    let mut group_names: Vec<String> = vec!["default".to_string()];
    let mut current_group = 0;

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
                    tri_group.push(current_group);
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
            // phase 4: a new group starts; reuse it if the name was seen before
            Some("g") | Some("o") => {
                let name = parts.collect::<Vec<_>>().join(" ");
                current_group = match group_names.iter().position(|n| *n == name) {
                    Some(i) => i,
                    None => { group_names.push(name); group_names.len() - 1 }
                };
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

    ObjData{positions, normals, pos_index, norm_index, tri_group, group_names}

}

// Phase 4: one mesh per named group ("g" or "o" line), so each chess piece and
// each board square can get its own material. Each mesh keeps only the vertices
// its own triangles use. The material is a placeholder: the scene wraps each
// mesh in an Instance that sets the real one.
pub fn load_obj_groups(path: &str) -> Vec<(String, PolyMesh)>{

    let data = parse_obj(path);
    let mut out = Vec::new();

    for (g, name) in data.group_names.iter().enumerate(){

        // old index -> new index, for positions and normals separately
        let mut pos_map = std::collections::HashMap::new();
        let mut norm_map = std::collections::HashMap::new();
        let (mut positions, mut normals) = (Vec::new(), Vec::new());
        let (mut pos_index, mut norm_index) = (Vec::new(), Vec::new());

        for t in (0..data.pos_index.len()).filter(|&t| data.tri_group[t] == g){
            let mut tri_p = [0; 3];
            let mut tri_n = [0; 3];
            for k in 0..3{
                let p = data.pos_index[t][k];
                tri_p[k] = *pos_map.entry(p).or_insert_with(|| { positions.push(data.positions[p]); positions.len() - 1 });
                let n = data.norm_index[t][k];
                tri_n[k] = *norm_map.entry(n).or_insert_with(|| { normals.push(data.normals[n]); normals.len() - 1 });
            }
            pos_index.push(tri_p);
            norm_index.push(tri_n);
        }

        if !pos_index.is_empty(){
            out.push((name.clone(), PolyMesh::new(positions, normals, pos_index, norm_index,
                Material::lambert(Vec3::ONE))));
        }
    }

    out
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

      // ---------- groups (phase 4) ----------

    #[test]
    fn groups_become_separate_meshes_with_only_their_own_vertices() {
        let text = "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 5 5 5\nv 6 5 5\nv 5 6 5\n\
                    g Pawn\nf 1 2 3\ng Rook\nf 4 5 6\n";
        let path = std::env::temp_dir().join("groups.obj");
        std::fs::write(&path, text).unwrap();
        let groups = load_obj_groups(path.to_str().unwrap());
        std::fs::remove_file(&path).ok();
        let names: Vec<&str> = groups.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["Pawn", "Rook"]);
        assert_eq!(groups[1].1.num_tri(), 1);
        let ([a, _, _], _) = groups[1].1.fetch_tri(0);
        assert_eq!(a, Vec3::new(5.0, 5.0, 5.0), "indices remapped to the group's own vertices");
    }

    #[test]
    fn a_group_name_seen_twice_is_one_group() {
        let text = "v 0 0 0\nv 1 0 0\nv 0 1 0\ng A\nf 1 2 3\ng B\nf 1 2 3\ng A\nf 1 3 2\n";
        let path = std::env::temp_dir().join("groups2.obj");
        std::fs::write(&path, text).unwrap();
        let groups = load_obj_groups(path.to_str().unwrap());
        std::fs::remove_file(&path).ok();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].1.num_tri(), 2);
    }
}
