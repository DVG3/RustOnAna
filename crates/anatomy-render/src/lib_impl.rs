//! Custom wgpu renderer for anatomy packs.
//!
//! Renders a loaded pack into an offscreen texture (displayed by egui as an
//! image). Performance-first: single-sample geometry pass with a readable
//! illustrative shader, followed by one fullscreen pass combining FXAA with
//! thin depth/normal contours that separate adjacent structures. The whole
//! GPU submission is skipped when nothing changed (render-on-demand). Picking
//! is done on the CPU in `anatomy-app`, not with a GPU id-buffer.

use anatomy_core::{Anatomy, SceneState};
use anatomy_data::LoadedPack;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};
use std::num::NonZeroU64;

const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const NORMAL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SHADER: &str = include_str!("shaders.wgsl");
const POST_SHADER: &str = include_str!("post.wgsl");

/// Tunable illustrative rendering parameters (normalized multipliers; 1.0 = default).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderSettings {
    /// Silhouette and crease contour strength (0.0 ..= 1.5).
    pub contours: f32,
    /// Screen-space cavity / micro-AO darkening strength (0.0 ..= 1.5).
    pub cavity: f32,
    /// Lighting contrast multiplier (0.5 ..= 1.5).
    pub contrast: f32,
    /// Use the muted pastel anatomical palette instead of raw pack colors.
    pub pastel: bool,
    /// Structure id to draw the pulsing x-ray glow on (`None` = off). This is
    /// independent of the plain selection tint, so exam feedback can glow the
    /// correct answer while the student's own pick stays selected.
    pub highlight: Option<u32>,
    /// Highlight pulse brightness (0..=1); ignored when `highlight` is `None`.
    pub pulse: f32,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            contours: 1.0,
            cavity: 1.0,
            contrast: 1.0,
            pastel: true,
            highlight: None,
            pulse: 0.0,
        }
    }
}

/// Single-channel silhouette mask used by highlight mode (sample count 1).
const HIGHLIGHT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    light_dir: [f32; 4],
    fill_dir: [f32; 4],
    params: [f32; 4],
    render_params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DrawUniform {
    base_color: [f32; 4],
    params: [f32; 4],
    sidinfo: [u32; 4],
}

#[derive(Debug, Clone, Copy)]
struct PrimDraw {
    index_start: u32,
    index_count: u32,
    /// Dynamic uniform offset (aligned) of the DrawUniform for this primitive.
    offset: u32,
}

/// Per-structure primitive ranges: `(start, end)` in `Renderer::prims`.
struct StructRange {
    start: u32,
    end: u32,
}

struct Target {
    width: u32,
    height: u32,
    sample_count: u32,
    _scene_color_tex: wgpu::Texture,
    scene_color_view: wgpu::TextureView,
    _normal_tex: wgpu::Texture,
    normal_view: wgpu::TextureView,
    _depth_tex: wgpu::Texture,
    depth_view: wgpu::TextureView,
    _final_tex: wgpu::Texture,
    final_view: wgpu::TextureView,
    /// Multisampled geometry-pass attachments (present when `sample_count > 1`).
    _msaa_color_tex: Option<wgpu::Texture>,
    msaa_color_view: Option<wgpu::TextureView>,
    _msaa_normal_tex: Option<wgpu::Texture>,
    msaa_normal_view: Option<wgpu::TextureView>,
    /// Highlight-mode silhouette mask of the selected structure.
    _highlight_tex: wgpu::Texture,
    highlight_view: wgpu::TextureView,
    /// Bind group for the post pass: scene color, normals, depth, sampler, highlight mask.
    post_bg: wgpu::BindGroup,
}

/// Everything that requires the geometry + mask passes to re-run. Pulses of
/// highlight mode are deliberately excluded: a pulse-only change re-runs only
/// the cheap fullscreen post pass against the cached scene attachments.
#[derive(PartialEq, Eq, Clone)]
struct SceneKey {
    vp: [u32; 16],
    eye: [u32; 3],
    key_dir: [u32; 3],
    fill_dir: [u32; 3],
    near: u32,
    far: u32,
    render_params: [u32; 3],
    pastel: bool,
    revision: u64,
    selected: Option<u32>,
    hovered: Option<u32>,
    /// Structure id drawn into the highlight mask (`None` when highlight is off).
    highlight: Option<u32>,
    width: u32,
    height: u32,
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,

    globals_buf: wgpu::Buffer,
    globals_bg: wgpu::BindGroup,

    /// Per-primitive draw uniforms (kept alive for draw_bg).
    draw_buf: wgpu::Buffer,
    draw_bg: wgpu::BindGroup,
    slots_classic: Vec<DrawUniform>,
    slots_pastel: Vec<DrawUniform>,
    slot_size: usize,
    current_pastel: Option<bool>,

    states_buf: wgpu::Buffer,
    states_bg: wgpu::BindGroup,
    last_scene_revision: u64,
    last_selected: Option<u32>,
    last_hovered: Option<u32>,
    state_count: usize,

    vertex_buf: wgpu::Buffer,
    index_buf: wgpu::Buffer,

    prims: Vec<PrimDraw>,
    struct_ranges: Vec<StructRange>,
    /// Per-structure AABB in world space for CPU frustum culling.
    struct_bounds: Vec<([f32; 3], [f32; 3])>,

    opaque_pipeline: wgpu::RenderPipeline,
    fade_pipeline: wgpu::RenderPipeline,
    opaque_pipeline_msaa: wgpu::RenderPipeline,
    fade_pipeline_msaa: wgpu::RenderPipeline,
    /// Depth-independent silhouette pass for highlight mode (R8Unorm target).
    mask_pipeline: wgpu::RenderPipeline,
    post_layout: wgpu::BindGroupLayout,
    post_pipeline: wgpu::RenderPipeline,
    post_layout_msaa: wgpu::BindGroupLayout,
    post_pipeline_msaa: wgpu::RenderPipeline,
    post_sampler: wgpu::Sampler,

    target: Option<Target>,
    last_scene_key: Option<SceneKey>,
    last_pulse_bits: u32,
}

fn align_up(v: usize, align: usize) -> usize {
    (v + align - 1) / align * align
}

fn write_draw_slots(
    queue: &wgpu::Queue,
    buf: &wgpu::Buffer,
    slots: &[DrawUniform],
    slot_size: usize,
) {
    if slots.is_empty() {
        return;
    }
    let unit = std::mem::size_of::<DrawUniform>();
    let mut bytes = vec![0u8; slots.len() * slot_size];
    for (i, slot) in slots.iter().enumerate() {
        let off = i * slot_size;
        bytes[off..off + unit].copy_from_slice(bytemuck::bytes_of(slot));
    }
    queue.write_buffer(buf, 0, &bytes);
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// sRGB hex (`0xRRGGBB`) to linear RGB, matching how material colors are stored.
fn hex_linear(hex: u32) -> [f32; 3] {
    [
        srgb_to_linear(((hex >> 16) & 0xff) as f32 / 255.0),
        srgb_to_linear(((hex >> 8) & 0xff) as f32 / 255.0),
        srgb_to_linear((hex & 0xff) as f32 / 255.0),
    ]
}

fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    if max - min < 1e-6 {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if max == r {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    (h, s, l)
}

fn hue_to_rgb(p: f32, q: f32, mut t: f32) -> f32 {
    if t < 0.0 {
        t += 1.0;
    }
    if t > 1.0 {
        t -= 1.0;
    }
    if t < 1.0 / 6.0 {
        p + (q - p) * 6.0 * t
    } else if t < 0.5 {
        q
    } else if t < 2.0 / 3.0 {
        p + (q - p) * (2.0 / 3.0 - t) * 6.0
    } else {
        p
    }
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [f32; 3] {
    if s <= 1e-6 {
        return [l, l, l];
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    [
        hue_to_rgb(p, q, h + 1.0 / 3.0),
        hue_to_rgb(p, q, h),
        hue_to_rgb(p, q, h - 1.0 / 3.0),
    ]
}

/// Hue-preserving pastelization of a raw pack material color (linear RGB).
/// Keeps the material's hue and relative darkness (black stays dark, red stays
/// red) while lowering saturation and compressing lightness into a soft range.
fn pastelize(raw_linear: [f32; 3]) -> [f32; 3] {
    let srgb = raw_linear.map(linear_to_srgb);
    let (h, s, l) = rgb_to_hsl(srgb[0], srgb[1], srgb[2]);
    let l2 = (0.30 + 0.48 * l).clamp(0.30, 0.78);
    let s2 = (s * 0.60).min(0.46);
    let out = hsl_to_rgb(h, s2, l2);
    [
        srgb_to_linear(out[0]),
        srgb_to_linear(out[1]),
        srgb_to_linear(out[2]),
    ]
}

// Explicit accents only for materials whose raw color is neutral/ambiguous or
// needs a recognisable pastel identity (everything else is hue-preserved).
const P_DIGESTIVE: u32 = 0xbd9672;
const P_URINARY: u32 = 0xa66e57;
const P_REPRODUCTIVE: u32 = 0xb5a092;
const P_CORNEA: u32 = 0x6fa6b5;
const P_MUCOSA: u32 = 0xc98f96;
const P_HELPER: u32 = 0x93a6bd;
const P_DEFAULT_BONE: u32 = 0xc9ab88;
const P_HAIR: u32 = 0x6f625b;

fn organ_palette_hex(slug: &str) -> u32 {
    let s = slug.to_ascii_lowercase();
    if s.contains("kidney")
        || s.contains("bladder")
        || s.contains("ureter")
        || s.contains("urethra")
        || s.contains("renal")
    {
        P_URINARY
    } else {
        // liver, spleen and other abdominal viscera
        P_DIGESTIVE
    }
}

fn ductus_palette_hex(slug: &str) -> u32 {
    let s = slug.to_ascii_lowercase();
    if s.contains("deferens") || s.contains("ejaculatory") || s.contains("prostate") {
        P_REPRODUCTIVE
    } else if s.contains("ureter") || s.contains("urethra") || s.contains("renal") {
        P_URINARY
    } else {
        P_REPRODUCTIVE
    }
}

fn default_palette_hex(slug: &str) -> u32 {
    let s = slug.to_ascii_lowercase();
    if s.contains("cells") || s.contains("ethmoid") {
        P_DEFAULT_BONE
    } else {
        P_HELPER
    }
}

/// Explicit accents for special/neutral materials; `None` means the material
/// uses hue-preserving pastelization of its raw pack color.
fn pastel_override_hex(name: &str, structure_slug: &str) -> Option<u32> {
    let hex = match name {
        "Cornea" => P_CORNEA,
        "Mucosa" => P_MUCOSA,
        "Organ" | "Organ-1" | "Organ-2" | "Organ-3" | "Organ-4" | "Organ-5" | "Organ-6"
        | "Organ-7" | "Organ-8" => organ_palette_hex(structure_slug),
        "Ductus" => ductus_palette_hex(structure_slug),
        "Directions" | "Lines" | "Planes" | "Movement" => P_HELPER,
        "Default" => default_palette_hex(structure_slug),
        "Black" => P_HAIR,
        _ => return None,
    };
    Some(hex)
}

/// Pastel color for a material: explicit accent when needed, otherwise a
/// hue/lightness-preserving pastelization of the raw pack color.
fn pastel_for_material(name: &str, structure_slug: &str, raw_linear: [f32; 3]) -> [f32; 3] {
    match pastel_override_hex(name, structure_slug) {
        Some(hex) => hex_linear(hex),
        None => pastelize(raw_linear),
    }
}

/// Extract the six clip-space frustum planes from a view-projection matrix.
/// Uses the DirectX clip convention (z in 0..=1) matching `OrbitCamera`.
fn frustum_planes(m: Mat4) -> [Vec4; 6] {
    let r0 = m.row(0);
    let r1 = m.row(1);
    let r2 = m.row(2);
    let r3 = m.row(3);
    [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2]
}

/// Test whether an axis-aligned box intersects the frustum.
fn aabb_in_frustum(min: [f32; 3], max: [f32; 3], planes: &[Vec4; 6]) -> bool {
    for p in planes {
        // Pick the box corner furthest in the direction of the plane normal.
        let vx = if p.x >= 0.0 { max[0] } else { min[0] };
        let vy = if p.y >= 0.0 { max[1] } else { min[1] };
        let vz = if p.z >= 0.0 { max[2] } else { min[2] };
        if p.x * vx + p.y * vy + p.z * vz + p.w < 0.0 {
            return false;
        }
    }
    true
}

impl Renderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, pack: &LoadedPack) -> Self {
        let anatomy: &Anatomy = &pack.anatomy;

        // ---- static geometry buffers ------------------------------------
        let vertex_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("anatomy.vertices"),
            size: (pack.vertices.len() * std::mem::size_of::<anatomy_data::Vertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&vertex_buf, 0, bytemuck::cast_slice(&pack.vertices));

        let index_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("anatomy.indices"),
            size: (pack.indices.len() * 4) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&index_buf, 0, bytemuck::cast_slice(&pack.indices));

        // ---- draw uniforms (one aligned slot per primitive) -------------
        let align = device
            .limits()
            .min_uniform_buffer_offset_alignment
            .max(1) as usize;
        let slot_size = align_up(std::mem::size_of::<DrawUniform>(), align);
        let mut slots_classic: Vec<DrawUniform> = Vec::new();
        let mut slots_pastel: Vec<DrawUniform> = Vec::new();
        let struct_bounds: Vec<([f32; 3], [f32; 3])> = anatomy
            .structures
            .iter()
            .map(|s| (s.bbox.min, s.bbox.max))
            .collect();
        let mut prims: Vec<PrimDraw> = Vec::new();
        let mut struct_ranges: Vec<StructRange> = Vec::with_capacity(anatomy.structures.len());
        for (sid, sm) in pack.meshes.iter().enumerate() {
            let start = prims.len() as u32;
            let structure_slug = anatomy
                .structures
                .get(sid)
                .map(|s| s.slug.as_str())
                .unwrap_or("");
            for p in &sm.primitives {
                let mat = pack
                    .anatomy
                    .materials
                    .get(p.material_slot as usize)
                    .cloned()
                    .unwrap_or_else(|| anatomy_core::MaterialDef {
                        name: "fallback".into(),
                        base_color: [0.6, 0.6, 0.6],
                        roughness: 0.6,
                        metallic: 0.0,
                        alpha_mode: "OPAQUE".into(),
                        double_sided: true,
                    });
                let slot = slots_classic.len() as u32;
                let params = [mat.roughness, mat.metallic, 0.0, 0.0];
                let sidinfo = [sid as u32, 0, 0, 0];
                slots_classic.push(DrawUniform {
                    base_color: [mat.base_color[0], mat.base_color[1], mat.base_color[2], 1.0],
                    params,
                    sidinfo,
                });
                let pc = pastel_for_material(&mat.name, structure_slug, mat.base_color);
                slots_pastel.push(DrawUniform {
                    base_color: [pc[0], pc[1], pc[2], 1.0],
                    params,
                    sidinfo,
                });
                prims.push(PrimDraw {
                    index_start: p.index_start,
                    index_count: p.index_count,
                    offset: (slot as usize * slot_size) as u32,
                });
            }
            struct_ranges.push(StructRange {
                start,
                end: prims.len() as u32,
            });
        }
        let draw_bytes_len = slots_classic.len().max(1) * slot_size;
        let draw_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("anatomy.draw_uniforms"),
            size: draw_bytes_len as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        write_draw_slots(queue, &draw_buf, &slots_classic, slot_size);

        // ---- per-structure state storage --------------------------------
        let state_count = anatomy.structures.len();
        let states_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("anatomy.struct_states"),
            size: (state_count.max(1) * 16) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let init_states: Vec<[f32; 4]> = vec![[1.0, 0.0, 0.0, 0.0]; state_count.max(1)];
        queue.write_buffer(&states_buf, 0, bytemuck::cast_slice(&init_states));

        // ---- bind group layouts ------------------------------------------
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("anatomy.globals_layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(std::mem::size_of::<Globals>() as u64),
                },
                count: None,
            }],
        });
        let draw_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("anatomy.draw_layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: NonZeroU64::new(std::mem::size_of::<DrawUniform>() as u64),
                },
                count: None,
            }],
        });
        let states_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("anatomy.states_layout"),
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

        // ---- globals buffers ---------------------------------------------
        let globals_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("anatomy.globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("anatomy.globals_bg"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &globals_buf,
                    offset: 0,
                    size: None,
                }),
            }],
        });
        let draw_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("anatomy.draw_bg"),
            layout: &draw_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &draw_buf,
                    offset: 0,
                    size: NonZeroU64::new(std::mem::size_of::<DrawUniform>() as u64),
                }),
            }],
        });
        let states_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("anatomy.states_bg"),
            layout: &states_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &states_buf,
                    offset: 0,
                    size: None,
                }),
            }],
        });

        // ---- pipelines ---------------------------------------------------
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("anatomy.shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let main_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("anatomy.main_layout"),
            bind_group_layouts: &[Some(&globals_layout), Some(&draw_layout), Some(&states_layout)],
            immediate_size: 0,
        });

        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: 24,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 0,
                    shader_location: 0,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 12,
                    shader_location: 1,
                },
            ],
        };

        let make_main_pipeline = |label: &str,
                                  blend: Option<wgpu::BlendState>,
                                  depth_write: bool,
                                  write_normal: bool,
                                  samples: u32| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&main_layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some("vs_main"),
                        compilation_options: Default::default(),
                        buffers: &[Some(vertex_layout.clone())],
                    },
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleList,
                        cull_mode: None,
                        ..Default::default()
                    },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: DEPTH_FORMAT,
                        depth_write_enabled: Some(depth_write),
                        depth_compare: Some(wgpu::CompareFunction::Less),
                        stencil: wgpu::StencilState::default(),
                        bias: wgpu::DepthBiasState::default(),
                    }),
                    multisample: wgpu::MultisampleState {
                        count: samples,
                        ..Default::default()
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some("fs_main"),
                        compilation_options: Default::default(),
                        targets: &[
                            Some(wgpu::ColorTargetState {
                                format: COLOR_FORMAT,
                                blend,
                                write_mask: wgpu::ColorWrites::ALL,
                            }),
                            Some(wgpu::ColorTargetState {
                                format: NORMAL_FORMAT,
                                blend: None,
                                write_mask: if write_normal {
                                    wgpu::ColorWrites::ALL
                                } else {
                                    wgpu::ColorWrites::empty()
                                },
                            }),
                        ],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            };
        let opaque_pipeline = make_main_pipeline("anatomy.opaque", None, true, true, 1);
        let fade_pipeline = make_main_pipeline(
            "anatomy.fade",
            Some(wgpu::BlendState::ALPHA_BLENDING),
            false,
            false,
            1,
        );
        let opaque_pipeline_msaa =
            make_main_pipeline("anatomy.opaque_msaa", None, true, true, 4);
        let fade_pipeline_msaa = make_main_pipeline(
            "anatomy.fade_msaa",
            Some(wgpu::BlendState::ALPHA_BLENDING),
            false,
            false,
            4,
        );

        // ---- highlight mask pass: depth-independent silhouette -----------
        let mask_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("anatomy.mask_layout"),
            bind_group_layouts: &[Some(&globals_layout)],
            immediate_size: 0,
        });
        let mask_vertex_layout = wgpu::VertexBufferLayout {
            array_stride: 24,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 0,
                shader_location: 0,
            }],
        };
        let mask_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("anatomy.mask"),
            layout: Some(&mask_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_mask"),
                compilation_options: Default::default(),
                buffers: &[Some(mask_vertex_layout)],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_mask"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HIGHLIGHT_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        // ---- post-process: FXAA + depth/normal contour --------------------
        // Two variants share post.wgsl; the MSAA variant binds the multisampled
        // depth texture (sample 0) while color/normal are resolved beforehand.
        let make_post_layout = |label: &str, multisampled: bool| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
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
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: false },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Depth,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 3,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 4,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: false },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                ],
            })
        };
        let post_layout = make_post_layout("anatomy.post_layout", false);
        let post_layout_msaa = make_post_layout("anatomy.post_layout_msaa", true);
        let post_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("anatomy.post_shader"),
            source: wgpu::ShaderSource::Wgsl(POST_SHADER.into()),
        });
        let post_shader_msaa_src = POST_SHADER.replace(
            "var depth_tex: texture_depth_2d;",
            "var depth_tex: texture_depth_multisampled_2d;",
        );
        let post_shader_msaa = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("anatomy.post_shader_msaa"),
            source: wgpu::ShaderSource::Wgsl(post_shader_msaa_src.into()),
        });
        let make_post_pl_layout =
            |label: &str, layout: &wgpu::BindGroupLayout| {
                device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some(label),
                    bind_group_layouts: &[Some(&globals_layout), Some(layout)],
                    immediate_size: 0,
                })
            };
        let post_pl_layout = make_post_pl_layout("anatomy.post_pipeline_layout", &post_layout);
        let post_pl_layout_msaa =
            make_post_pl_layout("anatomy.post_pipeline_layout_msaa", &post_layout_msaa);
        let make_post_pipeline =
            |label: &str, layout: &wgpu::PipelineLayout, shader: &wgpu::ShaderModule| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(layout),
                    vertex: wgpu::VertexState {
                        module: shader,
                        entry_point: Some("vs_post"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleList,
                        cull_mode: None,
                        ..Default::default()
                    },
                    depth_stencil: None,
                    multisample: wgpu::MultisampleState::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: shader,
                        entry_point: Some("fs_post"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: COLOR_FORMAT,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            };
        let post_pipeline =
            make_post_pipeline("anatomy.post", &post_pl_layout, &post_shader);
        let post_pipeline_msaa =
            make_post_pipeline("anatomy.post_msaa", &post_pl_layout_msaa, &post_shader_msaa);
        let post_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("anatomy.post_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        Self {
            device: device.clone(),
            queue: queue.clone(),
            globals_buf,
            globals_bg,
            draw_buf,
            draw_bg,
            slots_classic,
            slots_pastel,
            slot_size,
            current_pastel: Some(false),
            states_buf,
            states_bg,
            last_scene_revision: u64::MAX,
            last_selected: None,
            last_hovered: None,
            state_count,
            vertex_buf,
            index_buf,
            prims,
            struct_ranges,
            struct_bounds,
            opaque_pipeline,
            fade_pipeline,
            opaque_pipeline_msaa,
            fade_pipeline_msaa,
            mask_pipeline,
            post_layout,
            post_pipeline,
            post_layout_msaa,
            post_pipeline_msaa,
            post_sampler,
            target: None,
            last_scene_key: None,
            last_pulse_bits: 0,
        }
    }

    pub fn target_size(&self) -> Option<(u32, u32)> {
        self.target.as_ref().map(|t| (t.width, t.height))
    }

    pub fn target_view(&self) -> Option<&wgpu::TextureView> {
        self.target.as_ref().map(|t| &t.final_view)
    }

    pub fn primitive_count(&self) -> usize {
        self.prims.len()
    }

    /// Recreate the render target when the output size or MSAA sample count
    /// changed (`msaa`: 4 = 4x MSAA, anything lower = off). Returns true when
    /// the target and its final texture view were rebuilt.
    pub fn resize(&mut self, width: u32, height: u32, msaa: u32) -> bool {
        let width = width.max(1);
        let height = height.max(1);
        let sample_count = if msaa >= 4 { 4 } else { 1 };
        if let Some(t) = &self.target {
            if t.width == width && t.height == height && t.sample_count == sample_count {
                return false;
            }
        }
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let make_tex =
            |label: &str, format: wgpu::TextureFormat, usage: wgpu::TextureUsages, samples: u32| {
                self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size,
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
            };
        let target_usage =
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let scene_color_tex = make_tex("anatomy.scene_color", COLOR_FORMAT, target_usage, 1);
        let normal_tex = make_tex("anatomy.normal", NORMAL_FORMAT, target_usage, 1);
        let final_tex = make_tex("anatomy.final", COLOR_FORMAT, target_usage, 1);
        let highlight_tex = make_tex("anatomy.highlight_mask", HIGHLIGHT_FORMAT, target_usage, 1);

        let (depth_tex, msaa_color_tex, msaa_normal_tex) = if sample_count > 1 {
            (
                // Multisampled depth is read directly by the MSAA post shader
                // (sample 0), so it also needs TEXTURE_BINDING usage.
                make_tex("anatomy.depth_msaa", DEPTH_FORMAT, target_usage, sample_count),
                Some(make_tex(
                    "anatomy.msaa_color",
                    COLOR_FORMAT,
                    wgpu::TextureUsages::RENDER_ATTACHMENT,
                    sample_count,
                )),
                Some(make_tex(
                    "anatomy.msaa_normal",
                    NORMAL_FORMAT,
                    wgpu::TextureUsages::RENDER_ATTACHMENT,
                    sample_count,
                )),
            )
        } else {
            (
                make_tex("anatomy.depth", DEPTH_FORMAT, target_usage, 1),
                None,
                None,
            )
        };

        let scene_color_view = scene_color_tex.create_view(&Default::default());
        let normal_view = normal_tex.create_view(&Default::default());
        let depth_view = depth_tex.create_view(&Default::default());
        let final_view = final_tex.create_view(&Default::default());
        let highlight_view = highlight_tex.create_view(&Default::default());
        let msaa_color_view = msaa_color_tex.as_ref().map(|t| t.create_view(&Default::default()));
        let msaa_normal_view = msaa_normal_tex.as_ref().map(|t| t.create_view(&Default::default()));
        let post_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("anatomy.post_bg"),
            layout: if sample_count > 1 {
                &self.post_layout_msaa
            } else {
                &self.post_layout
            },
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&scene_color_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&normal_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.post_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&highlight_view),
                },
            ],
        });
        self.target = Some(Target {
            width,
            height,
            sample_count,
            _scene_color_tex: scene_color_tex,
            scene_color_view,
            _normal_tex: normal_tex,
            normal_view,
            _depth_tex: depth_tex,
            depth_view,
            _final_tex: final_tex,
            final_view,
            _msaa_color_tex: msaa_color_tex,
            msaa_color_view,
            _msaa_normal_tex: msaa_normal_tex,
            msaa_normal_view,
            _highlight_tex: highlight_tex,
            highlight_view,
            post_bg,
        });
        // The new texture is blank until the next render pass.
        self.last_scene_key = None;
        true
    }

    /// Switch the draw-uniform color set between raw pack colors and the muted
    /// pastel palette, rewriting the uniform buffer only when the mode changes.
    fn apply_palette(&mut self, pastel: bool) {
        if self.current_pastel == Some(pastel) {
            return;
        }
        let slots = if pastel {
            &self.slots_pastel
        } else {
            &self.slots_classic
        };
        write_draw_slots(&self.queue, &self.draw_buf, slots, self.slot_size);
        self.current_pastel = Some(pastel);
        self.last_scene_key = None;
    }

    /// Push opacity/selection/hover flags to the GPU when the scene changed.
    pub fn sync_scene(&mut self, scene: &SceneState) {
        if scene.revision == self.last_scene_revision
            && scene.selected == self.last_selected
            && scene.hovered == self.last_hovered
        {
            return;
        }
        let mut data: Vec<[f32; 4]> = Vec::with_capacity(self.state_count);
        for id in 0..self.state_count as u32 {
            let st = scene.state(id);
            let opacity = if !st.visible {
                0.0
            } else if st.faded {
                anatomy_core::state::FADE_OPACITY
            } else {
                1.0
            };
            let selected = if scene.selected == Some(id) { 1.0 } else { 0.0 };
            let hovered = if scene.hovered == Some(id) { 1.0 } else { 0.0 };
            data.push([opacity, selected, hovered, 0.0]);
        }
        if data.is_empty() {
            data.push([0.0; 4]);
        }
        self.queue
            .write_buffer(&self.states_buf, 0, bytemuck::cast_slice(&data));
        self.last_scene_revision = scene.revision;
        self.last_selected = scene.selected;
        self.last_hovered = scene.hovered;
    }

    /// Render the scene to the offscreen texture. Does nothing (and skips the
    /// GPU submission entirely) when neither the camera, the scene visibility
    /// /selection state, nor the target size changed since the last render.
    ///
    /// `key_dir` / `fill_dir` are the fixed world-space directions *toward* the
    /// studio key and fill lights; `near`/`far` are the perspective planes used
    /// for depth linearisation in the contour pass.
    pub fn render(
        &mut self,
        view_proj: Mat4,
        eye: Vec3,
        key_dir: Vec3,
        fill_dir: Vec3,
        near: f32,
        far: f32,
        settings: RenderSettings,
        scene: &SceneState,
    ) {
        self.sync_scene(scene);
        self.apply_palette(settings.pastel);
        let Some(target) = &self.target else {
            return;
        };

        let rp = [
            settings.contours.clamp(0.0, 1.5),
            settings.cavity.clamp(0.0, 1.5),
            settings.contrast.clamp(0.5, 1.5),
        ];

        let highlight_id = settings
            .highlight
            .filter(|&id| scene.is_visible(id) && (id as usize) < self.struct_ranges.len());
        let pulse = if highlight_id.is_some() {
            settings.pulse.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let key = SceneKey {
            vp: view_proj.to_cols_array().map(f32::to_bits),
            eye: [eye.x.to_bits(), eye.y.to_bits(), eye.z.to_bits()],
            key_dir: [key_dir.x.to_bits(), key_dir.y.to_bits(), key_dir.z.to_bits()],
            fill_dir: [fill_dir.x.to_bits(), fill_dir.y.to_bits(), fill_dir.z.to_bits()],
            near: near.to_bits(),
            far: far.to_bits(),
            render_params: [rp[0].to_bits(), rp[1].to_bits(), rp[2].to_bits()],
            pastel: settings.pastel,
            revision: scene.revision,
            selected: scene.selected,
            hovered: scene.hovered,
            highlight: highlight_id,
            width: target.width,
            height: target.height,
        };
        let pulse_bits = pulse.to_bits();
        let scene_dirty = self.last_scene_key.as_ref() != Some(&key);
        if !scene_dirty && self.last_pulse_bits == pulse_bits {
            return;
        }

        let globals = Globals {
            view_proj: view_proj.to_cols_array_2d(),
            camera_pos: [eye.x, eye.y, eye.z, 1.0],
            light_dir: [key_dir.x, key_dir.y, key_dir.z, 0.0],
            fill_dir: [fill_dir.x, fill_dir.y, fill_dir.z, 0.0],
            params: [near, far, 0.0, 0.0],
            render_params: [rp[0], rp[1], rp[2], pulse],
        };
        self.queue
            .write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(&globals));

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("anatomy.frame"),
            });

        if scene_dirty {
        // ---- geometry pass: color + normals + depth ------------------------
        let color_view = target
            .msaa_color_view
            .as_ref()
            .unwrap_or(&target.scene_color_view);
        let color_resolve = target
            .msaa_color_view
            .as_ref()
            .map(|_| &target.scene_color_view);
        let normal_attach_view = target
            .msaa_normal_view
            .as_ref()
            .unwrap_or(&target.normal_view);
        let normal_resolve = target
            .msaa_normal_view
            .as_ref()
            .map(|_| &target.normal_view);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("anatomy.main_pass"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: color_view,
                        depth_slice: None,
                        resolve_target: color_resolve,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: 0.032,
                                g: 0.038,
                                b: 0.052,
                                a: 1.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: normal_attach_view,
                        depth_slice: None,
                        resolve_target: normal_resolve,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: 0.5,
                                g: 0.5,
                                b: 1.0,
                                a: 0.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.globals_bg, &[]);
            pass.set_bind_group(2, &self.states_bg, &[]);
            pass.set_vertex_buffer(0, self.vertex_buf.slice(..));
            pass.set_index_buffer(self.index_buf.slice(..), wgpu::IndexFormat::Uint32);

            let planes = frustum_planes(view_proj);
            // Opaque pass
            pass.set_pipeline(if target.sample_count > 1 {
                &self.opaque_pipeline_msaa
            } else {
                &self.opaque_pipeline
            });
            for sid in 0..self.struct_ranges.len() {
                let Some(st) = scene.states.get(sid) else { continue };
                if !st.visible || st.faded {
                    continue;
                }
                if let Some((min, max)) = self.struct_bounds.get(sid) {
                    if !aabb_in_frustum(*min, *max, &planes) {
                        continue;
                    }
                }
                let r = &self.struct_ranges[sid];
                for p in &self.prims[r.start as usize..r.end as usize] {
                    pass.set_bind_group(1, &self.draw_bg, &[p.offset]);
                    pass.draw_indexed(p.index_start..p.index_start + p.index_count, 0, 0..1);
                }
            }
            // Faded (30% opacity) pass
            pass.set_pipeline(if target.sample_count > 1 {
                &self.fade_pipeline_msaa
            } else {
                &self.fade_pipeline
            });
            for sid in 0..self.struct_ranges.len() {
                let Some(st) = scene.states.get(sid) else { continue };
                if !st.visible || !st.faded {
                    continue;
                }
                if let Some((min, max)) = self.struct_bounds.get(sid) {
                    if !aabb_in_frustum(*min, *max, &planes) {
                        continue;
                    }
                }
                let r = &self.struct_ranges[sid];
                for p in &self.prims[r.start as usize..r.end as usize] {
                    pass.set_bind_group(1, &self.draw_bg, &[p.offset]);
                    pass.draw_indexed(p.index_start..p.index_start + p.index_count, 0, 0..1);
                }
            }
        }

        // ---- highlight mask pass: depth-independent silhouette -------------
        if let Some(sid) = highlight_id {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("anatomy.highlight_mask_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.highlight_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: 0.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.mask_pipeline);
            pass.set_bind_group(0, &self.globals_bg, &[]);
            pass.set_vertex_buffer(0, self.vertex_buf.slice(..));
            pass.set_index_buffer(self.index_buf.slice(..), wgpu::IndexFormat::Uint32);
            let r = &self.struct_ranges[sid as usize];
            for p in &self.prims[r.start as usize..r.end as usize] {
                pass.draw_indexed(p.index_start..p.index_start + p.index_count, 0, 0..1);
            }
        }
        }

        // ---- post pass: FXAA + contour + highlight glow --------------------
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("anatomy.post_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.final_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(if target.sample_count > 1 {
                &self.post_pipeline_msaa
            } else {
                &self.post_pipeline
            });
            pass.set_bind_group(0, &self.globals_bg, &[]);
            pass.set_bind_group(1, &target.post_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        self.queue.submit(Some(encoder.finish()));
        self.last_scene_key = Some(key);
        self.last_pulse_bits = pulse_bits;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: [f32; 3], b: [f32; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-5)
    }

    fn luma(c: [f32; 3]) -> f32 {
        0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
    }

    fn max_channel(c: [f32; 3]) -> f32 {
        c[0].max(c[1]).max(c[2])
    }

    #[test]
    fn red_and_dark_materials_do_not_turn_white() {
        // Muscle red -> pastel red, still dominated by red and not near-white.
        let red = pastelize([0.8, 0.155, 0.095]);
        assert!(red[0] > red[1] && red[1] > red[2]);
        assert!(luma(red) < 0.55 && max_channel(red) < 0.75);

        // Black / near-black raw colors stay dark (not white).
        let black = pastelize([0.019, 0.019, 0.019]);
        assert!(max_channel(black) < 0.25);
        let iris = pastelize([0.013, 0.003, 0.003]);
        assert!(max_channel(iris) < 0.30);
        assert!(iris[0] > iris[2], "dark iris keeps its warm raw hue");

        // Cornea override is a medium cyan, not near-white.
        let cornea = pastel_for_material("Cornea", "cornea-l", [0.041, 0.041, 0.041]);
        assert!(approx(cornea, hex_linear(P_CORNEA)));
        assert!(max_channel(cornea) < 0.65);
        assert!(cornea[2] > cornea[0]);
    }

    #[test]
    fn pastelization_preserves_raw_hue() {
        // Blue vein stays blue-dominant.
        let vein = pastelize([0.189, 0.172, 0.784]);
        assert!(vein[2] > vein[0] && vein[2] > vein[1]);
        // Green lymph stays green-dominant.
        let lymph = pastelize([0.122, 1.0, 0.025]);
        assert!(lymph[1] > lymph[0] && lymph[1] > lymph[2]);
        // Cyan bursa stays cyan (blue >= green > red).
        let bursa = pastelize([0.017, 0.494, 0.614]);
        assert!(bursa[2] > bursa[1] && bursa[1] > bursa[0]);
        // Purple bronchi stay purple (red & blue > green).
        let bronchi = pastelize([0.605, 0.385, 0.617]);
        assert!(bronchi[0] > bronchi[1] && bronchi[2] > bronchi[1]);
        // Dark red-brown organ stays warm brown, not white.
        let organ = pastelize([0.096, 0.026, 0.004]);
        assert!(organ[0] > organ[1] && organ[1] > organ[2]);
        assert!(luma(organ) < 0.5);
    }

    #[test]
    fn muscle_movement_materials_match_muscle_color() {
        let raw = [0.8, 0.155, 0.095];
        let muscle = pastel_for_material("Abductor", "x", raw);
        for name in [
            "Flexion",
            "Flexion fingers",
            "Flexion hand/foot",
            "Extension",
            "Extension hand/foot",
            "External rotation",
            "Ingestion",
            "Phonation",
        ] {
            assert!(
                approx(pastel_for_material(name, "x", raw), muscle),
                "{name} should use the same pastel muscle color"
            );
        }
        // Origin (red) and insertion (teal) keep their own raw hue accents.
        let origin = pastel_for_material("Origin-Adduction", "x", [0.784, 0.053, 0.029]);
        assert!(origin[0] > origin[1] && origin[1] > origin[2]);
        let insertion = pastel_for_material("End-Flexion", "x", [0.081, 0.190, 0.232]);
        assert!(insertion[2] > insertion[1] && insertion[1] > insertion[0]);
    }

    #[test]
    fn reported_structures_keep_their_colors() {
        let raw = [0.8, 0.155, 0.095];
        // Cornea cyan differs from gray Eye and dark Iris.
        assert!(approx(pastel_for_material("Cornea", "cornea-l", raw), hex_linear(P_CORNEA)));
        assert!(!approx(
            pastel_for_material("Cornea", "cornea-l", raw),
            pastel_for_material("Eye", "eyeball-l", [0.519, 0.519, 0.519])
        ));
        // Mucosa (corpus cavernosum, glans, mouth/nasal lining): rose pink.
        assert!(approx(
            pastel_for_material("Mucosa", "corpus-cavernosum-of-penis", raw),
            hex_linear(P_MUCOSA)
        ));
        // Organ* resolves by the structure's system.
        assert!(approx(
            pastel_for_material("Organ", "kidney-l", raw),
            hex_linear(P_URINARY)
        ));
        assert!(approx(
            pastel_for_material("Organ-1", "posterior-segment-of-liver-i", raw),
            hex_linear(P_DIGESTIVE)
        ));
        // Ductus* resolves by the structure's system.
        assert!(approx(
            pastel_for_material("Ductus", "ductus-deferens-r", raw),
            hex_linear(P_REPRODUCTIVE)
        ));
        assert!(approx(
            pastel_for_material("Ductus", "ureter-l", raw),
            hex_linear(P_URINARY)
        ));
        // Helper lines / hair / Default split.
        assert!(approx(pastel_for_material("Directions", "x", raw), hex_linear(P_HELPER)));
        assert!(approx(pastel_for_material("Black", "x", raw), hex_linear(P_HAIR)));
        assert!(approx(
            pastel_for_material("Default", "anterior-cells-of-ethmoid-bone", raw),
            hex_linear(P_DEFAULT_BONE)
        ));
        assert!(approx(
            pastel_for_material("Default", "anterior-median-line", raw),
            hex_linear(P_HELPER)
        ));
    }

    #[test]
    fn unknown_material_uses_pastelized_raw_color() {
        let raw = [0.78, 0.05, 0.03];
        assert!(approx(
            pastel_for_material("Some-Future-Material", "x", raw),
            pastelize(raw)
        ));
    }

    #[test]
    fn frustum_culling_accepts_inside_and_rejects_outside_boxes() {
        // Identity clip matrix: x,y in [-1,1], z in [0,1].
        let planes = frustum_planes(Mat4::IDENTITY);
        assert!(aabb_in_frustum([-0.5, -0.5, 0.1], [0.5, 0.5, 0.9], &planes));
        assert!(aabb_in_frustum([0.8, -0.1, 0.1], [1.5, 0.1, 0.9], &planes));
        // Completely to the right of the frustum.
        assert!(!aabb_in_frustum([1.1, -0.1, 0.1], [2.0, 0.1, 0.9], &planes));
        // Behind the near plane (z < 0).
        assert!(!aabb_in_frustum([-0.2, -0.2, -1.0], [0.2, 0.2, -0.2], &planes));
        // Beyond the far plane (z > 1).
        assert!(!aabb_in_frustum([-0.2, -0.2, 1.2], [0.2, 0.2, 2.0], &planes));
    }
}
