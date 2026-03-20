//! Scene spawner — bridges RON scene files to the live ECS World.

use std::collections::HashMap;

use forge_ecs::{Component, Entity, World};

/// Name component for entities spawned from scenes.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EntityName(pub String);
impl Component for EntityName {}

/// Parent component for hierarchy.
#[derive(Debug, Clone, Copy)]
pub struct Parent(pub Entity);
impl Component for Parent {}

/// Children component for hierarchy.
#[derive(Debug, Clone)]
pub struct Children(pub Vec<Entity>);
impl Component for Children {}

/// Component factory trait — deserializes component data and inserts into world.
trait ComponentFactory: Send + Sync {
    fn insert(
        &self,
        world: &mut World,
        entity: Entity,
        comp: &crate::ComponentDescriptor,
    ) -> forge_core::ForgeResult<()>;

    /// Extract a component from an entity as a ComponentDescriptor, if present.
    fn extract(
        &self,
        world: &World,
        entity: Entity,
        type_name: &str,
    ) -> Option<crate::ComponentDescriptor>;
}

/// Generic factory using serde.
struct TypedFactory<T>(std::marker::PhantomData<T>);

impl<T: Component + serde::Serialize + serde::de::DeserializeOwned> ComponentFactory
    for TypedFactory<T>
{
    fn insert(
        &self,
        world: &mut World,
        entity: Entity,
        comp: &crate::ComponentDescriptor,
    ) -> forge_core::ForgeResult<()> {
        // Deserialize component from RON data.
        // First try raw_ron (preserves enum variant names from the original file).
        // Then try serializing the ron::Value back to string and re-parsing
        // (handles enums that ron::Value::into_rust() can't).
        // Finally fall back to into_rust() for simple scalar types.
        let component: T = if let Some(ref raw) = comp.raw_ron {
            ron::from_str(raw).map_err(|e| forge_core::ForgeError::Scene(e.to_string()))?
        } else {
            let ron_str = ron::ser::to_string(&comp.data)
                .map_err(|e| forge_core::ForgeError::Scene(e.to_string()))?;
            ron::from_str(&ron_str)
                .or_else(|_| comp.data.clone().into_rust())
                .map_err(|e| {
                    forge_core::ForgeError::Scene(format!(
                        "Failed to deserialize component '{}': {}",
                        std::any::type_name::<T>(),
                        e
                    ))
                })?
        };
        world.insert(entity, component);
        Ok(())
    }

    fn extract(
        &self,
        world: &World,
        entity: Entity,
        type_name: &str,
    ) -> Option<crate::ComponentDescriptor> {
        let component = world.get::<T>(entity)?;
        let raw_ron =
            ron::ser::to_string_pretty(component, ron::ser::PrettyConfig::default()).ok()?;
        let data: ron::Value = ron::from_str(&raw_ron).ok()?;
        Some(crate::ComponentDescriptor {
            type_name: type_name.to_string(),
            data,
            raw_ron: Some(raw_ron),
        })
    }
}

/// Spawns scenes into an ECS World by mapping component type names to deserialization factories.
pub struct SceneSpawner {
    factories: HashMap<String, Box<dyn ComponentFactory>>,
}

impl SceneSpawner {
    /// Creates a new SceneSpawner with all built-in component types registered.
    pub fn new() -> Self {
        let mut s = Self {
            factories: HashMap::new(),
        };
        s.register::<forge_math::Transform>("Transform");
        s.register::<forge_physics::RigidBody>("RigidBody");
        s.register::<forge_physics::Collider>("Collider");
        s.register::<forge_physics::Velocity>("Velocity");
        s.register::<forge_physics::ExternalForce>("ExternalForce");
        s.register::<forge_physics::ExternalImpulse>("ExternalImpulse");
        s.register::<forge_physics::CharacterController>("CharacterController");
        s.register::<forge_physics::SpawnPoint>("SpawnPoint");
        s.register::<forge_physics::GameModeConfig>("GameModeConfig");
        s.register::<forge_renderer::Camera>("Camera");
        s.register::<forge_renderer::MeshRenderer>("MeshRenderer");
        s.register::<forge_renderer::DirectionalLight>("DirectionalLight");
        s.register::<forge_renderer::PointLight>("PointLight");
        s.register::<forge_renderer::SpotLight>("SpotLight");
        s.register::<forge_renderer::AmbientLight>("AmbientLight");
        s.register::<forge_terrain::voxel::settings::VoxelWorldSettings>("VoxelWorldSettings");
        s
    }

    /// Registers a custom component type with the spawner.
    pub fn register<T: Component + serde::Serialize + serde::de::DeserializeOwned + 'static>(
        &mut self,
        type_name: &str,
    ) {
        self.factories.insert(
            type_name.to_string(),
            Box::new(TypedFactory::<T>(std::marker::PhantomData)),
        );
    }

    /// Spawns all entities from a scene into the world. Returns the root entities.
    pub fn spawn_scene(
        &self,
        world: &mut World,
        scene: &crate::Scene,
    ) -> forge_core::ForgeResult<Vec<Entity>> {
        let mut roots = Vec::new();
        for desc in &scene.entities {
            let entity = self.spawn_entity(world, desc, None)?;
            roots.push(entity);
        }
        Ok(roots)
    }

    /// Serialize all named entities in the world back to a Scene.
    /// Only entities with an `EntityName` component are included.
    /// Hierarchy (Parent/Children) is reconstructed in the output.
    pub fn save_world(&self, world: &World) -> forge_core::ForgeResult<crate::Scene> {
        use forge_ecs::QueryState;

        // Query all entities that have an EntityName.
        let mut query = QueryState::<(Entity, &EntityName)>::new(world);
        let named: Vec<(Entity, String)> = query
            .collect(world)
            .into_iter()
            .map(|(e, name)| (e, name.0.clone()))
            .collect();

        // Build entity descriptors, tracking which are children so we can identify roots.
        let mut descriptors: HashMap<Entity, crate::EntityDescriptor> = HashMap::new();
        for &(entity, ref name) in &named {
            let mut components = Vec::new();
            for (type_name, factory) in &self.factories {
                if let Some(comp_desc) = factory.extract(world, entity, type_name) {
                    components.push(comp_desc);
                }
            }
            descriptors.insert(
                entity,
                crate::EntityDescriptor {
                    name: name.clone(),
                    components,
                    children: Vec::new(),
                },
            );
        }

        // Build hierarchy: attach children to parents, collect root entities.
        let mut child_set = std::collections::HashSet::new();
        for &(entity, _) in &named {
            if let Some(children) = world.get::<Children>(entity) {
                for &child in &children.0 {
                    if descriptors.contains_key(&child) {
                        child_set.insert(child);
                    }
                }
            }
        }

        // Extract child descriptors first, then attach to parents.
        for &(entity, _) in &named {
            if let Some(children) = world.get::<Children>(entity) {
                let child_descs: Vec<crate::EntityDescriptor> = children
                    .0
                    .iter()
                    .filter_map(|c| descriptors.remove(c))
                    .collect();
                if let Some(parent_desc) = descriptors.get_mut(&entity) {
                    parent_desc.children = child_descs;
                }
            }
        }

        // Remaining descriptors are roots (not children of any entity).
        let entities: Vec<crate::EntityDescriptor> = named
            .iter()
            .filter(|(e, _)| !child_set.contains(e))
            .filter_map(|(e, _)| descriptors.remove(e))
            .collect();

        Ok(crate::Scene { entities })
    }

    fn spawn_entity(
        &self,
        world: &mut World,
        desc: &crate::EntityDescriptor,
        parent: Option<Entity>,
    ) -> forge_core::ForgeResult<Entity> {
        let entity = world.spawn(EntityName(desc.name.clone()));

        if let Some(parent_entity) = parent {
            world.insert(entity, Parent(parent_entity));
        }

        for comp in &desc.components {
            if let Some(factory) = self.factories.get(&comp.type_name) {
                factory.insert(world, entity, comp)?;
            } else {
                tracing::warn!("Unknown component type: '{}', skipping", comp.type_name);
            }
        }

        let mut child_entities = Vec::new();
        for child_desc in &desc.children {
            let child = self.spawn_entity(world, child_desc, Some(entity))?;
            child_entities.push(child);
        }

        if !child_entities.is_empty() {
            world.insert(entity, Children(child_entities));
        }

        Ok(entity)
    }
}

impl Default for SceneSpawner {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ComponentDescriptor, EntityDescriptor, Scene};
    use forge_ecs::QueryState;
    use forge_math::{Transform, Vec3};
    use forge_physics::{
        CameraMode as PhysicsCameraMode, CharacterController, Collider, ColliderShape,
        GameModeConfig, RigidBody, RigidBodyType, SpawnBehavior, SpawnPoint, Velocity,
    };
    use forge_renderer::{Camera, MeshRenderer};

    const TRANSFORM_RON: &str = r#"(
        translation: (0.0, 5.0, -10.0),
        rotation: (0.0, 0.0, 0.0, 1.0),
        scale: (1.0, 1.0, 1.0),
    )"#;

    const CAMERA_RON: &str = r#"(
        projection: Perspective(fov: 0.7854, near: 0.1, far: 1000.0),
        is_active: true,
        clear_color: (0.1, 0.1, 0.1, 1.0),
    )"#;

    const MESH_RENDERER_RON: &str = r#"(
        mesh: "cube",
        material: None,
    )"#;

    fn transform_desc() -> ComponentDescriptor {
        ComponentDescriptor::from_ron_str("Transform", TRANSFORM_RON).unwrap()
    }

    fn camera_desc() -> ComponentDescriptor {
        ComponentDescriptor::from_ron_str("Camera", CAMERA_RON).unwrap()
    }

    fn mesh_renderer_desc() -> ComponentDescriptor {
        ComponentDescriptor::from_ron_str("MeshRenderer", MESH_RENDERER_RON).unwrap()
    }

    #[test]
    fn spawn_camera_entity() {
        let scene = Scene::with_entities(vec![
            EntityDescriptor::new("MainCamera")
                .with_component(transform_desc())
                .with_component(camera_desc()),
        ]);

        let spawner = SceneSpawner::new();
        let mut world = World::new();
        let roots = spawner.spawn_scene(&mut world, &scene).unwrap();

        assert_eq!(roots.len(), 1);
        let cam_entity = roots[0];

        let name = world.get::<EntityName>(cam_entity).unwrap();
        assert_eq!(name.0, "MainCamera");

        let transform = world.get::<Transform>(cam_entity).unwrap();
        assert!((transform.translation.y - 5.0).abs() < 1e-5);

        let camera = world.get::<Camera>(cam_entity).unwrap();
        assert!(camera.is_active);
    }

    #[test]
    fn spawn_cube_entity() {
        let scene = Scene::with_entities(vec![
            EntityDescriptor::new("Cube")
                .with_component(transform_desc())
                .with_component(mesh_renderer_desc()),
        ]);

        let spawner = SceneSpawner::new();
        let mut world = World::new();
        let roots = spawner.spawn_scene(&mut world, &scene).unwrap();

        assert_eq!(roots.len(), 1);
        let cube_entity = roots[0];

        let mr = world.get::<MeshRenderer>(cube_entity).unwrap();
        assert_eq!(mr.mesh, "cube");
        assert_eq!(mr.material, None);
    }

    #[test]
    fn spawn_hierarchy_sets_parent_and_children() {
        let child_a = EntityDescriptor::new("ChildA").with_component(transform_desc());
        let child_b = EntityDescriptor::new("ChildB").with_component(transform_desc());

        let parent = EntityDescriptor::new("Parent")
            .with_component(transform_desc())
            .with_child(child_a)
            .with_child(child_b);

        let scene = Scene::with_entities(vec![parent]);
        let spawner = SceneSpawner::new();
        let mut world = World::new();
        let roots = spawner.spawn_scene(&mut world, &scene).unwrap();

        assert_eq!(roots.len(), 1);
        let parent_entity = roots[0];

        // Parent should not have a Parent component (it's a root).
        assert!(!world.has::<Parent>(parent_entity));

        // Parent should have Children.
        let children = world.get::<Children>(parent_entity).unwrap();
        assert_eq!(children.0.len(), 2);

        // Each child should have a Parent component pointing to the parent.
        for &child in &children.0 {
            let p = world.get::<Parent>(child).unwrap();
            assert_eq!(p.0, parent_entity);
        }

        // Verify child names.
        let name_a = world.get::<EntityName>(children.0[0]).unwrap();
        assert_eq!(name_a.0, "ChildA");
        let name_b = world.get::<EntityName>(children.0[1]).unwrap();
        assert_eq!(name_b.0, "ChildB");
    }

    #[test]
    fn unknown_component_type_is_skipped_without_error() {
        let scene = Scene::with_entities(vec![
            EntityDescriptor::new("Entity")
                .with_component(ComponentDescriptor::new(
                    "NonExistentComponent",
                    ron::Value::Map(Default::default()),
                ))
                .with_component(transform_desc()),
        ]);

        let spawner = SceneSpawner::new();
        let mut world = World::new();
        let roots = spawner.spawn_scene(&mut world, &scene).unwrap();

        assert_eq!(roots.len(), 1);
        // Transform should still be present despite the unknown component.
        assert!(world.has::<Transform>(roots[0]));
    }

    #[test]
    fn spawn_multiple_root_entities() {
        let scene = Scene::with_entities(vec![
            EntityDescriptor::new("Camera")
                .with_component(transform_desc())
                .with_component(camera_desc()),
            EntityDescriptor::new("Cube")
                .with_component(transform_desc())
                .with_component(mesh_renderer_desc()),
        ]);

        let spawner = SceneSpawner::new();
        let mut world = World::new();
        let roots = spawner.spawn_scene(&mut world, &scene).unwrap();

        assert_eq!(roots.len(), 2);
        assert_eq!(world.entity_count(), 2);

        let name0 = world.get::<EntityName>(roots[0]).unwrap();
        assert_eq!(name0.0, "Camera");
        let name1 = world.get::<EntityName>(roots[1]).unwrap();
        assert_eq!(name1.0, "Cube");
    }

    #[test]
    fn save_world_roundtrips_gameplay_components() {
        let spawner = SceneSpawner::new();
        let mut world = World::new();

        let player = world.spawn(EntityName("Player".to_string()));
        world.insert(
            player,
            Transform::from_translation(Vec3::new(1.0, 2.0, 3.0)),
        );
        world.insert(
            player,
            CharacterController {
                camera_mode: PhysicsCameraMode::ThirdPerson,
                move_speed: 9.0,
                ..Default::default()
            },
        );
        world.insert(
            player,
            RigidBody {
                body_type: RigidBodyType::KinematicVelocityBased,
                ..Default::default()
            },
        );
        world.insert(
            player,
            Collider {
                shape: ColliderShape::Capsule {
                    half_height: 0.5,
                    radius: 0.3,
                },
                ..Default::default()
            },
        );
        world.insert(
            player,
            Velocity {
                linear: Vec3::new(0.0, 1.0, 2.0),
                angular: Vec3::ZERO,
            },
        );

        let spawn = world.spawn(EntityName("Spawn Point".to_string()));
        world.insert(spawn, Transform::default());
        world.insert(
            spawn,
            SpawnPoint {
                is_default: true,
                label: "Main".to_string(),
                player_blueprint: String::new(),
            },
        );

        let world_settings = world.spawn(EntityName("Voxel World".to_string()));
        world.insert(world_settings, forge_terrain::VoxelWorldSettings::default());
        world.insert(
            world_settings,
            GameModeConfig {
                gravity: Vec3::new(0.0, -12.0, 0.0),
                spawn_behavior: SpawnBehavior::AtSpawnPoint,
                player_blueprints: vec![forge_physics::PlayerBlueprint {
                    camera_mode: PhysicsCameraMode::ThirdPerson,
                    move_speed: 8.0,
                    ..Default::default()
                }],
                ..Default::default()
            },
        );

        let scene = spawner.save_world(&world).unwrap();
        let ron = crate::scene_to_string(&scene).unwrap();
        let loaded = crate::load_scene_from_str(&ron).unwrap();

        let mut restored = World::new();
        spawner.spawn_scene(&mut restored, &loaded).unwrap();

        let mut player_query = QueryState::<(
            Entity,
            &EntityName,
            &CharacterController,
            &RigidBody,
            &Collider,
        )>::new(&restored);
        let player_entries = player_query.collect(&restored);
        let (_, _name, cc, rb, collider) = player_entries
            .into_iter()
            .find(|(_, name, _, _, _)| name.0 == "Player")
            .expect("player should round-trip with gameplay components");
        assert_eq!(cc.camera_mode, PhysicsCameraMode::ThirdPerson);
        assert_eq!(cc.move_speed, 9.0);
        assert_eq!(rb.body_type, RigidBodyType::KinematicVelocityBased);
        match &collider.shape {
            ColliderShape::Capsule {
                half_height,
                radius,
            } => {
                assert!((half_height - 0.5).abs() < 1e-6);
                assert!((radius - 0.3).abs() < 1e-6);
            }
            other => panic!("expected capsule collider, got {other:?}"),
        }

        let mut spawn_query = QueryState::<(&EntityName, &SpawnPoint)>::new(&restored);
        let spawns = spawn_query.collect(&restored);
        let (_, spawn_point) = spawns
            .into_iter()
            .find(|(name, _)| name.0 == "Spawn Point")
            .expect("spawn point should round-trip");
        assert!(spawn_point.is_default);
        assert_eq!(spawn_point.label, "Main");

        let mut config_query = QueryState::<(&EntityName, &GameModeConfig)>::new(&restored);
        let configs = config_query.collect(&restored);
        let (_, config) = configs
            .into_iter()
            .find(|(name, _)| name.0 == "Voxel World")
            .expect("game mode config should round-trip");
        assert_eq!(config.gravity, Vec3::new(0.0, -12.0, 0.0));
        assert_eq!(config.spawn_behavior, SpawnBehavior::AtSpawnPoint);
        let bp = config.default_blueprint();
        assert_eq!(bp.camera_mode, PhysicsCameraMode::ThirdPerson);
        assert_eq!(bp.move_speed, 8.0);
    }
}
