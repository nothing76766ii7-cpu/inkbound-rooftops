use super::*;
use world_streaming::WorldCell;

pub(super) fn sky(out: &mut Vec<WorldVertex>, eye: Vec3) {
    let start = out.len();
    push_box(out, Aabb::from_center_half_extents(eye, Vec3::splat(150.0)), Palette::PAPER);
    for tri in out[start..].chunks_exact_mut(3) {
        tri.swap(1, 2);
        for vertex in tri { vertex.material = -2.0; }
    }
}

// Two tapered rings of facets catch the sun in distinct bands.
fn crown(out: &mut Vec<WorldVertex>, p: Vec3, size: Vec3, color: [f32; 4]) {
    let side = |i: usize| {
        let a = (i % 7) as f32 * std::f32::consts::TAU / 7.0;
        Vec3::new(a.cos(), 0.0, a.sin()) * size
    };
    for i in 0..7 {
        let a = side(i);
        let b = side(i + 1);
        let top = Vec3::Y * size.y;
        for (u,v,w,h) in [(a,b,top,0.95), (b,a,-top,0.80)] {
            let q = p + u * 0.44 + w * h;
            let r = p + v * 0.44 + w * h;
            let n = (q - p - u).cross(v - u).normalize_or_zero();
            push_quad(out, p+u, q, r, p+v, n, color);
            let normal = (p+w-q).cross(r-q).normalize_or_zero();
            for point in [q,p+w,r] {
                out.push(WorldVertex { position: point.to_array(), normal: normal.to_array(),
                    color, material: -1.0 });
            }
        }
    }
}

pub(super) fn orchard(out: &mut Vec<WorldVertex>, cell: &WorldCell) {
    let (x,z) = cell.id;
    let center = cell.bounds.center();
    let full = cell.lod == LodLevel::Lod0Full;
    for (i, offset) in [(-13.0,12.0), (14.0,16.0), (-18.0,6.0)].iter().enumerate() {
        if !full && i == 2 { break; }
        let p = center + Vec3::new(offset.0, 0.0, offset.1);
        let h = 4.8 + (3*x + z + i as i32).rem_euclid(5) as f32;
        let bloom = match (x,z,i) {
            (_, 2..=4, _) => [1.0, 0.48, 0.09, 1.0],
            (_, -4..=-2, _) => [0.08, 0.48, 0.44, 1.0],
            (_, _, 0) => [1.0, 0.41, 0.56, 1.0],
            _ => [0.34, 0.73, 0.12, 1.0],
        };
        push_box(out, Aabb::from_center_half_extents(p + Vec3::Y*h*0.5,
            Vec3::new(0.32,h*0.5,0.32)), [0.28,0.13,0.085,1.0]);
        let tip = p + Vec3::Y*h;
        crown(out, tip, Vec3::new(3.9,3.0,3.2), bloom);
        if full {
            crown(out, tip+Vec3::new(2.6,-1.2,0.9), Vec3::new(2.3,1.8,2.6), bloom);
            crown(out, tip+Vec3::new(-1.7,1.7,-0.6), Vec3::new(2.7,2.1,2.5), bloom);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn world_shader_validates() {
        use naga::valid::{Capabilities, ValidationFlags, Validator};
        let source = include_str!("shaders/world.wgsl");
        let module = naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|err| panic!("{}", err.emit_to_string(source)));
        Validator::new(ValidationFlags::all(), Capabilities::empty()).validate(&module).unwrap();
    }
}
