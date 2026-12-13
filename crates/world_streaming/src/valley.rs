//! One continuous 720 m square city. Zero is reserved for free exploration.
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
        // Generate the original core first so old shrine IDs and seeded heights survive.
        let grid = |r: i32| (-r..=r).flat_map(move |z| (-r..=r).map(move |x| (x,z)));
        for (x,z) in grid(4).chain(grid(7).filter(|(x,z)| x.abs().max(z.abs()) > 4)) {
                let coord = (x, z);
                let legacy = seed == terrain::LEGACY;
                let mut local = terrain::cell_seed(seed,coord);
                let mut roll = || Self::seeded_unit(&mut local);
                let center = Vec3::new(x as f32 * 48.0 + 24.0, 0.0, z as f32 * 48.0 + 24.0);
                let district = match (x, z) {
                    (_, -7..=-5) => "FROSTBELL PASS",
                    (_, 5..=7) => "VERMILION ORCHARD",
                    (-7..=-5, _) => "JADEWIND PEAK",
                    (5..=7, _) => "DUSK HARBOR",
                    (_, -4..=-2) => "CLOUDSTEP HEIGHTS",
                    (_, 2..=4) => "SUNPETAL FIELDS",
                    (-4..=-2, _) => "JADE GARDENS",
                    (2..=4, _) => "AMBER MARKET",
                    _ => "WINDSONG COURT",
                };
                let shrine = x % 3 == 0 && z % 3 == 0;
                let guardian = HUNTS.iter().position(|h| h.arena == coord);
                let protected = shrine || guardian.is_some();
                let roof = if x < -1 || z < -1 { SlateRoofAccent } else { OrangeTiledRoof };
                let mut modules = Vec::new();
                let mut checkpoints = Vec::new();
                let mut enemy_spawns = Vec::new();
                let mut block = |at: Vec3, half: Vec3, mat, layers, cuts| {
                    Self::push_box_module(&mut modules, &mut ids, coord,
                        // Only protected structures keep their original support height.
                        center + at - half, center + at + half, mat, layers, cuts,
                        if cuts > 0 { 0.0 } else { at.y - half.y });
                };
                block(-Vec3::Y, Vec3::new(24.0, 1.0, 24.0), Meadow, stone, 0);
                let (walls, budget) = if protected { (stone, 0) } else { (cut, 3) };
                block(Vec3::Y * 2.75, Vec3::new(6.0, 2.75, 6.0), WarmPlasterWall, walls, budget);
                block(Vec3::Y * 5.75, Vec3::new(6.2, 0.25, 6.2), roof, walls, budget);

                // Four-way elevated arcades with jump gaps at cell borders.
                for d in [Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z] {
                    let next = (x + d.x as i32, z + d.z as i32);
                    if next.0.abs() > 7 || next.1.abs() > 7 { continue; }
                    let across = Vec3::new(d.z.abs(), 0.0, d.x.abs());
                    let half = d.abs() * 8.3 + across * 1.65 + Vec3::Y * 0.28;
                    block(d * 14.5 + Vec3::Y * 5.72, half, StoneTrim, cut, 3);
                    for dist in [9.0, 21.0] {
                        block(d * dist + Vec3::Y * 2.72, Vec3::new(1.45, 2.72, 1.45), WhitePlasterWall, cut, 3);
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
                if let Some(i) = guardian {
                    block(Vec3::Y * 2.98, Vec3::new(10.0, 2.98, 10.0), SlateRoofAccent, stone, 0);
                    enemy_spawns.push(EnemySpawn {
                        id: HUNTS[i].id, position: pad, cell_id: coord, patrol_a: pad, patrol_b: pad,
                    });
                } else if shrine {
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
                let trees = trees_for(seed,coord,center);
                for &(offset, height) in &trees {
                    block(offset + Vec3::Y * height * 0.5,
                        Vec3::new(0.32, height * 0.5, 0.32), SlashableProp, cut, 3);
                }
                add_canopies(&mut modules, &mut ids, coord, center, &trees, seed);
                // Vary the skyline and leave some blocks as open parkland.
                let h = 7.0 + Self::seeded_unit(&mut rng) * if z < -1 { 19.0 } else { 9.0 };
                let housing = if legacy { x >= -1 || z % 2 == 0 }
                    else { roll() < if x <= -2 {0.48} else if z >= 5 {0.58} else {0.88} };
                if guardian.is_none() && (shrine || housing) {
                    let first = modules.len();
                    let (w,d,pitch,home) = if legacy {
                        (5.5,5.5,3.6,center + Vec3::new(12.5,0.0,-13.5))
                    } else {
                        (4.1 + 1.9*roll(), 3.7 + 1.7*roll(), 2.1 + 2.9*roll(),
                            center + Vec3::new(13.0 + roll()*2.4,0.0,-13.0 - roll()*2.4))
                    };
                    let tiles = if !legacy && roll()<0.27 {
                        if roof==SlateRoofAccent { OrangeTiledRoof } else { SlateRoofAccent }
                    } else { roof };
                    let plaster = if z>=5 || (!legacy && roll()<0.45) { WarmPlasterWall } else { WhitePlasterWall };
                    Self::push_sketch_house(&mut modules, &mut ids, coord,
                        home + Vec3::new(-w,0.0,-d), home + Vec3::new(w,h,d),
                        pitch, plaster, tiles, !legacy && roll()<0.36, true);
                    // Glazed porch awning, twin red posts and lanterns.
                    let front = home + Vec3::Z*(d+1.0);
                    for side in [-1.0,1.0] {
                        let p = front + Vec3::X*side*2.6;
                        Self::push_box_module(&mut modules,&mut ids,coord,
                            p-Vec3::new(0.16,0.0,0.16),p+Vec3::new(0.16,3.3,0.16),
                            OrangeTiledRoof,cut,3,0.0);
                        Self::push_box_module(&mut modules,&mut ids,coord,
                            p+Vec3::new(-0.25,2.1,0.15),p+Vec3::new(0.25,2.91,0.67),
                            InkWindowAccent,CollisionLayer::SLICEABLE_WORLD,2,0.0);
                    }
                    Self::push_pitched_roof_module(&mut modules,&mut ids,coord,
                        Aabb::new(front+Vec3::new(-3.5,3.25,-1.8),front+Vec3::new(3.5,4.7,1.2)),
                        tiles,cut,3,0.0);
                    if !legacy {
                        // Painted shutters and a shallow timber balcony, kept non-solid.
                        for side in [-1.0,1.0] {
                            let at = front + Vec3::new(side*(w-0.65),0.0,-0.93);
                            Self::push_box_module(&mut modules,&mut ids,coord,
                                at+Vec3::new(-0.22,1.7,-0.12),at+Vec3::new(0.22,h-1.2,0.08),
                                tiles,CollisionLayer::SLICEABLE_WORLD,2,0.0);
                        }
                        if h>9.0 && roll()<0.6 {
                            Self::push_box_module(&mut modules,&mut ids,coord,
                                front+Vec3::new(-w+0.6,5.1,-1.15),front+Vec3::new(w-0.6,5.34,0.22),
                                StoneTrim,CollisionLayer::SLICEABLE_WORLD,2,0.0);
                            for j in -3..=3 {
                                let at = front+Vec3::X*(j as f32*0.85);
                                Self::push_box_module(&mut modules,&mut ids,coord,
                                    at+Vec3::new(-0.08,5.33,0.02),at+Vec3::new(0.08,6.15,0.17),
                                    SlashableProp,CollisionLayer::SLICEABLE_WORLD,1,0.0);
                            }
                            Self::push_box_module(&mut modules,&mut ids,coord,
                                front+Vec3::new(-2.9,6.12,-0.03),front+Vec3::new(2.9,6.26,0.20),
                                tiles,CollisionLayer::SLICEABLE_WORLD,2,0.0);
                        }
                        orient_home(&mut modules[first..],home,if roll()<0.5 {0} else {3},roll());
                    }
                }
                if !shrine && (x*z) % 3 != 0 {
                    Self::push_authored_tower(&mut modules, &mut ids, coord,
                        Aabb::new(center + Vec3::new(-17.0, 0.0, -17.0),
                            center + Vec3::new(-10.0, h + 5.0, -10.0)), cut, 3, 0.0);
                }
                for m in &mut modules {
                    if m.layers == CollisionLayer::NONE && m.material != CheckpointShrine {
                        m.layers = CollisionLayer::SLICEABLE_WORLD;
                        m.remaining_cuts = 2;
                    }
                }
                cells.insert(coord, WorldCell {
                    id: coord, district_name: district.into(),
                    bounds: Aabb::from_center_half_extents(center, Vec3::new(24.0, 55.0, 24.0)),
                    lod: LodLevel::Unloaded, modules, checkpoints, enemy_spawns,
                });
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

// Quarter turns preserve exact axis-aligned colliders and cut surfaces.
fn orient_home(parts:&mut [SliceableModule], center:Vec3, turns:u32, shade:f32) {
    let rotate = |mut v:Vec3| {
        for _ in 0..turns { v=Vec3::new(v.z,v.y,-v.x); }
        v
    };
    for part in parts {
        for tri in &mut part.mesh.tris {
            for p in &mut tri.v { *p = center + rotate(*p-center); }
            tri.normal=rotate(tri.normal);
            if matches!(part.material,MaterialKind::WhitePlasterWall|MaterialKind::WarmPlasterWall) {
                tri.color[0] *= 0.84+0.16*shade;
                tri.color[1] *= 0.88+0.09*shade;
                tri.color[2] *= 1.0-0.24*shade;
            }
        }
        let a=center+rotate(part.bounds.min-center);
        let b=center+rotate(part.bounds.max-center);
        part.bounds=Aabb::new(a.min(b),a.max(b));
    }
}

fn trees_for(seed:u64,coord:(i32,i32),center:Vec3) -> Vec<(Vec3,f32)> {
    if seed==terrain::LEGACY { return grove(coord).to_vec(); }
    let mut state = terrain::cell_seed(seed ^ 0xD61A54, coord);
    let mut roll = || WorldStreamer::seeded_unit(&mut state);
    let mut trees:Vec<(Vec3,f32)> = Vec::with_capacity(6);
    let count = 2 + (roll()*3.0) as usize + usize::from(coord.0 < -1 || coord.1 >= 5);
    for i in 0..count {
        // Vary density on each bank, leaving terraces and north-side homes clear.
        let side = if i == 0 || (i>1 && roll()<0.60) {-1.0} else {1.0};
        for _ in 0..16 {
            let offset = Vec3::new(side*(8.8+roll()*11.0),0.0,6.5+roll()*13.0);
            if HUNTS.iter().any(|h| h.arena==coord) && offset.x.abs().max(offset.z)<12.0 { continue; }
            if trees.iter().any(|(p,_)| p.distance_squared(offset)<5.3*5.3) { continue; }
            let ground = terrain::height(seed,center+offset).unwrap_or_default();
            trees.push((offset,ground+4.2+roll()*5.7));
            break;
        }
    }
    trees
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

// Two tapered rings of facets catch the sun in distinct bands.
fn crown(out: &mut Vec<engine_core::mesh_slicer::MeshTri>, p: Vec3, size: Vec3, color: [f32; 4]) {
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
            for [a,b,c] in [[p+u,q,r],[p+u,r,p+v],[q,p+w,r]] {
                if let Some(tri) = engine_core::mesh_slicer::MeshTri::new(a,b,c,color,false) {
                    out.push(tri);
                }
            }
        }
    }
}

fn add_canopies(out: &mut Vec<SliceableModule>, ids: &mut u64, (x,z): (i32,i32), center: Vec3,
    trees:&[(Vec3,f32)], seed:u64) {
    let mut state=terrain::cell_seed(seed ^ 0x5137,(x,z));
    let mut roll=|| WorldStreamer::seeded_unit(&mut state);
    for (i, &(offset, h)) in trees.iter().enumerate() {
        let p = center + offset;
        let bloom = match (x,z,i) {
            (_, 2..=7, _) => [1.0, 0.48, 0.09, 1.0],
            (_, -7..=-2, _) => [0.08, 0.48, 0.44, 1.0],
            (_, _, 0) => [1.0, 0.41, 0.56, 1.0],
            _ => [0.34, 0.73, 0.12, 1.0],
        };
        let tip = p + Vec3::Y*h;
        let mut mesh = SliceableMesh { tris: Vec::new() };
        if seed==terrain::LEGACY {
            crown(&mut mesh.tris, tip, Vec3::new(3.9,3.0,3.2), bloom);
        } else {
            let pine = z <= -3 || roll() < 0.16;
            let radius = if pine { 1.7+roll()*0.84 } else {2.55+roll()*1.29};
            let height = if pine {3.4+roll()*1.4} else {2.0+roll()*1.39};
            let mut color=bloom;
            if pine { color=[0.06,0.35+roll()*0.19,0.25,1.0]; }
            let tint = 0.79+roll()*0.24;
            crown(&mut mesh.tris,tip,Vec3::new(radius,height,radius*(0.73+roll()*0.31)),color);
            // Shear the crown towards the prevailing wind. Keep the same convex
            // topology so a slash can still generate closed cut caps.
            let lean = (roll()-0.33)*0.48;
            for tri in &mut mesh.tris {
                for p in &mut tri.v { p.x+=(p.y-tip.y)*lean; }
                tri.normal=(tri.v[1]-tri.v[0]).cross(tri.v[2]-tri.v[0]).normalize_or_zero();
                let light=tint*(0.83+tri.normal.y*0.21+roll()*0.10);
                for c in &mut tri.color[..3] { *c *= light; }
                if z <= -5 && tri.normal.y > 0.48 { tri.color=[0.82,0.93,1.0,1.0]; }
            }
        }
        let bounds = mesh.compute_bounds().unwrap();
        let mut piece = SliceableModule::new_box(*ids, (x,z), bounds, MaterialKind::Foliage,
            CollisionLayer::SLICEABLE_WORLD, 3, 0.0);
        *ids += 1;
        piece.mesh = mesh;
        out.push(piece);
    }
}

pub struct Hunt {
    pub id: u64,
    pub guide: &'static str,
    pub home: (i32,i32),
    pub arena: (i32,i32),
    pub request: &'static str,
    pub reward: &'static str,
}

impl Hunt {
    pub fn guide_position(&self) -> Vec3 {
        Vec3::new(26.4 + 48.0*self.home.0 as f32, 6.0, 21.5 + 48.0*self.home.1 as f32)
    }
}

pub const HUNTS: [Hunt;3] = [
    Hunt { id: 310001, guide: "SORA", home: (0,0), arena: (0,-5),
        request: "FREE THE NORTH BELLS", reward: "DOUBLE JUMP" },
    Hunt { id: 310002, guide: "MEI", home: (-3,0), arena: (-5,0),
        request: "BREAK THE JADE CURSE", reward: "FASTER DASH" },
    Hunt { id: 310003, guide: "REN", home: (3,0), arena: (5,0),
        request: "SAVE THE DUSK FLEET", reward: "LONGER WALL RUN" },
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seeded_groves_repeat_without_blocking_paths() {
        let center=Vec3::new(24.0,0.0,24.0);
        let a=trees_for(991,(0,0),center);
        assert_eq!(a,trees_for(991,(0,0),center));
        assert_ne!(a,trees_for(993,(0,0),center));
        assert_eq!(trees_for(terrain::LEGACY,(0,0),center),grove((0,0)).to_vec());
        for z in -7..=7 {
            for x in -7..=7 {
                let grove=trees_for(87,(x,z),center+Vec3::new(x as f32*48.0,0.0,z as f32*48.0));
                assert!(grove.len()>=2);
                for (i,(p,_)) in grove.iter().enumerate() {
                    assert!(p.x.abs()>8.0 && p.z>6.0);
                    assert!(grove[..i].iter().all(|(q,_)|q.distance(*p)>=5.299));
                }
            }
        }
    }

    #[test]
    fn trunks_split_and_their_canopies_lose_support() {
        let (mut world,_,_) = WorldStreamer::build_valley(32);
        let tree = world.cells[&(0,0)].modules.iter().find(|m|m.material==MaterialKind::SlashableProp && m.layers.is_solid()).unwrap();
        let mut base = tree.bounds.center();
        base.y = 1.0;
        let plane = CutPlane::new(base + Vec3::Z*2.0, Vec3::Y, Vec3::NEG_Z,4.0,1.0);
        assert!(world.apply_world_cut(plane,true) > 0);
        let modules = &world.cells[&(0,0)].modules;
        assert!(modules.iter().any(|m| m.material == MaterialKind::Foliage && m.is_dynamic));
        assert!(modules.iter().any(|m| m.material == MaterialKind::Foliage && !m.is_dynamic));
        assert_eq!(world.cells.values().flat_map(|c| &c.enemy_spawns)
            .filter(|s| HUNTS.iter().any(|h| h.id==s.id)).count(),3);
    }

    #[test]
    fn valley_streams_all_twenty_five_shrines_and_links_neighbors() {
        let (mut world, links, _) = WorldStreamer::build_valley(42);
        assert_eq!(world.cells.len(), 225);
        assert_eq!(links.len(), 420);
        assert_eq!(world.route_roofs.len(), 25);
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
