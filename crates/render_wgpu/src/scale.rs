use super::*;

const BLIT: &str = r#"
@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;
struct Vertex {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}
@vertex fn vertex(@builtin(vertex_index) i: u32) -> Vertex {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return Vertex(vec4<f32>(uv * vec2<f32>(2.0,-2.0) + vec2<f32>(-1.0,1.0),0.0,1.0),uv);
}
@fragment fn fragment(v: Vertex) -> @location(0) vec4<f32> {
    return textureSample(scene,linear_sampler,v.uv);
}
"#;

pub fn dimensions((w,h):(u32,u32), settings:&GameSettings) -> (u32,u32) {
    let scale = settings.render_scale.clamp(0.5,1.0);
    let scale = if settings.graphics_preset == engine_core::GraphicsPreset::Low {
        scale.min(1280.0 / w.max(h).max(1) as f32)
    } else { scale };
    (((w as f32*scale).round() as u32).max(1), ((h as f32*scale).round() as u32).max(1))
}

pub struct Scaler {
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    target: Option<(wgpu::TextureView,wgpu::BindGroup)>,
    pub size: (u32,u32),
}

impl Scaler {
    pub fn new(device:&wgpu::Device, format:wgpu::TextureFormat, size:(u32,u32)) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label:Some("Scene upscale"), source:wgpu::ShaderSource::Wgsl(BLIT.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label:Some("Scene upscale"), layout:None,
            vertex:wgpu::VertexState { module:&module,entry_point:"vertex",buffers:&[],compilation_options:Default::default() },
            fragment:Some(wgpu::FragmentState {
                module:&module,entry_point:"fragment",compilation_options:Default::default(),
                targets:&[Some(format.into())],
            }),
            primitive:Default::default(),depth_stencil:None,multisample:Default::default(),multiview:None,cache:None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            min_filter:wgpu::FilterMode::Linear,mag_filter:wgpu::FilterMode::Linear,..Default::default()
        });
        Self { pipeline,sampler,target:None,size }
    }

    pub fn resize(&mut self, device:&wgpu::Device, config:&wgpu::SurfaceConfiguration, size:(u32,u32)) {
        self.size = size;
        self.target = None;
        if size == (config.width, config.height) { return; }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label:Some("Scaled scene"),
            size:wgpu::Extent3d { width:size.0,height:size.1,depth_or_array_layers:1 },
            mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:config.format,
            usage:wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[],
        });
        let view = texture.create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label:Some("Scaled scene"),layout:&self.pipeline.get_bind_group_layout(0),
            entries:&[
                wgpu::BindGroupEntry { binding:0,resource:wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding:1,resource:wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        self.target = Some((view,group));
    }

    pub fn view<'a>(&'a self, native:&'a wgpu::TextureView) -> &'a wgpu::TextureView {
        self.target.as_ref().map_or(native, |t| &t.0)
    }

    pub fn present(&self, encoder:&mut wgpu::CommandEncoder, native:&wgpu::TextureView) {
        let Some((_,group)) = &self.target else { return; };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label:Some("Upscale before HUD"),
            color_attachments:&[Some(wgpu::RenderPassColorAttachment {
                view:native,resolve_target:None,
                ops:wgpu::Operations { load:wgpu::LoadOp::Clear(wgpu::Color::BLACK), store:wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment:None,timestamp_writes:None,occlusion_query_set:None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0,group,&[]);
        pass.draw(0..3,0..1);
    }
}

#[test]
fn low_limits_pixels_and_upscale_shader_validates() {
    let mut settings = GameSettings::default();
    settings.apply_preset(engine_core::GraphicsPreset::Low);
    assert_eq!(dimensions((1920,1080),&settings),(1280,720));
    assert_eq!(dimensions((1280,720),&settings),(896,504));
    settings.apply_preset(engine_core::GraphicsPreset::High);
    assert_eq!(dimensions((1920,1080),&settings),(1920,1080));
    let module = naga::front::wgsl::parse_str(BLIT).unwrap();
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(),naga::valid::Capabilities::empty())
        .validate(&module).unwrap();
}
