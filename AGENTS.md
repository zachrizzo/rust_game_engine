# Forge Engine Agent Teams

## Team: core
**Focus:** crates/forge-core/, crates/forge-math/, crates/forge-ecs/, crates/forge-app/,
           crates/forge-window/, crates/forge-input/
**Avoid editing:** Rendering crates, editor crates, gameplay crates
**Key interfaces:** World, Entity, Component, System, Query, Plugin, App, Transform
**Build verification:** `cargo test -p forge-core -p forge-math -p forge-ecs -p forge-app -p forge-window -p forge-input`

## Team: renderer
**Focus:** crates/forge-render-backend/, crates/forge-render-graph/, crates/forge-shader/,
           crates/forge-material/, crates/forge-renderer/, crates/forge-culling/,
           crates/forge-terrain/, crates/forge-raytracing/, crates/forge-postprocess/,
           crates/forge-atmosphere/, assets/shaders/
**Avoid editing:** ECS internals, editor crates, gameplay crates
**Key interfaces:** RenderBackend trait, RenderGraphBuilder, MaterialDefinition, ShaderRegistry
**Build verification:** `cargo test -p forge-render-backend -p forge-render-graph -p forge-shader -p forge-material -p forge-renderer`

## Team: gameplay
**Focus:** crates/forge-scene/, crates/forge-physics/, crates/forge-audio/,
           crates/forge-scripting/, crates/forge-network/, crates/forge-ui/
**Avoid editing:** Rendering internals, core ECS internals, editor crates
**Key interfaces:** Scene format (RON), Rhai scripting API, Physics components, Audio components
**Build verification:** `cargo test -p forge-scene -p forge-physics -p forge-audio -p forge-scripting -p forge-network -p forge-ui`

## Team: tooling
**Focus:** crates/forge-editor/, crates/forge-mcp/, crates/forge-cli/,
           crates/forge-asset/, forge-editor-bin/, templates/, examples/
**Avoid editing:** Core engine internals
**Key interfaces:** MCP tools (forge_* functions), CLI commands, Editor panels, AssetServer
**Build verification:** `cargo test -p forge-editor -p forge-mcp -p forge-cli -p forge-asset`

## Shared Guidelines
- All public types MUST derive `Serialize` + `Deserialize` via serde
- All components MUST be RON-serializable for scene files
- Error types use `thiserror`, logging via `tracing`
- Tests go in each crate's `tests/` directory or inline `#[cfg(test)]` modules
- No `unsafe` code without a `// SAFETY:` comment
- Prefer `pub(crate)` over `pub` for internal types
- Use workspace dependency versions (defined in root Cargo.toml)
