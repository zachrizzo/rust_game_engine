//! Forge Engine Editor — 3D viewport + egui panels.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use clap::Parser;
use egui::{Align2, Color32, FontId, Id, LayerId, Order, Pos2, Rect, Stroke, ViewportId};
use egui_wgpu::wgpu;
use forge_core::ForgeProject;
use forge_ecs::{Entity, QueryState, World};
use forge_editor::{EditorApp, HotReloadEvent, HotReloadState, TransformCommand};
use forge_math::Transform;
use forge_physics::{CharacterController, GameModeConfig};
use forge_renderer::{
    DirectionalLight, EditorCamera, GameCameraMode, GameCameraState, GizmoAxis, GizmoMode,
    GizmoState, GpuLight, LightBufferData, MAX_LIGHTS, MaterialDesc, MeshRenderer, PointLight,
    SpotLight, build_material_data, extract_ambient_light, pick_entity,
};
use forge_scene::spawner::EntityName;
use wgpu::util::DeviceExt;
use winit::application::ApplicationHandler;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowAttributes, WindowId};

// ---------------------------------------------------------------------------
// Multi-viewport (multi-window) support
// ---------------------------------------------------------------------------

/// Shared recovery helper for the viewport mutex.
///
/// A poisoned mutex means another thread panicked while holding the lock.
/// Silently recovering hides real bugs in tear-down / child-renderer paths;
/// this logs `error!` so the occurrence is visible before we walk over
/// potentially inconsistent state.
#[cold]
fn recover_viewport_poison<T>(err: std::sync::PoisonError<T>) -> T {
    tracing::error!(
        "viewport_shared mutex was poisoned; another thread panicked while holding it. \
         Recovering inner state — GPU/child-window invariants may be violated."
    );
    err.into_inner()
}

// Thread-local storage for the ActiveEventLoop reference.  We set this at the
// start of `window_event` / `about_to_wait` and clear it afterward so the
// immediate-viewport renderer callback can create OS windows on demand.
thread_local! {
    static ACTIVE_EVENT_LOOP: RefCell<Option<*const ActiveEventLoop>> = const { RefCell::new(None) };
}

/// Per-child-viewport GPU + egui state.
struct ChildViewport {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    egui_state: egui_winit::State,
    egui_renderer: egui_wgpu::Renderer,
}

/// Shared state that the immediate-viewport renderer callback can access.
/// Protected by a Mutex so the `Fn` callback can borrow it.
/// Fields are `Option` because they cannot be populated until `resumed()`.
struct ViewportSharedState {
    /// wgpu device (shared with main window).
    device: Option<Arc<wgpu::Device>>,
    /// wgpu queue (shared with main window).
    queue: Option<Arc<wgpu::Queue>>,
    /// wgpu instance — needed to create surfaces for new windows.
    instance: Option<Arc<wgpu::Instance>>,
    /// Surface format used by all viewports (same as main window).
    surface_format: wgpu::TextureFormat,
    /// All child viewports keyed by egui ViewportId.
    children: HashMap<ViewportId, ChildViewport>,
    /// Reverse map: winit WindowId -> egui ViewportId.
    window_to_viewport: HashMap<WindowId, ViewportId>,
}

impl ViewportSharedState {
    /// Get or create the child viewport for the given `ViewportId`.
    /// Returns `true` if the viewport already existed or was successfully created.
    fn ensure_child(
        &mut self,
        viewport_id: ViewportId,
        builder: &egui::ViewportBuilder,
        egui_ctx: &egui::Context,
    ) -> bool {
        if self.children.contains_key(&viewport_id) {
            return true;
        }

        let (Some(device), Some(instance)) = (&self.device, &self.instance) else {
            return false;
        };
        let device = device.clone();
        let instance = instance.clone();
        let fmt = self.surface_format;

        // We need the ActiveEventLoop to create the OS window.
        let created = ACTIVE_EVENT_LOOP.with(|el_cell| {
            let el_ptr = el_cell.borrow();
            let Some(el_ptr) = *el_ptr else {
                return false;
            };
            // SAFETY: The pointer is valid for the duration of the event-loop callback
            // that set it. We only read it here, synchronously, and clear it at the
            // end of the callback that set it.
            let el: &ActiveEventLoop = unsafe { &*el_ptr };

            let title = builder.title.as_deref().unwrap_or("Forge Editor");
            let inner_size = builder.inner_size.unwrap_or(egui::vec2(800.0, 600.0));
            let mut attrs = WindowAttributes::default()
                .with_title(title)
                .with_inner_size(winit::dpi::LogicalSize::new(
                    inner_size.x as f64,
                    inner_size.y as f64,
                ));
            if builder.resizable != Some(false) {
                attrs = attrs.with_resizable(true);
            }

            let Ok(window) = el.create_window(attrs) else {
                return false;
            };
            let window = Arc::new(window);
            let win_id = window.id();

            // Create wgpu surface for this window.
            let Ok(surface) = instance.create_surface(window.clone()) else {
                return false;
            };
            let sz = window.inner_size();
            let surface_config = wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format: fmt,
                width: sz.width.max(1),
                height: sz.height.max(1),
                present_mode: wgpu::PresentMode::AutoVsync,
                alpha_mode: wgpu::CompositeAlphaMode::Auto,
                view_formats: vec![],
                desired_maximum_frame_latency: 2,
            };
            surface.configure(&device, &surface_config);

            let egui_state = egui_winit::State::new(
                egui_ctx.clone(),
                viewport_id,
                &window,
                Some(window.scale_factor() as f32),
                None,
                Some(2048),
            );
            let mut egui_renderer =
                egui_wgpu::Renderer::new(&device, fmt, egui_wgpu::RendererOptions::default());

            // Upload the current font atlas texture so the child renderer can
            // render text. Without this, the renderer panics with "texture not
            // allocated" because the font atlas was uploaded to the main
            // renderer on a previous frame but this renderer is brand new.
            let font_image = egui_ctx.fonts(|fonts| fonts.image());
            egui_renderer.update_texture(
                &device,
                self.queue.as_ref().unwrap(),
                egui::TextureId::default(),
                &egui::epaint::ImageDelta::full(font_image, egui::TextureOptions::LINEAR),
            );

            self.children.insert(
                viewport_id,
                ChildViewport {
                    window,
                    surface,
                    surface_config,
                    egui_state,
                    egui_renderer,
                },
            );
            self.window_to_viewport.insert(win_id, viewport_id);
            true
        });
        created
    }

    /// Paint a child viewport with already-tessellated primitives.
    fn paint_child_tessellated(
        &mut self,
        viewport_id: ViewportId,
        primitives: &[egui::epaint::ClippedPrimitive],
        textures_delta: &egui::TexturesDelta,
        pixels_per_point: f32,
    ) {
        let (Some(device), Some(queue)) = (&self.device, &self.queue) else {
            return;
        };
        let Some(child) = self.children.get_mut(&viewport_id) else {
            return;
        };

        // Update textures.
        for (id, delta) in &textures_delta.set {
            child
                .egui_renderer
                .update_texture(device, queue, *id, delta);
        }

        let screen_descriptor = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [child.surface_config.width, child.surface_config.height],
            pixels_per_point,
        };

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("child_viewport_encoder"),
        });

        child.egui_renderer.update_buffers(
            device,
            queue,
            &mut encoder,
            primitives,
            &screen_descriptor,
        );

        let surface_texture = match child.surface.get_current_texture() {
            Ok(t) => t,
            Err(_) => return,
        };
        let view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        {
            let render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("child_viewport_egui_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.12,
                            g: 0.12,
                            b: 0.14,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                ..Default::default()
            });
            let mut render_pass = render_pass.forget_lifetime();
            child
                .egui_renderer
                .render(&mut render_pass, primitives, &screen_descriptor);
        }

        queue.submit(std::iter::once(encoder.finish()));
        surface_texture.present();

        // Free textures.
        for id in &textures_delta.free {
            child.egui_renderer.free_texture(id);
        }
    }

    /// Remove a child viewport and destroy its resources.
    fn remove_child(&mut self, viewport_id: ViewportId) {
        if let Some(child) = self.children.remove(&viewport_id) {
            let win_id = child.window.id();
            self.window_to_viewport.remove(&win_id);
        }
    }
}

#[derive(Parser, Debug)]
#[command(
    name = "forge-editor",
    about = "Forge Engine Editor — 3D viewport + egui panels",
    version
)]
struct Cli {
    /// Project root to use for hot-reload and editor file dialogs.
    #[arg(short, long, default_value = ".")]
    project: PathBuf,
}

fn open_in_new_window(path: &Path) -> std::io::Result<()> {
    let status = open_command(path)?.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!(
            "launcher exited with status {status}"
        )))
    }
}

/// Build the platform-appropriate command to open a file in a new window.
/// For text/script files that have no default app, falls back to a text editor.
fn open_command(path: &Path) -> std::io::Result<Command> {
    #[cfg(target_os = "macos")]
    {
        // For script/text files that macOS may not know how to open,
        // use a text editor directly.
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let use_text_editor = matches!(
            ext.as_str(),
            "rhai" | "ron" | "txt" | "toml" | "yaml" | "yml" | "json" | "md" | "cfg"
        );

        if use_text_editor {
            // Try $EDITOR, then VS Code, then TextEdit as fallback
            if let Ok(editor) = std::env::var("EDITOR") {
                let mut cmd = Command::new(editor);
                cmd.arg(path);
                return Ok(cmd);
            }
            // Try VS Code
            let mut cmd = Command::new("open");
            cmd.arg("-a").arg("Visual Studio Code").arg(path);
            return Ok(cmd);
        }

        let mut cmd = Command::new("open");
        cmd.arg("-n").arg(path);
        Ok(cmd)
    }

    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "start", ""]).arg(path);
        Ok(cmd)
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let mut cmd = Command::new("xdg-open");
        cmd.arg(path);
        Ok(cmd)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
    {
        let _ = path;
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "opening files in a new window is not supported on this platform",
        ))
    }
}

// Shadow depth-only shader: renders scene from light's perspective
const SHADOW_SHADER: &str = r#"
struct LightUniforms {
    light_view_proj: mat4x4<f32>,
};
struct ObjectUniforms {
    model: mat4x4<f32>,
    normal_matrix: mat4x4<f32>,
    base_color: vec4<f32>,
    material_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> light: LightUniforms;
@group(1) @binding(0) var<uniform> object: ObjectUniforms;

@vertex
fn vs_shadow(@location(0) position: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) color: vec3<f32>, @location(4) material_id: u32) -> @builtin(position) vec4<f32> {
    let world_pos = (object.model * vec4<f32>(position, 1.0)).xyz;
    return light.light_view_proj * vec4<f32>(world_pos, 1.0);
}
"#;

// Shared PBR WGSL code: struct definitions, BRDF functions, shadow mapping,
// Poisson disk, and multi-light storage buffer declarations. Both the standard
// PBR shader and voxel PBR shader concatenate this at the front.
const PBR_COMMON: &str = r#"
const PI: f32 = 3.14159265359;

struct FrameUniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    light_dir: vec4<f32>,
    light_color: vec4<f32>,
    ambient: vec4<f32>,
    light_view_proj: mat4x4<f32>,
};

struct ObjectUniforms {
    model: mat4x4<f32>,
    normal_matrix: mat4x4<f32>,
    base_color: vec4<f32>,
    // x = metallic, y = roughness, z = unused, w = unused
    material_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(0) @binding(1) var shadow_map: texture_depth_2d;
@group(0) @binding(2) var shadow_sampler: sampler_comparison;
@group(1) @binding(0) var<uniform> object: ObjectUniforms;

// Voxel texture arrays (group 2)
@group(2) @binding(0) var albedo_array: texture_2d_array<f32>;
@group(2) @binding(1) var normal_array: texture_2d_array<f32>;
@group(2) @binding(2) var arm_array: texture_2d_array<f32>;
@group(2) @binding(3) var material_sampler: sampler;

struct GpuMaterialData {
    color: vec4<f32>,
    metallic: f32,
    roughness: f32,
    texture_scale: f32,
    has_textures: u32,
    detail_fade_start: f32,
    detail_fade_end: f32,
    _pad0: f32,
    _pad1: f32,
};
@group(2) @binding(4) var<storage, read> materials: array<GpuMaterialData>;

// IBL textures (group 2, bindings 5-8)
@group(2) @binding(5) var irradiance_map: texture_cube<f32>;
@group(2) @binding(6) var prefiltered_map: texture_cube<f32>;
@group(2) @binding(7) var brdf_lut: texture_2d<f32>;
@group(2) @binding(8) var ibl_sampler: sampler;

// Multi-light storage buffer (group 3)
struct GpuLightData {
    position_range: vec4<f32>,
    direction_type: vec4<f32>,
    color_intensity: vec4<f32>,
    spot_params: vec4<f32>,
};

struct LightBufferHeader {
    dir_count: u32,
    point_count: u32,
    spot_count: u32,
    total_count: u32,
};

struct LightBuffer {
    header: LightBufferHeader,
    lights: array<GpuLightData>,
};

@group(3) @binding(0) var<storage, read> light_buffer: LightBuffer;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec3<f32>,
    @location(4) material_id: u32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) vert_color: vec3<f32>,
    @location(4) @interpolate(flat) material_id: u32,
};

// GGX/Trowbridge-Reitz Normal Distribution Function
fn D_GGX(NdotH: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let denom = NdotH * NdotH * (a2 - 1.0) + 1.0;
    return a2 / (PI * denom * denom);
}

// Schlick Fresnel approximation
fn F_Schlick(cosTheta: f32, F0: vec3<f32>) -> vec3<f32> {
    return F0 + (1.0 - F0) * pow(clamp(1.0 - cosTheta, 0.0, 1.0), 5.0);
}

// Smith GGX Geometry function (direct lighting)
fn G_SmithGGX(NdotV: f32, NdotL: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) / 8.0;
    let ggx1 = NdotV / (NdotV * (1.0 - k) + k);
    let ggx2 = NdotL / (NdotL * (1.0 - k) + k);
    return ggx1 * ggx2;
}

// Poisson disk samples for PCSS soft shadow sampling (16 taps)
const POISSON_16: array<vec2<f32>, 16> = array<vec2<f32>, 16>(
    vec2(-0.94201624, -0.39906216),
    vec2(0.94558609, -0.76890725),
    vec2(-0.09418410, -0.92938870),
    vec2(0.34495938, 0.29387760),
    vec2(-0.91588581, 0.45771432),
    vec2(-0.81544232, -0.87912464),
    vec2(-0.38277543, 0.27676845),
    vec2(0.97484398, 0.75648379),
    vec2(0.44323325, -0.97511554),
    vec2(0.53742981, -0.47373420),
    vec2(-0.26496911, -0.41893023),
    vec2(0.79197514, 0.19090188),
    vec2(-0.24188840, 0.99706507),
    vec2(-0.81409955, 0.91437590),
    vec2(0.19984126, 0.78641367),
    vec2(0.14383161, -0.14100790),
);

// PCSS soft shadow: 16-sample Poisson disk with distance-based filter radius.
// Shadows are sharp near contact and softer at distance from the occluder.
fn calc_shadow(world_pos: vec3<f32>, world_normal: vec3<f32>) -> f32 {
    let L = normalize(-frame.light_dir.xyz);
    let cos_theta = max(dot(world_normal, L), 0.0);
    let sin_theta = sqrt(1.0 - cos_theta * cos_theta);

    // Normal offset bias: push the sample point along the normal to prevent
    // thin geometry (tree leaves, voxel edges) from self-shadowing.
    let normal_offset = world_normal * sin_theta * 0.3;
    let biased_pos = world_pos + normal_offset;

    let light_clip = frame.light_view_proj * vec4<f32>(biased_pos, 1.0);
    let light_ndc = light_clip.xyz / light_clip.w;
    let shadow_uv = vec2<f32>(light_ndc.x * 0.5 + 0.5, -light_ndc.y * 0.5 + 0.5);
    let depth = light_ndc.z;

    if shadow_uv.x < 0.0 || shadow_uv.x > 1.0 || shadow_uv.y < 0.0 || shadow_uv.y > 1.0 {
        return 1.0;
    }

    // PCSS soft shadows: filter radius scales with depth for contact-hardening.
    // Fixed filter radius in shadow UV space — shadow softness is consistent
    // regardless of camera zoom. ~3 texels at 8192 resolution.
    let filter_radius = 0.0004;
    // Slope-scaled depth bias on top of the normal offset.
    let depth_bias = max(0.008 * (1.0 - cos_theta), 0.002);

    var shadow = 0.0;
    for (var i = 0; i < 16; i++) {
        let offset = POISSON_16[i] * filter_radius;
        shadow += textureSampleCompare(shadow_map, shadow_sampler, shadow_uv + offset, depth - depth_bias);
    }
    return max(shadow / 16.0, 0.05);
}
"#;

// Standard PBR shader entry points (concatenated after PBR_COMMON at pipeline creation).
const SHADER_ENTRY: &str = r#"
@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    let world_pos = (object.model * vec4<f32>(in.position, 1.0)).xyz;
    let world_normal = normalize((object.normal_matrix * vec4<f32>(in.normal, 0.0)).xyz);

    var out: VertexOutput;
    out.clip_position = frame.view_proj * vec4<f32>(world_pos, 1.0);
    out.world_pos = world_pos;
    out.world_normal = world_normal;
    out.uv = in.uv;
    out.vert_color = in.color;
    out.material_id = in.material_id;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let N = normalize(in.world_normal);
    let V = normalize(frame.camera_pos.xyz - in.world_pos);

    let metallic = object.material_params.x;
    let roughness = clamp(object.material_params.y, 0.04, 1.0);
    let albedo = select(object.base_color.rgb, in.vert_color, length(in.vert_color) > 0.01);

    let NdotV = max(dot(N, V), 0.001);

    // F0: dielectric = 0.04, metallic = albedo
    let F0 = mix(vec3<f32>(0.04), albedo, metallic);

    // Accumulated outgoing radiance from all lights
    var lo = vec3<f32>(0.0, 0.0, 0.0);

    // --- Directional light (from FrameUniforms, with shadow mapping) ---
    {
        let L = normalize(-frame.light_dir.xyz);
        let H = normalize(L + V);
        let NdotL = max(dot(N, L), 0.0);
        let NdotH = max(dot(N, H), 0.0);
        let HdotV = max(dot(H, V), 0.0);

        let D = D_GGX(NdotH, roughness);
        let F = F_Schlick(HdotV, F0);
        let G = G_SmithGGX(NdotV, NdotL, roughness);

        let numerator = D * G;
        let denominator = max(4.0 * NdotV * NdotL, 0.001);
        let specular_brdf = vec3<f32>(numerator / denominator) * F;

        let kD = (vec3<f32>(1.0) - F) * (1.0 - metallic);
        let diffuse_brdf = kD * albedo / PI;

        let shadow = calc_shadow(in.world_pos, N);
        let radiance = frame.light_color.rgb * frame.light_color.a;
        lo += (diffuse_brdf + specular_brdf) * radiance * NdotL * shadow;
    }

    // --- Point lights from storage buffer ---
    let dir_count = light_buffer.header.dir_count;
    let point_count = light_buffer.header.point_count;
    let spot_count = light_buffer.header.spot_count;

    for (var li: u32 = dir_count; li < dir_count + point_count; li++) {
        let light = light_buffer.lights[li];
        let light_vec = light.position_range.xyz - in.world_pos;
        let dist = length(light_vec);
        let range = light.position_range.w;
        if dist > range { continue; }

        let L = light_vec / dist;
        // Smooth distance attenuation (Unreal-style)
        let d_over_r = dist / range;
        let atten = saturate(1.0 - d_over_r * d_over_r * d_over_r * d_over_r);
        let attenuation = atten * atten * light.color_intensity.w;

        let H = normalize(L + V);
        let NdotL_p = max(dot(N, L), 0.0);
        let NdotH_p = max(dot(N, H), 0.0);
        let HdotV_p = max(dot(H, V), 0.0);

        let D_p = D_GGX(NdotH_p, roughness);
        let F_p = F_Schlick(HdotV_p, F0);
        let G_p = G_SmithGGX(NdotV, NdotL_p, roughness);
        let spec_p = vec3<f32>(D_p * G_p / max(4.0 * NdotV * NdotL_p, 0.001)) * F_p;
        let kD_p = (vec3<f32>(1.0) - F_p) * (1.0 - metallic);

        lo += (kD_p * albedo / PI + spec_p) * light.color_intensity.rgb * attenuation * NdotL_p;
    }

    // --- Spot lights from storage buffer ---
    for (var li: u32 = dir_count + point_count; li < dir_count + point_count + spot_count; li++) {
        let light = light_buffer.lights[li];
        let light_vec = light.position_range.xyz - in.world_pos;
        let dist = length(light_vec);
        let range = light.position_range.w;
        if dist > range { continue; }

        let L = light_vec / dist;
        let cos_angle = dot(-L, normalize(light.direction_type.xyz));
        let cone = smoothstep(light.spot_params.y, light.spot_params.x, cos_angle);
        if cone <= 0.0 { continue; }

        let d_over_r = dist / range;
        let atten = saturate(1.0 - d_over_r * d_over_r * d_over_r * d_over_r);
        let attenuation = atten * atten * cone * light.color_intensity.w;

        let H = normalize(L + V);
        let NdotL_s = max(dot(N, L), 0.0);
        let NdotH_s = max(dot(N, H), 0.0);
        let HdotV_s = max(dot(H, V), 0.0);

        let D_s = D_GGX(NdotH_s, roughness);
        let F_s = F_Schlick(HdotV_s, F0);
        let G_s = G_SmithGGX(NdotV, NdotL_s, roughness);
        let spec_s = vec3<f32>(D_s * G_s / max(4.0 * NdotV * NdotL_s, 0.001)) * F_s;
        let kD_s = (vec3<f32>(1.0) - F_s) * (1.0 - metallic);

        lo += (kD_s * albedo / PI + spec_s) * light.color_intensity.rgb * attenuation * NdotL_s;
    }

    // Ambient (not affected by shadow) — Fresnel-weighted for energy conservation
    let kD_amb = (vec3<f32>(1.0) - F_Schlick(NdotV, F0)) * (1.0 - metallic);
    let ambient_term = kD_amb * frame.ambient.rgb * frame.ambient.a * albedo;

    var color = ambient_term + lo;

    // Fog: fade distant objects toward ambient-tinted sky color
    let dist = length(frame.camera_pos.xyz - in.world_pos);
    let fog_factor = 1.0 - exp(-dist * 0.005);
    let fog_color = frame.ambient.xyz * 0.6 + frame.light_color.xyz * frame.light_color.w * 0.12;
    color = mix(color, fog_color, clamp(fog_factor, 0.0, 1.0));

    return vec4<f32>(color, object.base_color.a);
}
"#;

// Voxel PBR shader entry points: triplanar-mapped textures + Cook-Torrance BRDF.
// Concatenated after PBR_COMMON at pipeline creation time.
const VOXEL_SHADER_ENTRY: &str = r#"
fn triplanar_sample(
    tex: texture_2d_array<f32>,
    tex_sampler: sampler,
    world_pos: vec3<f32>,
    normal: vec3<f32>,
    layer: i32,
    scale: f32,
) -> vec4<f32> {
    let blend = pow(abs(normal), vec3(4.0));
    let b = blend / (blend.x + blend.y + blend.z + 1e-6);

    let col_x = textureSample(tex, tex_sampler, world_pos.yz * scale, layer);
    let col_y = textureSample(tex, tex_sampler, world_pos.xz * scale, layer);
    let col_z = textureSample(tex, tex_sampler, world_pos.xy * scale, layer);

    return col_x * b.x + col_y * b.y + col_z * b.z;
}

fn triplanar_normal(
    tex: texture_2d_array<f32>,
    tex_sampler: sampler,
    world_pos: vec3<f32>,
    normal: vec3<f32>,
    layer: i32,
    scale: f32,
) -> vec3<f32> {
    let blend = pow(abs(normal), vec3(4.0));
    let b = blend / (blend.x + blend.y + blend.z + 1e-6);

    let tn_x = textureSample(tex, tex_sampler, world_pos.yz * scale, layer).xyz * 2.0 - 1.0;
    let tn_y = textureSample(tex, tex_sampler, world_pos.xz * scale, layer).xyz * 2.0 - 1.0;
    let tn_z = textureSample(tex, tex_sampler, world_pos.xy * scale, layer).xyz * 2.0 - 1.0;

    let n_x = vec3(tn_x.z * sign(normal.x), tn_x.y, tn_x.x);
    let n_y = vec3(tn_y.x, tn_y.z * sign(normal.y), tn_y.y);
    let n_z = vec3(tn_z.x, tn_z.y, tn_z.z * sign(normal.z));

    return normalize(n_x * b.x + n_y * b.y + n_z * b.z);
}

fn triplanar_sample_adaptive(
    tex: texture_2d_array<f32>,
    tex_sampler: sampler,
    world_pos: vec3<f32>,
    normal: vec3<f32>,
    layer: i32,
    base_scale: f32,
    camera_dist: f32,
    fade_start: f32,
    fade_end: f32,
) -> vec4<f32> {
    let detail = triplanar_sample(tex, tex_sampler, world_pos, normal, layer, base_scale);

    if camera_dist < fade_start {
        return detail;
    }

    let coarse_scale = base_scale * 0.25;
    let coarse = triplanar_sample(tex, tex_sampler, world_pos, normal, layer, coarse_scale);

    let t = clamp((camera_dist - fade_start) / max(fade_end - fade_start, 0.001), 0.0, 1.0);
    return mix(detail, coarse, t);
}

fn triplanar_normal_adaptive(
    tex: texture_2d_array<f32>,
    tex_sampler: sampler,
    world_pos: vec3<f32>,
    normal: vec3<f32>,
    layer: i32,
    base_scale: f32,
    camera_dist: f32,
    fade_start: f32,
    fade_end: f32,
) -> vec3<f32> {
    let detail = triplanar_normal(tex, tex_sampler, world_pos, normal, layer, base_scale);

    if camera_dist < fade_start {
        return detail;
    }

    let coarse_scale = base_scale * 0.25;
    let coarse = triplanar_normal(tex, tex_sampler, world_pos, normal, layer, coarse_scale);

    let t = clamp((camera_dist - fade_start) / max(fade_end - fade_start, 0.001), 0.0, 1.0);
    return mix(detail, coarse, t);
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    let world_pos = (object.model * vec4<f32>(in.position, 1.0)).xyz;
    let world_normal = normalize((object.normal_matrix * vec4<f32>(in.normal, 0.0)).xyz);

    var out: VertexOutput;
    out.clip_position = frame.view_proj * vec4<f32>(world_pos, 1.0);
    out.world_pos = world_pos;
    out.world_normal = world_normal;
    out.uv = in.uv;
    out.vert_color = in.color;
    out.material_id = in.material_id;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let N_geom = normalize(in.world_normal);
    let V = normalize(frame.camera_pos.xyz - in.world_pos);
    let mat = materials[in.material_id];

    // --- Sample PBR textures via triplanar projection ----------------------
    let camera_dist = length(frame.camera_pos.xyz - in.world_pos);

    var albedo: vec3<f32>;
    var N: vec3<f32>;
    var metallic: f32;
    var roughness: f32;

    if (mat.has_textures & 1u) != 0u {
        albedo = triplanar_sample_adaptive(
            albedo_array, material_sampler, in.world_pos, N_geom,
            i32(in.material_id), mat.texture_scale, camera_dist,
            mat.detail_fade_start, mat.detail_fade_end
        ).rgb;
    } else {
        let vc = in.vert_color;
        albedo = select(mat.color.rgb, vc, length(vc) > 0.01);
    }

    if (mat.has_textures & 2u) != 0u {
        N = triplanar_normal_adaptive(
            normal_array, material_sampler, in.world_pos, N_geom,
            i32(in.material_id), mat.texture_scale, camera_dist,
            mat.detail_fade_start, mat.detail_fade_end
        );
    } else {
        N = N_geom;
    }

    if (mat.has_textures & 4u) != 0u {
        let arm = triplanar_sample_adaptive(
            arm_array, material_sampler, in.world_pos, N_geom,
            i32(in.material_id), mat.texture_scale, camera_dist,
            mat.detail_fade_start, mat.detail_fade_end
        );
        roughness = arm.g;
        metallic = arm.b;
    } else {
        roughness = mat.roughness;
        metallic = mat.metallic;
    }

    roughness = clamp(roughness, 0.04, 1.0);

    let NdotV = max(dot(N, V), 0.001);

    // F0: dielectric = 0.04, metallic = albedo
    let F0 = mix(vec3<f32>(0.04), albedo, metallic);

    // Accumulated outgoing radiance from all lights
    var lo = vec3<f32>(0.0, 0.0, 0.0);

    // --- Directional light (from FrameUniforms, with shadow mapping) ---
    {
        let L = normalize(-frame.light_dir.xyz);
        let H = normalize(L + V);
        let raw_NdotL = dot(N, L);
        let NdotL = max(raw_NdotL, 0.0);
        let NdotH = max(dot(N, H), 0.0);
        let HdotV = max(dot(H, V), 0.0);

        // Wrap diffuse: light bleeds to back-facing surfaces — simulates
        // subsurface scattering through thin foliage. Only applies to rough
        // (non-metallic) materials; smooth/metal surfaces use standard NdotL.
        let wrap = 0.5 * smoothstep(0.5, 0.9, roughness) * (1.0 - metallic);
        let wrapped_NdotL = max((raw_NdotL + wrap) / (1.0 + wrap), 0.0);

        let D = D_GGX(NdotH, roughness);
        let F = F_Schlick(HdotV, F0);
        let G = G_SmithGGX(NdotV, NdotL, roughness);

        let numerator = D * G;
        let denominator = max(4.0 * NdotV * NdotL, 0.001);
        let specular_brdf = vec3<f32>(numerator / denominator) * F;

        let kD = (vec3<f32>(1.0) - F) * (1.0 - metallic);
        let diffuse_brdf = kD * albedo / PI;

        let shadow = calc_shadow(in.world_pos, N_geom);
        let radiance = frame.light_color.rgb * frame.light_color.a;
        // Wrapped NdotL for diffuse, standard for specular.
        lo += (diffuse_brdf * wrapped_NdotL + specular_brdf * NdotL) * radiance * shadow;
    }

    // --- Point lights from storage buffer ---
    let dir_count = light_buffer.header.dir_count;
    let point_count = light_buffer.header.point_count;
    let spot_count = light_buffer.header.spot_count;

    for (var li: u32 = dir_count; li < dir_count + point_count; li++) {
        let light = light_buffer.lights[li];
        let light_vec = light.position_range.xyz - in.world_pos;
        let dist = length(light_vec);
        let range = light.position_range.w;
        if dist > range { continue; }

        let L = light_vec / dist;
        // Smooth distance attenuation (Unreal-style)
        let d_over_r = dist / range;
        let atten = saturate(1.0 - d_over_r * d_over_r * d_over_r * d_over_r);
        let attenuation = atten * atten * light.color_intensity.w;

        let H = normalize(L + V);
        let NdotL_p = max(dot(N, L), 0.0);
        let NdotH_p = max(dot(N, H), 0.0);
        let HdotV_p = max(dot(H, V), 0.0);

        let D_p = D_GGX(NdotH_p, roughness);
        let F_p = F_Schlick(HdotV_p, F0);
        let G_p = G_SmithGGX(NdotV, NdotL_p, roughness);
        let spec_p = vec3<f32>(D_p * G_p / max(4.0 * NdotV * NdotL_p, 0.001)) * F_p;
        let kD_p = (vec3<f32>(1.0) - F_p) * (1.0 - metallic);

        lo += (kD_p * albedo / PI + spec_p) * light.color_intensity.rgb * attenuation * NdotL_p;
    }

    // --- Spot lights from storage buffer ---
    for (var li: u32 = dir_count + point_count; li < dir_count + point_count + spot_count; li++) {
        let light = light_buffer.lights[li];
        let light_vec = light.position_range.xyz - in.world_pos;
        let dist = length(light_vec);
        let range = light.position_range.w;
        if dist > range { continue; }

        let L = light_vec / dist;
        let cos_angle = dot(-L, normalize(light.direction_type.xyz));
        let cone = smoothstep(light.spot_params.y, light.spot_params.x, cos_angle);
        if cone <= 0.0 { continue; }

        let d_over_r = dist / range;
        let atten = saturate(1.0 - d_over_r * d_over_r * d_over_r * d_over_r);
        let attenuation = atten * atten * cone * light.color_intensity.w;

        let H = normalize(L + V);
        let NdotL_s = max(dot(N, L), 0.0);
        let NdotH_s = max(dot(N, H), 0.0);
        let HdotV_s = max(dot(H, V), 0.0);

        let D_s = D_GGX(NdotH_s, roughness);
        let F_s = F_Schlick(HdotV_s, F0);
        let G_s = G_SmithGGX(NdotV, NdotL_s, roughness);
        let spec_s = vec3<f32>(D_s * G_s / max(4.0 * NdotV * NdotL_s, 0.001)) * F_s;
        let kD_s = (vec3<f32>(1.0) - F_s) * (1.0 - metallic);

        lo += (kD_s * albedo / PI + spec_s) * light.color_intensity.rgb * attenuation * NdotL_s;
    }

    // --- Ambient lighting ---------------------------------------------------
    // Use ambient.rgb * ambient.w as the intensity-scaled ambient term.
    // IBL cubemaps are placeholders, so use flat ambient as primary path.
    let ambient_intensity = frame.ambient.w;
    let kD_amb = (vec3<f32>(1.0) - F_Schlick(NdotV, F0)) * (1.0 - metallic);
    // Hemisphere tint: top-facing surfaces get sky color, bottom gets ground bounce.
    let sky_weight = dot(N, vec3<f32>(0.0, 1.0, 0.0)) * 0.5 + 0.5;
    let sky_tint = mix(vec3<f32>(0.15, 0.1, 0.05), frame.ambient.rgb, sky_weight);
    let ambient_color = kD_amb * albedo * sky_tint * ambient_intensity;

    var color = lo + ambient_color;

    // --- Fog ---------------------------------------------------------------
    let fog_dist = length(frame.camera_pos.xyz - in.world_pos);
    let fog_factor = 1.0 - exp(-fog_dist * 0.005);
    let fog_color = frame.ambient.xyz * 0.6 + frame.light_color.xyz * frame.light_color.w * 0.12;
    color = mix(color, fog_color, clamp(fog_factor, 0.0, 1.0));

    return vec4<f32>(color, 1.0);
}
"#;

// Bloom post-process shaders (fragment-based for portability)
// Pass 1: Extract bright pixels
const BLOOM_EXTRACT_SHADER: &str = r#"
struct BloomParams {
    threshold: f32,
    intensity: f32,
    texel_size_x: f32,
    texel_size_y: f32,
};

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var src_samp: sampler;
@group(0) @binding(2) var<uniform> params: BloomParams;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VsOut {
    var out: VsOut;
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    out.position = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2<f32>(uv.x, 1.0 - uv.y); // flip Y for texture sampling
    return out;
}

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

@fragment
fn fs_extract(in: VsOut) -> @location(0) vec4<f32> {
    let color = textureSample(src, src_samp, in.uv).rgb;
    let lum = luminance(color);
    let contribution = max(lum - params.threshold, 0.0);
    let bloom_color = color * (contribution / max(lum, 0.001));
    return vec4<f32>(bloom_color, 1.0);
}

// Gaussian blur (horizontal or vertical based on texel_size direction)
@fragment
fn fs_blur(in: VsOut) -> @location(0) vec4<f32> {
    let tex_offset = vec2<f32>(params.texel_size_x, params.texel_size_y);
    // 5-tap Gaussian kernel: [0.227, 0.194, 0.122, 0.054, 0.016]
    var result = textureSample(src, src_samp, in.uv).rgb * 0.227;
    result += textureSample(src, src_samp, in.uv + tex_offset * 1.0).rgb * 0.194;
    result += textureSample(src, src_samp, in.uv - tex_offset * 1.0).rgb * 0.194;
    result += textureSample(src, src_samp, in.uv + tex_offset * 2.0).rgb * 0.122;
    result += textureSample(src, src_samp, in.uv - tex_offset * 2.0).rgb * 0.122;
    result += textureSample(src, src_samp, in.uv + tex_offset * 3.0).rgb * 0.054;
    result += textureSample(src, src_samp, in.uv - tex_offset * 3.0).rgb * 0.054;
    result += textureSample(src, src_samp, in.uv + tex_offset * 4.0).rgb * 0.016;
    result += textureSample(src, src_samp, in.uv - tex_offset * 4.0).rgb * 0.016;
    return vec4<f32>(result, 1.0);
}

// Composite: add bloom on top of scene
@fragment
fn fs_composite(in: VsOut) -> @location(0) vec4<f32> {
    let scene = textureSample(src, src_samp, in.uv).rgb;
    return vec4<f32>(scene, 1.0);
}
"#;

// Bloom composite shader (needs two textures)
const BLOOM_COMPOSITE_SHADER: &str = r#"
struct BloomParams {
    threshold: f32,
    intensity: f32,
    texel_size_x: f32,
    texel_size_y: f32,
};

@group(0) @binding(0) var scene_tex: texture_2d<f32>;
@group(0) @binding(1) var scene_samp: sampler;
@group(0) @binding(2) var<uniform> params: BloomParams;
@group(0) @binding(3) var bloom_tex: texture_2d<f32>;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VsOut {
    var out: VsOut;
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    out.position = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2<f32>(uv.x, 1.0 - uv.y);
    return out;
}

@fragment
fn fs_composite(in: VsOut) -> @location(0) vec4<f32> {
    let scene = textureSample(scene_tex, scene_samp, in.uv).rgb;
    let bloom = textureSample(bloom_tex, scene_samp, in.uv).rgb;
    let result = scene + bloom * params.intensity;
    return vec4<f32>(result, 1.0);
}
"#;

// Tonemap resolve shader: reads HDR buffer, applies tonemapping, writes to LDR sRGB output
const TONEMAP_SHADER: &str = r#"
@group(0) @binding(0) var hdr_texture: texture_2d<f32>;
@group(0) @binding(1) var hdr_sampler: sampler;

struct TonemapParams {
    exposure: f32,
    gamma: f32,
    tone_op: u32,  // 0=ACES, 1=Reinhard, 2=None
    _pad: u32,
};
@group(0) @binding(2) var<uniform> params: TonemapParams;

// ACES Filmic (Narkowicz 2015)
fn aces_filmic(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3(0.0), vec3(1.0));
}

@vertex
fn vs_tonemap(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    // Fullscreen triangle
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_tonemap(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = pos.xy / vec2<f32>(textureDimensions(hdr_texture));
    var color = textureSample(hdr_texture, hdr_sampler, uv).rgb;

    // Exposure
    color = color * params.exposure;

    // Tone map
    if params.tone_op == 0u {
        color = aces_filmic(color);
    } else if params.tone_op == 1u {
        color = color / (color + vec3(1.0));  // Reinhard
    }

    return vec4<f32>(color, 1.0);
}
"#;

// TAA resolve shader: blends current frame with history using neighborhood clamping in YCoCg
const TAA_SHADER: &str = r#"
@group(0) @binding(0) var current_frame: texture_2d<f32>;
@group(0) @binding(1) var history_frame: texture_2d<f32>;
@group(0) @binding(2) var taa_sampler: sampler;

struct TaaParams {
    current_weight: f32,
    frame_index: u32,
    _pad0: u32,
    _pad1: u32,
};
@group(0) @binding(3) var<uniform> params: TaaParams;

// Convert RGB to YCoCg for better neighborhood clamping
fn rgb_to_ycocg(c: vec3<f32>) -> vec3<f32> {
    return vec3(
        0.25 * c.r + 0.5 * c.g + 0.25 * c.b,
        0.5 * c.r - 0.5 * c.b,
        -0.25 * c.r + 0.5 * c.g - 0.25 * c.b
    );
}

fn ycocg_to_rgb(c: vec3<f32>) -> vec3<f32> {
    return vec3(
        c.x + c.y - c.z,
        c.x + c.z,
        c.x - c.y - c.z
    );
}

@vertex
fn vs_taa(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_taa(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(current_frame));
    let uv = pos.xy / dims;
    let texel = vec2<i32>(pos.xy);

    let current = textureLoad(current_frame, texel, 0).rgb;
    let history = textureSample(history_frame, taa_sampler, uv).rgb;

    // Neighborhood clamping: compute min/max of 3x3 in YCoCg space
    var min_c = rgb_to_ycocg(current);
    var max_c = min_c;
    for (var dy: i32 = -1; dy <= 1; dy++) {
        for (var dx: i32 = -1; dx <= 1; dx++) {
            let s = textureLoad(current_frame, texel + vec2(dx, dy), 0).rgb;
            let ycocg = rgb_to_ycocg(s);
            min_c = min(min_c, ycocg);
            max_c = max(max_c, ycocg);
        }
    }

    // Clamp history to neighborhood to prevent ghosting
    let history_ycocg = rgb_to_ycocg(history);
    let clamped = ycocg_to_rgb(clamp(history_ycocg, min_c, max_c));

    // Blend: mix(clamped_history, current, weight)
    let result = mix(clamped, current, params.current_weight);
    return vec4(result, 1.0);
}
"#;

// FrameUniforms: 192 bytes — matches WGSL layout exactly
// view_proj:       64 bytes (mat4x4)
// camera_pos:      16 bytes (vec4)
// light_dir:       16 bytes (vec4)
// light_color:     16 bytes (vec4)
// ambient:         16 bytes (vec4)
// light_view_proj: 64 bytes (mat4x4)
#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct FrameUniforms {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    light_dir: [f32; 4],
    light_color: [f32; 4],
    ambient: [f32; 4],
    light_view_proj: [[f32; 4]; 4],
}

// LightUniforms: for shadow depth pass
#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct LightUniforms {
    light_view_proj: [[f32; 4]; 4],
}

// BloomParams: matches bloom shader uniform
#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct BloomParams {
    threshold: f32,
    intensity: f32,
    texel_size_x: f32,
    texel_size_y: f32,
}

// TonemapParams: matches tonemap shader uniform
#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct TonemapParams {
    exposure: f32,
    gamma: f32,
    tone_op: u32, // 0=ACES, 1=Reinhard, 2=None
    _pad: u32,
}

// TaaParams: matches TAA shader uniform
#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct TaaParams {
    current_weight: f32,
    frame_index: u32,
    _pad0: u32,
    _pad1: u32,
}

// ObjectUniforms: 160 bytes — matches WGSL layout exactly
// model:           64 bytes (mat4x4)
// normal_matrix:   64 bytes (mat4x4)
// base_color:      16 bytes (vec4)
// material_params: 16 bytes (vec4) — x=metallic, y=roughness, z=unused, w=unused
#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct ObjectUniforms {
    model: [[f32; 4]; 4],
    normal_matrix: [[f32; 4]; 4],
    base_color: [f32; 4],
    material_params: [f32; 4],
}

// SkyUniforms: matches sky.wgsl struct layout exactly
// inv_view_proj: 64 bytes (mat4x4)
// sun_direction: 16 bytes (vec4)
// sun_color:     16 bytes (vec4)
// rayleigh:       4 bytes (f32)
// mie:            4 bytes (f32)
// turbidity:      4 bytes (f32)
// _pad:           4 bytes (f32)
#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct SkyUniforms {
    inv_view_proj: [[f32; 4]; 4],
    sun_direction: [f32; 4],
    sun_color: [f32; 4],
    rayleigh: f32,
    mie: f32,
    turbidity: f32,
    _pad: f32,
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct Vert {
    pos: [f32; 3],
    norm: [f32; 3],
    uv: [f32; 2],
    color: [f32; 3],
    material_id: u32,
}

struct Gpu {
    dev: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    surf: wgpu::Surface<'static>,
    scfg: wgpu::SurfaceConfiguration,
}

const SHADOW_MAP_SIZE: u32 = 8192;
const TARGET_FRAME_TIME: Duration = Duration::from_micros(16_667);

struct CachedVoxelChunkGpu {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
    _object_uniform_buffer: wgpu::Buffer,
    object_bind_group: wgpu::BindGroup,
}

struct Scene3D {
    pipe: wgpu::RenderPipeline,
    voxel_pipe: wgpu::RenderPipeline,
    frame_bgl: wgpu::BindGroupLayout,
    object_bgl: wgpu::BindGroupLayout,
    frame_ub: wgpu::Buffer,
    cube_vb: wgpu::Buffer,
    cube_ib: wgpu::Buffer,
    cube_cnt: u32,
    sphere_vb: wgpu::Buffer,
    sphere_ib: wgpu::Buffer,
    sphere_cnt: u32,
    cylinder_vb: wgpu::Buffer,
    cylinder_ib: wgpu::Buffer,
    cylinder_cnt: u32,
    cone_vb: wgpu::Buffer,
    cone_ib: wgpu::Buffer,
    cone_cnt: u32,
    torus_vb: wgpu::Buffer,
    torus_ib: wgpu::Buffer,
    torus_cnt: u32,
    plane_vb: wgpu::Buffer,
    plane_ib: wgpu::Buffer,
    plane_cnt: u32,
    capsule_vb: wgpu::Buffer,
    capsule_ib: wgpu::Buffer,
    capsule_cnt: u32,
    color_tex: wgpu::Texture,
    color_view: wgpu::TextureView,
    depth_tex: wgpu::Texture,
    depth_view: wgpu::TextureView,
    // HDR intermediate render target (Rgba16Float)
    hdr_tex: wgpu::Texture,
    hdr_view: wgpu::TextureView,
    // Tonemap resolve pass (HDR -> sRGB)
    tonemap_pipe: wgpu::RenderPipeline,
    tonemap_bgl: wgpu::BindGroupLayout,
    tonemap_sampler: wgpu::Sampler,
    tonemap_params_ub: wgpu::Buffer,
    tonemap_bg: wgpu::BindGroup,
    vw: u32,
    vh: u32,
    // Sky rendering
    sky_pipe: wgpu::RenderPipeline,
    #[allow(dead_code)]
    sky_bgl: wgpu::BindGroupLayout,
    sky_ub: wgpu::Buffer,
    sky_bg: wgpu::BindGroup,
    // Shadow mapping
    shadow_pipe: wgpu::RenderPipeline,
    shadow_bgl: wgpu::BindGroupLayout,
    shadow_depth_view: wgpu::TextureView,
    shadow_depth_tex_view: wgpu::TextureView, // for sampling in PBR shader
    shadow_sampler: wgpu::Sampler,
    light_ub: wgpu::Buffer,
    // Bloom post-process
    bloom_extract_pipe: wgpu::RenderPipeline,
    bloom_blur_pipe: wgpu::RenderPipeline,
    bloom_composite_pipe: wgpu::RenderPipeline,
    bloom_bgl: wgpu::BindGroupLayout,
    bloom_composite_bgl: wgpu::BindGroupLayout,
    bloom_params_ub: wgpu::Buffer,
    bloom_sampler: wgpu::Sampler,
    // Bloom intermediate textures (half-res)
    bloom_tex_a: wgpu::Texture,
    bloom_view_a: wgpu::TextureView,
    bloom_tex_b: wgpu::Texture,
    bloom_view_b: wgpu::TextureView,
    // Full-res copy of scene for bloom composite (read scene, write to color)
    scene_copy_tex: wgpu::Texture,
    scene_copy_view: wgpu::TextureView,
    voxel_chunk_cache_generation: u64,
    voxel_chunk_cache: HashMap<glam::IVec3, CachedVoxelChunkGpu>,
    // Voxel PBR texture arrays (group 2)
    #[allow(dead_code)]
    voxel_tex_bgl: wgpu::BindGroupLayout,
    voxel_tex_bg: wgpu::BindGroup,
    // Multi-light storage buffer (group 3)
    light_storage_buffer: wgpu::Buffer,
    #[allow(dead_code)]
    light_storage_bgl: wgpu::BindGroupLayout,
    light_storage_bg: wgpu::BindGroup,
    // TAA (Temporal Anti-Aliasing) resources
    taa_pipe: wgpu::RenderPipeline,
    taa_bgl: wgpu::BindGroupLayout,
    taa_history_tex: wgpu::Texture,
    taa_history_view: wgpu::TextureView,
    taa_output_tex: wgpu::Texture,
    taa_output_view: wgpu::TextureView,
    taa_sampler: wgpu::Sampler,
    taa_params_ub: wgpu::Buffer,
    taa_bg: wgpu::BindGroup,
    taa_frame_index: u32,
}

impl Scene3D {
    fn new(dev: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        // Build voxel texture array GPU resources from default materials
        let voxel_materials = forge_terrain::voxel::default_materials();
        let material_descs: Vec<MaterialDesc> = voxel_materials
            .iter()
            .map(|m| MaterialDesc {
                color: m.color,
                roughness: m.roughness,
                metallic: m.metallic,
                emissive_color: if m.emissive { m.color } else { [0.0; 3] },
                emissive_intensity: if m.emissive { 1.0 } else { 0.0 },
                texture_scale: m.texture_scale,
                albedo_texture: m.albedo_texture.clone(),
                normal_texture: m.normal_texture.clone(),
                roughness_metallic_texture: m.roughness_metallic_texture.clone(),
                detail_fade_start: m.detail_fade_start,
                detail_fade_end: m.detail_fade_end,
                material_flags: forge_renderer::MaterialSurfaceFlags::default(),
            })
            .collect();
        let tex_res: u32 = 512;
        let (gpu_materials, albedo_layers, normal_layers, arm_layers) =
            build_material_data(&material_descs, tex_res);
        let layer_count = material_descs.len().max(1) as u32;
        let (voxel_tex_bgl, voxel_tex_bg) = Self::make_voxel_texture_array(
            dev,
            queue,
            &gpu_materials,
            &albedo_layers,
            &normal_layers,
            &arm_layers,
            layer_count,
            tex_res,
        );

        let pbr_shader_src = format!("{}\n{}", PBR_COMMON, SHADER_ENTRY);
        let sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("pbr_shader"),
            source: wgpu::ShaderSource::Wgsl(pbr_shader_src.into()),
        });

        // Group 0: FrameUniforms + shadow map + shadow sampler
        let frame_bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });

        // Group 1: ObjectUniforms
        let object_bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("object_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        // Group 3: Multi-light storage buffer
        let light_storage_bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("light_storage_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let light_storage_buffer = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("light_storage_buffer"),
            size: std::mem::size_of::<LightBufferData>() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let light_storage_bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("light_storage_bg"),
            layout: &light_storage_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: light_storage_buffer.as_entire_binding(),
            }],
        });

        let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("main_pl"),
            bind_group_layouts: &[&frame_bgl, &object_bgl, &voxel_tex_bgl, &light_storage_bgl],
            ..Default::default()
        });
        let vb_layout = wgpu::VertexBufferLayout {
            array_stride: 48, // 3+3+2+3 floats * 4 bytes + 1 u32 * 4 bytes = 48
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0=>Float32x3, 1=>Float32x3, 2=>Float32x2, 3=>Float32x3, 4=>Uint32],
        };
        let pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("pbr_pipe"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &sh,
                entry_point: Some("vs_main"),
                buffers: &[vb_layout.clone()],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &sh,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float, // HDR render target
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            cache: None,
            multiview: None,
        });

        // --- Voxel PBR pipeline (triplanar-mapped textures) ---
        let voxel_shader_src = format!("{}\n{}", PBR_COMMON, VOXEL_SHADER_ENTRY);
        let voxel_sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("voxel_pbr_shader"),
            source: wgpu::ShaderSource::Wgsl(voxel_shader_src.into()),
        });
        let voxel_pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("voxel_pbr_pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &voxel_sh,
                entry_point: Some("vs_main"),
                buffers: &[vb_layout.clone()],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &voxel_sh,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None, // opaque — no blending
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                // MC gradient normals don't correlate with face winding — disable culling.
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            cache: None,
            multiview: None,
        });

        // Create frame uniform buffer (written each frame)
        let frame_ub = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame_ub"),
            size: std::mem::size_of::<FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // --- Shadow map pipeline ---
        let shadow_sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shadow_shader"),
            source: wgpu::ShaderSource::Wgsl(SHADOW_SHADER.into()),
        });
        // Shadow bind group 0: LightUniforms
        let shadow_bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let shadow_pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow_pl"),
            bind_group_layouts: &[&shadow_bgl, &object_bgl],
            ..Default::default()
        });
        let shadow_pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow_pipe"),
            layout: Some(&shadow_pl),
            vertex: wgpu::VertexState {
                module: &shadow_sh,
                entry_point: Some("vs_shadow"),
                buffers: &[vb_layout],
                compilation_options: Default::default(),
            },
            fragment: None, // depth-only pass
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None, // disabled: marching-cubes voxels have inconsistent winding
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: Default::default(),
                bias: wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 2.0,
                    clamp: 0.0,
                },
            }),
            multisample: Default::default(),
            cache: None,
            multiview: None,
        });
        let light_ub = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("light_ub"),
            size: std::mem::size_of::<LightUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // Shadow depth texture
        let shadow_tex = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow_depth"),
            size: wgpu::Extent3d {
                width: SHADOW_MAP_SIZE,
                height: SHADOW_MAP_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_depth_view = shadow_tex.create_view(&wgpu::TextureViewDescriptor {
            label: Some("shadow_depth_render"),
            ..Default::default()
        });
        let shadow_depth_tex_view = shadow_tex.create_view(&wgpu::TextureViewDescriptor {
            label: Some("shadow_depth_sample"),
            ..Default::default()
        });
        let shadow_sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow_sampler"),
            compare: Some(wgpu::CompareFunction::LessEqual),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // --- Sky pipeline ---
        let sky_sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sky_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../assets/shaders/sky.wgsl").into()),
        });
        let sky_bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sky_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let sky_pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky_pl"),
            bind_group_layouts: &[&sky_bgl],
            ..Default::default()
        });
        let sky_pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky_pipe"),
            layout: Some(&sky_pl),
            vertex: wgpu::VertexState {
                module: &sky_sh,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &sky_sh,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float, // HDR render target
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            cache: None,
            multiview: None,
        });
        let sky_ub = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky_ub"),
            size: std::mem::size_of::<SkyUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sky_bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sky_bg"),
            layout: &sky_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: sky_ub.as_entire_binding(),
            }],
        });

        // --- Bloom pipelines (fragment-based) ---
        let bloom_sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bloom_shader"),
            source: wgpu::ShaderSource::Wgsl(BLOOM_EXTRACT_SHADER.into()),
        });
        let bloom_composite_sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bloom_composite_shader"),
            source: wgpu::ShaderSource::Wgsl(BLOOM_COMPOSITE_SHADER.into()),
        });
        // Bloom bind group: texture + sampler + params uniform
        let bloom_bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        // Bloom composite bind group: scene tex + sampler + params + bloom tex
        let bloom_composite_bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom_composite_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let bloom_pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bloom_pl"),
            bind_group_layouts: &[&bloom_bgl],
            ..Default::default()
        });
        let bloom_composite_pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bloom_composite_pl"),
            bind_group_layouts: &[&bloom_composite_bgl],
            ..Default::default()
        });
        let bloom_target = wgpu::ColorTargetState {
            format: wgpu::TextureFormat::Rgba16Float,
            blend: Some(wgpu::BlendState::REPLACE),
            write_mask: wgpu::ColorWrites::ALL,
        };
        let bloom_extract_pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("bloom_extract"),
            layout: Some(&bloom_pl),
            vertex: wgpu::VertexState {
                module: &bloom_sh,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &bloom_sh,
                entry_point: Some("fs_extract"),
                targets: &[Some(bloom_target.clone())],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            cache: None,
            multiview: None,
        });
        let bloom_blur_pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("bloom_blur"),
            layout: Some(&bloom_pl),
            vertex: wgpu::VertexState {
                module: &bloom_sh,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &bloom_sh,
                entry_point: Some("fs_blur"),
                targets: &[Some(bloom_target.clone())],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            cache: None,
            multiview: None,
        });
        let bloom_composite_pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("bloom_composite"),
            layout: Some(&bloom_composite_pl),
            vertex: wgpu::VertexState {
                module: &bloom_composite_sh,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &bloom_composite_sh,
                entry_point: Some("fs_composite"),
                targets: &[Some(bloom_target)],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            cache: None,
            multiview: None,
        });
        let bloom_params_ub = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bloom_params"),
            size: std::mem::size_of::<BloomParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bloom_sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("bloom_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // --- Tonemap resolve pipeline (HDR -> sRGB) ---
        let tonemap_sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tonemap_shader"),
            source: wgpu::ShaderSource::Wgsl(TONEMAP_SHADER.into()),
        });
        let tonemap_bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tonemap_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let tonemap_pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tonemap_pl"),
            bind_group_layouts: &[&tonemap_bgl],
            ..Default::default()
        });
        let tonemap_pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tonemap_pipe"),
            layout: Some(&tonemap_pl),
            vertex: wgpu::VertexState {
                module: &tonemap_sh,
                entry_point: Some("vs_tonemap"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &tonemap_sh,
                entry_point: Some("fs_tonemap"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Bgra8UnormSrgb, // final LDR output
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            cache: None,
            multiview: None,
        });
        let tonemap_sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("tonemap_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let tonemap_params_ub = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tonemap_params"),
            size: std::mem::size_of::<TonemapParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // --- TAA (Temporal Anti-Aliasing) pipeline ---
        let taa_sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("taa_shader"),
            source: wgpu::ShaderSource::Wgsl(TAA_SHADER.into()),
        });
        let taa_bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("taa_bgl"),
            entries: &[
                // binding 0: current frame (HDR)
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // binding 1: history frame
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // binding 2: sampler
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                // binding 3: TaaParams uniform
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let taa_pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("taa_pl"),
            bind_group_layouts: &[&taa_bgl],
            ..Default::default()
        });
        let taa_pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("taa_pipe"),
            layout: Some(&taa_pl),
            vertex: wgpu::VertexState {
                module: &taa_sh,
                entry_point: Some("vs_taa"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &taa_sh,
                entry_point: Some("fs_taa"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float, // TAA output is HDR
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            cache: None,
            multiview: None,
        });
        let taa_sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("taa_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let taa_params_ub = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("taa_params"),
            size: std::mem::size_of::<TaaParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let (cube_vb, cube_ib, cube_cnt) = Self::make_cube(dev);
        let (sphere_vb, sphere_ib, sphere_cnt) = Self::make_sphere(dev);
        let (cylinder_vb, cylinder_ib, cylinder_cnt) = Self::make_cylinder(dev);
        let (cone_vb, cone_ib, cone_cnt) = Self::make_cone(dev);
        let (torus_vb, torus_ib, torus_cnt) = Self::make_torus(dev);
        let (plane_vb, plane_ib, plane_cnt) = Self::make_plane(dev);
        let (capsule_vb, capsule_ib, capsule_cnt) = Self::make_capsule(dev);
        let (ct, cv, dt, dv) = Self::make_rt(dev, 800, 600);
        let (hdr_t, hdr_v) = Self::make_hdr_rt(dev, 800, 600);
        let (taa_hist_t, taa_hist_v, taa_out_t, taa_out_v) = Self::make_taa_rt(dev, 800, 600);
        let taa_bg = Self::make_taa_bg(
            dev,
            &taa_bgl,
            &hdr_v,
            &taa_hist_v,
            &taa_sampler,
            &taa_params_ub,
        );
        let tonemap_bg = Self::make_tonemap_bg(
            dev,
            &tonemap_bgl,
            &taa_out_v,
            &tonemap_sampler,
            &tonemap_params_ub,
        );
        let (ba, bva, bb, bvb) = Self::make_bloom_rt(dev, 400, 300);
        let (sct, scv) = Self::make_copy_rt(dev, 800, 600);
        Self {
            pipe,
            voxel_pipe,
            frame_bgl,
            object_bgl,
            frame_ub,
            cube_vb,
            cube_ib,
            cube_cnt,
            sphere_vb,
            sphere_ib,
            sphere_cnt,
            cylinder_vb,
            cylinder_ib,
            cylinder_cnt,
            cone_vb,
            cone_ib,
            cone_cnt,
            torus_vb,
            torus_ib,
            torus_cnt,
            plane_vb,
            plane_ib,
            plane_cnt,
            capsule_vb,
            capsule_ib,
            capsule_cnt,
            color_tex: ct,
            color_view: cv,
            depth_tex: dt,
            depth_view: dv,
            hdr_tex: hdr_t,
            hdr_view: hdr_v,
            tonemap_pipe,
            tonemap_bgl,
            tonemap_sampler,
            tonemap_params_ub,
            tonemap_bg,
            vw: 800,
            vh: 600,
            sky_pipe,
            sky_bgl,
            sky_ub,
            sky_bg,
            shadow_pipe,
            shadow_bgl,
            shadow_depth_view,
            shadow_depth_tex_view,
            shadow_sampler,
            light_ub,
            bloom_extract_pipe,
            bloom_blur_pipe,
            bloom_composite_pipe,
            bloom_bgl,
            bloom_composite_bgl,
            bloom_params_ub,
            bloom_sampler,
            bloom_tex_a: ba,
            bloom_view_a: bva,
            bloom_tex_b: bb,
            bloom_view_b: bvb,
            scene_copy_tex: sct,
            scene_copy_view: scv,
            voxel_chunk_cache_generation: 0,
            voxel_chunk_cache: HashMap::new(),
            voxel_tex_bgl,
            voxel_tex_bg,
            light_storage_buffer,
            light_storage_bgl,
            light_storage_bg,
            taa_pipe,
            taa_bgl,
            taa_history_tex: taa_hist_t,
            taa_history_view: taa_hist_v,
            taa_output_tex: taa_out_t,
            taa_output_view: taa_out_v,
            taa_sampler,
            taa_params_ub,
            taa_bg,
            taa_frame_index: 0,
        }
    }

    /// Build the voxel texture array GPU resources (3 texture arrays + sampler + storage buffer + IBL textures + bind group).
    fn make_voxel_texture_array(
        dev: &wgpu::Device,
        queue: &wgpu::Queue,
        gpu_materials: &[forge_renderer::GpuMaterialData],
        albedo_layers: &[Vec<u8>],
        normal_layers: &[Vec<u8>],
        arm_layers: &[Vec<u8>],
        layer_count: u32,
        tex_res: u32,
    ) -> (wgpu::BindGroupLayout, wgpu::BindGroup) {
        // Create 2D-array textures at the requested resolution
        let tex_size = wgpu::Extent3d {
            width: tex_res,
            height: tex_res,
            depth_or_array_layers: layer_count,
        };
        let make_array_tex = |label, format: wgpu::TextureFormat| {
            dev.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: tex_size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let albedo_tex = make_array_tex("voxel_albedo_array", wgpu::TextureFormat::Rgba8UnormSrgb);
        let normal_tex = make_array_tex("voxel_normal_array", wgpu::TextureFormat::Rgba8Unorm);
        let arm_tex = make_array_tex("voxel_arm_array", wgpu::TextureFormat::Rgba8Unorm);

        // Upload full-resolution pixel data per layer
        let bytes_per_row = tex_res * 4;
        let single_layer_extent = wgpu::Extent3d {
            width: tex_res,
            height: tex_res,
            depth_or_array_layers: 1,
        };
        for (i, pixels) in albedo_layers.iter().enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &albedo_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: i as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(tex_res),
                },
                single_layer_extent,
            );
        }
        for (i, pixels) in normal_layers.iter().enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &normal_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: i as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(tex_res),
                },
                single_layer_extent,
            );
        }
        for (i, pixels) in arm_layers.iter().enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &arm_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: i as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(tex_res),
                },
                single_layer_extent,
            );
        }

        // Texture views (2D array)
        let albedo_view = albedo_tex.create_view(&wgpu::TextureViewDescriptor {
            label: Some("voxel_albedo_view"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let normal_view = normal_tex.create_view(&wgpu::TextureViewDescriptor {
            label: Some("voxel_normal_view"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let arm_view = arm_tex.create_view(&wgpu::TextureViewDescriptor {
            label: Some("voxel_arm_view"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });

        // Sampler (trilinear, repeat)
        let sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("voxel_material_sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // Material storage buffer
        let material_buffer = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("voxel_material_buffer"),
            contents: bytemuck::cast_slice(gpu_materials),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });

        // --- IBL resources ---------------------------------------------------

        // BRDF LUT (256x256, Rgba8Unorm — filterable; scale in R, bias in G)
        let brdf_data = forge_postprocess::ibl::generate_brdf_lut(256);
        let brdf_bytes: Vec<u8> = brdf_data
            .iter()
            .flat_map(|[s, b]| {
                // Quantize [0,1] floats to 8-bit unorm
                let r = (s.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                let g = (b.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                [r, g, 0u8, 255u8]
            })
            .collect();
        let brdf_lut_tex = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("brdf_lut"),
            size: wgpu::Extent3d {
                width: 256,
                height: 256,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &brdf_lut_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &brdf_bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(256 * 4), // 4 x u8 = 4 bytes per texel
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: 256,
                height: 256,
                depth_or_array_layers: 1,
            },
        );
        let brdf_lut_view = brdf_lut_tex.create_view(&wgpu::TextureViewDescriptor {
            label: Some("brdf_lut_view"),
            ..Default::default()
        });

        // Placeholder irradiance cubemap (1x1, 6 faces, filled with ambient sky color)
        // Using Rgba8Unorm (filterable on all hardware)
        let irradiance_tex = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("irradiance_cubemap"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 6,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        // Ambient sky color placeholder: [0.15, 0.15, 0.2, 1.0] quantized to 8-bit
        let ambient_pixel: [u8; 4] = [
            (0.15f32 * 255.0 + 0.5) as u8,
            (0.15f32 * 255.0 + 0.5) as u8,
            (0.20f32 * 255.0 + 0.5) as u8,
            255u8,
        ];
        for face in 0..6u32 {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &irradiance_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: face,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &ambient_pixel,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4), // 4 x u8 = 4 bytes
                    rows_per_image: Some(1),
                },
                wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
            );
        }
        let irradiance_view = irradiance_tex.create_view(&wgpu::TextureViewDescriptor {
            label: Some("irradiance_cubemap_view"),
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });

        // Placeholder prefiltered specular cubemap (1x1, 6 faces, 1 mip)
        let prefiltered_tex = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("prefiltered_cubemap"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 6,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for face in 0..6u32 {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &prefiltered_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: face,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &ambient_pixel,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4),
                    rows_per_image: Some(1),
                },
                wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
            );
        }
        let prefiltered_view = prefiltered_tex.create_view(&wgpu::TextureViewDescriptor {
            label: Some("prefiltered_cubemap_view"),
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });

        // IBL sampler (linear, clamp-to-edge)
        let ibl_sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ibl_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // --- Bind group layout (bindings 0-8) --------------------------------
        let bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("voxel_texture_array_bgl"),
            entries: &[
                // 0: albedo texture array
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                // 1: normal texture array
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                // 2: ARM texture array
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                // 3: material sampler
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                // 4: material storage buffer
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // 5: irradiance cubemap
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::Cube,
                        multisampled: false,
                    },
                    count: None,
                },
                // 6: prefiltered specular cubemap
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::Cube,
                        multisampled: false,
                    },
                    count: None,
                },
                // 7: BRDF LUT (Rgba8Unorm — filterable)
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // 8: IBL sampler (linear, clamp)
                wgpu::BindGroupLayoutEntry {
                    binding: 8,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        // --- Bind group (bindings 0-8) ---------------------------------------
        let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("voxel_texture_array_bg"),
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&albedo_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&normal_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&arm_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: material_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&irradiance_view),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&prefiltered_view),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::TextureView(&brdf_lut_view),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::Sampler(&ibl_sampler),
                },
            ],
        });

        (bgl, bg)
    }

    /// Rebuild the voxel texture arrays, material buffer, and bind group
    /// when materials change (e.g. after world regeneration).
    fn rebuild_voxel_texture_array(
        &mut self,
        dev: &wgpu::Device,
        queue: &wgpu::Queue,
        materials: &[forge_terrain::voxel::VoxelMaterial],
    ) {
        let material_descs: Vec<MaterialDesc> = materials
            .iter()
            .map(|m| MaterialDesc {
                color: m.color,
                roughness: m.roughness,
                metallic: m.metallic,
                emissive_color: if m.emissive { m.color } else { [0.0; 3] },
                emissive_intensity: if m.emissive { 1.0 } else { 0.0 },
                texture_scale: m.texture_scale,
                albedo_texture: m.albedo_texture.clone(),
                normal_texture: m.normal_texture.clone(),
                roughness_metallic_texture: m.roughness_metallic_texture.clone(),
                detail_fade_start: m.detail_fade_start,
                detail_fade_end: m.detail_fade_end,
                material_flags: forge_renderer::MaterialSurfaceFlags::default(),
            })
            .collect();
        let tex_res: u32 = 512;
        let (gpu_materials, albedo_layers, normal_layers, arm_layers) =
            build_material_data(&material_descs, tex_res);
        let layer_count = material_descs.len().max(1) as u32;
        let (_bgl, new_bg) = Self::make_voxel_texture_array(
            dev,
            queue,
            &gpu_materials,
            &albedo_layers,
            &normal_layers,
            &arm_layers,
            layer_count,
            tex_res,
        );
        // Replace the bind group (layout is identical, no pipeline rebuild needed).
        self.voxel_tex_bg = new_bg;
    }

    fn make_rt(
        d: &wgpu::Device,
        w: u32,
        h: u32,
    ) -> (
        wgpu::Texture,
        wgpu::TextureView,
        wgpu::Texture,
        wgpu::TextureView,
    ) {
        let w = w.max(1);
        let h = h.max(1);
        let c = d.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let cv = c.create_view(&Default::default());
        let dt = d.create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let dv = dt.create_view(&Default::default());
        (c, cv, dt, dv)
    }
    fn make_hdr_rt(d: &wgpu::Device, w: u32, h: u32) -> (wgpu::Texture, wgpu::TextureView) {
        let w = w.max(1);
        let h = h.max(1);
        let t = d.create_texture(&wgpu::TextureDescriptor {
            label: Some("hdr_color"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let v = t.create_view(&Default::default());
        (t, v)
    }
    fn make_taa_rt(
        d: &wgpu::Device,
        w: u32,
        h: u32,
    ) -> (
        wgpu::Texture,
        wgpu::TextureView,
        wgpu::Texture,
        wgpu::TextureView,
    ) {
        let w = w.max(1);
        let h = h.max(1);
        let make = |label| {
            let t = d.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let v = t.create_view(&Default::default());
            (t, v)
        };
        let (hist_t, hist_v) = make("taa_history");
        let (out_t, out_v) = make("taa_output");
        (hist_t, hist_v, out_t, out_v)
    }
    fn make_taa_bg(
        d: &wgpu::Device,
        bgl: &wgpu::BindGroupLayout,
        current_view: &wgpu::TextureView,
        history_view: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
        params_ub: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("taa_bg"),
            layout: bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(current_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(history_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: params_ub.as_entire_binding(),
                },
            ],
        })
    }
    fn make_tonemap_bg(
        d: &wgpu::Device,
        bgl: &wgpu::BindGroupLayout,
        hdr_view: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
        params_ub: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tonemap_bg"),
            layout: bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(hdr_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: params_ub.as_entire_binding(),
                },
            ],
        })
    }
    fn make_bloom_rt(
        d: &wgpu::Device,
        w: u32,
        h: u32,
    ) -> (
        wgpu::Texture,
        wgpu::TextureView,
        wgpu::Texture,
        wgpu::TextureView,
    ) {
        let w = w.max(1);
        let h = h.max(1);
        let make = |label| {
            let t = d.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let v = t.create_view(&Default::default());
            (t, v)
        };
        let (ta, va) = make("bloom_a");
        let (tb, vb) = make("bloom_b");
        (ta, va, tb, vb)
    }
    fn make_copy_rt(d: &wgpu::Device, w: u32, h: u32) -> (wgpu::Texture, wgpu::TextureView) {
        let w = w.max(1);
        let h = h.max(1);
        let t = d.create_texture(&wgpu::TextureDescriptor {
            label: Some("scene_copy"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let v = t.create_view(&Default::default());
        (t, v)
    }
    fn resize(&mut self, d: &wgpu::Device, w: u32, h: u32) {
        if w > 0 && h > 0 && (w != self.vw || h != self.vh) {
            let (c, v, dt, dv) = Self::make_rt(d, w, h);
            self.color_tex = c;
            self.color_view = v;
            self.depth_tex = dt;
            self.depth_view = dv;
            self.vw = w;
            self.vh = h;
            // Resize HDR intermediate buffer
            let (hdr_t, hdr_v) = Self::make_hdr_rt(d, w, h);
            self.hdr_tex = hdr_t;
            self.hdr_view = hdr_v;
            // Resize TAA textures and rebuild TAA + tonemap bind groups
            let (taa_hist_t, taa_hist_v, taa_out_t, taa_out_v) = Self::make_taa_rt(d, w, h);
            self.taa_history_tex = taa_hist_t;
            self.taa_history_view = taa_hist_v;
            self.taa_output_tex = taa_out_t;
            self.taa_output_view = taa_out_v;
            self.taa_bg = Self::make_taa_bg(
                d,
                &self.taa_bgl,
                &self.hdr_view,
                &self.taa_history_view,
                &self.taa_sampler,
                &self.taa_params_ub,
            );
            // Tonemap reads from TAA output (TAA always runs; passthrough when disabled)
            self.tonemap_bg = Self::make_tonemap_bg(
                d,
                &self.tonemap_bgl,
                &self.taa_output_view,
                &self.tonemap_sampler,
                &self.tonemap_params_ub,
            );
            // Resize bloom textures (half-res)
            let (ba, bva, bb, bvb) = Self::make_bloom_rt(d, w / 2, h / 2);
            self.bloom_tex_a = ba;
            self.bloom_view_a = bva;
            self.bloom_tex_b = bb;
            self.bloom_view_b = bvb;
            // Resize scene copy texture
            let (sct, scv) = Self::make_copy_rt(d, w, h);
            self.scene_copy_tex = sct;
            self.scene_copy_view = scv;
        }
    }

    fn sync_voxel_chunk_cache(
        &mut self,
        d: &wgpu::Device,
        q: &wgpu::Queue,
        voxel_res: Option<&forge_editor::VoxelWorldResource>,
    ) {
        let Some(voxel_res) = voxel_res else {
            self.voxel_chunk_cache.clear();
            self.voxel_chunk_cache_generation = 0;
            return;
        };

        if self.voxel_chunk_cache_generation == voxel_res.generation {
            return;
        }

        // Rebuild texture arrays from the (possibly updated) material list
        self.rebuild_voxel_texture_array(d, q, &voxel_res.settings.materials);

        self.voxel_chunk_cache.clear();

        for (chunk_pos, mesh) in &voxel_res.chunk_meshes {
            if mesh.vertices.is_empty() || mesh.indices.is_empty() {
                continue;
            }

            let converted_verts: Vec<Vert> = mesh
                .vertices
                .iter()
                .map(|vv| Vert {
                    pos: vv.position,
                    norm: vv.normal,
                    uv: [0.0, 0.0],
                    color: vv.color,
                    material_id: vv.material_id,
                })
                .collect();
            let vertex_buffer = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("voxel_chunk_vb"),
                contents: bytemuck::cast_slice(&converted_verts),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let index_buffer = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("voxel_chunk_ib"),
                contents: bytemuck::cast_slice(&mesh.indices),
                usage: wgpu::BufferUsages::INDEX,
            });

            let base_color = [1.0f32, 1.0, 1.0, 1.0];
            let model = glam::Mat4::IDENTITY;
            let normal_mat = model.inverse().transpose();
            let object_uniforms = ObjectUniforms {
                model: model.to_cols_array_2d(),
                normal_matrix: normal_mat.to_cols_array_2d(),
                base_color,
                material_params: [0.0, 0.85, 0.0, 0.0],
            };
            let object_uniform_buffer = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("voxel_chunk_object_ub"),
                contents: bytemuck::bytes_of(&object_uniforms),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let object_bind_group = d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("voxel_chunk_object_bg"),
                layout: &self.object_bgl,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: object_uniform_buffer.as_entire_binding(),
                }],
            });

            self.voxel_chunk_cache.insert(
                *chunk_pos,
                CachedVoxelChunkGpu {
                    vertex_buffer,
                    index_buffer,
                    index_count: mesh.indices.len() as u32,
                    _object_uniform_buffer: object_uniform_buffer,
                    object_bind_group,
                },
            );
        }

        self.voxel_chunk_cache_generation = voxel_res.generation;
    }

    fn draw(
        &mut self,
        d: &wgpu::Device,
        q: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        cam: &EditorCamera,
        world: &World,
    ) {
        use glam::{Mat4, Vec3};
        let aspect = self.vw as f32 / self.vh.max(1) as f32;
        let proj = cam.projection_matrix(aspect);
        let view = cam.view_matrix();

        // Apply TAA subpixel jitter to projection matrix.
        // TAA always runs; when "disabled", current_weight=1.0 makes it a passthrough.
        let jitter = forge_postprocess::taa::halton_jitter(
            self.taa_frame_index,
            self.vw as f32,
            self.vh as f32,
        );
        let jitter_matrix = Mat4::from_translation(Vec3::new(jitter[0], jitter[1], 0.0));
        let jittered_proj = jitter_matrix * proj;
        let view_proj = jittered_proj * view;

        // Query directional light from world for light direction; fall back to default
        let (light_dir_vec, light_color_vec) = {
            let mut lq = QueryState::<(&DirectionalLight, &Transform)>::new(world);
            let lights: Vec<_> = lq.collect(world);
            if let Some((dl, lt)) = lights.first() {
                let fwd = lt.forward();
                (
                    [fwd.x, fwd.y, fwd.z, 0.0],
                    [dl.color[0], dl.color[1], dl.color[2], dl.intensity],
                )
            } else {
                // No directional light = no sun (only ambient remains)
                ([0.0f32, 0.0, 0.0, 0.0], [0.0f32, 0.0, 0.0, 0.0])
            }
        };

        // Compute light-space view-projection for shadow map (orthographic around scene)
        let has_sun = light_color_vec[3] > 0.0; // intensity > 0 means a sun exists
        let light_dir_raw = Vec3::new(light_dir_vec[0], light_dir_vec[1], light_dir_vec[2]);
        let light_dir = if light_dir_raw.length_squared() > 0.001 {
            light_dir_raw.normalize()
        } else {
            Vec3::new(0.0, -1.0, 0.0) // safe fallback to avoid NaN
        };
        // Shadow frustum follows the camera to keep shadows where the player is.
        let shadow_center = cam.position;
        let shadow_radius = 150.0; // covers 300x300 unit area around camera
        let light_pos = shadow_center - light_dir * 200.0;
        let up = if light_dir.y.abs() > 0.99 {
            Vec3::Z
        } else {
            Vec3::Y
        };
        let light_view = Mat4::look_at_rh(light_pos, shadow_center, up);
        let light_proj = Mat4::orthographic_rh(
            -shadow_radius,
            shadow_radius,
            -shadow_radius,
            shadow_radius,
            1.0,
            400.0,
        );
        let light_view_proj = light_proj * light_view;

        // Write LightUniforms for shadow pass
        let light_uniforms = LightUniforms {
            light_view_proj: light_view_proj.to_cols_array_2d(),
        };
        q.write_buffer(&self.light_ub, 0, bytemuck::bytes_of(&light_uniforms));

        // Write FrameUniforms (includes light_view_proj for shadow sampling in PBR shader)
        let frame_uniforms = FrameUniforms {
            view_proj: view_proj.to_cols_array_2d(),
            camera_pos: [cam.position.x, cam.position.y, cam.position.z, 1.0],
            light_dir: light_dir_vec,
            light_color: light_color_vec,
            ambient: extract_ambient_light(world),
            light_view_proj: light_view_proj.to_cols_array_2d(),
        };
        q.write_buffer(&self.frame_ub, 0, bytemuck::bytes_of(&frame_uniforms));
        self.sync_voxel_chunk_cache(d, q, world.resource::<forge_editor::VoxelWorldResource>());

        // Write SkyUniforms — derive sun direction and color from directional light
        let sun_dir = -light_dir; // sun direction is opposite of light direction
        let inv_view_proj = (jittered_proj * view).inverse();
        let (sky_sun_color, sky_intensity) = if has_sun {
            (
                [light_color_vec[0], light_color_vec[1], light_color_vec[2]],
                light_color_vec[3],
            )
        } else {
            ([0.0, 0.0, 0.0], 0.0) // no sun = dark sky
        };
        let sky_uniforms = SkyUniforms {
            inv_view_proj: inv_view_proj.to_cols_array_2d(),
            sun_direction: [sun_dir.x, sun_dir.y, sun_dir.z, 0.0],
            sun_color: [
                sky_sun_color[0],
                sky_sun_color[1],
                sky_sun_color[2],
                sky_intensity,
            ],
            rayleigh: 1.0,
            mie: 0.005,
            turbidity: 2.0,
            _pad: 0.0,
        };
        q.write_buffer(&self.sky_ub, 0, bytemuck::bytes_of(&sky_uniforms));

        // Populate multi-light storage buffer from ECS
        {
            let mut light_data = LightBufferData::default();
            let mut idx = 0usize;

            // Directional lights (reuse what we already queried above)
            if idx < MAX_LIGHTS {
                light_data.lights[idx] = GpuLight {
                    position_range: [0.0, 0.0, 0.0, 0.0],
                    direction_type: [light_dir_vec[0], light_dir_vec[1], light_dir_vec[2], 0.0],
                    color_intensity: light_color_vec,
                    spot_params: [0.0; 4],
                };
                idx += 1;
                light_data.header.directional_count = 1;
            }

            // Point lights
            let mut plq = QueryState::<(&PointLight, &Transform)>::new(world);
            let point_lights: Vec<_> = plq.collect(world);
            for (pl, transform) in &point_lights {
                if idx >= MAX_LIGHTS {
                    break;
                }
                let pos = transform.translation;
                light_data.lights[idx] = GpuLight {
                    position_range: [pos.x, pos.y, pos.z, pl.range],
                    direction_type: [0.0, 0.0, 0.0, 1.0],
                    color_intensity: [pl.color[0], pl.color[1], pl.color[2], pl.intensity],
                    spot_params: [0.0; 4],
                };
                idx += 1;
                light_data.header.point_count += 1;
            }

            // Spot lights
            let mut slq = QueryState::<(&SpotLight, &Transform)>::new(world);
            let spot_lights: Vec<_> = slq.collect(world);
            for (sl, transform) in &spot_lights {
                if idx >= MAX_LIGHTS {
                    break;
                }
                let pos = transform.translation;
                let dir = transform.forward();
                light_data.lights[idx] = GpuLight {
                    position_range: [pos.x, pos.y, pos.z, sl.range],
                    direction_type: [dir.x, dir.y, dir.z, 2.0],
                    color_intensity: [sl.color[0], sl.color[1], sl.color[2], sl.intensity],
                    spot_params: [sl.inner_angle.cos(), sl.outer_angle.cos(), -1.0, 0.0],
                };
                idx += 1;
                light_data.header.spot_count += 1;
            }

            light_data.header.total_count = idx as u32;
            q.write_buffer(
                &self.light_storage_buffer,
                0,
                bytemuck::bytes_of(&light_data),
            );
        }

        // Query ECS entities with MeshRenderer + Transform.
        // In first-person mode, hide the player capsule mesh (camera is inside it).
        let hide_capsule = world
            .resource::<GameCameraState>()
            .map(|s| s.active && s.mode == GameCameraMode::FirstPerson)
            .unwrap_or(false);
        let mut mq = QueryState::<(&MeshRenderer, &Transform)>::new(world);
        let items: Vec<_> = mq
            .collect(world)
            .into_iter()
            .filter(|(m, _)| !(hide_capsule && m.mesh.contains("capsule")))
            .map(|(m, t)| (m.clone(), *t))
            .collect();

        // Collect voxel materials for material lookups on MeshRenderer entities.
        let voxel_mats: Vec<forge_terrain::VoxelMaterial> = world
            .resource::<forge_editor::editor_app::VoxelWorldResource>()
            .map(|res| res.settings.materials.clone())
            .unwrap_or_default();

        // Pre-resolve materials once per frame so both shadow and scene passes
        // can reuse the result instead of calling resolve_material() twice.
        let resolved_materials: Vec<([f32; 4], f32, f32)> = items
            .iter()
            .enumerate()
            .map(|(i, (mr, _))| resolve_material(mr, &voxel_mats, i))
            .collect();

        // =====================================================================
        // Pass 1: SHADOW DEPTH — render scene from light's perspective
        // =====================================================================
        {
            let light_bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("shadow_light_bg"),
                layout: &self.shadow_bgl,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.light_ub.as_entire_binding(),
                }],
            });
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow_pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.shadow_pipe);
            pass.set_bind_group(0, &light_bg, &[]);

            if !items.is_empty() {
                for (entity_index, (mr, transform)) in items.iter().enumerate() {
                    let model = transform.to_matrix();
                    let normal_mat = model.inverse().transpose();
                    let mesh_name = mr.mesh.as_str();

                    let (color, metallic, roughness) = resolved_materials[entity_index];

                    let obj_uniforms = ObjectUniforms {
                        model: model.to_cols_array_2d(),
                        normal_matrix: normal_mat.to_cols_array_2d(),
                        base_color: color,
                        material_params: [metallic, roughness, 0.0, 0.0],
                    };
                    let obj_ub = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: None,
                        contents: bytemuck::bytes_of(&obj_uniforms),
                        usage: wgpu::BufferUsages::UNIFORM,
                    });
                    let obj_bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: None,
                        layout: &self.object_bgl,
                        entries: &[wgpu::BindGroupEntry {
                            binding: 0,
                            resource: obj_ub.as_entire_binding(),
                        }],
                    });
                    pass.set_bind_group(1, &obj_bg, &[]);
                    let (vb, ib, cnt) = self.mesh_buffers_for_name(mesh_name);
                    pass.set_vertex_buffer(0, vb.slice(..));
                    pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..cnt, 0, 0..1);
                }
            } else {
                // Fallback: hardcoded objects for shadow pass
                let fallback_objects: [(Mat4, [f32; 4], f32, f32, bool); 3] = [
                    (
                        Mat4::from_scale(Vec3::new(5.0, 0.05, 5.0)),
                        [0.2, 0.6, 0.2, 1.0],
                        0.0,
                        0.8,
                        true,
                    ),
                    (
                        Mat4::from_translation(Vec3::new(0.0, 1.0, 0.0)),
                        [0.8, 0.15, 0.15, 1.0],
                        0.9,
                        0.1,
                        false,
                    ),
                    (
                        Mat4::from_translation(Vec3::new(3.0, 0.5, 1.0))
                            * Mat4::from_scale(Vec3::splat(0.5)),
                        [0.9, 0.7, 0.1, 1.0],
                        0.7,
                        0.2,
                        false,
                    ),
                ];
                for (model, color, metallic, roughness, is_plane) in &fallback_objects {
                    let normal_mat = model.inverse().transpose();
                    let obj_uniforms = ObjectUniforms {
                        model: model.to_cols_array_2d(),
                        normal_matrix: normal_mat.to_cols_array_2d(),
                        base_color: *color,
                        material_params: [*metallic, *roughness, 0.0, 0.0],
                    };
                    let obj_ub = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: None,
                        contents: bytemuck::bytes_of(&obj_uniforms),
                        usage: wgpu::BufferUsages::UNIFORM,
                    });
                    let obj_bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: None,
                        layout: &self.object_bgl,
                        entries: &[wgpu::BindGroupEntry {
                            binding: 0,
                            resource: obj_ub.as_entire_binding(),
                        }],
                    });
                    pass.set_bind_group(1, &obj_bg, &[]);
                    let (vb, ib, cnt) = if *is_plane {
                        (&self.plane_vb, &self.plane_ib, self.plane_cnt)
                    } else {
                        (&self.cube_vb, &self.cube_ib, self.cube_cnt)
                    };
                    pass.set_vertex_buffer(0, vb.slice(..));
                    pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..cnt, 0, 0..1);
                }
            }

            // Shadow pass for voxel terrain chunks
            for chunk in self.voxel_chunk_cache.values() {
                pass.set_bind_group(1, &chunk.object_bind_group, &[]);
                pass.set_vertex_buffer(0, chunk.vertex_buffer.slice(..));
                pass.set_index_buffer(chunk.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..chunk.index_count, 0, 0..1);
            }
        }

        // =====================================================================
        // Pass 2: SKY — fullscreen triangle into HDR buffer, color only, no depth
        // =====================================================================
        {
            let mut sky_pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sky_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.hdr_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.35,
                            g: 0.55,
                            b: 0.85,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            sky_pass.set_pipeline(&self.sky_pipe);
            sky_pass.set_bind_group(0, &self.sky_bg, &[]);
            sky_pass.draw(0..3, 0..1);
        }

        // Create frame bind group (includes shadow map texture + comparison sampler)
        let frame_bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame_bg"),
            layout: &self.frame_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.frame_ub.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.shadow_depth_tex_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.shadow_sampler),
                },
            ],
        });

        // =====================================================================
        // Pass 3: SCENE — PBR geometry on top of sky (HDR buffer), with shadow mapping
        // =====================================================================
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.hdr_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load, // preserve sky
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipe);
            pass.set_bind_group(0, &frame_bg, &[]);
            pass.set_bind_group(2, &self.voxel_tex_bg, &[]);
            pass.set_bind_group(3, &self.light_storage_bg, &[]);

            if !items.is_empty() {
                // Render ECS entities with varied PBR materials
                for (entity_index, (mr, transform)) in items.iter().enumerate() {
                    let model = transform.to_matrix();
                    let normal_mat = model.inverse().transpose();
                    let mesh_name = mr.mesh.as_str();

                    let (color, metallic, roughness) = resolved_materials[entity_index];

                    let obj_uniforms = ObjectUniforms {
                        model: model.to_cols_array_2d(),
                        normal_matrix: normal_mat.to_cols_array_2d(),
                        base_color: color,
                        material_params: [metallic, roughness, 0.0, 0.0],
                    };
                    let obj_ub = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: None,
                        contents: bytemuck::bytes_of(&obj_uniforms),
                        usage: wgpu::BufferUsages::UNIFORM,
                    });
                    let obj_bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: None,
                        layout: &self.object_bgl,
                        entries: &[wgpu::BindGroupEntry {
                            binding: 0,
                            resource: obj_ub.as_entire_binding(),
                        }],
                    });
                    pass.set_bind_group(1, &obj_bg, &[]);
                    let (vb, ib, cnt) = self.mesh_buffers_for_name(mesh_name);
                    pass.set_vertex_buffer(0, vb.slice(..));
                    pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..cnt, 0, 0..1);
                }
            } else {
                // Fallback: hardcoded objects if no ECS entities have MeshRenderer
                let fallback_objects: [(Mat4, [f32; 4], f32, f32, bool); 3] = [
                    (
                        Mat4::from_scale(Vec3::new(5.0, 0.05, 5.0)),
                        [0.2, 0.6, 0.2, 1.0],
                        0.0,
                        0.8,
                        true, // is plane
                    ),
                    (
                        Mat4::from_translation(Vec3::new(0.0, 1.0, 0.0)),
                        [0.8, 0.15, 0.15, 1.0],
                        0.9,
                        0.1,
                        false,
                    ),
                    (
                        Mat4::from_translation(Vec3::new(3.0, 0.5, 1.0))
                            * Mat4::from_scale(Vec3::splat(0.5)),
                        [0.9, 0.7, 0.1, 1.0],
                        0.7,
                        0.2,
                        false,
                    ),
                ];
                for (model, color, metallic, roughness, is_plane) in &fallback_objects {
                    let normal_mat = model.inverse().transpose();
                    let obj_uniforms = ObjectUniforms {
                        model: model.to_cols_array_2d(),
                        normal_matrix: normal_mat.to_cols_array_2d(),
                        base_color: *color,
                        material_params: [*metallic, *roughness, 0.0, 0.0],
                    };
                    let obj_ub = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: None,
                        contents: bytemuck::bytes_of(&obj_uniforms),
                        usage: wgpu::BufferUsages::UNIFORM,
                    });
                    let obj_bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: None,
                        layout: &self.object_bgl,
                        entries: &[wgpu::BindGroupEntry {
                            binding: 0,
                            resource: obj_ub.as_entire_binding(),
                        }],
                    });
                    pass.set_bind_group(1, &obj_bg, &[]);
                    let (vb, ib, cnt) = if *is_plane {
                        (&self.plane_vb, &self.plane_ib, self.plane_cnt)
                    } else {
                        (&self.cube_vb, &self.cube_ib, self.cube_cnt)
                    };
                    pass.set_vertex_buffer(0, vb.slice(..));
                    pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..cnt, 0, 0..1);
                }
            }

            // Render voxel terrain chunks with the dedicated triplanar PBR pipeline
            if !self.voxel_chunk_cache.is_empty() {
                pass.set_pipeline(&self.voxel_pipe);
                pass.set_bind_group(0, &frame_bg, &[]);
                pass.set_bind_group(2, &self.voxel_tex_bg, &[]);
                pass.set_bind_group(3, &self.light_storage_bg, &[]);
                for chunk in self.voxel_chunk_cache.values() {
                    pass.set_bind_group(1, &chunk.object_bind_group, &[]);
                    pass.set_vertex_buffer(0, chunk.vertex_buffer.slice(..));
                    pass.set_index_buffer(chunk.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..chunk.index_count, 0, 0..1);
                }
            }
        }

        // =====================================================================
        // Pass 3.4: TAA RESOLVE — blend HDR + history -> taa_output (Rgba16Float)
        // TAA always runs; when disabled, current_weight=1.0 makes it passthrough.
        // =====================================================================
        {
            let taa_weight = 0.1f32; // TODO: read from TaaConfig
            let taa_params = TaaParams {
                current_weight: taa_weight,
                frame_index: self.taa_frame_index,
                _pad0: 0,
                _pad1: 0,
            };
            q.write_buffer(&self.taa_params_ub, 0, bytemuck::bytes_of(&taa_params));

            let mut taa_pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("taa_resolve"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.taa_output_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            taa_pass.set_pipeline(&self.taa_pipe);
            taa_pass.set_bind_group(0, &self.taa_bg, &[]);
            taa_pass.draw(0..3, 0..1);
        }

        // Copy TAA output to history for next frame
        enc.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.taa_output_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: &self.taa_history_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d {
                width: self.vw,
                height: self.vh,
                depth_or_array_layers: 1,
            },
        );

        // Increment TAA frame index (wraps at 256)
        self.taa_frame_index = (self.taa_frame_index + 1) % 256;

        // =====================================================================
        // Pass 4-6: BLOOM POST-PROCESS (HDR) — extract, blur, composite
        // Bloom now operates on HDR data BEFORE tonemapping for correct results.
        // =====================================================================
        let bloom_w = (self.vw / 2).max(1);
        let bloom_h = (self.vh / 2).max(1);

        // Step 4: Extract bright pixels from TAA output (HDR) into bloom_tex_a (half-res)
        {
            let bp = BloomParams {
                threshold: 0.8,
                intensity: 0.3,
                texel_size_x: 0.0,
                texel_size_y: 0.0,
            };
            q.write_buffer(&self.bloom_params_ub, 0, bytemuck::bytes_of(&bp));

            let extract_bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bloom_extract_bg"),
                layout: &self.bloom_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&self.taa_output_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.bloom_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.bloom_params_ub.as_entire_binding(),
                    },
                ],
            });
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom_extract"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.bloom_view_a,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            pass.set_pipeline(&self.bloom_extract_pipe);
            pass.set_bind_group(0, &extract_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // Step 5: Horizontal Gaussian blur (bloom_tex_a -> bloom_tex_b)
        {
            let bp = BloomParams {
                threshold: 0.8,
                intensity: 0.3,
                texel_size_x: 1.0 / bloom_w as f32,
                texel_size_y: 0.0,
            };
            q.write_buffer(&self.bloom_params_ub, 0, bytemuck::bytes_of(&bp));

            let blur_h_bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bloom_blur_h_bg"),
                layout: &self.bloom_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&self.bloom_view_a),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.bloom_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.bloom_params_ub.as_entire_binding(),
                    },
                ],
            });
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom_blur_h"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.bloom_view_b,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            pass.set_pipeline(&self.bloom_blur_pipe);
            pass.set_bind_group(0, &blur_h_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // Step 6: Vertical Gaussian blur (bloom_tex_b -> bloom_tex_a)
        {
            let bp = BloomParams {
                threshold: 0.8,
                intensity: 0.3,
                texel_size_x: 0.0,
                texel_size_y: 1.0 / bloom_h as f32,
            };
            q.write_buffer(&self.bloom_params_ub, 0, bytemuck::bytes_of(&bp));

            let blur_v_bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bloom_blur_v_bg"),
                layout: &self.bloom_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&self.bloom_view_b),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.bloom_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.bloom_params_ub.as_entire_binding(),
                    },
                ],
            });
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom_blur_v"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.bloom_view_a,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            pass.set_pipeline(&self.bloom_blur_pipe);
            pass.set_bind_group(0, &blur_v_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // Step 7: Composite — copy TAA output to scene_copy_tex, then blend scene + bloom into taa_output
        // We must copy first because we cannot read and write taa_output_tex simultaneously.
        enc.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.taa_output_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: &self.scene_copy_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d {
                width: self.vw,
                height: self.vh,
                depth_or_array_layers: 1,
            },
        );

        {
            let bp = BloomParams {
                threshold: 0.8,
                intensity: 0.3,
                texel_size_x: 0.0,
                texel_size_y: 0.0,
            };
            q.write_buffer(&self.bloom_params_ub, 0, bytemuck::bytes_of(&bp));

            let composite_bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bloom_composite_bg"),
                layout: &self.bloom_composite_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&self.scene_copy_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.bloom_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.bloom_params_ub.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&self.bloom_view_a),
                    },
                ],
            });
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom_composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.taa_output_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            pass.set_pipeline(&self.bloom_composite_pipe);
            pass.set_bind_group(0, &composite_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // =====================================================================
        // Pass 7: TONEMAP RESOLVE — HDR (Rgba16Float) -> LDR (Bgra8UnormSrgb)
        // Tonemap is now the FINAL pass, after bloom composite has been applied
        // to the HDR buffer (taa_output). This ensures bloom operates on HDR data.
        // =====================================================================
        {
            let tonemap_params = TonemapParams {
                exposure: 1.0,
                gamma: 2.2,
                tone_op: 0, // ACES filmic
                _pad: 0,
            };
            q.write_buffer(
                &self.tonemap_params_ub,
                0,
                bytemuck::bytes_of(&tonemap_params),
            );

            let mut tonemap_pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tonemap_resolve"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.color_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            tonemap_pass.set_pipeline(&self.tonemap_pipe);
            tonemap_pass.set_bind_group(0, &self.tonemap_bg, &[]);
            tonemap_pass.draw(0..3, 0..1); // fullscreen triangle
        }
    }
    fn make_cube(d: &wgpu::Device) -> (wgpu::Buffer, wgpu::Buffer, u32) {
        let mut v = Vec::new();
        // Each face has 4 vertices with position, normal, and UV
        let faces: [([f32; 3], [[f32; 3]; 4], [[f32; 2]; 4]); 6] = [
            // Front (+Z)
            (
                [0., 0., 1.],
                [[-1., -1., 1.], [1., -1., 1.], [1., 1., 1.], [-1., 1., 1.]],
                [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
            ),
            // Back (-Z)
            (
                [0., 0., -1.],
                [
                    [1., -1., -1.],
                    [-1., -1., -1.],
                    [-1., 1., -1.],
                    [1., 1., -1.],
                ],
                [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
            ),
            // Top (+Y)
            (
                [0., 1., 0.],
                [[-1., 1., 1.], [1., 1., 1.], [1., 1., -1.], [-1., 1., -1.]],
                [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
            ),
            // Bottom (-Y)
            (
                [0., -1., 0.],
                [
                    [-1., -1., -1.],
                    [1., -1., -1.],
                    [1., -1., 1.],
                    [-1., -1., 1.],
                ],
                [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
            ),
            // Right (+X)
            (
                [1., 0., 0.],
                [[1., -1., 1.], [1., -1., -1.], [1., 1., -1.], [1., 1., 1.]],
                [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
            ),
            // Left (-X)
            (
                [-1., 0., 0.],
                [
                    [-1., -1., -1.],
                    [-1., -1., 1.],
                    [-1., 1., 1.],
                    [-1., 1., -1.],
                ],
                [[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
            ),
        ];
        for (n, ps, uvs) in &faces {
            for (i, p) in ps.iter().enumerate() {
                v.push(Vert {
                    pos: *p,
                    norm: *n,
                    uv: uvs[i],
                    color: [0.0, 0.0, 0.0],
                    material_id: 0u32,
                });
            }
        }
        let mut idx: Vec<u32> = Vec::new();
        for f in 0..6u32 {
            let b = f * 4;
            idx.extend_from_slice(&[b, b + 1, b + 2, b + 2, b + 3, b]);
        }
        (
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(&v),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(&idx),
                usage: wgpu::BufferUsages::INDEX,
            }),
            idx.len() as u32,
        )
    }
    fn make_plane(d: &wgpu::Device) -> (wgpu::Buffer, wgpu::Buffer, u32) {
        let v = [
            Vert {
                pos: [-1., 0., -1.],
                norm: [0., 1., 0.],
                uv: [0., 0.],
                color: [0.0, 0.0, 0.0],
                material_id: 0u32,
            },
            Vert {
                pos: [1., 0., -1.],
                norm: [0., 1., 0.],
                uv: [1., 0.],
                color: [0.0, 0.0, 0.0],
                material_id: 0u32,
            },
            Vert {
                pos: [1., 0., 1.],
                norm: [0., 1., 0.],
                uv: [1., 1.],
                color: [0.0, 0.0, 0.0],
                material_id: 0u32,
            },
            Vert {
                pos: [-1., 0., 1.],
                norm: [0., 1., 0.],
                uv: [0., 1.],
                color: [0.0, 0.0, 0.0],
                material_id: 0u32,
            },
        ];
        // Top face (CCW from above): 0,2,1 and 0,3,2
        // Bottom face (CCW from below): 0,1,2 and 2,3,0
        let i: [u32; 12] = [0, 2, 1, 0, 3, 2, 0, 1, 2, 2, 3, 0];
        (
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(&v),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(&i),
                usage: wgpu::BufferUsages::INDEX,
            }),
            i.len() as u32,
        )
    }
    fn make_capsule(d: &wgpu::Device) -> (wgpu::Buffer, wgpu::Buffer, u32) {
        use forge_renderer::Mesh as RMesh;
        let mesh = RMesh::capsule(0.3, 0.5, 16, 8);
        let verts: Vec<Vert> = mesh
            .vertices
            .iter()
            .map(|v| Vert {
                pos: v.position,
                norm: v.normal,
                uv: v.uv,
                color: [0.0, 0.0, 0.0],
                material_id: 0,
            })
            .collect();
        let idx_count = mesh.indices.len() as u32;
        (
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("capsule_vb"),
                contents: bytemuck::cast_slice(&verts),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("capsule_ib"),
                contents: bytemuck::cast_slice(&mesh.indices),
                usage: wgpu::BufferUsages::INDEX,
            }),
            idx_count,
        )
    }

    fn make_renderer_mesh(
        d: &wgpu::Device,
        label: &str,
        mesh: forge_renderer::Mesh,
        position_scale: f32,
    ) -> (wgpu::Buffer, wgpu::Buffer, u32) {
        let verts: Vec<Vert> = mesh
            .vertices
            .iter()
            .map(|v| Vert {
                pos: [
                    v.position[0] * position_scale,
                    v.position[1] * position_scale,
                    v.position[2] * position_scale,
                ],
                norm: v.normal,
                uv: v.uv,
                color: [0.0, 0.0, 0.0],
                material_id: 0,
            })
            .collect();
        let idx_count = mesh.indices.len() as u32;
        (
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&format!("{label}_vb")),
                contents: bytemuck::cast_slice(&verts),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&format!("{label}_ib")),
                contents: bytemuck::cast_slice(&mesh.indices),
                usage: wgpu::BufferUsages::INDEX,
            }),
            idx_count,
        )
    }

    fn make_sphere(d: &wgpu::Device) -> (wgpu::Buffer, wgpu::Buffer, u32) {
        Self::make_renderer_mesh(d, "sphere", forge_renderer::Mesh::sphere(32, 16), 2.0)
    }

    fn make_cylinder(d: &wgpu::Device) -> (wgpu::Buffer, wgpu::Buffer, u32) {
        Self::make_renderer_mesh(
            d,
            "cylinder",
            forge_renderer::Mesh::cylinder(0.5, 1.0, 32),
            2.0,
        )
    }

    fn make_cone(d: &wgpu::Device) -> (wgpu::Buffer, wgpu::Buffer, u32) {
        Self::make_renderer_mesh(d, "cone", forge_renderer::Mesh::cone(0.5, 1.0, 32), 2.0)
    }

    fn make_torus(d: &wgpu::Device) -> (wgpu::Buffer, wgpu::Buffer, u32) {
        Self::make_renderer_mesh(
            d,
            "torus",
            forge_renderer::Mesh::torus(0.35, 0.15, 32, 16),
            2.0,
        )
    }

    fn mesh_buffers_for_name(&self, mesh_name: &str) -> (&wgpu::Buffer, &wgpu::Buffer, u32) {
        let lower = mesh_name.to_ascii_lowercase();

        if lower.contains("plane") {
            (&self.plane_vb, &self.plane_ib, self.plane_cnt)
        } else if lower.contains("capsule") {
            (&self.capsule_vb, &self.capsule_ib, self.capsule_cnt)
        } else if lower.contains("sphere") {
            (&self.sphere_vb, &self.sphere_ib, self.sphere_cnt)
        } else if lower.contains("cylinder") {
            (&self.cylinder_vb, &self.cylinder_ib, self.cylinder_cnt)
        } else if lower.contains("cone") {
            (&self.cone_vb, &self.cone_ib, self.cone_cnt)
        } else if lower.contains("torus") {
            (&self.torus_vb, &self.torus_ib, self.torus_cnt)
        } else {
            (&self.cube_vb, &self.cube_ib, self.cube_cnt)
        }
    }
}

/// Map a winit KeyCode to the string name expected by EditorCamera::update().
fn key_name(code: KeyCode) -> Option<&'static str> {
    match code {
        KeyCode::KeyW => Some("W"),
        KeyCode::KeyA => Some("A"),
        KeyCode::KeyS => Some("S"),
        KeyCode::KeyD => Some("D"),
        KeyCode::KeyQ => Some("Q"),
        KeyCode::KeyE => Some("E"),
        KeyCode::AltLeft | KeyCode::AltRight => Some("Alt"),
        KeyCode::ShiftLeft | KeyCode::ShiftRight => Some("Shift"),
        KeyCode::ControlLeft | KeyCode::ControlRight => Some("Ctrl"),
        KeyCode::KeyF => Some("F"),
        _ => None,
    }
}

/// Map a winit MouseButton to the u8 button ID expected by EditorCamera.
fn mouse_button_id(button: MouseButton) -> Option<u8> {
    match button {
        MouseButton::Left => Some(0),
        MouseButton::Right => Some(1),
        MouseButton::Middle => Some(2),
        _ => None,
    }
}

/// Map a winit KeyCode to a forge_input KeyCode for the play-mode input system.
fn winit_to_forge_key(code: KeyCode) -> Option<forge_input::KeyCode> {
    use forge_input::KeyCode as FK;
    match code {
        KeyCode::KeyA => Some(FK::A),
        KeyCode::KeyB => Some(FK::B),
        KeyCode::KeyC => Some(FK::C),
        KeyCode::KeyD => Some(FK::D),
        KeyCode::KeyE => Some(FK::E),
        KeyCode::KeyF => Some(FK::F),
        KeyCode::KeyG => Some(FK::G),
        KeyCode::KeyH => Some(FK::H),
        KeyCode::KeyI => Some(FK::I),
        KeyCode::KeyJ => Some(FK::J),
        KeyCode::KeyK => Some(FK::K),
        KeyCode::KeyL => Some(FK::L),
        KeyCode::KeyM => Some(FK::M),
        KeyCode::KeyN => Some(FK::N),
        KeyCode::KeyO => Some(FK::O),
        KeyCode::KeyP => Some(FK::P),
        KeyCode::KeyQ => Some(FK::Q),
        KeyCode::KeyR => Some(FK::R),
        KeyCode::KeyS => Some(FK::S),
        KeyCode::KeyT => Some(FK::T),
        KeyCode::KeyU => Some(FK::U),
        KeyCode::KeyV => Some(FK::V),
        KeyCode::KeyW => Some(FK::W),
        KeyCode::KeyX => Some(FK::X),
        KeyCode::KeyY => Some(FK::Y),
        KeyCode::KeyZ => Some(FK::Z),
        KeyCode::Space => Some(FK::Space),
        KeyCode::ShiftLeft => Some(FK::ShiftLeft),
        KeyCode::ShiftRight => Some(FK::ShiftRight),
        KeyCode::ControlLeft => Some(FK::ControlLeft),
        KeyCode::ControlRight => Some(FK::ControlRight),
        KeyCode::AltLeft => Some(FK::AltLeft),
        KeyCode::AltRight => Some(FK::AltRight),
        KeyCode::Escape => Some(FK::Escape),
        KeyCode::F5 => Some(FK::F5),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct ViewportOverlayState {
    show_gizmos: bool,
    gizmo_mode: GizmoMode,
    highlighted_axis: Option<GizmoAxis>,
    is_dragging_gizmo: bool,
    /// Rotates the gizmo axes — `Quat::IDENTITY` for world space; the selected
    /// entity's rotation when the toolbar's local-space toggle is on.
    gizmo_basis: glam::Quat,
}

struct ViewportInteractionState {
    gizmo: GizmoState,
    hovered_entity: Option<Entity>,
    drag_entity: Option<Entity>,
    drag_origin_transform: Option<Transform>,
    cursor_icon: egui::CursorIcon,
}

impl Default for ViewportInteractionState {
    fn default() -> Self {
        Self {
            gizmo: GizmoState::new(),
            hovered_entity: None,
            drag_entity: None,
            drag_origin_transform: None,
            cursor_icon: egui::CursorIcon::Default,
        }
    }
}

fn gizmo_scale_factor(cam: &EditorCamera, transform: &Transform) -> f32 {
    (cam.position - transform.translation).length().max(1.0) * 0.15
}

fn gizmo_mode_label(mode: GizmoMode) -> &'static str {
    match mode {
        GizmoMode::Translate => "Translate",
        GizmoMode::Rotate => "Rotate",
        GizmoMode::Scale => "Scale",
    }
}

fn gizmo_axis_label(axis: GizmoAxis) -> &'static str {
    match axis {
        GizmoAxis::X => "X",
        GizmoAxis::Y => "Y",
        GizmoAxis::Z => "Z",
    }
}

fn intersect_ray_with_plane(
    ray: &forge_renderer::Ray,
    plane_origin: glam::Vec3,
    plane_normal: glam::Vec3,
) -> Option<glam::Vec3> {
    let denom = ray.direction.dot(plane_normal);
    if denom.abs() < 1e-5 {
        return None;
    }

    let t = (plane_origin - ray.origin).dot(plane_normal) / denom;
    if t < 0.0 {
        return None;
    }

    Some(ray.point_at(t))
}

/// Resolve the material properties (color, metallic, roughness) for a MeshRenderer entity.
///
/// Looks up the material name in the voxel material list first, then falls back
/// to reasonable defaults based on mesh type.
fn resolve_material(
    mr: &MeshRenderer,
    voxel_materials: &[forge_terrain::VoxelMaterial],
    entity_index: usize,
) -> ([f32; 4], f32, f32) {
    // If the MeshRenderer has a material assigned, look it up in voxel materials.
    if let Some(ref mat_name) = mr.material {
        if let Some(mat) = voxel_materials
            .iter()
            .find(|m| m.name.eq_ignore_ascii_case(mat_name))
        {
            return (
                [mat.color[0], mat.color[1], mat.color[2], 1.0],
                mat.metallic,
                mat.roughness,
            );
        }
    }

    // Fallback: defaults based on mesh name.
    let mesh_name = mr.mesh.as_str();
    if mesh_name.contains("plane") {
        ([0.2, 0.6, 0.2, 1.0], 0.0, 0.8)
    } else if mesh_name.contains("capsule") {
        ([0.3, 0.7, 0.8, 1.0], 0.0, 0.5)
    } else {
        // Cycle through default colors for entities without materials.
        match entity_index % 5 {
            0 => ([0.8, 0.15, 0.15, 1.0], 0.9, 0.1),
            1 => ([0.2, 0.6, 0.2, 1.0], 0.0, 0.8),
            2 => ([0.9, 0.7, 0.1, 1.0], 0.7, 0.2),
            3 => ([0.2, 0.3, 0.8, 1.0], 0.0, 0.4),
            _ => ([0.7, 0.7, 0.7, 1.0], 0.3, 0.5),
        }
    }
}

/// Raycast against all voxel chunk meshes and return the closest hit point.
fn raycast_voxel_chunks(
    ray: &forge_renderer::Ray,
    chunk_meshes: &std::collections::HashMap<glam::IVec3, forge_terrain::voxel::chunk::ChunkMesh>,
) -> Option<glam::Vec3> {
    let mut best_t: f32 = f32::MAX;
    let mut best_hit: Option<glam::Vec3> = None;

    for (_chunk_pos, mesh) in chunk_meshes {
        if mesh.indices.is_empty() {
            continue;
        }
        // Iterate triangles
        let mut i = 0;
        while i + 2 < mesh.indices.len() {
            let i0 = mesh.indices[i] as usize;
            let i1 = mesh.indices[i + 1] as usize;
            let i2 = mesh.indices[i + 2] as usize;
            if i0 < mesh.vertices.len() && i1 < mesh.vertices.len() && i2 < mesh.vertices.len() {
                let v0 = glam::Vec3::from(mesh.vertices[i0].position);
                let v1 = glam::Vec3::from(mesh.vertices[i1].position);
                let v2 = glam::Vec3::from(mesh.vertices[i2].position);

                // Möller–Trumbore ray-triangle intersection
                if let Some(t) = ray_triangle_hit(ray, v0, v1, v2) {
                    if t > 0.0 && t < best_t {
                        best_t = t;
                        best_hit = Some(ray.point_at(t));
                    }
                }
            }
            i += 3;
        }
    }
    best_hit
}

/// Möller–Trumbore ray-triangle intersection. Returns t or None.
fn ray_triangle_hit(
    ray: &forge_renderer::Ray,
    v0: glam::Vec3,
    v1: glam::Vec3,
    v2: glam::Vec3,
) -> Option<f32> {
    let edge1 = v1 - v0;
    let edge2 = v2 - v0;
    let h = ray.direction.cross(edge2);
    let a = edge1.dot(h);
    if a.abs() < 1e-7 {
        return None;
    }
    let f = 1.0 / a;
    let s = ray.origin - v0;
    let u = f * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(edge1);
    let v = f * ray.direction.dot(q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = f * edge2.dot(q);
    if t > 1e-5 { Some(t) } else { None }
}

fn paint_viewport_overlays(
    ctx: &egui::Context,
    rect: Rect,
    cam: &EditorCamera,
    overlay: ViewportOverlayState,
    selected_transform: Option<Transform>,
) {
    let painter = ctx
        .layer_painter(LayerId::new(Order::Foreground, Id::new("viewport_overlay")))
        .with_clip_rect(rect);
    let aspect = rect.width().max(1.0) / rect.height().max(1.0);
    let view_proj = cam.projection_matrix(aspect) * cam.view_matrix();

    let mode_text = if overlay.is_dragging_gizmo {
        format!(
            "{} {}",
            gizmo_mode_label(overlay.gizmo_mode),
            overlay.highlighted_axis.map(gizmo_axis_label).unwrap_or(""),
        )
        .trim()
        .to_string()
    } else if let Some(axis) = overlay.highlighted_axis {
        format!(
            "{} ({})",
            gizmo_mode_label(overlay.gizmo_mode),
            gizmo_axis_label(axis)
        )
    } else {
        gizmo_mode_label(overlay.gizmo_mode).to_string()
    };

    painter.text(
        rect.left_top() + egui::vec2(12.0, 12.0),
        Align2::LEFT_TOP,
        mode_text,
        FontId::proportional(13.0),
        Color32::from_gray(215),
    );

    if overlay.show_gizmos {
        if let Some(transform) = selected_transform {
            paint_gizmo_overlay(
                &painter,
                rect,
                view_proj,
                cam,
                transform,
                overlay.gizmo_mode,
                overlay.highlighted_axis,
                overlay.is_dragging_gizmo,
                overlay.gizmo_basis,
            );
        } else {
            painter.text(
                rect.right_top() + egui::vec2(-10.0, 10.0),
                Align2::RIGHT_TOP,
                "Select an entity to use gizmos",
                FontId::proportional(12.0),
                Color32::from_gray(180),
            );
        }
    }
}

fn paint_gizmo_overlay(
    painter: &egui::Painter,
    rect: Rect,
    view_proj: glam::Mat4,
    cam: &EditorCamera,
    transform: Transform,
    gizmo_mode: GizmoMode,
    highlighted_axis: Option<GizmoAxis>,
    is_dragging_gizmo: bool,
    basis: glam::Quat,
) {
    let scale_factor = gizmo_scale_factor(cam, &transform);
    let mut gizmo = GizmoState::new();
    gizmo.mode = gizmo_mode;
    gizmo.active_axis = highlighted_axis;
    gizmo.is_dragging = is_dragging_gizmo;

    for line in gizmo.generate_lines(&transform, scale_factor, basis) {
        let color = color32_from_linear_rgba(line.color);
        paint_projected_segment(
            painter,
            rect,
            view_proj,
            line.start,
            line.end,
            Stroke::new(if highlighted_axis.is_some() { 2.4 } else { 2.0 }, color),
        );
    }

    if let Some(origin) = project_to_viewport(rect, view_proj, transform.translation) {
        painter.circle_filled(
            origin,
            4.5,
            Color32::from_rgba_premultiplied(240, 240, 240, 220),
        );
    }

    for axis in [GizmoAxis::X, GizmoAxis::Y, GizmoAxis::Z] {
        let tip = transform.translation
            + GizmoState::axis_world_direction(axis, basis) * scale_factor * 1.05;
        if let Some(pos) = project_to_viewport(rect, view_proj, tip) {
            let color = if highlighted_axis == Some(axis) {
                Color32::from_rgb(255, 232, 128)
            } else {
                color32_from_linear_rgba(axis.color())
            };
            painter.text(
                pos,
                Align2::CENTER_CENTER,
                gizmo_axis_label(axis),
                FontId::proportional(if highlighted_axis == Some(axis) {
                    15.0
                } else {
                    13.0
                }),
                color,
            );
        }
    }
}

fn paint_projected_segment(
    painter: &egui::Painter,
    rect: Rect,
    view_proj: glam::Mat4,
    start: glam::Vec3,
    end: glam::Vec3,
    stroke: Stroke,
) {
    let Some(start) = project_to_viewport(rect, view_proj, start) else {
        return;
    };
    let Some(end) = project_to_viewport(rect, view_proj, end) else {
        return;
    };

    painter.line_segment([start, end], stroke);
}

fn project_to_viewport(rect: Rect, view_proj: glam::Mat4, point: glam::Vec3) -> Option<Pos2> {
    let clip = view_proj * point.extend(1.0);
    if clip.w <= 0.0 {
        return None;
    }

    let ndc = clip.truncate() / clip.w;
    let x = rect.left() + ((ndc.x + 1.0) * 0.5) * rect.width();
    let y = rect.top() + ((1.0 - ndc.y) * 0.5) * rect.height();
    Some(egui::pos2(x, y))
}

fn color32_from_linear_rgba(color: [f32; 4]) -> Color32 {
    let to_u8 = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_premultiplied(
        to_u8(color[0]),
        to_u8(color[1]),
        to_u8(color[2]),
        to_u8(color[3]),
    )
}

fn apply_forge_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let mut v = egui::Visuals::dark();

    // Industrial graphite palette inspired by contemporary game editors.
    v.window_fill = egui::Color32::from_rgb(17, 19, 23);
    v.panel_fill = egui::Color32::from_rgb(23, 26, 31);
    v.faint_bg_color = egui::Color32::from_rgb(31, 35, 42);
    v.extreme_bg_color = egui::Color32::from_rgb(13, 15, 19);
    v.code_bg_color = egui::Color32::from_rgb(24, 28, 34);
    v.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(31, 35, 42);
    v.widgets.inactive.bg_fill = egui::Color32::from_rgb(39, 44, 52);
    v.widgets.hovered.bg_fill = egui::Color32::from_rgb(50, 57, 68);
    v.widgets.active.bg_fill = egui::Color32::from_rgb(68, 111, 193);
    v.selection.bg_fill = egui::Color32::from_rgb(56, 95, 173);
    v.selection.stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);

    // Text colors
    v.widgets.noninteractive.fg_stroke =
        egui::Stroke::new(1.0, egui::Color32::from_rgb(154, 160, 171));
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(228, 231, 236));
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(255, 255, 255));
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);

    // Moderately squared corners feel closer to DCC/editor chrome than rounded consumer UI.
    v.window_corner_radius = egui::CornerRadius::same(4);
    v.menu_corner_radius = egui::CornerRadius::same(4);
    v.widgets.noninteractive.corner_radius = egui::CornerRadius::same(3);
    v.widgets.inactive.corner_radius = egui::CornerRadius::same(3);
    v.widgets.hovered.corner_radius = egui::CornerRadius::same(3);
    v.widgets.active.corner_radius = egui::CornerRadius::same(3);

    // Subtle borders
    v.widgets.noninteractive.bg_stroke =
        egui::Stroke::new(0.5, egui::Color32::from_rgb(40, 45, 52));
    v.widgets.inactive.bg_stroke = egui::Stroke::new(0.5, egui::Color32::from_rgb(48, 54, 63));
    v.widgets.hovered.bg_stroke = egui::Stroke::new(0.5, egui::Color32::from_rgb(67, 75, 88));
    v.widgets.active.bg_stroke = egui::Stroke::new(0.5, egui::Color32::from_rgb(80, 126, 213));

    style.visuals = v;

    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.indent = 18.0;
    style.spacing.window_margin = egui::Margin::same(10);
    style.spacing.slider_width = 140.0;

    ctx.set_style(style);
}

/// RTS-style input handler for the top-down play-mode camera.
///
/// Reads `InputState` and `Time` from the world, then mutates `GameCameraState.top_down`:
/// - WASD pans the pivot on the XZ plane (yaw-relative)
/// - Scroll wheel zooms (adjusts height)
/// - Q / E rotate yaw
/// - RMB horizontal drag also rotates yaw
fn top_down_camera_input(world: &mut World) {
    let is_top_down = world
        .resource::<GameCameraState>()
        .is_some_and(|s| s.active && s.mode == GameCameraMode::TopDown);
    if !is_top_down {
        return;
    }

    let dt = world
        .resource::<forge_core::Time>()
        .map(|t| t.delta_seconds())
        .unwrap_or(1.0 / 60.0);

    let inputs = world.resource::<forge_input::InputState>().map(|i| {
        let w = i.key_pressed(forge_input::KeyCode::W);
        let s = i.key_pressed(forge_input::KeyCode::S);
        let a = i.key_pressed(forge_input::KeyCode::A);
        let d = i.key_pressed(forge_input::KeyCode::D);
        let q = i.key_pressed(forge_input::KeyCode::Q);
        let e = i.key_pressed(forge_input::KeyCode::E);
        let scroll_y = i.scroll_delta().1 as f32;
        let rmb = i.mouse_pressed(forge_input::MouseButton::Right);
        let (mdx, _mdy) = i.mouse_delta();
        (w, s, a, d, q, e, scroll_y, rmb, mdx as f32)
    });

    let Some((w, s, a, d, q, e, scroll_y, rmb, mouse_dx)) = inputs else {
        return;
    };

    if let Some(state) = world.resource_mut::<GameCameraState>() {
        let td = &mut state.top_down;

        // Pan: WASD moves pivot on XZ plane, forward/right relative to current yaw.
        let speed = td.pan_speed * dt;
        let (sin_y, cos_y) = td.yaw.sin_cos();
        let fwd_x = sin_y;
        let fwd_z = cos_y;
        let right_x = cos_y;
        let right_z = -sin_y;
        if w {
            td.pivot.x -= fwd_x * speed;
            td.pivot.z -= fwd_z * speed;
        }
        if s {
            td.pivot.x += fwd_x * speed;
            td.pivot.z += fwd_z * speed;
        }
        if d {
            td.pivot.x += right_x * speed;
            td.pivot.z += right_z * speed;
        }
        if a {
            td.pivot.x -= right_x * speed;
            td.pivot.z -= right_z * speed;
        }

        // Zoom: scroll changes height within configured bounds.
        if scroll_y.abs() > 0.001 {
            let zoom_speed = td.pan_speed * 0.4;
            td.height = (td.height - scroll_y * zoom_speed).clamp(td.zoom_min, td.zoom_max);
        }

        // Rotate yaw: Q/E keys (~85 °/sec) or RMB horizontal drag.
        let rot_speed = std::f32::consts::PI * 0.9 * dt;
        if q {
            td.yaw -= rot_speed;
        }
        if e {
            td.yaw += rot_speed;
        }
        if rmb && mouse_dx.abs() > 0.001 {
            td.yaw += mouse_dx * 0.005;
        }
    }
}

fn update_play_input_map(world: &mut World) {
    let mut map_taken = world
        .resource_mut::<forge_input::InputMap>()
        .map(|map| std::mem::replace(map, forge_input::InputMap::new()));
    if let Some(mut map) = map_taken.take() {
        if let Some(input) = world.resource::<forge_input::InputState>() {
            map.update(input);
        }
        world.insert_resource(map);
    }
}

fn update_player_intent_from_input(world: &mut World) {
    forge_gameplay::init_interaction_system(world);
    let interact_pressed = world
        .resource::<forge_input::InputMap>()
        .is_some_and(|map| map.action_just_pressed("Interact"));
    if let Some(intent) = world.resource_mut::<forge_gameplay::PlayerIntent>() {
        intent.interact_pressed = interact_pressed;
    }
}

fn run_gameplay_interaction_systems(world: &mut World) {
    forge_gameplay::interaction_target_system(world);
    forge_gameplay::interaction_dispatch_system(world);
    forge_gameplay::clear_player_intent_system(world);
}

struct App {
    win: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    ectx: egui::Context,
    es: Option<egui_winit::State>,
    er: Option<egui_wgpu::Renderer>,
    s3d: Option<Scene3D>,
    vtex: Option<egui::TextureId>,
    ed: EditorApp,
    world: World,
    // Camera
    cam: EditorCamera,
    // Input state
    keys_pressed: HashSet<&'static str>,
    mouse_buttons: HashSet<u8>,
    mouse_delta: (f32, f32),
    scroll_delta: f32,
    last_cursor_pos: Option<(f32, f32)>,
    left_mouse_was_down: bool,
    viewport_interaction: ViewportInteractionState,
    last_frame_time: Instant,
    next_redraw_at: Instant,
    hot_reload: HotReloadState,
    cursor_locked: bool,
    mcp_bridge: Option<forge_mcp::EngineBridgeHandle>,
    /// Shared state for child viewports (multi-window support).
    viewport_shared: Arc<Mutex<ViewportSharedState>>,
    /// Whether the immediate viewport renderer has been registered.
    viewport_renderer_registered: bool,
}

fn configure_editor_project_paths(editor: &mut EditorApp, project_root: &Path) {
    let asset_root = project_root.join("assets");
    let _ = std::fs::create_dir_all(&asset_root);
    editor.content_drawer.asset_root = asset_root.clone();
    editor.content_drawer.current_path = asset_root;
    editor.content_drawer.needs_refresh = true;
}

fn first_named_entity(world: &World) -> Option<Entity> {
    let mut query = QueryState::<(Entity, &EntityName)>::new(world);
    query
        .collect(world)
        .into_iter()
        .map(|(entity, _)| entity)
        .next()
}

fn build_default_editor_world() -> (World, Option<Entity>) {
    let mut world = World::new();
    EditorApp::new_scene(&mut world);
    world.insert_resource(forge_physics::PhysicsWorld::with_default_gravity());
    world.insert_resource(forge_scripting::ScriptEngine::new());

    let cube_entity = world.spawn(EntityName("Cube".into()));
    world.insert(
        cube_entity,
        Transform::from_translation(forge_math::Vec3::new(0.0, 1.0, 0.0)),
    );
    world.insert(cube_entity, MeshRenderer::new("cube"));
    world.insert(
        cube_entity,
        forge_physics::RigidBody {
            body_type: forge_physics::RigidBodyType::Dynamic,
            mass: 1.0,
            ..Default::default()
        },
    );
    world.insert(
        cube_entity,
        forge_physics::Collider {
            shape: forge_physics::ColliderShape::Box {
                half_extents: glam::Vec3::ONE,
            },
            ..Default::default()
        },
    );

    let floor_entity = world.spawn(EntityName("Floor".into()));
    world.insert(
        floor_entity,
        Transform {
            translation: forge_math::Vec3::ZERO,
            scale: forge_math::Vec3::new(10.0, 0.05, 10.0),
            ..Default::default()
        },
    );
    world.insert(floor_entity, MeshRenderer::new("plane"));
    world.insert(
        floor_entity,
        forge_physics::RigidBody {
            body_type: forge_physics::RigidBodyType::Fixed,
            ..Default::default()
        },
    );
    world.insert(
        floor_entity,
        forge_physics::Collider {
            shape: forge_physics::ColliderShape::Box {
                half_extents: glam::Vec3::new(10.0, 0.025, 10.0),
            },
            ..Default::default()
        },
    );

    let spawn_point = world.spawn(EntityName("Spawn Point".into()));
    world.insert(
        spawn_point,
        Transform::from_translation(forge_math::Vec3::new(0.0, 1.0, 0.0)),
    );
    world.insert(
        spawn_point,
        forge_physics::SpawnPoint {
            is_default: true,
            label: "Spawn Point".into(),
            player_class: String::new(),
        },
    );
    world.insert(spawn_point, MeshRenderer::new("capsule"));

    for (index, height) in [4.0f32, 6.0, 8.0].iter().enumerate() {
        let entity = world.spawn(EntityName(format!("Cube {}", index + 2)));
        world.insert(
            entity,
            Transform::from_translation(forge_math::Vec3::new(0.0, *height, 0.0)),
        );
        world.insert(entity, MeshRenderer::new("cube"));
        world.insert(
            entity,
            forge_physics::RigidBody {
                body_type: forge_physics::RigidBodyType::Dynamic,
                mass: 1.0,
                ..Default::default()
            },
        );
        world.insert(
            entity,
            forge_physics::Collider {
                shape: forge_physics::ColliderShape::Box {
                    half_extents: glam::Vec3::ONE,
                },
                ..Default::default()
            },
        );
    }

    (world, Some(cube_entity))
}

fn load_project_editor_world(
    project: &ForgeProject,
) -> Result<(World, Option<Entity>, PathBuf), String> {
    let scene_path = project.default_scene_path();
    let scene = forge_scene::load_scene(&scene_path).map_err(|error| {
        format!(
            "Failed to load default scene {}: {}",
            scene_path.display(),
            error
        )
    })?;

    let mut world = World::new();
    world.insert_resource(forge_physics::PhysicsWorld::with_default_gravity());
    world.insert_resource(forge_scripting::ScriptEngine::new());

    forge_scene::SceneSpawner::new()
        .spawn_scene(&mut world, &scene)
        .map_err(|error| format!("Failed to spawn scene {}: {}", scene_path.display(), error))?;

    let selected_entity = first_named_entity(&world);
    Ok((world, selected_entity, scene_path))
}

impl App {
    fn new(project_root: PathBuf) -> Self {
        let mut ed = EditorApp::new();
        let project_root = std::fs::canonicalize(&project_root).unwrap_or(project_root);
        configure_editor_project_paths(&mut ed, &project_root);

        let manifest_exists = project_root.join("project.ron").is_file();
        let (w, selected_entity) = if manifest_exists {
            match ForgeProject::load(&project_root) {
                Ok(project) => match load_project_editor_world(&project) {
                    Ok((world, selected_entity, scene_path)) => {
                        ed.current_scene_path = Some(scene_path);
                        (world, selected_entity)
                    }
                    Err(error) => {
                        tracing::warn!("{}", error);
                        build_default_editor_world()
                    }
                },
                Err(error) => {
                    tracing::warn!("Falling back to default editor world: {}", error);
                    build_default_editor_world()
                }
            }
        } else {
            tracing::info!(
                "No project.ron at {}; starting editor with default world",
                project_root.display()
            );
            build_default_editor_world()
        };

        if let Some(entity) = selected_entity {
            ed.selection.select(entity);
        }

        // Create MCP bridge — the engine handle stays here, the MCP side is
        // held on a background thread ready for a server to connect.
        let (mcp_bridge, engine_handle) = forge_mcp::create_bridge();
        std::thread::spawn(move || {
            // Hold the McpBridge on a background thread.
            // An MCP server (stdio JSON-RPC) can be wired in here later via
            // ForgeServer::new(Arc::new(mcp_bridge)).
            let _bridge = mcp_bridge;
            // Block forever so the sender stays alive.
            std::thread::park();
        });

        let hot_reload = HotReloadState::new(&project_root);

        Self {
            win: None,
            gpu: None,
            ectx: egui::Context::default(),
            es: None,
            er: None,
            s3d: None,
            vtex: None,
            ed,
            world: w,
            cam: EditorCamera::default(),
            keys_pressed: HashSet::new(),
            mouse_buttons: HashSet::new(),
            mouse_delta: (0.0, 0.0),
            scroll_delta: 0.0,
            last_cursor_pos: None,
            left_mouse_was_down: false,
            viewport_interaction: ViewportInteractionState::default(),
            last_frame_time: Instant::now(),
            next_redraw_at: Instant::now(),
            hot_reload,
            cursor_locked: false,
            mcp_bridge: Some(engine_handle),
            viewport_shared: Arc::new(Mutex::new(ViewportSharedState {
                device: None,
                queue: None,
                instance: None,
                surface_format: wgpu::TextureFormat::Bgra8UnormSrgb,
                children: HashMap::new(),
                window_to_viewport: HashMap::new(),
            })),
            viewport_renderer_registered: false,
        }
    }
}
impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.win.is_some() {
            return;
        }
        let w = Arc::new(
            el.create_window(
                WindowAttributes::default()
                    .with_title("Forge Editor")
                    .with_inner_size(winit::dpi::LogicalSize::new(1600, 900)),
            )
            .unwrap(),
        );
        let inst = Arc::new(wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..Default::default()
        }));
        let sf = inst.create_surface(w.clone()).unwrap();
        let ad = pollster::block_on(inst.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&sf),
            force_fallback_adapter: false,
        }))
        .unwrap();
        println!("GPU: {}", ad.get_info().name);
        let (dv, qu) = pollster::block_on(ad.request_device(&wgpu::DeviceDescriptor {
            label: Some("ed"),
            ..Default::default()
        }))
        .unwrap();
        let dv = Arc::new(dv);
        let qu = Arc::new(qu);
        let caps = sf.get_capabilities(&ad);
        let fmt = caps
            .formats
            .iter()
            .find(|f| f.is_srgb())
            .copied()
            .unwrap_or(caps.formats[0]);
        let sz = w.inner_size();
        let sc = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: fmt,
            width: sz.width.max(1),
            height: sz.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        sf.configure(&dv, &sc);
        self.es = Some(egui_winit::State::new(
            self.ectx.clone(),
            egui::ViewportId::ROOT,
            &w,
            Some(w.scale_factor() as f32),
            None,
            Some(2048),
        ));
        self.er = Some(egui_wgpu::Renderer::new(
            &dv,
            fmt,
            egui_wgpu::RendererOptions::default(),
        ));
        self.s3d = Some(Scene3D::new(&dv, &qu));
        self.gpu = Some(Gpu {
            dev: dv.clone(),
            queue: qu.clone(),
            surf: sf,
            scfg: sc,
        });

        // ── Multi-viewport setup ──────────────────────────────────────────
        // Populate the shared viewport state now that GPU resources exist.
        {
            let mut shared = self
                .viewport_shared
                .lock()
                .unwrap_or_else(recover_viewport_poison);
            shared.device = Some(dv);
            shared.queue = Some(qu);
            shared.instance = Some(inst);
            shared.surface_format = fmt;
        }

        // Register the immediate-viewport renderer once.
        if !self.viewport_renderer_registered {
            let shared = Arc::clone(&self.viewport_shared);
            egui::Context::set_immediate_viewport_renderer(move |ctx, mut viewport| {
                let viewport_id = viewport.ids.this;
                let builder = viewport.builder.clone();

                // Ensure the child OS window + GPU surface exist.
                {
                    let mut state = shared.lock().unwrap_or_else(recover_viewport_poison);
                    if !state.ensure_child(viewport_id, &builder, ctx) {
                        // Could not create the window — fall back to embedded.
                        (viewport.viewport_ui_cb)(ctx);
                        return;
                    }
                }

                // Take egui input for this child viewport's window.
                let raw_input = {
                    let mut state = shared.lock().unwrap_or_else(recover_viewport_poison);
                    let child = state.children.get_mut(&viewport_id).unwrap();
                    let mut info = egui::ViewportInfo::default();
                    egui_winit::update_viewport_info(&mut info, ctx, &child.window, true);
                    let mut input = child.egui_state.take_egui_input(&child.window);
                    input.viewports.insert(viewport_id, info);
                    input
                };

                // Run the egui UI for this viewport.
                let full_output = ctx.run(raw_input, |ctx| {
                    (viewport.viewport_ui_cb)(ctx);
                });

                // Handle platform output (cursors, IME, clipboard, etc).
                {
                    let mut state = shared.lock().unwrap_or_else(recover_viewport_poison);
                    let child = state.children.get_mut(&viewport_id).unwrap();
                    child
                        .egui_state
                        .handle_platform_output(&child.window, full_output.platform_output.clone());
                }

                // Tessellate and paint.
                let ppp = ctx.pixels_per_point();
                let primitives = ctx.tessellate(full_output.shapes, ppp);
                {
                    let mut state = shared.lock().unwrap_or_else(recover_viewport_poison);
                    state.paint_child_tessellated(
                        viewport_id,
                        &primitives,
                        &full_output.textures_delta,
                        ppp,
                    );
                }

                // Process viewport commands (close, resize, etc).
                for (vid, output) in &full_output.viewport_output {
                    if *vid == viewport_id {
                        let state = shared.lock().unwrap_or_else(recover_viewport_poison);
                        if let Some(child) = state.children.get(&viewport_id) {
                            let mut info = egui::ViewportInfo::default();
                            egui_winit::update_viewport_info(&mut info, ctx, &child.window, true);
                            let mut actions = Vec::new();
                            egui_winit::process_viewport_commands(
                                ctx,
                                &mut info,
                                output.commands.clone(),
                                &child.window,
                                &mut actions,
                            );
                        }
                    }
                }
            });

            // Tell egui to use native windows for viewports instead of embedding.
            self.ectx.set_embed_viewports(false);
            self.viewport_renderer_registered = true;
        }

        apply_forge_theme(&self.ectx);
        self.next_redraw_at = Instant::now();
        w.request_redraw();
        self.win = Some(w);
    }
    fn window_event(&mut self, el: &ActiveEventLoop, wid: WindowId, ev: WindowEvent) {
        // Set the event loop pointer so child-viewport creation can work.
        ACTIVE_EVENT_LOOP.with(|cell| {
            *cell.borrow_mut() = Some(el as *const ActiveEventLoop);
        });

        // ── Route events to child viewports ───────────────────────────────
        let is_child_event = {
            let shared = self
                .viewport_shared
                .lock()
                .unwrap_or_else(recover_viewport_poison);
            shared.window_to_viewport.contains_key(&wid)
        };
        if is_child_event {
            // Forward the event to the child viewport's egui_winit::State.
            let viewport_id = {
                let shared = self
                    .viewport_shared
                    .lock()
                    .unwrap_or_else(recover_viewport_poison);
                *shared.window_to_viewport.get(&wid).unwrap()
            };
            match &ev {
                WindowEvent::CloseRequested => {
                    // Signal the egui viewport that a close was requested.
                    self.ectx
                        .send_viewport_cmd_to(viewport_id, egui::ViewportCommand::Close);
                    // Also immediately destroy the child window so it disappears now
                    // (don't wait for the next frame's UI callback to detect close_requested).
                    {
                        let mut shared = self
                            .viewport_shared
                            .lock()
                            .unwrap_or_else(recover_viewport_poison);
                        shared.remove_child(viewport_id);
                    }
                    // Request a main window repaint so the next frame runs promptly.
                    if let Some(main_win) = self.win.as_ref() {
                        main_win.request_redraw();
                    }
                    ACTIVE_EVENT_LOOP.with(|cell| *cell.borrow_mut() = None);
                    return;
                }
                WindowEvent::Resized(size) => {
                    if size.width > 0 && size.height > 0 {
                        let mut shared = self
                            .viewport_shared
                            .lock()
                            .unwrap_or_else(recover_viewport_poison);
                        let device = shared.device.clone();
                        if let Some(child) = shared.children.get_mut(&viewport_id) {
                            child.surface_config.width = size.width;
                            child.surface_config.height = size.height;
                            if let Some(ref device) = device {
                                child.surface.configure(device, &child.surface_config);
                            }
                        }
                    }
                }
                WindowEvent::RedrawRequested => {
                    // Child viewport redraws are driven by the immediate renderer
                    // during the main window's frame(). Request a main-window repaint
                    // so the child gets re-rendered next frame.
                    if let Some(main_win) = self.win.as_ref() {
                        main_win.request_redraw();
                    }
                }
                _ => {}
            }
            // Forward to egui_winit for the child.
            {
                let mut shared = self
                    .viewport_shared
                    .lock()
                    .unwrap_or_else(recover_viewport_poison);
                if let Some(child) = shared.children.get_mut(&viewport_id) {
                    let _ = child.egui_state.on_window_event(&child.window, &ev);
                }
            }
            ACTIVE_EVENT_LOOP.with(|cell| *cell.borrow_mut() = None);
            return;
        }

        let Some(w) = self.win.as_ref() else {
            ACTIVE_EVENT_LOOP.with(|cell| *cell.borrow_mut() = None);
            return;
        };

        // Capture input events BEFORE passing to egui
        match &ev {
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    if let Some(name) = key_name(code) {
                        match event.state {
                            ElementState::Pressed => {
                                self.keys_pressed.insert(name);
                            }
                            ElementState::Released => {
                                self.keys_pressed.remove(name);
                            }
                        }
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if let Some(id) = mouse_button_id(*button) {
                    match state {
                        ElementState::Pressed => {
                            self.mouse_buttons.insert(id);
                        }
                        ElementState::Released => {
                            self.mouse_buttons.remove(&id);
                        }
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let pos = (position.x as f32, position.y as f32);
                // Only accumulate cursor-position delta for the editor camera.
                // When the cursor is locked in play mode, raw motion comes via
                // DeviceEvent::MouseMotion instead (CursorMoved reports near-zero
                // deltas because the OS clamps the cursor in place).
                if !self.cursor_locked {
                    if let Some(last) = self.last_cursor_pos {
                        self.mouse_delta.0 += pos.0 - last.0;
                        self.mouse_delta.1 += pos.1 - last.1;
                    }
                }
                self.last_cursor_pos = Some(pos);
            }
            WindowEvent::MouseWheel { delta, .. } => match delta {
                MouseScrollDelta::LineDelta(_, y) => {
                    self.scroll_delta += y;
                }
                MouseScrollDelta::PixelDelta(p) => {
                    self.scroll_delta += p.y as f32 * 0.1;
                }
            },
            _ => {}
        }

        // Forward input events to the play-mode InputState resource.
        if self.ed.play_mode.is_playing() {
            let is_playing = true;
            match &ev {
                WindowEvent::KeyboardInput { event, .. } => {
                    if is_playing {
                        if let PhysicalKey::Code(code) = event.physical_key {
                            // Intercept Escape to toggle cursor lock
                            if code == winit::keyboard::KeyCode::Escape
                                && event.state == ElementState::Pressed
                            {
                                self.cursor_locked = !self.cursor_locked;
                                if let Some(w) = self.win.as_ref() {
                                    if self.cursor_locked {
                                        let _ = w
                                            .set_cursor_grab(
                                                winit::window::CursorGrabMode::Confined,
                                            )
                                            .or_else(|_| {
                                                w.set_cursor_grab(
                                                    winit::window::CursorGrabMode::Locked,
                                                )
                                            });
                                        w.set_cursor_visible(false);
                                    } else {
                                        let _ =
                                            w.set_cursor_grab(winit::window::CursorGrabMode::None);
                                        w.set_cursor_visible(true);
                                    }
                                }
                                return; // Don't forward Escape to game input
                            }
                            if let Some(fk) = winit_to_forge_key(code) {
                                let raw = match event.state {
                                    ElementState::Pressed => {
                                        forge_input::state::RawInputEvent::KeyPressed(fk)
                                    }
                                    ElementState::Released => {
                                        forge_input::state::RawInputEvent::KeyReleased(fk)
                                    }
                                };
                                if let Some(input) =
                                    self.world.resource_mut::<forge_input::InputState>()
                                {
                                    input.process_event(&raw);
                                }
                            }
                        }
                    }
                }
                WindowEvent::MouseInput { state, button, .. } => {
                    let btn = match button {
                        winit::event::MouseButton::Left => forge_input::MouseButton::Left,
                        winit::event::MouseButton::Right => forge_input::MouseButton::Right,
                        winit::event::MouseButton::Middle => forge_input::MouseButton::Middle,
                        winit::event::MouseButton::Back => forge_input::MouseButton::Back,
                        winit::event::MouseButton::Forward => forge_input::MouseButton::Forward,
                        winit::event::MouseButton::Other(id) => {
                            forge_input::MouseButton::Other(*id)
                        }
                    };
                    let raw = match state {
                        ElementState::Pressed => {
                            forge_input::state::RawInputEvent::MousePressed(btn)
                        }
                        ElementState::Released => {
                            forge_input::state::RawInputEvent::MouseReleased(btn)
                        }
                    };
                    if let Some(input) = self.world.resource_mut::<forge_input::InputState>() {
                        input.process_event(&raw);
                    }
                }
                WindowEvent::CursorMoved { .. } => {
                    // Mouse delta is accumulated in self.mouse_delta above;
                    // we send it to InputState in the frame() function instead.
                }
                _ => {}
            }
        }

        if let Some(s) = self.es.as_mut() {
            if s.on_window_event(w, &ev).consumed {
                ACTIVE_EVENT_LOOP.with(|cell| *cell.borrow_mut() = None);
                return;
            }
        }
        match ev {
            WindowEvent::CloseRequested => {
                // Close all child viewports before exiting.
                {
                    let mut shared = self
                        .viewport_shared
                        .lock()
                        .unwrap_or_else(recover_viewport_poison);
                    shared.children.clear();
                    shared.window_to_viewport.clear();
                }
                el.exit();
            }
            WindowEvent::Resized(s) => {
                if let Some(g) = self.gpu.as_mut() {
                    g.scfg.width = s.width.max(1);
                    g.scfg.height = s.height.max(1);
                    g.surf.configure(&g.dev, &g.scfg);
                }
            }
            WindowEvent::RedrawRequested => {
                self.frame();
                self.next_redraw_at = Instant::now() + TARGET_FRAME_TIME;
            }
            _ => {}
        }
        ACTIVE_EVENT_LOOP.with(|cell| *cell.borrow_mut() = None);
    }
    fn device_event(&mut self, _el: &ActiveEventLoop, _did: DeviceId, ev: DeviceEvent) {
        // Raw mouse motion is only used during play mode with a locked cursor.
        // CursorMoved (WindowEvent) is unreliable when the OS clamps the cursor
        // in place — DeviceEvent::MouseMotion provides the true delta instead.
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = ev {
            if self.cursor_locked {
                self.mouse_delta.0 += dx as f32;
                self.mouse_delta.1 += dy as f32;
            }
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        if now >= self.next_redraw_at {
            self.next_redraw_at = now + TARGET_FRAME_TIME;
            if let Some(w) = self.win.as_ref() {
                w.request_redraw();
            }
            // Also request redraws for all child viewports.
            if let Ok(shared) = self.viewport_shared.lock() {
                for child in shared.children.values() {
                    child.window.request_redraw();
                }
            }
        }
        el.set_control_flow(ControlFlow::WaitUntil(self.next_redraw_at));
    }
}
impl App {
    fn viewport_pointer_pos(&self) -> Option<Pos2> {
        let (cx, cy) = self.last_cursor_pos?;
        let pixels_per_point = self.ectx.pixels_per_point();
        Some(egui::pos2(cx / pixels_per_point, cy / pixels_per_point))
    }

    fn viewport_ray(&self, rect: Rect, cursor: Pos2) -> forge_renderer::Ray {
        self.cam.screen_to_ray(
            cursor.x - rect.left(),
            cursor.y - rect.top(),
            rect.width().max(1.0),
            rect.height().max(1.0),
        )
    }

    fn selected_entity_transform(&self) -> Option<(Entity, Transform)> {
        let entity = self.ed.selection.primary()?;
        let transform = self.world.get::<Transform>(entity).copied()?;
        Some((entity, transform))
    }

    fn clear_gizmo_drag(&mut self) {
        self.viewport_interaction.gizmo.end_drag();
        self.viewport_interaction.drag_entity = None;
        self.viewport_interaction.drag_origin_transform = None;
    }

    /// Compute the basis quaternion to apply to the gizmo axes for the
    /// currently selected entity. World space when the toolbar toggle is off,
    /// the entity's rotation when on.
    fn current_gizmo_basis(&self, transform: &Transform) -> glam::Quat {
        if self.ed.viewport_toolbar.local_space {
            transform.rotation.normalize()
        } else {
            glam::Quat::IDENTITY
        }
    }

    /// Translation snap step (world units) — `0.0` when snap is disabled.
    /// Rotate / scale snap is deferred until the toolbar exposes them
    /// independently; for now they always run unsnapped.
    fn current_translate_snap_step(&self) -> f32 {
        if self.ed.viewport_toolbar.snap_enabled {
            self.ed.viewport_toolbar.snap_grid_size.max(0.0)
        } else {
            0.0
        }
    }

    fn begin_gizmo_drag(
        &mut self,
        entity: Entity,
        transform: Transform,
        axis: GizmoAxis,
        ray: &forge_renderer::Ray,
    ) {
        self.viewport_interaction.drag_entity = Some(entity);
        self.viewport_interaction.drag_origin_transform = Some(transform);
        self.viewport_interaction.gizmo.mode = self.ed.viewport.gizmo_mode;

        let basis = self.current_gizmo_basis(&transform);
        let snap_step = match self.ed.viewport.gizmo_mode {
            GizmoMode::Translate => self.current_translate_snap_step(),
            GizmoMode::Rotate | GizmoMode::Scale => 0.0,
        };
        self.viewport_interaction
            .gizmo
            .begin_drag(axis, ray, &transform, basis, snap_step);
    }

    fn apply_gizmo_drag(&mut self, ray: &forge_renderer::Ray) {
        let Some(entity) = self.viewport_interaction.drag_entity else {
            return;
        };
        let Some(origin_transform) = self.viewport_interaction.drag_origin_transform else {
            return;
        };
        // Compute the new transform against the snapshot — never against the
        // live transform — so frame-to-frame snap quantization doesn't compound.
        let new_transform = match self.viewport_interaction.gizmo.mode {
            GizmoMode::Translate => {
                let delta = self
                    .viewport_interaction
                    .gizmo
                    .compute_drag_delta(ray, &origin_transform);
                Transform {
                    translation: origin_transform.translation + delta,
                    ..origin_transform
                }
            }
            GizmoMode::Rotate => {
                let angle = self
                    .viewport_interaction
                    .gizmo
                    .compute_drag_angle(ray, &origin_transform);
                if let Some(axis) = self.viewport_interaction.gizmo.active_axis {
                    let basis = self.current_gizmo_basis(&origin_transform);
                    let axis_dir = GizmoState::axis_world_direction(axis, basis);
                    if axis_dir == glam::Vec3::ZERO {
                        origin_transform
                    } else {
                        let q = glam::Quat::from_axis_angle(axis_dir, angle);
                        Transform {
                            rotation: (q * origin_transform.rotation).normalize(),
                            ..origin_transform
                        }
                    }
                } else {
                    origin_transform
                }
            }
            GizmoMode::Scale => {
                let factor = self
                    .viewport_interaction
                    .gizmo
                    .compute_drag_scale(ray, &origin_transform);
                // Clamp to a small positive minimum so a drag past the origin
                // doesn't flip the entity inside-out.
                let clamped = glam::Vec3::new(
                    (origin_transform.scale.x * factor.x).max(0.05),
                    (origin_transform.scale.y * factor.y).max(0.05),
                    (origin_transform.scale.z * factor.z).max(0.05),
                );
                Transform {
                    scale: clamped,
                    ..origin_transform
                }
            }
        };
        if let Some(transform) = self.world.get_mut::<Transform>(entity) {
            *transform = new_transform;
        } else {
            self.clear_gizmo_drag();
        }
    }

    fn update_viewport_interaction(
        &mut self,
        viewport_hovered: bool,
        cursor_pos: Option<Pos2>,
        left_pressed: bool,
        left_released: bool,
    ) {
        if !self.viewport_interaction.gizmo.is_dragging {
            self.viewport_interaction.gizmo.mode = self.ed.viewport.gizmo_mode;
        }
        self.viewport_interaction.hovered_entity = None;
        self.viewport_interaction.cursor_icon = egui::CursorIcon::Default;

        if left_released {
            // If a gizmo drag just ended, record the transform change for undo.
            if self.viewport_interaction.gizmo.is_dragging {
                if let (Some(entity), Some(old_transform)) = (
                    self.viewport_interaction.drag_entity,
                    self.viewport_interaction.drag_origin_transform,
                ) {
                    if let Some(&new_transform) = self.world.get::<Transform>(entity) {
                        // Only record if the transform actually changed.
                        if (new_transform.translation - old_transform.translation).length_squared()
                            > 1e-8
                            || (new_transform.scale - old_transform.scale).length_squared() > 1e-8
                            || new_transform.rotation != old_transform.rotation
                        {
                            let mode = self.viewport_interaction.gizmo.mode;
                            let desc = match mode {
                                GizmoMode::Translate => "Move entity",
                                GizmoMode::Rotate => "Rotate entity",
                                GizmoMode::Scale => "Scale entity",
                            };
                            let cmd = TransformCommand::new(entity, old_transform, new_transform)
                                .with_description(desc);
                            // push without re-executing (the transform is already applied)
                            self.ed.undo_stack.push_executed(Box::new(cmd));
                        }
                    }
                }
            }
            self.clear_gizmo_drag();
        }

        let Some(rect) = self.ed.viewport.viewport_rect else {
            return;
        };

        let cursor = if self.viewport_interaction.gizmo.is_dragging {
            cursor_pos
        } else {
            cursor_pos.filter(|cursor| rect.contains(*cursor))
        };
        let Some(cursor) = cursor else {
            if !self.viewport_interaction.gizmo.is_dragging {
                self.viewport_interaction.gizmo.active_axis = None;
            }
            return;
        };

        let ray = self.viewport_ray(rect, cursor);
        let alt_held = self.keys_pressed.contains("Alt");

        if self.viewport_interaction.gizmo.is_dragging {
            self.viewport_interaction.cursor_icon = egui::CursorIcon::Grabbing;
            self.apply_gizmo_drag(&ray);
            return;
        }

        let selected_transform = self.selected_entity_transform();
        let hovered_axis = if self.ed.viewport.show_gizmos && !alt_held {
            selected_transform.and_then(|(_, transform)| {
                let mut gizmo = GizmoState::new();
                gizmo.mode = self.ed.viewport.gizmo_mode;
                let basis = self.current_gizmo_basis(&transform);
                gizmo.hit_test(
                    &ray,
                    &transform,
                    gizmo_scale_factor(&self.cam, &transform),
                    basis,
                )
            })
        } else {
            None
        };

        self.viewport_interaction.gizmo.active_axis = hovered_axis;

        if let Some(axis) = hovered_axis {
            self.viewport_interaction.cursor_icon = egui::CursorIcon::Grab;

            if left_pressed {
                if let Some((entity, transform)) = selected_transform {
                    self.begin_gizmo_drag(entity, transform, axis, &ray);
                    if self.viewport_interaction.gizmo.is_dragging {
                        self.viewport_interaction.cursor_icon = egui::CursorIcon::Grabbing;
                    }
                }
            }
            return;
        }

        if viewport_hovered {
            self.viewport_interaction.hovered_entity =
                pick_entity(&ray, &self.world).map(|hit| hit.0);
            if self.viewport_interaction.hovered_entity.is_some() {
                self.viewport_interaction.cursor_icon = egui::CursorIcon::PointingHand;
            }
        }

        if left_pressed && !alt_held {
            if let Some(entity) = self.viewport_interaction.hovered_entity {
                self.ed.selection.select(entity);
            } else {
                self.ed.selection.clear();
            }
        }
    }

    fn frame(&mut self) {
        if self.win.is_none() || self.gpu.is_none() {
            return;
        }

        self.world.update_events();

        // Compute delta time
        let now = std::time::Instant::now();
        let dt = (now - self.last_frame_time).as_secs_f32();
        self.last_frame_time = now;
        self.ed.last_frame_time = std::time::Duration::from_secs_f32(dt);

        let cursor_pos = self.viewport_pointer_pos();
        let viewport_hovered = self
            .ed
            .viewport
            .viewport_rect
            .zip(cursor_pos)
            .map(|(rect, cursor)| rect.contains(cursor))
            .unwrap_or(false);
        let left_mouse_down = self.mouse_buttons.contains(&0);
        let left_pressed = left_mouse_down && !self.left_mouse_was_down;
        let left_released = !left_mouse_down && self.left_mouse_was_down;

        let is_playing = self.ed.play_mode.is_playing();

        // Only update editor camera when not in play mode.
        if !is_playing {
            self.cam.update(
                dt,
                &self.keys_pressed,
                (self.mouse_delta.0, self.mouse_delta.1),
                &self.mouse_buttons,
                self.scroll_delta,
                viewport_hovered,
            );
        }

        self.update_viewport_interaction(viewport_hovered, cursor_pos, left_pressed, left_released);

        // Set editor camera position so process_deferred can spawn the player there.
        self.ed.editor_camera_pos = self.cam.position;
        self.ed.editor_camera_yaw = self.cam.yaw;
        self.ed.cursor_locked = self.cursor_locked;

        // During play mode: feed mouse delta on InputState, update InputMap.
        // NOTE: begin_frame() is called AFTER game systems have run (below) so that
        // JustPressed states set during window_event() persist through the entire frame.
        if is_playing {
            if let Some(input) = self.world.resource_mut::<forge_input::InputState>() {
                // Only forward mouse delta when cursor is locked for mouse-look
                if self.cursor_locked {
                    input.process_event(&forge_input::state::RawInputEvent::MouseDelta {
                        dx: self.mouse_delta.0 as f64,
                        dy: self.mouse_delta.1 as f64,
                    });
                }
                if self.scroll_delta.abs() > 0.0 {
                    input.process_event(&forge_input::state::RawInputEvent::MouseScroll {
                        dx: 0.0,
                        dy: self.scroll_delta as f64,
                    });
                }
            }
            update_play_input_map(&mut self.world);
            update_player_intent_from_input(&mut self.world);
        }

        // Reset per-frame input accumulators
        self.mouse_delta = (0.0, 0.0);
        self.scroll_delta = 0.0;
        self.left_mouse_was_down = left_mouse_down;

        let was_playing = self.ed.play_mode.is_playing();
        self.ed.process_deferred(&mut self.world);

        // Process MCP commands from AI agents each frame.
        if let Some(ref bridge) = self.mcp_bridge {
            while let Some((command, responder)) = bridge.try_recv() {
                let response = forge_mcp::execute_command(&mut self.world, command);
                let _ = responder.send(response);
            }
        }

        let now_playing = self.ed.play_mode.is_playing();

        // ── Voxel trimesh colliders ──────────────────────────────────────────
        // On play-start: register a Rapier trimesh collider for every meshed chunk.
        if now_playing && !was_playing {
            // Collect chunk mesh data (immutable borrow) before mutably borrowing PhysicsWorld.
            let chunk_data: Vec<(glam::IVec3, Vec<[f32; 3]>, Vec<[u32; 3]>)> = self
                .world
                .resource::<forge_editor::VoxelWorldResource>()
                .map(|vr| {
                    vr.chunk_meshes
                        .iter()
                        .map(|(&pos, mesh)| {
                            let verts: Vec<[f32; 3]> =
                                mesh.vertices.iter().map(|v| v.position).collect();
                            let idxs: Vec<[u32; 3]> = mesh
                                .indices
                                .chunks_exact(3)
                                .map(|t| [t[0], t[1], t[2]])
                                .collect();
                            (pos, verts, idxs)
                        })
                        .collect()
                })
                .unwrap_or_default();

            if let Some(pw) = self.world.resource_mut::<forge_physics::PhysicsWorld>() {
                for (pos, verts, idxs) in chunk_data {
                    pw.insert_chunk_trimesh(pos, verts, idxs);
                }
            }
        }

        // During play: refresh Rapier colliders for any chunks remeshed by voxel physics.
        if now_playing {
            let dirty: Vec<(glam::IVec3, Vec<[f32; 3]>, Vec<[u32; 3]>)> = self
                .world
                .resource_mut::<forge_editor::VoxelWorldResource>()
                .map(|vr| {
                    let dirty_pos = std::mem::take(&mut vr.dirty_collider_chunks);
                    dirty_pos
                        .into_iter()
                        .map(|pos| {
                            let (verts, idxs) = if let Some(mesh) = vr.chunk_meshes.get(&pos) {
                                let v: Vec<[f32; 3]> =
                                    mesh.vertices.iter().map(|v| v.position).collect();
                                let i: Vec<[u32; 3]> = mesh
                                    .indices
                                    .chunks_exact(3)
                                    .map(|t| [t[0], t[1], t[2]])
                                    .collect();
                                (v, i)
                            } else {
                                (Vec::new(), Vec::new()) // empty = remove collider
                            };
                            (pos, verts, idxs)
                        })
                        .collect()
                })
                .unwrap_or_default();

            if !dirty.is_empty() {
                if let Some(pw) = self.world.resource_mut::<forge_physics::PhysicsWorld>() {
                    for (pos, verts, idxs) in dirty {
                        pw.insert_chunk_trimesh(pos, verts, idxs);
                    }
                }
            }
        }

        // If play mode just started this frame, run the input update that was
        // skipped above (because is_playing was false before process_deferred).
        if now_playing && !was_playing {
            forge_gameplay::init_interaction_system(&mut self.world);
            if let Some(player) = self.ed.play_mode.player_entity {
                self.world
                    .insert_resource(forge_gameplay::InteractionActor::new(player));
                if !self.world.has::<forge_gameplay::Interactor>(player) {
                    self.world
                        .insert(player, forge_gameplay::Interactor::default());
                }
            }
            if let Some(input) = self.world.resource_mut::<forge_input::InputState>() {
                if self.cursor_locked {
                    input.process_event(&forge_input::state::RawInputEvent::MouseDelta {
                        dx: 0.0,
                        dy: 0.0,
                    });
                }
            }
            update_play_input_map(&mut self.world);
            update_player_intent_from_input(&mut self.world);
        }
        let lock_cursor_on_play = self
            .world
            .resource::<GameModeConfig>()
            .map(|config| config.cursor_lock_on_play)
            .unwrap_or(true);

        // Handle cursor grab on play mode transitions
        if now_playing && !was_playing {
            if let Some(w) = self.win.as_ref() {
                if lock_cursor_on_play {
                    let _ = w
                        .set_cursor_grab(winit::window::CursorGrabMode::Confined)
                        .or_else(|_| w.set_cursor_grab(winit::window::CursorGrabMode::Locked));
                    w.set_cursor_visible(false);
                } else {
                    let _ = w.set_cursor_grab(winit::window::CursorGrabMode::None);
                    w.set_cursor_visible(true);
                }
            }
            self.cursor_locked = lock_cursor_on_play;
        } else if !now_playing && was_playing {
            // Editor cam was saved by PlayModeState::enter_play; restore it now so
            // Stop returns the fly-cam exactly where Play began (no snap/pop).
            if let Some((pos, yaw)) = self.ed.play_mode.take_pending_editor_cam() {
                self.cam.position = pos;
                self.cam.yaw = yaw;
            }
            self.world
                .remove_resource::<forge_gameplay::InteractionActor>();
            self.world.remove_resource::<forge_gameplay::PlayerIntent>();
            self.world
                .remove_resource::<forge_gameplay::InteractionTarget>();
            self.world
                .remove_resource::<forge_ecs::Events<forge_gameplay::InteractionEvent>>();
            // Exiting play mode: release cursor
            if let Some(w) = self.win.as_ref() {
                let _ = w.set_cursor_grab(winit::window::CursorGrabMode::None);
                w.set_cursor_visible(true);
            }
            self.cursor_locked = false;
        }

        // Hot-reload: poll for file changes and handle them.
        for event in self.hot_reload.poll() {
            match event {
                HotReloadEvent::ScriptChanged(ref path) => {
                    tracing::info!("Script changed: {}", path.display());
                    // Recompile all loaded scripts whose path matches.
                    if let Some(engine) = self.world.resource::<forge_scripting::ScriptEngine>() {
                        match engine.compile_file(path) {
                            Ok(ast) => {
                                // Walk all ScriptState components and update matching ASTs.
                                let path_str = path.to_string_lossy().to_string();
                                let mut query = forge_ecs::QueryState::<(
                                    Entity,
                                    &forge_scripting::Script,
                                )>::new(&self.world);
                                let entities: Vec<Entity> = query
                                    .collect(&self.world)
                                    .into_iter()
                                    .filter(|(_, s)| {
                                        s.path.ends_with(&path_str) || path_str.ends_with(&s.path)
                                    })
                                    .map(|(e, _)| e)
                                    .collect();
                                for entity in entities {
                                    if let Some(state) =
                                        self.world.get_mut::<forge_scripting::ScriptState>(entity)
                                    {
                                        state.ast = Some(ast.clone());
                                        tracing::info!(?entity, "Reloaded script AST");
                                    }
                                }
                            }
                            Err(e) => {
                                tracing::error!(
                                    "Failed to recompile script {}: {}",
                                    path.display(),
                                    e
                                );
                            }
                        }
                    }
                }
                HotReloadEvent::SceneChanged(ref path) => {
                    tracing::info!("Scene changed: {}", path.display());
                    // Only auto-reload if we're in editing mode and the path matches current scene.
                    if self.ed.play_mode.mode() == forge_editor::PlayMode::Editing {
                        if let Some(ref current) = self.ed.current_scene_path {
                            if current.ends_with(path) || path.ends_with(current) {
                                self.ed.pending.open_scene_path = Some(current.clone());
                                tracing::info!("Queued scene reload for {}", path.display());
                            }
                        }
                    }
                }
                HotReloadEvent::ShaderChanged(ref path) => {
                    tracing::warn!(
                        "Shader changed: {} (live shader reload not yet implemented)",
                        path.display()
                    );
                }
                HotReloadEvent::MaterialChanged(ref path) => {
                    tracing::info!(
                        "Material changed: {} (material hot-reload not yet implemented)",
                        path.display()
                    );
                }
                HotReloadEvent::AssetChanged(ref path) => {
                    tracing::debug!("Asset changed: {}", path.display());
                }
            }
        }

        if self.ed.play_mode.is_playing() {
            // Advance Time first so delta_seconds() is available (capped by forge-core).
            if let Some(time) = self.world.resource_mut::<forge_core::Time>() {
                time.update();
            }

            // character_controller_system now uses Rapier's KinematicCharacterController
            // internally, and physics_update_system owns fixed-step accumulation.
            // Keep one accumulator so substeps are neither skipped nor multiplied.
            forge_gameplay::controllers::fps::character_controller_system(&mut self.world);
            forge_physics::physics_update_system(&mut self.world);
            run_gameplay_interaction_systems(&mut self.world);
        } else {
            // In editor mode, still tick physics once per frame so voxel physics /
            // any passive systems stay alive — they don't need fixed-step behaviour.
            forge_physics::physics_update_system(&mut self.world);
        }

        // Play mode: bridge CharacterController state to GameCameraState, then
        // run game_camera_system to position the camera entity.
        if self.ed.play_mode.is_playing() {
            if let Some(player) = self.ed.play_mode.player_entity {
                let cc_data = self.world.get::<CharacterController>(player).map(|cc| {
                    (
                        cc.yaw,
                        cc.pitch,
                        cc.camera_mode,
                        cc.eye_height,
                        cc.camera_distance,
                        cc.camera_height_offset,
                    )
                });
                let pos = self.world.get::<Transform>(player).map(|t| t.translation);
                if let (Some((yaw, pitch, mode, eye_h, dist, height_off)), Some(pos)) =
                    (cc_data, pos)
                {
                    if let Some(state) = self.world.resource_mut::<GameCameraState>() {
                        state.active = true;
                        state.player_position = pos;
                        state.yaw = yaw;
                        state.pitch = pitch;
                        let prev_mode = state.mode.clone();
                        state.mode = mode.into();
                        state.eye_height = eye_h;
                        state.distance = dist;
                        state.height_offset = height_off;
                        // TopDown: only initialize pivot+height when first entering the mode.
                        // After that, the RTS input system owns pivot/height/yaw — do not snap
                        // them to the player position every frame.
                        if state.mode == GameCameraMode::TopDown
                            && prev_mode != GameCameraMode::TopDown
                        {
                            state.top_down.pivot = pos;
                            // Start at a comfortable overhead height.
                            state.top_down.height = 40.0;
                            state.top_down.yaw = 0.0;
                        }
                    }
                }
            }
            // Apply RTS-style input to the top-down camera pivot/zoom/yaw.
            top_down_camera_input(&mut self.world);
            // Sync editor render-camera to the play-mode game camera. Uses
            // the single shared placement helper so this code path can never
            // disagree with `game_camera_system`.
            if let Some(state) = self.world.resource::<GameCameraState>() {
                let p = forge_renderer::compute_camera_placement(state);
                self.cam.position = p.eye;
                self.cam.focus = p.focus;
                self.cam.yaw = p.yaw;
                self.cam.pitch = p.pitch;
            }
        }

        // NOTE: Voxel physics tick (structural collapse, sand-falling) is handled
        // inside EditorApp::process_deferred() which runs above.  The physics state
        // lives inside VoxelWorldResource.physics_state and is automatically reset
        // when the voxel world is rebuilt (rebuild_voxel_world_resource creates a
        // fresh VoxelPhysicsState).  Dirty chunks are remeshed in-place and the
        // generation counter is bumped so sync_voxel_chunk_cache picks up changes.

        // Transition JustPressed -> Pressed AFTER all game systems have consumed
        // the current frame's input. This ensures action_just_pressed works correctly.
        if self.ed.play_mode.is_playing() {
            if let Some(input) = self.world.resource_mut::<forge_input::InputState>() {
                input.begin_frame();
            }
        }

        let (Some(w), Some(g)) = (self.win.as_ref(), self.gpu.as_ref()) else {
            return;
        };
        let (Some(st), Some(er), Some(s3d)) =
            (self.es.as_mut(), self.er.as_mut(), self.s3d.as_mut())
        else {
            return;
        };

        let ri = st.take_egui_input(w);
        let fo = self.ectx.run(ri, |ctx| {
            self.ed.ui(ctx, &mut self.world);

            // Update placement drag raycast: project pointer onto scene geometry or ground plane.
            // We compute the ray and hit result before mutably borrowing placement_drag to
            // satisfy the borrow checker.
            if self.ed.placement_drag.is_some() {
                let drag_over = self
                    .ed
                    .placement_drag
                    .as_ref()
                    .is_some_and(|d| d.over_viewport);
                if drag_over {
                    let hit_pos = self.ed.viewport.viewport_rect.and_then(|rect| {
                        let (cx, cy) = self.last_cursor_pos?;
                        let ppp = self.ectx.pixels_per_point();
                        let cursor = egui::pos2(cx / ppp, cy / ppp);
                        if !rect.contains(cursor) {
                            return None;
                        }
                        let ray = self.cam.screen_to_ray(
                            cursor.x - rect.left(),
                            cursor.y - rect.top(),
                            rect.width().max(1.0),
                            rect.height().max(1.0),
                        );
                        // Try existing entity meshes first.
                        let entity_hit = pick_entity(&ray, &self.world).map(|h| h.2);
                        // Then try voxel terrain chunk meshes.
                        let voxel_hit = self
                            .world
                            .resource::<forge_editor::editor_app::VoxelWorldResource>()
                            .and_then(|voxel_res| {
                                raycast_voxel_chunks(&ray, &voxel_res.chunk_meshes)
                            });
                        // Pick the closest hit.
                        match (entity_hit, voxel_hit) {
                            (Some(eh), Some(vh)) => {
                                let de = (eh - ray.origin).length_squared();
                                let dv = (vh - ray.origin).length_squared();
                                Some(if de < dv { eh } else { vh })
                            }
                            (Some(h), None) | (None, Some(h)) => Some(h),
                            (None, None) => {
                                // Fall back to ground plane (Y=0).
                                intersect_ray_with_plane(&ray, glam::Vec3::ZERO, glam::Vec3::Y)
                            }
                        }
                    });
                    if let Some(drag) = &mut self.ed.placement_drag {
                        drag.world_position = hit_pos;
                    }
                }
            }

            if let Some(rect) = self.ed.viewport.viewport_rect {
                if self.ed.viewport.is_hovered || self.viewport_interaction.gizmo.is_dragging {
                    ctx.set_cursor_icon(self.viewport_interaction.cursor_icon);
                }

                let selected_transform = self
                    .ed
                    .selection
                    .primary()
                    .and_then(|entity| self.world.get::<Transform>(entity).copied());
                let gizmo_basis = if self.ed.viewport_toolbar.local_space {
                    selected_transform
                        .map(|t| t.rotation.normalize())
                        .unwrap_or(glam::Quat::IDENTITY)
                } else {
                    glam::Quat::IDENTITY
                };
                let overlay = ViewportOverlayState {
                    show_gizmos: self.ed.viewport.show_gizmos,
                    gizmo_mode: if self.viewport_interaction.gizmo.is_dragging {
                        self.viewport_interaction.gizmo.mode
                    } else {
                        self.ed.viewport.gizmo_mode
                    },
                    highlighted_axis: self.viewport_interaction.gizmo.active_axis,
                    is_dragging_gizmo: self.viewport_interaction.gizmo.is_dragging,
                    gizmo_basis,
                };
                paint_viewport_overlays(ctx, rect, &self.cam, overlay, selected_transform);

                // Play-mode HUD: camera mode + controls hint
                if self.ed.play_mode.is_playing() {
                    let cam_mode_text = self
                        .world
                        .resource::<GameCameraState>()
                        .map(|s| match s.mode {
                            GameCameraMode::FirstPerson => "Camera: First Person",
                            GameCameraMode::ThirdPerson => "Camera: Third Person",
                            GameCameraMode::TopDown => "Camera: Top Down",
                        })
                        .unwrap_or("Camera: Unknown");

                    let hud_painter = ctx
                        .layer_painter(LayerId::new(Order::Foreground, Id::new("play_hud_overlay")))
                        .with_clip_rect(rect);

                    let bg = Color32::from_black_alpha(140);
                    let fg = Color32::WHITE;
                    let font = FontId::proportional(13.0);

                    // Top-left: camera mode + toggle hint
                    let pos = rect.min + egui::vec2(8.0, 8.0);
                    hud_painter.text(pos, Align2::LEFT_TOP, cam_mode_text, font.clone(), fg);
                    hud_painter.text(
                        pos + egui::vec2(0.0, 18.0),
                        Align2::LEFT_TOP,
                        "F5: toggle camera  |  ESC: unlock cursor",
                        FontId::proportional(11.0),
                        Color32::from_white_alpha(160),
                    );
                    let _ = bg; // used if we add backgrounds later
                }

                // Draw placement drag indicator when actively dragging an entity preset.
                if let Some(drag) = &self.ed.placement_drag {
                    if let Some(world_pos) = drag.world_position {
                        let aspect = rect.width().max(1.0) / rect.height().max(1.0);
                        let vp = self.cam.projection_matrix(aspect) * self.cam.view_matrix();
                        let clip = vp * glam::Vec4::new(world_pos.x, world_pos.y, world_pos.z, 1.0);
                        if clip.w > 0.0 {
                            let ndc = clip.truncate() / clip.w;
                            let screen_x = (ndc.x * 0.5 + 0.5) * rect.width() + rect.left();
                            let screen_y = (0.5 - ndc.y * 0.5) * rect.height() + rect.top();
                            let screen_pos = egui::pos2(screen_x, screen_y);

                            let painter = ctx
                                .layer_painter(LayerId::new(
                                    Order::Foreground,
                                    Id::new("placement_drag_overlay"),
                                ))
                                .with_clip_rect(rect);

                            // Placement circle indicator
                            let indicator_color = Color32::from_rgb(0, 200, 120);
                            painter.circle_stroke(
                                screen_pos,
                                12.0,
                                Stroke::new(2.0, indicator_color),
                            );
                            painter.circle_filled(screen_pos, 3.0, indicator_color);

                            // Show preset name next to cursor
                            painter.text(
                                screen_pos + egui::vec2(16.0, -8.0),
                                Align2::LEFT_CENTER,
                                format!("{:?}", drag.preset),
                                FontId::proportional(12.0),
                                Color32::WHITE,
                            );
                        }
                    }
                }
            }
        });

        for path in [
            self.ed.content_drawer.open_external_script_path.take(),
            self.ed.content_drawer.open_external_asset_path.take(),
        ]
        .into_iter()
        .flatten()
        {
            if let Err(err) = open_in_new_window(&path) {
                tracing::error!(
                    "Failed to open file in a new window ({}): {err}",
                    path.display()
                );
            }
        }

        st.handle_platform_output(w, fo.platform_output);
        let vs = self.ed.viewport_size();
        s3d.resize(&g.dev, vs.0.max(64.0) as u32, vs.1.max(64.0) as u32);
        if self.vtex.is_none() {
            let t = er.register_native_texture(&g.dev, &s3d.color_view, wgpu::FilterMode::Linear);
            self.vtex = Some(t);
            self.ed.set_viewport_texture(t);
        } else if let Some(t) = self.vtex {
            er.update_egui_texture_from_wgpu_texture(
                &g.dev,
                &s3d.color_view,
                wgpu::FilterMode::Linear,
                t,
            );
        }
        let mut enc = g
            .dev
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        s3d.draw(&g.dev, &g.queue, &mut enc, &self.cam, &self.world);
        let st2 = match g.surf.get_current_texture() {
            Ok(t) => t,
            Err(_) => return,
        };
        let sv = st2.texture.create_view(&Default::default());
        let ppp = self.ectx.pixels_per_point();
        let pr = self.ectx.tessellate(fo.shapes, ppp);
        for (id, dl) in &fo.textures_delta.set {
            er.update_texture(&g.dev, &g.queue, *id, dl);
        }
        let sd = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [g.scfg.width, g.scfg.height],
            pixels_per_point: ppp,
        };
        er.update_buffers(&g.dev, &g.queue, &mut enc, &pr, &sd);
        {
            let p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &sv,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.12,
                            g: 0.12,
                            b: 0.14,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                ..Default::default()
            });
            let mut p = p.forget_lifetime();
            er.render(&mut p, &pr, &sd);
        }
        g.queue.submit(std::iter::once(enc.finish()));
        st2.present();
        for id in &fo.textures_delta.free {
            er.free_texture(id);
        }

        // ── Multi-viewport cleanup ────────────────────────────────────────
        // Remove child viewports that are no longer referenced in the output.
        {
            let mut shared = self
                .viewport_shared
                .lock()
                .unwrap_or_else(recover_viewport_poison);
            let active_ids: HashSet<ViewportId> = fo.viewport_output.keys().cloned().collect();
            let stale: Vec<ViewportId> = shared
                .children
                .keys()
                .filter(|id| !active_ids.contains(id))
                .cloned()
                .collect();
            for id in stale {
                shared.remove_child(id);
            }
        }
    }
}

fn main() {
    tracing_subscriber::fmt::init();
    let cli = Cli::parse();
    println!("Forge Editor starting...");
    EventLoop::new()
        .unwrap()
        .run_app(&mut App::new(cli.project))
        .unwrap();
}
