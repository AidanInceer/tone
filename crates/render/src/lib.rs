//! Runs the edit pipeline on the GPU. The app, thumbnails and export all use this one renderer.
use anyhow::{Context, Result};
use photo_core::{
    EditState, Param, SPECS, curve, geometry,
    lens::LensMap,
    params::{
        Combine, LOCAL, MAX_BRUSHES, MAX_MASKS, MAX_PARTS, MAX_POINTS, MAX_SPOTS, MaskShape, Rect,
        Spot, SpotKind,
    },
};
use photo_decode::LinearImage;
use rayon::prelude::*;
use std::sync::Arc;
use wgpu::*;

pub use wgpu;

const HEAD: usize = 32;
const SPOT: usize = 11;
/// Points around healed strokes, for all strokes together and for one.
const EDGES: usize = 512;
const EDGE: usize = 40;
const MASK: usize = 36;
const PART: usize = 12;
const POINT: usize = 7;
/// Offsets into the data array: name, position after the parameters.
const LAYOUT: &[(&str, usize)] = &[
    ("RECT", 0),
    ("VIEW", 4),
    ("FRAME", 8),
    ("SRC", 9),
    ("OUT", 10),
    ("LONG", 11),
    ("LOD", 12),
    ("FLIP", 13),
    ("TURNS", 15),
    ("FILL", 16),
    ("MONO", 17),
    ("LOOK", 18),
    ("VSTYLE", 20),
    ("CLIP", 21),
    ("SHOW", 22),
    ("NSPOT", 23),
    ("NMASK", 24),
    ("NPOINT", 25),
    ("HASBASE", 26),
    ("OVERLAY", 27),
    ("LENSON", 28),
    ("FRINGE", 29),
    ("SKIP", 30),
    ("BASE", HEAD),
    ("CURVE", HEAD + 256),
    ("SPOT", HEAD + 1024),
    ("MASK", HEAD + 1024 + MAX_SPOTS * SPOT),
    ("PART", HEAD + 1024 + MAX_SPOTS * SPOT + MAX_MASKS * MASK),
    (
        "POINT",
        HEAD + 1024 + MAX_SPOTS * SPOT + MAX_MASKS * MASK + MAX_PARTS * PART,
    ),
    ("EDGE", LEN - LENS - EDGES * 2),
    ("LENS", LEN - LENS),
];
/// Distortion, red, blue and vignetting of the lens.
const LENS: usize = 14;
const LEN: usize = HEAD
    + 1024
    + MAX_SPOTS * SPOT
    + MAX_MASKS * MASK
    + MAX_PARTS * PART
    + MAX_POINTS * POINT
    + EDGES * 2
    + LENS;
/// Brush masks are this many pixels wide and high.
const BRUSH: u32 = 2048;
/// Cameras add some colour to their own JPEGs. This brings RAW files close to them.
const RAW_SATURATION: f32 = 0.08;

/// Half the width and height. It gives the same pixels as the first smaller copy that the GPU makes.
fn halved(img: &LinearImage) -> LinearImage {
    let (w, h) = ((img.width / 2).max(1), (img.height / 2).max(1));
    // For each new pixel: the two old ones that it lies between, and the share of the second.
    let steps = |new: usize, old: usize| -> Vec<(usize, usize, f32)> {
        (0..new)
            .map(|i| {
                let x = (i as f32 + 0.5) * old as f32 / new as f32 - 0.5;
                let a = x.max(0.0) as usize;
                (a, (a + 1).min(old - 1), x - a as f32)
            })
            .collect()
    };
    let (xs, ys) = (steps(w, img.width), steps(h, img.height));
    let mut pixels = vec![[half::f16::ZERO; 4]; w * h];
    pixels.par_chunks_mut(w).zip(&ys).for_each(|(row, y)| {
        let line = |y: usize| &img.pixels[y * img.width..][..img.width];
        let (a, b) = (line(y.0), line(y.1));
        for (p, x) in row.iter_mut().zip(&xs) {
            for k in 0..4 {
                let mix = |r: &[[half::f16; 4]]| {
                    let (l, m) = (r[x.0][k].to_f32(), r[x.1][k].to_f32());
                    l + (m - l) * x.2
                };
                let (t, u) = (mix(a), mix(b));
                p[k] = half::f16::from_f32(t + (u - t) * y.2);
            }
        }
    });
    LinearImage {
        width: w,
        height: h,
        pixels,
        base_curve: img.base_curve.clone(),
    }
}
/// True if `upload_small` is enough for these edits. `scale` is the size on screen of one pixel of the
/// original file, in pixels.
pub fn small_is_enough(e: &EditState, scale: f32) -> bool {
    let e = e.effective();
    // Which of the smaller copies the screen shows. The first of them is the largest one of the small upload.
    let level = (0.5 / scale.max(1e-6) * 100.0 / e.get(Param::Scale)).log2();
    let noise = |v: f32| v != 0.0 && level < 2.0;
    let fine = |m: &photo_core::params::Mask| {
        let brush = |p: &photo_core::params::MaskPart| {
            matches!(p.shape, MaskShape::Brush { .. }) && p.edges > 0.0
        };
        m.parts.iter().any(brush)
            || LOCAL
                .iter()
                .zip(m.adjust)
                .any(|(p, v)| *p == Param::Noise && noise(v))
    };
    level >= 1.0 && !noise(e.get(Param::Noise)) && !e.masks.iter().any(fine)
}
/// Points just outside a healed stroke, evenly around it. `aspect` is width by height.
fn edge_points(all: &[&Spot], aspect: f32) -> Vec<[f32; 2]> {
    let mut v = vec![];
    for (i, s) in all.iter().enumerate() {
        let r = s.size / 200.0 * 1.06;
        for k in 0..12 {
            // Each dab starts at another angle, so that the points of a long stroke do not form lines.
            let a = (k as f32 + (i % 3) as f32 / 3.0) * std::f32::consts::TAU / 12.0;
            let p = [s.at[0] + a.cos() * r / aspect, s.at[1] + a.sin() * r];
            let inside = |o: &&Spot| {
                let d = ((p[0] - o.at[0]) * aspect).hypot(p[1] - o.at[1]);
                d < o.size / 200.0 * 1.02
            };
            if p.iter().all(|x| (0.0..=1.0).contains(x)) && !all.iter().any(inside) {
                v.push(p);
            }
        }
    }
    let n = v.len();
    if n > EDGE {
        v = (0..EDGE).map(|k| v[k * n / EDGE]).collect();
    }
    v
}
/// Painted masks. Only new paint is drawn, so that long strokes stay fast.
struct BrushStore {
    layers: Vec<Painted>,
    texture: Texture,
    /// The photo at the size of the masks, for brushes that follow edges.
    guide: Option<Vec<[u8; 4]>>,
}
#[derive(Default)]
struct Painted {
    dabs: Vec<[f32; 3]>,
    feather: f32,
    edges: f32,
    px: Vec<u8>,
}

/// A photo in GPU memory, with smaller copies for blurs.
pub struct GpuImage {
    view: TextureView,
    texture: Texture,
    brush: std::sync::Mutex<BrushStore>,
    base: Option<Vec<f32>>,
    /** The size that this photo has at half size. */
    pub width: u32,
    pub height: u32,
    /** How often the texture is halved again: 1 for a copy that is only as large as the screen needs. */
    skip: u32,
    /** Long edge of the original file. */
    pub full_long: u32,
}
impl GpuImage {
    pub fn aspect(&self) -> f32 {
        self.width as f32 / self.height as f32
    }
    pub fn bytes(&self) -> u64 {
        (self.width as u64 * self.height as u64 * 8 * 4 / 3) >> (2 * self.skip)
    }
}
impl Drop for GpuImage {
    fn drop(&mut self) {
        self.texture.destroy();
    }
}

/// What to draw.
#[derive(Clone, Copy, Debug)]
pub struct View {
    /** Part of the output to draw, 0..1. */
    pub area: Rect,
    /** Ignore the crop and show the whole photo. */
    pub uncropped: bool,
    /** Bit 1: mark clipped highlights. Bit 2: shadows. */
    pub clip: u32,
    /** Mask to show on top of the photo. */
    pub mask: Option<usize>,
    /** How to show it: 0 red, 1 green, 2 blue, 3 white on black. */
    pub overlay: u32,
}
impl Default for View {
    fn default() -> Self {
        Self {
            area: Rect::FULL,
            uncropped: false,
            clip: 0,
            mask: None,
            overlay: 0,
        }
    }
}

type Later = std::sync::LazyLock<RenderPipeline, Box<dyn FnOnce() -> RenderPipeline + Send>>;
pub struct Renderer {
    pub device: Device,
    pub queue: Queue,
    layout: BindGroupLayout,
    /// For the screen. The driver can need two seconds for it after an update, so it is built in the background.
    display: Arc<Later>,
    /// For export, built at the first export.
    precise: Arc<Later>,
    mip: RenderPipeline,
    sampler: Sampler,
}

fn make(
    device: &Device,
    module: &ShaderModule,
    layout: Option<&PipelineLayout>,
    format: TextureFormat,
) -> RenderPipeline {
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: None,
        layout,
        vertex: VertexState {
            module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(FragmentState {
            module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(ColorTargetState {
                format,
                blend: None,
                write_mask: ColorWrites::ALL,
            })],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}
impl Renderer {
    /// A renderer without a window. Used by export tools and tests.
    pub fn headless() -> Result<Self> {
        // WGPU_BACKEND chooses the graphics system, for tests.
        let mut d = InstanceDescriptor::new_without_display_handle();
        if let Some(b) = Backends::from_env() {
            d.backends = b;
        }
        let i = Instance::new(d);
        let a = pollster::block_on(i.request_adapter(&RequestAdapterOptions {
            power_preference: PowerPreference::HighPerformance,
            ..Default::default()
        }))?;
        let (d, q) = pollster::block_on(a.request_device(&DeviceDescriptor {
            required_limits: a.limits(),
            ..Default::default()
        }))?;
        Ok(Self::new(d, q))
    }
    pub fn new(device: Device, queue: Queue) -> Self {
        let mut src = String::new();
        for (i, s) in SPECS.iter().enumerate() {
            src += &format!("const P_{} = {i}u;\n", s.key);
        }
        for (n, o) in LAYOUT {
            src += &format!("const D_{n} = {}u;\n", SPECS.len() + o);
        }
        src += include_str!("edit.wgsl");
        let edit = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("edit"),
            source: ShaderSource::Wgsl(src.into()),
        });
        let mips = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("mip"),
            source: ShaderSource::Wgsl(include_str!("mip.wgsl").into()),
        });
        let tex = |binding, view_dimension| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::FRAGMENT,
            ty: BindingType::Texture {
                sample_type: TextureSampleType::Float { filterable: true },
                view_dimension,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("edit"),
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                tex(1, TextureViewDimension::D2),
                BindGroupLayoutEntry {
                    binding: 2,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Sampler(SamplerBindingType::Filtering),
                    count: None,
                },
                tex(3, TextureViewDimension::D2Array),
            ],
        });
        let pl = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let mip = make(&device, &mips, None, TextureFormat::Rgba16Float);
        let later = |format| {
            let (device, edit, pl) = (device.clone(), edit.clone(), pl.clone());
            let build = move || make(&device, &edit, Some(&pl), format);
            Arc::new(Later::new(Box::new(build)))
        };
        let (display, precise) = (
            later(TextureFormat::Rgba8Unorm),
            later(TextureFormat::Rgba16Float),
        );
        let first = display.clone();
        std::thread::spawn(move || {
            std::sync::LazyLock::force(&first);
        });
        let sampler = device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: MipmapFilterMode::Linear,
            ..Default::default()
        });
        Self {
            device,
            queue,
            layout,
            display,
            precise,
            mip,
            sampler,
        }
    }

    /// Copies a photo to the GPU. The caller can drop the CPU copy straight after.
    pub fn upload(&self, img: &LinearImage, full_long: u32) -> GpuImage {
        let size = (img.width as u32, img.height as u32);
        self.upload_as(img, full_long, size, 0)
    }
    /// The same with a quarter of the pixels. While `small_is_enough` is true, the result looks the same.
    pub fn upload_small(&self, img: &LinearImage, full_long: u32) -> GpuImage {
        let size = (img.width as u32, img.height as u32);
        self.upload_as(&halved(img), full_long, size, 1)
    }
    /// The small copy of a photo that is on the GPU already, from its smaller levels. It takes no time.
    pub fn smaller(&self, img: &GpuImage) -> GpuImage {
        let size = Extent3d {
            width: (img.texture.width() / 2).max(1),
            height: (img.texture.height() / 2).max(1),
            depth_or_array_layers: 1,
        };
        let levels = (img.texture.mip_level_count() - 1).max(1);
        let texture = self.device.create_texture(&TextureDescriptor {
            label: Some("photo"),
            size,
            mip_level_count: levels,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: img.texture.format(),
            usage: img.texture.usage(),
            view_formats: &[],
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        for l in 0..levels.min(img.texture.mip_level_count() - 1) {
            let at = |texture, mip_level| TexelCopyTextureInfo {
                texture,
                mip_level,
                origin: Origin3d::ZERO,
                aspect: TextureAspect::All,
            };
            let part = size.mip_level_size(l, TextureDimension::D2);
            enc.copy_texture_to_texture(at(&img.texture, l + 1), at(&texture, l), part);
        }
        self.queue.submit([enc.finish()]);
        GpuImage {
            view: texture.create_view(&Default::default()),
            texture,
            brush: std::sync::Mutex::new(BrushStore {
                layers: vec![],
                texture: self.brush_texture(0),
                guide: None,
            }),
            base: img.base.clone(),
            width: img.width,
            height: img.height,
            skip: img.skip + 1,
            full_long: img.full_long,
        }
    }
    fn upload_as(
        &self,
        img: &LinearImage,
        full_long: u32,
        whole: (u32, u32),
        skip: u32,
    ) -> GpuImage {
        let (width, height) = (img.width as u32, img.height as u32);
        let size = Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let levels = size.max_mips(TextureDimension::D2).min(9);
        let texture = self.device.create_texture(&TextureDescriptor {
            label: Some("photo"),
            size,
            mip_level_count: levels,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba16Float,
            usage: TextureUsages::TEXTURE_BINDING
                | TextureUsages::COPY_DST
                | TextureUsages::COPY_SRC
                | TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        // Rows go in blocks, so that the driver's staging memory stays small.
        let rows = 512;
        for y in (0..height).step_by(rows) {
            let n = (rows as u32).min(height - y);
            let part = &img.pixels[(y * width) as usize..((y + n) * width) as usize];
            self.queue.write_texture(
                TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: Origin3d { x: 0, y, z: 0 },
                    aspect: TextureAspect::All,
                },
                bytemuck::cast_slice(part),
                TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 8),
                    rows_per_image: None,
                },
                Extent3d { height: n, ..size },
            );
            if y % 2048 == 0 {
                self.queue.submit([]);
            }
        }
        let mut enc = self.device.create_command_encoder(&Default::default());
        let level = |l| {
            texture.create_view(&TextureViewDescriptor {
                base_mip_level: l,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        for l in 1..levels {
            let bg = self.device.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &self.mip.get_bind_group_layout(0),
                entries: &[
                    BindGroupEntry {
                        binding: 0,
                        resource: BindingResource::TextureView(&level(l - 1)),
                    },
                    BindGroupEntry {
                        binding: 1,
                        resource: BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            pass(&mut enc, &level(l), &self.mip, &bg);
        }
        self.queue.submit([enc.finish()]);
        GpuImage {
            view: texture.create_view(&Default::default()),
            texture,
            brush: std::sync::Mutex::new(BrushStore {
                layers: vec![],
                texture: self.brush_texture(0),
                guide: None,
            }),
            base: img.base_curve.clone(),
            width: whole.0,
            height: whole.1,
            skip,
            full_long,
        }
    }
    /// The painted masks. Most photos have none, and then one pixel stands in for them.
    fn brush_texture(&self, layers: u32) -> Texture {
        let edge = if layers == 0 { 1 } else { BRUSH };
        self.device.create_texture(&TextureDescriptor {
            label: Some("brush"),
            size: Extent3d {
                width: edge,
                height: edge,
                depth_or_array_layers: layers.max(1),
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::R8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }
    /// Output size in pixels for a long edge of `long`, or the full size of the crop.
    pub fn output_size(
        &self,
        img: &GpuImage,
        e: &EditState,
        uncropped: bool,
        long: Option<u32>,
    ) -> (u32, u32) {
        let e = e.effective();
        let r = if uncropped {
            Rect::FULL
        } else {
            geometry::fit_crop(&e, img.aspect())
        };
        let k = img.full_long as f32 / img.width.max(img.height) as f32;
        let (w, h) = if e.turns % 2 == 1 {
            (img.height, img.width)
        } else {
            (img.width, img.height)
        };
        let (w, h) = (w as f32 * k * r.w, h as f32 * k * r.h);
        let s = long.map_or(1.0, |l| l as f32 / w.max(h));
        (
            (w * s).round().max(1.0) as u32,
            (h * s).round().max(1.0) as u32,
        )
    }

    pub fn render(
        &self,
        img: &GpuImage,
        edit: &EditState,
        view: &View,
        target: &TextureView,
        size: (u32, u32),
        format: TextureFormat,
    ) {
        let e = edit.effective();
        let data = self.pack(img, &e, view, size);
        let buf = self.device.create_buffer(&BufferDescriptor {
            label: Some("edit"),
            size: (data.len() * 4) as u64,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue
            .write_buffer(&buf, 0, bytemuck::cast_slice(&data));
        let brush = self.brushes(img, &e);
        let bg = self.device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: buf.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(&img.view),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::Sampler(&self.sampler),
                },
                BindGroupEntry {
                    binding: 3,
                    resource: BindingResource::TextureView(&brush),
                },
            ],
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        pass(
            &mut enc,
            target,
            if format == TextureFormat::Rgba16Float {
                &self.precise
            } else {
                &self.display
            },
            &bg,
        );
        self.queue.submit([enc.finish()]);
    }
    /// Renders and reads the result back. 8-bit RGBA, or 16-bit float RGBA if `precise`.
    pub fn render_to_bytes(
        &self,
        img: &GpuImage,
        edit: &EditState,
        view: &View,
        size: (u32, u32),
        precise: bool,
    ) -> Result<Vec<u8>> {
        let (format, bpp) = if precise {
            (TextureFormat::Rgba16Float, 8)
        } else {
            (TextureFormat::Rgba8Unorm, 4)
        };
        let mut out = Vec::with_capacity((size.0 * size.1 * bpp) as usize);
        // Horizontal strips keep GPU and transfer memory low for large exports.
        let strip = 1024;
        let mut y = 0;
        while y < size.1 {
            let h = strip.min(size.1 - y);
            let a = view.area;
            let area = Rect {
                x: a.x,
                w: a.w,
                y: a.y + a.h * y as f32 / size.1 as f32,
                h: a.h * h as f32 / size.1 as f32,
            };
            let t = self.target((size.0, h), format, TextureUsages::COPY_SRC);
            let v = View { area, ..*view };
            self.render(
                img,
                edit,
                &v,
                &t.create_view(&Default::default()),
                (size.0, h),
                format,
            );
            let row = (size.0 * bpp).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
            let buf = self.device.create_buffer(&BufferDescriptor {
                label: None,
                size: (row * h) as u64,
                usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut enc = self.device.create_command_encoder(&Default::default());
            enc.copy_texture_to_buffer(
                t.as_image_copy(),
                TexelCopyBufferInfo {
                    buffer: &buf,
                    layout: TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(row),
                        rows_per_image: None,
                    },
                },
                t.size(),
            );
            self.queue.submit([enc.finish()]);
            let (tx, rx) = std::sync::mpsc::channel();
            buf.map_async(MapMode::Read, .., move |r| {
                let _ = tx.send(r);
            });
            self.device.poll(PollType::wait_indefinitely())?;
            rx.recv().context("The GPU gave no result")??;
            {
                let m = buf.get_mapped_range(..)?;
                for r in m.chunks_exact(row as usize) {
                    out.extend_from_slice(&r[..(size.0 * bpp) as usize]);
                }
            }
            t.destroy();
            buf.destroy();
            y += h;
        }
        Ok(out)
    }

    pub fn target(&self, size: (u32, u32), format: TextureFormat, extra: TextureUsages) -> Texture {
        self.device.create_texture(&TextureDescriptor {
            label: Some("result"),
            size: Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT | extra,
            view_formats: &[],
        })
    }

    fn pack(&self, img: &GpuImage, e: &EditState, v: &View, size: (u32, u32)) -> Vec<f32> {
        let n = SPECS.len();
        let mut d: Vec<f32> = e.uniforms().collect();
        d.resize(n + LEN, 0.0);
        let src = img.aspect();
        let r = if v.uncropped {
            Rect::FULL
        } else {
            geometry::fit_crop(e, src)
        };
        let frame = geometry::frame_aspect(e, src);
        let look = e.profile.look();
        let k = e.get(Param::ProfileAmount) / 100.0;
        let drawn = if e.turns % 2 == 1 {
            img.height
        } else {
            img.width
        } as f32
            * r.w
            * v.area.w
            / e.get(Param::Scale)
            * 100.0;
        let lens = e.lens_map(src);
        let head = [
            r.x,
            r.y,
            r.w,
            r.h,
            v.area.x,
            v.area.y,
            v.area.w,
            v.area.h,
            frame,
            src,
            frame * r.w / r.h,
            img.full_long as f32,
            ((drawn / size.0 as f32).log2() - img.skip as f32).max(0.0),
            f32::from(e.flip_x),
            f32::from(e.flip_y),
            e.turns as f32,
            f32::from(e.fill_frame),
            f32::from(e.monochrome),
            look.0 * k,
            look.1 * k
                + if img.base.is_some() {
                    RAW_SATURATION
                } else {
                    0.0
                },
            e.vignette_style as u8 as f32,
            v.clip as f32,
            v.mask.map_or(0.0, |m| m as f32 + 1.0),
            e.spots.len().min(MAX_SPOTS) as f32,
            e.masks.len().min(MAX_MASKS) as f32,
            e.points.len().min(MAX_POINTS) as f32,
            f32::from(img.base.is_some()),
            v.overlay as f32,
            f32::from(e.lens_profile && e.lens.is_some()),
            f32::from(lens.red != LensMap::NONE.red || lens.blue != LensMap::NONE.blue),
            img.skip as f32,
        ];
        d[n..n + head.len()].copy_from_slice(&head);
        let at = |name: &str| n + LAYOUT.iter().find(|l| l.0 == name).unwrap().1;
        let parts = [&lens.distortion[..], &lens.red, &lens.blue, &lens.vignette].concat();
        d[at("LENS")..][..LENS].copy_from_slice(&parts);
        if let Some(b) = &img.base {
            d[at("BASE")..][..256].copy_from_slice(b);
        }
        for (i, c) in curve::lut(e).iter().enumerate() {
            for k in 0..3 {
                d[at("CURVE") + k * 256 + i] = c[k];
            }
        }
        // Dabs of one stroke stand together, each stroke with the points around it.
        let (mut own, mut used, mut last) = ((0, 0), 0, None);
        for (i, s) in e.spots.iter().take(MAX_SPOTS).enumerate() {
            if s.kind == SpotKind::Heal && (last != Some(s.stroke) || s.stroke == 0) {
                let same = |p: &&Spot| p.stroke == s.stroke && p.kind == s.kind;
                let all: Vec<&Spot> = if s.stroke == 0 {
                    vec![s]
                } else {
                    e.spots.iter().take(MAX_SPOTS).filter(same).collect()
                };
                let edge = edge_points(&all, src);
                let n = edge.len().min(EDGES - used);
                for (k, p) in edge[..n].iter().enumerate() {
                    d[at("EDGE") + (used + k) * 2..][..2].copy_from_slice(p);
                }
                own = (used, n);
                used += n;
            }
            last = Some(s.stroke);
            d[at("SPOT") + i * SPOT..][..SPOT].copy_from_slice(&[
                s.at[0],
                s.at[1],
                s.from[0],
                s.from[1],
                s.size / 200.0,
                s.feather / 100.0,
                s.opacity / 100.0,
                match s.kind {
                    SpotKind::Heal => 0.0,
                    SpotKind::Clone => 1.0,
                    SpotKind::RedEye => 2.0,
                },
                // Spots without a stroke stand alone.
                if s.stroke == 0 {
                    1e6 + i as f32
                } else {
                    s.stroke as f32
                },
                own.0 as f32,
                if s.kind == SpotKind::Heal {
                    own.1 as f32
                } else {
                    0.0
                },
            ]);
        }
        let (mut part, mut brush) = (0, 0);
        for (i, m) in e.masks.iter().take(MAX_MASKS).enumerate() {
            let first = part;
            for p in m.parts.iter().take(MAX_PARTS - part) {
                let two = |a: &[f32; 2], b: &[f32; 2]| ([a[0], a[1], b[0], b[1]], [0.0; 4]);
                let turned = |(g, _): ([f32; 4], [f32; 4]), a: f32| (g, [a, 0.0, 0.0, 0.0]);
                let range = |a: &f32, b: &f32| ([a / 100.0, b / 100.0, 0.0, 0.0], [0.0; 4]);
                let (kind, (g, c)) = match &p.shape {
                    MaskShape::Linear { a, b } => (0.0, two(a, b)),
                    MaskShape::Radial { centre, radius } => {
                        (1.0, turned(two(centre, radius), p.angle))
                    }
                    MaskShape::Luminance { from, to } => (2.0, range(from, to)),
                    MaskShape::Colour { rgb, range } => {
                        (3.0, ([0.0; 4], [rgb[0], rgb[1], rgb[2], range / 100.0]))
                    }
                    MaskShape::Brush { .. } => {
                        brush += 1;
                        if brush > MAX_BRUSHES {
                            continue;
                        }
                        (
                            4.0,
                            ([0.0; 4], [brush as f32 - 1.0, p.edges / 100.0, 0.0, 0.0]),
                        )
                    }
                    MaskShape::Mirrored { a, b } => (5.0, two(a, b)),
                    MaskShape::Rectangle { centre, radius } => {
                        (6.0, turned(two(centre, radius), p.angle))
                    }
                    MaskShape::Saturation { from, to } => (7.0, range(from, to)),
                    MaskShape::Detail { from, to } => (8.0, range(from, to)),
                    MaskShape::Whole => (9.0, ([0.0; 4], [0.0; 4])),
                };
                let q = &mut d[at("PART") + part * PART..][..PART];
                q[..4].copy_from_slice(&g);
                q[4..8].copy_from_slice(&[
                    kind,
                    p.feather / 100.0,
                    f32::from(p.invert),
                    match p.combine {
                        Combine::Add => 0.0,
                        Combine::Subtract => 1.0,
                        Combine::Intersect => 2.0,
                    },
                ]);
                q[8..].copy_from_slice(&c);
                part += 1;
            }
            let q = &mut d[at("MASK") + i * MASK..][..MASK];
            q[..4].copy_from_slice(&[
                first as f32,
                (part - first) as f32,
                f32::from(m.invert),
                if m.hidden { 0.0 } else { m.amount / 100.0 },
            ]);
            for (k, a) in LOCAL.iter().enumerate() {
                q[4 + k] = m.adjust[k] / a.spec().scale;
            }
            q[20..23].copy_from_slice(&[m.hue, m.wash[0], m.wash[1] / 100.0]);
            for (k, t) in m.tones.iter().enumerate() {
                q[24 + k * 3..][..3].copy_from_slice(&[t[0], t[1] / 100.0, t[2] / 100.0]);
            }
        }
        for (i, p) in e.points.iter().take(MAX_POINTS).enumerate() {
            d[at("POINT") + i * POINT..][..POINT].copy_from_slice(&[
                p.hue,
                p.sat,
                p.lum,
                p.range / 100.0,
                p.d_hue / 100.0,
                p.d_sat / 100.0,
                p.d_lum / 100.0,
            ]);
        }
        d
    }
    /// Draws brush masks into a small texture. Only a mask that changed is drawn again.
    fn brushes(&self, img: &GpuImage, e: &EditState) -> TextureView {
        let parts = e.masks.iter().take(MAX_MASKS).flat_map(|m| &m.parts);
        let list: Vec<_> = parts
            .filter_map(|p| match &p.shape {
                MaskShape::Brush { dabs } => Some((dabs, p.feather, p.edges)),
                _ => None,
            })
            .take(MAX_BRUSHES)
            .collect();
        let guide = list.iter().any(|b| b.2 > 0.0 && !b.0.is_empty());
        // Made before the lock, because drawing the photo also comes through here.
        let made = (guide && img.brush.lock().unwrap().guide.is_none()).then(|| {
            let view = View {
                uncropped: true,
                ..Default::default()
            };
            let b = self.render_to_bytes(img, &EditState::default(), &view, (BRUSH, BRUSH), false);
            b.map(|b| b.as_chunks::<4>().0.to_vec()).unwrap_or_default()
        });
        let mut g = img.brush.lock().unwrap();
        if let Some(m) = made.filter(|m| !m.is_empty()) {
            g.guide = Some(m);
        }
        let room = if g.texture.width() == BRUSH {
            g.texture.depth_or_array_layers()
        } else {
            0
        };
        if list.len() as u32 > room {
            g.texture = self.brush_texture(list.len() as u32);
            g.layers.clear();
        }
        let BrushStore {
            layers,
            texture,
            guide,
        } = &mut *g;
        layers.resize_with(list.len().max(layers.len()), Painted::default);
        for (i, (dabs, feather, edges)) in list.into_iter().enumerate() {
            let l = &mut layers[i];
            let more = !l.px.is_empty()
                && l.feather == feather
                && l.edges == edges
                && dabs.starts_with(&l.dabs);
            if more && dabs.len() == l.dabs.len() {
                continue;
            }
            let from = if more { l.dabs.len() } else { 0 };
            if !more {
                l.px = vec![0; (BRUSH * BRUSH) as usize];
            }
            let guide = guide.as_deref().filter(|_| edges > 0.0);
            let changed = paint(
                &mut l.px,
                &dabs[from..],
                feather / 100.0,
                img.aspect(),
                guide,
                edges / 100.0,
            );
            let rows = if more { changed } else { 0..BRUSH };
            (l.dabs, l.feather, l.edges) = (dabs.clone(), feather, edges);
            if rows.is_empty() {
                continue;
            }
            self.queue.write_texture(
                TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: Origin3d {
                        x: 0,
                        y: rows.start,
                        z: i as u32,
                    },
                    aspect: TextureAspect::All,
                },
                &l.px[(rows.start * BRUSH) as usize..(rows.end * BRUSH) as usize],
                TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(BRUSH),
                    rows_per_image: None,
                },
                Extent3d {
                    width: BRUSH,
                    height: rows.end - rows.start,
                    depth_or_array_layers: 1,
                },
            );
        }
        g.texture.create_view(&TextureViewDescriptor {
            dimension: Some(TextureViewDimension::D2Array),
            ..Default::default()
        })
    }
}
/// Adds dabs to a mask and returns the rows that changed.
/// With a guide, paint only sticks to colours like those near the centre of each dab.
fn paint(
    px: &mut [u8],
    dabs: &[[f32; 3]],
    feather: f32,
    aspect: f32,
    guide: Option<&[[u8; 4]]>,
    edges: f32,
) -> std::ops::Range<u32> {
    let n = BRUSH as usize;
    let nf = n as f32;
    let soft = feather.clamp(0.05, 1.0);
    let mut rows = u32::MAX..0;
    // Brightness counts less than colour, because feathers and fur have light and dark strands.
    let look = |c: [u8; 4]| {
        let [r, g, b] = [c[0], c[1], c[2]].map(|v| v as f32 / 255.0);
        let y = 0.3 * r + 0.59 * g + 0.11 * b;
        [y * 0.55, (r - y) * 1.5, (b - y) * 1.5]
    };
    let sigma = 0.30 - 0.24 * edges.clamp(0.0, 1.0);
    for [x, y, r] in dabs {
        let (r, erase) = (r.abs(), *r < 0.0);
        let (rx, ry) = (r / aspect * nf, r * nf);
        let (cx, cy) = (x * nf, y * nf);
        let lim = |v: f32| v.clamp(0.0, nf) as usize;
        let (y0, y1, x0, x1) = (
            lim(cy - ry),
            lim(cy + ry + 1.0),
            lim(cx - rx),
            lim(cx + rx + 1.0),
        );
        if y0 >= y1 || x0 >= x1 {
            continue;
        }
        rows = rows.start.min(y0 as u32)..rows.end.max(y1 as u32);
        let near: Option<Vec<[f32; 3]>> = guide.map(|g| {
            let at = |dx: f32, dy: f32| {
                let q = [cx + dx * rx * 0.16, cy + dy * ry * 0.16]
                    .map(|v| v.clamp(0.0, nf - 1.0) as usize);
                look(g[q[1] * n + q[0]])
            };
            let ring = (0..8).map(|i| (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos());
            std::iter::once(at(0.0, 0.0))
                .chain(ring.map(|(s, c)| at(c, s)))
                .collect()
        });
        px[y0 * n..y1 * n]
            .par_chunks_exact_mut(n)
            .enumerate()
            .for_each(|(j, row)| {
                let j = y0 + j;
                for (i, p) in row[x0..x1].iter_mut().enumerate() {
                    let i = x0 + i;
                    let d = ((i as f32 + 0.5 - cx) / rx).hypot((j as f32 + 0.5 - cy) / ry);
                    if d >= 1.0 {
                        continue;
                    }
                    let t = ((1.0 - d) / soft).min(1.0);
                    let mut w = t * t * (3.0 - 2.0 * t) * 0.6;
                    if let (Some(g), Some(near)) = (guide, &near) {
                        let c = look(g[j * n + i]);
                        let gap = |q: &[f32; 3]| (0..3).map(|k| (q[k] - c[k]).powi(2)).sum::<f32>();
                        let m = near.iter().map(gap).fold(f32::MAX, f32::min).sqrt() / sigma;
                        // Full paint up to a third of the limit, none beyond it.
                        let k = ((1.0 - m) / 0.65).clamp(0.0, 1.0);
                        w *= k * k * (3.0 - 2.0 * k);
                    }
                    let v = *p as f32;
                    let to = if erase { 0.0 } else { 255.0 };
                    // Always at least one step, so that repeated paint reaches full strength.
                    let step = (to - v) * w;
                    *p = if step.abs() < 0.5 {
                        if w > 0.02 {
                            (v + step.signum()) as u8
                        } else {
                            *p
                        }
                    } else {
                        (v + step).round() as u8
                    };
                }
            });
    }
    if rows.is_empty() { 0..0 } else { rows }
}
fn pass(enc: &mut CommandEncoder, target: &TextureView, pipe: &RenderPipeline, bg: &BindGroup) {
    let mut p = enc.begin_render_pass(&RenderPassDescriptor {
        color_attachments: &[Some(RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load: LoadOp::Clear(Color::TRANSPARENT),
                store: StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    p.set_pipeline(pipe);
    p.set_bind_group(0, bg, &[]);
    p.draw(0..3, 0..1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use photo_core::params::{Mask, MaskPart};
    /// Heal and clone must cover a dark dot, and red eye must take the red out, near and far.
    #[test]
    fn spots_change_the_photo() {
        let r = Renderer::headless().unwrap();
        let shot = |kind: SpotKind, dot: [f32; 3], n: u32| {
            let at = |i: usize| {
                ((i % 600) as f32 / 400.0 - 0.75).hypot((i / 600) as f32 / 400.0 - 0.5) < 0.03
            };
            let pixels = (0..240_000).map(|i| if at(i) { dot } else { [0.3, 0.25, 0.2] });
            let pixels = pixels
                .map(|c| [c[0], c[1], c[2], 1.0].map(half::f16::from_f32))
                .collect();
            let g = r.upload(
                &LinearImage {
                    width: 600,
                    height: 400,
                    pixels,
                    base_curve: None,
                },
                600,
            );
            let mut e = EditState::default();
            let spot = Spot {
                kind,
                at: [0.5; 2],
                from: [0.7, 0.5],
                size: 10.0,
                feather: 30.0,
                opacity: 100.0,
                stroke: 0,
            };
            let px = |e: &EditState| {
                let b = r
                    .render_to_bytes(&g, e, &View::default(), (n * 3, n * 2), false)
                    .unwrap();
                let i = ((n * n * 3 + n * 3 / 2) * 4) as usize;
                [b[i] as i32, b[i + 1] as i32, b[i + 2] as i32]
            };
            let before = px(&e);
            e.spots.push(spot);
            (before, px(&e))
        };
        for n in [60, 200] {
            for kind in [SpotKind::Heal, SpotKind::Clone] {
                let (old, new) = shot(kind, [0.0; 3], n);
                assert!(
                    old[0] < 30 && (new[0] - 148).abs() < 8,
                    "{kind:?} at {n}: {old:?} {new:?}"
                );
            }
            let (old, new) = shot(SpotKind::RedEye, [0.6, 0.02, 0.02], n);
            assert!(
                old[0] > 150 && new[0] < 80,
                "red eye at {n}: {old:?} {new:?}"
            );
        }
    }
    /// A brush that follows edges must fill the red side and stay off the green side.
    #[test]
    fn brush_follows_edges() {
        let r = Renderer::headless().unwrap();
        let half = |i: usize| {
            if i % 300 < 150 {
                [0.5, 0.05, 0.05, 1.0]
            } else {
                [0.05, 0.4, 0.05, 1.0]
            }
        };
        let pixels = (0..60000)
            .map(|i| half(i).map(half::f16::from_f32))
            .collect();
        let g = r.upload(
            &LinearImage {
                width: 300,
                height: 200,
                pixels,
                base_curve: None,
            },
            300,
        );
        let mark = |edges: f32| {
            let mut m = Mask::new(MaskShape::Brush {
                dabs: vec![[0.46, 0.5, 0.2]; 10],
            });
            (m.parts[0].edges, m.parts[0].feather) = (edges, 10.0);
            let mut e = EditState::default();
            e.masks.push(m);
            let v = View {
                mask: Some(0),
                overlay: 3,
                ..Default::default()
            };
            let b = r.render_to_bytes(&g, &e, &v, (300, 200), false).unwrap();
            [144, 156].map(|x| b[(100 * 300 + x) * 4])
        };
        assert!(mark(0.0).iter().all(|v| *v > 240));
        let [red, green] = mark(70.0);
        assert!(red > 240 && green < 12, "{red} {green}");
    }
    /// Parts must join in order. The photo is flat grey, and each mask makes it black.
    #[test]
    fn mask_parts_add_subtract_and_intersect() {
        let r = Renderer::headless().unwrap();
        let grey = [0.2, 0.2, 0.2, 1.0].map(half::f16::from_f32);
        let img = LinearImage {
            width: 120,
            height: 80,
            pixels: vec![grey; 9600],
            base_curve: None,
        };
        let g = r.upload(&img, 120);
        let rect = |x: f32, w: f32| MaskShape::Rectangle {
            centre: [x, 0.5],
            radius: [w, 0.4],
        };
        // Brightness at 20 %, 50 % and 80 % of the width.
        let look = |parts: Vec<(MaskShape, Combine)>, invert: bool| {
            let mut m = Mask::new(MaskShape::Whole);
            m.parts = parts
                .into_iter()
                .map(|(s, c)| MaskPart {
                    feather: 0.0,
                    edges: 0.0,
                    ..MaskPart::new(s, c)
                })
                .collect();
            m.adjust[0] = -4.0;
            m.invert = invert;
            let mut e = EditState::default();
            e.masks.push(m);
            let b = r
                .render_to_bytes(&g, &e, &View::default(), (120, 80), false)
                .unwrap();
            [24, 60, 96].map(|x| b[(40 * 120 + x) * 4] < 60)
        };
        use Combine::*;
        assert_eq!(
            look(vec![(rect(0.2, 0.1), Add)], false),
            [true, false, false]
        );
        assert_eq!(look(vec![(rect(0.2, 0.1), Add)], true), [false, true, true]);
        assert_eq!(
            look(vec![(rect(0.2, 0.1), Add), (rect(0.8, 0.1), Add)], false),
            [true, false, true]
        );
        assert_eq!(
            look(
                vec![(MaskShape::Whole, Add), (rect(0.5, 0.1), Subtract)],
                false
            ),
            [true, false, true]
        );
        assert_eq!(
            look(
                vec![(rect(0.35, 0.3), Add), (rect(0.65, 0.3), Intersect)],
                false
            ),
            [false, true, false]
        );
        let brush = MaskShape::Brush {
            dabs: vec![[0.8, 0.5, 0.2]; 12],
        };
        assert_eq!(
            look(vec![(rect(0.2, 0.1), Add), (brush, Add)], false),
            [true, false, true]
        );
        let band = MaskShape::Mirrored {
            a: [0.5, 0.5],
            b: [0.65, 0.5],
        };
        assert_eq!(look(vec![(band, Add)], false), [false, true, false]);
    }
}
