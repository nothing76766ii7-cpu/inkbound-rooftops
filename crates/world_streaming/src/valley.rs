//! One continuous 432 m square city. Zero is reserved for free exploration.
use super::*;

impl WorldStreamer {
    pub fn build_valley(seed: u64) -> (Self, Vec<PaintPlatformAnchor>, Vec<PaintGlyphPuzzle>) {
        use MaterialKind::*;
        let mut cells = HashMap::new();
        let mut ids = 1u64;
        let mut anchors = Vec::new();
        let mut shrines = Vec::new();
        let mut rng = seed | 1;
        let stone = CollisionLayer::STRUCTURAL.union(CollisionLayer::PAINTABLE)
            .union(CollisionLayer::CLIMBABLE).union(CollisionLayer::WALL_RUNNABLE);
        let cut = stone.union(CollisionLayer::SLICEABLE_WORLD);
        let start = Vec3::new(24.0, 6.22, 24.0);
        for z in -4i32..=4 {
            for x in -4i32..=4 {
                let coord = (x, z);
                let center = Vec3::new(x as f32 * 48.0 + 24.0, 0.0, z as f32 * 48.0 + 24.0);
                let district = match (x, z) {
                    (_, -4..=-2) => "CLOUDSTEP HEIGHTS",
                    (_, 2..=4) => "SUNPETAL FIELDS",
                    (-4..=-2, _) => "JADE GARDENS",
                    (2..=4, _) => "AMBER MARKET",
                    _ => "WINDSONG COURT",
                };
                let shrine = x % 3 == 0 && z % 3 == 0;
                let roof = if x < -1 || z < -1 { SlateRoofAccent } else { OrangeTiledRoof };
                let mut modules = Vec::new();
                let mut checkpoints = Vec::new();
                let mut enemy_spawns = Vec::new();
                let mut block = |at: Vec3, half: Vec3, mat, layers, cuts| {
                    Self::push_box_module(&mut modules, &mut ids, coord,
                        // Bridge decks and eaves are permanent even when adjacent
                        // cuttable structures lose their support.
                        center + at - half, center + at + half, mat, layers, cuts, at.y - half.y);
                };
                block(-Vec3::Y, Vec3::new(24.0, 1.0, 24.0), Meadow, stone, 0);
                block(Vec3::Y * 2.75, Vec3::new(6.0, 2.75, 6.0), WarmPlasterWall, stone, 0);
                block(Vec3::Y * 5.75, Vec3::new(6.2, 0.25, 6.2), roof, stone, 0);

                // Four-way elevated arcades with jump gaps at cell borders.
                for d in [Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z] {
                    let next = (x + d.x as i32, z + d.z as i32);
                    if next.0.abs() > 4 || next.1.abs() > 4 { continue; }
                    let across = Vec3::new(d.z.abs(), 0.0, d.x.abs());
                    let half = d.abs() * 8.3 + across * 1.65 + Vec3::Y * 0.28;
                    block(d * 14.5 + Vec3::Y * 5.72, half, StoneTrim, stone, 0);
                    for dist in [9.0, 21.0] {
                        block(d * dist + Vec3::Y * 2.72, Vec3::new(0.8, 2.72, 0.8), WhitePlasterWall, stone, 0);
                    }
                    if d.x + d.z > 0.0 {
                        let mid = center + d * 24.0 + Vec3::Y * 5.8;
                        anchors.push(PaintPlatformAnchor {
                            id: 100_000 + anchors.len() as u64, cell_id: Self::world_to_cell(mid),
                            bounds: Aabb::from_center_half_extents(mid, Vec3::new(1.2, 0.2, 1.2)),
                            active_remaining_secs: 0.0, max_duration_secs: 14.0,
                        });
                    }
                }
                // Four ascending garden terraces provide a hook-free way back up.
                for i in 0..4 {
                    let y = (i + 1) as f32 * 0.6;
                    block(Vec3::new(4.1, y, 16.5 - i as f32 * 3.0),
                        Vec3::new(1.7, y, 1.5), StoneTrim, stone, 0);
                }
                let pad = center + Vec3::Y * 6.22;
                if shrine {
                    checkpoints.push(Checkpoint { id: format!("wind_{}", shrines.len()), position: pad, cell_id: coord });
                    shrines.push(pad);
                    block(Vec3::Y * 6.06, Vec3::new(1.8, 0.06, 1.8), CheckpointShrine, CollisionLayer::NONE, 0);
                    // Tiered bell tower beside the crossing, clear of all four paths.
                    let tower = Vec3::new(-10.0, 0.0, -10.0);
                    let top = 20.0 + (x - z).abs() as f32 * 1.5;
                    block(tower + Vec3::Y * top * 0.5, Vec3::new(2.3, top * 0.5, 2.3), InkWindowAccent, stone, 0);
                    for tier in 0..4 {
                        let radius = 4.2 - tier as f32 * 0.45;
                        block(tower + Vec3::Y * (top - tier as f32 * 3.2),
                            Vec3::new(radius, 0.35, radius), roof, stone, 0);
                    }
                    block(tower + Vec3::Y * (top + 1.8), Vec3::new(0.55, 1.5, 0.55), CheckpointShrine, stone, 0);
                } else if (x + 2*z).rem_euclid(4) == 1 {
                    enemy_spawns.push(EnemySpawn {
                        id: 200_000 + cells.len() as u64, position: pad, cell_id: coord,
                        patrol_a: pad - Vec3::X * 4.0, patrol_b: pad + Vec3::X * 4.0,
                    });
                }
                for (offset, height) in grove(coord) {
                    block(offset + Vec3::Y * height * 0.5,
                        Vec3::new(0.32, height * 0.5, 0.32), SlashableProp, stone, 0);
                }
                // Vary the skyline and leave some blocks as open parkland.
                let h = 7.0 + Self::seeded_unit(&mut rng) * if z < -1 { 19.0 } else { 9.0 };
                if x >= -1 || z % 2 == 0 {
                    Self::push_sketch_house(&mut modules, &mut ids, coord,
                        center + Vec3::new(7.0, 0.0, -19.0), center + Vec3::new(18.0, h, -8.0),
                        3.6, WhitePlasterWall, roof, false, true);
                }
                if !shrine && (x*z) % 3 != 0 {
                    Self::push_authored_tower(&mut modules, &mut ids, coord,
                        Aabb::new(center + Vec3::new(-17.0, 0.0, -17.0),
                            center + Vec3::new(-10.0, h + 5.0, -10.0)), cut, 3, 0.0);
                }
                cells.insert(coord, WorldCell {
                    id: coord, district_name: district.into(),
                    bounds: Aabb::from_center_half_extents(center, Vec3::new(24.0, 55.0, 24.0)),
                    lod: LodLevel::Unloaded, modules, checkpoints, enemy_spawns,
                });
            }
        }
        let mut world = Self {
            cells, active_cell: (0, 0), lod0_radius: 1, lod1_radius: 2,
            next_module_id: ids, cut_history: Vec::new(), dust_puffs: Vec::new(),
            telemetry: WorldCutTelemetry::default(), max_dynamic_bodies: 28,
            landed_fragments_this_tick: 0, level_number: 0, level_seed: seed,
            level_start: start, level_exit: start, route_roofs: shrines,
        };
        world.update_streaming(start);
        (world, anchors, Vec::new())
    }
}

/// Trunks and crowns share the same deterministic placement.
pub fn grove((x,z): (i32,i32)) -> [(Vec3, f32); 3] {
    let offsets = [(-13.0,12.0), (14.0,16.0), (-18.0,6.0)];
    std::array::from_fn(|i| {
        let (u,v) = offsets[i];
        let h = 4.8 + (3*x + z + i as i32).rem_euclid(5) as f32;
        (Vec3::new(u,0.0,v), h)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn valley_streams_all_nine_shrines_and_links_neighbors() {
        let (mut world, links, _) = WorldStreamer::build_valley(42);
        assert_eq!(world.cells.len(), 81);
        assert_eq!(links.len(), 144);
        assert_eq!(world.route_roofs.len(), 9);
        assert_eq!(world.route_roofs[4], world.level_start);
        world.reconcile_structural_support();
        assert!(world.cells.values().flat_map(|c| &c.modules)
            .filter(|m| m.layers.is_solid() && !m.layers.contains(CollisionLayer::SLICEABLE_WORLD))
            .all(|m| !m.is_dynamic));
        for p in world.route_roofs.clone() {
            world.update_streaming(p);
            let cell = &world.cells[&world.active_cell];
            assert_eq!(cell.lod, LodLevel::Lod0Full);
            assert_eq!(cell.checkpoints[0].position, p);
            assert!(world.collect_colliders().iter().any(|c|
                (c.bounds.max.y - 6.0).abs() < 0.01 &&
                (c.bounds.center() - p).length() < 1.0));
        }
    }
}
