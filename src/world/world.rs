use std::collections::{HashMap, HashSet};

use glam::{IVec3, Vec3};
use noise::{Fbm, NoiseFn, Perlin};
use wgpu::{Device, Queue};

use super::{
    block::{BlockType, Face},
    chunk::{Chunk, ChunkPos, CHUNK_SIZE},
};
use crate::renderer::mesh::MeshBuffer;

pub struct World {
    pub chunks: HashMap<ChunkPos, Chunk>,
    pub meshes: HashMap<ChunkPos, MeshBuffer>,
    dirty: HashSet<ChunkPos>,
}

impl World {
    pub fn new() -> Self {
        let mut w = Self {
            chunks: HashMap::new(),
            meshes: HashMap::new(),
            dirty: HashSet::new(),
        };

        let terrain_noise: Fbm<Perlin> = Fbm::new(42);
        let biome_noise: Fbm<Perlin> = Fbm::new(137);
        let gravel_noise = Perlin::new(271);

        for cx in -4..=4 {
            for cz in -4..=4 {
                for cy in 0..=5 {
                    let pos = ChunkPos(cx, cy, cz);
                    let chunk = generate_chunk(pos, &terrain_noise, &biome_noise, &gravel_noise);
                    w.chunks.insert(pos, chunk);
                    w.dirty.insert(pos);
                }
            }
        }

        place_trees(&mut w, &terrain_noise, &biome_noise);
        w.compute_skylight();

        w
    }

    pub fn get_block(&self, pos: IVec3) -> BlockType {
        let cp = ChunkPos::from_world_block(pos);
        let lp = ChunkPos::local(pos);
        self.chunks
            .get(&cp)
            .map(|c| c.get(lp.x, lp.y, lp.z))
            .unwrap_or(BlockType::Air)
    }

    pub fn set_block(&mut self, pos: IVec3, block: BlockType) {
        let cp = ChunkPos::from_world_block(pos);
        let lp = ChunkPos::local(pos);
        if let Some(chunk) = self.chunks.get_mut(&cp) {
            chunk.set(lp.x, lp.y, lp.z, block);
            self.dirty.insert(cp);
            // Neighbor chunks whose faces border this block also need remeshing.
            if lp.x == 0              { self.dirty.insert(ChunkPos(cp.0 - 1, cp.1, cp.2)); }
            if lp.x == CHUNK_SIZE - 1 { self.dirty.insert(ChunkPos(cp.0 + 1, cp.1, cp.2)); }
            if lp.y == 0              { self.dirty.insert(ChunkPos(cp.0, cp.1 - 1, cp.2)); }
            if lp.y == CHUNK_SIZE - 1 { self.dirty.insert(ChunkPos(cp.0, cp.1 + 1, cp.2)); }
            if lp.z == 0              { self.dirty.insert(ChunkPos(cp.0, cp.1, cp.2 - 1)); }
            if lp.z == CHUNK_SIZE - 1 { self.dirty.insert(ChunkPos(cp.0, cp.1, cp.2 + 1)); }
        }
    }

    pub fn in_bounds(&self, pos: IVec3) -> bool {
        let cp = ChunkPos::from_world_block(pos);
        self.chunks.contains_key(&cp)
    }

    pub fn flush_dirty(&mut self, device: &Device, _queue: &Queue) {
        let dirty: Vec<ChunkPos> = self.dirty.drain().collect();
        for cp in dirty {
            if let Some(chunk) = self.chunks.get(&cp) {
                let origin = cp.world_origin();
                let chunks = &self.chunks;
                let (verts, idxs) = chunk.build_mesh(
                    origin,
                    |lx, ly, lz| {
                        if lx >= 0 && lx < CHUNK_SIZE && ly >= 0 && ly < CHUNK_SIZE && lz >= 0 && lz < CHUNK_SIZE {
                            chunk.get(lx, ly, lz)
                        } else {
                            let wx = cp.0 * CHUNK_SIZE + lx;
                            let wy = cp.1 * CHUNK_SIZE + ly;
                            let wz = cp.2 * CHUNK_SIZE + lz;
                            let ncp = ChunkPos::from_world_block(IVec3::new(wx, wy, wz));
                            let nlp = ChunkPos::local(IVec3::new(wx, wy, wz));
                            chunks.get(&ncp).map(|c| c.get(nlp.x, nlp.y, nlp.z)).unwrap_or(BlockType::Air)
                        }
                    },
                    |lx, ly, lz| {
                        if lx >= 0 && lx < CHUNK_SIZE && ly >= 0 && ly < CHUNK_SIZE && lz >= 0 && lz < CHUNK_SIZE {
                            chunk.get_sky_light(lx, ly, lz)
                        } else {
                            let wx = cp.0 * CHUNK_SIZE + lx;
                            let wy = cp.1 * CHUNK_SIZE + ly;
                            let wz = cp.2 * CHUNK_SIZE + lz;
                            let ncp = ChunkPos::from_world_block(IVec3::new(wx, wy, wz));
                            let nlp = ChunkPos::local(IVec3::new(wx, wy, wz));
                            chunks.get(&ncp).map(|c| c.get_sky_light(nlp.x, nlp.y, nlp.z)).unwrap_or(15)
                        }
                    },
                );
                if !verts.is_empty() {
                    self.meshes.insert(cp, MeshBuffer::new(device, &verts, &idxs));
                } else {
                    self.meshes.remove(&cp);
                }
            }
        }
    }

    fn sky_light_at(&self, pos: IVec3) -> u8 {
        let cp = ChunkPos::from_world_block(pos);
        let lp = ChunkPos::local(pos);
        self.chunks.get(&cp).map(|c| c.get_sky_light(lp.x, lp.y, lp.z)).unwrap_or(15)
    }

    fn set_sky_light_at(&mut self, pos: IVec3, level: u8) {
        let cp = ChunkPos::from_world_block(pos);
        let lp = ChunkPos::local(pos);
        if let Some(chunk) = self.chunks.get_mut(&cp) {
            chunk.set_sky_light(lp.x, lp.y, lp.z, level);
        }
    }

    pub fn compute_skylight(&mut self) {
        use std::collections::VecDeque;

        let chunk_positions: Vec<ChunkPos> = self.chunks.keys().copied().collect();
        if chunk_positions.is_empty() { return; }

        let min_cy = chunk_positions.iter().map(|p| p.1).min().unwrap();
        let max_cy = chunk_positions.iter().map(|p| p.1).max().unwrap();

        for chunk in self.chunks.values_mut() {
            chunk.sky_light.fill(0);
        }

        let mut queue: VecDeque<IVec3> = VecDeque::new();

        // Collect unique (cx, cz) column pairs.
        let mut xz_set: std::collections::BTreeSet<(i32, i32)> = Default::default();
        for &ChunkPos(cx, _, cz) in &chunk_positions {
            xz_set.insert((cx, cz));
        }

        // Phase 1: column scan — propagate sky light straight down.
        // Each block absorbs light equal to its opacity (0 = transparent, 15 = fully opaque).
        // All blocks that received any sky light seed the BFS.
        for &(cx, cz) in &xz_set {
            for lz in 0..CHUNK_SIZE {
                for lx in 0..CHUNK_SIZE {
                    let wx = cx * CHUNK_SIZE + lx;
                    let wz = cz * CHUNK_SIZE + lz;
                    let mut sky = 15u8;

                    for cy in (min_cy..=max_cy).rev() {
                        let cp = ChunkPos(cx, cy, cz);
                        if let Some(chunk) = self.chunks.get_mut(&cp) {
                            for ly in (0..CHUNK_SIZE).rev() {
                                sky = sky.saturating_sub(chunk.get(lx, ly, lz).light_opacity());
                                chunk.set_sky_light(lx, ly, lz, sky);
                                if sky > 0 {
                                    queue.push_back(IVec3::new(wx, cy * CHUNK_SIZE + ly, wz));
                                }
                            }
                        }
                    }
                }
            }
        }

        // Phase 2: BFS — spread light in all directions at -1 per step.
        // Fully opaque blocks (opacity=15) block propagation; partially transparent ones (e.g. leaves) allow it.
        let dirs = [
            IVec3::X, IVec3::NEG_X,
            IVec3::Z, IVec3::NEG_Z,
            IVec3::Y, IVec3::NEG_Y,
        ];
        while let Some(pos) = queue.pop_front() {
            let level = self.sky_light_at(pos);
            if level == 0 { continue; }
            for &dir in &dirs {
                let nb = pos + dir;
                if !self.chunks.contains_key(&ChunkPos::from_world_block(nb)) { continue; }
                if self.get_block(nb).light_opacity() >= 15 { continue; }
                let new_level = level - 1;
                if new_level == 0 { continue; }
                if self.sky_light_at(nb) >= new_level { continue; }
                self.set_sky_light_at(nb, new_level);
                queue.push_back(nb);
            }
        }
    }

    pub fn chunk_meshes(&self) -> impl Iterator<Item = &MeshBuffer> {
        self.meshes.values()
    }

    /// DDA voxel raycast. Returns (block_pos, face_hit) or None.
    pub fn raycast(&self, ray: crate::player::camera::Ray, max_dist: f32) -> Option<(IVec3, Face)> {
        let origin = ray.origin;
        let dir = ray.direction;

        let mut pos = IVec3::new(
            origin.x.floor() as i32,
            origin.y.floor() as i32,
            origin.z.floor() as i32,
        );

        let step = IVec3::new(
            if dir.x >= 0.0 { 1 } else { -1 },
            if dir.y >= 0.0 { 1 } else { -1 },
            if dir.z >= 0.0 { 1 } else { -1 },
        );

        let delta = Vec3::new(
            if dir.x.abs() < 1e-10 { f32::MAX } else { (1.0 / dir.x).abs() },
            if dir.y.abs() < 1e-10 { f32::MAX } else { (1.0 / dir.y).abs() },
            if dir.z.abs() < 1e-10 { f32::MAX } else { (1.0 / dir.z).abs() },
        );

        let mut t_max = Vec3::new(
            if dir.x >= 0.0 { (pos.x as f32 + 1.0 - origin.x) / dir.x.abs().max(1e-10) }
            else { (origin.x - pos.x as f32) / dir.x.abs().max(1e-10) },
            if dir.y >= 0.0 { (pos.y as f32 + 1.0 - origin.y) / dir.y.abs().max(1e-10) }
            else { (origin.y - pos.y as f32) / dir.y.abs().max(1e-10) },
            if dir.z >= 0.0 { (pos.z as f32 + 1.0 - origin.z) / dir.z.abs().max(1e-10) }
            else { (origin.z - pos.z as f32) / dir.z.abs().max(1e-10) },
        );

        let mut last_face = Face::PosY;
        let mut dist = 0.0f32;

        while dist < max_dist {
            if self.get_block(pos).is_solid() {
                return Some((pos, last_face));
            }

            if t_max.x < t_max.y && t_max.x < t_max.z {
                dist = t_max.x;
                t_max.x += delta.x;
                pos.x += step.x;
                last_face = if step.x > 0 { Face::NegX } else { Face::PosX };
            } else if t_max.y < t_max.z {
                dist = t_max.y;
                t_max.y += delta.y;
                pos.y += step.y;
                last_face = if step.y > 0 { Face::NegY } else { Face::PosY };
            } else {
                dist = t_max.z;
                t_max.z += delta.z;
                pos.z += step.z;
                last_face = if step.z > 0 { Face::NegZ } else { Face::PosZ };
            }
        }

        None
    }
}

fn surface_height(wx: i32, wz: i32, terrain_noise: &Fbm<Perlin>) -> i32 {
    let v = terrain_noise.get([wx as f64 * 0.005, wz as f64 * 0.005]);
    (64.0 + v * 16.0) as i32
}

fn biome_val(wx: i32, wz: i32, biome_noise: &Fbm<Perlin>) -> f64 {
    biome_noise.get([wx as f64 * 0.002, wz as f64 * 0.002])
}

fn hash2(x: i32, z: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(2654435761).wrapping_add(z as u32);
    h ^= h >> 16;
    h = h.wrapping_mul(0x45d9f3b);
    h ^= h >> 16;
    h
}

fn generate_chunk(
    pos: ChunkPos,
    terrain_noise: &Fbm<Perlin>,
    biome_noise: &Fbm<Perlin>,
    gravel_noise: &Perlin,
) -> Chunk {
    let mut chunk = Chunk::new_empty();
    let world_y_base = pos.1 * CHUNK_SIZE;

    for z in 0..CHUNK_SIZE {
        for x in 0..CHUNK_SIZE {
            let wx = pos.0 * CHUNK_SIZE + x;
            let wz = pos.2 * CHUNK_SIZE + z;

            let surface = surface_height(wx, wz, terrain_noise);
            let biome = biome_val(wx, wz, biome_noise);

            let (surface_block, sub_block) = if biome < -0.2 {
                (BlockType::Sand, BlockType::Sand)
            } else if biome > 0.25 {
                (BlockType::Snow, BlockType::Dirt)
            } else {
                (BlockType::Grass, BlockType::Dirt)
            };

            for y in 0..CHUNK_SIZE {
                let wy = world_y_base + y;
                let block = if wy < surface - 3 {
                    let gv = gravel_noise.get([wx as f64 * 0.08, wy as f64 * 0.08, wz as f64 * 0.08]);
                    if gv > 0.65 && wy > 30 { BlockType::Gravel } else { BlockType::Stone }
                } else if wy < surface {
                    sub_block
                } else if wy == surface {
                    surface_block
                } else {
                    BlockType::Air
                };
                chunk.set(x, y, z, block);
            }
        }
    }

    chunk
}

fn place_trees(world: &mut World, terrain_noise: &Fbm<Perlin>, biome_noise: &Fbm<Perlin>) {
    for wx in (-4 * CHUNK_SIZE)..(5 * CHUNK_SIZE) {
        for wz in (-4 * CHUNK_SIZE)..(5 * CHUNK_SIZE) {
            if hash2(wx, wz) % 20 != 0 {
                continue;
            }
            let biome = biome_val(wx, wz, biome_noise);
            if biome < -0.2 || biome > 0.25 {
                continue;
            }
            let surface = surface_height(wx, wz, terrain_noise);
            let trunk_height = 4 + (hash2(wx.wrapping_add(1), wz) % 2) as i32;

            for dy in 1..=trunk_height {
                let p = IVec3::new(wx, surface + dy, wz);
                if world.in_bounds(p) && !world.get_block(p).is_solid() {
                    world.set_block(p, BlockType::Log);
                }
            }

            let leaf_center_y = surface + trunk_height;
            for dx in -2i32..=2 {
                for dy in -2i32..=2 {
                    for dz in -2i32..=2 {
                        if dx * dx + dy * dy + dz * dz <= 6 {
                            let p = IVec3::new(wx + dx, leaf_center_y + dy, wz + dz);
                            if world.in_bounds(p) && !world.get_block(p).is_solid() {
                                world.set_block(p, BlockType::Leaves);
                            }
                        }
                    }
                }
            }
        }
    }
}
