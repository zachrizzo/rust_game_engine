//! Forge Engine in-game HUD runtime.
//!
//! # Overview
//! This crate provides a lightweight HUD (Heads-Up Display) system built on
//! top of [egui](https://github.com/emilk/egui). It is intentionally decoupled
//! from `forge-renderer` — it exposes a single painter function and lets the
//! consuming game/editor loop call it at the right moment.
//!
//! # Integration
//! 1. Insert a [`HudState`] resource into your ECS world.
//! 2. Each frame, after the world render, call [`render_hud`] with your active
//!    `egui::Context` and a reference to the resource.
//!
//! ```rust,ignore
//! use forge_ui::{HudState, render_hud};
//!
//! // Set up once:
//! world.insert_resource(HudState::default());
//!
//! // Per-frame render loop:
//! if let Some(state) = world.resource::<HudState>() {
//!     render_hud(&egui_ctx, state);
//! }
//! ```
//!
//! # Rhai scripting
//! Use [`register_hud_api`] to expose `hud::set_text`, `hud::set_bar`, and
//! `hud::clear` to Rhai scripts.
//!
//! # MCP tool
//! The `forge-mcp` crate exposes a `forge_set_hud` tool that replaces the
//! entire `HudState` element list via the engine bridge.

pub mod hud;
pub mod rhai_api;
pub mod widgets;

// Re-export the most frequently used public items.
pub use hud::{Crosshair, HudBar, HudElement, HudImage, HudState, HudText, UiScale};
pub use rhai_api::register_hud_api;
pub use widgets::render_hud;
