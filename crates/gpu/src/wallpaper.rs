//! Decode and upload user-selected backgrounds away from the render thread.
//! Each Vulkan device has a bounded queue and a weak index. A window only
//! retains its current selection and releases it on change or close.
use super::{MAX_QUADS, Quad, Renderer};
use anyhow::{Result, ensure};
use hioke_config::Settings;
use hioke_layout::Rect;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{
    Arc, Mutex, OnceLock, Weak,
    atomic::{AtomicUsize, Ordering},
    mpsc::{SyncSender, sync_channel},
};
use wgpu as w;
use winit::window::Window;

const BUDGET: usize = 128 * 1024 * 1024;
static USED: AtomicUsize = AtomicUsize::new(0);
struct Photo {
    texture: w::Texture,
    bytes: usize,
}
impl Drop for Photo {
    fn drop(&mut self) {
        USED.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}
struct Entry {
    path: String,
    photo: OnceLock<Result<Photo, String>>,
    windows: Mutex<Vec<Weak<Window>>>,
}
impl Entry {
    fn load(&self, device: &w::Device, queue: &w::Queue) -> Result<Photo> {
        let img = hioke_wallpaper::read(&self.path)?;
        let limit = device.limits().max_texture_dimension_2d;
        ensure!(
            img.width.max(img.height) <= limit,
            "Background too large for this GPU"
        );
        let bytes = img.rgba.len();
        ensure!(
            USED.try_update(Ordering::Relaxed, Ordering::Relaxed, |v| (v + bytes
                <= BUDGET)
                .then_some(v + bytes))
                .is_ok(),
            "Background texture budget reached"
        );
        let size = w::Extent3d {
            width: img.width,
            height: img.height,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&w::TextureDescriptor {
            label: Some("shared wallpaper"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: w::TextureDimension::D2,
            format: w::TextureFormat::Rgba8Unorm,
            usage: w::TextureUsages::TEXTURE_BINDING | w::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let photo = Photo { texture, bytes };
        queue.write_texture(
            photo.texture.as_image_copy(),
            &img.rgba,
            w::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * img.width),
                rows_per_image: None,
            },
            size,
        );
        Ok(photo)
    }
}
#[derive(Clone, Default)]
pub(super) struct Cache(Rc<RefCell<Loader>>);
#[derive(Default)]
struct Loader {
    entries: HashMap<String, Weak<Entry>>,
    sender: Option<SyncSender<Weak<Entry>>>,
}
impl Loader {
    fn queue(&mut self, entry: &Arc<Entry>, device: &w::Device, queue: &w::Queue) -> Result<()> {
        if self.sender.is_none() {
            let (tx, rx) = sync_channel::<Weak<Entry>>(16);
            let device = device.clone();
            let queue = queue.clone();
            std::thread::Builder::new()
                .name("hioke-wallpaper".into())
                .spawn(move || {
                    while let Ok(weak) = rx.recv() {
                        let Some(entry) = weak.upgrade() else {
                            continue;
                        };
                        let photo = entry.load(&device, &queue).map_err(|e| format!("{e}"));
                        if let Err(e) = &photo {
                            eprintln!("Hioke · Background image: {e}");
                        }
                        let _ = entry.photo.set(photo);
                        let pending = std::mem::take(&mut *entry.windows.lock().unwrap());
                        for window in pending.into_iter().filter_map(|w| w.upgrade()) {
                            window.request_redraw();
                        }
                    }
                })?;
            self.sender = Some(tx);
        }
        self.sender
            .as_ref()
            .unwrap()
            .try_send(Arc::downgrade(entry))
            .map_err(|_| anyhow::anyhow!("Image loader busy. Reload configuration to retry."))
    }
    fn get(
        &mut self,
        path: &str,
        window: &Weak<Window>,
        device: &w::Device,
        queue: &w::Queue,
    ) -> Arc<Entry> {
        self.entries.retain(|_, w| w.strong_count() > 0);
        if let Some(entry) = self.entries.get(path).and_then(Weak::upgrade) {
            let mut list = entry.windows.lock().unwrap();
            list.retain(|w| w.strong_count() > 0);
            if entry.photo.get().is_none() && !list.iter().any(|w| w.ptr_eq(window)) {
                list.push(window.clone());
            }
            drop(list);
            return entry;
        }
        let entry = Arc::new(Entry {
            path: path.to_owned(),
            photo: OnceLock::new(),
            windows: Mutex::new(vec![window.clone()]),
        });
        if let Err(e) = self.queue(&entry, device, queue) {
            let _ = entry.photo.set(Err(e.to_string()));
        }
        self.entries.insert(path.to_owned(), Arc::downgrade(&entry));
        entry
    }
}
pub(super) struct Layer {
    cache: Cache,
    window: Weak<Window>,
    entry: Option<Arc<Entry>>,
    style: [u16; 4],
    dimensions: [u16; 2],
    pub(super) pipeline: Option<w::RenderPipeline>,
    pub(super) group: Option<w::BindGroup>,
}
impl Layer {
    pub(super) fn new(cache: Cache, window: Weak<Window>) -> Self {
        Self {
            cache,
            window,
            entry: None,
            style: [0; 4],
            dimensions: [0; 2],
            pipeline: None,
            group: None,
        }
    }
}
fn pipeline(device: &w::Device, format: w::TextureFormat) -> w::RenderPipeline {
    let module = device.create_shader_module(w::include_wgsl!("wallpaper.wgsl"));
    device.create_render_pipeline(&w::RenderPipelineDescriptor {
        label: Some("wallpaper"),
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
                format,
                blend: None,
                write_mask: w::ColorWrites::ALL,
            })],
        }),
        primitive: w::PrimitiveState {
            topology: w::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}
impl Renderer {
    pub fn invalidate_wallpaper(&mut self) {
        let layer = &mut self.wallpaper;
        layer.cache.0.borrow_mut().entries.clear();
        layer.group = None;
        layer.entry = None;
    }
    pub fn image_status(&self, path: &str) -> Result<(), &str> {
        if path.is_empty() {
            return Ok(());
        }
        match self
            .wallpaper
            .entry
            .as_ref()
            .filter(|e| e.path == path)
            .and_then(|e| e.photo.get())
        {
            None => Err("Loading background…"),
            Some(Ok(_)) => Ok(()),
            Some(Err(e)) => Err(e),
        }
    }
    pub fn select_wallpaper(&mut self, s: &Settings) {
        let l = &mut self.wallpaper;
        if s.background_image.is_empty() {
            l.entry = None;
            l.group = None;
            return;
        }
        l.style = hioke_wallpaper::style(s);
        let mut loader = l.cache.0.borrow_mut();
        if l.entry.as_ref().is_none_or(|e| {
            e.path != s.background_image
                || loader
                    .entries
                    .get(&e.path)
                    .is_none_or(|v| v.as_ptr() != Arc::as_ptr(e))
        }) {
            l.group = None;
            l.entry = Some(loader.get(&s.background_image, &l.window, &self.device, &self.queue));
        }
        if l.group.is_some() {
            return;
        }
        let Some(Ok(photo)) = l.entry.as_ref().and_then(|e| e.photo.get()) else {
            return;
        };
        l.dimensions = [photo.texture.width() as u16, photo.texture.height() as u16];
        let pipeline = l
            .pipeline
            .get_or_insert_with(|| pipeline(&self.device, self.config.format));
        let sampler = self.device.create_sampler(&w::SamplerDescriptor {
            mag_filter: w::FilterMode::Linear,
            min_filter: w::FilterMode::Linear,
            ..Default::default()
        });
        l.group = Some(self.device.create_bind_group(&w::BindGroupDescriptor {
            label: Some("wallpaper"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                w::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform.as_entire_binding(),
                },
                w::BindGroupEntry {
                    binding: 1,
                    resource: w::BindingResource::TextureView(
                        &photo.texture.create_view(&Default::default()),
                    ),
                },
                w::BindGroupEntry {
                    binding: 2,
                    resource: w::BindingResource::Sampler(&sampler),
                },
            ],
        }));
    }
    pub fn paint_wallpaper(&mut self, area: Rect, bg: u32) -> bool {
        if self.wallpaper.group.is_none()
            || self.wallpaper.style[3] == 0
            || self.draw.len() >= MAX_QUADS
            || area.w < 1
            || area.h < 1
        {
            return false;
        }
        let x = area.x.max(0);
        let y = area.y.max(0);
        let w = (area.x + area.w).min(self.width()) - x;
        let h = (area.y + area.h).min(self.height()) - y;
        if w < 1 || h < 1 {
            return false;
        }
        self.previous_background = None;
        // Inline image keys start at one. Key zero selects the wallpaper pipeline.
        self.pictures
            .push((self.draw.len() as u32, 0, [x as _, y as _, w as _, h as _]));
        let [fit, anchor, tile, mix] = self.wallpaper.style;
        let [width, height] = self.wallpaper.dimensions;
        self.draw.push(Quad {
            rect: [area.x as _, area.y as _, area.w as _, area.h as _],
            src: [fit | (anchor << 2) | (tile << 6), mix, width, height],
            rgb: bg,
            kind: (self.opacity * 100.).round() as u32,
        });
        true
    }
}
