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

impl BlockType {
    pub fn is_solid(self) -> bool {
        !matches!(self, BlockType::Air)
    }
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

    pub fn is_solid_at(&self, x: i32, y: i32, z: i32) -> bool {
        if x < 0 || y < 0 || z < 0 {
            return false;
        }
        let (ux, uy, uz) = (x as usize, y as usize, z as usize);
        if ux >= CHUNK_SIZE || uy >= CHUNK_SIZE || uz >= CHUNK_SIZE {
            return false;
        }
        self.blocks[ux][uy][uz].is_solid()
    }

    pub fn find_spawn_pos(&self) -> glam::Vec3 {
        let x = CHUNK_SIZE / 2;
        let z = CHUNK_SIZE / 2;
        for y in (0..CHUNK_SIZE).rev() {
            if self.blocks[x][y][z].is_solid() {
                return glam::Vec3::new(x as f32 + 0.5, (y + 1) as f32 + 0.01, z as f32 + 0.5);
            }
        }
        glam::Vec3::new(8.0, 12.0, 8.0)
    }
}