//! Shared triangular height field. Evaluate only when baking a visible cell
//! or querying the surface under the player, never store all 225 meshes.
use super::*;
use engine_core::mesh_slicer::MeshTri;

pub const LEGACY: u64 = 0xA11C_E50D_1234_BEEF;
const STEP: f32 = 4.0;
const N: usize = 12;

pub(crate) fn cell_seed(seed:u64, (x,z):(i32,i32)) -> u64 {
    let mut s = seed ^ (x as u64).wrapping_mul(0x9E3779B97F4A7C15)
        ^ (z as u64).wrapping_mul(0xD1B54A32D192ED03);
    s = (s ^ (s >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    s = (s ^ (s >> 27)).wrapping_mul(0x94D049BB133111EB);
    (s ^ (s >> 31)).max(1)
}

fn node(seed:u64, x:f32, z:f32) -> f32 {
    let phase = (seed as u32 & 65535) as f32 * 0.000096;
    let u = x.rem_euclid(48.0) - 24.0;
    let v = z.rem_euclid(48.0) - 24.0;
    // Flatten crossings, garden steps and building foundations. At cell
    // boundaries the masks converge to the same samples from both sides.
    let clear = ((u.abs().min(v.abs()) - 5.0)/9.0).clamp(0.0,1.0);
    let foundation = if v < 0.0 {
        ((u.abs().max(v.abs()) - 18.0) / 8.0).clamp(0.0,1.0)
    } else { 1.0 };
    let ridge = (x*0.043 + phase + (z*0.054).sin()).sin();
    let fold = (z*0.094 - phase*2.0 + x*0.039).cos();
    let small = (x*0.19 + z*0.11 + phase*3.0).sin();
    clear * foundation * (1.55 + ridge*0.85 + fold*0.64 + small*0.28).max(0.0)
}

pub fn height(seed:u64, p:Vec3) -> Option<f32> {
    let (cx,cz) = WorldStreamer::world_to_cell(p);
    if seed == LEGACY || !(-7..=7).contains(&cx) || !(-7..=7).contains(&cz) { return None; }
    let x = (p.x/STEP).floor()*STEP;
    let z = (p.z/STEP).floor()*STEP;
    let u = (p.x-x)/STEP;
    let v = (p.z-z)/STEP;
    let b = node(seed,x+STEP,z);
    let c = node(seed,x,z+STEP);
    Some(if u+v <= 1.0 {
        node(seed,x,z)*(1.0-u-v) + b*u + c*v
    } else {
        node(seed,x+STEP,z+STEP)*(u+v-1.0) + b*(1.0-v) + c*(1.0-u)
    })
}

pub fn surface(seed:u64, cell:(i32,i32)) -> Vec<MeshTri> {
    let mut points = [[Vec3::ZERO;N+1];N+1];
    for (j,row) in points.iter_mut().enumerate() {
        for (i,p) in row.iter_mut().enumerate() {
            let x = cell.0 as f32*48.0+i as f32*STEP;
            let z = cell.1 as f32*48.0+j as f32*STEP;
            *p=Vec3::new(x,node(seed,x,z),z);
        }
    }
    let mut triangles=Vec::with_capacity(N*N*2);
    for j in 0..N {
        for i in 0..N {
            let (a,b,c,d)=(points[j][i],points[j][i+1],points[j+1][i],points[j+1][i+1]);
            for [p,q,r] in [[a,c,b],[d,b,c]] {
                triangles.push(MeshTri::new(p,q,r,[1.0;4],false).unwrap());
            }
        }
    }
    triangles
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_triangle_matches_walking_height_and_cell_edges() {
        let mut peak=0.0f32;
        for coord in [(-4,-3),(-1,0),(0,0),(1,0),(4,3)] {
            for tri in surface(9191,coord) {
                let p = (tri.v[0]+tri.v[1]+tri.v[2])/3.0;
                assert!((height(9191,p).unwrap()-p.y).abs()<0.0001);
                assert!(tri.normal.y>0.0);
                peak=peak.max(p.y);
            }
        }
        assert!(peak>1.0);
        for x in -6..=7 {
            let p=Vec3::new(x as f32*48.0,0.0,39.0);
            assert!((height(9191,p-Vec3::X*0.001).unwrap()-height(9191,p).unwrap()).abs()<0.002);
        }
        assert!(height(9191,Vec3::X*500.0).is_none());
    }
}
