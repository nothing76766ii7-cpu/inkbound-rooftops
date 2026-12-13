use super::*;


pub(super) fn sky(out: &mut Vec<WorldVertex>, eye: Vec3) {
    let start = out.len();
    push_box(out, Aabb::from_center_half_extents(eye, Vec3::splat(150.0)), Palette::PAPER);
    for tri in out[start..].chunks_exact_mut(3) {
        tri.swap(1, 2);
        for vertex in tri { vertex.material = -2.0; }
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
