//! Forge Engine Editor — 3D viewport + egui panels.

use std::sync::Arc;
use forge_ecs::World;
use forge_editor::EditorApp;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowAttributes, WindowId};
use egui_wgpu::wgpu;
use wgpu::util::DeviceExt;

// Simple cube shader embedded directly
const SHADER: &str = r#"
struct U { mvp: mat4x4<f32>, color: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
struct VI { @location(0) pos: vec3<f32>, @location(1) norm: vec3<f32> };
struct VO { @builtin(position) p: vec4<f32>, @location(0) n: vec3<f32> };
@vertex fn vs(i: VI) -> VO { var o: VO; o.p = u.mvp * vec4(i.pos, 1.0); o.n = i.norm; return o; }
@fragment fn fs(i: VO) -> @location(0) vec4<f32> {
    let light = normalize(vec3(0.5, 1.0, 0.3));
    let d = max(dot(normalize(i.n), light), 0.15);
    return vec4(u.color.rgb * d, 1.0);
}
"#;

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms { mvp: [[f32;4];4], color: [f32;4] }

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct Vert { pos: [f32;3], norm: [f32;3] }

struct Gpu {
    dev: Arc<wgpu::Device>, queue: Arc<wgpu::Queue>,
    surf: wgpu::Surface<'static>, scfg: wgpu::SurfaceConfiguration,
}

struct Scene3D {
    pipe: wgpu::RenderPipeline, bgl: wgpu::BindGroupLayout,
    cube_vb: wgpu::Buffer, cube_ib: wgpu::Buffer, cube_cnt: u32,
    plane_vb: wgpu::Buffer, plane_ib: wgpu::Buffer, plane_cnt: u32,
    color_tex: wgpu::Texture, color_view: wgpu::TextureView,
    depth_view: wgpu::TextureView, vw: u32, vh: u32, angle: f32,
}

impl Scene3D {
    fn new(dev: &wgpu::Device) -> Self {
        let sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None, entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None }]
        });
        let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&bgl], ..Default::default() });
        let pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None, layout: Some(&pl),
            vertex: wgpu::VertexState { module: &sh, entry_point: Some("vs"),
                buffers: &[wgpu::VertexBufferLayout { array_stride: 24, step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0=>Float32x3, 1=>Float32x3] }], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState { module: &sh, entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Bgra8UnormSrgb, blend: Some(wgpu::BlendState::REPLACE), write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default() }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: Some(wgpu::Face::Back), ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: true, depth_compare: wgpu::CompareFunction::Less, stencil: Default::default(), bias: Default::default() }),
            multisample: wgpu::MultisampleState { count: 1, mask: !0, alpha_to_coverage_enabled: false }, cache: None, multiview: None
        });
        let (cube_vb, cube_ib, cube_cnt) = Self::make_cube(dev);
        let (plane_vb, plane_ib, plane_cnt) = Self::make_plane(dev);
        let (ct, cv, dv) = Self::make_rt(dev, 800, 600);
        Self { pipe, bgl, cube_vb, cube_ib, cube_cnt, plane_vb, plane_ib, plane_cnt, color_tex: ct, color_view: cv, depth_view: dv, vw: 800, vh: 600, angle: 0.0 }
    }
    fn make_rt(d: &wgpu::Device, w: u32, h: u32) -> (wgpu::Texture, wgpu::TextureView, wgpu::TextureView) {
        let w=w.max(1); let h=h.max(1);
        let c=d.create_texture(&wgpu::TextureDescriptor{label:None,size:wgpu::Extent3d{width:w,height:h,depth_or_array_layers:1},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Bgra8UnormSrgb,usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]});
        let cv=c.create_view(&Default::default());
        let dt=d.create_texture(&wgpu::TextureDescriptor{label:None,size:wgpu::Extent3d{width:w,height:h,depth_or_array_layers:1},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Depth32Float,usage:wgpu::TextureUsages::RENDER_ATTACHMENT,view_formats:&[]});
        (c, cv, dt.create_view(&Default::default()))
    }
    fn resize(&mut self, d: &wgpu::Device, w: u32, h: u32) {
        if w>0 && h>0 && (w!=self.vw||h!=self.vh) { let(c,v,dv)=Self::make_rt(d,w,h); self.color_tex=c; self.color_view=v; self.depth_view=dv; self.vw=w; self.vh=h; }
    }
    fn draw(&mut self, d: &wgpu::Device, q: &wgpu::Queue, enc: &mut wgpu::CommandEncoder) {
        use glam::{Mat4, Vec3};
        self.angle += 0.01;
        let aspect = self.vw as f32 / self.vh.max(1) as f32;
        let proj = Mat4::perspective_rh(45f32.to_radians(), aspect, 0.1, 100.0);
        let view = Mat4::look_at_rh(Vec3::new(5.0*self.angle.sin(), 4.0, 5.0*self.angle.cos()), Vec3::ZERO, Vec3::Y);
        let draw_obj = |pass: &mut wgpu::RenderPass, model: Mat4, color: [f32;4], vb: &wgpu::Buffer, ib: &wgpu::Buffer, cnt: u32| {
            let mvp = proj * view * model;
            let ub = d.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:None,contents:bytemuck::bytes_of(&Uniforms{mvp:mvp.to_cols_array_2d(),color}),usage:wgpu::BufferUsages::UNIFORM});
            let bg = d.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:&self.bgl,entries:&[wgpu::BindGroupEntry{binding:0,resource:ub.as_entire_binding()}]});
            pass.set_bind_group(0,&bg,&[]); pass.set_vertex_buffer(0,vb.slice(..)); pass.set_index_buffer(ib.slice(..),wgpu::IndexFormat::Uint32); pass.draw_indexed(0..cnt,0,0..1);
        };
        { let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor{label:None,
            color_attachments:&[Some(wgpu::RenderPassColorAttachment{view:&self.color_view,resolve_target:None,ops:wgpu::Operations{load:wgpu::LoadOp::Clear(wgpu::Color{r:0.08,g:0.08,b:0.12,a:1.0}),store:wgpu::StoreOp::Store},depth_slice:None})],
            depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment{view:&self.depth_view,depth_ops:Some(wgpu::Operations{load:wgpu::LoadOp::Clear(1.0),store:wgpu::StoreOp::Store}),stencil_ops:None}),..Default::default()});
        pass.set_pipeline(&self.pipe);
        // Floor
        draw_obj(&mut pass, Mat4::from_scale(Vec3::new(5.0,0.05,5.0)), [0.3,0.35,0.3,1.0], &self.plane_vb, &self.plane_ib, self.plane_cnt);
        // Cube
        let rot = Mat4::from_rotation_y(self.angle * 0.5);
        draw_obj(&mut pass, Mat4::from_translation(Vec3::new(0.0,1.0,0.0)) * rot, [0.6,0.4,0.8,1.0], &self.cube_vb, &self.cube_ib, self.cube_cnt);
        // Second cube
        draw_obj(&mut pass, Mat4::from_translation(Vec3::new(3.0,0.5,1.0)) * Mat4::from_scale(Vec3::splat(0.5)), [0.8,0.5,0.3,1.0], &self.cube_vb, &self.cube_ib, self.cube_cnt);
        }
    }
    fn make_cube(d: &wgpu::Device) -> (wgpu::Buffer, wgpu::Buffer, u32) {
        use wgpu::util::DeviceExt;
        let mut v = Vec::new();
        for (n, ps) in &[
            ([0.,0.,1.],[[-1.,-1.,1.],[1.,-1.,1.],[1.,1.,1.],[-1.,1.,1.]]),
            ([0.,0.,-1.],[[1.,-1.,-1.],[-1.,-1.,-1.],[-1.,1.,-1.],[1.,1.,-1.]]),
            ([0.,1.,0.],[[-1.,1.,1.],[1.,1.,1.],[1.,1.,-1.],[-1.,1.,-1.]]),
            ([0.,-1.,0.],[[-1.,-1.,-1.],[1.,-1.,-1.],[1.,-1.,1.],[-1.,-1.,1.]]),
            ([1.,0.,0.],[[1.,-1.,1.],[1.,-1.,-1.],[1.,1.,-1.],[1.,1.,1.]]),
            ([-1.,0.,0.],[[-1.,-1.,-1.],[-1.,-1.,1.],[-1.,1.,1.],[-1.,1.,-1.]]),
        ] { for p in ps { v.push(Vert{pos:*p,norm:*n}); } }
        let mut idx: Vec<u32> = Vec::new();
        for f in 0..6u32 { let b=f*4; idx.extend_from_slice(&[b,b+1,b+2,b+2,b+3,b]); }
        (d.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:None,contents:bytemuck::cast_slice(&v),usage:wgpu::BufferUsages::VERTEX}),
         d.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:None,contents:bytemuck::cast_slice(&idx),usage:wgpu::BufferUsages::INDEX}),
         idx.len() as u32)
    }
    fn make_plane(d: &wgpu::Device) -> (wgpu::Buffer, wgpu::Buffer, u32) {
        use wgpu::util::DeviceExt;
        let v = [Vert{pos:[-1.,0.,-1.],norm:[0.,1.,0.]},Vert{pos:[1.,0.,-1.],norm:[0.,1.,0.]},Vert{pos:[1.,0.,1.],norm:[0.,1.,0.]},Vert{pos:[-1.,0.,1.],norm:[0.,1.,0.]}];
        let i: [u32;6] = [0,1,2,2,3,0];
        (d.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:None,contents:bytemuck::cast_slice(&v),usage:wgpu::BufferUsages::VERTEX}),
         d.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:None,contents:bytemuck::cast_slice(&i),usage:wgpu::BufferUsages::INDEX}),6)
    }
}

struct App {
    win: Option<Arc<Window>>, gpu: Option<Gpu>,
    ectx: egui::Context, es: Option<egui_winit::State>, er: Option<egui_wgpu::Renderer>,
    s3d: Option<Scene3D>, vtex: Option<egui::TextureId>,
    ed: EditorApp, world: World,
}
impl App {
    fn new() -> Self { let mut w=World::new(); EditorApp::new_scene(&mut w); Self{win:None,gpu:None,ectx:egui::Context::default(),es:None,er:None,s3d:None,vtex:None,ed:EditorApp::new(),world:w} }
}
impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.win.is_some(){return;}
        let w=Arc::new(el.create_window(WindowAttributes::default().with_title("Forge Editor").with_inner_size(winit::dpi::LogicalSize::new(1600,900))).unwrap());
        let inst=wgpu::Instance::new(&wgpu::InstanceDescriptor{backends:wgpu::Backends::all(),..Default::default()});
        let sf=inst.create_surface(w.clone()).unwrap();
        let ad=pollster::block_on(inst.request_adapter(&wgpu::RequestAdapterOptions{power_preference:wgpu::PowerPreference::HighPerformance,compatible_surface:Some(&sf),force_fallback_adapter:false})).unwrap();
        println!("GPU: {}",ad.get_info().name);
        let(dv,qu)=pollster::block_on(ad.request_device(&wgpu::DeviceDescriptor{label:Some("ed"),..Default::default()})).unwrap();
        let dv=Arc::new(dv);let qu=Arc::new(qu);
        let caps=sf.get_capabilities(&ad);let fmt=caps.formats.iter().find(|f|f.is_srgb()).copied().unwrap_or(caps.formats[0]);
        let sz=w.inner_size();
        let sc=wgpu::SurfaceConfiguration{usage:wgpu::TextureUsages::RENDER_ATTACHMENT,format:fmt,width:sz.width.max(1),height:sz.height.max(1),present_mode:wgpu::PresentMode::AutoVsync,alpha_mode:caps.alpha_modes[0],view_formats:vec![],desired_maximum_frame_latency:2};
        sf.configure(&dv,&sc);
        self.es=Some(egui_winit::State::new(self.ectx.clone(),egui::ViewportId::ROOT,&w,Some(w.scale_factor() as f32),None,Some(2048)));
        self.er=Some(egui_wgpu::Renderer::new(&dv,fmt,egui_wgpu::RendererOptions::default()));
        self.s3d=Some(Scene3D::new(&dv));
        self.gpu=Some(Gpu{dev:dv,queue:qu,surf:sf,scfg:sc});
        self.win=Some(w);
    }
    fn window_event(&mut self,el:&ActiveEventLoop,_:WindowId,ev:WindowEvent) {
        let Some(w)=self.win.as_ref() else{return};
        if let Some(s)=self.es.as_mut(){if s.on_window_event(w,&ev).consumed{return;}}
        match ev { WindowEvent::CloseRequested=>el.exit(), WindowEvent::Resized(s)=>{if let Some(g)=self.gpu.as_mut(){g.scfg.width=s.width.max(1);g.scfg.height=s.height.max(1);g.surf.configure(&g.dev,&g.scfg);}} WindowEvent::RedrawRequested=>self.frame(), _=>{} }
    }
    fn about_to_wait(&mut self,_:&ActiveEventLoop){if let Some(w)=self.win.as_ref(){w.request_redraw();}}
}
impl App {
    fn frame(&mut self) {
        let(Some(w),Some(g),Some(st),Some(er),Some(s3d))=(self.win.as_ref(),self.gpu.as_ref(),self.es.as_mut(),self.er.as_mut(),self.s3d.as_mut()) else{return};
        self.ed.process_deferred(&mut self.world);
        let ri=st.take_egui_input(w);
        let fo=self.ectx.run(ri,|ctx|{self.ed.ui(ctx,&mut self.world);});
        st.handle_platform_output(w,fo.platform_output);
        let vs=self.ed.viewport_size(); s3d.resize(&g.dev,vs.0.max(64.0) as u32,vs.1.max(64.0) as u32);
        if self.vtex.is_none(){let t=er.register_native_texture(&g.dev,&s3d.color_view,wgpu::FilterMode::Linear);self.vtex=Some(t);self.ed.set_viewport_texture(t);}
        else if let Some(t)=self.vtex{er.update_egui_texture_from_wgpu_texture(&g.dev,&s3d.color_view,wgpu::FilterMode::Linear,t);}
        let mut enc=g.dev.create_command_encoder(&wgpu::CommandEncoderDescriptor{label:None});
        s3d.draw(&g.dev,&g.queue,&mut enc);
        let st2=match g.surf.get_current_texture(){Ok(t)=>t,Err(_)=>return};
        let sv=st2.texture.create_view(&Default::default());
        let ppp=self.ectx.pixels_per_point();
        let pr=self.ectx.tessellate(fo.shapes,ppp);
        for(id,dl) in &fo.textures_delta.set{er.update_texture(&g.dev,&g.queue,*id,dl);}
        let sd=egui_wgpu::ScreenDescriptor{size_in_pixels:[g.scfg.width,g.scfg.height],pixels_per_point:ppp};
        er.update_buffers(&g.dev,&g.queue,&mut enc,&pr,&sd);
        {let p=enc.begin_render_pass(&wgpu::RenderPassDescriptor{label:None,color_attachments:&[Some(wgpu::RenderPassColorAttachment{view:&sv,resolve_target:None,ops:wgpu::Operations{load:wgpu::LoadOp::Clear(wgpu::Color{r:0.12,g:0.12,b:0.14,a:1.0}),store:wgpu::StoreOp::Store},depth_slice:None})],..Default::default()});
        let mut p=p.forget_lifetime();er.render(&mut p,&pr,&sd);}
        g.queue.submit(std::iter::once(enc.finish()));st2.present();
        for id in &fo.textures_delta.free{er.free_texture(id);}
    }
}

fn main() { tracing_subscriber::fmt::init(); println!("Forge Editor starting..."); EventLoop::new().unwrap().run_app(&mut App::new()).unwrap(); }
