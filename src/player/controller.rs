use glam::Vec3;
use winit::keyboard::KeyCode;

use super::{
    camera::FpsCamera,
    physics::{move_and_slide, GRAVITY, TERMINAL_VEL},
};
use crate::{portal::PortalPair, world::World};

const WALK_SPEED: f32 = 5.0;
const CROUCH_SPEED: f32 = 2.5;
const FLY_SPEED: f32 = 10.0;
const JUMP_VEL: f32 = 7.0;
const MOUSE_SENSITIVITY: f32 = 0.002;

const STANDING_HEIGHT: f32 = 1.8;
const CROUCHING_HEIGHT: f32 = 1.4;
const EYE_HEIGHT_STAND: f32 = 1.6;
const EYE_HEIGHT_CROUCH: f32 = 1.2;

pub struct PlayerController {
    // Movement inputs
    pub forward: bool,
    pub back: bool,
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub crouch: bool,

    // State
    pub velocity: Vec3,
    pub feet_pos: Vec3,
    pub flying: bool,
    pub on_ground: bool,

    // Hotbar slot (0=portal A, 1=portal B, 2+=blocks)
    pub hotbar_slot: usize,

    // Accumulated mouse delta for this tick
    mouse_dx: f32,
    mouse_dy: f32,

    // Track previous feet position for portal teleport detection
    pub prev_feet_pos: Vec3,

    // Seconds remaining before another teleport is allowed (prevents instant re-teleport)
    teleport_cooldown: f32,
}

impl PlayerController {
    pub fn new() -> Self {
        let start = Vec3::new(8.0, 66.0, 8.0);
        Self {
            forward: false,
            back: false,
            left: false,
            right: false,
            jump: false,
            crouch: false,
            velocity: Vec3::ZERO,
            feet_pos: start,
            flying: false,
            on_ground: false,
            hotbar_slot: 2,
            mouse_dx: 0.0,
            mouse_dy: 0.0,
            prev_feet_pos: start,
            teleport_cooldown: 0.0,
        }
    }

    pub fn key_event(&mut self, code: KeyCode, pressed: bool) {
        match code {
            KeyCode::KeyW => self.forward = pressed,
            KeyCode::KeyS => self.back = pressed,
            KeyCode::KeyA => self.left = pressed,
            KeyCode::KeyD => self.right = pressed,
            KeyCode::Space => self.jump = pressed,
            KeyCode::ShiftLeft => self.crouch = pressed,
            KeyCode::KeyF => {
                if pressed {
                    self.flying = !self.flying;
                    self.velocity.y = 0.0;
                }
            }
            KeyCode::Digit1 => self.hotbar_slot = 0,
            KeyCode::Digit2 => self.hotbar_slot = 1,
            KeyCode::Digit3 => self.hotbar_slot = 2,
            _ => {}
        }
    }

    pub fn mouse_move(&mut self, dx: f32, dy: f32) {
        self.mouse_dx += dx;
        self.mouse_dy += dy;
    }

    pub fn hotbar_slot(&self) -> usize {
        self.hotbar_slot
    }

    pub fn tick(
        &mut self,
        camera: &mut FpsCamera,
        world: &mut World,
        portals: &mut PortalPair,
        dt: f32,
    ) {
        // --- Mouse look ---
        camera.yaw += self.mouse_dx * MOUSE_SENSITIVITY;
        camera.pitch = (camera.pitch - self.mouse_dy * MOUSE_SENSITIVITY)
            .clamp(-89_f32.to_radians(), 89_f32.to_radians());
        self.mouse_dx = 0.0;
        self.mouse_dy = 0.0;

        let height = if self.crouch { CROUCHING_HEIGHT } else { STANDING_HEIGHT };
        let eye_offset = if self.crouch { EYE_HEIGHT_CROUCH } else { EYE_HEIGHT_STAND };
        let half = Vec3::new(0.3, height / 2.0, 0.3);

        // Capture feet position BEFORE movement so we can detect portal crossing.
        let prev_feet = self.feet_pos;
        self.teleport_cooldown -= dt;

        if self.flying {
            self.tick_fly(camera, dt, eye_offset, half.x);
        } else {
            self.tick_walk(camera, world, portals, dt, eye_offset, half);
        }

        // Portal teleportation: detect plane crossing between prev and new feet.
        if self.teleport_cooldown <= 0.0 {
            if let Some((new_feet, new_vel, new_yaw, new_pitch)) =
                portals.check_teleport(prev_feet, self.feet_pos, self.velocity, camera.yaw, camera.pitch, half)
            {
                self.feet_pos = new_feet;
                self.velocity = new_vel;
                camera.yaw = new_yaw;
                camera.pitch = new_pitch;
                self.teleport_cooldown = 0.5;
            }
        }

        self.prev_feet_pos = self.feet_pos;
        camera.position = self.feet_pos + Vec3::Y * eye_offset;
    }

    fn tick_fly(&mut self, camera: &mut FpsCamera, dt: f32, _eye_offset: f32, _half_xz: f32) {
        let speed = FLY_SPEED * if self.crouch { 0.5 } else { 1.0 };
        let fwd = camera.forward();
        let right = camera.right();
        let mut move_dir = Vec3::ZERO;
        if self.forward { move_dir += fwd; }
        if self.back { move_dir -= fwd; }
        if self.right { move_dir += right; }
        if self.left { move_dir -= right; }
        if self.jump { move_dir += Vec3::Y; }
        if self.crouch { move_dir -= Vec3::Y; }

        if move_dir.length_squared() > 0.001 {
            move_dir = move_dir.normalize();
        }

        self.feet_pos += move_dir * speed * dt;
        self.velocity = Vec3::ZERO;
    }

    fn tick_walk(
        &mut self,
        camera: &mut FpsCamera,
        world: &World,
        portals: &PortalPair,
        dt: f32,
        _eye_offset: f32,
        half: Vec3,
    ) {
        let speed = if self.crouch { CROUCH_SPEED } else { WALK_SPEED };

        // Horizontal movement
        let fwd_flat = Vec3::new(camera.forward().x, 0.0, camera.forward().z).normalize_or_zero();
        let right = camera.right();
        let mut move_h = Vec3::ZERO;
        if self.forward { move_h += fwd_flat; }
        if self.back { move_h -= fwd_flat; }
        if self.right { move_h += right; }
        if self.left { move_h -= right; }
        if move_h.length_squared() > 0.001 {
            move_h = move_h.normalize() * speed;
        }

        self.velocity.x = move_h.x;
        self.velocity.z = move_h.z;

        // Gravity
        if !self.on_ground {
            self.velocity.y = (self.velocity.y + GRAVITY * dt).max(TERMINAL_VEL);
        }

        // Jump
        if self.jump && self.on_ground {
            self.velocity.y = JUMP_VEL;
            self.on_ground = false;
        }

        // Physics — blocks inside portal openings are treated as passable.
        let center = self.feet_pos + Vec3::Y * (half.y);
        let passable = |b: glam::IVec3, axis: usize| portals.is_passable_block(b, axis, center);
        let (new_center, new_vel, on_ground) = move_and_slide(world, center, self.velocity, half, dt, &passable);
        self.feet_pos = new_center - Vec3::Y * half.y;
        self.velocity = new_vel;
        self.on_ground = on_ground;
    }
}
