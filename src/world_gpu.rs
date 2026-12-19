//! Renderizador GPU del mundo (optimización de rendimiento, 17-dic-2026).
//!
//! Problema: `macroquad::draw_mesh` pasa TODA la geometría por el batcher en
//! streaming cada fotograma (588 076 vértices × 40 B + índices ≈ 25 MB/frame
//! reenviados a la GPU aunque el mundo no cambie). En una GPU moderna la CPU
//! era el cuello de botella (~35–42 % de un núcleo en release con el menú
//! abierto).
//!
//! Solución: este módulo sube cada malla de chunk UNA vez a buffers estáticos
//! de miniquad (VBO/IB inmutables, vértice compacto de 28 B:
//! posición f32×3 + UV f32×2 + color RGBA8 + peso de viento f32, sin el resto
//! del `normal` que ningún shader usa) y las dibuja con un pipeline propio (GLSL `#version 100` compatible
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
//! - Opcional Ultra: el vertex shader aplica **viento** a las hojas/plantas
//!   usando el atributo `wind` (0 = sin movimiento); y antes de los chunks se
//!   pinta un **cielo procedural** (gradiente atmosférico + nubes fbm en
//!   movimiento) con un pipeline fullscreen propio, sin afectar a los demás
//!   presets (`WindSettings::default()` y `sky: None` los desactivan).
//! - Mejorado+ (coste casi nulo): **sombras de nubes** sobre el terreno
//!   (una muestra de una textura procedural 64×64 con desplazamiento) y
//!   **dispersión direccional** de la niebla hacia el Sol (unas ALU por
//!   píxel en el shader del mundo); Clásico las desactiva con parámetros 0.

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

attribute float wind;

varying lowp vec2 uv;
varying lowp vec4 color;
varying mediump float fog_dist;
varying mediump vec3 world_pos;
varying mediump vec3 view_vec;

uniform mat4 Model;
uniform mat4 Projection;
uniform vec4 CameraPos;
uniform vec4 WindParams;

void main() {
    vec3 pos = position;
    // Ultra (WindParams.y > 0): las hojas/plantas se mecen con dos senos
    // desfasados por su posición en el mundo; `wind` ancla la base (0) y
    // pesa más en la parte alta (1). En Clásico/Mejorado/Alto strength=0
    // y la rama se salta: salida idéntica al shader anterior.
    if (WindParams.y > 0.0 && wind > 0.0) {
        float t = WindParams.x;
        float phase = t * 1.8 + position.x * 0.62 + position.z * 0.54 + position.y * 0.31;
        float sway = sin(phase) + 0.36 * sin(phase * 2.17 + position.x * 1.3);
        float gust = 0.72 + 0.28 * sin(t * 0.43 + position.x * 0.11 + position.z * 0.17);
        float amp = wind * WindParams.y * 0.17 * gust;
        pos.x += sway * amp;
        pos.z += cos(phase * 0.83 + position.z * 0.7) * amp * 0.62;
        pos.y -= abs(sway) * wind * WindParams.y * 0.012;
    }
    gl_Position = Projection * Model * vec4(pos, 1);
    color = color0 / 255.0;
    uv = texcoord;
    fog_dist = distance(pos, CameraPos.xyz);
    world_pos = position;
    view_vec = position - CameraPos.xyz;
}"#;

/// Shader de fragmentos: igual que el material «cutout» del mundo
/// (color de vértice × textura con alpha-test `discard`) más niebla
/// atmosférica, sombras de nubes (1 muestra) y dispersión direccional de
/// la niebla hacia el Sol. Con `FogParams.z <= 0` y `CloudParams.x <= 0`
/// (modo Clásico) las ramas se saltan y la salida es idéntica al cutout
/// original.
pub const GPU_FRAGMENT_SHADER: &str = r#"#version 100
precision mediump float;
varying lowp vec4 color;
varying lowp vec2 uv;
varying mediump float fog_dist;
varying mediump vec3 world_pos;
varying mediump vec3 view_vec;

uniform sampler2D Texture;
uniform sampler2D CloudTex;
uniform vec4 FogColor;
uniform vec4 FogParams;
uniform vec4 CloudParams;
uniform vec4 AtmoParams;

void main() {
    lowp vec4 t = texture2D(Texture, uv);
    if (t.a < 0.5) discard;
    gl_FragColor = color * t;
    // Sombras de nubes: textura procedural 64x64 en bucle, desplazada con
    // el tiempo. Una sola lectura de textura por píxel (coste mínimo).
    if (CloudParams.x > 0.0) {
        vec2 cuv = world_pos.xz * CloudParams.z
            + vec2(CloudParams.y * 0.014, CloudParams.y * 0.008);
        mediump float cloud = texture2D(CloudTex, cuv).r;
        mediump float shade = 1.0
            - cloud * (0.20 + 0.14 * CloudParams.w) * CloudParams.x;
        gl_FragColor.rgb *= shade;
    }
    if (FogParams.z > 0.0) {
        mediump float range = max(FogParams.y - FogParams.x, 0.001);
        mediump float f = clamp((fog_dist - FogParams.x) / range, 0.0, 1.0);
        f = f * f * (3.0 - 2.0 * f) * FogParams.z;
        vec3 fog_col = FogColor.rgb;
        // Dispersión direccional (Mejorado+): la bruma se tiñe cálida al
        // mirar hacia el Sol. Sin coste de pases: solo dot/pow en el píxel.
        if (AtmoParams.w > 0.001) {
            mediump vec3 vdir = normalize(view_vec);
            mediump vec3 sdir = normalize(AtmoParams.xyz + vec3(0.0001, 0.0, 0.0));
            mediump float toward = max(dot(vdir, sdir), 0.0);
            fog_col += vec3(1.0, 0.52, 0.24) * pow(toward, 5.0) * AtmoParams.w;
        }
        gl_FragColor.rgb = mix(gl_FragColor.rgb, fog_col, f);
    }
}"#;

/// Vértice compacto para el VBO estático: 28 B frente a los 40 B de
/// `macroquad::models::Vertex` (que incluye un `Vec4 normal`; aquí solo
/// empaquetamos su componente x como `wind` para el viento Ultra).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GpuVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    /// RGBA8 tal cual lo guarda macroquad (`Vertex::color`).
    pub color: [u8; 4],
    /// Peso de viento 0..1 (empaquetado desde `Vertex.normal.x`): 0 en
    /// bloques estáticos, >0 en hojas/plantas (base 0 → punta 1).
    pub wind: f32,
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
    wind_params: [f32; 4],
    cloud_params: [f32; 4],
    atmo_params: [f32; 4],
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

/// Parámetros de viento para el vertex shader del mundo (Ultra). Por
/// defecto `strength = 0`: no se mueve nada (Clásico/Mejorado/Alto).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindSettings {
    /// Tiempo de animación en segundos.
    pub time: f32,
    /// Intensidad global 0..1 (0 = viento desactivado).
    pub strength: f32,
}

/// Parámetros de sombras de nubes sobre el terreno (Mejorado+; Clásico 0).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CloudSettings {
    /// Fuerza global 0..1 (0 = sin sombras de nubes).
    pub strength: f32,
    /// Tiempo de animación en segundos (desplazamiento).
    pub time: f32,
    /// Escala de la textura en bloques (1 / bloques por tile).
    pub scale: f32,
    /// Factor tormenta/lluvia 0..1 (nubes más densas → más sombra).
    pub storm: f32,
}

/// Dispersión direccional de la niebla hacia el Sol (Mejorado+).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AtmoSettings {
    /// Dirección mundial del Sol (unitaria).
    pub sun_dir: [f32; 3],
    /// Intensidad del tinte cálido (0 = desactivado).
    pub glow: f32,
}

/// Tamaño de la textura procedural de sombras de nubes (64×64, RGBA8).
pub const CLOUD_TEX_SIZE: u16 = 64;

/// Hash periódico determinista 2D para el ruido de nubes en bucle.
fn periodic_hash(ix: i32, iy: i32, period: i32) -> f32 {
    let x = ix.rem_euclid(period) as u64;
    let y = iy.rem_euclid(period) as u64;
    let mut h = x
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ y.wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ 0x94D0_49BB_1331_11EB;
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// Ruido de valor periódico (interpolación smoothstep) en [0,1].
fn periodic_value_noise(u: f32, v: f32, period: i32) -> f32 {
    let x = u * period as f32;
    let y = v * period as f32;
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let n00 = periodic_hash(x0, y0, period);
    let n10 = periodic_hash(x0 + 1, y0, period);
    let n01 = periodic_hash(x0, y0 + 1, period);
    let n11 = periodic_hash(x0 + 1, y0 + 1, period);
    let a = n00 + (n10 - n00) * sx;
    let b = n01 + (n11 - n01) * sx;
    a + (b - a) * sy
}

/// Genera los píxeles RGBA de la textura procedural de sombras de nubes
/// (64×64, repetible sin costuras). El canal R es la densidad de nube 0..1.
pub fn cloud_shadow_pixels() -> Vec<u8> {
    let n = CLOUD_TEX_SIZE as usize;
    let mut out = Vec::with_capacity(n * n * 4);
    for py in 0..n {
        for px in 0..n {
            let u = px as f32 / n as f32;
            let v = py as f32 / n as f32;
            let f = periodic_value_noise(u, v, 6) * 0.52
                + periodic_value_noise(u, v, 12) * 0.28
                + periodic_value_noise(u, v, 24) * 0.20;
            let t = ((f - 0.36) / 0.30).clamp(0.0, 1.0);
            let d = t * t * (3.0 - 2.0 * t);
            let b = (d * 255.0).round() as u8;
            out.extend_from_slice(&[b, b, b, 255]);
        }
    }
    out
}

/// Parámetros del cielo procedural «Ultra» (Overworld). Se dibuja como
/// fondo fullscreen dentro del mismo render target del mundo, antes de los
/// chunks y sin escribir profundidad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkySettings {
    /// Color base del cielo (ya oscurecido por clima/hora).
    pub sky_color: [f32; 3],
    /// Factor día 0..1.
    pub day: f32,
    /// Factor noche 0..1.
    pub night: f32,
    /// Cobertura de nubes 0..1.
    pub cloud_cover: f32,
    /// Factor tormenta/lluvia 0..1 para oscurecer nubes.
    pub storm: f32,
    /// Tiempo de animación de nubes (segundos).
    pub time: f32,
    /// Dirección unitaria del Sol y su intensidad visual (0 con lluvia).
    pub sun_dir: [f32; 3],
    pub sun_intensity: f32,
    /// Dirección unitaria de la Luna y su intensidad visual.
    pub moon_dir: [f32; 3],
    pub moon_intensity: f32,
    /// Base ortonormal de cámara (derecha, arriba, adelante) y tangentes
    /// del FOV para reconstruir la dirección del rayo por píxel.
    pub cam_right: [f32; 3],
    pub cam_up: [f32; 3],
    pub cam_forward: [f32; 3],
    pub tan_x: f32,
    pub tan_y: f32,
}

/// Shader de vértices del cielo procedural: quad fullscreen en clip space.
pub const SKY_VERTEX_SHADER: &str = r#"#version 100
attribute vec2 position;
varying mediump vec2 uv;

void main() {
    uv = position * 0.5 + 0.5;
    gl_Position = vec4(position, 0.0, 1.0);
}"#;

/// Shader de fragmentos del cielo procedural Ultra (GLSL 100): gradiente
/// cenital/horizonte, resplandor solar/lunar, estrellas parpadeantes de
/// noche y nubes fbm con perspectiva (3 octavas + detalle) desplazándose
/// con el tiempo. Respeta día/noche, lluvia y tormenta.
pub const SKY_FRAGMENT_SHADER: &str = r#"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying mediump vec2 uv;

uniform vec4 SkyColor;
uniform vec4 SkyClouds;
uniform vec4 SunDir;
uniform vec4 MoonDir;
uniform vec4 CamRight;
uniform vec4 CamUp;
uniform vec4 CamForward;

float hash21(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

float noise2(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = hash21(i);
    float b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0));
    float d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

float fbm(vec2 p) {
    float s = 0.0;
    float a = 0.5;
    for (int i = 0; i < 4; i++) {
        s += noise2(p) * a;
        p = p * 2.03 + vec2(17.1, 9.2);
        a *= 0.5;
    }
    return s;
}

void main() {
    vec2 ndc = uv * 2.0 - 1.0;
    vec3 dir = normalize(
        CamForward.xyz
        + CamRight.xyz * (ndc.x * CamRight.w)
        + CamUp.xyz * (ndc.y * CamUp.w));

    float day = clamp(SkyColor.a, 0.0, 1.0);
    vec3 base = max(SkyColor.rgb, vec3(0.0));
    // Gradiente: horizonte claro → cenit más profundo. De noche se eleva
    // un poco el azul para que el cielo no quede negro plano.
    float night_t = clamp(SkyClouds.w, 0.0, 1.0);
    vec3 night_lift = vec3(0.010, 0.020, 0.055) * night_t;
    vec3 zenith = base * mix(vec3(0.34, 0.46, 0.80), vec3(0.46, 0.64, 0.98), day)
        + night_lift * 0.60;
    vec3 horizon = base * mix(vec3(0.88, 0.94, 1.08), vec3(1.04, 0.99, 0.94), day)
        + night_lift;
    float elev = clamp(dir.y, 0.0, 1.0);
    vec3 col = mix(horizon, zenith, smoothstep(0.0, 0.72, elev));

    // Resplandor solar/lunar (atmosférico, detrás de las nubes).
    vec3 sun_d = SunDir.xyz;
    vec3 moon_d = MoonDir.xyz;
    float sun_vis = clamp(SunDir.w, 0.0, 1.0);
    float moon_vis = clamp(MoonDir.w, 0.0, 1.0);
    float sdot = max(dot(dir, sun_d), 0.0);
    float mdot = max(dot(dir, moon_d), 0.0);
    float low_sun = clamp(1.0 - abs(sun_d.y) * 3.5, 0.0, 1.0);
    vec3 sun_tint = mix(vec3(1.0, 0.46, 0.20), vec3(1.0, 0.88, 0.66), clamp(sun_d.y, 0.0, 1.0));
    col += sun_tint * pow(sdot, 9.0) * 0.14 * sun_vis;
    col += vec3(1.0, 0.60, 0.32) * pow(sdot, 2.5) * 0.07 * sun_vis * low_sun;
    col += vec3(0.52, 0.66, 1.0) * pow(mdot, 28.0) * 0.16 * moon_vis;

    // Estrellas procedurales: solo de noche, fuera de nubes y sobre el
    // horizonte. Parpadeo suave dependiente del tiempo.
    float night = clamp(SkyClouds.w, 0.0, 1.0);
    if (night > 0.02 && dir.y > 0.03) {
        vec2 sph = dir.xz / (abs(dir.y) + 0.28) * 46.0;
        vec2 cell = floor(sph);
        vec2 local = fract(sph) - 0.5;
        float rnd = hash21(cell);
        float twinkle = 0.62 + 0.38 * sin(SkyClouds.y * 2.1 + rnd * 43.0);
        float star = smoothstep(0.085, 0.0, length(local)) * step(0.955, rnd);
        float horizon_fade = smoothstep(0.03, 0.24, dir.y);
        col += vec3(0.82, 0.88, 1.0) * star * twinkle * night * horizon_fade * 0.85;
    }

    // Nubes procedurales sobre un plano infinito con perspectiva.
    float cloud_a = 0.0;
    if (dir.y > 0.012) {
        vec2 cp = dir.xz / (dir.y + 0.11) * 1.35;
        cp += vec2(SkyClouds.y * 0.018, SkyClouds.y * 0.008);
        float n = fbm(cp * 1.6) * 0.68 + fbm(cp * 4.2 + vec2(3.1, 7.4)) * 0.32;
        float cover = clamp(SkyClouds.x, 0.0, 1.0);
        float threshold = 0.80 - cover * 0.78;
        float dens = smoothstep(threshold, threshold + 0.14, n + 0.05);
        float fade = smoothstep(0.012, 0.14, dir.y);
        cloud_a = dens * fade;

        float sun_lit = pow(max(dot(dir, sun_d), 0.0), 2.0);
        vec3 day_cloud = mix(vec3(0.42, 0.50, 0.66), vec3(1.0, 0.985, 0.96), day);
        day_cloud = mix(
            day_cloud,
            vec3(1.0, 0.80, 0.54),
            low_sun * clamp(sun_vis, 0.0, 1.0) * 0.30);
        vec3 cloud_col = mix(vec3(0.045, 0.055, 0.085), day_cloud, day);
        cloud_col += vec3(1.0, 0.93, 0.80) * sun_lit * 0.32 * sun_vis;
        cloud_col += vec3(0.45, 0.58, 0.84) * pow(mdot, 2.0) * 0.08 * moon_vis;
        cloud_col = mix(
            cloud_col,
            vec3(0.28, 0.30, 0.34) * (0.45 + 0.55 * day),
            clamp(SkyClouds.z, 0.0, 1.0) * 0.72);
        cloud_col *= mix(1.0, 0.72, smoothstep(0.15, 0.85, dens));
        col = mix(col, cloud_col, cloud_a * 0.88);
    }

    // Bajo el horizonte se mantiene el tono de bruma del horizonte.
    if (dir.y < 0.0) {
        col = mix(col, horizon * 0.86, clamp(-dir.y * 3.5, 0.0, 0.75));
    }
    // Dithering determinista para evitar bandas del gradiente.
    float dither = (fract(sin(dot(uv, vec2(12.9898, 78.233))) * 43758.5453) - 0.5) / 255.0;
    gl_FragColor = vec4(clamp(col + dither, 0.0, 1.0), 1.0);
}"#;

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
                UniformDesc::new("WindParams", UniformType::Float4),
                UniformDesc::new("CloudParams", UniformType::Float4),
                UniformDesc::new("AtmoParams", UniformType::Float4),
            ],
        },
        images: vec!["Texture".to_string(), "CloudTex".to_string()],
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
            wind: v.normal.x,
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

/// Bloque de uniforms del cielo procedural (mismo orden que `SKY_FRAGMENT_SHADER`).
#[repr(C)]
struct SkyUniforms {
    sky_color: [f32; 4],
    sky_clouds: [f32; 4],
    sun_dir: [f32; 4],
    moon_dir: [f32; 4],
    cam_right: [f32; 4],
    cam_up: [f32; 4],
    cam_forward: [f32; 4],
}

/// Renderizador GPU estático del mundo (un pipeline + buffers por chunk),
/// más un pipeline opcional de cielo procedural para el preset Ultra.
pub struct WorldGpu {
    pipeline: Option<Pipeline>,
    chunks: Vec<ChunkGpu>,
    /// Se intentó crear el pipeline y falló (no se reintenta; fallback).
    failed: bool,
    /// Ya se intentó inicializar el pipeline.
    tried: bool,
    /// Pipeline/quad fullscreen del cielo procedural (Ultra).
    sky_pipeline: Option<Pipeline>,
    sky_vb: Option<BufferId>,
    sky_ib: Option<BufferId>,
    sky_tried: bool,
    /// Textura procedural 64×64 de sombras de nubes (Mejorado+).
    cloud_tex: Option<Texture2D>,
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
            sky_pipeline: None,
            sky_vb: None,
            sky_ib: None,
            sky_tried: false,
            cloud_tex: None,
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
        // Textura procedural de sombras de nubes (se crea una sola vez).
        if self.cloud_tex.is_none() {
            let pixels = cloud_shadow_pixels();
            let tex = Texture2D::from_rgba8(CLOUD_TEX_SIZE, CLOUD_TEX_SIZE, &pixels);
            tex.set_filter(FilterMode::Linear);
            {
                let gl = unsafe { macroquad::window::get_internal_gl() };
                gl.quad_context.texture_set_wrap(
                    tex.raw_miniquad_id(),
                    macroquad::miniquad::TextureWrap::Repeat,
                    macroquad::miniquad::TextureWrap::Repeat,
                );
            }
            self.cloud_tex = Some(tex);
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
                VertexAttribute::new("wind", VertexFormat::Float1),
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
        eprintln!("[gpu] mundo en VBO/IB estáticos (vértice 28 B, pipeline GLSL 100)");
        true
    }

    /// Crea (una sola vez) el pipeline y quad fullscreen del cielo
    /// procedural Ultra. Si falla se usa el color plano de fondo.
    fn init_sky_pipeline(&mut self) -> bool {
        if self.sky_pipeline.is_some() {
            return true;
        }
        if self.sky_tried {
            return false;
        }
        self.sky_tried = true;
        let gl = unsafe { macroquad::window::get_internal_gl() };
        let ctx = &mut *gl.quad_context;
        let meta = ShaderMeta {
            uniforms: UniformBlockLayout {
                uniforms: vec![
                    UniformDesc::new("SkyColor", UniformType::Float4),
                    UniformDesc::new("SkyClouds", UniformType::Float4),
                    UniformDesc::new("SunDir", UniformType::Float4),
                    UniformDesc::new("MoonDir", UniformType::Float4),
                    UniformDesc::new("CamRight", UniformType::Float4),
                    UniformDesc::new("CamUp", UniformType::Float4),
                    UniformDesc::new("CamForward", UniformType::Float4),
                ],
            },
            images: Vec::new(),
        };
        let shader = match ctx.new_shader(
            ShaderSource::Glsl {
                vertex: SKY_VERTEX_SHADER,
                fragment: SKY_FRAGMENT_SHADER,
            },
            meta,
        ) {
            Ok(s) => s,
            Err(e) => {
                eprintln!(
                    "[gpu] cielo procedural Ultra no disponible ({}); se usa el color plano",
                    e
                );
                return false;
            }
        };
        let pipeline = ctx.new_pipeline(
            &[BufferLayout::default()],
            &[VertexAttribute::new("position", VertexFormat::Float2)],
            shader,
            PipelineParams {
                color_blend: None,
                depth_write: false,
                depth_test: Comparison::Always,
                ..Default::default()
            },
        );
        let verts: [f32; 8] = [-1.0, -1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0];
        let idx: [u16; 6] = [0, 1, 2, 0, 2, 3];
        let vb = ctx.new_buffer(
            BufferType::VertexBuffer,
            BufferUsage::Immutable,
            BufferSource::slice(&verts),
        );
        let ib = ctx.new_buffer(
            BufferType::IndexBuffer,
            BufferUsage::Immutable,
            BufferSource::slice(&idx),
        );
        self.sky_pipeline = Some(pipeline);
        self.sky_vb = Some(vb);
        self.sky_ib = Some(ib);
        eprintln!("[gpu] cielo procedural Ultra activo (GLSL 100)");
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
        wind: WindSettings,
        cloud: CloudSettings,
        atmo: AtmoSettings,
        sky: Option<SkySettings>,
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
        let cloud_tex = self
            .cloud_tex
            .as_ref()
            .map(|t| t.raw_miniquad_id())
            .unwrap_or(atlas_tex);
        let uniforms = GpuUniforms {
            projection,
            model: Mat4::IDENTITY,
            camera_pos: [camera_pos.x, camera_pos.y, camera_pos.z, 0.0],
            fog_color: [fog.color[0], fog.color[1], fog.color[2], 1.0],
            fog_params: [fog.start, fog.end, fog.strength, 0.0],
            wind_params: [wind.time, wind.strength.max(0.0), 0.0, 0.0],
            cloud_params: [
                cloud.strength.max(0.0),
                cloud.time,
                cloud.scale.max(0.0001),
                cloud.storm.clamp(0.0, 1.0),
            ],
            atmo_params: [
                atmo.sun_dir[0],
                atmo.sun_dir[1],
                atmo.sun_dir[2],
                atmo.glow.max(0.0),
            ],
        };
        // `Bindings` reutilizado entre mallas (una sola asignación de Vec).
        let mut bindings: Option<Bindings> = None;
        let has_target = target.is_some();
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
        // Ultra: cielo procedural fullscreen dentro del mismo pase (sin
        // escribir profundidad; los chunks se dibujan encima). Si falla
        // el shader o no hay render target, queda el color plano ya limpio.
        if let (true, Some(sky)) = (has_target, sky) {
            if self.init_sky_pipeline() {
                if let (Some(sp), Some(svb), Some(sib)) =
                    (self.sky_pipeline, self.sky_vb, self.sky_ib)
                {
                    let su = SkyUniforms {
                        sky_color: [
                            sky.sky_color[0],
                            sky.sky_color[1],
                            sky.sky_color[2],
                            sky.day,
                        ],
                        sky_clouds: [sky.cloud_cover, sky.time, sky.storm, sky.night],
                        sun_dir: [
                            sky.sun_dir[0],
                            sky.sun_dir[1],
                            sky.sun_dir[2],
                            sky.sun_intensity,
                        ],
                        moon_dir: [
                            sky.moon_dir[0],
                            sky.moon_dir[1],
                            sky.moon_dir[2],
                            sky.moon_intensity,
                        ],
                        cam_right: [
                            sky.cam_right[0],
                            sky.cam_right[1],
                            sky.cam_right[2],
                            sky.tan_x,
                        ],
                        cam_up: [
                            sky.cam_up[0],
                            sky.cam_up[1],
                            sky.cam_up[2],
                            sky.tan_y,
                        ],
                        cam_forward: [sky.cam_forward[0], sky.cam_forward[1], sky.cam_forward[2], 0.0],
                    };
                    ctx.apply_pipeline(&sp);
                    ctx.apply_uniforms(UniformsSource::table(&su));
                    ctx.apply_bindings(&Bindings {
                        vertex_buffers: vec![svb],
                        index_buffer: sib,
                        images: Vec::new(),
                    });
                    ctx.draw(0, 6, 1);
                }
            }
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
                    images: vec![atlas_tex, cloud_tex],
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

    /// El vértice compacto ocupa 28 B (frente a 40 B del Vertex de macroquad)
    /// y el empaquetado preserva posición, UV, color RGBA8 y viento exactamente.
    #[test]
    fn pack_vertices_is_compact_and_lossless() {
        assert_eq!(GPU_VERTEX_BYTES, 28, "posición 12 + uv 8 + color 4 + viento 4");
        assert_eq!(std::mem::size_of::<Vertex>(), 40, "Vertex de macroquad");
        let c = Color::new(0.5, 0.25, 0.75, 1.0);
        let mut v0 = Vertex::new2(vec3(1.5, 2.0, -3.0), vec2(0.25, 0.75), c);
        v0.normal.x = 0.8;
        let src = vec![
            v0,
            Vertex::new2(vec3(4.0, 5.0, 6.0), vec2(0.1, 0.2), Color::new(1.0, 0.0, 0.0, 1.0)),
        ];
        let packed = pack_vertices(&src);
        assert_eq!(packed.len(), 2);
        assert_eq!(packed[0].position, [1.5, 2.0, -3.0]);
        assert_eq!(packed[0].uv, [0.25, 0.75]);
        assert_eq!(packed[0].color, src[0].color);
        assert_eq!(packed[0].wind, 0.8, "normal.x se empaqueta como viento");
        assert_eq!(packed[1].wind, 0.0, "bloques estáticos sin viento");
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
            "attribute float wind;",
            "uniform mat4 Model;",
            "uniform mat4 Projection;",
            "uniform vec4 CameraPos;",
            "uniform vec4 WindParams;",
            "if (WindParams.y > 0.0 && wind > 0.0)",
            "gl_Position = Projection * Model * vec4(pos, 1);",
            "color = color0 / 255.0;",
            "uv = texcoord;",
            "fog_dist = distance(pos, CameraPos.xyz);",
            "world_pos = position;",
            "view_vec = position - CameraPos.xyz;",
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
        assert!(f.contains("uniform sampler2D CloudTex;"));
        assert!(f.contains("uniform vec4 CloudParams;"));
        assert!(f.contains("uniform vec4 AtmoParams;"));
        assert!(f.contains("if (CloudParams.x > 0.0)"), "sombras de nubes opcionales");
        assert!(f.contains("texture2D(CloudTex, cuv).r"), "1 muestra de sombra de nube");
        assert!(f.contains("vec2 cuv = world_pos.xz * CloudParams.z"));
        assert!(f.contains("if (AtmoParams.w > 0.001)"), "dispersión direccional");
        assert!(f.contains("pow(toward, 5.0)"));
        assert!(
            f.contains("if (FogParams.z > 0.0)"),
            "la niebla debe poder desactivarse en Clásico"
        );
        let meta = shader_meta();
        let names: Vec<&str> = meta.uniforms.uniforms.iter().map(|u| u.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "Projection",
                "Model",
                "CameraPos",
                "FogColor",
                "FogParams",
                "WindParams",
                "CloudParams",
                "AtmoParams"
            ]
        );
        assert_eq!(
            meta.images,
            vec!["Texture".to_string(), "CloudTex".to_string()]
        );
        assert_eq!(
            std::mem::size_of::<GpuUniforms>(),
            2 * 64 + 6 * 16,
            "dos mat4 + seis vec4 en el bloque de uniforms"
        );
        let classic = FogSettings::default();
        assert_eq!(classic.strength, 0.0, "default sin niebla");
        assert_eq!(WindSettings::default().strength, 0.0, "default sin viento");
        assert_eq!(CloudSettings::default().strength, 0.0, "default sin nubes");
        assert_eq!(AtmoSettings::default().glow, 0.0, "default sin dispersión");
    }

    #[test]
    fn cloud_shadow_texture_is_tileable_and_varied() {
        let px = cloud_shadow_pixels();
        assert_eq!(px.len(), (CLOUD_TEX_SIZE as usize).pow(2) * 4);
        assert!(px.iter().skip(3).step_by(4).all(|&a| a == 255));
        let vals: Vec<u8> = px.iter().step_by(4).copied().collect();
        assert!(vals.iter().any(|&v| v < 40), "debe haber zonas despejadas");
        assert!(vals.iter().any(|&v| v > 180), "debe haber núcleos de nube");
        let avg = vals.iter().map(|&v| v as f32).sum::<f32>() / vals.len() as f32;
        assert!(avg > 30.0 && avg < 190.0, "cobertura razonable: {}", avg);
        let n = CLOUD_TEX_SIZE as usize;
        let row0: Vec<u8> = vals[..n].to_vec();
        let row_mid: Vec<u8> = vals[n * 16..n * 17].to_vec();
        assert!(row0 != row_mid, "el patrón debe variar entre filas");
        assert_eq!(px, cloud_shadow_pixels(), "determinista");
    }

    #[test]
    fn sky_shader_contract_and_uniform_layout() {
        assert!(SKY_VERTEX_SHADER.contains("attribute vec2 position;"));
        assert!(SKY_VERTEX_SHADER.contains("gl_Position = vec4(position, 0.0, 1.0);"));
        let f = SKY_FRAGMENT_SHADER;
        assert!(f.contains("#version 100"));
        assert!(f.contains("precision highp float;"), "fbm necesita precisión alta");
        for u in [
            "uniform vec4 SkyColor;",
            "uniform vec4 SkyClouds;",
            "uniform vec4 SunDir;",
            "uniform vec4 MoonDir;",
            "uniform vec4 CamRight;",
            "uniform vec4 CamUp;",
            "uniform vec4 CamForward;",
        ] {
            assert!(f.contains(u), "falta uniform de cielo: {}", u);
        }
        assert!(f.contains("for (int i = 0; i < 4; i++)"), "nubes fbm 4 octavas");
        assert!(f.contains("fbm(cp * 1.6)"), "nubes en perspectiva");
        assert!(f.contains("fbm(cp * 4.2"), "detalle de nubes");
        assert!(f.contains("SkyClouds.x"), "cobertura de nubes");
        assert!(f.contains("SkyClouds.w"), "estrellas solo de noche");
        assert!(f.contains("step(0.955, rnd)"), "estrellas procedurales");
        assert!(f.contains("pow(sdot, 9.0)"), "halo solar atmosférico");
        assert!(f.contains("pow(mdot, 28.0)"), "halo lunar");
        assert!(f.contains("gl_FragColor = vec4(clamp(col + dither"), "dithering");
        // El uniform block del cielo son 7 vec4 (112 B).
        assert_eq!(
            std::mem::size_of::<SkyUniforms>(),
            7 * 16,
            "siete vec4 en el bloque de cielo"
        );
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
