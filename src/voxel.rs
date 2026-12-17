use bytemuck::{Pod, Zeroable};

pub const CHUNK_SIZE: usize = 16;
pub const CHUNK_SIZE_PADDED: usize = 18;

#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Air = 0,
    Grass = 1,
    Dirt = 2,
    Stone = 3,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Block{
    pub kind: BlockKind,
    pub friction: f32,
    pub break_speed: f32,
}

impl Block {
    pub const fn new(kind: BlockKind, friction: f32, break_speed: f32) -> Self {
        Self {
            kind,
            friction,
            break_speed,
        }
    }

    pub const fn air() -> Self {
        Self::new(BlockKind::Air, 1.0, 0.0)
    }

    pub const fn grass() -> Self {
        Self::new(BlockKind::Grass, 0.6, 1.5)
    }

    pub const fn dirt() -> Self {
        Self::new(BlockKind::Dirt, 0.6, 1.2)
    }

    pub const fn stone() -> Self {
        Self::new(BlockKind::Stone, 0.6, 0.4)
    }

    pub const fn is_solid(self) -> bool {
        !matches!(self.kind, BlockKind::Air)
    }
}

// impl BlockKind {
//     pub fn is_solid(self) -> bool {
//         !matches!(self, BlockKind::Air)
//     }
// }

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
    pub blocks: [[[Block; CHUNK_SIZE]; CHUNK_SIZE]; CHUNK_SIZE],
    pub needs_remesh: bool,
    pub dirty_blocks: [[[bool; CHUNK_SIZE]; CHUNK_SIZE]; CHUNK_SIZE],
}

impl Chunk {
    pub fn new_terrain() -> Self {
        let mut blocks = [[[Block::air(); CHUNK_SIZE]; CHUNK_SIZE]; CHUNK_SIZE];
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                let height = ((x as f32 * 0.3).sin() * 3.0 + (z as f32 * 0.3).cos() * 3.0 + 8.0) as usize;
                for y in 0..height.min(CHUNK_SIZE){
                    blocks[x][y][z] = if y == height - 1 {
                        Block::grass()
                    } else if y > height.saturating_sub(4) {
                        Block::dirt()
                    } else {
                        Block::stone()
                    };
                }
            }
        }
        Self {
            blocks,
            needs_remesh: true,
            dirty_blocks: [[[true; CHUNK_SIZE]; CHUNK_SIZE]; CHUNK_SIZE],
        }
    }

    pub fn mark_block_and_neighbors_dirty(&mut self, x: i32, y: i32, z: i32) {
        const OFFSETS: [(i32, i32, i32); 7] = [
            (0, 0, 0),
            (1, 0, 0),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ];

        for (dx, dy, dz) in OFFSETS {
            let nx = x + dx;
            let ny = y + dy;
            let nz = z + dz;
            if nx >= 0 && ny >= 0 && nz >= 0 {
                let (ux, uy, uz) = (nx as usize, ny as usize, nz as usize);
                if ux < CHUNK_SIZE && uy < CHUNK_SIZE && uz < CHUNK_SIZE {
                    self.dirty_blocks[ux][uy][uz] = true;
                    self.needs_remesh = true;
                }
            }
        }
    }

    pub fn set_block(&mut self, x: usize, y: usize, z: usize, block: Block) {
        if x < CHUNK_SIZE && y < CHUNK_SIZE && z < CHUNK_SIZE && self.blocks[x][y][z] != block {
            self.blocks[x][y][z] = block;
            self.mark_block_and_neighbors_dirty(x as i32, y as i32, z as i32);
        }
    }

    pub fn clear_dirty_tracking(&mut self) {
        self.dirty_blocks = [[[false; CHUNK_SIZE]; CHUNK_SIZE]; CHUNK_SIZE];
        self.needs_remesh = false;
    }

    pub fn get_block(&self, x: i32, y: i32, z: i32) -> Option<Block> {
        if x < 0 || y < 0 || z < 0 {
            return None;
        }
        let (ux, uy, uz) = (x as usize, y as usize, z as usize);
        if ux >= CHUNK_SIZE || uy >= CHUNK_SIZE || uz >= CHUNK_SIZE {
            return None;
        }
        Some(self.blocks[ux][uy][uz])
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