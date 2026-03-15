# Forge Engine Project

This is a Forge Engine game project. Use the `forge` CLI and MCP tools to interact with the engine.

## Project structure

- `project.ron` — Project configuration (name, version, default scene).
- `scenes/` — Scene files in RON format (`.scene.ron`).
- `scripts/` — Rhai gameplay scripts (`.rhai`).
- `assets/` — Textures, models, audio, and other asset files.

## MCP tools

Connect to the engine's MCP server (`forge mcp start`) to use tools like:

- `forge_spawn_entity` — Spawn an entity with components.
- `forge_set_component` — Modify a component on an entity.
- `forge_load_scene` / `forge_save_scene` — Load or save scenes.
- `forge_run_rhai` — Execute Rhai script code in the engine.
- `forge_list_entities` — List all entities in the scene.

## Scene format

Scenes use RON with this structure:

```ron
Scene(
    entities: [
        EntityDescriptor(
            name: Some("MyCube"),
            components: [
                ComponentDescriptor(
                    type_name: "Transform",
                    data: { "translation": [0.0, 0.0, 0.0] },
                ),
                ComponentDescriptor(
                    type_name: "MeshRenderer",
                    data: { "mesh": "cube" },
                ),
            ],
            children: [],
        ),
    ],
)
```

## Scripting

Rhai scripts in `scripts/` can be attached to entities. The engine exposes functions like
`get_translation(entity)`, `set_translation(entity, x, y, z)`, and `delta_time()`.
