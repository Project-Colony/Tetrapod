//! The scene on the graphics card: a shader program for iced, the pipeline
//! that draws the layers of `tetrapod_scene::draw`, and what it keeps there.
//!
//! The program asks for its next frame at the time the scene gives, and for
//! none at rest. It also watches how long frames take: when 20 of the last 30
//! frames of a moving scene took more than 50 ms, the graphics card is too slow
//! (or is the processor) and the window goes back to the stills.

use super::pictures::{Mips, Pictures};
use iced::widget::image::Handle;
use iced::widget::shader::{self, Action, Viewport};
use iced::{Event, Rectangle, mouse, wgpu, window};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tetrapod_scene::draw::{self, Blend, Layer, Stage, Texture};
use tetrapod_scene::{Frame, Light, Placed, Play};

/// The origin of the scene's clock: the first time it is asked.
pub fn clock(now: Instant) -> Duration {
    static START: OnceLock<Instant> = OnceLock::new();
    now.saturating_duration_since(*START.get_or_init(Instant::now))
}

/// A frame slower than this counts as slow.
pub const SLOW: Duration = Duration::from_millis(50);
/// Of the last `WATCHED` frames of a moving scene, this many slow ones are too
/// many.
pub const WATCHED: u32 = 30;
pub const TOO_MANY: u32 = 20;
/// A gap longer than this is a window that was hidden, not a slow frame.
const PAUSE: Duration = Duration::from_secs(1);

/// What the shader widget is given at each view.
pub struct Live<Message> {
    pub play: Play,
    /// In points; made pixels with the scale of the window at each frame.
    pub stage: Stage,
    pub pictures: Arc<Pictures>,
    pub photos: [Option<Handle>; 5],
    /// A time that does not pass, for the pictures of the tests.
    pub at: Option<Duration>,
    /// Sent once when the frames are too slow.
    pub too_slow: Message,
}

/// What the program remembers between frames.
#[derive(Debug, Default)]
pub struct Watch {
    last: Option<Instant>,
    /// The last frame asked for a next one.
    moving: bool,
    /// One bit for each of the last frames of a moving scene: 1 when slow.
    slow: u32,
    seen: u32,
    told: bool,
}

impl Watch {
    /// Counts a frame that came `gap` after the one before. Whether there are
    /// now too many slow ones.
    pub fn count(&mut self, gap: Duration) -> bool {
        if gap > PAUSE {
            return false;
        }
        self.slow = (self.slow << 1) | u32::from(gap > SLOW);
        self.slow &= (1 << WATCHED) - 1;
        self.seen = (self.seen + 1).min(WATCHED);
        self.slow.count_ones() >= TOO_MANY
    }
}

impl<Message: Clone> shader::Program<Message> for Live<Message> {
    type State = Watch;
    type Primitive = Moment;

    fn update(
        &self,
        state: &mut Watch,
        event: &Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let Event::Window(window::Event::RedrawRequested(now)) = event else {
            return None;
        };
        let now = *now;
        let frame = self.play.frame(self.at.unwrap_or_else(|| clock(now)));
        let mut slow = false;
        if let Some(last) = state.last.filter(|_| state.moving) {
            slow = state.count(now.saturating_duration_since(last));
        }
        state.last = Some(now);
        state.moving = frame.next.is_some();
        if slow && !state.told {
            state.told = true;
            return Some(Action::publish(self.too_slow.clone()));
        }
        // Nothing is asked for at rest, nor with a time that does not pass.
        let next = frame.next.filter(|_| self.at.is_none())?;
        Some(Action::request_redraw_at(now + next))
    }

    fn draw(&self, _state: &Watch, _cursor: mouse::Cursor, _bounds: Rectangle) -> Moment {
        let time = self.at.unwrap_or_else(|| clock(Instant::now()));
        Moment {
            frame: self.play.frame(time),
            stage: self.stage.clone(),
            pictures: self.pictures.clone(),
            photos: self.photos.clone(),
        }
    }
}

/// One frame for the card.
#[derive(Debug)]
pub struct Moment {
    frame: Frame,
    stage: Stage,
    pictures: Arc<Pictures>,
    photos: [Option<Handle>; 5],
}

/// The stage in pixels, `scale` of them for a point.
fn in_pixels(stage: &Stage, scale: f32) -> Stage {
    let placed = stage.placed.map(|placed| match placed {
        Placed::Picture(r) => Placed::Picture(r.scaled(scale)),
        Placed::Sky(r) => Placed::Sky(r.scaled(scale)),
        Placed::Ground => Placed::Ground,
    });
    Stage {
        size: [stage.size[0] * scale, stage.size[1] * scale],
        scale,
        placed,
        ..stage.clone()
    }
}

/// Bytes between two layers in the buffer: what wgpu asks of a dynamic offset.
const STRIDE: u64 = 256;
const LAYER: u64 = 160;
const GLOBALS: u64 = 64;

/// A picture on the card.
struct Held {
    texture: wgpu::Texture,
    group: wgpu::BindGroup,
}

/// What is on the card, shared by every frame.
pub struct Card {
    over: wgpu::RenderPipeline,
    screen: wgpu::RenderPipeline,
    multiply: wgpu::RenderPipeline,
    texture_layout: wgpu::BindGroupLayout,
    globals_layout: wgpu::BindGroupLayout,
    globals: wgpu::Buffer,
    layers: wgpu::Buffer,
    /// The globals and the layers, the noise and the samplers.
    group: wgpu::BindGroup,
    clamped: wgpu::Sampler,
    repeated: wgpu::Sampler,
    noise: Held,
    capacity: u64,
    blank: Held,
    named: HashMap<(Light, &'static str), Held>,
    photos: [Option<(iced::advanced::image::Id, Held)>; 5],
    /// What the last prepared frame draws: blend, picture, offset.
    draws: Vec<(Blend, Picked, u32)>,
    /// The target takes linear colours.
    srgb: bool,
}

#[derive(Clone, Copy)]
enum Picked {
    Named(Light, &'static str),
    Photo(usize),
    Blank,
}

fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    mips: &Mips,
) -> Held {
    let size = wgpu::Extent3d {
        width: mips.width.max(1),
        height: mips.height.max(1),
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("tetrapod scene picture"),
        size,
        mip_level_count: mips.levels.len().max(1) as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let (mut w, mut h) = (size.width, size.height);
    for (level, bytes) in mips.levels.iter().enumerate() {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: level as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("tetrapod scene picture"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(&view),
        }],
    });
    Held { texture, group }
}

fn layers_buffer(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("tetrapod scene layers"),
        size: capacity * STRIDE,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

#[allow(clippy::too_many_arguments)]
fn shared_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
    layers: &wgpu::Buffer,
    clamped: &wgpu::Sampler,
    repeated: &wgpu::Sampler,
    noise: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("tetrapod scene globals"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(clamped),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(repeated),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(noise),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: layers,
                    offset: 0,
                    size: wgpu::BufferSize::new(LAYER),
                }),
            },
        ],
    })
}

fn bytes(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_ne_bytes()).collect()
}

impl shader::Pipeline for Card {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tetrapod scene"),
            source: wgpu::ShaderSource::Wgsl(draw::SHADER.into()),
        });
        let uniform = |dynamic: bool, size: u64| wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: dynamic,
            min_binding_size: wgpu::BufferSize::new(size),
        };
        let picture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty,
            count: None,
        };
        let sampling = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        // iced asks for two groups at most: what every layer shares with the
        // numbers of each layer at its offset, then its picture.
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tetrapod scene globals"),
            entries: &[
                entry(0, uniform(false, GLOBALS)),
                entry(1, sampling),
                entry(2, sampling),
                entry(3, picture),
                entry(4, uniform(true, LAYER)),
            ],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tetrapod scene picture"),
            entries: &[entry(0, picture)],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tetrapod scene"),
            bind_group_layouts: &[&globals_layout, &texture_layout],
            push_constant_ranges: &[],
        });
        let pipeline = |blend: wgpu::BlendState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("tetrapod scene"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    buffers: &[],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };
        let part = |src, dst| wgpu::BlendComponent {
            src_factor: src,
            dst_factor: dst,
            operation: wgpu::BlendOperation::Add,
        };
        use wgpu::BlendFactor as F;
        let keep = part(F::Zero, F::One);
        let over = pipeline(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let screen = pipeline(wgpu::BlendState {
            color: part(F::One, F::OneMinusSrc),
            alpha: keep,
        });
        let multiply = pipeline(wgpu::BlendState {
            color: part(F::Zero, F::Src),
            alpha: keep,
        });
        let sampler = |mode| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("tetrapod scene"),
                address_mode_u: mode,
                address_mode_v: mode,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::FilterMode::Linear,
                ..wgpu::SamplerDescriptor::default()
            })
        };
        let (clamped, repeated) = (
            sampler(wgpu::AddressMode::ClampToEdge),
            sampler(wgpu::AddressMode::Repeat),
        );
        let (w, h, noise) = draw::noise();
        let noise = upload(device, queue, &texture_layout, &Mips::raw(w, h, noise));
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tetrapod scene globals"),
            size: GLOBALS,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let blank = upload(
            device,
            queue,
            &texture_layout,
            &Mips::new(1, 1, vec![255; 4]),
        );
        let capacity = 64;
        let layers = layers_buffer(device, capacity);
        let noise_view = noise
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let group = shared_group(
            device,
            &globals_layout,
            &globals,
            &layers,
            &clamped,
            &repeated,
            &noise_view,
        );
        Card {
            over,
            screen,
            multiply,
            texture_layout,
            globals_layout,
            globals,
            layers,
            group,
            clamped,
            repeated,
            noise,
            capacity,
            blank,
            named: HashMap::new(),
            photos: Default::default(),
            draws: Vec::new(),
            srgb: format.is_srgb(),
        }
    }
}

impl shader::Primitive for Moment {
    type Pipeline = Card;

    fn prepare(
        &self,
        card: &mut Card,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let scale = viewport.scale_factor();
        let mut stage = in_pixels(&self.stage, scale);
        stage.size = [bounds.width * scale, bounds.height * scale];
        let layers = draw::layers(&self.frame, &stage);
        let light = stage.light;
        // What is no longer wanted leaves the card.
        let pictures = &self.pictures;
        card.named.retain(|(held, name), _| {
            pictures.light == Some(*held) && pictures.get(name).is_some()
        });
        let mut kept: Vec<&Layer> = Vec::with_capacity(layers.len());
        let mut picked = Vec::with_capacity(layers.len());
        for layer in &layers {
            let pick = match layer.texture {
                Texture::None => Picked::Blank,
                Texture::Named(name) => {
                    if !card.named.contains_key(&(light, name)) {
                        // Not read yet: this layer waits.
                        let Some(mips) =
                            pictures.get(name).filter(|_| pictures.light == Some(light))
                        else {
                            continue;
                        };
                        let held = upload(device, queue, &card.texture_layout, mips);
                        card.named.insert((light, name), held);
                    }
                    Picked::Named(light, name)
                }
                Texture::Photo(index) => {
                    let Some(Handle::Rgba {
                        id,
                        width,
                        height,
                        pixels,
                    }) = self.photos.get(index).cloned().flatten()
                    else {
                        continue;
                    };
                    let known = card.photos[index]
                        .as_ref()
                        .is_some_and(|(held, _)| *held == id);
                    if !known {
                        let mips = Mips::new(width, height, pixels.to_vec());
                        let held = upload(device, queue, &card.texture_layout, &mips);
                        card.photos[index] = Some((id, held));
                    }
                    Picked::Photo(index)
                }
            };
            kept.push(layer);
            picked.push(pick);
        }
        let needed = kept.len() as u64;
        if needed > card.capacity {
            card.capacity = needed.next_power_of_two();
            card.layers = layers_buffer(device, card.capacity);
            let noise = card
                .noise
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default());
            card.group = shared_group(
                device,
                &card.globals_layout,
                &card.globals,
                &card.layers,
                &card.clamped,
                &card.repeated,
                &noise,
            );
        }
        let mut data = vec![0u8; (needed * STRIDE) as usize];
        for (i, layer) in kept.iter().enumerate() {
            let at = i * STRIDE as usize;
            data[at..at + LAYER as usize].copy_from_slice(&bytes(&layer.uniform()));
        }
        if !data.is_empty() {
            queue.write_buffer(&card.layers, 0, &data);
        }
        let mut globals = draw::globals(&stage, &self.frame);
        globals[3] = f32::from(u8::from(card.srgb));
        queue.write_buffer(&card.globals, 0, &bytes(&globals));
        card.draws = kept
            .iter()
            .zip(picked)
            .enumerate()
            .map(|(i, (layer, pick))| (layer.blend, pick, (i as u64 * STRIDE) as u32))
            .collect();
    }

    fn draw(&self, card: &Card, pass: &mut wgpu::RenderPass<'_>) -> bool {
        for (blend, pick, offset) in &card.draws {
            let pipeline = match blend {
                Blend::Over => &card.over,
                Blend::Screen => &card.screen,
                Blend::Multiply => &card.multiply,
            };
            let group = match pick {
                Picked::Named(light, name) => {
                    card.named.get(&(*light, *name)).map(|held| &held.group)
                }
                Picked::Photo(index) => card.photos[*index].as_ref().map(|(_, held)| &held.group),
                Picked::Blank => Some(&card.blank.group),
            };
            let Some(group) = group else {
                continue;
            };
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &card.group, &[*offset]);
            pass.set_bind_group(1, group, &[]);
            pass.draw(0..6, 0..1);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twenty_slow_frames_of_thirty_are_too_many_and_a_pause_is_not_one() {
        let mut watch = Watch::default();
        let slow = Duration::from_millis(70);
        let fast = Duration::from_millis(33);
        for _ in 0..19 {
            assert!(!watch.count(slow));
        }
        // A hidden window gives a long gap: not counted.
        assert!(!watch.count(Duration::from_secs(5)));
        for _ in 0..10 {
            assert!(!watch.count(fast));
        }
        // 19 slow among the last 29, one more is 20 of 30.
        assert!(watch.count(slow));
        let mut fine = Watch::default();
        for i in 0..300 {
            let gap = if i % 3 == 0 { slow } else { fast };
            assert!(
                !fine.count(gap),
                "a third of the frames slow is not too many"
            );
        }
    }
}
