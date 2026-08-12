//! Rhai scripting bindings for the HUD runtime.
//!
//! # Status
//! The bindings are wired and functional. `register_hud_api` registers three
//! functions on a `hud` module:
//! - `hud::set_text(id, text, x, y, size)` — upsert a HudText element.
//! - `hud::set_bar(id, value, max, x, y, width, height)` — upsert a HudBar.
//! - `hud::clear(id)` — remove an element by id.
//!
//! The functions capture an `Arc<RwLock<HudState>>` clone so they are safe
//! to call from any Rhai script regardless of thread context.
//!
//! # Usage
//! ```rust,ignore
//! use std::sync::{Arc, RwLock};
//! use forge_ui::{HudState, register_hud_api};
//!
//! let state = Arc::new(RwLock::new(HudState::default()));
//! let mut engine = rhai::Engine::new();
//! register_hud_api(&mut engine, &state);
//! engine.run(r#"hud::set_text("score", "Score: 0", 10.0, 10.0, 16.0)"#).unwrap();
//! ```

use std::sync::{Arc, RwLock};

use rhai::{Engine, Module};

use crate::hud::HudState;

/// Register the `hud` module containing `set_text`, `set_bar`, and `clear`
/// into the given Rhai engine.
pub fn register_hud_api(engine: &mut Engine, state: &Arc<RwLock<HudState>>) {
    let mut module = Module::new();

    // hud::set_text(id: String, text: String, x: f64, y: f64, size: f64)
    // Rhai represents all floats as f64; we cast to f32 for HudState.
    {
        let state_clone = Arc::clone(state);
        module.set_native_fn(
            "set_text",
            move |id: &str, text: &str, x: f64, y: f64, size: f64| {
                if let Ok(mut s) = state_clone.write() {
                    s.set_text(
                        id,
                        text,
                        x as f32,
                        y as f32,
                        size as f32,
                        [255, 255, 255, 255],
                    );
                }
                Ok(())
            },
        );
    }

    // hud::set_bar(id, value, max, x, y, width, height)
    {
        let state_clone = Arc::clone(state);
        module.set_native_fn(
            "set_bar",
            move |id: &str, value: f64, max: f64, x: f64, y: f64, width: f64, height: f64| {
                if let Ok(mut s) = state_clone.write() {
                    s.set_bar(
                        id,
                        value as f32,
                        max as f32,
                        x as f32,
                        y as f32,
                        width as f32,
                        height as f32,
                        [255, 0, 0, 255],
                        [64, 0, 0, 255],
                    );
                }
                Ok(())
            },
        );
    }

    // hud::clear(id)
    {
        let state_clone = Arc::clone(state);
        module.set_native_fn("clear", move |id: &str| {
            if let Ok(mut s) = state_clone.write() {
                s.clear(id);
            }
            Ok(())
        });
    }

    engine.register_static_module("hud", module.into());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::HudElement;

    #[test]
    fn rhai_set_text_upserts() {
        let state = Arc::new(RwLock::new(HudState::default()));
        let mut engine = Engine::new();
        register_hud_api(&mut engine, &state);

        engine
            .run(r#"hud::set_text("score", "Score: 0", 10.0, 10.0, 16.0)"#)
            .expect("script runs");
        engine
            .run(r#"hud::set_text("score", "Score: 5", 10.0, 10.0, 16.0)"#)
            .expect("script runs");

        let s = state.read().unwrap();
        assert_eq!(s.elements.len(), 1);
        match &s.elements[0] {
            HudElement::Text(t) => assert_eq!(t.text, "Score: 5"),
            _ => panic!("expected text element"),
        }
    }

    #[test]
    fn rhai_clear_removes() {
        let state = Arc::new(RwLock::new(HudState::default()));
        let mut engine = Engine::new();
        register_hud_api(&mut engine, &state);

        engine
            .run(r#"hud::set_text("hp", "HP: 100", 0.0, 0.0, 14.0)"#)
            .expect("script runs");
        engine.run(r#"hud::clear("hp")"#).expect("script runs");

        let s = state.read().unwrap();
        assert!(s.elements.is_empty());
    }
}
