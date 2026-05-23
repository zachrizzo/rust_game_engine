//! Executor for the `SetHud` engine command.

use forge_ecs::World;
use forge_ui::hud::{
    Crosshair, HudBar, HudElement, HudImage, HudState, HudText,
};

use crate::bridge::EngineResponse;

/// Parse a `[u8; 4]` RGBA colour from a JSON array field, with a default.
fn parse_color(v: &serde_json::Value, default: [u8; 4]) -> [u8; 4] {
    v.as_array()
        .filter(|a| a.len() == 4)
        .and_then(|a| {
            Some([
                a[0].as_u64()? as u8,
                a[1].as_u64()? as u8,
                a[2].as_u64()? as u8,
                a[3].as_u64()? as u8,
            ])
        })
        .unwrap_or(default)
}

fn f32_field(v: &serde_json::Value, key: &str, default: f32) -> f32 {
    v.get(key)
        .and_then(|x| x.as_f64())
        .map(|x| x as f32)
        .unwrap_or(default)
}

fn str_field<'a>(v: &'a serde_json::Value, key: &str) -> &'a str {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("")
}

/// Parse one JSON object into a `HudElement`, dispatching on the `kind` field.
fn parse_element(obj: &serde_json::Value) -> Option<HudElement> {
    let kind = obj.get("kind")?.as_str()?;
    let id = obj.get("id")?.as_str()?.to_string();

    match kind {
        "text" => Some(HudElement::Text(HudText {
            id,
            text: str_field(obj, "text").to_string(),
            x: f32_field(obj, "x", 0.0),
            y: f32_field(obj, "y", 0.0),
            size: f32_field(obj, "size", 14.0),
            color: parse_color(
                obj.get("color").unwrap_or(&serde_json::Value::Null),
                [255, 255, 255, 255],
            ),
        })),
        "bar" => Some(HudElement::Bar(HudBar {
            id,
            value: f32_field(obj, "value", 0.0),
            max: f32_field(obj, "max", 100.0),
            x: f32_field(obj, "x", 0.0),
            y: f32_field(obj, "y", 0.0),
            width: f32_field(obj, "width", 200.0),
            height: f32_field(obj, "height", 20.0),
            color: parse_color(
                obj.get("color").unwrap_or(&serde_json::Value::Null),
                [255, 0, 0, 255],
            ),
            background: parse_color(
                obj.get("background").unwrap_or(&serde_json::Value::Null),
                [64, 0, 0, 255],
            ),
        })),
        "image" => Some(HudElement::Image(HudImage {
            id,
            asset: str_field(obj, "asset").to_string(),
            x: f32_field(obj, "x", 0.0),
            y: f32_field(obj, "y", 0.0),
            width: f32_field(obj, "width", 64.0),
            height: f32_field(obj, "height", 64.0),
        })),
        _ => None,
    }
}

/// Execute a `SetHud` command: replace the `HudState` resource's element list.
pub fn execute_set_hud(world: &mut World, elements: Vec<serde_json::Value>) -> EngineResponse {
    let parsed: Vec<HudElement> = elements
        .iter()
        .filter_map(|obj| parse_element(obj))
        .collect();
    let count = parsed.len();

    // Ensure a HudState resource exists.
    if world.resource::<HudState>().is_none() {
        world.insert_resource(HudState {
            crosshair: Crosshair::default(),
            ..Default::default()
        });
    }

    if let Some(state) = world.resource_mut::<HudState>() {
        state.replace_all(parsed);
    }

    EngineResponse::success(serde_json::json!({
        "status": "hud_updated",
        "count": count,
        "skipped": elements.len() - count,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_ecs::World;
    use forge_ui::hud::HudElement;

    #[test]
    fn set_hud_creates_resource_and_populates() {
        let mut world = World::new();
        let elements = vec![
            serde_json::json!({ "kind": "text", "id": "score", "text": "Score: 0",
                "x": 10.0, "y": 10.0, "size": 16.0 }),
            serde_json::json!({ "kind": "bar", "id": "hp", "value": 80.0, "max": 100.0,
                "x": 10.0, "y": 40.0, "width": 200.0, "height": 18.0 }),
        ];
        let resp = execute_set_hud(&mut world, elements);
        assert!(resp.is_success());

        let state = world.resource::<HudState>().unwrap();
        assert_eq!(state.elements.len(), 2);
        assert_eq!(state.elements[0].id(), "score");
        assert_eq!(state.elements[1].id(), "hp");
    }

    #[test]
    fn set_hud_replaces_existing_elements() {
        let mut world = World::new();
        // First call.
        execute_set_hud(
            &mut world,
            vec![serde_json::json!({ "kind": "text", "id": "a", "text": "A",
                "x": 0.0, "y": 0.0, "size": 12.0 })],
        );
        // Second call — replaces.
        let resp = execute_set_hud(
            &mut world,
            vec![serde_json::json!({ "kind": "text", "id": "b", "text": "B",
                "x": 0.0, "y": 0.0, "size": 12.0 })],
        );
        assert!(resp.is_success());

        let state = world.resource::<HudState>().unwrap();
        assert_eq!(state.elements.len(), 1);
        assert_eq!(state.elements[0].id(), "b");
    }

    #[test]
    fn set_hud_skips_unknown_kinds() {
        let mut world = World::new();
        let elements = vec![
            serde_json::json!({ "kind": "unknown", "id": "x" }),
            serde_json::json!({ "kind": "text", "id": "y", "text": "Y",
                "x": 0.0, "y": 0.0, "size": 12.0 }),
        ];
        execute_set_hud(&mut world, elements);
        let state = world.resource::<HudState>().unwrap();
        assert_eq!(state.elements.len(), 1);
    }

    #[test]
    fn set_hud_with_image_element() {
        let mut world = World::new();
        let elements = vec![serde_json::json!({
            "kind": "image", "id": "minimap",
            "asset": "textures/minimap.png",
            "x": 10.0, "y": 10.0, "width": 128.0, "height": 128.0
        })];
        execute_set_hud(&mut world, elements);
        let state = world.resource::<HudState>().unwrap();
        assert_eq!(state.elements.len(), 1);
        match &state.elements[0] {
            HudElement::Image(img) => assert_eq!(img.asset, "textures/minimap.png"),
            _ => panic!("expected Image element"),
        }
    }
}
