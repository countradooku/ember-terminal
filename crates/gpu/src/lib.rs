#![forbid(unsafe_code)]
mod wallpaper;
use anyhow::{Context, Result};
use bytemuck::{Pod, Zeroable};
use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Style, SwashCache, SwashContent, Weight,
};
use hioke_text::UnicodeSegmentation;
use rustc_hash::FxHashMap;
use std::sync::Arc;
use wgpu as w;
use winit::window::Window;

const SIDE: u32 = 2048;
const BACKEND: w::Backends = if cfg!(target_os = "macos") {
    w::Backends::METAL
} else {
    w::Backends::VULKAN
};
// A terminal never needs the discrete GPU of an Intel MacBook, which costs
// battery for as long as any window uses it.
const POWER: w::PowerPreference = if cfg!(target_os = "macos") {
    w::PowerPreference::LowPower
} else {
    w::PowerPreference::HighPerformance
};
// The renderer writes premultiplied colors. CAMetalLayer composites exactly
// that, but wgpu names its only transparent mode PostMultiplied.
const TRANSPARENT: w::CompositeAlphaMode = if cfg!(target_os = "macos") {
    w::CompositeAlphaMode::PostMultiplied
} else {
    w::CompositeAlphaMode::PreMultiplied
};
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Quad {
    rect: [i16; 4],
    src: [u16; 4],
    rgb: u32,
    kind: u32,
}

#[derive(Clone, Copy, Default)]
struct Sprite {
    size: [u16; 2],
    src: [u16; 4],
    left: i32,
    top: i32,
    kind: u32,
}
// Keep fallback glyphs and combining marks inside their grid allocation.
// Resolve the geometry once on atlas insertion, never during a cache hit.
fn fit(sprites: &mut [Sprite], width: i32, height: i32, word: bool) {
    if sprites.is_empty() {
        return;
    }
    let mut left = i32::MAX;
    let mut top = i32::MAX;
    let mut right = i32::MIN;
    let mut bottom = i32::MIN;
    for s in sprites.iter() {
        left = left.min(s.left);
        top = top.min(s.top);
        right = right.max(s.left + i32::from(s.size[0]));
        bottom = bottom.max(s.top + i32::from(s.size[1]));
    }
    let ink_w = (right - left).max(1);
    let ink_h = (bottom - top).max(1);
    let w = if word {
        width.min(ink_w * 3 / 2)
    } else {
        width.min(ink_w)
    };
    let h = height.min(ink_h);
    let x = if word || left < 0 || right > width || width >= height * 4 / 5 {
        (width - w) / 2
    } else {
        left
    };
    let y = top.clamp(0, height - h);
    let project = |px: i32, src: i32, dst: i32| ((px * dst + src / 2) / src).clamp(0, dst);
    for s in sprites {
        let start = project(s.left - left, ink_w, w).min(w - 1);
        let end = project(s.left - left + i32::from(s.size[0]), ink_w, w);
        let y0 = project(s.top - top, ink_h, h).min(h - 1);
        let y1 = project(s.top - top + i32::from(s.size[1]), ink_h, h);
        s.left = x + start;
        s.top = y + y0;
        s.size = [(end - start).max(1) as u16, (y1 - y0).max(1) as u16]
    }
}
type GlyphKey = (char, u8);
struct Font {
    system: FontSystem,
    raster: SwashCache,
    buffer: Buffer,
    family: String,
    features: cosmic_text::FontFeatures,
    simple: FxHashMap<GlyphKey, Vec<Sprite>>,
    clusters: FxHashMap<u8, FxHashMap<String, Vec<Sprite>>>,
    cluster_count: usize,
    color_face: Option<(cosmic_text::fontdb::ID, u32)>,
    cell: [u32; 2],
    x: u32,
    y: u32,
    row: u32,
    full: bool,
}
fn put_pixels(queue: &w::Queue, atlas: &w::Texture, src: [u16; 4], data: &[u8]) {
    let width = src[2] as u32;
    let height = src[3] as u32;
    queue.write_texture(
        w::TexelCopyTextureInfo {
            texture: atlas,
            mip_level: 0,
            origin: w::Origin3d {
                x: src[0] as u32,
                y: src[1] as u32,
                z: 0,
            },
            aspect: w::TextureAspect::All,
        },
        data,
        w::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * width),
            rows_per_image: None,
        },
        w::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}
impl Font {
    fn clear(&mut self) {
        self.simple.clear();
        self.clusters.clear();
        self.cluster_count = 0;
        self.x = 0;
        self.y = 0;
        self.row = 0;
        self.full = false;
    }
    fn shape(&mut self, text: &str, style: u8) {
        self.shape_family(text, style, None)
    }
    fn shape_family(&mut self, text: &str, style: u8, fallback: Option<&str>) {
        let attrs = Attrs::new()
            .family(if let Some(name) = fallback {
                Family::Name(name)
            } else if self.family.is_empty() {
                Family::Monospace
            } else {
                Family::Name(&self.family)
            })
            .font_features(self.features.clone())
            .weight(if style & 1 != 0 {
                Weight::BOLD
            } else {
                Weight::NORMAL
            })
            .style(if style & 2 != 0 {
                Style::Italic
            } else {
                Style::Normal
            });
        self.buffer
            .set_text(&mut self.system, text, &attrs, Shaping::Advanced);
        self.buffer.shape_until_scroll(&mut self.system, false);
    }
    fn rasterize(
        &mut self,
        queue: &w::Queue,
        atlas: &w::Texture,
        text: &str,
        style: u8,
    ) -> Vec<Sprite> {
        if self.full || self.simple.len() + self.cluster_count >= 16384 {
            self.full = true;
            return Vec::new();
        }
        let [cw, ch] = self.cell;
        let width = cw * u32::from(style >> 3);
        if let Some((id, index)) = self.color_face
            && hioke_text::emoji(text)
            && let Some(font) = self.system.get_font(id)
            && let Some(pixels) = hioke_color::render(font.data(), index, text, width, ch)
        {
            let Some(src) = Self::reserve(
                &mut self.x,
                &mut self.y,
                &mut self.row,
                &mut self.full,
                width,
                ch,
            ) else {
                return Vec::new();
            };
            put_pixels(queue, atlas, src, &pixels);
            return vec![Sprite {
                src,
                size: [src[2], src[3]],
                left: 0,
                top: 0,
                kind: 2,
            }];
        }
        let hangul = matches!(
            text.chars().next(),
            Some('\u{1100}'..='\u{11ff}' | '\u{ac00}'..='\u{d7a3}' | '\u{a960}'..='\u{a97f}')
        );
        self.shape(text, style);
        if hangul
            && self
                .buffer
                .layout_runs()
                .any(|r| r.line_w > width as f32 * 1.15 || r.glyphs.iter().any(|g| g.glyph_id == 0))
        {
            self.shape_family(text, style, Some("Noto Sans Mono CJK KR"));
        }
        let mut sprites = self.upload(queue, atlas);
        // Some installations provide COLRv1 emoji with no usable outline.
        if sprites.is_empty() && !self.full && text.chars().any(|c| c as u32 >= 0x2300) {
            for family in ["Noto Emoji", "Symbola"] {
                self.shape_family(text, style, Some(family));
                sprites = self.upload(queue, atlas);
                if !sprites.is_empty() {
                    break;
                }
            }
        }
        if !text.is_ascii() {
            fit(
                &mut sprites,
                width as i32,
                ch as i32,
                text.graphemes(true).nth(1).is_some(),
            );
        }
        sprites
    }
    fn reserve(
        x: &mut u32,
        y: &mut u32,
        row: &mut u32,
        full: &mut bool,
        width: u32,
        height: u32,
    ) -> Option<[u16; 4]> {
        if width > SIDE || height > SIDE || *full {
            return None;
        }
        if *x + width > SIDE {
            *x = 0;
            *y += *row;
            *row = 0;
        }
        if *y + height > SIDE {
            *full = true;
            return None;
        }
        let src = [*x as _, *y as _, width as _, height as _];
        *x += width;
        *row = (*row).max(height);
        Some(src)
    }
    fn upload(&mut self, queue: &w::Queue, atlas: &w::Texture) -> Vec<Sprite> {
        let mut sprites = Vec::new();
        for run in self.buffer.layout_runs() {
            for g in run.glyphs {
                let p = g.physical((0., run.line_y.round()), 1.);
                let Some(img) = self
                    .raster
                    .get_image_uncached(&mut self.system, p.cache_key)
                else {
                    continue;
                };
                let (width, height) = (img.placement.width, img.placement.height);
                if width == 0
                    || height == 0
                    || width > SIDE
                    || height > SIDE
                    || !img.data.iter().any(|&v| v != 0)
                {
                    continue;
                }
                let Some(src) = Self::reserve(
                    &mut self.x,
                    &mut self.y,
                    &mut self.row,
                    &mut self.full,
                    width,
                    height,
                ) else {
                    break;
                };
                let color = img.content == SwashContent::Color;
                let data = match img.content {
                    SwashContent::Mask => {
                        img.data.iter().flat_map(|&v| [255, 255, 255, v]).collect()
                    }
                    SwashContent::Color => img.data,
                    SwashContent::SubpixelMask => img
                        .data
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .flat_map(|c| [255, 255, 255, c[0].max(c[1]).max(c[2])])
                        .collect(),
                };
                put_pixels(queue, atlas, src, &data);
                sprites.push(Sprite {
                    src,
                    size: [src[2], src[3]],
                    left: p.x + img.placement.left,
                    top: p.y - img.placement.top,
                    kind: if color { 2 } else { 1 },
                });
            }
        }
        sprites
    }
}

/// One Vulkan or Metal connection per window group. Surfaces, uniform buffers and
/// glyph atlases remain private to each window for independent DPI and zoom.
#[derive(Clone)]
pub struct Gpu {
    wallpapers: wallpaper::Cache,
    instance: w::Instance,
    adapter: w::Adapter,
    device: w::Device,
    queue: w::Queue,
}
// Cap a frame (including all overview thumbnails) at 24 MiB of CPU instances.
const MAX_QUADS: usize = 1 << 20;

struct InlineTexture {
    group: w::BindGroup,
    image: std::sync::Weak<hioke_graphics::Image>,
    palette: Option<Box<[u32; 256]>>,
}
pub struct Renderer {
    wallpaper: wallpaper::Layer,
    surface: w::Surface<'static>,
    device: w::Device,
    queue: w::Queue,
    config: w::SurfaceConfiguration,
    pipeline: w::RenderPipeline,
    group: w::BindGroup,
    uniform: w::Buffer,
    vertices: w::Buffer,
    atlas: w::Texture,
    font: Font,
    draw: Vec<Quad>,
    previous_background: Option<usize>,
    views: Vec<(u32, [u32; 4])>,
    textures: FxHashMap<u64, InlineTexture>,
    pictures: Vec<(u32, u64, [u32; 4])>,
    pub cw: i32,
    pub ch: i32,
    pub scale: f64,
    pub size: f32,
    line_height: f32,
    padding: u16,
    opacity: f64,
    preview: bool,
    preview_font: Option<(String, f32, f32)>,
}
impl Renderer {
    pub async fn new(
        window: Arc<Window>,
        family: String,
        size: f32,
        shared: &mut Option<Gpu>,
    ) -> Result<Self> {
        let (surface, adapter, device, queue) = if let Some(v) = shared.as_ref() {
            let surface = v.instance.create_surface(window.clone())?;
            (
                surface,
                v.adapter.clone(),
                v.device.clone(),
                v.queue.clone(),
            )
        } else {
            let instance = w::Instance::new(&w::InstanceDescriptor {
                backends: BACKEND,
                ..Default::default()
            });
            let surface = instance.create_surface(window.clone())?;
            let adapter = instance
                .request_adapter(&w::RequestAdapterOptions {
                    compatible_surface: Some(&surface),
                    power_preference: POWER,
                    ..Default::default()
                })
                .await
                .with_context(|| format!("No {BACKEND:?} adapter with presentation support"))?;
            let info = adapter.get_info();
            eprintln!("Hioke · {:?} · {}", info.backend, info.name);
            let limits = w::Limits::default().using_resolution(adapter.limits());
            let (device, queue) = adapter
                .request_device(&w::DeviceDescriptor {
                    required_limits: limits,
                    ..Default::default()
                })
                .await?;
            *shared = Some(Gpu {
                wallpapers: Default::default(),
                instance,
                adapter: adapter.clone(),
                device: device.clone(),
                queue: queue.clone(),
            });
            (surface, adapter, device, queue)
        };
        let mut config = surface
            .get_default_config(&adapter, 1, 1)
            .context("No compatible surface")?;
        if let Some(fmt) = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(|f| !f.is_srgb())
        {
            config.format = fmt;
        }
        if surface
            .get_capabilities(&adapter)
            .alpha_modes
            .contains(&TRANSPARENT)
        {
            config.alpha_mode = TRANSPARENT;
        }
        config.present_mode = w::PresentMode::AutoVsync;
        config.desired_maximum_frame_latency = 2;
        let module = device.create_shader_module(w::include_wgsl!("quad.wgsl"));
        let pipeline = device.create_render_pipeline(&w::RenderPipelineDescriptor {
            label: Some("cell batch"),
            layout: None,
            vertex: w::VertexState {
                module: &module,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[w::VertexBufferLayout {
                    array_stride: size_of::<Quad>() as _,
                    step_mode: w::VertexStepMode::Instance,
                    attributes: &w::vertex_attr_array![0=>Sint16x4,1=>Uint16x4,2=>Uint32,3=>Uint32],
                }],
            },
            fragment: Some(w::FragmentState {
                module: &module,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(w::ColorTargetState {
                    format: config.format,
                    blend: Some(w::BlendState::ALPHA_BLENDING),
                    write_mask: w::ColorWrites::ALL,
                })],
            }),
            primitive: w::PrimitiveState {
                topology: w::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            multisample: Default::default(),
            depth_stencil: None,
            multiview: None,
            cache: None,
        });
        let uniform = device.create_buffer(&w::BufferDescriptor {
            label: None,
            size: 16,
            usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let atlas = device.create_texture(&w::TextureDescriptor {
            label: Some("glyph atlas"),
            size: w::Extent3d {
                width: SIDE,
                height: SIDE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: w::TextureDimension::D2,
            format: w::TextureFormat::Rgba8Unorm,
            usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let group = device.create_bind_group(&w::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                w::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                w::BindGroupEntry {
                    binding: 1,
                    resource: w::BindingResource::TextureView(
                        &atlas.create_view(&Default::default()),
                    ),
                },
            ],
        });
        let vertices = Self::instances(&device, 256 * 1024);
        #[cfg(target_os = "macos")]
        hioke_macos::window::use_srgb(&window);
        let mut system = font_system();
        let family = if system.db().faces().any(|f| {
            f.families
                .iter()
                .any(|(s, _)| s.eq_ignore_ascii_case(&family))
        }) {
            family
        } else {
            String::new()
        };
        let buffer = Buffer::new(&mut system, Metrics::new(16., 21.));
        let color_face = system
            .db()
            .faces()
            .find(|f| {
                f.families
                    .iter()
                    .any(|(name, _)| name == "Noto Color Emoji")
            })
            .map(|face| (face.id, face.index));
        let font = Font {
            color_face,
            cell: [10, 21],
            cluster_count: 0,
            system,
            buffer,
            family,
            features: Default::default(),
            raster: SwashCache::new(),
            simple: Default::default(),
            clusters: Default::default(),
            x: 0,
            y: 0,
            row: 0,
            full: false,
        };
        let mut r = Self {
            wallpaper: wallpaper::Layer::new(
                shared.as_ref().unwrap().wallpapers.clone(),
                Arc::downgrade(&window),
            ),
            surface,
            device,
            queue,
            config,
            pipeline,
            group,
            uniform,
            vertices,
            atlas,
            font,
            draw: Vec::with_capacity(8192),
            previous_background: None,
            views: Vec::new(),
            textures: Default::default(),
            pictures: Vec::new(),
            cw: 0,
            ch: 0,
            scale: window.scale_factor(),
            size,
            line_height: 1.32,
            padding: 8,
            opacity: 1.,
            preview: false,
            preview_font: None,
        };
        r.set_font(size, window.scale_factor());
        let s = window.inner_size();
        r.resize(s.width, s.height);
        Ok(r)
    }
    fn instances(device: &w::Device, size: u64) -> w::Buffer {
        device.create_buffer(&w::BufferDescriptor {
            label: Some("quad instances"),
            size,
            usage: w::BufferUsages::VERTEX | w::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }
    pub fn families(&self) -> Vec<String> {
        families(&self.font.system)
    }
    fn family(&self, name: &str) -> String {
        if self
            .font
            .system
            .db()
            .faces()
            .any(|f| f.families.iter().any(|(s, _)| s.eq_ignore_ascii_case(name)))
        {
            name.to_owned()
        } else {
            String::new()
        }
    }
    pub fn appearance(&mut self, features: &std::collections::BTreeMap<String, u32>, opacity: u8) {
        self.opacity = if self.config.alpha_mode == TRANSPARENT {
            opacity as f64 / 100.
        } else {
            if opacity != 100 {
                static WARNING: std::sync::Once = std::sync::Once::new();
                WARNING.call_once(|| {
                    eprintln!(
                        "Hioke · This display surface does not support premultiplied transparency"
                    )
                })
            }
            1.
        };
        let mut next = cosmic_text::FontFeatures::new();
        for (tag, value) in features {
            if let Ok(bytes) = tag.as_bytes().try_into() {
                next.set(cosmic_text::FeatureTag::new(bytes), *value);
            }
        }
        if self.font.features != next {
            self.font.features = next;
            self.font.clear()
        }
    }
    pub fn configure(&mut self, name: &str, size: f32, line_height: f32, padding: u16) {
        self.font.family = self.family(name);
        self.line_height = line_height;
        self.padding = padding;
        self.set_font(size, self.scale);
    }
    // Draw the preview before the settings controls. A different style bit
    // separates its glyphs without allocating a second GPU atlas.
    pub fn preview(
        &mut self,
        name: &str,
        size: f32,
        line_height: f32,
        paint: impl FnOnce(&mut Self),
    ) {
        debug_assert!(self.draw.is_empty());
        if self
            .preview_font
            .as_ref()
            .is_none_or(|(n, s, h)| n != name || *s != size || *h != line_height)
        {
            self.preview_font = Some((name.into(), size, line_height));
            self.font.clear();
        }
        let family = self.family(name);
        let old = std::mem::replace(&mut self.font.family, family);
        let (old_size, old_height) = (self.size, self.line_height);
        self.preview = true;
        self.line_height = line_height;
        self.metrics_for(size, self.scale);
        paint(self);
        self.preview = false;
        self.font.family = old;
        self.line_height = old_height;
        self.metrics_for(old_size, self.scale);
    }
    pub fn set_font(&mut self, size: f32, scale: f64) {
        self.font.clear();
        self.metrics_for(size, scale);
    }
    fn metrics_for(&mut self, size: f32, scale: f64) {
        self.size = size.clamp(8., 48.);
        self.scale = scale;
        let px = (self.size * scale as f32).clamp(8., 128.);
        self.ch = (px * self.line_height).round() as i32;
        self.font
            .buffer
            .set_metrics(&mut self.font.system, Metrics::new(px, self.ch as f32));
        self.font.shape("M", 0);
        self.cw = self
            .font
            .buffer
            .layout_runs()
            .next()
            .map_or((px * 0.6).ceil() as i32, |r| r.line_w.round() as i32)
            .max(4);
        self.font.cell = [self.cw as u32, self.ch as u32];
    }
    pub fn resize(&mut self, width: u32, height: u32) {
        let max = self.device.limits().max_texture_dimension_2d.min(32000);
        self.config.width = width.clamp(1, max);
        self.config.height = height.clamp(1, max);
        self.surface.configure(&self.device, &self.config);
        let screen = [
            2. / self.config.width as f32,
            -2. / self.config.height as f32,
            self.config.format.is_srgb() as u8 as f32,
            0.,
        ];
        self.queue
            .write_buffer(&self.uniform, 0, bytemuck::cast_slice(&screen));
    }
    pub fn width(&self) -> i32 {
        self.config.width as i32
    }
    pub fn height(&self) -> i32 {
        self.config.height as i32
    }
    pub fn bar(&self) -> i32 {
        self.ch + (16. * self.scale).round() as i32
    }
    pub fn pad(&self) -> i32 {
        (self.padding as f64 * self.scale).round() as i32
    }
    pub fn metrics(&self) -> hioke_layout::Metrics {
        hioke_layout::Metrics {
            cw: self.cw,
            ch: self.ch,
            pad: self.pad(),
        }
    }
    /// A moved pane can keep its images alive indefinitely in another window.
    pub fn release_pictures(&mut self) {
        self.textures.clear();
        self.pictures.clear();
    }
    pub fn begin(&mut self) {
        self.draw.clear();
        self.views.clear();
        self.pictures.clear();
        if !self.textures.is_empty() {
            self.textures
                .retain(|_, texture| texture.image.strong_count() != 0);
        }
        self.previous_background = None;
        if self.font.full || self.font.simple.len() + self.font.cluster_count >= 16384 {
            self.font.clear()
        }
    }
    #[inline]
    pub fn background(&mut self, x: i32, y: i32, width: i32, height: i32, rgb: u32) {
        if width <= 0 || height <= 0 || self.draw.len() >= MAX_QUADS {
            return;
        }
        // A span can grow even when glyph instances follow it in the batch.
        if let Some(i) = self.previous_background {
            let last = &mut self.draw[i];
            if width <= i16::MAX as i32 - last.rect[2] as i32
                && last.rgb == rgb
                && last.rect[1] as i32 == y
                && last.rect[3] as i32 == height
                && last.rect[0] as i32 + last.rect[2] as i32 == x
            {
                last.rect[2] += width as i16;
                return;
            }
        }
        self.previous_background = Some(self.draw.len());
        self.rect(x, y, width, height, rgb);
    }
    #[inline]
    pub fn rect(&mut self, x: i32, y: i32, width: i32, height: i32, rgb: u32) {
        if width > 0 && height > 0 && self.draw.len() < MAX_QUADS {
            self.draw.push(Quad {
                rect: [x as _, y as _, width as _, height as _],
                src: [0; 4],
                rgb,
                kind: 0,
            });
        }
    }
    #[inline]
    pub fn glyph(
        &mut self,
        pos: (i32, i32),
        c: char,
        extra: &[char],
        columns: u8,
        style: u8,
        rgb: u32,
    ) {
        if c.is_control() || (c == ' ' && extra.is_empty()) || self.draw.len() >= MAX_QUADS {
            return;
        }
        if !extra.is_empty() {
            let mut buf = [0; hioke_text::CAPACITY];
            let key = hioke_text::encode(&mut buf, c, extra, None);
            return self.word(pos, key, columns, style, rgb);
        }
        let style = (style & 3) | (u8::from(self.preview) << 2) | (columns.clamp(1, 2) << 3);
        let sprites = {
            let key = (c, style);
            if let Some(s) = self.font.simple.get(&key) {
                s
            } else {
                if self.font.full {
                    return;
                }
                let s = self.font.rasterize(
                    &self.queue,
                    &self.atlas,
                    c.encode_utf8(&mut [0; 4]),
                    style,
                );
                self.font.simple.entry(key).or_insert(s)
            }
        };
        Self::draw_sprites(&mut self.draw, pos, sprites, rgb);
    }
    pub fn word(&mut self, pos: (i32, i32), key: &str, columns: u8, style: u8, rgb: u32) {
        self.tinted_word(pos, key, columns, style, &[rgb])
    }

    /// Keep shaping and atlas entries independent of selection, cursor and
    /// terminal colors. Split only the quads that cross a tint boundary.
    pub fn tinted_word(
        &mut self,
        pos: (i32, i32),
        key: &str,
        columns: u8,
        style: u8,
        colors: &[u32],
    ) {
        if colors.is_empty() || key.is_empty() || key.len() > 256 || self.draw.len() >= MAX_QUADS {
            return;
        }
        let style = (style & 3) | (u8::from(self.preview) << 2) | (columns.clamp(1, 31) << 3);
        let sprites = if let Some(s) = self.font.clusters.get(&style).and_then(|map| map.get(key)) {
            s
        } else {
            if self.font.full {
                return;
            }
            let s = self.font.rasterize(&self.queue, &self.atlas, key, style);
            self.font.cluster_count += 1;
            self.font
                .clusters
                .entry(style)
                .or_default()
                .entry(key.to_owned())
                .or_insert(s)
        };
        if colors.iter().all(|rgb| *rgb == colors[0]) {
            Self::draw_sprites(&mut self.draw, pos, sprites, colors[0]);
            return;
        }
        let (x, y) = pos;
        for s in sprites {
            let width = i32::from(s.size[0]);
            let mut start = 0;
            while start < width && self.draw.len() < MAX_QUADS {
                let col = ((s.left + start) / self.cw).clamp(0, colors.len() as i32 - 1) as usize;
                let rgb = colors[col];
                let mut next = col + 1;
                while next < colors.len() && colors[next] == rgb {
                    next += 1
                }
                let end = if next == colors.len() {
                    width
                } else {
                    (next as i32 * self.cw - s.left).clamp(start + 1, width)
                };
                // The two high 15-bit fields trim the quad in display pixels.
                // Keep the original sprite dimensions for precise UVs.
                self.draw.push(Quad {
                    rect: [
                        (x + s.left) as _,
                        (y + s.top) as _,
                        width as _,
                        s.size[1] as _,
                    ],
                    src: s.src,
                    rgb,
                    kind: s.kind | ((start as u32) << 2) | (((width - end) as u32) << 17),
                });
                start = end;
            }
        }
    }
    fn draw_sprites(draw: &mut Vec<Quad>, (x, y): (i32, i32), sprites: &[Sprite], rgb: u32) {
        for s in sprites.iter().take(MAX_QUADS - draw.len()) {
            draw.push(Quad {
                rect: [
                    (x + s.left) as _,
                    (y + s.top) as _,
                    s.size[0] as _,
                    s.size[1] as _,
                ],
                src: s.src,
                rgb,
                kind: s.kind,
            });
        }
    }
    pub fn text(&mut self, mut x: i32, y: i32, s: &str, color: u32, end: i32, bold: bool) {
        if s.is_ascii() {
            for c in s.bytes() {
                if x + self.cw > end {
                    break;
                }
                if !c.is_ascii_control() {
                    self.glyph((x, y), c as char, &[], 1, bold as u8, color);
                    x += self.cw;
                }
            }
            return;
        }
        for cluster in s.graphemes(true) {
            let columns = hioke_text::cluster_width(cluster) as u8;
            let w = i32::from(columns) * self.cw;
            if x + w > end {
                break;
            }
            if w == 0 {
                continue;
            }
            let mut chars = cluster.chars();
            let Some(first) = chars.next() else { continue };
            let mut rest = [' '; hioke_text::MARKS];
            let n = chars.zip(&mut rest).map(|(c, slot)| *slot = c).count();
            self.glyph((x, y), first, &rest[..n], columns, bold as u8, color);
            x += w;
        }
    }
    /// Reuse the glyph pipeline with an image texture for the marked instance.
    pub fn picture(
        &mut self,
        p: &hioke_graphics::Placement,
        bounds: hioke_layout::Rect,
        offset: i32,
        palette: Option<&[u32; 256]>,
    ) -> Option<hioke_layout::Rect> {
        if self.draw.len() >= MAX_QUADS {
            return None;
        }
        let (width, height) = p.size(self.cw, self.ch);
        let mut x = bounds.x + p.col * self.cw + p.offset[0];
        let mut y = bounds.y + (p.row + offset) * self.ch + p.offset[1];
        if !p.natural_size() {
            x += (p.cols * self.cw - p.offset[0] - width) / 2;
            y += (p.rows * self.ch - p.offset[1] - height) / 2;
        }
        let mut x0 = bounds.x.max(0);
        let mut y0 = bounds.y.max(0);
        let mut x1 = (bounds.x + bounds.w).min(self.width());
        let mut y1 = (bounds.y + bounds.h).min(self.height());
        if let Some([l, t, r, b]) = p.clip {
            x0 = x0.max(bounds.x + l * self.cw);
            y0 = y0.max(bounds.y + (t + offset) * self.ch);
            x1 = x1.min(bounds.x + r * self.cw);
            y1 = y1.min(bounds.y + (b + offset) * self.ch);
        }
        if x1 <= x0
            || y1 <= y0
            || x >= x1
            || y >= y1
            || x + width <= x0
            || y + height <= y0
            || width > 32767
            || height > 32767
        {
            return None;
        }
        let img = &p.image;
        if self
            .textures
            .get(&img.key)
            .is_none_or(|t| t.palette.as_deref() != palette)
        {
            let size = w::Extent3d {
                width: img.width,
                height: img.height,
                depth_or_array_layers: 1,
            };
            let tex = self.device.create_texture(&w::TextureDescriptor {
                label: Some("inline image"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: w::TextureDimension::D2,
                format: w::TextureFormat::Rgba8Unorm,
                usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let mapped = palette.map(|colors| {
                let mut out = img.rgba.clone();
                for pixel in out.as_chunks_mut::<4>().0 {
                    let [_, r, g, b] = colors[pixel[0] as usize].to_be_bytes();
                    pixel[..3].copy_from_slice(&[r, g, b]);
                }
                out
            });
            self.queue.write_texture(
                tex.as_image_copy(),
                mapped.as_deref().unwrap_or(&img.rgba),
                w::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * img.width),
                    rows_per_image: None,
                },
                size,
            );
            let group = self.device.create_bind_group(&w::BindGroupDescriptor {
                label: Some("inline image"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    w::BindGroupEntry {
                        binding: 0,
                        resource: self.uniform.as_entire_binding(),
                    },
                    w::BindGroupEntry {
                        binding: 1,
                        resource: w::BindingResource::TextureView(
                            &tex.create_view(&Default::default()),
                        ),
                    },
                ],
            });
            self.textures.insert(
                img.key,
                InlineTexture {
                    group,
                    image: Arc::downgrade(img),
                    palette: palette.copied().map(Box::new),
                },
            );
        }
        self.previous_background = None;
        self.pictures.push((
            self.draw.len() as u32,
            img.key,
            [x0 as _, y0 as _, (x1 - x0) as _, (y1 - y0) as _],
        ));
        self.draw.push(Quad {
            rect: [x as _, y as _, width as _, height as _],
            src: p.source,
            rgb: 0,
            kind: 2,
        });
        let left = x.max(x0);
        let top = y.max(y0);
        Some(hioke_layout::Rect {
            x: left,
            y: top,
            w: (x + width).min(x1) - left,
            h: (y + height).min(y1) - top,
        })
    }
    /// Reuse normal pane batches in a smaller Vulkan viewport. No capture,
    /// readback, extra render target or PTY resize is required.
    pub fn thumbnail(&mut self, area: hioke_layout::Rect, paint: impl FnOnce(&mut Self)) {
        let w = self.config.width;
        let h = self.config.height;
        if area.x < 0
            || area.y < 0
            || area.w < 1
            || area.h < 1
            || area.x + area.w > self.width()
            || area.y + area.h > self.height()
        {
            return;
        }
        let bounds = [area.x as u32, area.y as u32, area.w as u32, area.h as u32];
        let first = self.draw.len();
        let start = self.pictures.len();
        self.previous_background = None;
        paint(self);
        self.previous_background = None;
        if self.draw.len() == first {
            return;
        }
        for quad in &mut self.draw[first..] {
            if quad.kind & 3 == 1 {
                quad.kind |= 2
            }
        }
        self.views.push((first as u32, bounds));
        self.views.push((self.draw.len() as u32, [0, 0, w, h]));
        for (_, _, clip) in &mut self.pictures[start..] {
            let [x, y, width, height] = *clip;
            let x0 = x * bounds[2] / w;
            let y0 = y * bounds[3] / h;
            let x1 = ((x + width) * bounds[2]).div_ceil(w);
            let y1 = ((y + height) * bounds[3]).div_ceil(h);
            *clip = [bounds[0] + x0, bounds[1] + y0, x1 - x0, y1 - y0];
        }
    }
    pub fn present(&mut self, window: &Window, bg: u32) -> Result<()> {
        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(w::SurfaceError::Outdated | w::SurfaceError::Lost) => {
                self.resize(self.config.width, self.config.height);
                window.request_redraw();
                return Ok(());
            }
            Err(w::SurfaceError::Timeout) => {
                window.request_redraw();
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        };
        let view = frame.texture.create_view(&Default::default());
        let bytes = bytemuck::cast_slice(&self.draw);
        if bytes.len() as u64 > self.vertices.size() {
            self.vertices = Self::instances(&self.device, bytes.len().next_power_of_two() as u64);
        }
        self.queue.write_buffer(&self.vertices, 0, bytes);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let channel = |v: u32| {
            let v = (v & 255) as f64 / 255.;
            if !self.config.format.is_srgb() {
                v
            } else if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        {
            let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(w::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: w::Operations {
                        load: w::LoadOp::Clear(w::Color {
                            r: channel(bg >> 16) * self.opacity,
                            g: channel(bg >> 8) * self.opacity,
                            b: channel(bg) * self.opacity,
                            a: self.opacity,
                        }),
                        store: w::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.group, &[]);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            let mut from = 0;
            let mut clip = [0, 0, self.config.width, self.config.height];
            let mut views = self.views.iter().peekable();
            let mut pictures = self.pictures.iter().peekable();
            loop {
                let v = views.peek().map_or(u32::MAX, |v| v.0);
                let p = pictures.peek().map_or(u32::MAX, |p| p.0);
                let idx = v.min(p);
                if idx == u32::MAX {
                    break;
                }
                if idx > from {
                    pass.draw(0..4, from..idx)
                }
                if v <= p {
                    clip = views.next().unwrap().1;
                    let [x, y, w, h] = clip;
                    pass.set_viewport(x as f32, y as f32, w as f32, h as f32, 0., 1.);
                    pass.set_scissor_rect(x, y, w, h);
                    from = idx;
                } else {
                    let &(_, key, [x, y, width, height]) = pictures.next().unwrap();
                    if key == 0 {
                        pass.set_pipeline(self.wallpaper.pipeline.as_ref().unwrap());
                        pass.set_bind_group(0, self.wallpaper.group.as_ref().unwrap(), &[]);
                    } else {
                        pass.set_bind_group(0, &self.textures[&key].group, &[]);
                    }
                    pass.set_scissor_rect(x, y, width, height);
                    pass.draw(0..4, idx..idx + 1);
                    if key == 0 {
                        pass.set_pipeline(&self.pipeline);
                    }
                    pass.set_bind_group(0, &self.group, &[]);
                    pass.set_scissor_rect(clip[0], clip[1], clip[2], clip[3]);
                    from = idx + 1;
                }
            }
            if from < self.draw.len() as u32 {
                pass.draw(0..4, from..self.draw.len() as u32);
            }
        }
        self.queue.submit([encoder.finish()]);
        window.pre_present_notify();
        frame.present();
        Ok(())
    }
}

fn font_system() -> FontSystem {
    #[allow(unused_mut)]
    let mut system = FontSystem::new();
    // The usual default is Courier New, which is too light for a terminal.
    #[cfg(target_os = "macos")]
    system.db_mut().set_monospace_family("Menlo");
    system
}
pub fn monospace_fonts() -> Vec<String> {
    families(&font_system())
}
fn families(system: &FontSystem) -> Vec<String> {
    let mut names: Vec<_> = system
        .db()
        .faces()
        .filter(|f| f.monospaced)
        .filter_map(|f| f.families.first().map(|(name, _)| name.clone()))
        .collect();
    names.sort();
    names.dedup();
    names
}

#[cfg(test)]
mod fit_tests {
    use super::*;
    #[test]
    fn overwide_fallback_and_marks_stay_in_bounds() {
        for word in [false, true] {
            let make = |left, top, size| Sprite {
                left,
                top,
                size,
                kind: 1,
                src: [0; 4],
            };
            let mut glyphs = [
                make(-4, 2, [31, 27]),
                make(13, -6, [8, 5]),
                make(26, 3, [4, 4]),
            ];
            fit(&mut glyphs, 20, 21, word);
            for g in glyphs {
                assert!(g.left >= 0 && g.top >= 0 && g.size[0] > 0 && g.size[1] > 0);
                assert!(g.left + i32::from(g.size[0]) <= 20 && g.top + i32::from(g.size[1]) <= 21);
            }
        }
    }
}
