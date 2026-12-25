//! Keeps the mouse's picture on the graphics card and runs the two shaders that draw it: the stage and the loading screen.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::widget::shader::{self, Viewport};
use iced::{Rectangle, mouse, wgpu};

use crate::picture::{AIR, Film, SIZE, SOFT};

/// Whether there's a graphics card drawing this. Without one the plain picture is shown.
pub static LIVE: AtomicBool = AtomicBool::new(false);
const SHOWS: [&str; 2] = [include_str!("stage.wgsl"), include_str!("intro.wgsl")];
/// Room for either shader's values.
const ROOM: u64 = 64 * 16;

/// One picture: 0 the stage, 1 the loading screen.
#[derive(Debug, Clone)]
pub struct Shot {
    pub film: Arc<Film>,
    pub show: usize,
    pub values: Vec<[f32; 4]>,
}

impl<Message> shader::Program<Message> for Shot {
    type State = ();
    type Primitive = Shot;

    fn draw(&self, (): &(), _: mouse::Cursor, _: Rectangle) -> Shot {
        self.clone()
    }
}

struct Lane {
    pipeline: wgpu::RenderPipeline,
    values: wgpu::Buffer,
    bound: Option<wgpu::BindGroup>,
}

pub struct Projector {
    lanes: [Lane; 2],
    /// The three pictures, once they're there.
    pictures: Option<[wgpu::TextureView; 3]>,
}

impl shader::Primitive for Shot {
    type Pipeline = Projector;

    fn prepare(&self, p: &mut Projector, device: &wgpu::Device, queue: &wgpu::Queue, _: &Rectangle, _: &Viewport) {
        LIVE.store(true, Ordering::Relaxed);
        let lane = &mut p.lanes[self.show];
        let bytes: Vec<u8> = self.values.as_flattened().iter().flat_map(|v| v.to_le_bytes()).collect();
        queue.write_buffer(&lane.values, 0, &bytes);
        let views = p.pictures.get_or_insert_with(|| {
            [(SIZE, &self.film.body), (SIZE, &self.film.map), (SOFT, &self.film.soft)].map(|((w, h), data)| {
                let size = wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 };
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: None,
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                queue.write_texture(texture.as_image_copy(), data, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * size.width), rows_per_image: None }, size);
                texture.create_view(&wgpu::TextureViewDescriptor::default())
            })
        });
        lane.bound.get_or_insert_with(|| {
            let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
            let what = [lane.values.as_entire_binding(), wgpu::BindingResource::Sampler(&sampler)].into_iter().chain(views.iter().map(wgpu::BindingResource::TextureView));
            let entries: Vec<_> = what.zip(0..).map(|(resource, binding)| wgpu::BindGroupEntry { binding, resource }).collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &lane.pipeline.get_bind_group_layout(0), entries: &entries })
        });
    }

    fn draw(&self, p: &Projector, pass: &mut wgpu::RenderPass<'_>) -> bool {
        let lane = &p.lanes[self.show];
        pass.set_pipeline(&lane.pipeline);
        pass.set_bind_group(0, &lane.bound, &[]);
        pass.draw(0..3, 0..1);
        true
    }
}

impl shader::Pipeline for Projector {
    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Projector {
        let size = format!("const SIZE = vec2f({}.0, {}.0);\nconst AIR = {}.0;\nconst SOFT = vec2f({}.0, {}.0);\n", SIZE.0, SIZE.1, AIR * 4, SOFT.0 * 4, SOFT.1 * 4);
        let lanes = SHOWS.map(|show| {
            let code = size.clone() + include_str!("mouse.wgsl") + show;
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(code.into()) });
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: None,
                vertex: wgpu::VertexState { module: &module, entry_point: None, compilation_options: Default::default(), buffers: &[] },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: None,
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview: None,
                cache: None,
            });
            let values = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: ROOM, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            Lane { pipeline, values, bound: None }
        });
        Projector { lanes, pictures: None }
    }
}
