//! Integration test: verifies that `register_renderer_observers` correctly
//! populates an `ObserveRegistry` with the expected renderer components and
//! that `build_world_observation` includes them in a snapshot.
//!
//! This test is fully headless — no wgpu device or GPU is required because it
//! exercises the free helper `register_renderer_observers` directly, never
//! calling `RenderPlugin::build` (which would attempt to create a `Renderer`).

use forge_core::SimulationTick;
use forge_ecs::World;
use forge_observe::{ObserveRegistry, WorldObservation, build_world_observation};
use forge_renderer::{
    AmbientLight, Camera, DirectionalLight, MeshRenderer, PointLight, SpotLight,
    register_renderer_observers,
};

fn make_observer_world() -> World {
    let mut world = World::new();
    world.insert_resource(SimulationTick(1));
    world.insert_resource(WorldObservation::default());

    let mut reg = ObserveRegistry::default();
    register_renderer_observers(&mut reg);
    world.insert_resource(reg);
    world
}

#[test]
fn camera_appears_in_observation() {
    let mut world = make_observer_world();
    let e = world.spawn(Camera::default());
    let snap = build_world_observation(&world);
    assert!(
        snap.entities.contains_key(&e.index()),
        "entity with Camera should appear in observation"
    );
    assert!(
        snap.entities[&e.index()].contains_key("Camera"),
        "Camera component should be keyed as 'Camera'"
    );
}

#[test]
fn mesh_renderer_appears_in_observation() {
    let mut world = make_observer_world();
    let e = world.spawn(MeshRenderer::new("cube"));
    let snap = build_world_observation(&world);
    assert!(
        snap.entities.get(&e.index()).and_then(|m| m.get("MeshRenderer")).is_some(),
        "MeshRenderer component should appear in observation"
    );
}

#[test]
fn all_light_types_appear_in_observation() {
    let mut world = make_observer_world();
    let dir_e = world.spawn(DirectionalLight::default());
    let pt_e = world.spawn(PointLight::default());
    let spot_e = world.spawn(SpotLight::default());
    let amb_e = world.spawn(AmbientLight::default());

    let snap = build_world_observation(&world);

    assert!(
        snap.entities.get(&dir_e.index()).and_then(|m| m.get("DirectionalLight")).is_some(),
        "DirectionalLight must be in observation"
    );
    assert!(
        snap.entities.get(&pt_e.index()).and_then(|m| m.get("PointLight")).is_some(),
        "PointLight must be in observation"
    );
    assert!(
        snap.entities.get(&spot_e.index()).and_then(|m| m.get("SpotLight")).is_some(),
        "SpotLight must be in observation"
    );
    assert!(
        snap.entities.get(&amb_e.index()).and_then(|m| m.get("AmbientLight")).is_some(),
        "AmbientLight must be in observation"
    );
}

#[test]
fn all_six_component_types_appear_together() {
    // Register all types, spawn one entity with each, verify all 6 show up.
    let mut world = make_observer_world();
    let e = world.spawn((
        Camera::default(),
        MeshRenderer::new("cube"),
        DirectionalLight::default(),
        PointLight::default(),
        SpotLight::default(),
        AmbientLight::default(),
    ));
    let snap = build_world_observation(&world);
    let comps = snap.entities.get(&e.index()).expect("entity must appear");
    for key in ["Camera", "MeshRenderer", "DirectionalLight", "PointLight", "SpotLight", "AmbientLight"] {
        assert!(comps.contains_key(key), "missing component key: {key}");
    }
}
