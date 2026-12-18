//! Renderizador GPU del mundo (optimización de rendimiento, 17-dic-2026).
//!
//! Problema: `macroquad::draw_mesh` pasa TODA la geometría por el batcher en
//! streaming cada fotograma (588 076 vértices × 40 B + índices ≈ 25 MB/frame
//! reenviados a la GPU aunque el mundo no cambie). En una GPU moderna la CPU
//! era el cuello de botella (~35–42 % de un núcleo en release con el menú
//! abierto).
//!
//! Solución: este módulo sube cada malla de chunk UNA vez a buffers estáticos
//! de miniquad (VBO/IB inmutables, vértice compacto de 24 B:
//! posición f32×3 + UV f32×2 + color RGBA8, sin el `normal` que ningún shader
//! usa) y las dibuja con un pipeline propio (GLSL `#version 100` compatible
//! con OpenGL 2.1+/GLES2/Windows/Linux, alpha-test `discard` igual que el
//! material «cutout», blend alfa y depth test/write como macroquad). Solo se
//! re-suben los chunks marcados sucios (edición de bloques, relight, carga,
//! cambio de dimensión).
//!
//! - Si el shader/pipeline no se puede crear (driver antiguo, backend sin GL,
//!   `MC_NO_GPU_WORLD=1`, etc.) `render` devuelve `None` y el llamador usa el
//!   camino anterior de `draw_mesh` (fallback seguro).
//! - Las mallas sin textura (raíles con color de vértice) siguen dibujándose
//!   con `draw_mesh` de macroquad: se saltan aquí y el llamador las encola
//!   después (ver `main.rs`).
//! - La proyección es exactamente `Camera3D::matrix()` (la misma que usa
//!   macroquad para el pase 3D) y el orden de dibujo es el de los chunks/mallas
//!   de siempre, para que la imagen sea idéntica al camino anterior.

use macroquad::miniquad::{
    Bindings, BlendFactor, BlendState, BlendValue, BufferId, BufferLayout, BufferSource,
    BufferType, BufferUsage, Comparison, Equation, PassAction, Pipeline, PipelineParams,
    RenderPass, RenderingBackend, ShaderMeta, ShaderSource, UniformBlockLayout, UniformDesc,
    UniformType, UniformsSource, VertexAttribute, VertexFormat,
};
use macroquad::prelude::*;

use crate::culling;

/// Shader de vértices del mundo (mismo contrato que el shader por defecto de
/// macroquad pero sin el atributo `normal`, que no se usa).
pub const GPU_VERTEX_SHADER: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;

varying lowp vec2 uv;
varying lowp vec4 color;
varying mediump float fog_dist;

uniform mat4 Model;
uniform mat4 Projection;
uniform vec4 CameraPos;

void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    color = color0 / 255.0;
    uv = texcoord;
    fog_dist = distance(position, CameraPos.xyz);
}"#;

/// Shader de fragmentos: igual que el material «cutout» del mundo
/// (color de vértice × textura con alpha-test `discard`) más niebla
/// atmosférica opcional. Con `FogParams.z <= 0` (modo Clásico) el bloque
/// de niebla se salta y la salida es idéntica al cutout original.
pub const GPU_FRAGMENT_SHADER: &str = r#"#version 100
precision mediump float;
varying lowp vec4 color;
varying lowp vec2 uv;
varying mediump float fog_dist;

uniform sampler2D Texture;
uniform vec4 FogColor;
uniform vec4 FogParams;

void main() {
    lowp vec4 t = texture2D(Texture, uv);
    if (t.a < 0.5) discard;
    gl_FragColor = color * t;
    if (FogParams.z > 0.0) {
        mediump float range = max(FogParams.y - FogParams.x, 0.001);
        mediump float f = clamp((fog_dist - FogParams.x) / range, 0.0, 1.0);
        f = f * f * (3.0 - 2.0 * f) * FogParams.z;
        gl_FragColor.rgb = mix(gl_FragColor.rgb, FogColor.rgb, f);
    }
}"#;

/// Vértice compacto para el VBO estático: 24 B frente a los 40 B de
/// `macroquad::models::Vertex` (que incluye un `Vec4 normal` sin usar).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GpuVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    /// RGBA8 tal cual lo guarda macroquad (`Vertex::color`).
    pub color: [u8; 4],
}

/// Tamaño en bytes del vértice compacto (test unitario).
#[allow(dead_code)]
pub const GPU_VERTEX_BYTES: usize = std::mem::size_of::<GpuVertex>();

/// Bloque de uniforms del pipeline (mismo orden que [`shader_meta`]).
#[repr(C)]
struct GpuUniforms {
    projection: Mat4,
    model: Mat4,
    camera_pos: [f32; 4],
    fog_color: [f32; 4],
    fog_params: [f32; 4],
}

/// Parámetros de niebla para el shader del mundo. El valor por defecto
/// (`strength = 0`) desactiva la niebla y deja la salida clásica intacta.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogSettings {
    pub color: [f32; 3],
    pub start: f32,
    pub end: f32,
    pub strength: f32,
}

impl Default for FogSettings {
    fn default() -> Self {
        Self {
            color: [0.0, 0.0, 0.0],
            start: 1.0,
            end: 2.0,
            strength: 0.0,
        }
    }
}

/// Metadatos del shader (Projection+Model, cámara/niebla y sampler Texture).
pub fn shader_meta() -> ShaderMeta {
    ShaderMeta {
        uniforms: UniformBlockLayout {
            uniforms: vec![
                UniformDesc::new("Projection", UniformType::Mat4),
                UniformDesc::new("Model", UniformType::Mat4),
                UniformDesc::new("CameraPos", UniformType::Float4),
                UniformDesc::new("FogColor", UniformType::Float4),
                UniformDesc::new("FogParams", UniformType::Float4),
            ],
        },
        images: vec!["Texture".to_string()],
    }
}

/// Convierte los vértices de una malla de macroquad al formato compacto.
/// Función pura (testeable sin GL).
pub fn pack_vertices(src: &[Vertex]) -> Vec<GpuVertex> {
    src.iter()
        .map(|v| GpuVertex {
            position: v.position.to_array(),
            uv: v.uv.to_array(),
            color: v.color,
        })
        .collect()
}

/// Malla subida a la GPU (VBO/IB estáticos).
struct GpuMesh {
    vb: BufferId,
    ib: BufferId,
    /// Número de índices (u16) a dibujar.
    count: i32,
}

/// Estado GPU de un chunk (varias mallas si el chunk se partió).
struct ChunkGpu {
    meshes: Vec<GpuMesh>,
    /// Hay que re-subir este chunk desde `Boot::meshes`.
    dirty: bool,
}

/// Renderizador GPU estático del mundo (un pipeline + buffers por chunk).
pub struct WorldGpu {
    pipeline: Option<Pipeline>,
    chunks: Vec<ChunkGpu>,
    /// Se intentó crear el pipeline y falló (no se reintenta; fallback).
    failed: bool,
    /// Ya se intentó inicializar el pipeline.
    tried: bool,
}

impl Default for WorldGpu {
    fn default() -> Self {
        Self::new()
    }
}

impl WorldGpu {
    pub fn new() -> Self {
        Self {
            pipeline: None,
            chunks: Vec::new(),
            failed: false,
            tried: false,
        }
    }

    /// Asegura estado GPU para `n` chunks sin tocar los existentes (los
    /// chunks dinámicos nuevos se añaden sucios; conserva VBO/IB de los
    /// anteriores). Si el mundo se encoge, se recorta la cola.
    pub fn ensure_chunks(&mut self, n: usize) {
        if self.chunks.len() < n {
            let old = self.chunks.len();
            self.chunks.extend((old..n).map(|_| ChunkGpu {
                meshes: Vec::new(),
                dirty: true,
            }));
        } else if self.chunks.len() > n {
            self.chunks.truncate(n);
        }
    }

    /// Marca todos los chunks como sucios (mundo nuevo/cargado, cambio de
    /// dimensión, primer frame…). Si aún no hay estado para `n` chunks lo
    /// crea.
    pub fn mark_all_dirty(&mut self, n: usize) {
        if self.chunks.len() == n {
            // Mismo número de chunks (cambio de dimensión, cargar/crear
            // mundo): se conservan los GpuMesh para que `upload_dirty`
            // libere y reutilice los buffers (no se pierde VRAM).
            for c in &mut self.chunks {
                c.dirty = true;
            }
        } else {
            self.chunks.clear();
            self.chunks
                .extend((0..n).map(|_| ChunkGpu { meshes: Vec::new(), dirty: true }));
        }
    }

    /// Marca un chunk concreto para re-subir su malla (tras `remesh_dirty`,
    /// relight o una edición de bloques).
    pub fn mark_dirty(&mut self, ci: usize) {
        if ci >= self.chunks.len() {
            self.mark_all_dirty(ci + 1);
            return;
        }
        self.chunks[ci].dirty = true;
    }

    /// ¿La ruta rápida GPU (VBO/IB estáticos) está activa? (diagnóstico F3)
    pub fn is_gpu_active(&self) -> bool {
        !self.is_disabled() && self.pipeline.is_some()
    }

    /// ¿El renderizador GPU está descartado (fallback al camino macroquad)?
    pub fn is_disabled(&self) -> bool {
        if std::env::var("MC_NO_GPU_WORLD").is_ok() {
            return true;
        }
        self.failed
    }

    /// ¿Cuántos chunks están pendientes de subir? (diagnóstico/tests)
    pub fn dirty_count(&self) -> usize {
        self.chunks.iter().filter(|c| c.dirty).count()
    }

    fn init_pipeline(&mut self) -> bool {
        if self.tried {
            return self.pipeline.is_some();
        }
        self.tried = true;
        if self.is_disabled() {
            self.failed = true;
            return false;
        }
        // `get_internal_gl` presta el backend de miniquad de macroquad.
        let gl = unsafe { macroquad::window::get_internal_gl() };
        let ctx = &mut *gl.quad_context;
        let shader = match ctx.new_shader(
            ShaderSource::Glsl {
                vertex: GPU_VERTEX_SHADER,
                fragment: GPU_FRAGMENT_SHADER,
            },
            shader_meta(),
        ) {
            Ok(s) => s,
            Err(e) => {
                eprintln!(
                    "[gpu] no se pudo compilar el shader del mundo ({}); se usa el camino de respaldo",
                    e
                );
                self.failed = true;
                return false;
            }
        };
        let pipeline = ctx.new_pipeline(
            &[BufferLayout::default()],
            &[
                VertexAttribute::new("position", VertexFormat::Float3),
                VertexAttribute::new("texcoord", VertexFormat::Float2),
                VertexAttribute::new("color0", VertexFormat::Byte4),
            ],
            shader,
            PipelineParams {
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Value(BlendValue::SourceAlpha),
                    BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                )),
                depth_write: true,
                depth_test: Comparison::LessOrEqual,
                ..Default::default()
            },
        );
        self.pipeline = Some(pipeline);
        eprintln!("[gpu] mundo en VBO/IB estáticos (vértice 24 B, pipeline GLSL 100)");
        true
    }

    /// Sube los chunks marcados sucios a buffers estáticos nuevos; libera los
    /// buffers anteriores de cada chunk re-subido.
    fn upload_dirty(
        &mut self,
        ctx: &mut dyn RenderingBackend,
        meshes: &[Vec<Mesh>],
        active: &[bool],
    ) {
        if self.chunks.len() < meshes.len() {
            let old = self.chunks.len();
            self.chunks.extend((old..meshes.len()).map(|_| ChunkGpu {
                meshes: Vec::new(),
                dirty: true,
            }));
        }
        for (ci, chunk_meshes) in meshes.iter().enumerate() {
            if !self.chunks[ci].dirty || !active.get(ci).copied().unwrap_or(false) {
                continue;
            }
            for gm in self.chunks[ci].meshes.drain(..) {
                ctx.delete_buffer(gm.vb);
                ctx.delete_buffer(gm.ib);
            }
            let mut out: Vec<GpuMesh> = Vec::with_capacity(chunk_meshes.len());
            for m in chunk_meshes.iter() {
                // Solo mallas con textura (atlas): las de `texture: None`
                // (raíles con color de vértice) las dibuja macroquad después.
                if m.texture.is_none() || m.indices.is_empty() || m.vertices.is_empty() {
                    continue;
                }
                let packed = pack_vertices(&m.vertices);
                let vb = ctx.new_buffer(
                    BufferType::VertexBuffer,
                    BufferUsage::Immutable,
                    BufferSource::slice(&packed),
                );
                let ib = ctx.new_buffer(
                    BufferType::IndexBuffer,
                    BufferUsage::Immutable,
                    BufferSource::slice(&m.indices),
                );
                out.push(GpuMesh {
                    vb,
                    ib,
                    count: m.indices.len() as i32,
                });
            }
            self.chunks[ci].meshes = out;
            self.chunks[ci].dirty = false;
        }
    }

    /// Sube lo pendiente y dibuja el mundo en un pase crudo de miniquad.
    ///
    /// Devuelve `Some(chunks_visibles)` si dibujó por GPU (`drawn_chunks`
    /// cuenta los chunks que pasan el culling, igual que el camino
    /// macroquad), o `None` si el pipeline no está disponible y el llamador
    /// debe usar el camino anterior.
    ///
    /// Debe llamarse justo después de `clear_background` + `set_camera(&cam)`
    /// (el color y la profundidad ya están limpios; `set_camera` ya volcó
    /// cualquier lote pendiente de macroquad) y antes de los `draw_mesh`
    /// (fluidos, entidades, HUD…).
    pub fn render(
        &mut self,
        meshes: &[Vec<Mesh>],
        atlas: &Texture2D,
        frustum: Option<&culling::Frustum>,
        projection: Mat4,
        camera_pos: Vec3,
        fog: FogSettings,
        // `Some((pass, color_cielo))` para dibujar a un render target
        // con profundidad (escala de render < 100 %): el pase se abre
        // limpiando color (cielo) y profundidad. `None` dibuja al
        // framebuffer por defecto (ya limpio por `clear_background`).
        target: Option<(RenderPass, (f32, f32, f32))>,
        active: &[bool],
        chunk_coords: &[(i32, i32)],
    ) -> Option<usize> {
        if !self.init_pipeline() {
            return None;
        }
        // Asegurar que no queda nada pendiente en el batcher de macroquad
        // antes de emitir llamadas crudas (si lo hubiera, se pinta ahora).
        unsafe { macroquad::window::get_internal_gl() }.flush();
        let gl = unsafe { macroquad::window::get_internal_gl() };
        let ctx = &mut *gl.quad_context;
        // Streaming (mejora 5): liberar los VBO/IB de los chunks que han
        // salido de la ventana activa; al volver se re-suben desde sus
        // mallas CPU regeneradas.
        if self.chunks.len() > active.len() {
            for c in self.chunks.iter_mut().skip(active.len()) {
                c.dirty = true;
            }
        }
        for ci in 0..self.chunks.len().min(active.len()) {
            if !active[ci] && !self.chunks[ci].meshes.is_empty() {
                for gm in self.chunks[ci].meshes.drain(..) {
                    ctx.delete_buffer(gm.vb);
                    ctx.delete_buffer(gm.ib);
                }
                self.chunks[ci].dirty = true;
            }
        }
        self.upload_dirty(ctx, meshes, active);
        let pipeline = self.pipeline?;
        let atlas_tex = atlas.raw_miniquad_id();
        let uniforms = GpuUniforms {
            projection,
            model: Mat4::IDENTITY,
            camera_pos: [camera_pos.x, camera_pos.y, camera_pos.z, 0.0],
            fog_color: [fog.color[0], fog.color[1], fog.color[2], 1.0],
            fog_params: [fog.start, fog.end, fog.strength, 0.0],
        };
        // `Bindings` reutilizado entre mallas (una sola asignación de Vec).
        let mut bindings: Option<Bindings> = None;
        match target {
            Some((pass, (r, g, b))) => ctx.begin_pass(
                Some(pass),
                PassAction::Clear {
                    color: Some((r, g, b, 1.0)),
                    depth: Some(1.0),
                    stencil: None,
                },
            ),
            None => ctx.begin_default_pass(PassAction::Nothing),
        }
        ctx.apply_pipeline(&pipeline);
        ctx.apply_uniforms(UniformsSource::table(&uniforms));
        let mut drawn = 0usize;
        for (ci, _chunk_meshes) in meshes.iter().enumerate() {
            if !active.get(ci).copied().unwrap_or(false) {
                continue;
            }
            if let Some(f) = frustum {
                let (cx, cz) = chunk_coords.get(ci).copied().unwrap_or((0, 0));
                if !culling::chunk_visible_coords(f, cx, cz) {
                    continue;
                }
            }
            drawn += 1;
            if ci >= self.chunks.len() {
                continue;
            }
            for gm in self.chunks[ci].meshes.iter() {
                let b = bindings.get_or_insert_with(|| Bindings {
                    vertex_buffers: vec![gm.vb],
                    index_buffer: gm.ib,
                    images: vec![atlas_tex],
                });
                b.vertex_buffers[0] = gm.vb;
                b.index_buffer = gm.ib;
                ctx.apply_bindings(b);
                ctx.draw(0, gm.count, 1);
            }
        }
        ctx.end_render_pass();
        Some(drawn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use macroquad::prelude::vec2;
    use macroquad::prelude::vec3;

    /// El vértice compacto ocupa 24 B (frente a 40 B del Vertex de macroquad)
    /// y el empaquetado preserva posición, UV y color RGBA8 exactamente.
    #[test]
    fn pack_vertices_is_compact_and_lossless() {
        assert_eq!(GPU_VERTEX_BYTES, 24, "posición 12 + uv 8 + color 4");
        assert_eq!(std::mem::size_of::<Vertex>(), 40, "Vertex de macroquad");
        let c = Color::new(0.5, 0.25, 0.75, 1.0);
        let src = vec![
            Vertex::new2(vec3(1.5, 2.0, -3.0), vec2(0.25, 0.75), c),
            Vertex::new2(vec3(4.0, 5.0, 6.0), vec2(0.1, 0.2), Color::new(1.0, 0.0, 0.0, 1.0)),
        ];
        let packed = pack_vertices(&src);
        assert_eq!(packed.len(), 2);
        assert_eq!(packed[0].position, [1.5, 2.0, -3.0]);
        assert_eq!(packed[0].uv, [0.25, 0.75]);
        assert_eq!(packed[0].color, src[0].color);
        assert_eq!(packed[1].position, [4.0, 5.0, 6.0]);
        assert_eq!(packed[1].uv, [0.1, 0.2]);
        assert_eq!(packed[1].color, src[1].color);
    }

    /// El shader GPU mantiene el mismo contrato que el material «cutout»:
    /// proyección de cámara, color0 normalizado a [0,1] y alpha-test discard
    /// antes de escribir color/profundidad.
    #[test]
    fn gpu_shader_matches_cutout_contract() {
        for n in [
            "attribute vec3 position;",
            "attribute vec2 texcoord;",
            "attribute vec4 color0;",
            "uniform mat4 Model;",
            "uniform mat4 Projection;",
            "uniform vec4 CameraPos;",
            "gl_Position = Projection * Model * vec4(position, 1);",
            "color = color0 / 255.0;",
            "uv = texcoord;",
            "fog_dist = distance(position, CameraPos.xyz);",
        ] {
            assert!(GPU_VERTEX_SHADER.contains(n), "falta en vertex: {}", n);
        }
        let f = GPU_FRAGMENT_SHADER;
        let disc = f.find("discard").expect("discard");
        let out = f.find("gl_FragColor").expect("gl_FragColor");
        assert!(disc < out, "discard antes de gl_FragColor");
        assert!(f.contains("if (t.a < 0.5) discard;"));
        assert!(f.contains("gl_FragColor = color * t;"));
        assert!(f.contains("uniform vec4 FogColor;"));
        assert!(f.contains("uniform vec4 FogParams;"));
        assert!(
            f.contains("if (FogParams.z > 0.0)"),
            "la niebla debe poder desactivarse en Clásico"
        );
        let meta = shader_meta();
        let names: Vec<&str> = meta.uniforms.uniforms.iter().map(|u| u.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["Projection", "Model", "CameraPos", "FogColor", "FogParams"]
        );
        assert_eq!(meta.images, vec!["Texture".to_string()]);
        assert_eq!(
            std::mem::size_of::<GpuUniforms>(),
            2 * 64 + 3 * 16,
            "dos mat4 + tres vec4 en el bloque de uniforms"
        );
        let classic = FogSettings::default();
        assert_eq!(classic.strength, 0.0, "default sin niebla");
    }

    /// Contabilidad de suciedad (sin GL): mark_all_dirty/mark_dirty solo
    /// re-suben lo necesario y crecen si llega un chunk nuevo.
    #[test]
    fn dirty_tracking_only_marks_requested_chunks() {
        let mut g = WorldGpu::new();
        g.mark_all_dirty(4);
        assert_eq!(g.dirty_count(), 4);
        // Simular subida limpiando las marcas (sin GL: acceso directo a
        // través del mismo módulo).
        for c in g.chunks.iter_mut() {
            c.dirty = false;
        }
        assert_eq!(g.dirty_count(), 0);
        g.mark_dirty(1);
        assert_eq!(g.dirty_count(), 1);
        assert!(g.chunks[1].dirty && !g.chunks[0].dirty && !g.chunks[3].dirty);
        // Un índice nuevo crece el estado y marca todo (caso chunk_count
        // distinto; conservador).
        g.mark_dirty(7);
        assert_eq!(g.chunks.len(), 8);
        assert!(g.chunks[7].dirty);
    }
}
