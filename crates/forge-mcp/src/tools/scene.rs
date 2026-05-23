//! Scene management tools: load/save scene, get scene tree, entity info, find by type.

use crate::bridge::EngineCommand;
use crate::tools::{
    define_no_param_tool, define_single_str_tool, optional_str, require_str,
};

define_no_param_tool!(
    GetSceneTreeTool,
    "forge_get_scene_tree",
    "Get the scene tree showing all entities and their hierarchy.",
    EngineCommand::GetSceneTree
);

define_single_str_tool!(
    LoadSceneTool,
    "forge_load_scene",
    "Load a scene from a RON file into the engine.",
    "path",
    "Path to the .scene.ron file",
    |path: String| Ok(EngineCommand::LoadScene { path })
);

define_single_str_tool!(
    SaveSceneTool,
    "forge_save_scene",
    "Save the current scene to a RON file.",
    "path",
    "Output path for the scene file",
    |path: String| Ok(EngineCommand::SaveScene { path })
);

define_single_str_tool!(
    GetEntityInfoTool,
    "forge_get_entity_info",
    "Get all components and their data for a named entity. Returns Transform, MeshRenderer, Camera, lights, physics, and script components.",
    "name",
    "Entity name",
    |name: String| Ok(EngineCommand::GetEntityInfo { name })
);

define_single_str_tool!(
    FindEntitiesByTypeTool,
    "forge_find_entities_by_type",
    "Find all entities that have a specific component type. Returns entity names and IDs.",
    "component",
    "Component type to search for: Transform, Camera, MeshRenderer, DirectionalLight, PointLight, SpotLight, RigidBody, Collider, CharacterController, Script",
    |component: String| Ok(EngineCommand::FindEntitiesByType { component })
);
