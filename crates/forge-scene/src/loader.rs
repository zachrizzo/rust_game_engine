//! RON scene loading and saving.

use std::path::Path;

use forge_core::ForgeResult;

use crate::scene::Scene;

/// Load a scene from a RON file on disk.
pub fn load_scene(path: &Path) -> ForgeResult<Scene> {
    crate::load_ron_file(path, "scene")
}

/// Load a scene from a RON string.
pub fn load_scene_from_str(ron_str: &str) -> ForgeResult<Scene> {
    crate::parse_ron(ron_str, "scene")
}

/// Save a scene to a RON file on disk.
pub fn save_scene(scene: &Scene, path: &Path) -> ForgeResult<()> {
    crate::save_ron_file(scene, path, "scene")
}

/// Serialize a scene to a pretty-printed RON string.
pub fn scene_to_string(scene: &Scene) -> ForgeResult<String> {
    crate::serialize_ron(scene, "scene")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{ComponentDescriptor, EntityDescriptor};

    const SAMPLE_SCENE_RON: &str = r#"Scene(
    entities: [
        (
            name: "Player",
            components: [
                (type_name: "Transform", data: (0.0, 1.0, 0.0)),
                (type_name: "MeshRenderer", data: "meshes/robot.glb"),
            ],
            children: [],
        ),
        (
            name: "Light",
            components: [
                (type_name: "PointLight", data: (intensity: 100.0)),
            ],
            children: [],
        ),
    ],
)"#;

    #[test]
    fn test_load_scene_from_str() {
        let scene = load_scene_from_str(SAMPLE_SCENE_RON).unwrap();
        assert_eq!(scene.entities.len(), 2);

        let player = &scene.entities[0];
        assert_eq!(player.name, "Player");
        assert_eq!(player.components.len(), 2);
        assert_eq!(player.components[0].type_name, "Transform");
        assert_eq!(player.components[1].type_name, "MeshRenderer");
        assert!(player.children.is_empty());

        let light = &scene.entities[1];
        assert_eq!(light.name, "Light");
        assert_eq!(light.components.len(), 1);
        assert_eq!(light.components[0].type_name, "PointLight");
    }

    #[test]
    fn test_load_scene_defaults_empty_lists() {
        let scene = load_scene_from_str(
            r#"Scene(
                entities: [
                    (name: "Empty"),
                ],
            )"#,
        )
        .unwrap();

        assert_eq!(scene.entities.len(), 1);
        assert_eq!(scene.entities[0].name, "Empty");
        assert!(scene.entities[0].components.is_empty());
        assert!(scene.entities[0].children.is_empty());
    }

    #[test]
    fn test_roundtrip_scene() {
        let scene = Scene::with_entities(vec![EntityDescriptor::new("Camera").with_component(
            ComponentDescriptor::new(
                "Transform",
                ron::Value::Seq(vec![
                    ron::Value::Number(ron::value::Number::new(0.0)),
                    ron::Value::Number(ron::value::Number::new(5.0)),
                    ron::Value::Number(ron::value::Number::new(-10.0)),
                ]),
            ),
        )]);

        let ron_str = scene_to_string(&scene).unwrap();
        let loaded = load_scene_from_str(&ron_str).unwrap();

        assert_eq!(loaded.entities.len(), 1);
        assert_eq!(loaded.entities[0].name, "Camera");
        assert_eq!(loaded.entities[0].components.len(), 1);
        assert_eq!(loaded.entities[0].components[0].type_name, "Transform");
    }

    #[test]
    fn test_save_and_load_file() {
        let dir = std::env::temp_dir().join("forge_scene_test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("test.scene.ron");

        let scene = Scene::with_entities(vec![EntityDescriptor::new("TestEntity")]);

        save_scene(&scene, &path).unwrap();
        let loaded = load_scene(&path).unwrap();
        assert_eq!(loaded.entities.len(), 1);
        assert_eq!(loaded.entities[0].name, "TestEntity");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_invalid_ron() {
        let result = load_scene_from_str("this is not valid RON {{{");
        assert!(result.is_err());
    }
}
