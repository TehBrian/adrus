use wgpu::util::DeviceExt;

#[allow(dead_code)]
pub struct TextureAtlas {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    pub bind_group: wgpu::BindGroup,
    pub bind_group_layout: wgpu::BindGroupLayout,
}

impl TextureAtlas {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        // 256×256 atlas, 16×16 tiles → 16 tiles per row/col
        // We generate a procedural atlas rather than loading a file.
        let atlas_size = 256u32;
        let tile_size = 16u32;
        let tiles_per_row = atlas_size / tile_size;

        let mut pixels = vec![255u8; (atlas_size * atlas_size * 4) as usize];

        // Tile 0: air (unused, white)
        // Tile 1: stone (grey checkerboard)
        // Tile 2: dirt (brown)
        // Tile 3: grass top (green)
        // Tile 4: grass side (brown+green stripe)
        // Tile 5: portal frame A (orange)
        // Tile 6: portal frame B (blue)

        for tile_idx in 0..(tiles_per_row * tiles_per_row) {
            let tx = (tile_idx % tiles_per_row) * tile_size;
            let ty = (tile_idx / tiles_per_row) * tile_size;
            for py in 0..tile_size {
                for px in 0..tile_size {
                    let pi = (((ty + py) * atlas_size + (tx + px)) * 4) as usize;
                    let (r, g, b) = match tile_idx {
                        1 => {
                            let check = (px / 4 + py / 4) % 2 == 0;
                            if check { (120, 120, 120) } else { (160, 160, 160) }
                        }
                        2 => (101, 67, 33),
                        3 => {
                            let check = (px / 4 + py / 4) % 2 == 0;
                            if check { (80, 140, 50) } else { (60, 120, 40) }
                        }
                        4 => {
                            if py < 3 { (80, 140, 50) } else { (101, 67, 33) }
                        }
                        5 => (220, 100, 0),
                        6 => (0, 100, 220),
                        _ => (255, 255, 255),
                    };
                    pixels[pi] = r;
                    pixels[pi + 1] = g;
                    pixels[pi + 2] = b;
                    pixels[pi + 3] = 255;
                }
            }
        }

        let texture = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("atlas"),
                size: wgpu::Extent3d { width: atlas_size, height: atlas_size, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &pixels,
        );

        let view = texture.create_view(&Default::default());

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("atlas_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("atlas_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("atlas_bg"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });

        Self { texture, view, sampler, bind_group, bind_group_layout }
    }

    /// Returns UV coords for a given tile index (row-major, 16 tiles/row in 256px atlas).
    pub fn tile_uv(tile: u32) -> [[f32; 2]; 4] {
        let tiles_per_row = 16u32;
        let tile_px = 1.0 / tiles_per_row as f32;
        let tx = (tile % tiles_per_row) as f32 * tile_px;
        let ty = (tile / tiles_per_row) as f32 * tile_px;
        let pad = 0.001; // avoid bleeding
        // V is flipped: V=0 is top of texture, but we map it to high-Y vertices.
        // So vertex order [BL, BR, TR, TL] gets UVs [bottom, bottom, top, top] in V.
        [
            [tx + pad,          ty + tile_px - pad], // BL → bottom of texture
            [tx + tile_px - pad, ty + tile_px - pad], // BR
            [tx + tile_px - pad, ty + pad],            // TR → top of texture
            [tx + pad,          ty + pad],             // TL
        ]
    }
}
