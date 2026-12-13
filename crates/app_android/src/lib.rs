//! Inkbound Rooftops — Authoritative Rust application entry for Android (`android_main`)
//! and desktop development testing (PRD v3.0 — Real Architectural Slicing + Cinematic Rig).

mod brush_hook;
use brush_hook::{BrushHook, HookAction};
use ai::{InkWraith, WraithState};
use audio::{AudioEngine, AudioOutput, SfxEvent};
use engine_core::{GraphicsPreset, FixedTimestepClock, GameSettings, FIXED_DT};
use gameplay_combat::{AttackKind, CombatState, SlashConfig};
use gameplay_paint::{PaintActionResult, PaintSystem};
use gameplay_player::{Flow, Trick, MovementConfig, PlayerState};
use glam::Vec2;
use persistence::{SaveManager, SaveSlot};
use platform_input::InputRouter;
use render_wgpu::SketchRenderer;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use ui::{build_ui_vertices, hit_test_menu, HudSnapshot, MenuAction, ScreenState, SettingsTab};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, MouseButton, Touch, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowAttributes, WindowId};
use world_streaming::{HUNTS, atmosphere, level_theme, story_beat, WorldStreamer, CAMPAIGN_LEVELS};

/// Complete runtime game state cleanly decoupled from platform window lifecycle.
pub struct GameApp {
    window: Option<Arc<Window>>,
    renderer: Option<SketchRenderer>,
    last_frame: Instant,
    clock: FixedTimestepClock,
    settings: GameSettings,
    screen: ScreenState,
    input: InputRouter,
    last_pressed_buttons: Vec<platform_input::TouchButton>,
    turn_inertia: Vec2,
    flow: Flow,
    player: PlayerState,
    movement_cfg: MovementConfig,
    combat: CombatState,
    slash_cfg: SlashConfig,
    paint: PaintSystem,
    brush_hook: BrushHook,
    tutorial_page: usize,
    tutorial_return: ScreenState,
    impact_phase: f32,
    world: WorldStreamer,
    enemies: Vec<InkWraith>,
    audio: AudioEngine,
    audio_output: AudioOutput,
    hook_reel_sfx_cd: f32,
    open_world: bool,
    discovered: Vec<String>,
    hunts: [u8; 3],
    dialogue: String,
    dialogue_time: f32,
    save_manager: SaveManager,
    level_number: u32,
    world_seed: u64,
    checkpoint_cut_count: usize,
    checkpoint_flash: f32,
    /// Normalized sunrise->noon->sunset->night cycle (0.0 midnight, 0.5 noon).
    day_phase: f32,
    story_page: usize,
}

impl GameApp {
    pub fn new(save_dir: PathBuf) -> Self {
        let save_manager = SaveManager::new(save_dir);
        let loaded = save_manager.load(0).ok();
        let level_number = loaded.as_ref().map_or(1, |s| s.level_number.clamp(1, CAMPAIGN_LEVELS));
        let world_seed = loaded.as_ref().map_or(0xA11C_E50D_1234_BEEF, |s| s.world_seed);
        let (mut world, anchors, puzzles) = WorldStreamer::build_level(level_number, world_seed);
        let checkpoint_cut_count = loaded.as_ref().map_or(0, |s| s.checkpoint_cut_count);
        let day_phase = loaded.as_ref().map_or(0.37, |s| s.day_phase.clamp(0.0, 1.0));

        let mut enemies = Vec::new();
        for cell in world.cells.values() {
            for sp in &cell.enemy_spawns {
                enemies.push(InkWraith::new(
                    sp.id,
                    sp.cell_id,
                    sp.position,
                    sp.patrol_a,
                    sp.patrol_b,
                ));
            }
        }

        let mut paint = PaintSystem::default();
        paint.platform_anchors = anchors;
        paint.puzzles = puzzles;

        let mut player = PlayerState::default();
        player.position = world.level_start;
        player.prev_position = world.level_start;
        player.checkpoint_position = world.level_start;
        let mut settings = GameSettings::default();

        // Replay only this level's stored cuts, without carrying cuts across worlds.
        if let Some(slot) = loaded {
            player = slot.player_state;
            settings = slot.settings;
            world.replay_cut_history(&slot.world_cuts);
            world.update_streaming(player.position);
        }

        // Earlier builds exposed no preset selector. Start conservatively on mobile.
        if cfg!(target_os = "android") && !settings.graphics_selected {
            settings.apply_preset(GraphicsPreset::Low);
        }
        Self {
            window: None,
            renderer: None,
            last_frame: Instant::now(),
            clock: FixedTimestepClock::default(),
            settings,
            screen: ScreenState::MainMenu,
            input: InputRouter::default(),
            last_pressed_buttons: Vec::new(),
            turn_inertia: Vec2::ZERO,
            player,
            movement_cfg: MovementConfig::default(),
            combat: CombatState::default(),
            slash_cfg: SlashConfig::default(),
            paint,
            brush_hook: BrushHook::default(),
            tutorial_page: 0,
            tutorial_return: ScreenState::MainMenu,
            impact_phase: 0.0,
            world,
            enemies,
            audio: AudioEngine::default(),
            audio_output: AudioOutput::new(),
            flow: Flow::default(),
            hook_reel_sfx_cd: 0.0,
            open_world: false,
            discovered: Vec::new(),
            hunts: [0; 3],
            dialogue: String::new(),
            dialogue_time: 0.0,
            save_manager,
            level_number,
            world_seed,
            checkpoint_cut_count,
            checkpoint_flash: 0.0,
            day_phase,
            story_page: 0,
        }
    }

    fn valley_seed() -> u64 {
        let seed = SystemTime::now().duration_since(UNIX_EPOCH)
            .map_or(1, |t| t.as_nanos() as u64);
        if seed == world_streaming::terrain::LEGACY { 1 } else { seed.max(1) }
    }

    fn enter_map(&mut self, open: bool) {
        if self.open_world != open {
            self.autosave();
            self.open_world = open;
            let saved = self.save_manager.load(open as u8).ok();
            self.level_number = saved.as_ref().map_or(1, |s| s.level_number.clamp(1, CAMPAIGN_LEVELS));
            let migrate = open && saved.as_ref().is_some_and(|s|
                s.world_seed == world_streaming::terrain::LEGACY && s.world_cuts.is_empty());
            self.world_seed = if open && (saved.is_none() || migrate) {
                Self::valley_seed()
            } else { saved.as_ref().map_or(0xA11C_E50D_1234_BEEF, |s| s.world_seed) };
            self.day_phase = saved.as_ref().map_or(0.43, |s| s.day_phase);
            self.player = PlayerState::default();
            self.discovered.clear();
            self.hunts = saved.as_ref().map_or([0; 3], |s| s.hunts);
            self.rebuild_level(false);
            if let Some(slot) = saved {
                self.player = slot.player_state;
                if migrate { self.player.respawn_at_checkpoint(); }
                self.discovered = slot.collectibles;
                self.world.replay_cut_history(&slot.world_cuts);
                self.world.update_streaming(self.player.position);
                self.checkpoint_cut_count = slot.checkpoint_cut_count;
            }
            if open { self.autosave(); }
        }
        self.screen = ScreenState::InGameHud;
    }

    fn autosave(&self) {
        let mut slot = SaveSlot::new(self.open_world as u8, self.world.active_district_name(), self.player.clone());
        if self.open_world {
            slot.hunts = self.hunts;
            slot.collectibles = self.discovered.clone();
        }
        slot.settings = self.settings.clone();
        slot.level_number = self.level_number;
        slot.world_seed = self.world_seed;
        slot.checkpoint_cut_count = self.checkpoint_cut_count;
        slot.day_phase = self.day_phase;
        slot.world_cuts = self.world.cut_history.clone();
        slot.persistent_paint = self
            .paint
            .strokes
            .iter()
            .filter(|s| s.permanent)
            .cloned()
            .collect();
        if let Err(err) = self.save_manager.save_atomic(&slot) {
            log::warn!("Autosave failed: {err}");
        }
    }

    /// Rebuild world, enemies and paint state together; player-only respawns leave
    /// severed collision platforms missing and can soft-lock a run.
    fn rebuild_level(&mut self, keep_checkpoint_cuts: bool) {
        let cp_pos = self.player.checkpoint_position;
        let cp_id = self.player.checkpoint_id.clone();
        let cp_abilities = self.player.abilities.clone();
        let replay = if keep_checkpoint_cuts {
            self.world.cut_history.iter()
                .take(self.checkpoint_cut_count).copied().collect::<Vec<_>>()
        } else { Vec::new() };
        let (mut world, anchors, puzzles) = if self.open_world {
            WorldStreamer::build_valley(self.world_seed)
        } else {
            WorldStreamer::build_level(self.level_number, self.world_seed)
        };
        if !replay.is_empty() { world.replay_cut_history(&replay); }
        self.enemies = world.cells.values().flat_map(|cell| cell.enemy_spawns.iter()).map(|sp|
            InkWraith::new(sp.id, sp.cell_id, sp.position, sp.patrol_a, sp.patrol_b)
        ).collect();
        self.dialogue_time = 0.0;
        if self.open_world {
            self.enemies.retain(|w| !HUNTS.iter().enumerate()
                .any(|(i, h)| w.id == h.id && self.hunts[i] >= 2));
        }
        self.paint = PaintSystem::default();
        self.paint.platform_anchors = anchors;
        self.paint.puzzles = puzzles;
        self.brush_hook = BrushHook::default();
        self.combat = CombatState::default();
        self.input.clear_pointers();
        self.last_pressed_buttons.clear();
        self.turn_inertia = Vec2::ZERO;
        self.hook_reel_sfx_cd = 0.0;
        self.flow = Flow::default();
        self.player = PlayerState::default();
        self.player.abilities = cp_abilities;
        if keep_checkpoint_cuts && world.cells.values().any(|cell|
            cell.checkpoints.iter().any(|c| c.id == cp_id)) {
            self.player.checkpoint_id = cp_id;
            self.player.checkpoint_position = cp_pos;
            self.player.respawn_at_checkpoint();
        } else {
            self.player.position = world.level_start;
            self.player.prev_position = world.level_start;
            self.player.checkpoint_position = world.level_start;
            self.player.checkpoint_id = if self.level_number == 1 {
                "cp_tutorial_start".to_string()
            } else { format!("level_{}_checkpoint_0", self.level_number) };
            self.checkpoint_cut_count = 0;
        }
        world.update_streaming(self.player.position);
        if let Some(renderer) = self.renderer.as_mut() { renderer.clear_scenery(); }
        self.world = world;
        self.checkpoint_flash = 0.5;
    }

    fn restart_checkpoint(&mut self) {
        self.rebuild_level(true);
        self.screen = ScreenState::InGameHud;
        self.autosave();
    }

    fn restart_level(&mut self) {
        // Old saves with cuts keep their layout until the player resets structures.
        if self.open_world && self.world_seed == world_streaming::terrain::LEGACY {
            self.world_seed = Self::valley_seed();
        }
        self.rebuild_level(false);
        self.screen = ScreenState::InGameHud;
        self.autosave();
    }

    fn start_new_run(&mut self) {
        if self.open_world {
            self.autosave();
            self.open_world = false;
            self.discovered.clear();
        }
        self.level_number = 1;
        self.world_seed = SystemTime::now().duration_since(UNIX_EPOCH)
            .map(|v| v.as_nanos() as u64).unwrap_or(0xA11C_E50D_1234_BEEF);
        self.player.abilities = Default::default();
        self.rebuild_level(false);
        self.day_phase = 0.33;
        self.story_page = 0;
        self.screen = ScreenState::StoryBoard;
        self.autosave();
    }

    fn advance_level(&mut self) {
        if self.level_number >= CAMPAIGN_LEVELS {
            self.start_new_run();
            return;
        }
        self.level_number += 1;
        self.rebuild_level(false);
        // Fresh chapter (every four levels) begins with its own illustrated story.
        if level_theme(self.level_number).act == 0 {
            self.story_page = 0;
            self.screen = ScreenState::StoryBoard;
        } else {
            self.screen = ScreenState::InGameHud;
        }
        self.autosave();
    }

    fn record_trick(&mut self, action: Trick) {
        let cue = match self.flow.record(action, &mut self.player) {
            Some(1) => SfxEvent::FlowStart,
            Some(2) => SfxEvent::FlowRise,
            Some(3) => SfxEvent::FlowSurge,
            _ => return,
        };
        self.audio.play_sfx(cue, &self.settings);
    }

    fn guide_nearby(&self) -> Option<usize> {
        if !self.open_world || self.brush_hook.anchor.is_some() { return None; }
        HUNTS.iter().position(|h| {
            let d = h.guide_position() - self.player.position;
            d.length() < 4.0 && (d.length() < 1.3 || d.normalize_or_zero().dot(self.player.forward_xz()) > 0.38)
        })
    }

    fn speak(&mut self, i: usize) {
        let h = &HUNTS[i];
        self.dialogue = match self.hunts[i] {
            0 => {
                self.hunts[i] = 1;
                format!("{} / {}", h.guide, h.request)
            }
            1 => format!("{} / DODGE THE RED CIRCLE", h.guide),
            2 => {
                self.hunts[i] = 3;
                match i {
                    0 => self.player.abilities.double_jump_unlocked = true,
                    1 => self.player.abilities.dash_cooldown_scale = 0.68,
                    _ => self.player.abilities.wall_run_stamina_scale = 1.65,
                }
                format!("{} / {} UNLOCKED", h.guide, h.reward)
            }
            _ => format!("{} / THE SKY IS CLEAR AGAIN", h.guide),
        };
        self.dialogue_time = 3.4;
        self.audio.play_sfx(SfxEvent::GlyphActivated, &self.settings);
        self.autosave();
    }

    fn step_simulation(&mut self) {
        self.impact_phase += FIXED_DT;
        self.checkpoint_flash = (self.checkpoint_flash - FIXED_DT).max(0.0);
        let frame_input = self.input.sample(FIXED_DT);
        self.last_pressed_buttons = frame_input.pressed_buttons.clone();

        // Spring-damped turn inertia for cinematic first-person weapon sway
        self.turn_inertia = (self.turn_inertia + frame_input.look_delta * 1.4).clamp(Vec2::splat(-1.0), Vec2::splat(1.0));
        self.turn_inertia *= (1.0 - 9.0 * FIXED_DT).max(0.0);

        if frame_input.pause_pressed {
            self.screen = match self.screen {
                ScreenState::InGameHud => {
                    self.autosave();
                    self.input.clear_pointers();
                    ScreenState::Pause
                }
                _ => ScreenState::InGameHud,
            };
            self.audio.play_sfx(SfxEvent::UiTick, &self.settings);
            return;
        }

        let paused = self.screen != ScreenState::InGameHud;
        if paused {
            return;
        }
        // Ten real minutes per full in-game day; pauses/story screens freeze time.
        self.day_phase = (self.day_phase + FIXED_DT / 600.0).fract();

        if self.combat.hit_stop_timer > 0.0 {
            self.combat.hit_stop_timer = (self.combat.hit_stop_timer - FIXED_DT).max(0.0);
            return;
        }

        self.flow.tick(FIXED_DT);
        self.dialogue_time = (self.dialogue_time - FIXED_DT).max(0.0);

        // 1. World streaming, dynamic cut-fragment physics, and unified collider set
        self.world.update_streaming(self.player.position);
        self.world.tick_props(FIXED_DT);
        if self.world.landed_fragments_this_tick > 0 {
            self.audio.play_sfx(SfxEvent::DebrisFall, &self.settings);
            self.player.camera_kick = (self.player.camera_kick + 0.09).min(1.0);
        }

        let mut colliders = self.world.collect_colliders();
        colliders.extend(self.paint.active_platform_colliders());
        for enemy in &self.enemies {
            colliders.push(enemy.collider());
        }

        // V4: Interact paints a temporary wall anchor and launches a physics-driven brush hook.
        // Press again to detach. Hook does not replace ordinary paint strokes.
        let guide = self.guide_nearby();
        if let Some(i) = guide.filter(|_| frame_input.interact_pressed) {
            self.speak(i);
        } else if frame_input.interact_pressed {
            let eye = self.player.eye_position(1.0, 0.0, true);
            let look = self.player.look_direction();
            match self.brush_hook.activate(eye, look, &colliders, &mut self.player) {
                HookAction::Fired => {
                    self.record_trick(Trick::Hook);
                    self.audio.play_sfx(SfxEvent::HookFire, &self.settings);
                    self.audio.play_sfx(SfxEvent::HookAttach, &self.settings);
                },
                HookAction::Detached => self.audio.play_sfx(SfxEvent::HookRelease, &self.settings),
                HookAction::Missed => self.audio.play_sfx(SfxEvent::HookMiss, &self.settings),
            }
        }
        self.hook_reel_sfx_cd = (self.hook_reel_sfx_cd - FIXED_DT).max(0.0);
        if self.brush_hook.anchor.is_some() && frame_input.sprint && self.hook_reel_sfx_cd <= 0.0 {
            self.audio.play_sfx(SfxEvent::HookReel, &self.settings);
            self.hook_reel_sfx_cd = 0.25;
        }

        // 2. Player traversal
        let p_events = self
            .player
            .step_on_surface(&frame_input, &colliders, &self.movement_cfg, FIXED_DT, |p| {
                if self.open_world { world_streaming::terrain::height(self.world_seed,p) } else { None }
            });
        // Apply rope constraints AFTER ordinary movement, so collision/movement
        // cannot erase the web's tension and pull every fixed tick.
        if self.brush_hook.tick(&mut self.player, frame_input.move_vec,
            frame_input.sprint, frame_input.jump_pressed, &colliders, FIXED_DT) {
            self.audio.play_sfx(SfxEvent::HookRelease, &self.settings);
        }
        if p_events.rescued_to_checkpoint {
            self.restart_checkpoint();
            return;
        }
        if p_events.jumped {
            self.audio.play_sfx(SfxEvent::Jump, &self.settings);
        }
        if p_events.wall_jumped {
            self.record_trick(Trick::WallJump);
            self.audio.play_sfx(SfxEvent::WallJump, &self.settings);
        }
        if p_events.dashed {
            self.record_trick(Trick::Dash);
            self.audio.play_sfx(SfxEvent::Dash, &self.settings);
        }
        let speed = Vec2::new(self.player.velocity.x, self.player.velocity.z).length();
        if p_events.landed_impact > 0.0 && frame_input.slide_held && speed > 4.2 {
            self.record_trick(Trick::SlideLanding);
        } else if p_events.landed_impact > 0.45 {
            self.audio.play_sfx(SfxEvent::LandingHard, &self.settings);
        }
        if p_events.footstep_triggered {
            self.audio.play_sfx(SfxEvent::FootstepRoof, &self.settings);
        }

        // Trigger checkpoints with a horizontal radius and a tighter height limit,
        // so passing underneath a roof does not activate a checkpoint above it.
        let reached = self.world.cells.values().flat_map(|c| c.checkpoints.iter())
            .find(|cp| {
                let d = self.player.position - cp.position;
                Vec2::new(d.x, d.z).length() < 3.0 && d.y.abs() < 2.4
                    && self.player.checkpoint_id != cp.id
            }).cloned();
        if let Some(cp) = reached {
            if self.open_world && !self.discovered.contains(&cp.id) {
                self.discovered.push(cp.id.clone());
                self.player.health = self.player.max_health;
                self.player.pigment = self.player.max_pigment;
            }
            self.player.checkpoint_id = cp.id;
            self.player.checkpoint_position = cp.position;
            self.checkpoint_cut_count = self.world.cut_history.len();
            self.checkpoint_flash = 2.2;
            self.audio.play_sfx(SfxEvent::GlyphActivated, &self.settings);
            self.autosave();
        }
        // The marked teal beacon signals the end of this level.
        let exit_delta = self.player.position - self.world.level_exit;
        if !self.open_world && Vec2::new(exit_delta.x, exit_delta.z).length() < 2.5 && exit_delta.y.abs() < 3.0 {
            self.screen = ScreenState::MissionSummary { victory: true };
            self.brush_hook.detach();
            self.autosave();
            return;
        }

        // 3. Paint interaction
        let eye = self.player.eye_position(1.0, 0.0, true);
        let look = self.player.look_direction();
        if frame_input.paint_toggle_pressed {
            self.paint.cycle_mode();
            self.audio.play_sfx(SfxEvent::UiTick, &self.settings);
        }
        if frame_input.paint_stroke_pos.is_some() {
            match self
                .paint
                .apply_paint(eye, look, &colliders, &mut self.player.pigment)
            {
                PaintActionResult::StrokePlaced { glyph_activated } => {
                    self.audio.play_sfx(SfxEvent::PaintStroke, &self.settings);
                    if glyph_activated {
                        self.record_trick(Trick::Paint);
                        self.audio.play_sfx(SfxEvent::GlyphActivated, &self.settings);
                        self.player.paint_speed_buff_timer = 5.0;
                    }
                }
                PaintActionResult::PlatformActivated(_) => {
                    self.record_trick(Trick::Paint);
                    self.audio
                        .play_sfx(SfxEvent::PaintPlatformSpawn, &self.settings);
                }
                PaintActionResult::EnemyMarked(enemy_id) => {
                    if let Some(w) = self.enemies.iter_mut().find(|e| e.id == enemy_id) {
                        w.apply_paint_mark(8.0);
                    }
                    self.audio.play_sfx(SfxEvent::PaintStroke, &self.settings);
                }
                _ => {}
            }
        }
        self.paint.tick(FIXED_DT);
        self.player.pigment = (self.player.pigment + 4.5 * FIXED_DT).min(self.player.max_pigment);

        // 4. Deterministic Sword & Real World-Cut Combat Pipeline (PRD v3.0)
        if frame_input.dimensional_slash_released {
            self.combat.request_attack(
                AttackKind::Dimensional,
                frame_input.world_cut_angle,
                paused,
                &self.slash_cfg,
            );
        } else if frame_input.heavy_slash_pressed {
            self.combat.request_attack(
                AttackKind::Heavy,
                frame_input.world_cut_angle,
                paused,
                &self.slash_cfg,
            );
        } else if frame_input.light_slash_pressed {
            self.combat.request_attack(
                AttackKind::LightA,
                frame_input.world_cut_angle,
                paused,
                &self.slash_cfg,
            );
        }

        let marked_ids: Vec<u64> = self
            .enemies
            .iter()
            .filter(|e| e.is_marked())
            .map(|e| e.id)
            .collect();

        let combat_out = self.combat.step(
            FIXED_DT,
            eye,
            look,
            frame_input.slash_charging,
            frame_input.slash_charge_secs,
            frame_input.world_cut_previewing,
            frame_input.world_cut_angle,
            paused,
            self.settings.aim_assist,
            &colliders,
            &marked_ids,
            &self.slash_cfg,
        );

        if let Some(started) = combat_out.swing_started {
            match started {
                AttackKind::Heavy => self.audio.play_sfx(SfxEvent::SwordSwingHeavy, &self.settings),
                AttackKind::Dimensional => {
                    self.audio
                        .play_sfx(SfxEvent::DimensionalSlashRift, &self.settings);
                    self.player.camera_kick = (self.player.camera_kick + 0.55).min(1.0);
                }
                _ => self.audio.play_sfx(SfxEvent::SwordSwingLight, &self.settings),
            }
        }

        // Execute REAL 3D architectural mesh slicing when a CutPlane commits!
        let local_cut = combat_out.swing_started.and_then(|kind| {
            if !self.open_world || kind == AttackKind::Dimensional { return None; }
            let (angle, width) = match kind {
                AttackKind::Heavy => (1.28, 1.65),
                AttackKind::LightB => (-0.32, 1.05),
                AttackKind::LightC => (0.0, 1.15),
                _ => (0.32, 1.05),
            };
            Some(CombatState::build_cut_plane(eye, look, angle, self.slash_cfg.melee_reach - 0.5, width))
        });
        if let Some(plane) = combat_out.committed_world_cut.or(local_cut) {
            let cut_count = self.world.apply_world_cut(plane, true);
            if cut_count > 0 {
                self.audio.play_sfx(SfxEvent::SlashImpact, &self.settings);
                self.audio.play_sfx(SfxEvent::StoneCrack, &self.settings);
                if cut_count >= 2 { self.audio.play_sfx(SfxEvent::DebrisFall, &self.settings); }
                // Brief strike freeze plus impact strength scaling with severed modules.
                self.combat.hit_stop_timer = (0.055 + cut_count.min(8) as f32 * 0.010).min(0.13);
                self.player.camera_kick = (self.player.camera_kick + 0.32 +
                    cut_count.min(7) as f32 * 0.085).min(1.0);
            }
        }

        for hit in combat_out.hits {
            self.audio.play_sfx(SfxEvent::SlashImpact, &self.settings);
            self.player.camera_kick = (self.player.camera_kick + 0.25).min(1.0);
            if let Some(enemy) = self.enemies.iter_mut().find(|e| e.id == hit.collider_id) {
                let live = enemy.state != WraithState::Defeated;
                enemy.take_damage(hit.damage, hit.knockback, hit.triggers_split_vfx);
                if live && enemy.state == WraithState::Defeated && hit.triggers_split_vfx {
                    enemy.split_normal = hit.split_normal.try_normalize().unwrap_or(glam::Vec3::Y);
                    enemy.split_point = if hit.kind == AttackKind::Dimensional {
                        hit.hit_point
                    } else { enemy.collider().bounds.center() };
                }
                if live && enemy.state == WraithState::Defeated && self.open_world {
                    if let Some(i) = HUNTS.iter().position(|h| h.id == hit.collider_id) {
                        self.hunts[i] = 2;
                        self.dialogue = format!("VICTORY / RETURN TO {}", HUNTS[i].guide);
                        self.dialogue_time = 3.4;
                        self.audio.play_sfx(SfxEvent::FlowSurge, &self.settings);
                        self.autosave();
                    }
                }
                if live && hit.damage > 0.0 {
                    self.record_trick(Trick::Strike);
                }
            }
        }

        // 5. Ink Wraith AI updates
        for enemy in &mut self.enemies {
            let dmg = enemy.tick(self.player.position, FIXED_DT);
            if dmg > 0.0 {
                self.player.apply_damage(dmg);
            }
        }

        if self.player.health <= 0.0 {
            self.restart_checkpoint();
            return;
        }
        // 6. Audio tick
        self.audio.tick(FIXED_DT);
    }

    fn climate(&self) -> u32 {
        if !self.open_world { return self.level_number; }
        match self.world.active_cell {
            (_, -7..=-5) => 13,
            (_, 5..=7) => 5,
            (-7..=-5, _) => 3,
            (5..=7, _) => 17,
            _ => 1,
        }
    }

    fn build_hud_snapshot(&self) -> HudSnapshot {
        let defeated = self
            .enemies
            .iter()
            .filter(|e| e.state == WraithState::Defeated)
            .count() as u32;
        let solved = self.paint.puzzles.iter().filter(|p| p.solved).count() as u32;
        let cuts = self.world.telemetry.successful_cuts.min(99);
        let total = (self.enemies.len() + self.paint.puzzles.len()) as u32;

        let theme = level_theme(self.climate());
        // Route targets are strictly ordered from the start to the exit.
        let route_progress = self.world.route_roofs.iter()
            .enumerate()
            .filter(|(_, roof)| self.player.position.z <= roof.z + 3.5)
            .map(|(i, _)| i + 1).max().unwrap_or(1);
        let story = story_beat(self.level_number, self.story_page);
        let hour = (self.day_phase * 24.0) as u32 % 24;
        let minute = ((self.day_phase * 1440.0) as u32) % 60;
        HudSnapshot {
            valley: self.open_world.then(|| {
                let p = self.player.position;
                let forward = self.player.forward_xz();
                let mut mask = 0u32;
                for id in &self.discovered {
                    if let Some(i) = id.strip_prefix("wind_").and_then(|n| n.parse::<u32>().ok()).filter(|i| *i < 25) {
                        mask |= 1 << i;
                    }
                }
                let normalize = |p: glam::Vec3| (Vec2::new(p.x,p.z) - Vec2::splat(24.0)) / 360.0;
                let guide = self.guide_nearby();
                let boss = self.enemies.iter().filter(|w| w.state != WraithState::Defeated &&
                    w.position.distance(p) < 23.0).find_map(|w| w.boss_name().map(|name|
                        (name, w.health / w.max_health, w.state == WraithState::TelegraphAttack)));
                let mut marker = None;
                let mut message = "ALL GUARDIANS AT REST".to_string();
                if let Some((i,h)) = HUNTS.iter().enumerate().filter(|(i,_)| self.hunts[*i] < 3)
                    .min_by_key(|(i,h)| (2u8.saturating_sub(self.hunts[*i]), h.guide_position().distance(p) as u32)) {
                    let hunting = self.hunts[i] == 1;
                    let target = if hunting {
                        glam::Vec3::new(24.0 + h.arena.0 as f32 * 48.0,6.0,24.0 + h.arena.1 as f32 * 48.0)
                    } else { h.guide_position() };
                    marker = Some(normalize(target));
                    let goal = if hunting { h.request } else { h.guide };
                    message = format!("{} / {} M", goal, target.distance(p).round() as u32);
                }
                if self.dialogue_time > 0.0 {
                    message = self.dialogue.clone();
                } else if let Some(i) = guide {
                    message = format!("TALK / {} / {}", HUNTS[i].guide, HUNTS[i].reward);
                }
                ui::ValleyMap {
                    boss, marker, message, talking: guide.is_some(),
                    shrines: self.world.route_roofs.iter().copied().map(normalize).collect(),
                    position: normalize(p),
                    direction: Vec2::new(forward.x, forward.z),
                    discovered: mask,
                }
            }),
            region_name: if self.open_world {
                self.world.active_district_name().to_string()
            } else { theme.region.to_string() },
            stage_name: theme.title.to_string(),
            route_progress,
            route_total: self.world.route_roofs.len(),
            season_name: theme.season.name().to_string(),
            weather_name: theme.weather.name().to_string(),
            clock_text: format!("{hour:02}:{minute:02}"),
            story_heading: story.heading.to_string(),
            story_line1: story.line1.to_string(),
            story_line2: story.line2.to_string(),
            story_page: self.story_page,
            story_chapter: theme.chapter,
            health: self.player.health,
            max_health: self.player.max_health,
            stamina: self.player.stamina,
            max_stamina: self.player.max_stamina,
            pigment: self.player.pigment,
            max_pigment: self.player.max_pigment,
            slash_charge_ratio: self.combat.charge_ratio,
            dimensional_cooldown_ratio: (self.combat.dimensional_cooldown
                / self.slash_cfg.dimensional_cooldown.max(0.01))
            .clamp(0.0, 1.0),
            objective_done: if self.open_world { self.discovered.len() as u32 } else { defeated + solved + cuts },
            objective_total: if self.open_world { self.world.route_roofs.len() as u32 } else { total.max(defeated + solved + cuts) },
            paint_mode_active: self.input.paint_mode_active,
            active_paint_mode: self.paint.active_mode,
            joystick: self.input.joystick_visual(&self.settings),
            pressed_buttons: self.last_pressed_buttons.clone(),
            flow_count: self.flow.count(),
            flow_fraction: self.flow.fraction(),
            surges: self.flow.completions,
            hook_active: self.brush_hook.anchor.is_some(),
            hook_target_valid: self.brush_hook.can_target(self.player.eye_position(1.0, 0.0, true), self.player.look_direction(), &self.world.collect_colliders()),
            hook_cooldown_ratio: (self.brush_hook.cooldown / 0.35).clamp(0.0, 1.0),
            tutorial_page: self.tutorial_page,
            level_number: self.level_number,
            checkpoint_flash: self.checkpoint_flash,
            level_complete: matches!(self.screen, ScreenState::MissionSummary { .. }),
        }
    }
}

impl ApplicationHandler for GameApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let attrs = WindowAttributes::default().with_title("Inkbound Rooftops");
            match event_loop.create_window(attrs) {
                Ok(win) => {
                    let win = Arc::new(win);
                    match pollster::block_on(SketchRenderer::new(win.clone())) {
                        Ok(renderer) => {
                            self.renderer = Some(renderer);
                            self.window = Some(win);
                            self.last_frame = Instant::now();
                        }
                        Err(e) => log::error!("Renderer init error: {e}"),
                    }
                }
                Err(e) => log::error!("Window creation failed: {e}"),
            }
        }
    }

    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        self.autosave();
        self.input.clear_pointers();
        self.renderer = None;
        self.window = None;
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                self.autosave();
                event_loop.exit();
            }
            WindowEvent::Resized(new_size) => {
                if let Some(r) = &mut self.renderer {
                    r.resize(new_size.width, new_size.height);
                }
            }
            WindowEvent::Touch(Touch {
                id,
                phase,
                location,
                ..
            }) => {
                if let Some(r) = &self.renderer {
                    let norm = Vec2::new(
                        (location.x as f32 / r.size.0.max(1) as f32).clamp(0.0, 1.0),
                        (location.y as f32 / r.size.1.max(1) as f32).clamp(0.0, 1.0),
                    );
                    let aspect = r.aspect();
                    match phase {
                        TouchPhase::Started => {
                            if self.screen != ScreenState::InGameHud {
                                if let Some(action) = hit_test_menu(self.screen, norm.x, norm.y) {
                                    match action {
                                        MenuAction::ResumeOrPlay => self.screen = ScreenState::InGameHud,
                                        MenuAction::Explore => self.enter_map(true),
                                        MenuAction::Campaign => self.enter_map(false),
                                        MenuAction::RestartCheckpoint => self.restart_checkpoint(),
                                        MenuAction::RestartLevel => self.restart_level(),
                                        MenuAction::NewRun => self.start_new_run(),
                                        MenuAction::NextLevel => self.advance_level(),
                                        MenuAction::NextStoryPanel => {
                                            if self.story_page >= 2 { self.screen = ScreenState::InGameHud; }
                                            else { self.story_page += 1; }
                                        }
                                        MenuAction::SkipStory => { self.screen = ScreenState::InGameHud; },
                                        MenuAction::CycleGraphics => {
                                            let preset = match self.settings.graphics_preset {
                                                GraphicsPreset::Low => GraphicsPreset::Balanced,
                                                GraphicsPreset::Balanced => GraphicsPreset::High,
                                                GraphicsPreset::High => GraphicsPreset::Low,
                                            };
                                            self.settings.apply_preset(preset);
                                            self.settings.graphics_selected = true;
                                            self.autosave();
                                            // Startup reads slot zero, including after a valley session.
                                            if self.open_world {
                                                if let Ok(mut campaign) = self.save_manager.load(0) {
                                                    campaign.settings = self.settings.clone();
                                                    if let Err(e) = self.save_manager.save_atomic(&campaign) {
                                                        log::warn!("Saving graphics choice failed: {e}");
                                                    }
                                                }
                                            }
                                        }
                                        MenuAction::ToggleReducedMotion => {
                                            self.settings.reduced_motion = !self.settings.reduced_motion;
                                            self.autosave();
                                        }
                                        MenuAction::ToggleSound => {
                                            self.settings.sfx_volume = if self.settings.sfx_volume < 0.01 { 0.9 } else { 0.0 };
                                            self.autosave();
                                        }
                                        MenuAction::OpenTutorial => {
                                            self.tutorial_return = self.screen;
                                            self.tutorial_page = 0;
                                            self.screen = ScreenState::Tutorial;
                                        }
                                        MenuAction::OpenSettings => {
                                            self.tutorial_return = self.screen;
                                            self.screen = ScreenState::Settings(SettingsTab::Accessibility);
                                        }
                                        MenuAction::NextTutorial => { self.tutorial_page = (self.tutorial_page + 1).min(5); }
                                        MenuAction::PreviousTutorial => { self.tutorial_page = self.tutorial_page.saturating_sub(1); }
                                        MenuAction::BackToPause => {
                                            self.screen = self.tutorial_return;
                                        }
                                        MenuAction::MainMenu => {
                                            self.autosave();
                                            self.screen = ScreenState::MainMenu;
                                        }
                                    }
                                    self.audio.play_sfx(SfxEvent::UiTick, &self.settings);
                                }
                            } else {
                                self.input.on_touch_down(id, norm, aspect, &self.settings);
                            }
                        }
                        TouchPhase::Moved => {
                            self.input.on_touch_move(id, norm, aspect, &self.settings);
                        }
                        TouchPhase::Cancelled => self.input.cancel_touch(id),
                        TouchPhase::Ended => {
                            self.input.on_touch_up(id, norm);
                        }
                    }
                }
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state,
                        ..
                    },
                ..
            } => {
                let pressed = state == ElementState::Pressed;
                match code {
                    KeyCode::KeyW => self.input.key_move.y = if pressed { 1.0 } else { 0.0 },
                    KeyCode::KeyS => self.input.key_move.y = if pressed { -1.0 } else { 0.0 },
                    KeyCode::KeyD => self.input.key_move.x = if pressed { 1.0 } else { 0.0 },
                    KeyCode::KeyA => self.input.key_move.x = if pressed { -1.0 } else { 0.0 },
                    KeyCode::ShiftLeft => self.input.key_sprint = pressed,
                    KeyCode::ControlLeft => self.input.key_slide = pressed,
                    KeyCode::Space => self.input.trigger_jump(pressed),
                    KeyCode::KeyQ if pressed => self.input.trigger_dash(),
                    KeyCode::KeyE if pressed => self.input.trigger_paint_toggle(),
                    KeyCode::KeyR if pressed => self.input.trigger_heavy_slash(),
                    KeyCode::KeyF if pressed => self.input.trigger_dimensional_slash(),
                    KeyCode::KeyG if pressed => self.input.trigger_interact(),
                    KeyCode::Enter if pressed && self.screen == ScreenState::MainMenu => self.enter_map(true),
                    // Desktop story testing: Enter moves to the next storyboard
                    // illustration; Escape skips to gameplay. Android uses touch.
                    KeyCode::Enter if pressed && self.screen == ScreenState::StoryBoard => {
                        if self.story_page >= 2 { self.screen = ScreenState::InGameHud; }
                        else { self.story_page += 1; }
                    }
                    KeyCode::Escape if pressed && self.screen == ScreenState::StoryBoard => {
                        self.screen = ScreenState::InGameHud;
                    }
                    KeyCode::Escape if pressed => self.input.trigger_pause(),
                    _ => {}
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } => match button {
                MouseButton::Left => self.input.trigger_light_slash(),
                MouseButton::Right => self.input.trigger_dimensional_slash(),
                _ => {}
            },
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - self.last_frame).as_secs_f32();
                self.last_frame = now;

                let (steps, alpha) = self.clock.advance(dt);
                for _ in 0..steps {
                    self.step_simulation();
                }

                // V10: Flush queued SFX to actual Android AAudio PCM stream.
                let (events, _haptics) = self.audio.drain_events();
                self.audio_output.enqueue(&events, self.audio.effective_sfx_gain(&self.settings));
                let aspect = self.renderer.as_ref().map_or(16.0 / 9.0, |r| r.aspect());
                let hud = self.build_hud_snapshot();
                let ui_verts = build_ui_vertices(self.screen, &hud, &self.settings, aspect);
                let mut view_mat = self.player.view_matrix(
                    alpha,
                    self.settings.head_bob,
                    self.settings.reduced_motion,
                );
                // Camera impact response: oscillatory decaying screen-space offset.
                // Respect reduced-motion accessibility setting.
                if !self.settings.reduced_motion && self.player.camera_kick > 0.015 {
                    let t = self.impact_phase;
                    let a = self.player.camera_kick * 0.048;
                    // Asymmetric multi-band recoil feels heavier than an even sine shake.
                    let kick_x = (t * 73.0).sin() * 0.72 + (t * 127.0).sin() * 0.28;
                    let kick_y = (t * 97.0).cos() * 0.65 + (t * 143.0).sin() * 0.35;
                    view_mat = glam::Mat4::from_translation(glam::Vec3::new(
                        kick_x * a * 1.6, kick_y * a * 1.25, -a * 0.9,
                    )) * glam::Mat4::from_rotation_z(
                        ((t * 61.0).sin() + (t * 113.0).cos() * 0.35) * a * 0.55
                    ) * view_mat;
                }
                let cam_pos = self.player.eye_position(
                    alpha,
                    self.settings.head_bob,
                    self.settings.reduced_motion,
                );
                let look_dir = self.player.look_direction();
                let fov = self
                    .player
                    .dynamic_fov_degrees(self.settings.fov_degrees, self.settings.reduced_motion);

                let lighting = atmosphere(self.climate(), self.day_phase);
                if let Some(r) = &mut self.renderer {
                    match r.render_frame(
                        view_mat,
                        cam_pos,
                        look_dir,
                        fov,
                        self.player.speed_factor,
                        self.player.bob_phase,
                        self.turn_inertia,
                        self.player.locomotion,
                        &self.world,
                        &lighting,
                        &self.enemies,
                        &self.paint,
                        &self.combat,
                        self.brush_hook.anchor,
                        self.brush_hook.tension,
                        &ui_verts,
                        &self.settings,
                    ) {
                        Ok(()) => {}
                        Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                            let (w, h) = r.size;
                            r.resize(w, h);
                        }
                        Err(wgpu::SurfaceError::OutOfMemory) => event_loop.exit(),
                        Err(e) => log::warn!("Render frame warning: {e}"),
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(win) = &self.window else {
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        };
        let fps = self.settings.fps_cap.clamp(15, 60);
        let deadline = self.last_frame + std::time::Duration::from_secs_f64(1.0 / fps as f64);
        if Instant::now() >= deadline {
            win.request_redraw();
            event_loop.set_control_flow(ControlFlow::Wait);
        } else {
            event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
        }
    }
}

pub fn run_event_loop(event_loop: EventLoop<()>, save_dir: PathBuf) {
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = GameApp::new(save_dir);
    let _ = event_loop.run_app(&mut app);
}

#[cfg(target_os = "android")]
#[no_mangle]
pub fn android_main(app: android_activity::AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("InkboundRooftops"),
    );

    let save_dir = app
        .internal_data_path()
        .unwrap_or_else(|| PathBuf::from("/data/local/tmp/inkbound_rooftops"));

    use winit::platform::android::EventLoopBuilderExtAndroid;
    let event_loop = EventLoop::builder()
        .with_android_app(app)
        .build()
        .expect("Failed to initialize Android event loop");
    run_event_loop(event_loop, save_dir);
}

#[cfg(test)]
mod level_progression_tests {
    use super::*;
    use engine_core::mesh_slicer::CutPlane;
    use glam::Vec3;

    #[test]
    fn accepted_and_claimed_hunts_survive_reload() {
        let dir = std::env::temp_dir().join("inkbound_hunt_save");
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = GameApp::new(dir.clone());
        app.enter_map(true);
        assert_eq!(app.guide_nearby(), Some(0));
        app.speak(0);
        assert_eq!(app.hunts[0],1);
        app.hunts[0] = 2;
        app.speak(0);
        app.speak(1);
        app.enter_map(false);
        app.enter_map(true);
        assert_eq!(app.hunts,[3,1,0]);
        assert!(app.player.abilities.double_jump_unlocked);
        assert!(!app.enemies.iter().any(|w| w.id == HUNTS[0].id));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn legacy_cuts_survive_until_reset_and_new_seed_persists() {
        let dir = std::env::temp_dir().join("inkbound_valley_migration");
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = GameApp::new(dir.clone());
        app.enter_map(true);
        app.world_seed = world_streaming::terrain::LEGACY;
        app.rebuild_level(false);
        app.discovered = vec!["wind_4".into()];
        app.hunts = [1,2,3];
        let point = app.world.cells.values().flat_map(|c| c.modules.iter())
            .find(|m| m.remaining_cuts > 0 && m.material == world_streaming::MaterialKind::WarmPlasterWall)
            .unwrap().bounds.center();
        app.world.update_streaming(point);
        let cut = CutPlane::new(point, Vec3::Y, Vec3::NEG_Z, 8., 12.);
        assert!(app.world.apply_world_cut(cut, true) > 0);
        app.enter_map(false);
        app.enter_map(true);
        assert_eq!(app.world_seed, world_streaming::terrain::LEGACY);
        assert_eq!(app.world.cut_history.len(), 1);
        app.restart_level();
        let seed = app.world_seed;
        assert_ne!(seed, world_streaming::terrain::LEGACY);
        app.enter_map(false);
        app.enter_map(true);
        assert_eq!(app.world_seed, seed);
        assert_eq!(app.hunts, [1,2,3]);
        assert_eq!(app.discovered, ["wind_4"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn valley_discovery_survives_switching_and_does_not_end_the_level() {
        let path = std::env::temp_dir().join("inkbound_valley_switch");
        let _ = std::fs::remove_dir_all(&path);
        let mut app = GameApp::new(path.clone());
        let campaign_position = app.player.position;
        app.enter_map(true);
        app.step_simulation();
        assert_eq!(app.screen, ScreenState::InGameHud);
        assert_eq!(app.discovered, ["wind_4"]);
        app.player.position = app.world.route_roofs[0];
        app.step_simulation();
        assert_eq!(app.discovered.len(), 2);
        app.enter_map(false);
        assert_eq!(app.player.position, campaign_position);
        app.enter_map(true);
        assert_eq!(app.world.active_cell, (-3,-3));
        assert_eq!(app.build_hud_snapshot().valley.unwrap().discovered, 17);
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn restarting_checkpoint_rebuilds_world_and_preserves_checkpoint_location() {
        let path = std::env::temp_dir().join("inkbound_v11_checkpoint_unit");
        let _ = std::fs::remove_dir_all(&path);
        let mut app = GameApp::new(path.clone());
        app.level_number = 3;
        app.rebuild_level(false);
        let cp = app.world.cells.values().flat_map(|cell| cell.checkpoints.iter())
            .find(|cp| cp.id.ends_with("checkpoint_4"))
            .expect("generated level must contain checkpoint 4").clone();
        app.player.checkpoint_id = cp.id;
        app.player.checkpoint_position = cp.position;
        app.checkpoint_cut_count = 0;
        // Simulate a cut made AFTER saving; checkpoint restart must discard it.
        app.world.cut_history.push(CutPlane::new(
            Vec3::new(0.0, 12.0, -20.0), Vec3::Y, Vec3::NEG_Z, 8.0, 4.0));
        app.player.position = Vec3::new(0.0, -100.0, 0.0);
        app.restart_checkpoint();
        assert!(app.player.position.distance(cp.position) < 0.01);
        assert!(app.world.cut_history.is_empty());
        assert_eq!(app.level_number, 3);
        app.restart_level();
        assert!(app.player.position.distance(app.world.level_start) < 0.01);
        let _ = std::fs::remove_dir_all(&path);
    }

    #[test]
    fn chapter_changes_show_storyboard_and_final_level_is_supported() {
        let path = std::env::temp_dir().join("inkbound_v12_story_progress_unit");
        let _ = std::fs::remove_dir_all(&path);
        let mut app = GameApp::new(path.clone());
        app.level_number = 4;
        app.advance_level();
        assert_eq!(app.level_number, 5);
        assert_eq!(app.screen, ScreenState::StoryBoard);
        app.level_number = 23;
        app.advance_level();
        assert_eq!(app.level_number, CAMPAIGN_LEVELS);
        let _ = std::fs::remove_dir_all(&path);
    }

    #[test]
    fn finishing_a_level_enters_next_generated_world() {
        let path = std::env::temp_dir().join("inkbound_v11_level_next_unit");
        let _ = std::fs::remove_dir_all(&path);
        let mut app = GameApp::new(path.clone());
        app.advance_level();
        assert_eq!(app.level_number, 2);
        assert!(app.world.level_exit.z < -75.0);
        assert_eq!(app.screen, ScreenState::InGameHud);
        let _ = std::fs::remove_dir_all(&path);
    }
}
