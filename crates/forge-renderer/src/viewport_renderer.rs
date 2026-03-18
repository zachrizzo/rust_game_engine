//! Shared viewport renderer ownership for editor/runtime hosts.

use forge_core::ForgeResult;
use serde::{Deserialize, Serialize};

use crate::{
    OffscreenTarget, RendererFrameGraph, RendererSettings, RenderConfig, build_renderer_frame_graph,
};

/// Presentation mode for the shared viewport renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RendererViewportMode {
    TextureBacked,
    SurfaceBacked,
}

impl Default for RendererViewportMode {
    fn default() -> Self {
        Self::TextureBacked
    }
}

/// Host-facing description of the viewport renderer output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RendererViewportOutput {
    TextureBacked { width: u32, height: u32 },
    SurfaceBacked { width: u32, height: u32 },
}

/// Renderer-owned viewport state and frame-graph compilation entrypoint.
pub struct ViewportRenderer {
    mode: RendererViewportMode,
    offscreen: OffscreenTarget,
    frame_graph: Option<RendererFrameGraph>,
}

impl ViewportRenderer {
    pub fn new(
        device: &wgpu::Device,
        mode: RendererViewportMode,
        width: u32,
        height: u32,
    ) -> Self {
        Self {
            mode,
            offscreen: OffscreenTarget::new(device, width, height),
            frame_graph: None,
        }
    }

    pub fn mode(&self) -> RendererViewportMode {
        self.mode
    }

    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        self.offscreen.resize(device, width, height);
    }

    pub fn compile_frame_graph(
        &mut self,
        render_config: &RenderConfig,
        settings: &RendererSettings,
    ) -> ForgeResult<&RendererFrameGraph> {
        self.frame_graph = Some(build_renderer_frame_graph(render_config, settings)?);
        Ok(self
            .frame_graph
            .as_ref()
            .expect("frame graph should exist after successful compilation"))
    }

    pub fn frame_graph(&self) -> Option<&RendererFrameGraph> {
        self.frame_graph.as_ref()
    }

    pub fn offscreen(&self) -> &OffscreenTarget {
        &self.offscreen
    }

    pub fn texture_view(&self) -> Option<&wgpu::TextureView> {
        match self.mode {
            RendererViewportMode::TextureBacked => Some(self.offscreen.color_view()),
            RendererViewportMode::SurfaceBacked => None,
        }
    }

    pub fn output(&self) -> RendererViewportOutput {
        let (width, height) = self.offscreen.size();
        match self.mode {
            RendererViewportMode::TextureBacked => {
                RendererViewportOutput::TextureBacked { width, height }
            }
            RendererViewportMode::SurfaceBacked => {
                RendererViewportOutput::SurfaceBacked { width, height }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_mode_serde_roundtrip() {
        let mode = RendererViewportMode::SurfaceBacked;
        let json = serde_json::to_string(&mode).expect("serialize mode");
        let restored: RendererViewportMode =
            serde_json::from_str(&json).expect("deserialize mode");
        assert_eq!(mode, restored);
    }

    #[test]
    fn viewport_output_serde_roundtrip() {
        let output = RendererViewportOutput::TextureBacked {
            width: 1280,
            height: 720,
        };
        let json = serde_json::to_string(&output).expect("serialize output");
        let restored: RendererViewportOutput =
            serde_json::from_str(&json).expect("deserialize output");
        assert_eq!(output, restored);
    }
}
