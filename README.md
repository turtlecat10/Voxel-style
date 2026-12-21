To play go to the latest release and download the .exe and double click it in file explorer.

Controls
Movement
  -w/s move front/backwards
  -a/d strafe left/right
  -space jump
  -pause, esc
  -left click, break block

A 3D voxel sandbox built in Rust using wgpu, winit and glam. Featuring procedurally generated chunk-based terrain with first-person player physics with collision snapping, block breaking, and an in-game pause/keybinds menu.

Pause menu
  - FOV slider
    - change fov between 30-110
  - Resume
    - unpause the game
  - Keybinds
    - press the button for the keybind you want to change
    - then press a new key, and it will be changed.

Uses greedy meshing and caching to re-mesh only slices that have been modified.
<img width="1918" height="1036" alt="image" src="https://github.com/user-attachments/assets/c232ecce-36ff-4796-8abc-86d73fdd198a" />
