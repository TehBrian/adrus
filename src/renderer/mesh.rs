use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub normal: [f32; 3],
    pub color: [f32; 4],
}

impl Vertex {
    pub const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![
            0 => Float32x3,  // position
            1 => Float32x2,  // uv
            2 => Float32x3,  // normal
            3 => Float32x4,  // color
        ],
    };
}

pub struct MeshBuffer {
    pub vertex_buf: wgpu::Buffer,
    pub index_buf: wgpu::Buffer,
    pub index_count: u32,
}

impl MeshBuffer {
    pub fn new(device: &wgpu::Device, vertices: &[Vertex], indices: &[u32]) -> Self {
        let vertex_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vertex_buf"),
            contents: bytemuck::cast_slice(vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("index_buf"),
            contents: bytemuck::cast_slice(indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        Self { vertex_buf, index_buf, index_count: indices.len() as u32 }
    }

    pub fn draw_indexed<'a>(&'a self, rpass: &mut wgpu::RenderPass<'a>) {
        rpass.set_vertex_buffer(0, self.vertex_buf.slice(..));
        rpass.set_index_buffer(self.index_buf.slice(..), wgpu::IndexFormat::Uint32);
        rpass.draw_indexed(0..self.index_count, 0, 0..1);
    }
}

/// Builds a colored quad (4 verts, 6 indices) at the given corners.
pub fn quad_colored(
    corners: [glam::Vec3; 4],
    normal: glam::Vec3,
    color: [f32; 4],
) -> (Vec<Vertex>, Vec<u32>) {
    let verts: Vec<Vertex> = corners
        .iter()
        .map(|p| Vertex {
            position: p.to_array(),
            uv: [0.0, 0.0],
            normal: normal.to_array(),
            color,
        })
        .collect();
    let idx = vec![0, 1, 2, 0, 2, 3];
    (verts, idx)
}
