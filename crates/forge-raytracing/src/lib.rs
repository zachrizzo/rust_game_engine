//! Forge Engine ray-tracing orchestration contracts.

use forge_render_backend::RayTracingCapabilities;
use serde::{Deserialize, Serialize};

/// Runtime path chosen for a tracing pass.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum RayTracingPath {
    ScreenSpace,
    Software,
    Hardware,
}

/// Per-frame tracing workload summary from the renderer.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TraceSceneStats {
    pub mesh_instances: u32,
    pub terrain_fields: u32,
    pub surface_cards: u32,
    pub radiance_clipmap_count: u32,
}

/// Runtime policy for hybrid tracing selection.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct HybridRayTracingConfig {
    pub allow_screen_space: bool,
    pub allow_software: bool,
    pub allow_hardware: bool,
    pub prefer_hardware: bool,
}

impl Default for HybridRayTracingConfig {
    fn default() -> Self {
        Self {
            allow_screen_space: true,
            allow_software: true,
            allow_hardware: true,
            prefer_hardware: true,
        }
    }
}

/// One renderer request to choose a tracing path for the current frame.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RayTracingFrameRequest {
    pub requires_hit_lighting: bool,
    pub requires_long_range_traces: bool,
    pub scene: TraceSceneStats,
}

/// Final per-frame plan selected by the RT orchestrator.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RayTracingFramePlan {
    pub path: RayTracingPath,
    pub use_screen_traces: bool,
    pub use_surface_cache: bool,
    pub use_radiance_cache: bool,
}

/// Stateless runtime path chooser for hybrid tracing.
#[derive(Debug, Default)]
pub struct RayTracingOrchestrator;

impl RayTracingOrchestrator {
    /// Choose the best tracing path for the current frame and backend.
    pub fn plan_frame(
        &self,
        config: &HybridRayTracingConfig,
        capabilities: &RayTracingCapabilities,
        request: &RayTracingFrameRequest,
    ) -> RayTracingFramePlan {
        let hardware_allowed =
            config.allow_hardware && capabilities.supported && capabilities.prefers_hardware;

        if hardware_allowed && config.prefer_hardware && request.requires_long_range_traces {
            return RayTracingFramePlan {
                path: RayTracingPath::Hardware,
                use_screen_traces: config.allow_screen_space,
                use_surface_cache: true,
                use_radiance_cache: true,
            };
        }

        if config.allow_software {
            return RayTracingFramePlan {
                path: RayTracingPath::Software,
                use_screen_traces: config.allow_screen_space,
                use_surface_cache: request.scene.surface_cards > 0,
                use_radiance_cache: request.scene.radiance_clipmap_count > 0,
            };
        }

        RayTracingFramePlan {
            path: RayTracingPath::ScreenSpace,
            use_screen_traces: true,
            use_surface_cache: false,
            use_radiance_cache: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_hardware_when_supported_and_requested() {
        let orchestrator = RayTracingOrchestrator;
        let config = HybridRayTracingConfig::default();
        let capabilities = RayTracingCapabilities {
            supported: true,
            max_recursion_depth: 2,
            max_geometries_per_blas: 1_024,
            prefers_hardware: true,
        };
        let request = RayTracingFrameRequest {
            requires_hit_lighting: true,
            requires_long_range_traces: true,
            scene: TraceSceneStats {
                mesh_instances: 32,
                terrain_fields: 4,
                surface_cards: 128,
                radiance_clipmap_count: 3,
            },
        };

        let plan = orchestrator.plan_frame(&config, &capabilities, &request);
        assert_eq!(plan.path, RayTracingPath::Hardware);
        assert!(plan.use_surface_cache);
        assert!(plan.use_radiance_cache);
    }

    #[test]
    fn falls_back_to_software_when_hardware_is_unavailable() {
        let orchestrator = RayTracingOrchestrator;
        let config = HybridRayTracingConfig::default();
        let request = RayTracingFrameRequest {
            requires_hit_lighting: true,
            requires_long_range_traces: true,
            scene: TraceSceneStats {
                mesh_instances: 1,
                terrain_fields: 1,
                surface_cards: 16,
                radiance_clipmap_count: 2,
            },
        };

        let plan = orchestrator.plan_frame(
            &config,
            &RayTracingCapabilities::unsupported(),
            &request,
        );
        assert_eq!(plan.path, RayTracingPath::Software);
        assert!(plan.use_surface_cache);
    }

    #[test]
    fn uses_screen_space_when_only_screen_traces_are_allowed() {
        let orchestrator = RayTracingOrchestrator;
        let config = HybridRayTracingConfig {
            allow_screen_space: true,
            allow_software: false,
            allow_hardware: false,
            prefer_hardware: false,
        };
        let request = RayTracingFrameRequest {
            requires_hit_lighting: false,
            requires_long_range_traces: false,
            scene: TraceSceneStats::default(),
        };

        let plan = orchestrator.plan_frame(
            &config,
            &RayTracingCapabilities::unsupported(),
            &request,
        );
        assert_eq!(plan.path, RayTracingPath::ScreenSpace);
        assert!(plan.use_screen_traces);
        assert!(!plan.use_surface_cache);
    }
}
