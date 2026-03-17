//! Forge Engine post-processing stack.
//!
//! This crate provides configuration types and shader assets for the HDR
//! post-processing pipeline:
//!
//! - **GTAO** – Ground Truth Ambient Occlusion (horizon-based)
//! - **Bloom** – Bright-pass extraction with dual-Kawase blur
//! - **Tone mapping** – ACES Filmic, Reinhard, AgX, or identity
//! - **SSR** – Screen-Space Reflections via Hi-Z ray marching

pub mod bloom;
pub mod config;
pub mod gtao;
pub mod ibl;
pub mod ssr;
pub mod taa;
pub mod tonemap;
pub mod volumetric_fog;

pub use bloom::BloomConfig;
pub use config::PostProcessConfig;
pub use gtao::{multi_bounce_ao, GtaoConfig};
pub use ibl::IblConfig;
pub use ssr::SsrConfig;
pub use taa::TaaConfig;
pub use tonemap::{ToneMapConfig, ToneMapOperator};
pub use volumetric_fog::VolumetricFogConfig;
