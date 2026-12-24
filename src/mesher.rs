use crate::voxel::{Block, BlockKind, Chunk, RenderPassBucket, VoxelVertex, CHUNK_SIZE, CHUNK_SIZE_PADDED};

#[derive(Clone, Default)]
struct SliceMesh {
    vertices: Vec<VoxelVertex>,
    indices: Vec<u32>,
}

#[derive(Clone, Default)]
pub struct BucketMesh {
    pub vertices: Vec<VoxelVertex>,
    pub indices: Vec<u32>,
}

#[derive(Clone, Default)]
pub struct ChunkMeshBuckets {
    pub opaque: BucketMesh,
    pub alpha_cutout: BucketMesh,
    pub translucent: BucketMesh,
}

impl ChunkMeshBuckets {
    fn bucket_mut(&mut self, bucket: RenderPassBucket) -> &mut BucketMesh {
        match bucket {
            RenderPassBucket::Opaque => &mut self.opaque,
            RenderPassBucket::AlphaCutout => &mut self.alpha_cutout,
            RenderPassBucket::Translucent => &mut self.translucent,
        }
    }
}

pub struct ChunkMeshCache {
    opaque_slices: [[SliceMesh; CHUNK_SIZE]; 6],
    cutout_slices: [[SliceMesh; CHUNK_SIZE]; 6],
    translucent_slices: [[SliceMesh; CHUNK_SIZE]; 6],
    initialized: bool,
}

#[derive(Copy, Clone, Default)]
pub struct ChunkNeighbors<'a> {
    pub pos_x: Option<&'a Chunk>,
    pub neg_x: Option<&'a Chunk>,
    pub pos_z: Option<&'a Chunk>,
    pub neg_z: Option<&'a Chunk>,
}

impl ChunkMeshCache {
    pub fn new() -> Self {
        Self {
            opaque_slices: std::array::from_fn(|_| std::array::from_fn(|_| SliceMesh::default())),
            cutout_slices: std::array::from_fn(|_| std::array::from_fn(|_| SliceMesh::default())),
            translucent_slices: std::array::from_fn(|_| std::array::from_fn(|_| SliceMesh::default())),
            initialized: false,
        }
    }

    pub fn update_and_build(&mut self, chunk: &Chunk, neighbors: ChunkNeighbors<'_>) -> ChunkMeshBuckets {
        let mut axis_cols = [[[0u32; CHUNK_SIZE_PADDED]; CHUNK_SIZE_PADDED]; 3];

        for x in 0..CHUNK_SIZE {
            for y in 0..CHUNK_SIZE {
                for z in 0..CHUNK_SIZE {
                    if chunk.blocks[x][y][z].kind != BlockKind::Air {
                        axis_cols[0][x + 1][z + 1] |= 1 << (y + 1);
                        axis_cols[1][y + 1][z + 1] |= 1 << (x + 1);
                        axis_cols[2][x + 1][y + 1] |= 1 << (z + 1);
                    }
                }
            }
        }

        if let Some(neg_x) = neighbors.neg_x {
            for y in 0..CHUNK_SIZE {
                for z in 0..CHUNK_SIZE {
                    if neg_x.blocks[CHUNK_SIZE - 1][y][z].kind != BlockKind::Air {
                        axis_cols[0][0][z + 1] |= 1 << (y + 1);
                        axis_cols[1][y + 1][z + 1] |= 1 << 0;
                    }
                }
            }
        }
        if let Some(pos_x) = neighbors.pos_x {
            for y in 0..CHUNK_SIZE {
                for z in 0..CHUNK_SIZE {
                    if pos_x.blocks[0][y][z].kind != BlockKind::Air {
                        axis_cols[0][CHUNK_SIZE + 1][z + 1] |= 1 << (y + 1);
                        axis_cols[1][y + 1][z + 1] |= 1 << (CHUNK_SIZE + 1);
                    }
                }
            }
        }
        if let Some(neg_z) = neighbors.neg_z {
            for x in 0..CHUNK_SIZE {
                for y in 0..CHUNK_SIZE {
                    if neg_z.blocks[x][y][CHUNK_SIZE - 1].kind != BlockKind::Air {
                        axis_cols[0][x + 1][0] |= 1 << (y + 1);
                        axis_cols[2][x + 1][y + 1] |= 1 << 0;
                    }
                }
            }
        }
        if let Some(pos_z) = neighbors.pos_z {
            for x in 0..CHUNK_SIZE {
                for y in 0..CHUNK_SIZE {
                    if pos_z.blocks[x][y][0].kind != BlockKind::Air {
                        axis_cols[0][x + 1][CHUNK_SIZE + 1] |= 1 << (y + 1);
                        axis_cols[2][x + 1][y + 1] |= 1 << (CHUNK_SIZE + 1);
                    }
                }
            }
        }

        let mut face_masks = [[[0u32; CHUNK_SIZE]; CHUNK_SIZE]; 6];
        let mut dirty_face_masks = [[[0u32; CHUNK_SIZE]; CHUNK_SIZE]; 6];

        for axis in 0..3 {
            for a in 0..CHUNK_SIZE {
                for b in 0..CHUNK_SIZE {
                    let col = axis_cols[axis][a + 1][b + 1];
                    let pos_faces = col & !(col >> 1);
                    let neg_faces = col & !(col << 1);

                    face_masks[axis * 2][a][b] = (pos_faces >> 1) & 0xFFFF;
                    face_masks[axis * 2 + 1][a][b] = (neg_faces >> 1) & 0xFFFF;
                }
            }
        }

        for x in 0..CHUNK_SIZE {
            for y in 0..CHUNK_SIZE {
                for z in 0..CHUNK_SIZE {
                    if !self.initialized || chunk.dirty_blocks[x][y][z] {
                        dirty_face_masks[0][x][z] |= 1 << y;
                        dirty_face_masks[1][x][z] |= 1 << y;
                        dirty_face_masks[2][y][z] |= 1 << x;
                        dirty_face_masks[3][y][z] |= 1 << x;
                        dirty_face_masks[4][x][y] |= 1 << z;
                        dirty_face_masks[5][x][y] |= 1 << z;
                    }
                }
            }
        }

        for dir in 0..6 {
            let is_positive = dir % 2 == 0;
            let axis = dir / 2;
            
            for slice in 0..CHUNK_SIZE {
                let mut slice_has_dirty = !self.initialized;
                if !slice_has_dirty {
                    for a in 0..CHUNK_SIZE {
                        for b in 0..CHUNK_SIZE {
                            if ((dirty_face_masks[dir][a][b] >> slice) & 1) == 1 {
                                slice_has_dirty = true;
                                break;
                            }
                        }
                        if slice_has_dirty {
                            break;
                        }
                    }
                }

                if !slice_has_dirty {
                    continue;
                }

                let mut grid = [[Block::air(); CHUNK_SIZE]; CHUNK_SIZE];
                for a in 0..CHUNK_SIZE {
                    for b in 0..CHUNK_SIZE {
                        if (face_masks[dir][a][b] >> slice) & 1 == 1 {
                            let (x, y, z) = match axis {
                                0 => (a, slice, b),
                                1 => (slice, a, b),
                                _ => (a, b, slice),
                            };
                            grid[a][b] = chunk.blocks[x][y][z];
                        }
                    }
                }

                let mut opaque_v = Vec::new();
                let mut opaque_i = Vec::new();
                let mut cutout_v = Vec::new();
                let mut cutout_i = Vec::new();
                let mut trans_v=  Vec::new();
                let mut trans_i = Vec::new();

                for a in 0..CHUNK_SIZE {
                    let mut b = 0;
                    while b < CHUNK_SIZE {
                        let block = grid[a][b];
                        if block.kind == BlockKind::Air {
                            b += 1;
                            continue;
                        }

                        let mut width = 1;
                        while b + width < CHUNK_SIZE && grid[a][b + width].kind == block.kind {
                            width += 1;
                        }

                        let mut height = 1;
                        'outer: while a + height < CHUNK_SIZE {
                            for k in 0..width {
                                if grid[a + height][b + k].kind != block.kind {
                                    break 'outer;
                                }
                            }
                            height += 1;
                        }

                        for da in 0..height {
                            for db in 0..width {
                                grid[a + da][b + db] = Block::air();
                            }
                        }
                        
                        let bucket = block.kind.render_pass_bucket();
                        let tex_id = get_texture_id(block, dir);
                        let (target_verts, target_idxs) = match bucket {
                            RenderPassBucket::Opaque => (&mut opaque_v, &mut opaque_i),
                            RenderPassBucket::AlphaCutout => (&mut cutout_v, &mut cutout_i),
                            RenderPassBucket::Translucent => (&mut trans_v, &mut trans_i),
                        };
                        emit_quad(
                            target_verts,
                            target_idxs,
                            dir as u32,
                            slice as u32 + if is_positive { 1 } else { 0 },
                            a as u32,
                            b as u32,
                            height as u32,
                            width as u32,
                            tex_id,
                        );

                        b += width;
                    }
                }

                self.opaque_slices[dir][slice] = SliceMesh {
                    vertices: opaque_v,
                    indices: opaque_i,
                };
                self.cutout_slices[dir][slice] = SliceMesh {
                    vertices: cutout_v,
                    indices: cutout_i,
                };
                self.translucent_slices[dir][slice] = SliceMesh {
                    vertices: trans_v,
                    indices: trans_i,
                }
            }
        }

        self.initialized = true;
        let mut out = ChunkMeshBuckets::default();
        for (slice_grid, dst) in [
            (&self.opaque_slices, &mut out.opaque),
            (&self.cutout_slices, &mut out.alpha_cutout),
            (&self.translucent_slices, &mut out.translucent),
        ] {
            for dir in 0..6 {
                for slice in 0..CHUNK_SIZE {
                    let sm = &slice_grid[dir][slice];
                    let base = dst.vertices.len() as u32;
                    dst.vertices.extend_from_slice(&sm.vertices);
                    for &idx in &sm.indices {
                        dst.indices.push(base + idx);
                    }
                }
            }
        }
        out
    }
}


fn get_texture_id(block: Block, dir: usize) -> u32 {
    match block.kind {
        BlockKind::Grass => match dir {
            0 => 0,
            1 => 2,
            _ => 1,
        },
        BlockKind::Dirt => 2,
        BlockKind::Stone => 3,
        BlockKind::Air => 0,
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_quad(vertices: &mut Vec<VoxelVertex>, indices: &mut Vec<u32>, dir: u32, s: u32, a: u32, b: u32, h: u32, w: u32, tex_id: u32,){
    let base_idx = vertices.len() as u32;

    let corners: [(u32, u32, u32); 4] = match dir {
        0 => [(a, s, b), (a, s, b + w), (a + h, s, b + w), (a + h, s, b)], // +Y
        1 => [(a, s, b), (a + h, s, b), (a + h, s, b + w), (a, s, b + w)], // -Y
        2 => [(s, a, b), (s, a + h, b), (s, a + h, b + w), (s, a, b + w)], // +X
        3 => [(s, a, b), (s, a, b + w), (s, a + h, b + w), (s, a + h, b)], // -X
        4 => [(a, b, s), (a + h, b, s), (a + h, b + w, s), (a, b + w, s)], // +Z
        _ => [(a, b, s), (a, b + w, s), (a + h, b + w, s), (a + h, b, s)], // -Z
    };

    for (x, y, z) in corners {
        vertices.push(VoxelVertex::new(x, y, z, dir, tex_id));
    }

    indices.extend_from_slice(&[
        base_idx,
        base_idx + 1,
        base_idx + 2,
        base_idx,
        base_idx + 2,
        base_idx + 3,
    ]);
}