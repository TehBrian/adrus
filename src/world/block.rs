#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
#[allow(dead_code)]
pub enum BlockType {
    #[default]
    Air = 0,
    Stone = 1,
    Dirt = 2,
    Grass = 3,
    Sand = 4,
    Planks = 5,
    Cobblestone = 6,
    Gravel = 7,
    Log = 8,
    Leaves = 9,
    Snow = 10,
}

impl BlockType {
    pub fn is_solid(self) -> bool {
        !matches!(self, BlockType::Air)
    }

    /// How much sky light this block absorbs per layer (0 = transparent, 15 = fully opaque).
    pub fn light_opacity(self) -> u8 {
        match self {
            BlockType::Air => 0,
            BlockType::Leaves => 1,
            _ => 15,
        }
    }

    /// Returns (top_tile, side_tile, bottom_tile) atlas tile indices.
    pub fn tiles(self) -> (u32, u32, u32) {
        match self {
            BlockType::Air => (0, 0, 0),
            BlockType::Stone => (1, 1, 1),
            BlockType::Dirt => (2, 2, 2),
            BlockType::Grass => (3, 4, 2),
            BlockType::Sand => (7, 7, 7),
            BlockType::Planks => (8, 8, 8),
            BlockType::Cobblestone => (9, 9, 9),
            BlockType::Gravel => (10, 10, 10),
            BlockType::Log => (11, 12, 11),
            BlockType::Leaves => (13, 13, 13),
            BlockType::Snow => (14, 15, 2),
        }
    }
}

/// Six faces of a block.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Face {
    PosX,
    NegX,
    PosY,
    NegY,
    PosZ,
    NegZ,
}

impl Face {
    pub fn normal(self) -> glam::Vec3 {
        match self {
            Face::PosX => glam::Vec3::X,
            Face::NegX => glam::Vec3::NEG_X,
            Face::PosY => glam::Vec3::Y,
            Face::NegY => glam::Vec3::NEG_Y,
            Face::PosZ => glam::Vec3::Z,
            Face::NegZ => glam::Vec3::NEG_Z,
        }
    }

    pub fn normal_i(self) -> glam::IVec3 {
        match self {
            Face::PosX => glam::IVec3::X,
            Face::NegX => glam::IVec3::NEG_X,
            Face::PosY => glam::IVec3::Y,
            Face::NegY => glam::IVec3::NEG_Y,
            Face::PosZ => glam::IVec3::Z,
            Face::NegZ => glam::IVec3::NEG_Z,
        }
    }

    /// Returns the block position adjacent to `pos` on this face.
    pub fn adjacent(self, pos: glam::IVec3) -> glam::IVec3 {
        pos + self.normal_i()
    }

    pub const ALL: [Face; 6] = [
        Face::PosX, Face::NegX,
        Face::PosY, Face::NegY,
        Face::PosZ, Face::NegZ,
    ];
}
