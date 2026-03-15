# Forge Engine

AI-first Rust game engine for building 3D open world games.

## Project Structure
- `crates/` — All engine crates (one per subsystem)
- `assets/` — Default engine assets (shaders, materials, pipelines)
- `examples/` — Example games
- `templates/` — New project templates
- `forge-editor-bin/` — Editor binary entry point

## Conventions
- **Naming:** snake_case for files/modules, PascalCase for types, SCREAMING_SNAKE for constants
- **Error handling:** Use `thiserror` for error types, `anyhow` only in binaries/examples
- **Logging:** Use `tracing` (info!, warn!, error!, debug!, trace!)
- **Serialization:** All public types must derive `Serialize` + `Deserialize` (serde) for RON compatibility
- **Testing:** Unit tests in the same file, integration tests in `tests/` directory per crate
- **Unsafe:** Requires `// SAFETY:` comment explaining why it's sound
- **Dependencies:** Prefer workspace-level dependency declarations

## Key Architecture Decisions
- **ECS:** Custom archetype-based (inspired by bevy_ecs), NOT using bevy as a dependency
- **Renderer:** wgpu primary + ash for ray tracing on Vulkan
- **Scene format:** RON (`.scene.ron`, `.material.ron`)
- **Scripting:** Rhai for game logic
- **AI interface:** MCP server via `rmcp` crate
- **Editor:** egui + egui_dock

## Build Commands
```bash
cargo build                    # Build all crates
cargo test                     # Run all tests
cargo clippy                   # Lint
cargo run -p forge-editor-bin  # Run editor
cargo run -p forge-cli         # Run CLI
```

## Agent Team Ownership
See AGENTS.md for file ownership boundaries. Each team owns specific crates.
Do not edit crates outside your team's scope without coordination.
