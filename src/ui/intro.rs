//! The loading screen: the mouse hangs in the dark as lines of light, its parts lock in as its memory is really read,
//! and then its own lights come on.

use std::sync::{Arc, LazyLock};
use std::time::Instant;

use iced::widget::shader::{self, Viewport};
use iced::{Color, Point, Rectangle, Size, mouse, wgpu};

use super::draw::bounds;
use crate::picture::{AIR, Film, SIZE, SOFT, shape};

/// In seconds: the light comes up the cable, everything is read, the lights come on, and the app appears.
const LEAD: f32 = 0.45;
const READ: f32 = 1.35;
const LIGHTS: f32 = 0.75;
const CLEAR: f32 = 0.3;
/// The parts in the order they lock in, and where each hangs before, in the picture's pixels.
const PARTS: [(u8, [f32; 2]); 9] = [
    (3, [232.0, 40.0]),
    (4, [250.0, 138.0]),
    (5, [120.0, 196.0]),
    (7, [-92.0, 196.0]),
    (6, [150.0, 118.0]),
    (8, [118.0, -150.0]),
    (2, [-52.0, -196.0]),
    (1, [-168.0, -86.0]),
    (0, [56.0, -142.0]),
];
/// How much of the reading one part is on its way for.
const FLIGHT: f32 = 0.27;
const VALUES: usize = 8 + 2 * PARTS.len();

/// The desktop's own "no animations" setting.
pub fn still() -> bool {
    static STILL: LazyLock<bool> = LazyLock::new(|| {
        !cfg!(test) && std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "enable-animations"]).output().is_ok_and(|o| o.stdout.starts_with(b"false"))
    });
    *STILL
}

/// Where the loading screen is.
#[derive(Default)]
pub struct Intro {
    last: Option<Instant>,
    /// Since it started.
    pub time: f32,
    /// How much of the mouse is shown as read, 0 to 1. Never more than there is.
    pub read: f32,
    /// Since all of it was.
    after: f32,
    pub skip: bool,
}

impl Intro {
    /// Goes on to `now`. `read` is how much of the mouse was really read, `known` whether it's all here.
    pub fn step(&mut self, now: Instant, read: f32, known: bool) {
        // A slow picture holds it up instead of being jumped over.
        let by = self.last.map_or(0.0, |l| now.saturating_duration_since(l).as_secs_f32().min(0.1));
        self.last = Some(now);
        self.time += by;
        if self.skip || still() {
            self.read = self.read.max(read);
        } else if self.time > LEAD {
            self.read = self.read.max(read.min(self.read + by / READ));
        }
        if self.read >= 1.0 && known {
            self.after = if self.skip || still() { LIGHTS + CLEAR } else { self.after + by };
        }
    }

    pub fn ready(&self) -> bool {
        self.after >= LIGHTS
    }
    pub fn done(&self) -> bool {
        self.after >= LIGHTS + CLEAR
    }
    /// How strong its words are. They leave when the lights come on.
    pub fn words(&self) -> f32 {
        1.0 - (self.after / 0.2).min(1.0)
    }

    /// One picture of it. `place` is where the mouse's picture will be in the window, and how big.
    pub fn shot(&self, film: Arc<Film>, size: Size, place: (Point, f32), [room, steel, accent]: [Color; 3], lamps: [(Color, f32); 2]) -> Shot {
        let ease = |t: f32| { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
        // It hangs big in the middle, comes slowly closer, and goes to its place while the lights come on.
        let near = (size.width / SIZE.0 as f32).min(size.height / SIZE.1 as f32) * (0.66 + 0.06 * ease(self.time / 2.0));
        let middle = Point::new((size.width - SIZE.0 as f32 * near) / 2.0, (size.height * 0.94 - SIZE.1 as f32 * near) / 2.0);
        let go = ease((self.after - 0.05) / (LIGHTS - 0.1));
        let at = |a: f32, b: f32| a + (b - a) * go;
        let c = |c: Color, a: f32| [c.r, c.g, c.b, a];

        let mut values = [[0.0; 4]; VALUES];
        values[..8].copy_from_slice(&[
            [size.width, size.height, self.time, self.read],
            [at(middle.x, place.0.x), at(middle.y, place.0.y), at(near, place.1), 1.0 - ease((self.after - LIGHTS) / CLEAR)],
            [self.after, (self.time / LEAD).min(1.0), 0.0, 0.0],
            c(accent, 1.0),
            c(room, 1.0),
            c(steel, 1.0),
            c(lamps[0].0, lamps[0].1),
            c(lamps[1].0, lamps[1].1),
        ]);
        // The last part lands with the last of the memory.
        let clock = self.read + self.after / READ;
        for (n, (b, to)) in PARTS.into_iter().enumerate() {
            let lands = FLIGHT + (1.0 - FLIGHT) * n as f32 / (PARTS.len() - 1) as f32;
            let t = ((clock - lands) / FLIGHT + 1.0).clamp(0.0, 1.0);
            // Pulled in like by a magnet: slow at first, fastest at the end.
            let away = 1.0 - t * t * t;
            let sway = away * 5.0 * (self.time * 2.2 + n as f32 * 1.7).sin();
            let spread = away * (0.72 + 0.28 * ease(self.time / 0.9));
            let since = (clock - lands) * READ;
            let flash = if since >= 0.0 { (-since / 0.11).exp() } else { 0.0 };
            let i = 8 + 2 * b as usize;
            values[i] = [to[0] * spread, to[1] * spread + sway, away, flash];
            let r = bounds(shape(b));
            values[i + 1] = [r.x, r.y, r.x + r.width, r.y + r.height];
        }
        Shot { film, values }
    }
}

#[derive(Debug, Clone)]
pub struct Shot {
    film: Arc<Film>,
    values: [[f32; 4]; VALUES],
}

impl<Message> shader::Program<Message> for Shot {
    type State = ();
    type Primitive = Shot;

    fn draw(&self, (): &(), _: mouse::Cursor, _: Rectangle) -> Shot {
        self.clone()
    }
}

pub struct Projector {
    pipeline: wgpu::RenderPipeline,
    values: wgpu::Buffer,
    /// The three pictures, while they're needed.
    bound: Option<wgpu::BindGroup>,
    used: bool,
}

impl shader::Primitive for Shot {
    type Pipeline = Projector;

    fn prepare(&self, p: &mut Projector, device: &wgpu::Device, queue: &wgpu::Queue, _: &Rectangle, _: &Viewport) {
        let bytes: Vec<u8> = self.values.as_flattened().iter().flat_map(|v| v.to_le_bytes()).collect();
        queue.write_buffer(&p.values, 0, &bytes);
        p.used = true;
        p.bound.get_or_insert_with(|| {
            let picture = |(w, h): (usize, usize), data: &[u8]| {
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
            };
            let views = [picture(SIZE, &self.film.body), picture(SIZE, &self.film.map), picture(SOFT, &self.film.soft)];
            let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
            let what = [p.values.as_entire_binding(), wgpu::BindingResource::Sampler(&sampler)].into_iter().chain(views.iter().map(wgpu::BindingResource::TextureView));
            let entries: Vec<_> = what.zip(0..).map(|(resource, binding)| wgpu::BindGroupEntry { binding, resource }).collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &p.pipeline.get_bind_group_layout(0), entries: &entries })
        });
    }

    fn draw(&self, p: &Projector, pass: &mut wgpu::RenderPass<'_>) -> bool {
        pass.set_pipeline(&p.pipeline);
        pass.set_bind_group(0, &p.bound, &[]);
        pass.draw(0..3, 0..1);
        true
    }
}

impl shader::Pipeline for Projector {
    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Projector {
        let size = format!("const SIZE = vec2f({}.0, {}.0);\nconst AIR = {}.0;\nconst SOFT = vec2f({}.0, {}.0);\n", SIZE.0, SIZE.1, AIR * 4, SOFT.0 * 4, SOFT.1 * 4);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("loading screen"), source: wgpu::ShaderSource::Wgsl((size + include_str!("intro.wgsl")).into()) });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("loading screen"),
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
        let values = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (VALUES * 16) as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        Projector { pipeline, values, bound: None, used: false }
    }

    /// Once the app is there, the pictures leave the graphics card.
    fn trim(&mut self) {
        if !std::mem::take(&mut self.used) {
            self.bound = None;
        }
    }
}
