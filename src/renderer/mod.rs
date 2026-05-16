pub mod context;
pub mod depth;
pub mod mesh;
pub mod pipeline;
pub mod texture;

use glam::Mat4;

use crate::player::camera::FpsCamera;
use crate::portal::{oblique_near_proj, PortalPair};
use crate::world::World;

use context::WgpuContext;
use depth::DepthStencilTexture;
use mesh::{MeshBuffer, Vertex};
use pipeline::Pipelines;
use texture::TextureAtlas;

pub struct Renderer {
    pub depth: DepthStencilTexture,
    pub atlas: TextureAtlas,
    pub pipelines: Pipelines,
    // Main camera uniform buffer + bind group
    pub camera_buf: wgpu::Buffer,
    pub camera_bind_group: wgpu::BindGroup,
    // Separate buffers for each portal virtual camera
    portal_a_buf: wgpu::Buffer,
    portal_a_bind_group: wgpu::BindGroup,
    portal_b_buf: wgpu::Buffer,
    portal_b_bind_group: wgpu::BindGroup,
    // Sky uniform buffer + bind group
    sky_uniform_buf: wgpu::Buffer,
    sky_bind_group: wgpu::BindGroup,
    // Sky uniforms for virtual cameras (sky seen through each portal)
    portal_a_sky_buf: wgpu::Buffer,
    portal_a_sky_bind_group: wgpu::BindGroup,
    portal_b_sky_buf: wgpu::Buffer,
    portal_b_sky_bind_group: wgpu::BindGroup,
    // Accumulated game time (seconds), used for day/night cycle
    pub time: f32,
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CameraUniform {
    pub view_proj: [[f32; 4]; 4],
    pub camera_pos: [f32; 3],
    pub _pad: f32,
    pub sun_dir: [f32; 3],
    pub ambient: f32,
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct SkyUniform {
    inv_view_proj: [[f32; 4]; 4],
    sun_dir: [f32; 4],     // xyz = direction, w = ambient
    cam_pos: [f32; 3],
    time: f32,
    screen_size: [f32; 2],
    _pad: [f32; 2],
}

fn make_camera_buf(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("camera_buf"),
        size: std::mem::size_of::<CameraUniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn make_camera_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    buf: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("camera_bind_group"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buf.as_entire_binding(),
        }],
    })
}

impl Renderer {
    pub fn new(ctx: &WgpuContext) -> Self {
        let depth = DepthStencilTexture::new(&ctx.device, ctx.config.width, ctx.config.height);
        let atlas = TextureAtlas::new(&ctx.device, &ctx.queue);
        let pipelines = Pipelines::new(ctx, &atlas, &depth);

        let camera_buf = make_camera_buf(&ctx.device);
        let portal_a_buf = make_camera_buf(&ctx.device);
        let portal_b_buf = make_camera_buf(&ctx.device);

        let camera_bind_group = make_camera_bind_group(&ctx.device, &pipelines.camera_bgl, &camera_buf);
        let portal_a_bind_group = make_camera_bind_group(&ctx.device, &pipelines.camera_bgl, &portal_a_buf);
        let portal_b_bind_group = make_camera_bind_group(&ctx.device, &pipelines.camera_bgl, &portal_b_buf);

        let sky_uniform_buf = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky_uniform_buf"),
            size: std::mem::size_of::<SkyUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sky_bind_group = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sky_bind_group"),
            layout: &pipelines.sky_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: sky_uniform_buf.as_entire_binding(),
            }],
        });

        let make_sky_buf = |label: &'static str| {
            ctx.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: std::mem::size_of::<SkyUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let make_sky_bg = |buf: &wgpu::Buffer| {
            ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("portal_sky_bind_group"),
                layout: &pipelines.sky_bgl,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buf.as_entire_binding(),
                }],
            })
        };
        let portal_a_sky_buf = make_sky_buf("portal_a_sky_buf");
        let portal_a_sky_bind_group = make_sky_bg(&portal_a_sky_buf);
        let portal_b_sky_buf = make_sky_buf("portal_b_sky_buf");
        let portal_b_sky_bind_group = make_sky_bg(&portal_b_sky_buf);

        Self {
            depth,
            atlas,
            pipelines,
            camera_buf,
            camera_bind_group,
            portal_a_buf,
            portal_a_bind_group,
            portal_b_buf,
            portal_b_bind_group,
            sky_uniform_buf,
            sky_bind_group,
            portal_a_sky_buf,
            portal_a_sky_bind_group,
            portal_b_sky_buf,
            portal_b_sky_bind_group,
            time: 0.0,
        }
    }

    pub fn resize(&mut self, ctx: &WgpuContext) {
        self.depth =
            DepthStencilTexture::new(&ctx.device, ctx.config.width, ctx.config.height);
    }

    pub fn render(
        &mut self,
        ctx: &WgpuContext,
        world: &World,
        camera: &FpsCamera,
        portals: &PortalPair,
        hotbar_slot: usize,
        dt: f32,
    ) {
        self.time += dt;

        let size = ctx.surface_size();
        let aspect = size.0 as f32 / size.1 as f32;

        // Compute sun direction and ambient light from time-of-day.
        const DAY_SECS: f32 = 600.0;
        let angle = self.time * std::f32::consts::TAU / DAY_SECS;
        let sun_dir_v = glam::Vec3::new(angle.cos(), angle.sin(), 0.25).normalize();
        let sun_dir = sun_dir_v.to_array();
        let ambient = (sun_dir_v.y * 0.8 + 0.3).clamp(0.08, 1.0);

        let frame = match ctx.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => return,
            Err(e) => {
                log::error!("surface error: {e}");
                return;
            }
        };

        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut enc = ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("main_encoder"),
        });

        // Upload ALL camera uniforms before the render pass begins.
        let main_cam_uniform = camera_uniform(camera, aspect, sun_dir, ambient);
        ctx.queue.write_buffer(&self.camera_buf, 0, bytemuck::bytes_of(&main_cam_uniform));

        if let (Some(pa), Some(pb)) = (&portals.a, &portals.b) {
            let proj = camera.proj_matrix(aspect);

            let view_a = pa.virtual_camera(camera, pb);
            // The virtual camera's world position is the origin of view_a's inverse.
            // The oblique clip normal must point AWAY from the virtual camera (into the
            // scene to render). If the virtual cam is on the same side as pb.normal, we
            // must negate it; otherwise use it as-is.
            let virt_pos_a = view_a.inverse().transform_point3(glam::Vec3::ZERO);
            let clip_n_a = if (virt_pos_a - pb.center).dot(pb.normal) > 0.0 {
                -pb.normal
            } else {
                pb.normal
            };
            let virt_a = camera_uniform_raw(
                oblique_near_proj(proj, view_a, clip_n_a, pb.center) * view_a,
                camera.position,
                sun_dir,
                ambient,
            );
            ctx.queue.write_buffer(&self.portal_a_buf, 0, bytemuck::bytes_of(&virt_a));

            let view_b = pb.virtual_camera(camera, pa);
            let virt_pos_b = view_b.inverse().transform_point3(glam::Vec3::ZERO);
            let clip_n_b = if (virt_pos_b - pa.center).dot(pa.normal) > 0.0 {
                -pa.normal
            } else {
                pa.normal
            };
            let virt_b = camera_uniform_raw(
                oblique_near_proj(proj, view_b, clip_n_b, pa.center) * view_b,
                camera.position,
                sun_dir,
                ambient,
            );
            ctx.queue.write_buffer(&self.portal_b_buf, 0, bytemuck::bytes_of(&virt_b));

            // Sky uniforms for each portal's virtual camera (non-oblique proj for ray correctness).
            let sky_a = SkyUniform {
                inv_view_proj: (proj * view_a).inverse().to_cols_array_2d(),
                sun_dir: [sun_dir[0], sun_dir[1], sun_dir[2], ambient],
                cam_pos: camera.position.to_array(),
                time: self.time,
                screen_size: [size.0 as f32, size.1 as f32],
                _pad: [0.0; 2],
            };
            ctx.queue.write_buffer(&self.portal_a_sky_buf, 0, bytemuck::bytes_of(&sky_a));

            let sky_b = SkyUniform {
                inv_view_proj: (proj * view_b).inverse().to_cols_array_2d(),
                sun_dir: [sun_dir[0], sun_dir[1], sun_dir[2], ambient],
                cam_pos: camera.position.to_array(),
                time: self.time,
                screen_size: [size.0 as f32, size.1 as f32],
                _pad: [0.0; 2],
            };
            ctx.queue.write_buffer(&self.portal_b_sky_buf, 0, bytemuck::bytes_of(&sky_b));
        }

        // Upload sky uniform.
        let view_proj_mat = Mat4::from_cols_array_2d(&main_cam_uniform.view_proj);
        let inv_view_proj = view_proj_mat.inverse().to_cols_array_2d();
        let sky_uniform = SkyUniform {
            inv_view_proj,
            sun_dir: [sun_dir[0], sun_dir[1], sun_dir[2], ambient],
            cam_pos: camera.position.to_array(),
            time: self.time,
            screen_size: [size.0 as f32, size.1 as f32],
            _pad: [0.0; 2],
        };
        ctx.queue.write_buffer(&self.sky_uniform_buf, 0, bytemuck::bytes_of(&sky_uniform));

        {
            let mut rpass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth.view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0),
                        store: wgpu::StoreOp::Store,
                    }),
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            // --- Sky (full-screen, rendered first so everything draws over it) ---
            rpass.set_pipeline(&self.pipelines.sky);
            rpass.set_bind_group(0, &self.sky_bind_group, &[]);
            rpass.draw(0..3, 0..1);

            // --- Portal stencil passes ---
            if let (Some(pa), Some(pb)) = (&portals.a, &portals.b) {
                // Pass 1a: write stencil=1 for portal A opening
                rpass.set_pipeline(&self.pipelines.portal_mask);
                rpass.set_stencil_reference(1);
                rpass.set_bind_group(0, &self.camera_bind_group, &[]);
                if let Some(mesh) = &pa.mesh {
                    mesh.draw_indexed(&mut rpass);
                }

                // Pass 1b: write stencil=2 for portal B opening
                rpass.set_stencil_reference(2);
                if let Some(mesh) = &pb.mesh {
                    mesh.draw_indexed(&mut rpass);
                }

                // Pass 1c/1d: render sky through each portal using its virtual camera's
                // inv_view_proj so the sky orientation matches what you'd see from the other side.
                rpass.set_pipeline(&self.pipelines.portal_sky);
                rpass.set_stencil_reference(1);
                rpass.set_bind_group(0, &self.portal_a_sky_bind_group, &[]);
                rpass.draw(0..3, 0..1);
                rpass.set_stencil_reference(2);
                rpass.set_bind_group(0, &self.portal_b_sky_bind_group, &[]);
                rpass.draw(0..3, 0..1);

                // Pass 2a: render world through portal A's virtual camera (stencil=1)
                rpass.set_pipeline(&self.pipelines.portal_view);
                rpass.set_stencil_reference(1);
                rpass.set_bind_group(0, &self.portal_a_bind_group, &[]);
                rpass.set_bind_group(1, &self.atlas.bind_group, &[]);
                for mesh in world.chunk_meshes() {
                    mesh.draw_indexed(&mut rpass);
                }

                // Pass 2b: render world through portal B's virtual camera (stencil=2)
                rpass.set_stencil_reference(2);
                rpass.set_bind_group(0, &self.portal_b_bind_group, &[]);
                for mesh in world.chunk_meshes() {
                    mesh.draw_indexed(&mut rpass);
                }

                // Pass 2c: overwrite portal regions' depth with real portal-surface depth.
                rpass.set_pipeline(&self.pipelines.portal_depth);
                rpass.set_stencil_reference(0); // NotEqual(0) → fires in any portal region
                rpass.set_bind_group(0, &self.camera_bind_group, &[]);
                if let Some(mesh) = &pa.mesh {
                    mesh.draw_indexed(&mut rpass);
                }
                if let Some(mesh) = &pb.mesh {
                    mesh.draw_indexed(&mut rpass);
                }
            }

            // --- Main world render ---
            rpass.set_pipeline(&self.pipelines.voxel);
            rpass.set_bind_group(0, &self.camera_bind_group, &[]);
            rpass.set_bind_group(1, &self.atlas.bind_group, &[]);
            for mesh in world.chunk_meshes() {
                mesh.draw_indexed(&mut rpass);
            }

            // --- Portal frames (colored outlines) ---
            if let Some(pa) = &portals.a {
                if let Some(mesh) = &pa.frame_mesh {
                    rpass.set_pipeline(&self.pipelines.portal_frame);
                    rpass.set_bind_group(0, &self.camera_bind_group, &[]);
                    mesh.draw_indexed(&mut rpass);
                }
            }
            if let Some(pb) = &portals.b {
                if let Some(mesh) = &pb.frame_mesh {
                    rpass.set_pipeline(&self.pipelines.portal_frame);
                    rpass.set_bind_group(0, &self.camera_bind_group, &[]);
                    mesh.draw_indexed(&mut rpass);
                }
            }

            // --- Hotbar UI ---
            let hotbar = build_hotbar(&ctx.device, hotbar_slot, aspect);
            let crosshair = build_crosshair(&ctx.device, aspect);
            rpass.set_pipeline(&self.pipelines.ui);
            hotbar.draw_indexed(&mut rpass);
            crosshair.draw_indexed(&mut rpass);
        }

        ctx.queue.submit(std::iter::once(enc.finish()));
        frame.present();
    }
}

fn camera_uniform(camera: &FpsCamera, aspect: f32, sun_dir: [f32; 3], ambient: f32) -> CameraUniform {
    let view = camera.view_matrix();
    let proj = camera.proj_matrix(aspect);
    CameraUniform {
        view_proj: (proj * view).to_cols_array_2d(),
        camera_pos: camera.position.to_array(),
        _pad: 0.0,
        sun_dir,
        ambient,
    }
}

fn camera_uniform_raw(view_proj: Mat4, pos: glam::Vec3, sun_dir: [f32; 3], ambient: f32) -> CameraUniform {
    CameraUniform {
        view_proj: view_proj.to_cols_array_2d(),
        camera_pos: pos.to_array(),
        _pad: 0.0,
        sun_dir,
        ambient,
    }
}

/// Build a hotbar mesh in NDC space. Slot colors: orange/blue/gray.
/// Active slot gets a bright white border; inactive slots get a dark border.
fn build_hotbar(device: &wgpu::Device, active_slot: usize, aspect: f32) -> MeshBuffer {
    const NUM_SLOTS: usize = 3;
    let slot_h = 0.12f32;
    let slot_w = slot_h / aspect; // square in screen-space
    let gap = 0.012f32;
    let total_w = NUM_SLOTS as f32 * slot_w + (NUM_SLOTS - 1) as f32 * gap;
    let start_x = -total_w / 2.0;
    let bottom_y = -0.92f32;

    let slot_colors: [[f32; 4]; NUM_SLOTS] = [
        [1.0, 0.5, 0.0, 1.0], // portal A: orange
        [0.0, 0.5, 1.0, 1.0], // portal B: blue
        [0.6, 0.6, 0.6, 1.0], // stone: gray
    ];

    let mut verts: Vec<Vertex> = Vec::new();
    let mut idxs: Vec<u32> = Vec::new();

    let mut add_quad = |x0: f32, y0: f32, x1: f32, y1: f32, color: [f32; 4]| {
        let base = verts.len() as u32;
        for &[x, y] in &[[x0, y0], [x1, y0], [x1, y1], [x0, y1]] {
            verts.push(Vertex {
                position: [x, y, 0.0],
                uv: [0.0, 0.0],
                normal: [0.0, 0.0, 1.0],
                color,
            });
        }
        idxs.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    };

    for i in 0..NUM_SLOTS {
        let x = start_x + i as f32 * (slot_w + gap);
        let y = bottom_y;
        let pad = slot_w * 0.08;

        let border_color = if i == active_slot {
            [1.0f32, 1.0, 1.0, 0.95]
        } else {
            [0.25f32, 0.25, 0.25, 0.80]
        };

        // Border quad
        add_quad(x - pad, y - pad, x + slot_w + pad, y + slot_h + pad, border_color);
        // Inner colored quad
        add_quad(x, y, x + slot_w, y + slot_h, slot_colors[i]);
    }

    MeshBuffer::new(device, &verts, &idxs)
}

fn build_crosshair(device: &wgpu::Device, aspect: f32) -> MeshBuffer {
    let color = [1.0f32, 1.0, 1.0, 0.85];
    let thick_x = 0.003;           // half-thickness in NDC x
    let thick_y = thick_x * aspect; // keep pixels square
    let len_x = 0.022;
    let len_y = len_x * aspect;

    let mut verts: Vec<Vertex> = Vec::new();
    let mut idxs: Vec<u32> = Vec::new();

    let mut add_quad = |x0: f32, y0: f32, x1: f32, y1: f32| {
        let base = verts.len() as u32;
        for &[x, y] in &[[x0, y0], [x1, y0], [x1, y1], [x0, y1]] {
            verts.push(Vertex {
                position: [x, y, 0.0],
                uv: [0.0, 0.0],
                normal: [0.0, 0.0, 1.0],
                color,
            });
        }
        idxs.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    };

    // Horizontal bar
    add_quad(-len_x, -thick_y, len_x, thick_y);
    // Vertical bar
    add_quad(-thick_x, -len_y, thick_x, len_y);

    MeshBuffer::new(device, &verts, &idxs)
}
