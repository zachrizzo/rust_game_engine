//! Shared test component types and helpers for the ECS crate.
//!
//! These dummy components avoid re-defining Position, Velocity, Health,
//! Marker, and Name in every test module that needs them.

use crate::component::Component;

#[derive(Debug, PartialEq, Clone)]
pub(crate) struct Position {
    pub x: f32,
    pub y: f32,
}
impl Component for Position {}

#[derive(Debug, PartialEq, Clone)]
pub(crate) struct Velocity {
    pub dx: f32,
    pub dy: f32,
}
impl Component for Velocity {}

#[derive(Debug, PartialEq)]
pub(crate) struct Health(pub u32);
impl Component for Health {}

#[derive(Debug, PartialEq)]
pub(crate) struct Marker;
impl Component for Marker {}

#[derive(Debug, PartialEq)]
pub(crate) struct Name(pub String);
impl Component for Name {}
