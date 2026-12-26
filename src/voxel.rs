use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::collections::HashMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use crate::inventory::Inventory;
use crate::player::PLAYER_HEIGHT;

pub const BLOCK_TEX_SIZE: usize = 16;

pub const CHUNK_SIZE: usize = 16;
pub const CHUNK_SIZE_PADDED: usize = 18;
pub const RENDER_RADIUS: i32 = 10;
pub const ITEM_ENTITY_SIZE: f32 = 0.25;
pub const ITEM_PICKUP_RADIUS: f32 = 1.0;

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ItemEntity {
    pub id: u64,
    pub kind: BlockKind,
    pub count: u16,
    pub position: Vec3,
    pub velocity: Vec3,
    pub bob_phase: f32,
    pub pickup_delay: f32,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RenderPassBucket {
    Opaque,
    AlphaCutout,
    Translucent,
}

#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Air = 0,
    Grass = 1,
    Dirt = 2,
    Stone = 3,
}

impl BlockKind {
    pub const fn render_pass_bucket(self) -> RenderPassBucket {
        match self {
            Self::Air => RenderPassBucket::Opaque,
            Self::Grass | Self::Dirt | Self::Stone => RenderPassBucket::Opaque,
        }
    }
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Grass => "GRASS BLOCK",
            Self::Dirt => "DIRT BLOCK",
            Self::Stone => "STONE BLOCK",
            _ => "",
        }
    }

    pub const fn face_palette(self, is_top: bool) -> Option<([u8; 4], [u8; 4])> {
        match self {
            Self::Grass => {
                if is_top {
                    Some(([65, 152, 40, 255], [55, 135, 32, 255]))
                } else {
                    Some(([115, 82, 56, 255], [65, 152, 40, 255]))
                }
            }
            Self::Dirt => Some(([115, 82, 56, 255], [98, 68, 45, 255])),
            Self::Stone => Some(([125, 125, 125, 255], [105, 105, 105, 255])),
            Self::Air => None,
            _ => Some(([160, 32, 240, 255], [0, 0, 0, 255])),
        }
    }

    pub fn generate_face_pixels(self, is_top: bool) -> Option<[[[f32; 4]; BLOCK_TEX_SIZE]; BLOCK_TEX_SIZE]> {
        let (primary, secondary) = self.face_palette(is_top)?;
        let is_grass_size = matches!(self, Self::Grass) && !is_top;
        let mut grid = [[[0.0_f32; 4]; BLOCK_TEX_SIZE]; BLOCK_TEX_SIZE];

        for y in 0..BLOCK_TEX_SIZE {
            for x in 0..BLOCK_TEX_SIZE {
                let rgba = if is_grass_size && y < 4 {
                    secondary
                } else if (x + y) % 2 == 0 {
                    primary
                } else {
                    secondary
                };
                grid[y][x] = [
                    rgba[0] as f32 / 255.0,
                    rgba[1] as f32 / 255.0,
                    rgba[2] as f32 / 255.0,
                    rgba[3] as f32 / 255.0,
                ];
            }
        }
        Some(grid)
    }

    pub const fn icon_cube_colors(self) -> Option<([f32; 4], [f32; 4], [f32; 4])> {
        match self {
            Self::Grass => Some((
                [0.34, 0.76, 0.25, 1.0],
                [0.46, 0.31, 0.19, 1.0],
                [0.33, 0.22, 0.13, 1.0],
            )),
            Self::Dirt => Some((
                [0.54, 0.36, 0.22, 1.0],
                [0.45, 0.30, 0.18, 1.0],
                [0.34, 0.22, 0.13, 1.0],
            )),
            Self::Stone => Some((
                [0.62, 0.62, 0.66, 1.0],
                [0.50, 0.50, 0.54, 1.0],
                [0.38, 0.38, 0.42, 1.0],
            )),
            _ => None,
        }
    }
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
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub blocks: [[[Block; CHUNK_SIZE]; CHUNK_SIZE]; CHUNK_SIZE],
    pub needs_remesh: bool,
    pub dirty_blocks: [[[bool; CHUNK_SIZE]; CHUNK_SIZE]; CHUNK_SIZE],
    pub item_entities: Vec<ItemEntity>,
}

impl Chunk {
    pub fn new_terrain(chunk_x: i32, chunk_z: i32) -> Self {
        let mut blocks = [[[Block::air(); CHUNK_SIZE]; CHUNK_SIZE]; CHUNK_SIZE];
        let base_wx = chunk_x * CHUNK_SIZE as i32;
        let base_wz = chunk_z * CHUNK_SIZE as i32;

        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                let wx = (base_wx + x as i32) as f32;
                let wz = (base_wz + z as i32) as f32;
                let height = ((wx as f32 * 0.3).sin() * 3.0 + (wz as f32 * 0.3).cos() * 3.0 + 8.0).clamp(1.0, (CHUNK_SIZE - 1) as f32) as usize;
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
            chunk_x, 
            chunk_z,
            blocks,
            needs_remesh: true,
            dirty_blocks: [[[true; CHUNK_SIZE]; CHUNK_SIZE]; CHUNK_SIZE],
            item_entities: Vec::new(),
        }
    }

    pub fn world_origin(&self) -> glam::Vec3 {
        glam::Vec3::new(
            (self.chunk_x * CHUNK_SIZE as i32) as f32,
            0.0,
            (self.chunk_z * CHUNK_SIZE as i32) as f32,
        )
    }

    pub fn mark_local_dirty(&mut self, lx: usize, ly: usize, lz: usize) {
        if lx < CHUNK_SIZE && ly < CHUNK_SIZE && lz < CHUNK_SIZE {
            self.dirty_blocks[lx][ly][lz] = true;
            self.needs_remesh = true;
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
}

pub struct World {
    pub chunks: HashMap<(i32, i32), Chunk>,
    pub center_chunk: Option<(i32, i32)>,
    pub next_entity_id: u64,
    rng_state: u64,
}

impl World {
    pub fn new() -> Self {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u64(0x9e37_79B9_7F4A_7C15);
        let seed = hasher.finish().max(1);
        Self {
            chunks: HashMap::new(),
            center_chunk: None,
            next_entity_id: 1,
            rng_state: seed,
        }
    }

    fn next_uniform_f32(&mut self) -> f32 {
        self.rng_state ^= self.rng_state << 13;
        self.rng_state ^= self.rng_state >> 7;
        self.rng_state ^= self.rng_state << 17;
        let bits = ((self.rng_state >> 40) as u32).max(1);
        (bits as f32) / ((1u32 << 24) as f32)
    }

    fn next_gaussian_f32(&mut self) -> f32 {
        let u1 = self.next_uniform_f32().clamp(1e-6, 1.0 - 1e-6);
        let u2 = self.next_uniform_f32();
        (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()
    }

    fn gaussian_upward_velocity(&mut self, speed: f32) -> Vec3 {
        let gx = self.next_gaussian_f32();
        let gy = self.next_gaussian_f32();
        let gz = self.next_gaussian_f32();
        let dir = Vec3::new(gx, gy, gz).normalize_or_zero();
        let up_y = (dir.y + 0.35).max(0.0);
        let horiz = Vec3::new(dir.x, 0.0, dir.z);
        let horiz_norm = if horiz.length_squared() > 1e-6 { horiz.normalize() } else { Vec3::new(1.0, 0.0, 0.0) };
        let combined = Vec3::new(horiz_norm.x * (1.0 - 0.25 * up_y.min(1.0)), up_y, horiz_norm.z * (1.0 - 0.25 * up_y.min(1.0)));
        let final_dir = if combined.length_squared() > 1e-6 { combined.normalize() } else { Vec3::Y };
        Vec3::new(final_dir.x * speed, (final_dir.y * speed).max(0.0), final_dir.z * speed)
    }

    pub fn world_pos_to_chunk_coords(pos: Vec3) -> (i32, i32) {
        let wx = pos.x.floor() as i32;
        let wz = pos.z.floor() as i32;
        (
            wx.div_euclid(CHUNK_SIZE as i32),
            wz.div_euclid(CHUNK_SIZE as i32),
        )
    }

    pub fn sync_around_pos(&mut self, pos: Vec3, max_generate: Option<usize>,) -> (Vec<(i32, i32)>, Vec<(i32, i32)>, bool) {
        let (pcx, pcz) = Self::world_pos_to_chunk_coords(pos);
        
        let min_x = pcx - RENDER_RADIUS;
        let max_x = pcx + RENDER_RADIUS;
        let min_z = pcz - RENDER_RADIUS;
        let max_z = pcz + RENDER_RADIUS;

        let mut unloaded = Vec::new();
        self.chunks.retain(|&(cx, cz), _| {
            let keep = cx >= min_x && cx <= max_x && cz >= min_z && cz <= max_z;
            if !keep {
                unloaded.push((cx, cz));
            }
            keep
        });

        let mut loaded = Vec::new();
        let mut generated = 0usize;
        let mut has_more = false;

        let mut candidates: Vec<(i32, (i32, i32))> = Vec::new(); 
        for cz in min_z..=max_z {
            for cx in min_x..=max_x {
                if !self.chunks.contains_key(&(cx, cz)) {
                    let dist = (cx - pcx).abs().max((cz - pcz).abs());
                    candidates.push((dist, (cx, cz)));
                }
            }
        }
        candidates.sort_by_key(|&(d, _)| d);

        for (_, (cx, cz)) in candidates {
            if let Some(limit) = max_generate && generated >= limit {
                has_more = true;
                break;
            }
            self.chunks.insert((cx, cz), Chunk::new_terrain(cx, cz));
            loaded.push((cx, cz));
            generated += 1;
        }

        for &(cx, cz) in &loaded {
            let adj: [((i32, i32), fn(&mut Chunk)); 4] = [
                ((cx - 1, cz), |n| {
                    for y in 0..CHUNK_SIZE {
                        for z in 0..CHUNK_SIZE {
                            n.mark_local_dirty(CHUNK_SIZE - 1, y, z)
                        }
                    }
                }),
                ((cx + 1, cz), |n| {
                    for y in 0..CHUNK_SIZE {
                        for z in 0..CHUNK_SIZE {
                            n.mark_local_dirty(0, y, z);
                        }
                    }
                }),
                ((cx, cz - 1), |n| {
                    for x in 0..CHUNK_SIZE {
                        for y in 0..CHUNK_SIZE {
                            n.mark_local_dirty(x, y, CHUNK_SIZE - 1);
                        }
                    }
                }),
                ((cx, cz + 1), |n| {
                    for x in 0..CHUNK_SIZE {
                        for y in 0..CHUNK_SIZE {
                            n.mark_local_dirty(x, y, 0);
                        }
                    }
                }),
            ];
            for(n_coord, mark_fn) in adj {
                if !loaded.contains(&n_coord) && let Some(n_chunk) = self.chunks.get_mut(&n_coord) {
                    mark_fn(n_chunk);
                }
            }
        }

        (loaded, unloaded, has_more)
    }

    pub fn spawn_item_entity(&mut self, kind: BlockKind, count: u16, world_pos: Vec3) {
        let vel = self.gaussian_upward_velocity(3.2);
        self.spawn_item_entity_with_velocity(kind, count, world_pos, vel, 0.0);
    }

    pub fn spawn_thrown_item_entity(&mut self, kind: BlockKind, count: u16, world_pos: Vec3, throw_dir: Vec3) {
        let dir = throw_dir.normalize_or_zero();
        let vel = dir * 5.5 + Vec3::new(0.0, 2.2, 0.0);
        self.spawn_item_entity_with_velocity(kind, count, world_pos, vel, 0.75);
    }

    fn spawn_item_entity_with_velocity(
        &mut self,
        kind: BlockKind,
        count: u16,
        world_pos: Vec3,
        velocity: Vec3,
        pickup_delay: f32,
    ) {
        if kind == BlockKind::Air || count == 0 {
            return;
        }
        let coord = Self::world_pos_to_chunk_coords(world_pos);
        let id = self.next_entity_id;
        self.next_entity_id += 1;

        if let Some(chunk) = self.chunks.get_mut(&coord) {
            chunk.item_entities.push(ItemEntity {
                id,
                kind,
                count,
                position: world_pos,
                velocity,
                bob_phase: (id as f32) * 0.7,
                pickup_delay, 
            });
        }
    }

    // pub fn spawn_item_entity(&mut self, kind: BlockKind, count: u16, world_pos: Vec3) {
    //     if kind == BlockKind::Air || count == 0 {
    //         return;
    //     }
    //     let coord = Self::world_pos_to_chunk_coords(world_pos);
    //     let id = self.next_entity_id;
    //     self.next_entity_id += 1;

    //     if let Some(chunk) = self.chunks.get_mut(&coord) {
    //         chunk.item_entities.push(ItemEntity {
    //             id,
    //             kind,
    //             count,
    //             position: world_pos,
    //             velocity: Vec3::new(0.0, 1.5, 0.0),
    //             bob_phase: (id as f32) * 0.7,
    //         });
    //     }
    // }

    pub fn tick_item_entities(
        &mut self,
        player_pos: Vec3,
        dt: f32,
        inventory: &mut Inventory,
    ) {
        let chunk_coords: Vec<(i32, i32)> = self.chunks.keys().copied().collect();
        let mut transfers: Vec<((i32, i32), ItemEntity)> = Vec::new();
        let pickup_target = player_pos + Vec3::new(0.0, PLAYER_HEIGHT * 0.45, 0.0);

        for coord in chunk_coords {
            let Some(mut entities) = self.chunks.get_mut(&coord).map(|c| std::mem::take(&mut c.item_entities)) else {
                continue;
            };
            let mut remaining = Vec::with_capacity(entities.len());

            for mut ent in entities.drain(..) {
                ent.pickup_delay = (ent.pickup_delay - dt).max(0.0);
                ent.bob_phase += dt * 3.0;

                let hover_height = 0.18 + ent.bob_phase.sin() * 0.04;
                let probe_x = ent.position.x.floor() as i32;
                let probe_z = ent.position.z.floor() as i32;
                let below_y = (ent.position.y - hover_height - 0.02).floor() as i32;

                if self.is_solid_at(probe_x, below_y, probe_z) {
                    let surface_y = (below_y + 1) as f32 + hover_height;
                    if ent.position.y > surface_y {
                        ent.velocity.y = (ent.velocity.y - 14.0 * dt).max(-4.0);
                        ent.position.y = (ent.position.y + ent.velocity.y * dt).max(surface_y);
                    } else {
                        ent.position.y = surface_y;
                        ent.velocity.y = 0.0;
                    }
                } else {
                    ent.velocity.y = (ent.velocity.y - 4.0 * dt).clamp(-1.2, 1.5);
                    ent.position.y += ent.velocity.y * dt;
                }

                ent.position.x += ent.velocity.x * dt;
                ent.position.z += ent.velocity.z * dt;
                ent.velocity.x *= (1.0 - 6.0 * dt).max(0.0);
                ent.velocity.z *= (1.0 - 6.0 * dt).max(0.0);

                let dist_to_body = ent.position.distance(pickup_target);
                let dist_to_feet = ent.position.distance(player_pos);
                if dist_to_body.min(dist_to_feet) <= ITEM_PICKUP_RADIUS && ent.pickup_delay <= 0.0 {
                    let leftover = inventory.add_item(ent.kind, ent.count);
                    if leftover == 0 {
                        continue;
                    }
                    ent.count = leftover;
                }

                let new_coord = Self::world_pos_to_chunk_coords(ent.position);
                if new_coord != coord {
                    transfers.push((new_coord, ent));
                } else {
                    remaining.push(ent);
                }
            }

            if let Some(chunk) = self.chunks.get_mut(&coord) {
                chunk.item_entities = remaining;
            }
        }

        for (target_coord, ent) in transfers {
            if let Some(target_chunk) = self.chunks.get_mut(&target_coord) {
                target_chunk.item_entities.push(ent);
            } 
        }
    }

    pub fn is_segment_occluded(&self, from: Vec3, to: Vec3) -> bool{
        let delta = to - from;
        let dist = delta.length();
        if dist < 1e-4 {
            return false;
        }
        let dir = delta / dist;
        let steps = (dist / 0.1).ceil().max(1.0) as usize;
        for i in 1..steps {
            let t = (i as f32 / steps as f32) * (dist - 0.02);
            if t <= 0.0 {
                continue;
            }
            let p = from + dir * t;
            if self.is_solid_at(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32) {
                return true;
            }
        }
        false
    }

    pub fn world_to_chunk_and_local(wx: i32, wy: i32, wz: i32) -> Option<((i32, i32), usize, usize, usize)> {
        if wy < 0 || wy >= CHUNK_SIZE as i32 {
            return None;
        }
        let cx = wx.div_euclid(CHUNK_SIZE as i32);
        let cz = wz.div_euclid(CHUNK_SIZE as i32);
        let lx = wx.rem_euclid(CHUNK_SIZE as i32) as usize;
        let ly = wy as usize;
        let lz = wz.rem_euclid(CHUNK_SIZE as i32) as usize;

        Some(((cx, cz), lx, ly, lz))
    }

    pub fn get_block(&self, wx: i32, wy: i32, wz: i32) -> Option<Block> {
        let (key, lx, ly, lz) = Self::world_to_chunk_and_local(wx, wy, wz)?;
        self.chunks.get(&key).map(|c| c.blocks[lx][ly][lz])
    }

    pub fn is_solid_at(&self, wx: i32, wy: i32, wz: i32) -> bool {
        self.get_block(wx, wy, wz).is_some_and(|b| b.is_solid())
    }

    pub fn set_block(&mut self, wx: i32, wy: i32, wz: i32, block: Block) {
        let Some((key, lx, ly, lz)) = Self::world_to_chunk_and_local(wx, wy, wz) else {
            return;
        };
        if let Some(chunk) = self.chunks.get_mut(&key) {
            chunk.set_block(lx, ly, lz, block);
        }

        let neighbor_offsets: [(i32, i32, i32); 6] = [
            (1, 0, 0), (-1, 0, 0),
            (0, 1, 0), (0, -1, 0),
            (0, 0, 1), (0, 0, -1),
        ];
        for (dx, dy, dz) in neighbor_offsets {
            if let Some((n_key, nlx, nly, nlz)) = Self::world_to_chunk_and_local(wx + dx, wy + dy, wz + dz) && n_key != key && let Some(n_chunk) = self.chunks.get_mut(&n_key) {
                n_chunk.dirty_blocks[nlx][nly][nlz] = true;
                n_chunk.needs_remesh =  true;
            }
        }
    }

    pub fn find_spawn_pos(&self) -> glam::Vec3 {
        for y in (0..CHUNK_SIZE as i32).rev() {
            if self.is_solid_at(0, y, 0) {
                return glam::Vec3::new(0.5, (y + 1) as f32 + 0.01, 0.5);
            }
        }
        glam::Vec3::new(0.5, 12.0, 0.5)
    }
}