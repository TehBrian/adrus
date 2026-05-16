use glam::{IVec3, Vec3};

use super::block::{BlockType, Face};
use crate::renderer::{mesh::Vertex, texture::TextureAtlas};

pub const CHUNK_SIZE: i32 = 16;
pub const CHUNK_VOLUME: usize = (CHUNK_SIZE * CHUNK_SIZE * CHUNK_SIZE) as usize;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ChunkPos(pub i32, pub i32, pub i32);

impl ChunkPos {
    pub fn world_origin(self) -> Vec3 {
        Vec3::new(
            (self.0 * CHUNK_SIZE) as f32,
            (self.1 * CHUNK_SIZE) as f32,
            (self.2 * CHUNK_SIZE) as f32,
        )
    }

    pub fn from_world_block(pos: IVec3) -> Self {
        ChunkPos(
            pos.x.div_euclid(CHUNK_SIZE),
            pos.y.div_euclid(CHUNK_SIZE),
            pos.z.div_euclid(CHUNK_SIZE),
        )
    }

    pub fn local(pos: IVec3) -> IVec3 {
        IVec3::new(
            pos.x.rem_euclid(CHUNK_SIZE),
            pos.y.rem_euclid(CHUNK_SIZE),
            pos.z.rem_euclid(CHUNK_SIZE),
        )
    }
}

pub struct Chunk {
    pub blocks: Box<[BlockType; CHUNK_VOLUME]>,
    pub sky_light: Box<[u8; CHUNK_VOLUME]>,
}

impl Chunk {
    pub fn new_empty() -> Self {
        Self {
            blocks: Box::new([BlockType::Air; CHUNK_VOLUME]),
            sky_light: Box::new([0u8; CHUNK_VOLUME]),
        }
    }

    pub fn get_sky_light(&self, lx: i32, ly: i32, lz: i32) -> u8 {
        if lx < 0 || ly < 0 || lz < 0
            || lx >= CHUNK_SIZE || ly >= CHUNK_SIZE || lz >= CHUNK_SIZE
        {
            return 15; // outside chunk = open sky
        }
        self.sky_light[index(lx, ly, lz)]
    }

    pub fn set_sky_light(&mut self, lx: i32, ly: i32, lz: i32, level: u8) {
        if lx >= 0 && ly >= 0 && lz >= 0
            && lx < CHUNK_SIZE && ly < CHUNK_SIZE && lz < CHUNK_SIZE
        {
            self.sky_light[index(lx, ly, lz)] = level;
        }
    }

    pub fn get(&self, lx: i32, ly: i32, lz: i32) -> BlockType {
        if lx < 0 || ly < 0 || lz < 0
            || lx >= CHUNK_SIZE || ly >= CHUNK_SIZE || lz >= CHUNK_SIZE
        {
            return BlockType::Air;
        }
        self.blocks[index(lx, ly, lz)]
    }

    pub fn set(&mut self, lx: i32, ly: i32, lz: i32, block: BlockType) {
        if lx >= 0 && ly >= 0 && lz >= 0
            && lx < CHUNK_SIZE && ly < CHUNK_SIZE && lz < CHUNK_SIZE
        {
            self.blocks[index(lx, ly, lz)] = block;
        }
    }

    /// Build mesh with cross-chunk-aware neighbor lookup closures.
    /// Both closures accept local chunk coords that may be out of [0, CHUNK_SIZE).
    pub fn build_mesh<F, G>(&self, origin: Vec3, get_block: F, get_sky_light: G) -> (Vec<Vertex>, Vec<u32>)
    where
        F: Fn(i32, i32, i32) -> BlockType,
        G: Fn(i32, i32, i32) -> u8,
    {
        let mut verts: Vec<Vertex> = Vec::new();
        let mut idxs: Vec<u32> = Vec::new();

        for y in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    let block = self.get(x, y, z);
                    if !block.is_solid() {
                        continue;
                    }

                    let (top_tile, side_tile, bot_tile) = block.tiles();
                    let wx = origin.x + x as f32;
                    let wy = origin.y + y as f32;
                    let wz = origin.z + z as f32;

                    for face in Face::ALL {
                        let n = face.normal_i();
                        let neighbor = get_block(x + n.x, y + n.y, z + n.z);
                        if neighbor.is_solid() {
                            continue;
                        }

                        let tile = match face {
                            Face::PosY => top_tile,
                            Face::NegY => bot_tile,
                            _ => side_tile,
                        };

                        let uvs = TextureAtlas::tile_uv(tile);
                        let base = verts.len() as u32;
                        let corners = face_corners([wx, wy, wz], face);
                        let normal = face.normal().to_array();
                        let brightness = face_brightness(face);
                        let sky_factor = get_sky_light(x + n.x, y + n.y, z + n.z) as f32 / 15.0;
                        let offsets = ao_offsets(face);
                        let ao: [f32; 4] = std::array::from_fn(|i| {
                            let ([s1x, s1y, s1z], [s2x, s2y, s2z], [cx, cy, cz]) = offsets[i];
                            let s1 = get_block(x + s1x, y + s1y, z + s1z).is_solid();
                            let s2 = get_block(x + s2x, y + s2y, z + s2z).is_solid();
                            let co = get_block(x + cx, y + cy, z + cz).is_solid();
                            vertex_ao(s1, s2, co) * brightness
                        });

                        for (i, c) in corners.iter().enumerate() {
                            let v = ao[i] * sky_factor;
                            verts.push(Vertex {
                                position: *c,
                                uv: uvs[i],
                                normal,
                                color: [v, v, v, 1.0],
                            });
                        }

                        // Flip the quad diagonal when AO is asymmetric to avoid a dark stripe artifact.
                        if ao[0] + ao[2] < ao[1] + ao[3] {
                            idxs.extend_from_slice(&[base, base + 1, base + 3, base + 1, base + 2, base + 3]);
                        } else {
                            idxs.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                        }
                    }
                }
            }
        }

        (verts, idxs)
    }
}

fn index(x: i32, y: i32, z: i32) -> usize {
    (y * CHUNK_SIZE * CHUNK_SIZE + z * CHUNK_SIZE + x) as usize
}

fn face_brightness(face: Face) -> f32 {
    match face {
        Face::PosY => 1.0,
        Face::NegY => 0.5,
        _ => 0.8,
    }
}

/// Returns [(side1, side2, corner) offsets; 4 vertices] for AO sampling.
/// Offsets are relative to the block position, within the face's tangent plane.
/// Vertex order matches face_corners().
fn ao_offsets(face: Face) -> [([i32; 3], [i32; 3], [i32; 3]); 4] {
    match face {
        Face::PosX => [
            ([0, -1, 0], [0, 0,  1], [0, -1,  1]),
            ([0, -1, 0], [0, 0, -1], [0, -1, -1]),
            ([0,  1, 0], [0, 0, -1], [0,  1, -1]),
            ([0,  1, 0], [0, 0,  1], [0,  1,  1]),
        ],
        Face::NegX => [
            ([0, -1, 0], [0, 0, -1], [0, -1, -1]),
            ([0, -1, 0], [0, 0,  1], [0, -1,  1]),
            ([0,  1, 0], [0, 0,  1], [0,  1,  1]),
            ([0,  1, 0], [0, 0, -1], [0,  1, -1]),
        ],
        Face::PosY => [
            ([-1, 0, 0], [0, 0,  1], [-1, 0,  1]),
            ([ 1, 0, 0], [0, 0,  1], [ 1, 0,  1]),
            ([ 1, 0, 0], [0, 0, -1], [ 1, 0, -1]),
            ([-1, 0, 0], [0, 0, -1], [-1, 0, -1]),
        ],
        Face::NegY => [
            ([-1, 0, 0], [0, 0, -1], [-1, 0, -1]),
            ([ 1, 0, 0], [0, 0, -1], [ 1, 0, -1]),
            ([ 1, 0, 0], [0, 0,  1], [ 1, 0,  1]),
            ([-1, 0, 0], [0, 0,  1], [-1, 0,  1]),
        ],
        Face::PosZ => [
            ([-1, 0, 0], [0, -1, 0], [-1, -1, 0]),
            ([ 1, 0, 0], [0, -1, 0], [ 1, -1, 0]),
            ([ 1, 0, 0], [0,  1, 0], [ 1,  1, 0]),
            ([-1, 0, 0], [0,  1, 0], [-1,  1, 0]),
        ],
        Face::NegZ => [
            ([ 1, 0, 0], [0, -1, 0], [ 1, -1, 0]),
            ([-1, 0, 0], [0, -1, 0], [-1, -1, 0]),
            ([-1, 0, 0], [0,  1, 0], [-1,  1, 0]),
            ([ 1, 0, 0], [0,  1, 0], [ 1,  1, 0]),
        ],
    }
}

fn vertex_ao(side1: bool, side2: bool, corner: bool) -> f32 {
    let n = if side1 && side2 {
        0u8
    } else {
        3 - side1 as u8 - side2 as u8 - corner as u8
    };
    n as f32 / 3.0
}

/// Returns the 4 corners in CCW order when viewed from outside (along the face normal).
/// Verified: (v1-v0) × (v2-v0) must equal the outward normal.
/// Vertex order: [bottom-left, bottom-right, top-right, top-left] for side faces.
fn face_corners(pos: [f32; 3], face: Face) -> [[f32; 3]; 4] {
    let [x, y, z] = pos;
    match face {
        // PosX: viewed from +X, right=-Z so BL=(z+1,y), BR=(z,y), TR=(z,y+1), TL=(z+1,y+1)
        Face::PosX => [[x+1.,y  ,z+1.],[x+1.,y  ,z  ],[x+1.,y+1.,z  ],[x+1.,y+1.,z+1.]],
        // NegX: viewed from -X, right=+Z so BL=(z,y), BR=(z+1,y), TR=(z+1,y+1), TL=(z,y+1)
        Face::NegX => [[x  ,y  ,z  ],[x  ,y  ,z+1.],[x  ,y+1.,z+1.],[x  ,y+1.,z  ]],
        Face::PosY => [[x  ,y+1.,z+1.],[x+1.,y+1.,z+1.],[x+1.,y+1.,z  ],[x  ,y+1.,z  ]],
        Face::NegY => [[x  ,y  ,z  ],[x+1.,y  ,z  ],[x+1.,y  ,z+1.],[x  ,y  ,z+1.]],
        Face::PosZ => [[x  ,y  ,z+1.],[x+1.,y  ,z+1.],[x+1.,y+1.,z+1.],[x  ,y+1.,z+1.]],
        Face::NegZ => [[x+1.,y  ,z  ],[x  ,y  ,z  ],[x  ,y+1.,z  ],[x+1.,y+1.,z  ]],
    }
}
