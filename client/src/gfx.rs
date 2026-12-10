//! Rendu wgpu sur Vulkan : natif sous Linux et Windows, via MoltenVK sur macOS.
//!
//! Une image se dessine en quatre temps :
//! 1. ombres du décor, seulement quand il a changé ;
//! 2. ombres des objets mobiles (personnages, objets au sol, débris) ;
//! 3. la scène, dans une image intermédiaire à l'échelle de rendu choisie ;
//! 4. recopie à l'écran, puis l'interface par-dessus en pleine résolution.

use crate::mesh::Vertex;
use glam::{Mat4, Vec3};
use std::sync::Arc;
use winit::window::Window;

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SHADOW_STATIC: u32 = 4096;
const SHADOW_DYN: u32 = 2048;
const MAX_BONES: usize = 4096;
/// Direction vers l'astre qui éclaire la scène.
pub const SUN: Vec3 = Vec3::new(0.42, 0.80, 0.36);

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    vp: [[f32; 4]; 4],
    light_vp: [[f32; 4]; 4],
    inv_vp: [[f32; 4]; 4],
    cam: [f32; 4],
    sun: [f32; 4],
    /// x : première couche des textures répétées ; y, z : taille de l'image.
    tex: [f32; 4],
    /// Feux allumés les plus proches : xyz = position de la flamme, w = intensité (0 = aucun).
    fires: [[f32; 4]; 4],
}

/// Sommet d'un modèle animé : il suit un os, déplacé par la carte graphique.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SkinVertex {
    pub pos: [f32; 3],
    pub nrm: [f32; 3],
    pub col: [f32; 3],
    pub bone: f32,
    pub tone: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SkinInstance {
    base: f32,
    tint: [f32; 3],
}

/// Modèles animés, envoyés une seule fois à la carte graphique.
pub struct SkinMeshes {
    pub verts: Vec<SkinVertex>,
    /// (premier sommet, nombre de sommets) de chaque modèle.
    pub ranges: Vec<(u32, u32)>,
}

/// Sommet d'un modèle texturé : jusqu'à quatre os le déplacent.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ModelVertex {
    pub pos: [f32; 3],
    pub nrm: [f32; 3],
    pub uv: [f32; 2],
    pub joints: [u8; 4],
    pub weights: [u8; 4],
}

/// Modèles texturés (personnages, armes, objets), envoyés une seule fois à la carte graphique.
#[derive(Default)]
pub struct ModelMeshes {
    pub verts: Vec<ModelVertex>,
    pub indices: Vec<u32>,
    /// (premier indice, nombre d'indices, premier sommet, couche de texture) de chaque modèle.
    /// Les couches à partir de 100 sont celles des personnages.
    pub ranges: Vec<(u32, u32, i32, f32)>,
    /// Textures RGBA carrées : objets (512²) et personnages (1024²).
    pub prop_tex: Vec<Vec<u8>>,
    pub char_tex: Vec<Vec<u8>>,
    /// Images des objets pour l'inventaire (256², avec transparence).
    pub icons: Vec<Vec<u8>>,
}
pub const ICON_TEX: u32 = 256;
pub const PROP_TEX: u32 = 512;
pub const CHAR_TEX: u32 = 1024;

/// Un modèle texturé à dessiner : son maillage et le premier de ses os.
#[derive(Clone, Copy)]
pub struct ModelDraw {
    pub mesh: usize,
    pub base: i32,
}

/// Un modèle animé à dessiner : son maillage, le premier de ses os, sa couleur.
#[derive(Clone, Copy)]
pub struct SkinDraw {
    pub mesh: usize,
    pub base: i32,
    pub tint: [f32; 3],
}

struct DynBuf {
    buf: wgpu::Buffer,
    cap: u64,
    count: u32,
    usage: wgpu::BufferUsages,
}

impl DynBuf {
    fn new(device: &wgpu::Device, cap: u64, usage: wgpu::BufferUsages) -> DynBuf {
        let buf = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: cap, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        DynBuf { buf, cap, count: 0, usage }
    }

    fn upload<T: bytemuck::Pod>(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, items: &[T]) {
        let bytes: &[u8] = bytemuck::cast_slice(items);
        if bytes.len() as u64 > self.cap {
            *self = DynBuf::new(device, (bytes.len() as u64).next_power_of_two(), self.usage);
        }
        if !bytes.is_empty() {
            queue.write_buffer(&self.buf, 0, bytes);
        }
        self.count = items.len() as u32;
    }
}

pub struct Frame<'a> {
    pub view_proj: Mat4,
    pub cam: Vec3,
    /// Morceaux du décor à réécrire : (premier sommet, sommets). Vide la plupart du temps.
    pub world_updates: &'a [(u32, Vec<Vertex>)],
    /// Nombre total de sommets du décor.
    pub world_count: u32,
    /// Parties du décor à dessiner (premier sommet, nombre) ; vide = tout le décor.
    pub world_ranges: &'a [(u32, u32)],
    /// Plages du décor qui portent des ombres (proches du joueur).
    pub shadow_ranges: &'a [(u32, u32)],
    /// Centre de la zone couverte par les ombres ; None = l'arène entière.
    pub shadow_center: Option<Vec3>,
    /// Ciel de jour (île) plutôt que ciel de nuit (arène).
    pub day: bool,
    pub dynamic: &'a [Vertex],
    pub alpha: &'a [Vertex],
    pub hud: &'a [Vertex],
    pub skins: &'a [SkinDraw],
    pub models: &'a [ModelDraw],
    pub bones: &'a [Mat4],
    pub time: f32,
    /// Feux allumés qui éclairent la scène (voir `Uniforms::fires`).
    pub fires: [[f32; 4]; 4],
    pub shadows: bool,
    /// Occlusion ambiante (assombrit les coins et le pied des objets).
    pub ao: bool,
    /// Finition de l'image : halo lumineux, lissage des bords, contraste.
    pub post: bool,
    /// Part de la résolution de l'écran utilisée pour la scène, de 0,5 à 1.
    pub render_scale: f32,
}

/// Image intermédiaire de la scène, à l'échelle de rendu.
struct Targets {
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    /// Occlusion ambiante, à mi-résolution ; son groupe pour la passe principale, et la
    /// profondeur en lecture pour la passe qui la calcule.
    ao: wgpu::TextureView,
    ao_bg: wgpu::BindGroup,
    depth_bg: wgpu::BindGroup,
    /// Halo : deux images au quart de la résolution, lues tour à tour, et le groupe de la composition.
    bloom_a: wgpu::TextureView,
    bloom_b: wgpu::TextureView,
    bloom_a_bg: wgpu::BindGroup,
    bloom_b_bg: wgpu::BindGroup,
    post_bg: wgpu::BindGroup,
    blit_bg: wgpu::BindGroup,
    size: (u32, u32),
}

pub struct Gfx {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    targets: Option<Targets>,
    blit_bgl: wgpu::BindGroupLayout,
    /// Occlusion ambiante : passe de calcul, ses groupes de liaison, et une image blanche
    /// d'un point pour quand elle est désactivée.
    pipe_ao: wgpu::RenderPipeline,
    /// Finition de l'image : extraction des zones claires, deux flous, composition.
    pipe_bright: wgpu::RenderPipeline,
    pipe_blur_h: wgpu::RenderPipeline,
    pipe_blur_v: wgpu::RenderPipeline,
    pipe_post: wgpu::RenderPipeline,
    post_bgl: wgpu::BindGroupLayout,
    post_on: bool,
    ao_bgl: wgpu::BindGroupLayout,
    ao_in_bgl: wgpu::BindGroupLayout,
    ao_off_bg: wgpu::BindGroup,
    blit_samp: wgpu::Sampler,
    shadow_static: wgpu::TextureView,
    shadow_dyn: wgpu::TextureView,
    /// Les ombres du décor doivent être recalculées.
    static_dirty: bool,
    world_ranges: Vec<(u32, u32)>,
    shadow_ranges: Vec<(u32, u32)>,
    shadow_at: Vec3,
    had_shadows: bool,
    light_vp: Mat4,
    tex_bg: wgpu::BindGroup,
    pipe_shadow: wgpu::RenderPipeline,
    pipe_skin_shadow: wgpu::RenderPipeline,
    pipe_model: wgpu::RenderPipeline,
    pipe_pre_model: wgpu::RenderPipeline,
    pipe_model_eq: wgpu::RenderPipeline,
    pipe_model_shadow: wgpu::RenderPipeline,
    model_vb: wgpu::Buffer,
    model_ib: wgpu::Buffer,
    model_ranges: Vec<(u32, u32, i32, f32)>,
    model_draws: Vec<ModelDraw>,
    pipe_sky: wgpu::RenderPipeline,
    pipe_opaque: wgpu::RenderPipeline,
    pipe_skin: wgpu::RenderPipeline,
    pipe_alpha: wgpu::RenderPipeline,
    pipe_pre: wgpu::RenderPipeline,
    pipe_pre_skin: wgpu::RenderPipeline,
    pipe_opaque_eq: wgpu::RenderPipeline,
    pipe_skin_eq: wgpu::RenderPipeline,
    pub prepass: bool,
    pipe_blit: wgpu::RenderPipeline,
    pipe_hud: wgpu::RenderPipeline,
    cam_buf: wgpu::Buffer,
    cam_bg: wgpu::BindGroup,
    hud_buf: wgpu::Buffer,
    hud_bg: wgpu::BindGroup,
    bones_buf: wgpu::Buffer,
    world_vb: wgpu::Buffer,
    world_cap: u64,
    world_count: u32,
    dyn_vb: DynBuf,
    alpha_vb: DynBuf,
    hud_vb: DynBuf,
    skin_vb: wgpu::Buffer,
    skin_ranges: Vec<(u32, u32)>,
    inst_vb: DynBuf,
    skin_draws: Vec<SkinDraw>,
    pub adapter_name: String,
    pub backend: String,
    present_modes: Vec<wgpu::PresentMode>,
}

/// Mode de présentation : avec synchro verticale, ou le plus rapide que le pilote propose.
fn pick_present(modes: &[wgpu::PresentMode], vsync: bool) -> wgpu::PresentMode {
    use wgpu::PresentMode::*;
    if vsync {
        return Fifo;
    }
    [Immediate, Mailbox, Fifo].into_iter().find(|m| modes.contains(m)).unwrap_or(Fifo)
}

/// Format de l'image d'occlusion ambiante : une seule valeur par point.
const AO_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

fn depth_target(device: &wgpu::Device, w: u32, h: u32, sampled: bool) -> wgpu::TextureView {
    let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
    if sampled {
        usage |= wgpu::TextureUsages::TEXTURE_BINDING;
    }
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("profondeur"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

fn tex_entry(binding: u32, sample_type: wgpu::TextureSampleType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
        count: None,
    }
}

fn array_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false },
        count: None,
    }
}

/// Texture à plusieurs couches avec ses niveaux de détail, calculés ici par moyenne.
fn texture_array(device: &wgpu::Device, queue: &wgpu::Queue, size: u32, layers: &[Vec<u8>]) -> wgpu::TextureView {
    let mips = 32 - size.leading_zeros();
    let count = layers.len().max(1) as u32;
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("modèles"),
        size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: count },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (layer, pixels) in layers.iter().enumerate() {
        if pixels.len() != (size * size * 4) as usize {
            continue;
        }
        let mut cur = pixels.clone();
        let mut w = size;
        for mip in 0..mips {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: mip, origin: wgpu::Origin3d { x: 0, y: 0, z: layer as u32 }, aspect: wgpu::TextureAspect::All },
                &cur,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: None },
                wgpu::Extent3d { width: w, height: w, depth_or_array_layers: 1 },
            );
            if w == 1 {
                break;
            }
            let h = (w / 2) as usize;
            let mut next = vec![0u8; h * h * 4];
            for y in 0..h {
                for x in 0..h {
                    for c in 0..4 {
                        let at = |dx: usize, dy: usize| cur[((y * 2 + dy) * w as usize + x * 2 + dx) * 4 + c] as u32;
                        next[(y * h + x) * 4 + c] = ((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8;
                    }
                }
            }
            cur = next;
            w /= 2;
        }
    }
    tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
}

fn samp_entry(binding: u32, ty: wgpu::SamplerBindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(ty), count: None }
}

impl Gfx {
    pub fn new(window: Arc<Window>, atlas: &crate::hud::Atlas, skins: &SkinMeshes, models: &ModelMeshes, vsync: bool, metal: bool) -> Result<Gfx, String> {
        let size = window.inner_size();
        let (w, h) = (size.width.max(1), size.height.max(1));
        // Vulkan sur tous les systèmes : natif sous Linux et Windows, via MoltenVK sur macOS.
        // Sous macOS, si MoltenVK n'est pas installé, le jeu se rabat sur Metal natif (il
        // démarre donc sur n'importe quel Mac) ; le joueur peut aussi choisir Metal d'office.
        // Le moteur réellement utilisé est toujours affiché dans le titre de la fenêtre.
        let backends: &[wgpu::Backends] = if metal {
            &[wgpu::Backends::METAL]
        } else if cfg!(target_os = "macos") {
            &[wgpu::Backends::VULKAN, wgpu::Backends::METAL]
        } else {
            &[wgpu::Backends::VULKAN]
        };
        let mut found = None;
        let mut last = String::new();
        for b in backends {
            let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
            desc.backends = *b;
            let instance = wgpu::Instance::new(desc);
            let surface = match instance.create_surface(window.clone()) {
                Ok(s) => s,
                Err(e) => {
                    last = format!("surface : {e}");
                    continue;
                }
            };
            match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                ..Default::default()
            })) {
                Ok(adapter) => {
                    found = Some((surface, adapter));
                    break;
                }
                Err(e) => last = e.to_string(),
            }
        }
        let Some((surface, adapter)) = found else {
            return Err(if metal {
                format!("aucun adaptateur Metal : {last}")
            } else if cfg!(target_os = "macos") {
                format!("aucun adaptateur Vulkan ni Metal : {last}")
            } else {
                format!("aucune carte graphique compatible Vulkan (pilote graphique à jour ?) : {last}")
            });
        };
        let info = adapter.get_info();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).map_err(|e| format!("device : {e}"))?;
        let mut config = surface.get_default_config(&adapter, w, h).ok_or("surface incompatible avec l'adaptateur")?;
        let caps = surface.get_capabilities(&adapter);
        if let Some(f) = caps.formats.iter().find(|f| f.is_srgb()) {
            config.format = *f;
        }
        let present_modes = caps.present_modes.clone();
        config.present_mode = pick_present(&present_modes, vsync);
        if let Some(n) = std::env::var("BF_LATENCY").ok().and_then(|v| v.parse().ok()) {
            config.desired_maximum_frame_latency = n;
        }
        surface.configure(&device, &config);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        // Groupe 0 : paramètres de la vue et matrices des os.
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
            ],
        });
        let bones_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("os"),
            size: (MAX_BONES * 64) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let make_uniform = || {
            let buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: std::mem::size_of::<Uniforms>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: bones_buf.as_entire_binding() },
                ],
            });
            (buf, bg)
        };
        let (cam_buf, cam_bg) = make_uniform();
        let (hud_buf, hud_bg) = make_uniform();

        // Groupe 1 : cartes d'ombres et atlas de police.
        use wgpu::TextureSampleType as T;
        let tex_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                tex_entry(0, T::Depth),
                samp_entry(1, wgpu::SamplerBindingType::Comparison),
                tex_entry(2, T::Float { filterable: true }),
                samp_entry(3, wgpu::SamplerBindingType::Filtering),
                tex_entry(4, T::Depth),
                tex_entry(6, T::Float { filterable: true }),
                array_entry(7),
                array_entry(8),
                samp_entry(9, wgpu::SamplerBindingType::Filtering),
                array_entry(10),
            ],
        });
        // Groupe 1 de la recopie : l'image de la scène.
        let blit_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[samp_entry(3, wgpu::SamplerBindingType::Filtering), tex_entry(5, T::Float { filterable: true })],
        });
        let post_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[samp_entry(3, wgpu::SamplerBindingType::Filtering), tex_entry(5, T::Float { filterable: true }), tex_entry(11, T::Float { filterable: true })],
        });
        let shadow_static = depth_target(&device, SHADOW_STATIC, SHADOW_STATIC, true);
        let shadow_dyn = depth_target(&device, SHADOW_DYN, SHADOW_DYN, true);
        let shadow_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let atlas_size = wgpu::Extent3d { width: atlas.size, height: atlas.size, depth_or_array_layers: 1 };
        let atlas_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("police"),
            size: atlas_size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &atlas_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &atlas.pixels,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(atlas.size * 4), rows_per_image: None },
            atlas_size,
        );
        let linear = wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() };
        // Répétition horizontale : le panorama du ciel se raccorde à sa couture.
        let atlas_samp = device.create_sampler(&wgpu::SamplerDescriptor { address_mode_u: wgpu::AddressMode::Repeat, ..linear.clone() });
        let sky_format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let sky_view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("ciel"),
                size: wgpu::Extent3d { width: 2048, height: 1024, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: sky_format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let blit_samp = device.create_sampler(&linear);
        let prop_view = texture_array(&device, &queue, PROP_TEX, &models.prop_tex);
        let char_view = texture_array(&device, &queue, CHAR_TEX, &models.char_tex);
        let icon_view = texture_array(&device, &queue, ICON_TEX, &models.icons);
        // Répétition : les textures peintes se raccordent d'une dalle à l'autre sans ligne visible.
        let model_samp = device.create_sampler(&wgpu::SamplerDescriptor { address_mode_u: wgpu::AddressMode::Repeat, address_mode_v: wgpu::AddressMode::Repeat, mipmap_filter: wgpu::MipmapFilterMode::Linear, anisotropy_clamp: 4, ..linear.clone() });
        let tex_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &tex_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&shadow_static) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&shadow_samp) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&atlas_tex.create_view(&Default::default())) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&atlas_samp) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&shadow_dyn) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&sky_view) },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&prop_view) },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&char_view) },
                wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::Sampler(&model_samp) },
                wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(&icon_view) },
            ],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bgl), Some(&tex_bgl)], immediate_size: 0 });
        // Groupe 2 : l'image d'occlusion ambiante pour la passe principale, ou la profondeur
        // pour la passe qui la calcule.
        let ao_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[tex_entry(0, T::Float { filterable: true })] });
        let ao_in_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[tex_entry(2, T::Depth)] });
        let layout3 = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bgl), Some(&tex_bgl), Some(&ao_bgl)], immediate_size: 0 });
        let ao_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bgl), Some(&tex_bgl), Some(&ao_in_bgl)], immediate_size: 0 });
        let ao_off_bg = {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("occlusion nulle"),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: AO_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                &[255u8],
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(1), rows_per_image: Some(1) },
                wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            );
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &ao_bgl, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&tex.create_view(&Default::default())) }] })
        };
        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
        let blit_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bgl), Some(&blit_bgl)], immediate_size: 0 });
        let post_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bgl), Some(&post_bgl)], immediate_size: 0 });

        let attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32, 4 => Float32x2];
        let world_layout = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &attrs };
        let skin_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32, 4 => Float32];
        let inst_attrs = wgpu::vertex_attr_array![5 => Float32, 6 => Float32x3];
        let skin_layouts = [
            Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<SkinVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &skin_attrs }),
            Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<SkinInstance>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &inst_attrs }),
        ];
        let world_layouts = [Some(world_layout)];
        let model_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Uint8x4, 4 => Unorm8x4];
        let model_layouts = [
            Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<ModelVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &model_attrs }),
            Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<SkinInstance>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &inst_attrs }),
        ];

        let format = config.format;
        #[derive(Clone, Copy, PartialEq)]
        enum Geo {
            World,
            Skin,
            Model,
            None,
        }
        struct P<'a> {
            vs: &'a str,
            /// Sans étage de fragment : passe d'ombres.
            fs: Option<&'a str>,
            geo: Geo,
            blend: bool,
            /// (écriture, comparaison) ; None = pas de tampon de profondeur.
            depth: Option<(bool, wgpu::CompareFunction)>,
            layout: &'a wgpu::PipelineLayout,
            /// Ignore les faces arrière (géométrie fermée, orientée vers l'extérieur).
            cull: bool,
            format: wgpu::TextureFormat,
            /// N'écrit que la profondeur (pré-passe).
            depth_only: bool,
        }
        let make_pipe = |p: P| {
            let buffers: &[Option<wgpu::VertexBufferLayout>] = match p.geo {
                Geo::World => &world_layouts,
                Geo::Skin => &skin_layouts,
                Geo::Model => &model_layouts,
                Geo::None => &[],
            };
            let targets = [Some(wgpu::ColorTargetState {
                format: p.format,
                blend: Some(if p.blend { wgpu::BlendState::ALPHA_BLENDING } else { wgpu::BlendState::REPLACE }),
                write_mask: if p.depth_only { wgpu::ColorWrites::empty() } else { wgpu::ColorWrites::ALL },
            })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(p.vs),
                layout: Some(p.layout),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some(p.vs), compilation_options: Default::default(), buffers },
                primitive: wgpu::PrimitiveState { cull_mode: p.cull.then_some(wgpu::Face::Back), ..Default::default() },
                depth_stencil: p.depth.map(|(write, compare)| wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(write),
                    depth_compare: Some(compare),
                    stencil: Default::default(),
                    // Les passes d'ombres décalent la profondeur pour éviter l'auto-ombrage.
                    bias: if p.fs.is_none() { wgpu::DepthBiasState { constant: 2, slope_scale: 2.5, clamp: 0.0 } } else { Default::default() },
                }),
                multisample: Default::default(),
                fragment: p.fs.map(|fs| wgpu::FragmentState { module: &shader, entry_point: Some(fs), compilation_options: Default::default(), targets: &targets }),
                multiview_mask: None,
                cache: None,
            })
        };
        use wgpu::CompareFunction as C;
        let base = |vs, fs, geo, layout| P { vs, fs, geo, blend: false, depth: Some((true, C::Less)), layout, cull: false, format, depth_only: false };
        let pipe_opaque = make_pipe(P { cull: true, ..base("vs", Some("fs"), Geo::World, &layout3) });
        let pipe_skin = make_pipe(P { cull: true, ..base("vs_skin", Some("fs"), Geo::Skin, &layout3) });
        // Pré-passe : la profondeur d'abord, puis la couleur une seule fois par pixel.
        let pipe_pre = make_pipe(P { cull: true, depth_only: true, ..base("vs", Some("fs_depth"), Geo::World, &layout) });
        let pipe_pre_skin = make_pipe(P { cull: true, depth_only: true, ..base("vs_skin", Some("fs_depth"), Geo::Skin, &layout) });
        let pipe_opaque_eq = make_pipe(P { cull: true, depth: Some((false, C::Equal)), ..base("vs", Some("fs"), Geo::World, &layout3) });
        let pipe_skin_eq = make_pipe(P { cull: true, depth: Some((false, C::Equal)), ..base("vs_skin", Some("fs"), Geo::Skin, &layout3) });
        // Modèles texturés : faces visibles des deux côtés (pièces fines).
        let pipe_model = make_pipe(base("vs_model", Some("fs_model"), Geo::Model, &layout));
        let pipe_pre_model = make_pipe(P { depth_only: true, ..base("vs_model", Some("fs_model_depth"), Geo::Model, &layout) });
        let pipe_model_eq = make_pipe(P { depth: Some((false, C::Equal)), ..base("vs_model", Some("fs_model"), Geo::Model, &layout) });
        let pipe_model_shadow = make_pipe(P { depth: Some((true, C::LessEqual)), ..base("vs_model_shadow", None, Geo::Model, &shadow_layout) });
        let pipe_alpha = make_pipe(P { blend: true, depth: Some((false, C::LessEqual)), ..base("vs", Some("fs"), Geo::World, &layout3) });
        // Le ciel est dessiné après le décor, seulement là où rien ne le cache.
        let pipe_sky = make_pipe(P { depth: Some((false, C::LessEqual)), ..base("vs_sky", Some("fs_sky"), Geo::None, &layout) });
        let pipe_hud = make_pipe(P { blend: true, depth: None, ..base("vs", Some("fs_hud"), Geo::World, &layout) });
        let pipe_blit = make_pipe(P { depth: None, ..base("vs_blit", Some("fs_blit"), Geo::None, &blit_layout) });
        let pipe_bright = make_pipe(P { depth: None, ..base("vs_blit", Some("fs_bright"), Geo::None, &blit_layout) });
        let pipe_blur_h = make_pipe(P { depth: None, ..base("vs_blit", Some("fs_blur_h"), Geo::None, &blit_layout) });
        let pipe_blur_v = make_pipe(P { depth: None, ..base("vs_blit", Some("fs_blur_v"), Geo::None, &blit_layout) });
        let pipe_post = make_pipe(P { depth: None, ..base("vs_blit", Some("fs_post"), Geo::None, &post_layout) });
        let pipe_ao = make_pipe(P { depth: None, format: AO_FORMAT, ..base("vs_blit", Some("fs_ao"), Geo::None, &ao_layout) });
        let pipe_shadow = make_pipe(P { depth: Some((true, C::LessEqual)), ..base("vs_shadow", None, Geo::World, &shadow_layout) });
        let pipe_skin_shadow = make_pipe(P { depth: Some((true, C::LessEqual)), ..base("vs_skin_shadow", None, Geo::Skin, &shadow_layout) });

        // Le fond du ciel est calculé une fois pour toutes dans son panorama.
        {
            let sun = SUN.normalize();
            let bake = make_pipe(P { depth: None, format: sky_format, ..base("vs_blit", Some("fs_sky_bake"), Geo::None, &shadow_layout) });
            let params = Uniforms { vp: [[0.0; 4]; 4], light_vp: [[0.0; 4]; 4], inv_vp: [[0.0; 4]; 4], cam: [0.0; 4], sun: [sun.x, sun.y, sun.z, 0.0], tex: [0.0; 4], fires: [[0.0; 4]; 4] };
            queue.write_buffer(&cam_buf, 0, bytemuck::bytes_of(&params));
            let mut enc = device.create_command_encoder(&Default::default());
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("ciel"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &sky_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&bake);
                pass.set_bind_group(0, &cam_bg, &[]);
                pass.draw(0..3, 0..1);
            }
            queue.submit([enc.finish()]);
        }

        // Lumière fixe : sa projection couvre toute l'arène, ce qui permet de ne
        // recalculer les ombres du décor que lorsqu'il change.
        let sun = SUN.normalize();
        let center = Vec3::new(40.0, 0.0, 40.0);
        let light_vp = Mat4::orthographic_rh(-72.0, 72.0, -72.0, 72.0, 20.0, 330.0) * Mat4::look_at_rh(center + sun * 170.0, center, Vec3::Y);

        let vb = wgpu::BufferUsages::VERTEX;
        let skin_vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("modèles animés"),
            size: (skins.verts.len() * std::mem::size_of::<SkinVertex>()).max(64) as u64,
            usage: vb | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&skin_vb, 0, bytemuck::cast_slice(&skins.verts));
        let model_vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("modèles texturés"),
            size: (models.verts.len() * std::mem::size_of::<ModelVertex>()).max(64) as u64,
            usage: vb | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&model_vb, 0, bytemuck::cast_slice(&models.verts));
        let model_ib = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("indices des modèles"),
            size: (models.indices.len() * 4).max(64) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&model_ib, 0, bytemuck::cast_slice(&models.indices));
        let world_cap = 16u64 << 20;
        let world_vb = Self::world_buffer(&device, world_cap);

        Ok(Gfx {
            targets: None,
            blit_bgl,
            pipe_ao,
            pipe_bright,
            pipe_blur_h,
            pipe_blur_v,
            pipe_post,
            post_bgl,
            post_on: false,
            ao_bgl,
            ao_in_bgl,
            ao_off_bg,
            blit_samp,
            shadow_static,
            shadow_dyn,
            static_dirty: true,
            world_ranges: Vec::new(),
            shadow_ranges: Vec::new(),
            shadow_at: Vec3::new(40.0, 0.0, 40.0),
            had_shadows: false,
            light_vp,
            tex_bg,
            pipe_shadow,
            pipe_skin_shadow,
            pipe_model,
            pipe_pre_model,
            pipe_model_eq,
            pipe_model_shadow,
            model_vb,
            model_ib,
            model_ranges: models.ranges.clone(),
            model_draws: Vec::new(),
            pipe_sky,
            pipe_opaque,
            pipe_skin,
            pipe_alpha,
            pipe_pre,
            pipe_pre_skin,
            pipe_opaque_eq,
            pipe_skin_eq,
            prepass: std::env::var("BF_PREPASS").map(|v| v != "0").unwrap_or(true),
            pipe_blit,
            pipe_hud,
            cam_buf,
            cam_bg,
            hud_buf,
            hud_bg,
            bones_buf,
            world_vb,
            world_cap,
            world_count: 0,
            dyn_vb: DynBuf::new(&device, 1 << 18, vb),
            alpha_vb: DynBuf::new(&device, 1 << 16, vb),
            hud_vb: DynBuf::new(&device, 1 << 18, vb),
            skin_vb,
            skin_ranges: skins.ranges.clone(),
            inst_vb: DynBuf::new(&device, 1 << 12, vb),
            skin_draws: Vec::new(),
            surface,
            device,
            queue,
            config,
            present_modes,
            adapter_name: info.name,
            backend: format!("{:?}", info.backend),
        })
    }

    fn world_buffer(device: &wgpu::Device, cap: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("décor"),
            size: cap,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        })
    }

    pub fn set_vsync(&mut self, vsync: bool) {
        let mode = pick_present(&self.present_modes, vsync);
        if mode != self.config.present_mode {
            self.config.present_mode = mode;
            self.surface.configure(&self.device, &self.config);
        }
    }

    pub fn present_mode(&self) -> String {
        format!("{:?}", self.config.present_mode)
    }

    pub fn size(&self) -> (f32, f32) {
        (self.config.width as f32, self.config.height as f32)
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 {
            return;
        }
        self.config.width = w;
        self.config.height = h;
        self.surface.configure(&self.device, &self.config);
        self.targets = None;
    }

    /// (Re)crée l'image intermédiaire si la fenêtre ou l'échelle de rendu a changé.
    fn ensure_targets(&mut self, scale: f32) {
        let scale = scale.clamp(0.25, 1.0);
        let size = (((self.config.width as f32 * scale).round() as u32).max(1), ((self.config.height as f32 * scale).round() as u32).max(1));
        if self.targets.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let color = self
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("scène"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.config.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let blit_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.blit_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.blit_samp) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&color) },
            ],
        });
        let depth = depth_target(&self.device, size.0, size.1, true);
        let ao = self
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("occlusion"),
                size: wgpu::Extent3d { width: (size.0 / 2).max(1), height: (size.1 / 2).max(1), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: AO_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let ao_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.ao_bgl, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&ao) }] });
        let depth_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.ao_in_bgl, entries: &[wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&depth) }] });
        let small = |label: &'static str| {
            self.device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: (size.0 / 4).max(1), height: (size.1 / 4).max(1), depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: self.config.format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let (bloom_a, bloom_b) = (small("halo a"), small("halo b"));
        let one = |view: &wgpu::TextureView| {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.blit_bgl,
                entries: &[wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.blit_samp) }, wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(view) }],
            })
        };
        let (bloom_a_bg, bloom_b_bg) = (one(&bloom_a), one(&bloom_b));
        let post_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.post_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.blit_samp) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&color) },
                wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::TextureView(&bloom_a) },
            ],
        });
        self.targets = Some(Targets { color, depth, ao, ao_bg, depth_bg, bloom_a, bloom_b, bloom_a_bg, bloom_b_bg, post_bg, blit_bg, size });
    }

    /// Écrit les morceaux modifiés du décor ; agrandit le tampon au besoin en recopiant l'ancien.
    fn update_world(&mut self, f: &Frame) {
        let stride = std::mem::size_of::<Vertex>() as u64;
        let need = f.world_count as u64 * stride;
        if need > self.world_cap {
            let cap = need.next_power_of_two();
            let bigger = Self::world_buffer(&self.device, cap);
            let mut enc = self.device.create_command_encoder(&Default::default());
            enc.copy_buffer_to_buffer(&self.world_vb, 0, &bigger, 0, self.world_count as u64 * stride);
            self.queue.submit([enc.finish()]);
            self.world_vb = bigger;
            self.world_cap = cap;
        }
        for (first, verts) in f.world_updates {
            self.queue.write_buffer(&self.world_vb, *first as u64 * stride, bytemuck::cast_slice(verts));
        }
        if !f.world_updates.is_empty() || f.world_count != self.world_count {
            self.static_dirty = true;
        }
        self.world_count = f.world_count;
    }

    fn shadow_pass<'a>(&'a self, encoder: &'a mut wgpu::CommandEncoder, target: &'a wgpu::TextureView) -> wgpu::RenderPass<'a> {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ombres"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: target,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &self.cam_bg, &[]);
        pass
    }

    fn draw_skins(&self, pass: &mut wgpu::RenderPass, pipe: &wgpu::RenderPipeline) {
        if self.skin_draws.is_empty() {
            return;
        }
        pass.set_pipeline(pipe);
        pass.set_vertex_buffer(0, self.skin_vb.slice(..));
        pass.set_vertex_buffer(1, self.inst_vb.buf.slice(..));
        for (i, d) in self.skin_draws.iter().enumerate() {
            let (first, count) = self.skin_ranges[d.mesh];
            pass.draw(first..first + count, i as u32..i as u32 + 1);
        }
    }

    fn draw_models(&self, pass: &mut wgpu::RenderPass, pipe: &wgpu::RenderPipeline) {
        if self.model_draws.is_empty() {
            return;
        }
        pass.set_pipeline(pipe);
        pass.set_vertex_buffer(0, self.model_vb.slice(..));
        pass.set_vertex_buffer(1, self.inst_vb.buf.slice(..));
        pass.set_index_buffer(self.model_ib.slice(..), wgpu::IndexFormat::Uint32);
        let first_inst = self.skin_draws.len() as u32;
        for (i, d) in self.model_draws.iter().enumerate() {
            let (first, count, base_vertex, _) = self.model_ranges[d.mesh];
            let inst = first_inst + i as u32;
            pass.draw_indexed(first..first + count, base_vertex, inst..inst + 1);
        }
    }

    /// Dessine le décor : tout, ou seulement les parties proches demandées par le jeu.
    fn draw_world(&self, pass: &mut wgpu::RenderPass) {
        self.draw_ranges(pass, &self.world_ranges);
    }

    fn draw_ranges(&self, pass: &mut wgpu::RenderPass, ranges: &[(u32, u32)]) {
        if ranges.is_empty() {
            pass.draw(0..self.world_count, 0..1);
            return;
        }
        for &(first, count) in ranges {
            let end = (first + count).min(self.world_count);
            if first < end {
                pass.draw(first..end, 0..1);
            }
        }
    }

    /// Ombres (si nécessaire) puis scène. `direct` : la scène va droit à l'écran
    /// (échelle de rendu de 100 %), sans image intermédiaire.
    fn draw_scene(&mut self, encoder: &mut wgpu::CommandEncoder, shadows: bool, ao: bool, direct: Option<&wgpu::TextureView>) {
        if shadows {
            if self.static_dirty {
                let mut pass = self.shadow_pass(encoder, &self.shadow_static);
                if self.world_count > 0 {
                    pass.set_pipeline(&self.pipe_shadow);
                    pass.set_vertex_buffer(0, self.world_vb.slice(..));
                    self.draw_ranges(&mut pass, &self.shadow_ranges);
                }
                drop(pass);
                self.static_dirty = false;
            }
            let mut pass = self.shadow_pass(encoder, &self.shadow_dyn);
            if self.dyn_vb.count > 0 {
                pass.set_pipeline(&self.pipe_shadow);
                pass.set_vertex_buffer(0, self.dyn_vb.buf.slice(..));
                pass.draw(0..self.dyn_vb.count, 0..1);
            }
            self.draw_skins(&mut pass, &self.pipe_skin_shadow);
            self.draw_models(&mut pass, &self.pipe_model_shadow);
        }
        let t = self.targets.as_ref().expect("image intermédiaire");
        let color = direct.unwrap_or(&t.color);
        let split = ao && self.prepass;
        let stages: &[(&wgpu::RenderPipeline, &wgpu::RenderPipeline, &wgpu::RenderPipeline)] = &[(&self.pipe_pre, &self.pipe_pre_skin, &self.pipe_pre_model), (&self.pipe_opaque_eq, &self.pipe_skin_eq, &self.pipe_model_eq), (&self.pipe_opaque, &self.pipe_skin, &self.pipe_model)];
        // Passes : avec l'occlusion ambiante, la profondeur est dessinée seule, l'occlusion en
        // est déduite, puis la couleur est dessinée en la lisant. Sinon tout tient en une passe.
        let plan: &[(&[usize], bool, bool)] = if split {
            &[(&[0], true, false), (&[1], false, true)]
        } else if self.prepass {
            &[(&[0, 1], true, true)]
        } else {
            &[(&[2], true, true)]
        };
        for (n, (which, clear_depth, finish)) in plan.iter().enumerate() {
            if split && n == 1 {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("occlusion"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &t.ao,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::WHITE), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_bind_group(0, &self.cam_bg, &[]);
                pass.set_bind_group(1, &self.tex_bg, &[]);
                pass.set_bind_group(2, &t.depth_bg, &[]);
                pass.set_pipeline(&self.pipe_ao);
                pass.draw(0..3, 0..1);
            }
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scène"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: if *clear_depth { wgpu::LoadOp::Clear(1.0) } else { wgpu::LoadOp::Load },
                        store: if *finish { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store },
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.cam_bg, &[]);
            pass.set_bind_group(1, &self.tex_bg, &[]);
            pass.set_bind_group(2, if split && *finish { &t.ao_bg } else { &self.ao_off_bg }, &[]);
            for k in *which {
                let (world, skin, model) = stages[*k];
                pass.set_pipeline(world);
                if self.world_count > 0 {
                    pass.set_vertex_buffer(0, self.world_vb.slice(..));
                    self.draw_world(&mut pass);
                }
                if self.dyn_vb.count > 0 {
                    pass.set_vertex_buffer(0, self.dyn_vb.buf.slice(..));
                    pass.draw(0..self.dyn_vb.count, 0..1);
                }
                self.draw_skins(&mut pass, skin);
                self.draw_models(&mut pass, model);
            }
            if *finish {
                pass.set_pipeline(&self.pipe_sky);
                pass.draw(0..3, 0..1);
                if self.alpha_vb.count > 0 {
                    pass.set_pipeline(&self.pipe_alpha);
                    pass.set_vertex_buffer(0, self.alpha_vb.buf.slice(..));
                    pass.draw(0..self.alpha_vb.count, 0..1);
                }
            }
        }
    }

    /// Dessine l'interface dans `view` (l'écran ou une capture), après y avoir recopié
    /// la scène si elle a été dessinée dans l'image intermédiaire (`blit`).
    fn draw_final(&self, encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, blit: bool) {
        let t = self.targets.as_ref().expect("image intermédiaire");
        let post = blit && self.post_on;
        if post {
            // Halo : zones claires au quart de la résolution, puis flou horizontal et vertical.
            for (target, source, pipe) in [(&t.bloom_a, &t.blit_bg, &self.pipe_bright), (&t.bloom_b, &t.bloom_a_bg, &self.pipe_blur_h), (&t.bloom_a, &t.bloom_b_bg, &self.pipe_blur_v)] {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("halo"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_bind_group(0, &self.hud_bg, &[]);
                pass.set_bind_group(1, source, &[]);
                pass.set_pipeline(pipe);
                pass.draw(0..3, 0..1);
            }
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("écran"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: if blit { wgpu::LoadOp::Clear(wgpu::Color::BLACK) } else { wgpu::LoadOp::Load }, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &self.hud_bg, &[]);
        if blit {
            pass.set_bind_group(1, if post { &t.post_bg } else { &t.blit_bg }, &[]);
            pass.set_pipeline(if post { &self.pipe_post } else { &self.pipe_blit });
            pass.draw(0..3, 0..1);
        }
        if self.hud_vb.count > 0 {
            pass.set_bind_group(1, &self.tex_bg, &[]);
            pass.set_pipeline(&self.pipe_hud);
            pass.set_vertex_buffer(0, self.hud_vb.buf.slice(..));
            pass.draw(0..self.hud_vb.count, 0..1);
        }
    }

    /// Dessine une image. Si `shot` est donné, l'image est aussi enregistrée en PNG.
    pub fn render(&mut self, f: &Frame, shot: Option<&str>) {
        let (w, h) = self.size();
        self.ensure_targets(f.render_scale);
        if f.shadows != self.had_shadows {
            self.static_dirty = true;
            self.had_shadows = f.shadows;
        }
        let sun = SUN.normalize();
        // Sur l'île, la zone d'ombres suit le joueur par paliers.
        let center = f.shadow_center.map(|c| Vec3::new((c.x / 24.0).round() * 24.0, (c.y / 12.0).round() * 12.0, (c.z / 24.0).round() * 24.0)).unwrap_or(Vec3::new(40.0, 0.0, 40.0));
        if center.distance(self.shadow_at) > 0.5 {
            self.shadow_at = center;
            self.light_vp = Mat4::orthographic_rh(-72.0, 72.0, -72.0, 72.0, 20.0, 330.0) * Mat4::look_at_rh(center + sun * 170.0, center, Vec3::Y);
            self.static_dirty = true;
        }
        if self.world_ranges.as_slice() != f.world_ranges {
            self.world_ranges = f.world_ranges.to_vec();
        }
        if self.shadow_ranges.as_slice() != f.shadow_ranges {
            self.shadow_ranges = f.shadow_ranges.to_vec();
            self.static_dirty = true;
        }
        let cam = Uniforms {
            vp: f.view_proj.to_cols_array_2d(),
            light_vp: self.light_vp.to_cols_array_2d(),
            inv_vp: f.view_proj.inverse().to_cols_array_2d(),
            cam: [f.cam.x, f.cam.y, f.cam.z, f.time],
            // w : 1 = ombres actives, +2 = ciel de jour.
            sun: [sun.x, sun.y, sun.z, if f.shadows { 1.0 } else { 0.0 } + if f.day { 2.0 } else { 0.0 }],
            tex: {
                let size = self.targets.as_ref().map_or((w, h), |t| (t.size.0 as f32, t.size.1 as f32));
                [crate::models::tile_layer() as f32, size.0, size.1, if f.ao { 1.0 } else { 0.0 }]
            },
            fires: f.fires,
        };
        self.queue.write_buffer(&self.cam_buf, 0, bytemuck::bytes_of(&cam));
        let ortho = Mat4::orthographic_rh(0.0, w, h, 0.0, -1.0, 1.0);
        let hud = Uniforms { vp: ortho.to_cols_array_2d(), light_vp: [[0.0; 4]; 4], inv_vp: [[0.0; 4]; 4], cam: [0.0; 4], sun: [0.0; 4], tex: [0.0; 4], fires: [[0.0; 4]; 4] };
        self.queue.write_buffer(&self.hud_buf, 0, bytemuck::bytes_of(&hud));

        self.update_world(f);
        self.dyn_vb.upload(&self.device, &self.queue, f.dynamic);
        self.alpha_vb.upload(&self.device, &self.queue, f.alpha);
        self.hud_vb.upload(&self.device, &self.queue, f.hud);
        let bones: Vec<[f32; 16]> = f.bones.iter().take(MAX_BONES).map(|m| m.to_cols_array()).collect();
        if !bones.is_empty() {
            self.queue.write_buffer(&self.bones_buf, 0, bytemuck::cast_slice(&bones));
        }
        self.skin_draws.clear();
        self.skin_draws.extend(f.skins.iter().filter(|d| d.mesh < self.skin_ranges.len()));
        self.model_draws.clear();
        self.model_draws.extend(f.models.iter().filter(|d| d.mesh < self.model_ranges.len()));
        let mut instances: Vec<SkinInstance> = self.skin_draws.iter().map(|d| SkinInstance { base: d.base as f32, tint: d.tint }).collect();
        // Pour un modèle texturé, la « couleur » porte le numéro de sa couche de texture.
        instances.extend(self.model_draws.iter().map(|d| SkinInstance { base: d.base as f32, tint: [self.model_ranges[d.mesh].3, 1.0, 1.0] }));
        self.inst_vb.upload(&self.device, &self.queue, &instances);

        // À 100 %, la scène va droit à l'écran : pas d'image intermédiaire ni de recopie.
        // Avec la finition de l'image, la scène passe toujours par l'image intermédiaire.
        self.post_on = f.post;
        let direct = f.render_scale >= 0.999 && !f.post;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        if let Some(path) = shot {
            // Capture : scène dans l'image intermédiaire, puis recopie dans une texture relue.
            self.draw_scene(&mut encoder, f.shadows, f.ao, None);
            if let Err(e) = self.screenshot(&mut encoder, path) {
                eprintln!("capture impossible : {e}");
            }
            encoder = self.device.create_command_encoder(&Default::default());
        }
        // BF_HEADLESS : captures seulement, rien n'est présenté à l'écran (la fenêtre de
        // démonstration peut être masquée sans ralentir le scénario).
        static HEADLESS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *HEADLESS.get_or_init(|| std::env::var_os("BF_HEADLESS").is_some()) {
            // BF_GPUWAIT (mesures) : la scène est dessinée hors écran et l'on attend que la
            // carte graphique ait fini, pour chronométrer le vrai coût d'une image.
            if std::env::var_os("BF_GPUWAIT").is_some() {
                let _ = direct;
                self.draw_scene(&mut encoder, f.shadows, f.ao, None);
                self.queue.submit([encoder.finish()]);
                let _ = self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
                return;
            }
            self.queue.submit([encoder.finish()]);
            let _ = self.device.poll(wgpu::PollType::Poll);
            return;
        }
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            _ => return,
        };
        let view = frame.texture.create_view(&Default::default());
        if direct {
            self.draw_scene(&mut encoder, f.shadows, f.ao, Some(&view));
        } else if shot.is_none() {
            self.draw_scene(&mut encoder, f.shadows, f.ao, None);
        }
        self.draw_final(&mut encoder, &view, !direct);
        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
    }

    /// Termine l'image dans une texture, la relit et l'écrit en PNG.
    fn screenshot(&self, encoder: &mut wgpu::CommandEncoder, path: &str) -> Result<(), String> {
        let (w, h) = (self.config.width, self.config.height);
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("capture"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let row = (w * 4).div_ceil(256) * 256;
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        self.draw_final(encoder, &view, true);
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        let done = std::mem::replace(encoder, self.device.create_command_encoder(&Default::default()));
        self.queue.submit([done.finish()]);
        buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
        let data = buf.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
        let bgra = matches!(self.config.format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let line = &data[(y * row) as usize..(y * row + w * 4) as usize];
            for px in line.chunks_exact(4) {
                if bgra {
                    out.extend_from_slice(&[px[2], px[1], px[0], 255]);
                } else {
                    out.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
            }
        }
        let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&out).map_err(|e| e.to_string())?;
        Ok(())
    }
}
