//! Ink Wraith enemy AI archetype (PRD section 3.9).
//!
//! Full state machine: Idle, Patrol, Investigate, Chase, TelegraphAttack, Attack,
//! Stagger, Recover, Defeated, Reset. Supports paint-mark vulnerability and
//! dimensional-slash visual split animation.

use engine_core::{Aabb, Collider, CollisionLayer};
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WraithState {
    Idle,
    Patrol,
    Investigate,
    Chase,
    TelegraphAttack,
    Attack,
    Stagger,
    Recover,
    Defeated,
    Reset,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InkWraith {
    pub id: u64,
    pub cell_id: (i32, i32),
    pub position: Vec3,
    pub spawn_position: Vec3,
    pub patrol_a: Vec3,
    pub patrol_b: Vec3,
    pub patrol_to_b: bool,
    pub health: f32,
    pub max_health: f32,
    pub state: WraithState,
    pub state_timer: f32,
    pub paint_marked_timer: f32,
    /// Visual split separation `[0.0, 1.5]` meters when defeated by Dimensional Slash.
    pub split_offset: f32,
    #[serde(default)]
    pub split_normal: Vec3,
    #[serde(default)]
    pub split_point: Vec3,
    pub attack_cooldown: f32,
    #[serde(default)]
    pub danger_center: Vec3,
    #[serde(default)]
    pub danger_radius: f32,
    #[serde(default)]
    pub pattern: u32,
}

impl InkWraith {
    pub fn new(id: u64, cell_id: (i32, i32), spawn: Vec3, patrol_a: Vec3, patrol_b: Vec3) -> Self {
        let hp = match id { 310001 => 420.0, 310002 => 510.0, 310003 => 600.0, _ => 120.0 };
        Self {
            danger_center: spawn,
            danger_radius: 0.0,
            pattern: 0,
            id,
            cell_id,
            position: spawn,
            spawn_position: spawn,
            patrol_a,
            patrol_b,
            patrol_to_b: true,
            health: hp,
            max_health: hp,
            state: WraithState::Patrol,
            state_timer: 0.0,
            paint_marked_timer: 0.0,
            split_offset: 0.0,
            split_normal: Vec3::Y,
            split_point: spawn + Vec3::Y,
            attack_cooldown: 0.0,
        }
    }

    pub fn boss_name(&self) -> Option<&'static str> {
        match self.id {
            310001 => Some("FROST CHIMES"),
            310002 => Some("JADE SENTINEL"),
            310003 => Some("DUSK ADMIRAL"),
            _ => None,
        }
    }

    pub fn enraged(&self) -> bool { self.health <= self.max_health * 0.5 }

    pub fn is_marked(&self) -> bool {
        self.paint_marked_timer > 0.0
    }

    pub fn apply_paint_mark(&mut self, duration_secs: f32) {
        if self.state != WraithState::Defeated {
            self.paint_marked_timer = self.paint_marked_timer.max(duration_secs);
        }
    }

    pub fn take_damage(&mut self, damage: f32, knockback: Vec3, split_vfx: bool) {
        if self.state == WraithState::Defeated {
            return;
        }
        self.health = (self.health - damage.max(0.0)).max(0.0);
        // Guardians hold their ground and finish committed attacks.
        if self.boss_name().is_some() && self.health > 0.0 { return; }
        if self.boss_name().is_none() {
            self.position += Vec3::new(knockback.x, 0.0, knockback.z) * 0.08;
        }
        if self.health <= 0.0 {
            self.state = WraithState::Defeated;
            self.state_timer = 0.0;
            if split_vfx {
                self.split_offset = 0.05;
            }
        } else {
            self.state = WraithState::Stagger;
            self.state_timer = 0.45;
        }
    }

    pub fn reset(&mut self) {
        self.pattern = 0;
        self.danger_radius = 0.0;
        self.position = self.spawn_position;
        self.health = self.max_health;
        self.state = WraithState::Patrol;
        self.state_timer = 0.0;
        self.paint_marked_timer = 0.0;
        self.split_offset = 0.0;
        self.attack_cooldown = 0.0;
    }

    pub fn collider(&self) -> Collider {
        let scale = if self.boss_name().is_some() { 1.75 } else { 1.0 };
        Collider {
            id: self.id,
            surface_id: self.id as u32,
            cell_id: self.cell_id,
            bounds: Aabb::from_center_half_extents(
                self.position + Vec3::Y * scale,
                Vec3::new(0.55, 1.0, 0.55) * scale,
            ),
            layers: CollisionLayer::SLASHABLE_ENEMY,
            active: self.state != WraithState::Defeated,
        }
    }

    fn guardian_tick(&mut self, player: Vec3, dt: f32) -> f32 {
        let offset = player - self.spawn_position;
        if offset.length() > 35.0 {
            self.reset();
            return 0.0;
        }
        let delta = player - self.position;
        let fast = self.enraged();
        self.state_timer -= dt;
        match self.state {
            WraithState::TelegraphAttack => {
                if self.state_timer <= 0.0 {
                    self.state = WraithState::Recover;
                    self.state_timer = if fast { 0.85 } else { 1.45 };
                    let d = player - self.danger_center;
                    if d.y.abs() < 1.55 && d.x*d.x + d.z*d.z <= self.danger_radius.powi(2) {
                        return if fast { 31.0 } else { 22.0 };
                    }
                }
            }
            WraithState::Recover if self.state_timer > 0.0 => {}
            _ => {
                self.state = WraithState::Chase;
                let flat = Vec3::new(delta.x,0.0,delta.z);
                if flat.length() > 2.6 {
                    self.position += flat.normalize() * dt * if fast { 4.8 } else { 3.1 };
                    let d = self.position - self.spawn_position;
                    self.position = self.spawn_position + d.clamp_length_max(7.0);
                }
                if flat.length() <= 13.0 && delta.y.abs() < 3.0 {
                    self.state = WraithState::TelegraphAttack;
                    self.state_timer = if fast { 0.78 } else { 1.15 };
                    // Lock the danger zone when the windup starts. It never tracks a dodge.
                    let aimed = match self.id {
                        310001 => self.pattern % 3 != 2,
                        310002 => flat.length() > 5.0,
                        _ => self.pattern % 2 == 0,
                    };
                    self.danger_center = if aimed {
                        Vec3::new(player.x, self.spawn_position.y, player.z)
                    } else { self.position };
                    self.danger_radius = if aimed { 2.7 } else { 5.6 };
                    self.pattern += 1;
                }
            }
        }
        0.0
    }

    /// Advances AI simulation; returns damage dealt to the player this tick (if any).
    pub fn tick(&mut self, player_pos: Vec3, dt: f32) -> f32 {
        self.paint_marked_timer = (self.paint_marked_timer - dt).max(0.0);
        self.attack_cooldown = (self.attack_cooldown - dt).max(0.0);

        if self.boss_name().is_some() && self.state != WraithState::Defeated {
            return self.guardian_tick(player_pos, dt);
        }
        let to_player = player_pos - self.position;
        let dist = to_player.length();

        // Variable rate / sleep culling far from player
        if dist > 65.0 && self.state != WraithState::Defeated {
            self.state = WraithState::Idle;
            return 0.0;
        }

        match self.state {
            WraithState::Idle => {
                if dist < 24.0 {
                    self.state = WraithState::Investigate;
                } else {
                    self.state = WraithState::Patrol;
                }
            }
            WraithState::Patrol => {
                if dist < 18.0 {
                    self.state = WraithState::Chase;
                    return 0.0;
                }
                let target = if self.patrol_to_b {
                    self.patrol_b
                } else {
                    self.patrol_a
                };
                let step = target - self.position;
                let flat = Vec3::new(step.x, 0.0, step.z);
                if flat.length() < 0.6 {
                    self.patrol_to_b = !self.patrol_to_b;
                } else {
                    self.position += flat.normalize() * 2.4 * dt;
                }
            }
            WraithState::Investigate => {
                if dist < 16.0 {
                    self.state = WraithState::Chase;
                } else if dist > 28.0 {
                    self.state = WraithState::Reset;
                }
            }
            WraithState::Chase => {
                if dist > 26.0 {
                    self.state = WraithState::Reset;
                    return 0.0;
                }
                if dist <= 2.4 && self.attack_cooldown <= 0.0 {
                    self.state = WraithState::TelegraphAttack;
                    self.state_timer = 0.55;
                    return 0.0;
                }
                let dir = Vec3::new(to_player.x, 0.0, to_player.z).normalize_or_zero();
                self.position += dir * 4.4 * dt;
            }
            WraithState::TelegraphAttack => {
                self.state_timer -= dt;
                if self.state_timer <= 0.0 {
                    self.state = WraithState::Attack;
                    self.state_timer = 0.15;
                }
            }
            WraithState::Attack => {
                self.state_timer -= dt;
                if self.state_timer <= 0.0 {
                    self.state = WraithState::Recover;
                    self.state_timer = 0.70;
                    self.attack_cooldown = 1.4;
                    if dist <= 3.0 {
                        return 14.0;
                    }
                }
            }
            WraithState::Stagger => {
                self.state_timer -= dt;
                if self.state_timer <= 0.0 {
                    self.state = WraithState::Chase;
                }
            }
            WraithState::Recover => {
                self.state_timer -= dt;
                if self.state_timer <= 0.0 {
                    self.state = WraithState::Chase;
                }
            }
            WraithState::Defeated => {
                if self.split_offset > 0.0 {
                    self.split_offset = (self.split_offset + dt * 1.4).min(1.2);
                }
            }
            WraithState::Reset => {
                let back = self.spawn_position - self.position;
                let flat = Vec3::new(back.x, 0.0, back.z);
                if flat.length() < 0.8 {
                    self.state = WraithState::Patrol;
                } else {
                    self.position += flat.normalize() * 4.0 * dt;
                }
            }
        }
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guardian_locks_target_and_respects_dodge_and_defeat() {
        let mut w = InkWraith::new(310001,(0,0),Vec3::ZERO,Vec3::ZERO,Vec3::ZERO);
        w.tick(Vec3::X,0.02);
        assert_eq!(w.state,WraithState::TelegraphAttack);
        w.take_damage(220.0,Vec3::ZERO,false);
        assert!(w.enraged());
        assert_eq!(w.tick(Vec3::X*6.0,1.2),0.0);
        w.tick(Vec3::X,2.0);
        assert!(w.tick(Vec3::X,1.0)>0.0);
        w.take_damage(300.0,Vec3::ZERO,true);
        assert_eq!(w.tick(Vec3::ZERO,2.0),0.0);
        assert!(!w.collider().active);
    }

    #[test]
    fn wraith_transitions_chase_telegraph_attack_and_defeat() {
        let mut wraith = InkWraith::new(
            1,
            (0, -1),
            Vec3::new(0.0, 13.6, -60.0),
            Vec3::new(-4.0, 13.6, -60.0),
            Vec3::new(4.0, 13.6, -60.0),
        );
        // Player enters close range
        wraith.tick(Vec3::new(0.0, 13.6, -58.0), 0.016);
        assert_eq!(wraith.state, WraithState::Chase);

        wraith.tick(Vec3::new(0.0, 13.6, -58.5), 0.016);
        assert_eq!(wraith.state, WraithState::TelegraphAttack);

        // Mark and defeat with dimensional slash
        wraith.apply_paint_mark(6.0);
        assert!(wraith.is_marked());
        wraith.take_damage(150.0, Vec3::NEG_Z, true);
        assert_eq!(wraith.state, WraithState::Defeated);
        assert!(!wraith.collider().active);
    }
}
