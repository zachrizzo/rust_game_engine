//! Component management tools: get, set, add, remove, list types.

use crate::bridge::EngineCommand;
use crate::tools::{define_entity_component_data_tool, define_entity_component_tool, define_no_param_tool};

define_no_param_tool!(
    ListComponentTypesTool,
    "forge_list_component_types",
    "List all available component types.",
    EngineCommand::ListComponentTypes
);

define_entity_component_tool!(
    GetComponentTool,
    "forge_get_component",
    "Get a component's data from an entity.",
    GetComponent
);

define_entity_component_tool!(
    RemoveComponentTool,
    "forge_remove_component",
    "Remove a component from an entity.",
    RemoveComponent
);

define_entity_component_data_tool!(
    SetComponentTool,
    "forge_set_component",
    "Set (overwrite) a component's data on an entity.",
    SetComponent
);

define_entity_component_data_tool!(
    AddComponentTool,
    "forge_add_component",
    "Add a new component to an entity.",
    AddComponent
);
