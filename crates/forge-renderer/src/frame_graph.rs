//! Shared renderer frame-graph layout.

use forge_core::ForgeResult;
use forge_render_backend::{TextureFormat, TextureUsages};
use forge_render_graph::{
    CompiledRenderGraph, RenderGraphBuilder, ResourceHandle, TextureDesc, compile,
};

use crate::renderer::{RenderConfig, RendererHdrFormat, RendererPipelineMode, RendererSettings};

/// Resource handles for the shared renderer's logical frame graph.
#[derive(Debug, Clone, Copy, Default)]
pub struct RendererFrameGraphHandles {
    pub backbuffer: Option<ResourceHandle>,
    pub depth: Option<ResourceHandle>,
    pub shadow_map: Option<ResourceHandle>,
    pub gbuffer_albedo: Option<ResourceHandle>,
    pub gbuffer_normal: Option<ResourceHandle>,
    pub gbuffer_material: Option<ResourceHandle>,
    pub motion_vectors: Option<ResourceHandle>,
    pub lighting: Option<ResourceHandle>,
    pub indirect_diffuse: Option<ResourceHandle>,
    pub reflections: Option<ResourceHandle>,
    pub history_output: Option<ResourceHandle>,
}

/// Compiled frame-graph plus the handles needed by the renderer.
#[derive(Debug)]
pub struct RendererFrameGraph {
    pub compiled: CompiledRenderGraph,
    pub handles: RendererFrameGraphHandles,
}

impl RendererFrameGraph {
    /// Returns the pass labels of the compiled graph in execution order.
    pub fn pass_labels(&self) -> Vec<&str> {
        self.compiled.pass_labels()
    }
}

fn hdr_format(format: RendererHdrFormat) -> TextureFormat {
    match format {
        RendererHdrFormat::Rgba16Float => TextureFormat::Rgba16Float,
        RendererHdrFormat::Rgba32Float => TextureFormat::Rgba32Float,
    }
}

fn color_target(label: &str, width: u32, height: u32, format: TextureFormat) -> TextureDesc {
    TextureDesc {
        label: label.to_string(),
        width,
        height,
        format,
        usage: TextureUsages::RENDER_ATTACHMENT
            | TextureUsages::TEXTURE_BINDING
            | TextureUsages::STORAGE_BINDING,
        ..Default::default()
    }
}

fn depth_target(label: &str, width: u32, height: u32) -> TextureDesc {
    TextureDesc {
        label: label.to_string(),
        width,
        height,
        format: TextureFormat::Depth32Float,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
        ..Default::default()
    }
}

/// Build the shared logical frame graph for the current renderer settings.
pub fn build_renderer_frame_graph(
    render_config: &RenderConfig,
    settings: &RendererSettings,
) -> ForgeResult<RendererFrameGraph> {
    let width = render_config.width.max(1);
    let height = render_config.height.max(1);
    let hdr = hdr_format(render_config.hdr_format);

    let mut builder = RenderGraphBuilder::new();
    let backbuffer = builder.import_texture("backbuffer");
    let mut handles = RendererFrameGraphHandles {
        backbuffer: Some(backbuffer),
        ..Default::default()
    };

    if render_config.shadows_enabled {
        let mut shadow_pass = builder.add_pass("shadow_depth");
        handles.shadow_map = Some(shadow_pass.create_texture(depth_target(
            "shadow_map",
            settings.shadow.resolution,
            settings.shadow.resolution,
        )));
    }

    let lighting_input = match render_config.pipeline_mode {
        RendererPipelineMode::HybridDeferred => {
            let mut depth_prepass = builder.add_pass("depth_prepass");
            handles.depth =
                Some(depth_prepass.create_texture(depth_target("depth", width, height)));

            let mut gbuffer = builder.add_pass("gbuffer");
            if let Some(depth) = handles.depth {
                gbuffer.read_write(depth);
            }
            handles.gbuffer_albedo =
                Some(gbuffer.create_texture(color_target("gbuffer_albedo", width, height, hdr)));
            handles.gbuffer_normal = Some(gbuffer.create_texture(color_target(
                "gbuffer_normal",
                width,
                height,
                TextureFormat::Rg16Float,
            )));
            handles.gbuffer_material = Some(gbuffer.create_texture(color_target(
                "gbuffer_material",
                width,
                height,
                TextureFormat::Rg16Float,
            )));
            handles.motion_vectors = Some(gbuffer.create_texture(color_target(
                "motion_vectors",
                width,
                height,
                TextureFormat::Rg16Float,
            )));

            let mut lighting = builder.add_pass("lighting");
            lighting.read(handles.depth.expect("depth target should exist"));
            lighting.read(handles.gbuffer_albedo.expect("gbuffer albedo should exist"));
            lighting.read(handles.gbuffer_normal.expect("gbuffer normal should exist"));
            lighting.read(
                handles
                    .gbuffer_material
                    .expect("gbuffer material should exist"),
            );
            if let Some(shadow_map) = handles.shadow_map {
                lighting.read(shadow_map);
            }
            let lighting_target =
                lighting.create_texture(color_target("lighting", width, height, hdr));
            handles.lighting = Some(lighting_target);
            lighting_target
        }
        RendererPipelineMode::Forward => {
            let mut forward = builder.add_pass("forward_scene");
            if let Some(shadow_map) = handles.shadow_map {
                forward.read(shadow_map);
            }
            let lighting_target =
                forward.create_texture(color_target("lighting", width, height, hdr));
            handles.lighting = Some(lighting_target);
            lighting_target
        }
    };

    let mut present_input = lighting_input;

    if settings.global_illumination.enabled {
        let mut gi = builder.add_pass("global_illumination");
        gi.read(lighting_input);
        if let Some(depth) = handles.depth {
            gi.read(depth);
        }
        if let Some(gbuffer_normal) = handles.gbuffer_normal {
            gi.read(gbuffer_normal);
        }
        handles.indirect_diffuse =
            Some(gi.create_texture(color_target("indirect_diffuse", width, height, hdr)));
        present_input = handles
            .indirect_diffuse
            .expect("indirect diffuse should exist");
    }

    if settings.reflections.enabled {
        let mut reflections = builder.add_pass("reflections");
        reflections.read(present_input);
        if let Some(depth) = handles.depth {
            reflections.read(depth);
        }
        if let Some(gbuffer_normal) = handles.gbuffer_normal {
            reflections.read(gbuffer_normal);
        }
        handles.reflections =
            Some(reflections.create_texture(color_target("reflections", width, height, hdr)));
        present_input = handles.reflections.expect("reflections should exist");
    }

    if settings.post_process.taa.enabled
        || settings.global_illumination.enabled
        || settings.reflections.enabled
    {
        let mut history_resolve = builder.add_pass("history_resolve");
        history_resolve.read(present_input);
        if let Some(motion_vectors) = handles.motion_vectors {
            history_resolve.read(motion_vectors);
        }
        handles.history_output = Some(history_resolve.create_texture(color_target(
            "history_output",
            width,
            height,
            hdr,
        )));
        present_input = handles.history_output.expect("history output should exist");
    }

    let mut present = builder.add_pass("present");
    present.read(present_input);
    present.write(backbuffer);
    present.has_side_effects();

    Ok(RendererFrameGraph {
        compiled: compile(builder)?,
        handles,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::{
        GlobalIlluminationConfig, ReflectionConfig, RenderConfig, RendererSettings,
    };

    #[test]
    fn default_graph_uses_hybrid_deferred_layout() {
        let graph =
            build_renderer_frame_graph(&RenderConfig::default(), &RendererSettings::default())
                .expect("graph should compile");
        assert_eq!(
            graph.pass_labels(),
            vec![
                "shadow_depth",
                "depth_prepass",
                "gbuffer",
                "lighting",
                "present"
            ]
        );
        assert!(graph.handles.gbuffer_albedo.is_some());
        assert!(graph.handles.motion_vectors.is_some());
    }

    #[test]
    fn optional_gi_reflection_and_history_passes_are_added() {
        let mut settings = RendererSettings::default();
        settings.global_illumination = GlobalIlluminationConfig {
            enabled: true,
            ..Default::default()
        };
        settings.reflections = ReflectionConfig {
            enabled: true,
            ..Default::default()
        };
        settings.post_process.taa.enabled = true;

        let graph = build_renderer_frame_graph(&RenderConfig::default(), &settings)
            .expect("graph should compile");
        assert_eq!(
            graph.pass_labels(),
            vec![
                "shadow_depth",
                "depth_prepass",
                "gbuffer",
                "lighting",
                "global_illumination",
                "reflections",
                "history_resolve",
                "present",
            ]
        );
        assert!(graph.handles.indirect_diffuse.is_some());
        assert!(graph.handles.reflections.is_some());
        assert!(graph.handles.history_output.is_some());
    }

    #[test]
    fn forward_mode_skips_gbuffer_pass() {
        let mut config = RenderConfig::default();
        config.pipeline_mode = RendererPipelineMode::Forward;

        let graph = build_renderer_frame_graph(&config, &RendererSettings::default())
            .expect("graph should compile");
        assert_eq!(
            graph.pass_labels(),
            vec!["shadow_depth", "forward_scene", "present"]
        );
        assert!(graph.handles.gbuffer_albedo.is_none());
    }
}
