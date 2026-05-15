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
        let atlas_size = 256u32;
        let tile_size = 16u32;

        let mut pixels = vec![255u8; (atlas_size * atlas_size * 4) as usize];

        macro_rules! embed_tile {
            ($idx:expr, $path:expr) => {
                Self::write_tile(
                    &mut pixels,
                    $idx,
                    atlas_size,
                    tile_size,
                    include_bytes!($path),
                );
            };
        }

        embed_tile!(0, "../../assets/textures/blocks/air.png");
        embed_tile!(1, "../../assets/textures/blocks/stone.png");
        embed_tile!(2, "../../assets/textures/blocks/dirt.png");
        embed_tile!(3, "../../assets/textures/blocks/grass_top.png");
        embed_tile!(4, "../../assets/textures/blocks/grass_side.png");
        embed_tile!(5, "../../assets/textures/blocks/portal_a.png");
        embed_tile!(6, "../../assets/textures/blocks/portal_b.png");
        embed_tile!(7, "../../assets/textures/blocks/sand.png");
        embed_tile!(8, "../../assets/textures/blocks/planks.png");
        embed_tile!(9, "../../assets/textures/blocks/cobblestone.png");
        embed_tile!(10, "../../assets/textures/blocks/gravel.png");
        embed_tile!(11, "../../assets/textures/blocks/log_top.png");
        embed_tile!(12, "../../assets/textures/blocks/log_side.png");
        embed_tile!(13, "../../assets/textures/blocks/leaves.png");
        embed_tile!(14, "../../assets/textures/blocks/snow_top.png");
        embed_tile!(15, "../../assets/textures/blocks/snow_side.png");

        let texture = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("atlas"),
                size: wgpu::Extent3d {
                    width: atlas_size,
                    height: atlas_size,
                    depth_or_array_layers: 1,
                },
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

        let bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        Self { texture, view, sampler, bind_group, bind_group_layout }
    }

    fn write_tile(
        pixels: &mut [u8],
        tile_idx: u32,
        atlas_size: u32,
        tile_size: u32,
        png_bytes: &[u8],
    ) {
        let tiles_per_row = atlas_size / tile_size;
        let img = image::load_from_memory(png_bytes).expect("invalid tile png");
        let img = img.to_rgba8();
        let tx = (tile_idx % tiles_per_row) * tile_size;
        let ty = (tile_idx / tiles_per_row) * tile_size;
        for py in 0..tile_size {
            for px in 0..tile_size {
                let src = img.get_pixel(px, py);
                let dst = (((ty + py) * atlas_size + (tx + px)) * 4) as usize;
                pixels[dst] = src[0];
                pixels[dst + 1] = src[1];
                pixels[dst + 2] = src[2];
                pixels[dst + 3] = src[3];
            }
        }
    }

    /// Returns UV coords for a given tile index (row-major, 16 tiles/row in 256px atlas).
    pub fn tile_uv(tile: u32) -> [[f32; 2]; 4] {
        let tiles_per_row = 16u32;
        let tile_px = 1.0 / tiles_per_row as f32;
        let tx = (tile % tiles_per_row) as f32 * tile_px;
        let ty = (tile / tiles_per_row) as f32 * tile_px;
        let pad = 0.001;
        // V is flipped: V=0 is top of texture, but we map it to high-Y vertices.
        // Vertex order [BL, BR, TR, TL] gets UVs [bottom, bottom, top, top] in V.
        [
            [tx + pad, ty + tile_px - pad],
            [tx + tile_px - pad, ty + tile_px - pad],
            [tx + tile_px - pad, ty + pad],
            [tx + pad, ty + pad],
        ]
    }
}
