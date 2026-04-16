# Forge Engine

An AI-first Rust game engine for building 3D open world games.

Forge Engine is a modular, from-scratch game engine written entirely in Rust. It features a custom ECS, a wgpu-based renderer with PBR lighting, shadow mapping, bloom post-processing, and atmospheric sky rendering, a Rapier3D-backed physics system, Rhai scripting, an egui-based visual editor, and an MCP server that lets AI agents control the engine programmatically.

## Features

- **Custom ECS** -- Archetype-based entity component system inspired by bevy_ecs, built from scratch (not a Bevy dependency)
- **PBR Renderer** -- Cook-Torrance physically based rendering with metallic/roughness workflow via wgpu
- **Dynamic Shadows** -- 1024x1024 directional shadow map with PCF (percentage closer filtering) for soft shadow edges
- **Bloom Post-Processing** -- Fragment-based bright-pass extraction, separable Gaussian blur, and additive composite
- **Atmospheric Sky** -- Rayleigh/Mie scattering sky shader with sun disk, horizon blend, and night sky support
- **Distance Fog** -- Exponential fog that blends distant geometry into the sky horizon color
- **Physics** -- Rapier3D integration with rigid bodies (dynamic, fixed, kinematic), colliders (box, sphere, capsule), and real-time simulation
- **Rhai Scripting** -- Attach `.rhai` scripts to entities with `on_update(entity_id, dt)` lifecycle hooks
- **Hot Reload** -- Live reloading of scripts, scenes, shaders, and materials during editing
- **Visual Editor** -- egui + egui_dock editor with scene hierarchy, inspector, viewport with gizmos (translate/rotate/scale), and grid overlay
- **Scene Format** -- RON-based scene files (`.scene.ron`) with full serialization/deserialization of entity trees and components
- **Material System** -- RON-based material definitions (`.material.ron`) with PBR parameters
- **Asset Pipeline** -- File watcher with hot reload for textures, models (glTF), scripts, scenes, shaders, and materials
- **glTF Loading** -- Import 3D models and textures from `.gltf`/`.glb` files
- **Terrain** -- Procedural heightmap terrain with multi-texture blending
- **Water** -- Water plane rendering with wave animation
- **Ray Tracing** -- Vulkan ray tracing support via ash (optional, Vulkan-only)
- **Frustum Culling** -- AABB-based frustum culling for draw call reduction
- **Audio** -- Kira-based spatial audio system
- **Networking** -- QUIC-based multiplayer networking via Quinn
- **AI/MCP Interface** -- Model Context Protocol server that exposes engine operations as tools for AI agents
- **CLI** -- Command-line tool for project creation, building, running, scene inspection, and MCP server management

## Requirements

- **Rust** -- Stable toolchain (see `rust-toolchain.toml`)
- **Platform** -- macOS, Windows, or Linux with GPU support for wgpu (Vulkan, Metal, or DX12)

## Quick Start

### Install and Build

```bash
git clone https://github.com/zachrizzo/forge-engine.git
cd forge-engine
cargo build
```

### Run the Editor

```bash
cargo run -p forge-editor-bin -- --project .
```

The editor opens the project's `default_scene` from `project.ron` when available. Use the viewport to orbit (Alt+left mouse), pan (Alt+middle mouse), and zoom (scroll wheel). Select entities by clicking them in the viewport or the scene hierarchy panel. Use W/E/R to switch between translate, rotate, and scale gizmo modes.

### Run the CLI

```bash
cargo run -p forge-cli -- --help
```

### Create a New Project

```bash
cargo run -p forge-cli -- new my_game
cd my_game
```

This creates a project with the standard layout:

```
my_game/
  project.ron          # Project configuration (name, version, default_scene, output_name)
  CLAUDE.md            # Project-specific AI guidance
  prefabs/
    player.prefab.ron  # Example prefab
  scenes/
    main.scene.ron     # Default scene with camera, light, and cube
  scripts/
    hello.rhai         # Example Rhai script
    player.rhai        # Example player controller script
  assets/              # Textures, models, audio files
```

### Run a Game Project

```bash
cargo run -p forge-cli -- run --project ./my_game
```

### Build a Native Package

```bash
cargo run -p forge-cli -- build --project ./my_game
```

This creates a runnable desktop package in `./my_game/build/native/<output_name>/`.

## Project Structure

```
forge-engine/
  Cargo.toml              # Workspace root
  CLAUDE.md               # AI agent instructions
  AGENTS.md               # Agent team ownership boundaries

  forge-editor-bin/       # Editor binary entry point
    src/main.rs            # Editor application with 3D viewport, shadow mapping,
                           # bloom, sky rendering, PBR shading, and egui UI

  crates/
    forge-core/            # Engine-wide types, identifiers, time utilities
    forge-math/            # Math types (wraps glam), Transform component
    forge-ecs/             # Custom archetype-based ECS (World, Entity, Component, Query)
    forge-app/             # Application framework, plugin system
    forge-window/          # Window management (winit)
    forge-input/           # Input handling (keyboard, mouse, gamepad)
    forge-asset/           # Asset loading pipeline, file watchers, hot reload
    forge-scene/           # Scene serialization/deserialization (RON format)
    forge-render-backend/  # GPU abstraction layer (wgpu)
    forge-render-graph/    # Frame graph for render pass scheduling
    forge-shader/          # Shader compilation, registry, hot reload
    forge-material/        # Material definitions and PBR parameter management
    forge-renderer/        # High-level renderer (cameras, lights, mesh rendering, gizmos)
    forge-culling/         # Frustum culling, AABB tests
    forge-terrain/         # Procedural terrain generation, heightmaps, texture blending
    forge-raytracing/      # Vulkan ray tracing via ash
    forge-postprocess/     # Post-processing effects (bloom, tonemapping, GTAO)
    forge-atmosphere/      # Atmospheric scattering, sky rendering, fog
    forge-physics/         # Rapier3D physics integration (rigid bodies, colliders, raycasting)
    forge-audio/           # Kira audio integration (spatial audio, sound playback)
    forge-scripting/       # Rhai scripting engine, script components, hot reload
    forge-network/         # QUIC networking via Quinn
    forge-ui/              # In-game UI framework
    forge-editor/          # Editor panels (hierarchy, inspector, viewport, console)
    forge-mcp/             # MCP server for AI agent integration
    forge-cli/             # CLI tool (forge new, run, build, scene, mcp, asset)

  assets/
    shaders/
      forward_pbr.wgsl       # PBR forward shading
      sky.wgsl                # Rayleigh/Mie atmospheric sky
      shadow.wgsl             # Shadow depth pass
      terrain.wgsl            # Terrain rendering
      terrain_blend.wgsl      # Multi-texture terrain blending
      water.wgsl              # Water surface rendering
      postprocess/
        bloom.wgsl             # Bloom extraction, downsample, upsample
        tonemap.wgsl           # Tonemapping (ACES, Reinhard)
        gtao.wgsl              # Ground-truth ambient occlusion
      compute/                 # Compute shaders
      raytracing/              # Ray tracing shaders
      vertex/                  # Shared vertex shaders
      fragment/                # Shared fragment shaders
      common/                  # Shared shader utilities
      editor/                  # Editor-specific shaders
    materials/                 # Default material definitions (.material.ron)
    pipelines/                 # Render pipeline definitions

  examples/
    hello_cube/               # Minimal standalone wgpu cube example

  templates/
    default/                  # Default project template used by `forge new`
      project.ron
      prefabs/player.prefab.ron
      scenes/main.scene.ron
      scripts/hello.rhai
      scripts/player.rhai
      assets/
```

## Architecture

### ECS (Entity Component System)

Forge uses a custom archetype-based ECS. Entities are lightweight IDs. Components are plain Rust structs that derive `Serialize` + `Deserialize`. Queries iterate over entities matching component type signatures.

```rust
// Spawn an entity with components
let entity = world.spawn(EntityName("Player".into()));
world.insert(entity, Transform::from_translation(Vec3::new(0.0, 1.0, 0.0)));
world.insert(entity, MeshRenderer::new("cube"));
world.insert(entity, RigidBody { body_type: RigidBodyType::Dynamic, mass: 1.0, ..Default::default() });

// Query entities
let mut query = QueryState::<(&Transform, &MeshRenderer)>::new(&world);
for (transform, mesh) in query.collect(&world) {
    // render each entity
}
```

### Renderer

The renderer uses wgpu for cross-platform GPU access. The editor viewport renders in this order:

1. **Shadow Depth Pass** -- Renders scene from the directional light's perspective into a 1024x1024 depth texture with front-face culling and depth bias
2. **Sky Pass** -- Fullscreen triangle with Rayleigh/Mie atmospheric scattering (no depth write, so geometry renders on top)
3. **Scene Pass** -- Cook-Torrance PBR with metallic/roughness workflow, shadow map sampling via 4-tap PCF, and exponential distance fog
4. **Bloom Extract** -- Extracts pixels above a luminance threshold into a half-resolution texture
5. **Bloom Blur** -- Two-pass separable 9-tap Gaussian blur (horizontal, then vertical)
6. **Bloom Composite** -- Copies scene to a staging texture, then additively blends blurred bloom back onto the final image

### Physics

Powered by Rapier3D. Add `RigidBody` and `Collider` components to entities. The physics system automatically syncs transforms between the ECS and the physics world each frame.

```rust
world.insert(entity, RigidBody {
    body_type: RigidBodyType::Dynamic,
    mass: 1.0,
    ..Default::default()
});
world.insert(entity, Collider {
    shape: ColliderShape::Box { half_extents: Vec3::ONE },
    ..Default::default()
});
```

Supported body types: `Dynamic`, `Fixed`, `KinematicPositionBased`, `KinematicVelocityBased`.
Supported shapes: `Box`, `Sphere`, `Capsule`.

### Scripting

Rhai scripts are attached to entities via the `Script` component. Scripts run during play mode with access to entity state:

```rhai
// scripts/player.rhai
fn on_update(entity_id, dt) {
    let pos = get_translation(entity_id);
    set_translation(entity_id, pos.x, pos.y + dt, pos.z);
    log("Player y = " + pos.y);
}
```

Available API functions: `get_translation`, `set_translation`, `delta_time`, `log`, and more.

Scripts hot-reload automatically when saved -- the editor watches for file changes and recompiles affected ASTs without restarting.

### Scene Format

Scenes are stored as RON files (`.scene.ron`):

```ron
Scene(
    entities: [
        EntityDescriptor(
            name: Some("Cube"),
            components: [
                ComponentDescriptor(
                    type_name: "Transform",
                    data: {
                        "translation": [0.0, 1.0, 0.0],
                        "rotation": [0.0, 0.0, 0.0, 1.0],
                        "scale": [1.0, 1.0, 1.0],
                    },
                ),
                ComponentDescriptor(
                    type_name: "MeshRenderer",
                    data: { "mesh": "cube", "material": None },
                ),
            ],
            children: [],
        ),
    ],
)
```

### MCP (Model Context Protocol)

The engine exposes a headless MCP server over stdio. Forge 0.1 treats a curated subset as stable: scene load/save, entity CRUD, common component editing, play/stop control, and diagnostics/logs.

Stable MCP tools:
- `forge_load_scene` / `forge_save_scene` -- Load or save scene files
- `forge_get_scene_tree` -- Get the full entity hierarchy
- `forge_spawn_entity` / `forge_despawn_entity` -- Create or destroy entities
- `forge_list_entities` -- List all entities
- `forge_get_component` / `forge_set_component` / `forge_add_component` / `forge_remove_component` -- Component CRUD
- `forge_list_component_types` -- List available component types
- `forge_play` / `forge_stop` -- Control play mode
- `forge_get_logs` -- Retrieve engine log messages
- `forge_run_rhai` -- Execute Rhai script code

Start the MCP server:
```bash
cargo run -p forge-cli -- mcp start --project ./my_game
```

### CLI

```
forge new <name> [--path <dir>]       Create a new project from the default template
forge run [--project <dir>] [--scene] Run the game
forge editor [--project <dir>]        Open the editor
forge build [--project <dir>]         Build and package for native desktop
forge scene list [<dir>]              List .scene.ron files
forge scene inspect <file>            Parse and print a scene file
forge scene new <file>                Create an empty scene
forge mcp start [--project <dir>]     Start the MCP server
forge asset list [--path <dir>]       List project assets
forge asset watch [--path <dir>]      Watch assets for changes
```

## Build Commands

```bash
cargo build                    # Build all crates
cargo test                     # Run all tests
cargo clippy                   # Lint all crates
cargo run -p forge-editor-bin  # Run the editor
cargo run -p forge-cli         # Run the CLI
```

## Editor Controls

| Action             | Input                      |
|--------------------|----------------------------|
| Orbit camera       | Alt + Left Mouse Drag      |
| Pan camera         | Alt + Middle Mouse Drag    |
| Zoom               | Scroll Wheel               |
| Fly forward/back   | W / S                      |
| Fly left/right     | A / D                      |
| Fly up/down        | Q / E                      |
| Select entity      | Left Click in viewport     |
| Translate mode     | W (when not in fly mode)   |
| Rotate mode        | E                          |
| Scale mode         | R                          |
| Focus selection    | F                          |

## Conventions

- **Naming** -- `snake_case` for files/modules, `PascalCase` for types, `SCREAMING_SNAKE` for constants
- **Error handling** -- `thiserror` for error types in library crates, `anyhow` only in binaries/examples
- **Logging** -- `tracing` crate (`info!`, `warn!`, `error!`, `debug!`, `trace!`)
- **Serialization** -- All public types derive `Serialize` + `Deserialize` (serde) for RON compatibility
- **Testing** -- Unit tests in the same file (`#[cfg(test)]`), integration tests in `tests/` per crate
- **Unsafe** -- Requires a `// SAFETY:` comment explaining soundness
- **Dependencies** -- Workspace-level declarations in the root `Cargo.toml`
- **Visibility** -- Prefer `pub(crate)` over `pub` for internal types

## Key Dependencies

| Dependency     | Version | Purpose                              |
|----------------|---------|--------------------------------------|
| wgpu           | 28      | Cross-platform GPU API               |
| winit          | 0.30    | Window management                    |
| egui           | 0.33    | Immediate-mode GUI for the editor    |
| egui_dock      | 0.18    | Dockable panel layout                |
| glam           | 0.29    | Linear algebra (vectors, matrices)   |
| rapier3d       | 0.32    | Physics engine                       |
| rhai           | 1.24    | Scripting language                   |
| ash            | 0.38    | Vulkan bindings (ray tracing)        |
| kira           | 0.12    | Audio engine                         |
| quinn          | 0.11    | QUIC networking                      |
| ron            | 0.8     | Rusty Object Notation (scene format) |
| serde          | 1       | Serialization framework              |
| gltf           | 1.4     | glTF model loading                   |
| image          | 0.25    | Texture loading (PNG, JPEG)          |
| notify         | 7       | File system watcher (hot reload)     |
| rmcp           | 1.2     | MCP server implementation            |
| clap           | 4       | CLI argument parsing                 |
| bytemuck       | 1       | Safe transmutes for GPU buffers      |
| tracing        | 0.1     | Structured logging                   |

## License

MIT OR Apache-2.0
