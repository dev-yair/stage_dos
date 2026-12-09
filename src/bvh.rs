// Bounding volume hierarchy (BVH): speeds up ray-mesh intersection.
// Supporting infrastructure for render speed, not the focus of the project.
//
// Idea: wrap groups of triangles in boxes. A ray that misses a box skips
// every triangle inside it. Boxes inside boxes make a tree, so a ray does
// about log2(N) box tests instead of N triangle tests.

use glam::{Mat4, Vec3};
use std::sync::atomic::{AtomicBool, Ordering};

// Turns the BVH off everywhere, to time it against brute force.
// (main.rs sets it from the command line; tests check both give the same hits.)
pub static USE_BVH: AtomicBool = AtomicBool::new(true);

pub fn bvh_enabled() -> bool {
    USE_BVH.load(Ordering::Relaxed)
}

// ---------------------------------------------------------------------------
// Axis-aligned bounding box
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    // inside-out box: growing it by any point gives that point's box
    pub const EMPTY: Aabb = Aabb {
        min: Vec3::splat(f32::INFINITY),
        max: Vec3::splat(f32::NEG_INFINITY),
    };

    pub fn of_points(points: &[Vec3]) -> Aabb {
        points.iter().fold(Aabb::EMPTY, |b, &p| b.grow(p))
    }

    pub fn grow(self, p: Vec3) -> Aabb {
        Aabb { min: self.min.min(p), max: self.max.max(p) }
    }

    pub fn union(self, o: Aabb) -> Aabb {
        Aabb { min: self.min.min(o.min), max: self.max.max(o.max) }
    }

    pub fn centroid(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    // The box of this box after a transform: transform all 8 corners
    // and box them again (a rotated box needs a bigger axis-aligned one).
    pub fn transformed(&self, m: Mat4) -> Aabb {
        let mut out = Aabb::EMPTY;
        for i in 0..8 {
            let corner = Vec3::new(
                if i & 1 == 0 { self.min.x } else { self.max.x },
                if i & 2 == 0 { self.min.y } else { self.max.y },
                if i & 4 == 0 { self.min.z } else { self.max.z },
            );
            out = out.grow(m.transform_point3(corner));
        }
        out
    }

    // Slab test (Kay & Kajiya 1986): a box is three pairs of parallel planes.
    // For each axis, find where the ray enters and leaves that slab; the ray
    // is inside the box only while it is inside all three slabs at once.
    // inv_d = 1 / d, computed once per ray (division is slow, and 1/0 = inf
    // makes rays parallel to an axis work without a special case).
    pub fn hit(&self, e: Vec3, inv_d: Vec3, t_min: f32, t_max: f32) -> bool {
        let t0 = (self.min - e) * inv_d;
        let t1 = (self.max - e) * inv_d;
        let t_enter = t0.min(t1).max_element().max(t_min);  // latest entry
        let t_exit = t0.max(t1).min_element().min(t_max);   // earliest exit
        t_enter <= t_exit
    }
}

// ---------------------------------------------------------------------------
// The tree
// ---------------------------------------------------------------------------

const LEAF_SIZE: usize = 4;     // stop splitting at this many primitives

#[derive(Debug, Clone, Copy)]
struct Node {
    bounds: Aabb,
    // leaf:  count > 0, primitives are order[first .. first + count]
    // inner: count == 0, left child is the next node, right child is at `first`
    first: u32,
    count: u32,
    axis: u8,                   // split axis: which child is nearer depends on d
}

pub struct Bvh {
    nodes: Vec<Node>,           // flat array, root at 0 (no Box, no pointers)
    pub order: Vec<usize>,      // primitive indices, regrouped so each leaf is a range
}

impl Bvh {
    // Build from one box per primitive (one per triangle, or one per object).
    pub fn build(prim_bounds: &[Aabb]) -> Bvh {
        let mut bvh = Bvh { nodes: Vec::new(), order: (0..prim_bounds.len()).collect() };
        if !prim_bounds.is_empty() {
            bvh.build_node(prim_bounds, 0, prim_bounds.len());
        }
        bvh
    }

    // Median split: box the primitives, pick the box's longest axis, and put
    // the half with the smaller centers on the left. Returns the node's index.
    fn build_node(&mut self, prims: &[Aabb], start: usize, end: usize) -> usize {
        let bounds = self.order[start..end].iter().fold(Aabb::EMPTY, |b, &i| b.union(prims[i]));
        let me = self.nodes.len();
        self.nodes.push(Node { bounds, first: start as u32, count: (end - start) as u32, axis: 0 });

        if end - start <= LEAF_SIZE {
            return me;                                          // small enough: leaf
        }

        // split along the axis where the CENTERS are most spread out
        let centers = self.order[start..end].iter().fold(Aabb::EMPTY, |b, &i| b.grow(prims[i].centroid()));
        let extent = centers.max - centers.min;
        let axis = if extent.x >= extent.y && extent.x >= extent.z { 0 }
                   else if extent.y >= extent.z { 1 } else { 2 };
        if extent[axis] <= 0.0 {
            return me;                                          // all centers equal: can't split
        }

        // partial sort: everything left of `mid` has a smaller center than everything right
        let mid = (start + end) / 2;
        self.order[start..end].select_nth_unstable_by(mid - start, |&a, &b| {
            prims[a].centroid()[axis].total_cmp(&prims[b].centroid()[axis])
        });

        self.build_node(prims, start, mid);                     // left = me + 1
        let right = self.build_node(prims, mid, end);
        self.nodes[me] = Node { bounds, first: right as u32, count: 0, axis: axis as u8 };
        me
    }

    // Visit every primitive whose leaf box the ray enters, nearest boxes first.
    // `test(prim, closest)` intersects one primitive and returns its t if it is
    // closer than `closest`; the search then shrinks to that t, so boxes
    // behind the closest hit found so far are skipped.
    pub fn traverse(&self, e: Vec3, d: Vec3, t_min: f32, t_max: f32,
                    mut test: impl FnMut(usize, f32) -> Option<f32>) {
        if self.nodes.is_empty() { return; }

        let inv_d = d.recip();
        let mut closest = t_max;
        let mut stack = [0usize; 64];          // nodes still to visit
        let mut top = 1;                       // stack[0] = root

        while top > 0 {
            top -= 1;
            let node = &self.nodes[stack[top]];
            if !node.bounds.hit(e, inv_d, t_min, closest) { continue; }

            if node.count > 0 {
                // leaf: test its primitives
                let first = node.first as usize;
                for &prim in &self.order[first..first + node.count as usize] {
                    if let Some(t) = test(prim, closest) { closest = t; }
                }
            } else {
                // inner: push the far child first so the near one is popped first
                let left = stack[top] + 1;
                let right = node.first as usize;
                let (near, far) = if d[node.axis as usize] >= 0.0 { (left, right) } else { (right, left) };
                stack[top] = far;
                stack[top + 1] = near;
                top += 2;
            }
        }
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit_box() -> Aabb {
        Aabb { min: Vec3::splat(-1.0), max: Vec3::splat(1.0) }
    }

    #[test]
    fn slab_test_hit_and_miss() {
        let b = unit_box();
        let d = -Vec3::Z;
        assert!(b.hit(Vec3::new(0.0, 0.0, 5.0), d.recip(), 0.0, f32::INFINITY));
        assert!(!b.hit(Vec3::new(2.0, 0.0, 5.0), d.recip(), 0.0, f32::INFINITY), "passes beside");
        assert!(!b.hit(Vec3::new(0.0, 0.0, 5.0), (-d).recip(), 0.0, f32::INFINITY), "box behind");
        assert!(!b.hit(Vec3::new(0.0, 0.0, 5.0), d.recip(), 0.0, 3.0), "t_max stops before the box");
    }

    #[test]
    fn slab_test_axis_parallel_ray() {
        // d.x = 0 -> inv_d.x = inf; must still work without a special case
        let b = unit_box();
        let d = Vec3::new(0.0, 0.0, -1.0);
        assert!(b.hit(Vec3::new(0.5, 0.5, 5.0), d.recip(), 0.0, f32::INFINITY));
        assert!(!b.hit(Vec3::new(1.5, 0.5, 5.0), d.recip(), 0.0, f32::INFINITY));
    }

    #[test]
    fn transformed_box_contains_rotated_corners() {
        let m = Mat4::from_rotation_y(45f32.to_radians());
        let b = unit_box().transformed(m);
        let r = 2f32.sqrt();
        assert!((b.max.x - r).abs() < 1e-5 && (b.min.z + r).abs() < 1e-5);
    }

    #[test]
    fn every_primitive_lands_in_exactly_one_leaf() {
        let boxes: Vec<Aabb> = (0..100)
            .map(|i| {
                let c = Vec3::new((i * 37 % 100) as f32, (i * 11 % 7) as f32, 0.0);
                Aabb { min: c - 0.4, max: c + 0.4 }
            })
            .collect();
        let bvh = Bvh::build(&boxes);
        let mut seen = bvh.order.clone();
        seen.sort();
        assert_eq!(seen, (0..100).collect::<Vec<_>>());
        assert!(bvh.node_count() < 100, "a tree, not one node per primitive");
    }

    #[test]
    fn traverse_finds_the_closest_box() {
        // boxes along -z at z = -10, -20, ..., -500; ray from origin down -z
        let boxes: Vec<Aabb> = (1..=50)
            .map(|i| {
                let c = Vec3::new(0.0, 0.0, -10.0 * i as f32);
                Aabb { min: c - 1.0, max: c + 1.0 }
            })
            .collect();
        let bvh = Bvh::build(&boxes);
        let mut best = None;
        let mut tested = 0;
        bvh.traverse(Vec3::ZERO, -Vec3::Z, 0.0, f32::INFINITY, |i, closest| {
            tested += 1;
            let t = -boxes[i].max.z;            // where the ray enters box i
            if t < closest { best = Some(i); Some(t) } else { None }
        });
        assert_eq!(best, Some(0));
        assert!(tested < 50, "near-first order skips far boxes (tested {tested})");
    }
}
