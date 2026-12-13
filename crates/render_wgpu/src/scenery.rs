//! Static architecture is uploaded once per streamed cell. Moving fragments
//! and fresh glowing cuts stay in the per-frame stream.
use super::*;
use world_streaming::{SliceableModule, WorldCell};
use std::collections::HashMap;

pub struct Batch {
    pub buffer: wgpu::Buffer,
    pub count: u32,
    ids: Vec<u64>,
    simple: bool,
}
pub type Cache = HashMap<(i32,i32), Batch>;

fn fixed(m: &SliceableModule) -> bool {
    !m.is_dynamic && m.cut_glow_timer <= 0.0
}

fn emit(world_verts: &mut Vec<WorldVertex>, m:&SliceableModule) {
    let pivot = m.bounds.center();
    let glow = (m.cut_glow_timer / 0.65).clamp(0.0, 1.0);
    for tri in &m.mesh.tris {
        let mut col = tri.color;
        // Brief luminous orange/white glow on freshly sliced cross-section caps (PRD v3.0)
        if tri.is_cut_face && glow > 0.01 {
            col = [
                col[0] + (1.0 - col[0]) * glow * 0.75,
                col[1] + (0.62 - col[1]) * glow * 0.65,
                col[2] + (0.28 - col[2]) * glow * 0.55,
                1.0,
            ];
        }
        let n = (m.rotation * tri.normal).normalize_or_zero().to_array();
        for &v in &tri.v {
            let world_p = pivot + m.rotation * (v - pivot) + m.offset;
            world_verts.push(WorldVertex {
                position: world_p.to_array(),
                normal: n,
                color: col,
                material: if tri.is_cut_face { 1.0 } else { material_index(m.material) },
            });
        }
    }
}

fn bake(cell:&WorldCell, simple:bool, valley:bool, seed:u64) -> Vec<WorldVertex> {
    let mut vertices = Vec::with_capacity(2048);
    for m in cell.modules.iter().filter(|m| fixed(m)) {
        if valley && m.material == MaterialKind::Meadow && seed != world_streaming::terrain::LEGACY {
            for tri in world_streaming::terrain::surface(seed,cell.id) {
                for point in tri.v {
                    vertices.push(WorldVertex { position:point.to_array(),normal:tri.normal.to_array(),
                        color:tri.color,material:-3.0 });
                }
            }
            continue;
        }
        if valley && simple {
            if !m.layers.is_solid() && !matches!(m.material, MaterialKind::Foliage | MaterialKind::CheckpointShrine) {
                continue;
            }
            if m.mesh.tris.len() > 70 && !m.mesh.tris.iter().any(|t| t.is_cut_face) {
                let color = m.material.exterior_color();
                if matches!(m.material, MaterialKind::SlateRoofAccent | MaterialKind::OrangeTiledRoof) {
                    let mesh = engine_core::mesh_slicer::SliceableMesh::from_pitched_roof(m.bounds,color);
                    for tri in mesh.tris {
                        for v in tri.v {
                            vertices.push(WorldVertex { position:v.to_array(),normal:tri.normal.to_array(),
                                color,material:material_index(m.material) });
                        }
                    }
                } else {
                    push_box(&mut vertices,m.bounds,color);
                }
                continue;
            }
        }
        emit(&mut vertices,m);
    }
    vertices
}

pub fn prepare(cache:&mut Cache, device:&wgpu::Device, world:&WorldStreamer,
    dynamic:&mut Vec<WorldVertex>, eye:Vec3, forward:Vec3, low:bool) -> Vec<(i32,i32)> {
    cache.retain(|id,_| world.cells.get(id).is_some_and(|c| c.lod != LodLevel::Unloaded));
    let mut visible = Vec::with_capacity(25);
    for cell in world.cells.values().filter(|c| c.lod != LodLevel::Unloaded) {
        let valley = world.level_number == 0;
        let simple = cell.lod == LodLevel::Lod1Silhouette;
        if valley && low && simple {
            let d = cell.bounds.center() - eye;
            if d.x*d.x+d.z*d.z > 117.0*117.0 || d.dot(forward) < -cell.bounds.half_extents().length() {
                continue;
            }
        }
        for m in cell.modules.iter().filter(|m| !fixed(m)) { emit(dynamic,m); }
        let ids = || cell.modules.iter().filter(|m| fixed(m)).map(|m| m.id);
        if !cache.get(&cell.id).is_some_and(|b| b.simple == simple && b.ids.iter().copied().eq(ids())) {
            let data = bake(cell,simple,valley,world.level_seed);
            if data.is_empty() { cache.remove(&cell.id); continue; }
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label:Some("Streamed buildings"),contents:bytemuck::cast_slice(&data),usage:wgpu::BufferUsages::VERTEX,
            });
            cache.insert(cell.id,Batch { buffer,count:data.len() as u32,ids:ids().collect(),simple });
        }
        visible.push(cell.id);
    }
    visible
}

pub fn stream<'a,T: Pod>(slot:&'a mut Option<wgpu::Buffer>, device:&wgpu::Device,
    queue:&wgpu::Queue, data:&[T]) -> Option<&'a wgpu::Buffer> {
    if data.is_empty() { return None; }
    let bytes = bytemuck::cast_slice(data);
    let len = bytes.len() as u64;
    if slot.as_ref().map_or(true,|b| b.size()<len) {
        *slot = Some(device.create_buffer(&wgpu::BufferDescriptor {
            label:Some("Reusable frame stream"),size:len.next_power_of_two(),
            usage:wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,mapped_at_creation:false,
        }));
    }
    let buffer = slot.as_ref()?;
    queue.write_buffer(buffer,0,bytes);
    Some(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unchanged_cells_are_static_but_cuts_invalidate_them() {
        let (mut world,_,_) = WorldStreamer::build_valley(42);
        let cell = &world.cells[&(0,0)];
        let ids:Vec<_> = cell.modules.iter().filter(|m| fixed(m)).map(|m|m.id).collect();
        let full = bake(cell,false,true,42).len();
        let far = bake(cell,true,true,42).len();
        assert!(far < full);
        assert_eq!(ids.len(),cell.modules.len());
        let cached:usize = world.cells.values().filter(|c|c.lod!=LodLevel::Unloaded)
            .map(|c| bake(c,c.lod==LodLevel::Lod1Silhouette,true,42).len()).sum();
        println!("Static scenery vertices cached at spawn {cached}, center cell full {full}, distant {far}");
        let p = cell.modules.iter().find(|m| m.material==MaterialKind::SlashableProp).unwrap().bounds.center();
        let cut = engine_core::mesh_slicer::CutPlane::new(p+Vec3::Z*2.0,Vec3::Y,Vec3::NEG_Z,4.0,1.0);
        assert!(world.apply_world_cut(cut,true)>0);
        let cell = &world.cells[&(0,0)];
        assert!(cell.modules.iter().any(|m|!fixed(m)));
        assert!(!ids.into_iter().eq(cell.modules.iter().filter(|m|fixed(m)).map(|m|m.id)));
    }
}
