use glam::{IVec3, Vec3};

use crate::world::World;

pub const GRAVITY: f32 = -20.0;
pub const TERMINAL_VEL: f32 = -50.0;

/// AABB sweep-based collision. `passable` returns true for blocks that should be
/// treated as air (e.g. blocks inside a portal opening).
pub fn move_and_slide(
    world: &World,
    pos: Vec3,
    vel: Vec3,
    half: Vec3,
    dt: f32,
    passable: &dyn Fn(IVec3) -> bool,
) -> (Vec3, Vec3, bool) {
    let mut p = pos;
    let mut v = vel;
    let mut on_ground = false;

    for axis in 0..3usize {
        let delta = match axis {
            0 => Vec3::new(v.x * dt, 0.0, 0.0),
            1 => Vec3::new(0.0, v.y * dt, 0.0),
            _ => Vec3::new(0.0, 0.0, v.z * dt),
        };

        let next = p + delta;

        if aabb_overlaps_world(world, next, half, passable) {
            match axis {
                0 => v.x = 0.0,
                1 => {
                    if v.y < 0.0 {
                        on_ground = true;
                    }
                    v.y = 0.0;
                }
                _ => v.z = 0.0,
            }
        } else {
            p = next;
        }
    }

    (p, v, on_ground)
}

fn aabb_overlaps_world(
    world: &World,
    center: Vec3,
    half: Vec3,
    passable: &dyn Fn(IVec3) -> bool,
) -> bool {
    let min = center - half;
    let max = center + half;

    let ix_min = min.x.floor() as i32;
    let ix_max = max.x.ceil() as i32;
    let iy_min = min.y.floor() as i32;
    let iy_max = max.y.ceil() as i32;
    let iz_min = min.z.floor() as i32;
    let iz_max = max.z.ceil() as i32;

    for iy in iy_min..iy_max {
        for iz in iz_min..iz_max {
            for ix in ix_min..ix_max {
                let b = IVec3::new(ix, iy, iz);
                if world.get_block(b).is_solid() && !passable(b) {
                    return true;
                }
            }
        }
    }
    false
}
