//! Original faceted character meshes. Local +Z faces the viewer.
use super::*;
type Color = [f32;4];
const INK: Color = [0.035,0.025,0.085,1.0];
const GOLD: Color = [1.0,0.65,0.13,1.0];
const IVORY: Color = [1.0,0.92,0.81,1.0];
const SKIN: Color = [1.0,0.68,0.51,1.0];

struct Figure<'a> {
    out: &'a mut Vec<WorldVertex>,
    p: Vec3,
    x: Vec3,
    z: Vec3,
    scale: f32,
    sides: usize,
}

fn v(x:f32,y:f32,z:f32) -> Vec3 { Vec3::new(x,y,z) }

impl Figure<'_> {
    fn point(&self, a:Vec3) -> Vec3 {
        self.p + (self.x*a.x + Vec3::Y*a.y + self.z*a.z)*self.scale
    }

    // Capped tapered sections support tilted limbs, layered clothes and hair locks.
    fn part(&mut self, a:Vec3, b:Vec3, r:f32, s:f32, color:Color) {
        let a = self.point(a);
        let b = self.point(b);
        let axis = (b-a).normalize_or_zero();
        let x = axis.cross(if axis.dot(self.z).abs()>0.94 { self.x } else { self.z }).normalize_or_zero();
        let y = axis.cross(x);
        let ray = |i:usize| {
            let t = i as f32 * std::f32::consts::TAU / self.sides as f32;
            (x*t.cos()+y*t.sin())*self.scale
        };
        let mut last = ray(0);
        for i in 1..=self.sides {
            let next = ray(i%self.sides);
            let (p,q,u,w) = (a+last*r,a+next*r,b+next*s,b+last*s);
            let n = (q-p).cross(w-p).normalize_or_zero();
            if s > 0.0 { push_quad(self.out,p,q,u,w,n,color); }
            for (tri, normal) in [([a,q,p],-axis), (if s>0.0 {[b,w,u]} else {[p,q,b]},
                if s>0.0 {axis} else {n})] {
                for t in tri {
                    self.out.push(WorldVertex { position:t.to_array(),normal:normal.to_array(),color,material:-1.0 });
                }
            }
            last = next;
        }
    }

    fn portrait(&mut self, style:usize, enemy:bool, boss:bool, tint:Color, t:f32, step:f32, cast:f32) {
        let hair = if enemy { INK } else { [[0.16,0.09,0.34,1.0],[0.86,0.23,0.22,1.0],[0.62,0.81,0.93,1.0]][style] };
        let cloth = if enemy { [0.075,0.047,0.16,1.0] } else { IVORY };
        let face = if enemy { [0.14,0.12,0.23,1.0] } else { SKIN };
        let sway = 0.024*(t*2.5).sin();
        let head = 1.58 + sway;
        let near = self.sides > 5;
        for side in [-1.0,1.0] {
            let x = side*0.117;
            let foot = v(x,0.08,step*side);
            self.part(foot,v(x,0.82,0.0),0.077,0.108,INK);
            self.part(foot-v(0.0,0.05,0.0),foot+v(0.0,0.065,0.095),0.086,0.075,hair);
            self.part(v(x,0.35,step*side*0.6),v(x,0.40,step*side*0.55),0.095,0.099,GOLD);
            let arm = v(side*0.235,1.275+sway,0.0);
            let hand = v(side*(0.32+cast*0.21),0.78+cast*0.72,0.08-side*step+cast*0.25);
            self.part(arm,hand,0.098,0.132,tint);
            self.part(hand,hand-Vec3::Y*0.093,0.064,0.052,face);
            self.part(arm-Vec3::Y*0.06,arm+Vec3::Y*0.06,0.14,0.09,GOLD);
            // Split coat tails and hanging festival ribbons.
            self.part(v(side*0.16,1.0,-0.12),v(side*0.31,0.39,-0.26+sway),0.10,0.02,tint);
        }
        self.part(v(0.0,0.66,0.0),v(0.0,1.01,0.0),0.315,0.16,tint);
        self.part(v(0.0,0.65,0.0),v(0.0,0.69,0.0),0.327,0.31,GOLD);
        self.part(v(0.0,0.95,0.0),v(0.0,1.31+sway,0.0),0.158,0.237,cloth);
        self.part(v(0.0,0.94,0.0),v(0.0,1.025,0.0),0.187,0.19,INK);
        self.part(v(0.0,1.31+sway,0.0),v(0.0,1.42+sway,0.0),0.242,0.16,tint);
        self.part(v(0.0,1.34+sway,0.24),v(0.0,1.15+sway,0.23),0.063,0.0,GOLD);
        self.part(v(0.0,head-0.195,0.0),v(0.0,head-0.084,0.0),0.106,0.213,face);
        self.part(v(0.0,head-0.084,0.0),v(0.0,head+0.13,0.0),0.213,0.224,face);
        self.part(v(0.0,head+0.073,-0.025),v(0.0,head+0.209,-0.025),0.264,0.174,hair);
        self.part(v(0.0,head+0.209,-0.025),v(0.0,head+0.255,-0.025),0.175,0.0,hair);
        for side in [-1.0,1.0] {
            self.part(v(side*0.2,head+0.12,0.0),v(side*0.25,head-0.22-style as f32*0.072,0.042),0.094,0.0,hair);
            if enemy {
                self.part(v(side*0.165,head+0.12,0.0),v(side*0.35,head+0.46,0.02),0.104,0.0,GOLD);
                self.part(v(side*0.22,1.25,0.0),v(side*0.57,1.56,-0.20),0.139,0.0,tint);
            }
            if boss {
                for k in 0..3 {
                    self.part(v(side*0.2,1.19,-0.2),v(side*(0.63+0.14*k as f32),1.95-0.35*k as f32+sway,-0.39),0.116,0.0,if k==1 {GOLD} else {tint});
                }
            }
            if near {
                let eye = v(side*0.092,head-0.046,0.20);
                self.part(eye-Vec3::Y*0.046,eye+Vec3::Y*0.049,0.037,0.05,if enemy {tint} else {IVORY});
                self.part(eye+v(0.0,-0.04,0.037),eye+v(0.0,0.046,0.037),0.021,0.031,if enemy {IVORY} else {tint});
                self.part(eye+v(0.0,0.009,0.064),eye+v(0.0,0.029,0.064),0.009,0.01,IVORY);
                self.part(eye+v(-side*0.05,0.05,0.04),eye+v(side*0.083,0.066,0.018),0.011,0.0,INK);
                self.part(v(side*0.22,head-0.08,0.125),v(side*0.22,head-0.21,0.125),0.028,0.0,GOLD);
            }
        }
        for k in -2..=2 {
            let x = k as f32*0.078;
            self.part(v(x,head+0.144,0.163-x.abs()*0.26),v(x-0.044,head+0.014,0.244-x.abs()*0.3),0.069,0.0,hair);
        }
        if !enemy {
            self.part(v(0.0,head+0.06,-0.17),v(0.0,head-0.44,-0.25),0.165,0.055,hair);
            self.part(v(-0.033,head-0.121,0.189),v(0.033,head-0.121,0.189),0.007,0.005,INK);
            let gem = v(0.0,2.18+sway*3.0,0.0);
            self.part(gem,gem+Vec3::Y*0.14,0.078,0.0,GOLD);
            self.part(gem,gem-Vec3::Y*0.14,0.078,0.0,GOLD);
        }
    }
}

pub(super) fn draw(out:&mut Vec<WorldVertex>, camera:Vec3, time:f32, valley:bool, enemies:&[InkWraith]) {
    let mut draw_one = |p:Vec3, style:usize, w:Option<&InkWraith>| {
        let delta = camera-p;
        if delta.length_squared()>70.0*70.0 { return; }
        let z = v(delta.x,0.0,delta.z).try_normalize().unwrap_or(Vec3::Z);
        let boss = w.is_some_and(|a| a.boss_name().is_some());
        let mut tint = [[0.12,0.67,0.94,1.0],[0.14,0.85,0.52,1.0],[0.93,0.16,0.33,1.0]][style];
        let mut step = 0.0;
        let mut cast = 0.0;
        if let Some(a) = w {
            if a.is_marked() { tint = GOLD; }
            if matches!(a.state,WraithState::Chase|WraithState::Patrol) { step = (time*9.0).sin()*0.17; }
            if a.state == WraithState::TelegraphAttack { cast=1.0; tint=[1.0,0.12,0.055,1.0]; }
            if a.state == WraithState::Stagger { cast = -0.23; }
        }
        let first = out.len();
        let mut figure = Figure { out, p, x:Vec3::Y.cross(z), z, scale:if boss {1.75} else {1.0},
            sides: if delta.length()<16.0 { 8 } else { 5 } };
        figure.portrait(style,w.is_some(),boss,tint,time,step,cast);
        if let Some(a) = w.filter(|a| a.state == WraithState::Defeated) {
            // Clip every triangle along the actual impact plane, then dissolve
            // the two halves into shrinking fragments of light.
            let original = out.split_off(first);
            for tri in original.chunks_exact(3) {
                for sign in [-1.0,1.0] {
                    let normal = a.split_normal * sign;
                    let mut poly = [Vec3::ZERO;4];
                    let mut count = 0;
                    for i in 0..3 {
                        let u = Vec3::from_array(tri[i].position);
                        let v = Vec3::from_array(tri[(i+1)%3].position);
                        let du = (u-a.split_point).dot(normal);
                        let dv = (v-a.split_point).dot(normal);
                        if du >= 0.0 { poly[count]=u; count+=1; }
                        if (du >= 0.0) != (dv >= 0.0) {
                            poly[count]=u.lerp(v,du/(du-dv)); count+=1;
                        }
                    }
                    if count < 3 { continue; }
                    let mid = poly[..count].iter().copied().sum::<Vec3>() / count as f32;
                    let fade = a.split_offset/1.2;
                    for k in 2..count {
                        for j in [0,k-1,k] {
                            let mut vertex = tri[0];
                            vertex.position = (poly[j].lerp(mid,fade*fade) +
                                normal*a.split_offset*0.53 + Vec3::Y*fade*0.44).to_array();
                            vertex.color = [0.18+0.82*fade,0.86,1.0,1.0];
                            out.push(vertex);
                        }
                    }
                }
            }
        }
    };
    if valley {
        for (i,h) in world_streaming::HUNTS.iter().enumerate() {
            draw_one(h.guide_position(),i,None);
        }
    }
    for w in enemies {
        if w.state != WraithState::Defeated || (w.split_offset > 0.0 && w.split_offset < 1.2) {
            draw_one(w.position, (w.id.wrapping_sub(1)%3) as usize, Some(w));
        }
    }
}

pub(super) fn warnings(out:&mut Vec<WorldVertex>, enemies:&[InkWraith]) {
    for w in enemies {
        if w.boss_name().is_none() || w.state != WraithState::TelegraphAttack { continue; }
        let c = w.danger_center + Vec3::Y*0.035;
        let point = |i:usize| {
            let t = i as f32 * std::f32::consts::TAU/48.0;
            v(t.cos(),0.0,t.sin()) * w.danger_radius
        };
        for i in 0..48 {
            let (a,b) = (point(i),point(i+1));
            push_quad(out,c+a,c+b,c+b*0.92,c+a*0.92,Vec3::Y,[1.0,0.08,0.025,0.95]);
            push_quad(out,c+a*0.92,c+b*0.92,c,c,Vec3::Y,[1.0,0.05,0.02,0.18]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guides_guardians_and_split_faces_emit_finite_triangles() {
        let mut w = InkWraith::new(310001,(0,0),Vec3::ZERO,Vec3::X,Vec3::Z);
        let mut verts = Vec::new();
        draw(&mut verts,Vec3::new(24.0,7.0,24.0),0.0,true,&[]);
        assert!(verts.len()>300);
        verts.clear();
        w.take_damage(999.0, Vec3::ZERO,true);
        w.split_normal = Vec3::new(0.4,0.9,0.0).normalize();
        draw(&mut verts,Vec3::Z*4.0,1.0,false,&[w]);
        assert!(verts.len()>300);
        assert_eq!(verts.len()%3,0);
        assert!(verts.iter().all(|v| Vec3::from_array(v.position).is_finite()));
    }
}
