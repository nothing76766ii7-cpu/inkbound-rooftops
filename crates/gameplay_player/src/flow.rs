use super::PlayerState;

#[derive(Clone, Copy)]
pub enum Trick {
    Dash,
    WallJump,
    Hook,
    SlideLanding,
    Paint,
    Strike,
}

const WINDOW: f32 = 3.0;
const SURGE: f32 = 2.5;

/// Transient, per-attempt state. A repeated move cannot extend the window.
#[derive(Default)]
pub struct Flow {
    moves: u8,
    remaining: f32,
    pub completions: u32,
}

impl Flow {
    pub fn count(&self) -> u32 {
        self.moves.count_ones()
    }

    pub fn fraction(&self) -> f32 {
        self.remaining / if self.count() == 3 { SURGE } else { WINDOW }
    }

    pub fn tick(&mut self, dt: f32) {
        self.remaining = (self.remaining - dt).max(0.0);
        if self.remaining == 0.0 {
            self.moves = 0;
        }
    }

    pub fn record(&mut self, action: Trick, player: &mut PlayerState) -> Option<u32> {
        let bit = 1u8 << action as u8;
        if self.count() == 3 || self.moves & bit != 0 {
            return None;
        }
        self.moves |= bit;
        self.remaining = WINDOW;
        if self.count() == 3 {
            self.remaining = SURGE;
            self.completions += 1;
            player.dash_cooldown = 0.0;
            player.stamina = (player.stamina + 18.0).min(player.max_stamina);
            player.pigment = (player.pigment + 15.0).min(player.max_pigment);
            player.paint_speed_buff_timer = player.paint_speed_buff_timer.max(SURGE);
        }
        Some(self.count())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_does_not_refresh_or_score() {
        let mut flow = Flow::default();
        let mut p = PlayerState::default();
        assert_eq!(flow.record(Trick::Dash, &mut p), Some(1));
        flow.tick(2.0);
        assert_eq!(flow.record(Trick::Dash, &mut p), None);
        flow.tick(1.1);
        assert_eq!(flow.count(), 0);
        assert_eq!(flow.record(Trick::Dash, &mut p), Some(1));
    }

    #[test]
    fn reward_once_preserves_longer_buff_and_caps_resources() {
        let mut flow = Flow::default();
        let mut p = PlayerState::default();
        p.dash_cooldown = 1.0;
        p.stamina = 0.0;
        p.pigment = p.max_pigment - 2.0;
        p.paint_speed_buff_timer = 4.0;
        flow.record(Trick::WallJump, &mut p);
        flow.tick(2.0);
        flow.record(Trick::Hook, &mut p);
        flow.tick(2.0);
        assert_eq!(flow.record(Trick::Strike, &mut p), Some(3));
        assert_eq!(p.dash_cooldown, 0.0);
        assert_eq!(p.stamina, 18.0);
        assert_eq!(p.pigment, p.max_pigment);
        assert_eq!(p.paint_speed_buff_timer, 4.0);
        assert_eq!(flow.record(Trick::Paint, &mut p), None);
        flow.tick(SURGE);
        assert_eq!(flow.completions, 1);
        assert_eq!(flow.record(Trick::SlideLanding, &mut p), Some(1));
    }
}
