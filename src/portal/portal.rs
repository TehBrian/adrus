use glam::{Mat4, Quat, Vec3};

use crate::renderer::mesh::{quad_colored, MeshBuffer, Vertex};
use crate::world::{block::Face, World};

/// Portal opening: 1 block wide, 2 blocks tall, flush on a surface.
pub const PORTAL_W: f32 = 1.0;
pub const PORTAL_H: f32 = 2.0;

pub struct Portal {
    /// World-space center of the portal opening.
    pub center: Vec3,
    /// Outward normal of the surface the portal is on.
    pub normal: Vec3,
    /// Up vector (world Y projected onto the portal plane).
    pub up: Vec3,
    /// Precomputed right = normal × up.
    pub right: Vec3,

    /// Mesh for the portal opening (used for stencil masking).
    pub mesh: Option<MeshBuffer>,
    /// Mesh for the colored frame border.
    pub frame_mesh: Option<MeshBuffer>,
}

impl Portal {
    pub fn new(
        center: Vec3,
        normal: Vec3,
        color: [f32; 4],
        device: &wgpu::Device,
    ) -> Self {
        let up = if normal.dot(Vec3::Y).abs() > 0.99 {
            // Portal on floor/ceiling → use Z as up
            Vec3::Z
        } else {
            let up_raw = Vec3::Y - normal * normal.dot(Vec3::Y);
            up_raw.normalize()
        };
        // up × normal gives a right-handed frame: right × up = normal, det = +1.
        // normal × up (the previous code) gave det = -1 (a reflection), which
        // flipped the virtual camera and put the entrance on the wrong side.
        let right = up.cross(normal).normalize();

        // Portal opening quad (slightly offset from the wall to avoid z-fighting)
        let offset = normal * 0.001;
        let hw = PORTAL_W / 2.0;
        let hh = PORTAL_H / 2.0;
        let corners = [
            center + offset - right * hw - up * hh,
            center + offset + right * hw - up * hh,
            center + offset + right * hw + up * hh,
            center + offset - right * hw + up * hh,
        ];

        let (v, i) = quad_colored(corners, normal, [0.0, 0.0, 0.0, 0.0]);
        let mesh = MeshBuffer::new(device, &v, &i);

        // Frame: 4 border quads (left, right, bottom, top)
        let frame_thickness = 0.08;
        let mut fv: Vec<Vertex> = Vec::new();
        let mut fi: Vec<u32> = Vec::new();

        let add_bar = |fv: &mut Vec<Vertex>, fi: &mut Vec<u32>, a: Vec3, b: Vec3, c: Vec3, d: Vec3| {
            let base = fv.len() as u32;
            let (qv, qi) = quad_colored([a, b, c, d], normal, color);
            fv.extend(qv);
            fi.extend(qi.iter().map(|idx| idx + base));
        };

        let t = frame_thickness;
        let o = offset;
        // Left bar
        add_bar(&mut fv, &mut fi,
            center + o - right * (hw + t) - up * (hh + t),
            center + o - right * hw       - up * (hh + t),
            center + o - right * hw       + up * (hh + t),
            center + o - right * (hw + t) + up * (hh + t),
        );
        // Right bar
        add_bar(&mut fv, &mut fi,
            center + o + right * hw       - up * (hh + t),
            center + o + right * (hw + t) - up * (hh + t),
            center + o + right * (hw + t) + up * (hh + t),
            center + o + right * hw       + up * (hh + t),
        );
        // Bottom bar
        add_bar(&mut fv, &mut fi,
            center + o - right * (hw + t) - up * (hh + t),
            center + o + right * (hw + t) - up * (hh + t),
            center + o + right * (hw + t) - up * hh,
            center + o - right * (hw + t) - up * hh,
        );
        // Top bar
        add_bar(&mut fv, &mut fi,
            center + o - right * (hw + t) + up * hh,
            center + o + right * (hw + t) + up * hh,
            center + o + right * (hw + t) + up * (hh + t),
            center + o - right * (hw + t) + up * (hh + t),
        );

        let frame_mesh = MeshBuffer::new(device, &fv, &fi);

        Self {
            center,
            normal,
            up,
            right,
            mesh: Some(mesh),
            frame_mesh: Some(frame_mesh),
        }
    }

    /// Transform matrix that maps this portal's space to world space.
    pub fn transform(&self) -> Mat4 {
        Mat4::from_cols(
            self.right.extend(0.0),
            self.up.extend(0.0),
            self.normal.extend(0.0),
            self.center.extend(1.0),
        )
    }

    /// Compute the virtual view matrix for rendering through this portal.
    /// `self` = the portal the player is looking INTO (entry).
    /// `linked` = the exit portal on the other side.
    pub fn virtual_camera(&self, cam: &crate::player::camera::FpsCamera, linked: &Portal) -> Mat4 {
        // Rotate 180° around local Y (the portal's up axis in its own frame).
        // Using Vec3::Y here means the rotation acts in portal-local space, where Y is
        // always the "up" column regardless of world orientation. Using linked.up (world
        // space) would be wrong for floor/ceiling portals where local Y ≠ world Y.
        let rot_180 = Mat4::from_quat(Quat::from_axis_angle(Vec3::Y, std::f32::consts::PI));
        cam.view_matrix() * self.transform() * rot_180 * linked.transform().inverse()
    }

    /// Returns true if `block` is one of the wall/floor/ceiling blocks inside this
    /// portal's opening, the sweep `axis` matches the portal's normal direction, and
    /// the player is on the front (normal) side of the portal plane.
    pub fn is_passable_block(&self, block: glam::IVec3, axis: usize, player_center: Vec3) -> bool {
        let n = self.normal;

        // Player must be on the front (normal) side of the portal plane.
        if (player_center - self.center).dot(n) < 0.0 {
            return false;
        }

        if n.y.abs() > 0.5 {
            // Floor/ceiling portal — passable only during a Y-axis sweep.
            if axis != 1 {
                return false;
            }
            let wall_y = (self.center.y - n.y * 0.6).floor() as i32;
            if block.y != wall_y {
                return false;
            }
            let x_min = (self.center.x - PORTAL_W / 2.0).floor() as i32;
            if block.x < x_min || block.x >= x_min + PORTAL_W as i32 {
                return false;
            }
            let z_min = (self.center.z - PORTAL_H / 2.0).floor() as i32;
            return block.z >= z_min && block.z < z_min + PORTAL_H as i32;
        }

        if n.x.abs() > 0.5 {
            // Portal faces ±X; only passable during an X-axis sweep.
            if axis != 0 {
                return false;
            }
            let wall_x = (self.center.x - n.x * 0.6).floor() as i32;
            if block.x != wall_x {
                return false;
            }
            let z_min = (self.center.z - PORTAL_W / 2.0).floor() as i32;
            if block.z < z_min || block.z >= z_min + 1 {
                return false;
            }
        } else {
            // Portal faces ±Z; only passable during a Z-axis sweep.
            if axis != 2 {
                return false;
            }
            let wall_z = (self.center.z - n.z * 0.6).floor() as i32;
            if block.z != wall_z {
                return false;
            }
            let x_min = (self.center.x - PORTAL_W / 2.0).floor() as i32;
            if block.x < x_min || block.x >= x_min + 1 {
                return false;
            }
        }

        // Height check: portal spans PORTAL_H blocks tall plus one extra to clear the
        // player's head when standing at the bottom of the opening (AABB extends ~0.8
        // above the last portal block).
        let y_min = (self.center.y - PORTAL_H / 2.0).floor() as i32;
        block.y >= y_min && block.y < y_min + PORTAL_H as i32 + 1
    }
}

/// Modify `proj` so its near clip plane coincides with the exit portal's surface.
///
/// The virtual camera sits behind the exit portal wall. Without this, the wall
/// geometry between the virtual camera and the portal opening is rendered inside
/// the stencil region, blocking the view. This replaces the projection's near
/// plane with the exit portal plane so that only the exit-space geometry is drawn.
///
/// Uses Lengyel's oblique near clipping for [0, 1] depth (wgpu/Vulkan convention,
/// as produced by `glam::Mat4::perspective_rh`).
pub fn oblique_near_proj(
    proj: Mat4,
    view: Mat4,
    exit_normal: Vec3,
    exit_center: Vec3,
) -> Mat4 {
    use glam::Vec4;

    // World-space portal plane: N·P + d = 0; visible (exit) side where N·P + d ≥ 0.
    let d = -exit_normal.dot(exit_center);
    let clip_world = Vec4::new(exit_normal.x, exit_normal.y, exit_normal.z, d);

    // Transform clip plane to virtual camera view space: c = (V⁻¹)ᵀ · p_world.
    let clip_view = view.inverse().transpose() * clip_world;

    // q is the frustum "corner" used to scale the clip plane into NDC row 2.
    let q = Vec4::new(
        clip_view.x.signum() / proj.x_axis.x,
        clip_view.y.signum() / proj.y_axis.y,
        -1.0_f32,
        (1.0 + proj.z_axis.z) / proj.w_axis.z,
    );

    let dot = clip_view.dot(q);
    if dot.abs() < 1e-6 {
        return proj;
    }

    // New row 2: encodes the clip plane as the near plane.
    // For [0, 1] NDC: r = c / dot(c, q) — no row3 subtraction (that's the GL [-1,1] term).
    let r = clip_view * (1.0 / dot);

    Mat4::from_cols(
        proj.x_axis.with_z(r.x),
        proj.y_axis.with_z(r.y),
        proj.z_axis.with_z(r.z),
        proj.w_axis.with_z(r.w),
    )
}

pub struct PortalPair {
    pub a: Option<Portal>,
    pub b: Option<Portal>,
    pending_a: Option<(glam::IVec3, Face)>,
    pending_b: Option<(glam::IVec3, Face)>,
}

impl Default for PortalPair {
    fn default() -> Self {
        Self { a: None, b: None, pending_a: None, pending_b: None }
    }
}

impl PortalPair {
    pub fn place_a(&mut self, hit_block: glam::IVec3, face: Face, _world: &World) {
        log::info!("Portal A requested at {:?} face {:?}", hit_block, face);
        self.pending_a = Some((hit_block, face));
    }

    pub fn place_b(&mut self, hit_block: glam::IVec3, face: Face, _world: &World) {
        log::info!("Portal B requested at {:?} face {:?}", hit_block, face);
        self.pending_b = Some((hit_block, face));
    }

    pub fn flush(&mut self, device: &wgpu::Device) {
        if let Some((block_pos, face)) = self.pending_a.take() {
            let center = block_pos_to_portal_center(block_pos, face);
            self.a = Some(Portal::new(center, face.normal(), [1.0, 0.5, 0.0, 1.0], device));
        }
        if let Some((block_pos, face)) = self.pending_b.take() {
            let center = block_pos_to_portal_center(block_pos, face);
            self.b = Some(Portal::new(center, face.normal(), [0.0, 0.5, 1.0, 1.0], device));
        }
    }

    /// Returns true if `block` is inside any placed portal's wall opening for the given sweep axis
    /// and the player center is on the front side of that portal.
    pub fn is_passable_block(&self, block: glam::IVec3, axis: usize, player_center: Vec3) -> bool {
        self.a.as_ref().map_or(false, |p| p.is_passable_block(block, axis, player_center))
            || self.b.as_ref().map_or(false, |p| p.is_passable_block(block, axis, player_center))
    }

    /// Check if the player crossed a portal plane this tick and teleport if so.
    /// `prev_feet` is the feet position before movement, `new_feet` is after.
    /// `half` is the player AABB half-extents (needed to ensure exit clearance).
    /// Returns Some((new_feet_pos, new_velocity, new_yaw, new_pitch)) if teleported.
    pub fn check_teleport(
        &self,
        prev_feet: Vec3,
        new_feet: Vec3,
        velocity: Vec3,
        yaw: f32,
        pitch: f32,
        half: Vec3,
    ) -> Option<(Vec3, Vec3, f32, f32)> {
        if let (Some(pa), Some(pb)) = (&self.a, &self.b) {
            if crossed_plane(prev_feet, new_feet, pa.center, pa.normal)
                && within_portal_bounds(new_feet, pa)
            {
                return Some(teleport(prev_feet, new_feet, velocity, yaw, pitch, pa, pb, half));
            }
            if crossed_plane(prev_feet, new_feet, pb.center, pb.normal)
                && within_portal_bounds(new_feet, pb)
            {
                return Some(teleport(prev_feet, new_feet, velocity, yaw, pitch, pb, pa, half));
            }
        }
        None
    }
}

fn block_pos_to_portal_center(block_pos: glam::IVec3, face: Face) -> Vec3 {
    let block_center = Vec3::new(
        block_pos.x as f32 + 0.5,
        block_pos.y as f32 + 0.5,
        block_pos.z as f32 + 0.5,
    );
    let mut center = block_center + face.normal() * 0.5;
    // For wall faces snap the portal bottom to the block's base so the
    // 2-tall opening sits flush with the floor of the clicked block.
    match face {
        Face::PosX | Face::NegX | Face::PosZ | Face::NegZ => {
            center.y = block_pos.y as f32 + PORTAL_H / 2.0;
        }
        _ => {}
    }
    center
}

fn crossed_plane(prev: Vec3, next: Vec3, plane_center: Vec3, plane_normal: Vec3) -> bool {
    let d_prev = (prev - plane_center).dot(plane_normal);
    let d_next = (next - plane_center).dot(plane_normal);
    // >= 0 instead of > 0 so floor portals work: the player's feet sit exactly on the
    // portal plane (d_prev == 0) when standing on the floor block, and the teleport
    // should still fire when they fall through.
    d_prev >= 0.0 && d_next < 0.0
}

fn within_portal_bounds(pos: Vec3, portal: &Portal) -> bool {
    let offset = pos - portal.center;
    let r = offset.dot(portal.right).abs();
    let u = offset.dot(portal.up).abs();
    r <= PORTAL_W / 2.0 + 0.3 && u <= PORTAL_H / 2.0 + 0.9
}

/// Teleport from `src` portal to `dst` portal.
/// `prev_pos` and `pos` are the feet positions before and after movement this frame.
fn teleport(
    prev_pos: Vec3,
    pos: Vec3,
    vel: Vec3,
    yaw: f32,
    pitch: f32,
    src: &Portal,
    dst: &Portal,
    half: Vec3,
) -> (Vec3, Vec3, f32, f32) {
    // 180° flip around local Y (portal frame up) — same reasoning as virtual_camera.
    let rot_180 = Quat::from_axis_angle(Vec3::Y, std::f32::consts::PI);
    let src_to_dst = dst.transform() * Mat4::from_quat(rot_180) * src.transform().inverse();

    // Find the exact crossing point on the src plane (sub-frame precision). Transforming
    // this point — rather than `pos` (which overshoots by up to one frame) — ensures
    // the exit position is precisely the corresponding point on the dst plane with the
    // remaining travel re-applied in the exit frame. This eliminates the micro-lurch that
    // would occur if only `pos` were teleported and then snapped to meet the clearance.
    let d_prev = (prev_pos - src.center).dot(src.normal); // > 0 (front side)
    let d_next = (pos - src.center).dot(src.normal);       // < 0 (crossed)
    let t = d_prev / (d_prev - d_next);                    // fraction of frame at which crossing occurred
    let on_plane = prev_pos + (pos - prev_pos) * t;        // exact point on src plane
    let remaining = pos - on_plane;                         // movement after crossing

    let mut new_pos = src_to_dst.transform_point3(on_plane);
    new_pos += src_to_dst.transform_vector3(remaining);
    let new_vel = src_to_dst.transform_vector3(vel);

    // Clamp exit position so the AABB doesn't clip into the exit wall. After the
    // sub-frame interpolation the residual error here is tiny (just floating-point
    // noise around the crossing), so this nudge is imperceptibly small in practice.
    let half_in_normal = half.dot(dst.normal.abs());
    let d_exit = (new_pos - dst.center).dot(dst.normal);
    let min_clearance = half_in_normal + 0.02;
    if d_exit < min_clearance {
        new_pos += dst.normal * (min_clearance - d_exit);
    }

    // Transform the camera's forward vector (not just a yaw delta) to get correct
    // orientation for any portal angle combination, including pitch.
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let old_fwd = Vec3::new(cy * cp, sp, sy * cp);
    let new_fwd = src_to_dst.transform_vector3(old_fwd).normalize();

    // forward = (cos(yaw)*cos(pitch), sin(pitch), sin(yaw)*cos(pitch))
    let new_pitch = new_fwd.y.asin().clamp(-89_f32.to_radians(), 89_f32.to_radians());
    let new_yaw = new_fwd.z.atan2(new_fwd.x);

    (new_pos, new_vel, new_yaw, new_pitch)
}
