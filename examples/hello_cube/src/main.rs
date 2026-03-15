//! Hello Cube — minimal Forge Engine example.
//!
//! Demonstrates creating an App, spawning entities with Transform, Camera,
//! DirectionalLight, and MeshRenderer components, and a system that rotates the cube.

use forge_app::{App, Plugin, World};
use forge_core::Time;
use forge_ecs::{Component, Entity, QueryState};
use forge_math::{Quat, Transform, Vec3};
use forge_renderer::{Camera, DirectionalLight, MeshRenderer};

/// Marker component to tag the entity we want to rotate.
#[derive(Debug)]
struct RotatingCube;
impl Component for RotatingCube {}

/// Plugin that sets up the hello-cube scene.
struct HelloCubePlugin;

impl Plugin for HelloCubePlugin {
    fn build(&self, app: &mut App) {
        app.add_startup_system(setup);
        app.add_system(rotate_cube);
    }
}

/// Spawn camera, light, and a cube entity.
fn setup(world: &mut World) {
    // Camera — looking at the origin from (0, 2, 5).
    world.spawn((
        Transform::from_translation(Vec3::new(0.0, 2.0, 5.0)),
        Camera::default(),
    ));

    // Directional light — slightly angled from above.
    world.spawn((
        Transform::from_translation(Vec3::new(2.0, 4.0, 3.0)),
        DirectionalLight::default(),
    ));

    // The cube — at the origin, with a MeshRenderer and rotation marker.
    world.spawn((
        Transform::default(),
        MeshRenderer::new("cube"),
        RotatingCube,
    ));
}

/// Rotate every entity that has both a Transform and a RotatingCube marker.
fn rotate_cube(world: &mut World) {
    let dt = world
        .resource::<Time>()
        .map(|t| t.delta_seconds())
        .unwrap_or(0.0);

    // Collect entity IDs for rotating cubes via the query system.
    let mut query = QueryState::<(Entity, &Transform), forge_ecs::With<RotatingCube>>::new(world);
    let entities: Vec<Entity> = query.collect(world).into_iter().map(|(e, _)| e).collect();

    // Now mutate each one.
    for entity in entities {
        if let Some(transform) = world.get_mut::<Transform>(entity) {
            let angle = std::f32::consts::FRAC_PI_4 * dt; // 45 deg/s
            transform.rotation *= Quat::from_rotation_y(angle);
        }
    }
}

fn main() {
    let mut app = App::new();
    app.add_plugin(HelloCubePlugin);

    // Run a few update ticks to prove the example works, then exit.
    // In a real game you would call `app.run()` for the main loop.
    for _ in 0..3 {
        app.update();
    }

    println!("hello_cube: 3 frames executed successfully");
}
