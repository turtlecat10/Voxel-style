To play go to the latest release and download the .exe and double click it in file explorer.

Controls
Movement
  -w/s move front/backwards
  -a/d strafe left/right
  -space jump
  -pause, esc
  -left click, break block

A 3D voxel sandbox built in Rust using wgpu, winit and glam. Featuring procedurally generated chunk-based terrain with first-person player physics with collision snapping, block breaking, and an in-game pause/keybinds menu. Includes an info menu to view more information

Added an inventory and items. Breaking blocks drops items which the player can pick up. Open inventory by pressing E, in the inventory click and move items around, drop items by clicking outside the inventory (left click for entire stack, right click for one at a time).

Pause menu
  - FOV slider
    - change fov between 30-110
  - Resume
    - unpause the game
  - Keybinds
    - press the button for the keybind you want to change
    - then press a new key, and it will be changed.
  - Info Menu
    - customize the information displayed on screen
    - toggle on off

Uses greedy meshing and caching to re-mesh only slices that have been modified.
<img width="1915" height="1007" alt="image" src="https://github.com/user-attachments/assets/73400676-ae62-413a-9987-e483322f0f60" />
