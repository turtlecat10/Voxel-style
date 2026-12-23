use crate::voxel::BlockKind;

pub const INVENTORY_COLS: usize = 10;
pub const INVENTORY_ROWS: usize = 7;
pub const INVENTORY_SLOTS: usize = INVENTORY_COLS * INVENTORY_ROWS;
pub const HOTBAR_SLOTS: usize = INVENTORY_COLS;
pub const HOTBAR_START_INDEX: usize = INVENTORY_SLOTS - HOTBAR_SLOTS;
pub const MAX_STACK_SIZE: u16 = 100;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ItemStack {
    pub kind: BlockKind,
    pub count: u16,
}

impl ItemStack {
    pub const fn new(kind: BlockKind, count: u16) -> Self {
        Self { kind, count }
    }
}

#[derive(Clone, Debug)]
pub struct Inventory {
    pub slots: [Option<ItemStack>; INVENTORY_SLOTS],
    pub selected_hotbar: usize,
    pub cursor_stack: Option<ItemStack>,
}

impl Default for Inventory {
    fn default() -> Self {
        Self::new()
    }
}

impl Inventory {
    pub fn new() -> Self {
        let mut slots = [None; INVENTORY_SLOTS];
        slots[HOTBAR_START_INDEX] = Some(ItemStack::new(BlockKind::Grass, 100));
        slots[HOTBAR_START_INDEX + 1] = Some(ItemStack::new(BlockKind::Dirt, 93));
        slots[HOTBAR_START_INDEX + 2] = Some(ItemStack::new(BlockKind::Stone, 56));

        Self {
            slots,
            selected_hotbar: 0,
            cursor_stack: None,
        }
    }

    pub fn hotbar_slot_index(&self, hotbar_idx: usize) -> usize {
        HOTBAR_START_INDEX + hotbar_idx.min(HOTBAR_SLOTS - 1)
    }

    pub fn selected_stack(&self) -> Option<ItemStack> {
        self.slots[self.hotbar_slot_index(self.selected_hotbar)]
    }

    pub fn selected_hotbar(&mut self, index: usize) {
        if index < HOTBAR_SLOTS {
            self.selected_hotbar = index;
        }
    }

    pub fn scroll_hotbar(&mut self, delta: f32) {
        if delta > 0.0 {
            self.selected_hotbar = (self.selected_hotbar + HOTBAR_SLOTS - 1) % HOTBAR_SLOTS;
        } else if delta < 0.0 {
            self.selected_hotbar = (self.selected_hotbar + 1) % HOTBAR_SLOTS;
        }
    }

    pub fn add_item(&mut self, kind: BlockKind, mut count: u16) -> u16 {
        if kind == BlockKind::Air || count == 0 {
            return count;
        }

        let ordered_indices = (HOTBAR_START_INDEX..INVENTORY_SLOTS).chain(0..HOTBAR_START_INDEX);
        for idx in ordered_indices.clone() {
            if count == 0 {
                break;
            }
            if let Some(stack) = &mut self.slots[idx] && stack.kind == kind && stack.count < MAX_STACK_SIZE {
                let space = MAX_STACK_SIZE - stack.count;
                let to_add = space.min(count);
                stack.count += to_add;
                count -= to_add;
            }
        }

        for idx in ordered_indices {
            if count == 0 {
                break;
            }
            if self.slots[idx].is_none() {
                let to_add = MAX_STACK_SIZE.min(count);
                self.slots[idx] = Some(ItemStack::new(kind, to_add));
                count -= to_add;
            }
        }

        count
    }

    pub fn take_cursor_stack(&mut self) -> Option<ItemStack> {
        self.cursor_stack.take()
    }

    pub fn take_one_from_cursor(&mut self) -> Option<ItemStack> {
        let held = self.cursor_stack.as_mut()?;
        if held.kind == BlockKind::Air || held.count == 0 {
            self.cursor_stack = None;
            return None;
        }
        let kind = held.kind;
        held.count -= 1;
        if held.count == 0 {
            self.cursor_stack = None;
        }
        Some(ItemStack::new(kind, 1))
    }

    pub fn click_slot(&mut self, slot_idx: usize) {
        if slot_idx >= INVENTORY_SLOTS {
            return;
        }

        match (self.cursor_stack, self.slots[slot_idx]) {
            (None, None) => {}
            (None, Some(slot_stack)) => {
                self.cursor_stack = Some(slot_stack);
                self.slots[slot_idx] = None;
            }
            (Some(held), None) => {
                self.slots[slot_idx] = Some(held);
                self.cursor_stack = None;
            }
            (Some(mut held), Some(mut slot_stack)) => {
                if held.kind == slot_stack.kind && slot_stack.count < MAX_STACK_SIZE {
                    let space = MAX_STACK_SIZE - slot_stack.count;
                    let moved = space.min(held.count);
                    slot_stack.count += moved;
                    held.count -= moved;
                    self.slots[slot_idx] = Some(slot_stack);
                    self.cursor_stack = if held.count > 0 { Some(held) } else { None };
                } else {
                    self.slots[slot_idx] = Some(held);
                    self.cursor_stack = Some(slot_stack);
                }
            }
        }
    }
}