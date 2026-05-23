//! Genre-agnostic gameplay primitives.
//!
//! Components and systems usable by FPS, third-person, RTS, survival, city-builder,
//! or tower-defense games. This crate contains no rendering code — just the data
//! model and pure-ECS systems for:
//!
//! - [`controllers`] — genre-specific character controllers (FPS, TPS, RTS stubs).
//! - [`faction`] — teams and stance relations.
//! - [`health`] — HP, damage events, death.
//! - [`selection`] — entity selection state and set resource.
//! - [`command`] — orders and per-entity command queue.
//! - [`combat`] — attack component, target acquisition, damage application.
//! - [`economy`] — resource wallets, harvestable nodes, producers / recipes.
//! - [`interaction`] — semantic player intent, interactables, and interaction events.

pub mod combat;
pub mod command;
pub mod controllers;
pub mod economy;
pub mod faction;
pub mod health;
pub mod interaction;
pub mod selection;

pub use combat::{Attack, DamageEvent};
pub use command::{BuildRequest, CommandQueue, Order};
pub use economy::{Producer, ProductionRecipe, ResourceKind, ResourceNode, ResourceWallet};
pub use faction::{Faction, FactionTable, Stance};
pub use health::Health;
pub use interaction::{
    Interactable, InteractionActor, InteractionEvent, InteractionKind, InteractionTarget,
    Interactor, PlayerIntent, clear_player_intent_system, init_interaction_system,
    interaction_dispatch_system, interaction_target_system,
};
pub use selection::{Selectable, Selected, SelectionSet};
