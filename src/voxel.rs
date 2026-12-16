use bytemuck::{Pod, Zeroable};

pub const CHUNK_SIZE: usize = 16;
pub const CHUNK_SIZE_PADDED: usize = 18;

#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BlockType {
    Air = 0,
    Grass = 1,
    Dirt = 2,
    Stone = 3,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct VoxelVertex {
    pub packed_data: u32,
}

impl VoxelVertex {
    pub fn new(x: u32, y: u32, z: u32, normal: u32, tex_id: u32) -> Self {
        let packed_data = (x & 0x1F)
            | ((y & 0x1F) << 5)
            | ((z &0x1F) << 10)
            | ((normal & 0x7) << 15)
            | ((tex_id & 0xFF) << 18);
        Self { packed_data }
    }
}

pub struct Chunk {
    pub blocks: [[[BlockType; CHUNK_SIZE]; CHUNK_SIZE]; CHUNK_SIZE],
}

impl Chunk {
    pub fn new_terrain() -> Self {
        let mut blocks = [[[BlockType::Air; CHUNK_SIZE]; CHUNK_SIZE]; CHUNK_SIZE];
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                let height = ((x as f32 * 0.3).sin() * 3.0 + (z as f32 * 0.3).cos() * 3.0 + 8.0) as usize;
                for y in 0..height.min(CHUNK_SIZE){
                    blocks[x][y][z] = if y == height - 1 {
                        BlockType::Grass
                    } else if y > height.saturating_sub(4) {
                        BlockType::Dirt
                    } else {
                        BlockType::Stone
                    };
                }
            }
        }
        Self { blocks }
    }
}