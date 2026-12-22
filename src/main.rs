//! Minecraft básico en Rust con macroquad.
//!
//! Mundo voxel generado proceduralmente con nombres de bloques originales
//! (Grass Block, Oak Planks, Diamond Ore, ...) y texturas pixel-art 16x16
//! generadas en el estilo clásico del juego (originales propias, sin assets
//! con derechos de autor de Mojang).
//!
//! Controles:
//!   - WASD: moverse | Ratón: mirar | Espacio: saltar
//!   - Click izquierdo MANTENIDO: minar bloque (Fase 6; el tiempo depende
//!     de la herramienta y el bloque — wiki Breaking) | Click derecho:
//!     colocar bloque (sobre una Crafting Table: abre la rejilla 3x3,
//!     Fase 5; sobre un Furnace: abre su GUI de fundición, Fase 7) o
//!     COMER si llevas comida en la mano (Fase 9; wiki Food)
//!   - 1-9 o rueda del ratón: seleccionar ranura (hotbar)
//!   - Q: soltar 1 objeto de la ranura seleccionada (Ctrl+Q: pila completa)
//!   - E: abrir/cerrar el inventario (Fase 4: drops + 36 ranuras +
//!     rejilla de fabricación 2x2, Fase 5)
//!   - F: activar/desactivar vuelo (creativo) | Shift: correr
//!   - Ctrl: agacharse (sigilo; en vuelo creativo: bajar) | M: silenciar audio
//!   - Creativo: inventario (E) con catálogo, categorías, búsqueda y pilas
//!     infinitas; clic central copia el bloque apuntado a la ranura.
//!   - Multijugador: menú principal → Multijugador (conectar a IP:puerto o
//!     crear servidor local y jugar; ver README y `src/net.rs`).
//!   - G: cambiar modo de juego (solo sesiones de testeo IA)
//!   - [ / ]: ajustar sensibilidad del ratón | Esc: menú de pausa
//!
//! Menús y persistencia: el juego arranca en el menú principal (Jugar ·
//! nuevo mundo / creativo / hardcore, Mundos guardados, Continuar,
//! Opciones, Salir); Esc abre el menú de pausa (volver, opciones, logros,
//! guardar mundo, guardar como..., guardar y salir, salir sin guardar).
//! Varios mundos con nombre se guardan en `mundos/*.mcworld` y el clásico
//! en `mundo.mcworld` (formato binario propio MCBS v28 con metadatos de
//! nombre/versión, trucos del modo 1 jugador y chunks dinámicos; escritura
//! atómica y copia `.bak`).
//! El Overworld genera chunks automáticamente al acercarse al borde de la
//! región inicial 192×192×256.
//!
//! Modos de automatización (juego 100% manejable por IA/CI):
//!   - MC_AI=1       Lee comandos por stdin (escribe 'help' en la consola)
//!                   y responde por stdout con líneas prefijadas "AI> ".
//!   - MC_AUTOTEST=1 Ejecuta un guion determinista con checks PASS/FAIL y
//!                   capturas PNG; código de salida 0 = todo pasa.
//!   - MC_SMOKE=1    Renderiza 60 frames y guarda smoke.png.
//!   - MC_ACHV_SCREEN=1 Abre el árbol de logros al arrancar (Fase 17D;
//!                   usar junto a MC_SMOKE para verificación visual).

mod achievements;
mod ai;
mod audio;
mod autotest;
mod biome;
mod blocks;
mod chest;
mod chunk_stream;
mod commands;
mod crafting;
/// Inventario creativo: catálogo, categorías, búsqueda y páginas.
mod creative;
mod culling;
mod difficulty;
mod furnace;
mod drops;
mod enchant;
mod food;
mod fluids;
mod fire;
mod graphics;
/// Fase 18C: pesca (wiki Fishing_Rod_2011) — máquina de estados del
/// bobber. Lógica pura; el acumulador de 20 Hz y los efectos viven en
/// main.rs (`tick_fishing` / `player_fish_step`).
mod fishing;
mod inventory;
mod inventory_ui;
mod items;
mod jukebox;
mod light;
mod menu;
mod meshing;
mod mobs;
/// Fase 12B: raíles y vagonetas (wiki Rail/Powered Rail/Detector Rail/
/// Minecart/Minecart with Furnace). Lógica pura + gestor de entidades.
mod minecarts;
mod nether;
mod particles;
mod noise;
mod player;
mod potions;
mod portal;
mod redstone;
mod save;
mod textures;
mod time;
mod tools;
mod world;
mod weather;
/// Renderizador GPU estático del mundo (VBO/IB por chunk, vértice
/// compacto, pipeline propio con fallback al camino macroquad).
mod world_gpu;
mod xp;

/// Red multijugador (biblioteca compartida con `minerust-servidor`).
pub use minerust::net;

use macroquad::prelude::*;
use std::io::Write;

use crate::ai::AiCtx;
use crate::drops::DropManager;
use crate::food::FoodState;
use crate::graphics::GraphicsQuality;
use crate::inventory::{Inventory, Slot};
use crate::meshing::{mesh_chunk, mesh_fluids};
// Fase 12B (wiki Minecart): tipos de la física de vagonetas.
use crate::minecarts::{CartKind, CART_HALF, CART_HEIGHT, FUEL_TICKS_PER_COAL};
use crate::player::{
    mouse_delta_px, GameMode, Player, RayHit, HALF_WIDTH, HEIGHT, MAX_HEALTH,
};
use crate::textures::{
    build_armor_texture, build_atlas, build_hearts_texture, build_hearts_texture_gold,
    build_hunger_texture,
    build_item_icons_texture, update_fire_tile, update_fluid_tile, update_portal_tile,
};
use crate::time::TimeState;
use crate::world::{Dim, World};

/// Fase 14A (wiki The End): luz de cielo interna CONSTANTE del End —
/// "starless" y de luz tenue que no cambia con el ciclo día/noche
/// (allí el reloj del mundo no tiene efecto visual: la isla vive en
/// penumbra permanente salvo las fuentes de bloque).
pub const END_AMBIENT_SKY: u8 = 6;

/// Distancia (en bloques) a la que se dibujan el Sol, la Luna y las
/// estrellas (billboards; por debajo de `z_far` = 600).
const CELESTIAL_DIST: f32 = 350.0;
/// Chunks remallados por frame cuando cambia la luz de cielo interna
/// (Fase 8): el recálculo progresivo evita un tirón de ~144 mallas de golpe.
const RELIGHT_CHUNKS_PER_FRAME: usize = 6;

/// Duración de la animación de golpeo del brazo en primera persona
/// (segundos) (bug #1; MC 1.0: el brazo se mueve con CADA interacción —
/// minado, ataque a mobs, clic derecho). Manteniendo el clic izquierdo
/// para minar, el golpeo se repite en bucle.
const SWING_DUR: f32 = 0.26;
/// Amplitud máxima del golpeo (radianes): rotación del brazo alrededor
/// del eje derecho de la vista (la punta sube y vuelve en curva senoidal).
const SWING_AMP: f32 = 1.05;

/// Ítems no-bloque en la mano (armas, herramientas, comida…): sprite 2D
/// grande DELANTE del brazo (antes era un quad de 0.36 pegado al extremo
/// del puño que el brazo tapaba casi entero → se veían «enanos»).
/// `HAND_ITEM_HALF`: medio lado del quad en bloques (0.48 de alto total).
/// `HAND_ITEM_ROLL`: giro del sprite alrededor del eje de la vista
/// (radianes; positivo = la parte superior se inclina a la izquierda,
/// postura de arma empuñada). `HAND_ITEM_DEPTH`/`RIGHT`/`DOWN`: centro
/// respecto al hombro sobre los ejes del brazo (d = adelante del brazo,
/// v = arriba perpendicular, s = derecha).
const HAND_ITEM_HALF: f32 = 0.24;
const HAND_ITEM_ROLL: f32 = 0.32;
const HAND_ITEM_DEPTH: f32 = 0.64;
const HAND_ITEM_UP: f32 = 0.08;
const HAND_ITEM_RIGHT: f32 = 0.02;
/// Herramientas/armas en la mano con MODELO 3D (pedido del usuario,
/// 17-dic-2026): el modelo se construye en unidades del sprite y se
/// acerca a la cámara a la mitad de su profundidad (misma proyección en
/// pantalla, profundidad ~0.47 frente a ~0.94 del sprite): queda por
/// delante del brazo con el depth-test normal del material «cutout» y se
/// ve en 3D de verdad (antes era un quad 2D con depth Always).
const HAND_TOOL_SCALE: f32 = 0.5;
/// Color de la madera de los mangos (modelo 3D de herramientas).
const HAND_TOOL_WOOD: [f32; 3] = [0.50, 0.34, 0.17];

/// Teclas numéricas 1..9 para la hotbar.
pub const NUM_KEYS: [KeyCode; 9] = [
    KeyCode::Key1,
    KeyCode::Key2,
    KeyCode::Key3,
    KeyCode::Key4,
    KeyCode::Key5,
    KeyCode::Key6,
    KeyCode::Key7,
    KeyCode::Key8,
    KeyCode::Key9,
];

/// Corrección B7: fotogramas por segundo objetivo del bucle principal.
/// Antes no había límite efectivo (XWayland ignoraba el vsync): ~205 FPS
/// y ~63 % de un núcleo incluso con el inventario abierto.
pub const TARGET_FPS: f64 = 60.0;

/// Corrección B7: tiempo que debe dormir el hilo tras un fotograma que
/// tardó `elapsed` segundos, para no superar [`TARGET_FPS`]. Si el
/// fotograma ya tardó más que el periodo objetivo (p. ej. render por
/// software), devuelve 0 (no se duerme nada).
pub fn frame_sleep_secs(elapsed: f64) -> f64 {
    frame_sleep_secs_for(elapsed, TARGET_FPS as u32)
}

/// Igual que [`frame_sleep_secs`] pero con un límite de FPS configurable
/// desde Opciones (30/60/120). `fps_limit == 0` = ilimitado (no duerme).
pub fn frame_sleep_secs_for(elapsed: f64, fps_limit: u32) -> f64 {
    if fps_limit == 0 {
        return 0.0;
    }
    let target = 1.0 / fps_limit as f64;
    if elapsed < target {
        target - elapsed
    } else {
        0.0
    }
}

/// Shader del material «cutout» del mundo: copia exacta del shader por
/// defecto de macroquad (`quad_gl::shader`) al que se le añade el
/// alpha-test (`discard`) en el fragment shader.
pub const CUTOUT_VERTEX_SHADER: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;

varying lowp vec2 uv;
varying lowp vec4 color;

uniform mat4 Model;
uniform mat4 Projection;

void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    color = color0 / 255.0;
    uv = texcoord;
}"#;

/// Fragment shader «cutout»: descarta los texels semitransparentes/
/// transparentes (alfa < 0.5) ANTES de escribir color o profundidad —
/// el equivalente al alpha test de Minecraft 1.0. Así los huecos de las
/// texturas con transparencia (flores, hierba alta, cultivos, fuego,
/// setas, barras de hierro, escaleras, spawner, cristal…) no escriben
/// en el z-buffer ni tapan la geometría que se dibuja después.
pub const CUTOUT_FRAGMENT_SHADER: &str = r#"#version 100
precision mediump float;
varying lowp vec4 color;
varying lowp vec2 uv;

uniform sampler2D Texture;

void main() {
    lowp vec4 t = texture2D(Texture, uv);
    if (t.a < 0.5) discard;
    gl_FragColor = color * t;
}"#;

/// Construye el material «cutout» del mundo (mismos parámetros de
/// pipeline que el material por defecto de macroquad en 3D: blend alfa
/// SourceAlpha/OneMinusSourceAlpha, depth test LessOrEqual y depth
/// write activo, sin culling — igual que el pipeline por defecto).
/// El alpha-test del fragment shader evita que los texels transparentes
/// escriban profundidad. Devuelve `None` si el driver no compila el
/// shader (el llamador cae al material por defecto en vez de tumbar el
/// juego — PCs antiguos / drivers raros).
pub fn build_cutout_material() -> Option<Material> {
    use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation};
    match load_material(
        ShaderSource::Glsl {
            vertex: CUTOUT_VERTEX_SHADER,
            fragment: CUTOUT_FRAGMENT_SHADER,
        },
        MaterialParams {
            pipeline_params: PipelineParams {
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Value(BlendValue::SourceAlpha),
                    BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                )),
                depth_write: true,
                depth_test: Comparison::LessOrEqual,
                ..Default::default()
            },
            ..Default::default()
        },
    ) {
        Ok(m) => Some(m),
        Err(e) => {
            eprintln!(
                "[gpu] material cutout no disponible ({}); se usa el material por defecto",
                e
            );
            None
        }
    }
}

/// Material del sprite del ítem en la mano: mismos shaders «cutout» que
/// el mundo, con depth test SIEMPRE y sin escribir profundidad. Así el
/// arma se ve completa por delante del brazo (que en primera persona es
/// un prisma enorme y tapaba su parte inferior) y no interfiere con el
/// contorno/grietas que se pintan después. `None` si el shader falla.
pub fn build_hand_item_material() -> Option<Material> {
    use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation};
    match load_material(
        ShaderSource::Glsl {
            vertex: CUTOUT_VERTEX_SHADER,
            fragment: CUTOUT_FRAGMENT_SHADER,
        },
        MaterialParams {
            pipeline_params: PipelineParams {
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::Value(BlendValue::SourceAlpha),
                    BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                )),
                depth_write: false,
                depth_test: Comparison::Always,
                ..Default::default()
            },
            ..Default::default()
        },
    ) {
        Ok(m) => Some(m),
        Err(e) => {
            eprintln!(
                "[gpu] material del ítem en la mano no disponible ({}); se usa el material por defecto",
                e
            );
            None
        }
    }
}

/// Vertex shader 2D estándar de macroquad para los pases de postproceso
/// (misma convención posición/UV/color que el material por defecto). Se usa
/// con `gl_use_material` al dibujar el render target del mundo en pantalla.
pub const POSTPROCESS_VERTEX_SHADER: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;

varying mediump vec2 uv;
varying lowp vec4 color;

uniform mat4 Model;
uniform mat4 Projection;

void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    uv = texcoord;
    color = color0 / 255.0;
}"#;

/// Fragment shader 2D de postproceso «Mejorado» (Fases 1 + 2, GLSL 100):
/// FXAA, bloom suave de un anillo, gradación de color, viñeta, agua con
/// ondulación y efectos de daño/fuego/salud baja en pantalla. Solo se aplica
/// al mundo 3D (render target), nunca al HUD ni a los menús.
pub const POSTPROCESS_FRAGMENT_SHADER: &str = r#"#version 100
precision mediump float;
varying mediump vec2 uv;
varying lowp vec4 color;

uniform sampler2D Texture;
uniform vec4 GradeTint;
uniform vec4 GradeAdjust;
uniform vec4 WaterColor;
uniform vec4 FxParams;
uniform vec4 BloomParams;
uniform vec4 DetailParams;
uniform vec4 ScreenFx;
uniform vec4 TexelSize;
uniform vec4 SunParams;
uniform vec4 UltraParams;

float luma(vec3 c) {
    return dot(c, vec3(0.299, 0.587, 0.114));
}

vec3 brightAt(vec2 p) {
    vec3 s = texture2D(Texture, p).rgb * color.rgb;
    return max(s - vec3(BloomParams.x), vec3(0.0));
}

void main() {
    mediump vec2 p = uv;
    lowp float wobble = FxParams.y;
    p.x += sin(uv.y * 22.0 + FxParams.x * 2.7) * 0.0018 * wobble;
    p.y += cos(uv.x * 19.0 + FxParams.x * 2.1) * 0.0018 * wobble;
    mediump vec2 ts = TexelSize.xy;
    vec3 center = texture2D(Texture, p).rgb * color.rgb;
    vec3 scene = center;

    // Fase 2: FXAA 3.11 simplificado (8 muestras, solo si BloomParams.w > 0).
    if (BloomParams.w > 0.0) {
        vec3 nw = texture2D(Texture, p + vec2(-1.0, -1.0) * ts).rgb * color.rgb;
        vec3 ne = texture2D(Texture, p + vec2( 1.0, -1.0) * ts).rgb * color.rgb;
        vec3 sw = texture2D(Texture, p + vec2(-1.0,  1.0) * ts).rgb * color.rgb;
        vec3 se = texture2D(Texture, p + vec2( 1.0,  1.0) * ts).rgb * color.rgb;
        float lM = luma(center);
        float lNW = luma(nw);
        float lNE = luma(ne);
        float lSW = luma(sw);
        float lSE = luma(se);
        float lMin = min(lM, min(min(lNW, lNE), min(lSW, lSE)));
        float lMax = max(lM, max(max(lNW, lNE), max(lSW, lSE)));
        if (lMax - lMin > max(0.0312, lMax * 0.125)) {
            vec2 dir = vec2(-((lNW + lNE) - (lSW + lSE)),
                             ((lNW + lSW) - (lNE + lSE)));
            float dirReduce = max((lNW + lNE + lSW + lSE) * 0.25 * 0.125, 0.0078125);
            float rcpDirMin = 1.0 / (min(abs(dir.x), abs(dir.y)) + dirReduce);
            dir = clamp(dir * rcpDirMin, vec2(-8.0), vec2(8.0)) * ts;
            vec3 a = 0.5 * (
                texture2D(Texture, p + dir * (1.0 / 3.0 - 0.5)).rgb * color.rgb
                + texture2D(Texture, p + dir * (2.0 / 3.0 - 0.5)).rgb * color.rgb);
            vec3 b = a * 0.5 + 0.25 * (
                texture2D(Texture, p + dir * -0.5).rgb * color.rgb
                + texture2D(Texture, p + dir * 0.5).rgb * color.rgb);
            float lB = luma(b);
            scene = (lB < lMin || lB > lMax) ? a : b;
        }
    }

    // Fase 2: bloom suave (8 muestras en un anillo, umbral de brillo).
    if (BloomParams.y > 0.0) {
        vec2 r = ts * BloomParams.z;
        vec3 bloom = brightAt(p + vec2(r.x, 0.0))
            + brightAt(p - vec2(r.x, 0.0))
            + brightAt(p + vec2(0.0, r.y))
            + brightAt(p - vec2(0.0, r.y))
            + brightAt(p + vec2(0.7 * r.x, 0.7 * r.y))
            + brightAt(p + vec2(-0.7 * r.x, 0.7 * r.y))
            + brightAt(p + vec2(0.7 * r.x, -0.7 * r.y))
            + brightAt(p - vec2(0.7 * r.x, 0.7 * r.y));
        scene += (bloom / 8.0) * BloomParams.y;
    }

    vec3 c = scene;
    float l = luma(c);
    c = mix(vec3(l), c, GradeAdjust.x);
    c = (c - vec3(0.5)) * GradeAdjust.y + vec3(0.5);
    c *= GradeAdjust.z;
    c *= mix(vec3(1.0), GradeTint.rgb, GradeTint.w);
    c = mix(c, WaterColor.rgb, WaterColor.a);

    mediump vec2 q = (uv - vec2(0.5)) * vec2(2.0);
    float d = length(q);
    float vig = 1.0 - smoothstep(0.55, 1.35, d);
    c *= mix(1.0, vig, GradeAdjust.w);

    // Fase 2: daño/fuego/salud baja (viñeta roja/naranja animada).
    float edge = smoothstep(0.35, 1.35, d);
    float pulse = 0.65 + 0.35 * sin(FxParams.x * 6.0);
    float burnPulse = 0.65 + 0.35 * sin(FxParams.x * 11.0);
    float dmg = clamp(ScreenFx.x + ScreenFx.z * pulse, 0.0, 1.0);
    float burn = clamp(ScreenFx.y * burnPulse, 0.0, 1.0);
    c = mix(c, vec3(0.85, 0.04, 0.03), edge * dmg * 0.55);
    c = mix(c, vec3(1.0, 0.42, 0.06), edge * burn * 0.45);

    gl_FragColor = vec4(clamp(c, 0.0, 1.0), 1.0);
}"#;

/// Fragment shader 2D de postproceso «Alto/Ultra» (Fases 1–5, GLSL 100):
/// FXAA, bloom multi-pase (muestreado como `BloomTex`), nitidez unsharp,
/// mapeo tonal fílmico, gradación, agua con mayor ondulación, distorsión
/// térmica al arder, viñeta, daño/fuego, grano de película determinista y
/// halo solar/lunar con destello anamórfico y halos de lente. Con
/// `UltraParams.x = 1` (preset Ultra) añade motion blur de cámara,
/// aberración cromática, rayos desde el bloom, cáusticas y split-tone.
pub const POSTPROCESS_HIGH_FRAGMENT_SHADER: &str = r#"#version 100
precision mediump float;
varying mediump vec2 uv;
varying lowp vec4 color;

uniform sampler2D Texture;
uniform sampler2D BloomTex;
uniform vec4 GradeTint;
uniform vec4 GradeAdjust;
uniform vec4 WaterColor;
uniform vec4 FxParams;
uniform vec4 BloomParams;
uniform vec4 DetailParams;
uniform vec4 ScreenFx;
uniform vec4 TexelSize;
uniform vec4 SunParams;
uniform vec4 UltraParams;

float luma(vec3 c) {
    return dot(c, vec3(0.299, 0.587, 0.114));
}

vec3 baseCol(vec2 p) {
    return texture2D(Texture, p).rgb * color.rgb;
}

vec3 toneMap(vec3 x) {
    vec3 a = x * (2.51 * x + 0.03);
    vec3 b = x * (2.43 * x + 0.59) + 0.14;
    return clamp(a / b, 0.0, 1.0);
}

float ghostMask(vec2 p, vec2 center, float radius, float aspect) {
    float d = length((p - center) * vec2(aspect, 1.0));
    return 1.0 - smoothstep(0.0, radius, d);
}

void main() {
    mediump vec2 p = uv;
    lowp float wobble = FxParams.y;
    p.x += sin(uv.y * 22.0 + FxParams.x * 2.7) * 0.0018 * wobble;
    p.y += cos(uv.x * 19.0 + FxParams.x * 2.1) * 0.0018 * wobble;
    // Fase 3: distorsión térmica sutil al arder.
    float heat = ScreenFx.y;
    p.x += sin(uv.y * 70.0 + FxParams.x * 13.0) * 0.0012 * heat;
    p.y += cos(uv.x * 60.0 + FxParams.x * 11.0) * 0.0008 * heat;
    mediump vec2 ts = TexelSize.xy;
    // Ultra (Fase 5): motion blur de cámara (5 muestras a lo largo del
    // vector de giro) y aberración cromática radial (canales R/B
    // desplazados hacia los bordes). En Alto puro UltraParams.x = 0 y se
    // toma una sola muestra, idéntica a antes.
    vec3 center;
    if (UltraParams.x > 0.5) {
        vec2 mb = UltraParams.zw;
        if (dot(mb, mb) > 0.00000036) {
            center = baseCol(p - mb * 0.5)
                + baseCol(p - mb * 0.25)
                + baseCol(p)
                + baseCol(p + mb * 0.25)
                + baseCol(p + mb * 0.5);
            center *= 0.2;
        } else {
            center = baseCol(p);
        }
        if (UltraParams.y > 0.0) {
            vec2 qca = (uv - vec2(0.5)) * vec2(2.0);
            float qlen = clamp(dot(qca, qca), 0.0, 1.4);
            vec2 ca = (uv - vec2(0.5)) * UltraParams.y * (0.35 + 0.65 * qlen);
            center.r = baseCol(p + ca).r;
            center.b = baseCol(p - ca).b;
        }
    } else {
        center = baseCol(p);
    }
    vec3 scene = center;

    // FXAA 3.11 simplificado (8 muestras).
    if (BloomParams.w > 0.0) {
        vec3 nw = texture2D(Texture, p + vec2(-1.0, -1.0) * ts).rgb * color.rgb;
        vec3 ne = texture2D(Texture, p + vec2( 1.0, -1.0) * ts).rgb * color.rgb;
        vec3 sw = texture2D(Texture, p + vec2(-1.0,  1.0) * ts).rgb * color.rgb;
        vec3 se = texture2D(Texture, p + vec2( 1.0,  1.0) * ts).rgb * color.rgb;
        float lM = luma(center);
        float lNW = luma(nw);
        float lNE = luma(ne);
        float lSW = luma(sw);
        float lSE = luma(se);
        float lMin = min(lM, min(min(lNW, lNE), min(lSW, lSE)));
        float lMax = max(lM, max(max(lNW, lNE), max(lSW, lSE)));
        if (lMax - lMin > max(0.0312, lMax * 0.125)) {
            vec2 dir = vec2(-((lNW + lNE) - (lSW + lSE)),
                             ((lNW + lSW) - (lNE + lSE)));
            float dirReduce = max((lNW + lNE + lSW + lSE) * 0.25 * 0.125, 0.0078125);
            float rcpDirMin = 1.0 / (min(abs(dir.x), abs(dir.y)) + dirReduce);
            dir = clamp(dir * rcpDirMin, vec2(-8.0), vec2(8.0)) * ts;
            vec3 a = 0.5 * (
                texture2D(Texture, p + dir * (1.0 / 3.0 - 0.5)).rgb * color.rgb
                + texture2D(Texture, p + dir * (2.0 / 3.0 - 0.5)).rgb * color.rgb);
            vec3 b = a * 0.5 + 0.25 * (
                texture2D(Texture, p + dir * -0.5).rgb * color.rgb
                + texture2D(Texture, p + dir * 0.5).rgb * color.rgb);
            float lB = luma(b);
            scene = (lB < lMin || lB > lMax) ? a : b;
        }
    }

    // Fase 3: nitidez adaptativa (unsharp mask de 4 vecinos).
    if (DetailParams.x > 0.0) {
        vec3 nb = 0.25 * (
            texture2D(Texture, p + vec2(ts.x, 0.0)).rgb * color.rgb
            + texture2D(Texture, p - vec2(ts.x, 0.0)).rgb * color.rgb
            + texture2D(Texture, p + vec2(0.0, ts.y)).rgb * color.rgb
            + texture2D(Texture, p - vec2(0.0, ts.y)).rgb * color.rgb);
        scene = max(scene + (scene - nb) * DetailParams.x, vec3(0.0));
    }

    // Fase 3: bloom multi-pase (prefiltro + blur separable en cuarto de
    // resolución, ver `run_bloom_chain`) muestreado con filtro lineal.
    scene += texture2D(BloomTex, uv).rgb * BloomParams.y;

    // Ultra (Fase 5): rayos crepusculares suaves reutilizando el bloom ya
    // difuminado en cuarto de resolución (sin cuadrados fantasma): 8
    // muestras radiales desde el píxel hacia el Sol/Luna. Solo aportan los
    // brillos extraídos por el bloom, así que los haces salen del astro y
    // de fuentes muy brillantes.
    if (UltraParams.x > 0.5 && SunParams.z > 0.001) {
        vec2 to_sun = SunParams.xy - uv;
        vec3 shafts = vec3(0.0);
        shafts += texture2D(BloomTex, uv + to_sun * 0.125).rgb;
        shafts += texture2D(BloomTex, uv + to_sun * 0.250).rgb;
        shafts += texture2D(BloomTex, uv + to_sun * 0.375).rgb;
        shafts += texture2D(BloomTex, uv + to_sun * 0.500).rgb;
        shafts += texture2D(BloomTex, uv + to_sun * 0.625).rgb;
        shafts += texture2D(BloomTex, uv + to_sun * 0.750).rgb;
        shafts += texture2D(BloomTex, uv + to_sun * 0.875).rgb;
        shafts += texture2D(BloomTex, SunParams.xy).rgb;
        shafts *= 0.125;
        scene += shafts * vec3(1.0, 0.89, 0.70) * 0.60 * SunParams.z;
    }

    // Fase 4 (Alto): halo solar/lunar, destello anamórfico y halos de
    // lente. Todo procedural (sin texturas extra): da un acabado óptico
    // claramente distinto al mirar al cielo sin los artefactos de muestreo
    // de los rayos por píxel sobre un sol cuadrado.
    if (SunParams.z > 0.001) {
        float sun_aspect = TexelSize.z;
        vec2 sp = (uv - SunParams.xy) * vec2(sun_aspect, 1.0);
        float sd = length(sp);
        vec3 sun_col = vec3(1.0, 0.86, 0.62);
        float glow = exp(-sd * 18.0) * 0.25 + exp(-sd * 5.5) * 0.06;
        float streak = exp(-abs(sp.y) * 90.0) * exp(-abs(sp.x) * 4.5) * 0.16;
        scene += sun_col * (glow + streak) * SunParams.z;
        // Halos de lente a lo largo de la línea Sol → centro de pantalla.
        vec2 axis = vec2(0.5) - SunParams.xy;
        scene += vec3(1.0, 0.58, 0.32)
            * ghostMask(uv, SunParams.xy + axis * 0.38, 0.030, sun_aspect)
            * 0.10 * SunParams.z;
        scene += vec3(0.45, 0.82, 1.0)
            * ghostMask(uv, SunParams.xy + axis * 0.72, 0.042, sun_aspect)
            * 0.065 * SunParams.z;
        scene += vec3(0.86, 0.52, 1.0)
            * ghostMask(uv, SunParams.xy + axis * 1.18, 0.060, sun_aspect)
            * 0.070 * SunParams.z;
        scene += vec3(1.0, 0.78, 0.45)
            * ghostMask(uv, SunParams.xy + axis * 1.58, 0.032, sun_aspect)
            * 0.055 * SunParams.z;
    }

    vec3 c = scene;
    float l = luma(c);
    c = mix(vec3(l), c, GradeAdjust.x);
    c = (c - vec3(0.5)) * GradeAdjust.y + vec3(0.5);
    c *= GradeAdjust.z;
    c *= mix(vec3(1.0), GradeTint.rgb, GradeTint.w);
    // Fase 3: mapeo tonal fílmico (ACES aproximado) mezclado con la imagen.
    c = mix(c, toneMap(c * 1.02), clamp(DetailParams.y, 0.0, 1.0));
    c = mix(c, WaterColor.rgb, WaterColor.a);
    // Ultra (Fase 5): cáusticas procedurales bajo el agua.
    if (UltraParams.x > 0.5 && WaterColor.a > 0.05) {
        vec2 wuv = uv * vec2(9.0, 5.0) + vec2(FxParams.x * 0.22, -FxParams.x * 0.15);
        float ca = sin(wuv.x + sin(wuv.y * 1.7 + FxParams.x * 0.5) * 1.1)
            * sin(wuv.y * 1.3 + sin(wuv.x * 1.2 - FxParams.x * 0.4));
        c *= 1.0 + ca * 0.07 * clamp(WaterColor.a * 2.2, 0.0, 1.0);
    }
    // Ultra (Fase 5): gradación cinematográfica suave (sombras frías,
    // luces cálidas) solo en este preset.
    if (UltraParams.x > 0.5) {
        float tl = luma(c);
        vec3 cool = c * vec3(0.94, 1.0, 1.07);
        vec3 warm = c * vec3(1.06, 1.01, 0.94);
        c = mix(cool, warm, smoothstep(0.15, 0.80, tl));
    }

    mediump vec2 q = (uv - vec2(0.5)) * vec2(2.0);
    float d = length(q);
    float vig = 1.0 - smoothstep(0.55, 1.35, d);
    c *= mix(1.0, vig, GradeAdjust.w);

    // Daño/fuego/salud baja (viñeta animada) + calor bajo el agua.
    float edge = smoothstep(0.35, 1.35, d);
    float pulse = 0.65 + 0.35 * sin(FxParams.x * 6.0);
    float burnPulse = 0.65 + 0.35 * sin(FxParams.x * 11.0);
    float dmg = clamp(ScreenFx.x + ScreenFx.z * pulse, 0.0, 1.0);
    float burn = clamp(ScreenFx.y * burnPulse, 0.0, 1.0);
    c = mix(c, vec3(0.85, 0.04, 0.03), edge * dmg * 0.60);
    c = mix(c, vec3(1.0, 0.42, 0.06), edge * burn * 0.50);

    // Fase 3: grano de película determinista (ANIMADO por tiempo del shader).
    float grain = fract(sin(dot(uv * vec2(12.9898, 78.233) + vec2(FxParams.x * 1.37),
                                vec2(12.9898, 78.233))) * 43758.5453);
    c += vec3(grain - 0.5) * DetailParams.z;

    gl_FragColor = vec4(clamp(c, 0.0, 1.0), 1.0);
}"#;

/// Nombres/orden de los uniforms `vec4` de los materiales de postproceso;
/// deben coincidir con `MaterialParams::uniforms` y ambos shaders.
pub const POSTPROCESS_UNIFORMS: [&str; 10] = [
    "GradeTint",
    "GradeAdjust",
    "WaterColor",
    "FxParams",
    "BloomParams",
    "DetailParams",
    "ScreenFx",
    "TexelSize",
    "SunParams",
    "UltraParams",
];

/// Construye el material 2D de postproceso: `high = false` → «Mejorado»
/// (Fase 2); `high = true` → «Alto» (Fase 3). Devuelve `None` si el driver
/// no compila el shader: el llamador usa el fallback que corresponda.
pub fn build_postprocess_material(high: bool) -> Option<Material> {
    use macroquad::miniquad::{
        BlendFactor, BlendState, BlendValue, Equation, UniformDesc, UniformType,
    };
    let params = MaterialParams {
        pipeline_params: PipelineParams {
            color_blend: Some(BlendState::new(
                Equation::Add,
                BlendFactor::Value(BlendValue::SourceAlpha),
                BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
            )),
            depth_write: false,
            depth_test: Comparison::Always,
            ..Default::default()
        },
        uniforms: POSTPROCESS_UNIFORMS
            .iter()
            .map(|name| UniformDesc::new(name, UniformType::Float4))
            .collect(),
        textures: if high {
            vec!["BloomTex".to_string()]
        } else {
            Vec::new()
        },
        ..Default::default()
    };
    let (fragment, label) = if high {
        (POSTPROCESS_HIGH_FRAGMENT_SHADER, "Alto")
    } else {
        (POSTPROCESS_FRAGMENT_SHADER, "Mejorado")
    };
    match load_material(
        ShaderSource::Glsl {
            vertex: POSTPROCESS_VERTEX_SHADER,
            fragment,
        },
        params,
    ) {
        Ok(m) => Some(m),
        Err(e) => {
            eprintln!(
                "[gpu] postproceso {} no disponible ({}); se usa el fallback clásico",
                label, e
            );
            None
        }
    }
}

/// Bloom dedicado del preset Alto (Fase 3): pase de extracción de brillos
/// sobre el render target del mundo → cuarto de resolución. El umbral y la
/// fuerza salen de `BloomParams` (umbral, fuerza, radio, fxaa).
pub const BLOOM_BRIGHT_FRAGMENT_SHADER: &str = r#"#version 100
precision mediump float;
varying mediump vec2 uv;
varying lowp vec4 color;

uniform sampler2D Texture;
uniform vec4 BloomParams;

void main() {
    vec3 c = texture2D(Texture, uv).rgb * color.rgb;
    float l = dot(c, vec3(0.299, 0.587, 0.114));
    float k = clamp((l - BloomParams.x) / max(1.0 - BloomParams.x, 0.001), 0.0, 1.0);
    gl_FragColor = vec4(c * k * k, 1.0);
}"#;

/// Blur gaussiano separable (5 muestras) del bloom Alto. `BlurDir` = paso
/// en UV (horizontal o vertical) escalado al tamaño del render target.
pub const BLOOM_BLUR_FRAGMENT_SHADER: &str = r#"#version 100
precision mediump float;
varying mediump vec2 uv;
varying lowp vec4 color;

uniform sampler2D Texture;
uniform vec4 BlurDir;

void main() {
    vec3 c = texture2D(Texture, uv).rgb * 0.227027;
    c += (texture2D(Texture, uv + BlurDir.xy).rgb
        + texture2D(Texture, uv - BlurDir.xy).rgb) * 0.316216;
    c += (texture2D(Texture, uv + BlurDir.xy * 1.75).rgb
        + texture2D(Texture, uv - BlurDir.xy * 1.75).rgb) * 0.070270;
    gl_FragColor = vec4(c * color.rgb, 1.0);
}"#;

/// Construye el material 2D del bloom (extracción de brillo o blur).
pub fn build_bloom_material(bright: bool) -> Option<Material> {
    use macroquad::miniquad::{
        BlendFactor, BlendState, BlendValue, Equation, UniformDesc, UniformType,
    };
    let (fragment, uniform_name, label) = if bright {
        (BLOOM_BRIGHT_FRAGMENT_SHADER, "BloomParams", "extracción")
    } else {
        (BLOOM_BLUR_FRAGMENT_SHADER, "BlurDir", "blur")
    };
    let params = MaterialParams {
        pipeline_params: PipelineParams {
            color_blend: Some(BlendState::new(
                Equation::Add,
                BlendFactor::Value(BlendValue::SourceAlpha),
                BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
            )),
            depth_write: false,
            depth_test: Comparison::Always,
            ..Default::default()
        },
        uniforms: vec![UniformDesc::new(uniform_name, UniformType::Float4)],
        ..Default::default()
    };
    match load_material(
        ShaderSource::Glsl {
            vertex: POSTPROCESS_VERTEX_SHADER,
            fragment,
        },
        params,
    ) {
        Ok(m) => Some(m),
        Err(e) => {
            eprintln!(
                "[gpu] bloom {} no disponible ({}); Alto usará Mejorado",
                label, e
            );
            None
        }
    }
}

/// Dibuja `tex` a pantalla completa en `target` con un material 2D y los
/// uniforms indicados. Usa Camera2D con `flip_y: true` para conservar la
/// orientación del render target (misma convención que el postproceso).
fn draw_fullscreen_material_to(
    tex: &Texture2D,
    mat: &Material,
    target: &RenderTarget,
    w: u32,
    h: u32,
    uniforms: &[(&str, [f32; 4])],
) {
    for (name, val) in uniforms {
        mat.set_uniform(*name, *val);
    }
    let mut cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, w as f32, h as f32));
    cam.render_target = Some(target.clone());
    set_camera(&cam);
    clear_background(Color::new(0.0, 0.0, 0.0, 1.0));
    gl_use_material(mat);
    draw_texture_ex(
        tex,
        0.0,
        0.0,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(w as f32, h as f32)),
            flip_y: true,
            ..Default::default()
        },
    );
    gl_use_default_material();
    set_default_camera();
}

fn window_conf() -> macroquad::conf::Conf {
    let mut conf = macroquad::conf::Conf::default();
    conf.miniquad_conf.window_title = "Minecraft básico — Rust + macroquad".to_string();
    conf.miniquad_conf.window_width = 1280;
    conf.miniquad_conf.window_height = 720;
    // Corrección C5 → Optimización (rendimiento): ventana ESCALABLE. La UI
    // usa screen_width()/screen_height() (menús centrados, HUD anclado); en
    // pantallas pequeñas (1024×600) o HiDPI el jugador puede redimensionar
    // o usar F11 (pantalla completa). Tamaño inicial por defecto: 1280×720.
    conf.miniquad_conf.window_resizable = true;
    // El vsync del driver es solo una pista y no es fiable (XWayland lo
    // ignoraba; con otros drivers bloquea a la frecuencia del monitor e
    // impediría los límites 120/Ilimitado). El ritmo lo marca el bucle con
    // `frame_sleep_secs_for` (30/60/120/ilimitado, por defecto 60 FPS).
    conf.miniquad_conf.platform.swap_interval = Some(0);
    // Capacidades de draw-call ampliadas: los chunks voxel generan mallas
    // grandes y el batching por defecto (10k/5k) las recortaría.
    conf.draw_call_vertex_capacity = 60_000;
    conf.draw_call_index_capacity = 400_000;
    // Pixel-art nítido (sin interpolación) en todas las texturas.
    conf.default_filter_mode = macroquad::miniquad::FilterMode::Nearest;
    conf
}

/// Estado de una edición local enviada al servidor que aún espera su
/// confirmación/rechazo (para revertir bloques fantasma). `base_*` es el
/// bloque autoritativo antes de la primera edición pendiente de la celda;
/// `attempts` guarda los intentos enviados en orden (respuestas TCP).
#[derive(Clone, Debug)]
pub struct PendingNetEdit {
    pub base_block: u8,
    pub base_variant: u8,
    pub attempts: std::collections::VecDeque<(u8, u8)>,
}

/// Todo el estado del juego en un sitio (compartido por el bucle, el modo
/// IA y el autotest).
pub struct Boot {
    pub atlas: Texture2D,
    /// Rejilla 4x4 de iconos de ítems no-bloque (Coal, Diamond, Apple, Stick).
    pub item_icons: Texture2D,
    pub world: World,
    /// Fase 13C/14A (wiki The Nether / The End — "a second map" / "a
    /// third map"): las TRES dimensiones coexisten. `world` es siempre
    /// la dimensión ACTIVA del jugador ([`Boot::dim`]); `parks[d]`
    /// guarda los chunks de la dimensión `d` mientras está inactiva
    /// (`None` en la activa — invariante restaurado por el doble
    /// intercambio de [`switch_dimension`]). Al teletransportar, el
    /// mundo destino pasa a `world` y el saliente a su park: el
    /// render, los ticks, el minado y la IA no necesitan cambios.
    pub parks: [Option<World>; 3],
    /// Fase 14A: dimensión ACTIVA del jugador (Overworld/Nether/End).
    /// Lo deciden el comando IA `dim`, la entrada a un End Portal, la
    /// muerte (respawn en el Overworld) y el guardado (v13).
    pub dim: world::Dim,
    /// Fase 14C (wiki The End): ¿el decorado del End (los 8 pilares de
    /// obsidiana con remate de bedrock) ya fue generado? Se genera en
    /// la PRIMERA entrada al End. Se persiste (guardado v14).
    pub end_decor: bool,
    /// Fase 14C (wiki Ender Dragon): ¿el Ender Dragon ya murió? Al
    /// morir se construye el santuario de bedrock con el Dragon Egg y
    /// el portal de salida. Se persiste (guardado v14). Con este flag
    /// a false el dragón vuelve a aparecer al entrar al End.
    pub dragon_dead: bool,
    /// Fase 15A (wiki Experience): ¿la muerte del jugador YA soltó sus
    /// orbes de XP (la mitad, redondeo abajo)? One-shot por muerte —
    /// se reinicia en [`respawn_from_death`]. NO se persiste
    /// (transitorio de UI).
    pub xp_death_handled: bool,
    /// One-shot de soltura del inventario al morir (los objetos caen al
    /// suelo y el inventario queda vacío). Se rearma en
    /// [`respawn_from_death`]. NO se persiste.
    pub inventory_death_handled: bool,
    /// Fase 14C: segundos transcurridos en la pantalla de créditos del
    /// End ([`menu::Screen::Credits`]) — mueve el desplazamiento del
    /// texto. Se resetea al entrar. NO se persiste (transitorio de UI).
    pub credits_t: f32,
    /// Fase 13C (wiki Nether Portal: "stands in a Nether portal block
    /// for a few seconds"): segundos acumulados dentro del portal. Al
    /// alcanzar [`nether::PORTAL_CHARGE_SECONDS`] se teletransporta.
    /// Salir del portal antes cancela (se resetea a 0).
    pub portal_charge: f32,
    /// Fase 13C: tras teletransportar, el jugador aparece DENTRO del
    /// portal de destino; este flag evita que la carga re-cuente hasta
    /// que salga de las celdas de portal (si no, iría y volvía en bucle).
    pub portal_must_exit: bool,
    pub player: Player,
    pub meshes: Vec<Vec<Mesh>>,
    /// Mallas de FLUIDOS por chunk (Fase 11): se dibujan después de todas
    /// las mallas opacas para que la transparencia se compose bien entre
    /// chunks (el agua es semitransparente; wiki Water: "transparent").
    pub fluid_meshes: Vec<Vec<Mesh>>,
    pub cam: Camera3D,
    /// Fase 17E (ROADMAP 17E §3): frustum culling activo (true por
    /// defecto; `MC_CULL=0` lo apaga — baseline A/B del benchmark).
    pub cull: bool,
    /// Fase 17E: chunks que PASARON el culling en el pase opaco del
    /// último `render()` (test de wiring determinista del autotest
    /// §31; con `cull=false` siempre 144).
    pub drawn_chunks: usize,
    /// Mejora 5: streaming de chunks (ventana activa alrededor del
    /// jugador; ver `chunk_stream.rs`). NO se persiste.
    pub chunk_stream: chunk_stream::ChunkStreamer,
    /// Nº de chunks activos en la ventana actual (F3/diagnóstico).
    pub active_chunks: usize,
    /// Fase 17E: ns acumulados de los dos pases de mundo (modo
    /// `MC_BENCH_FRAMES` — benchmark A/B del culling, ROADMAP 17E
    /// §4). NO se persiste.
    pub bench_world_ns: u128,
    /// Fase 17E: ns acumulados del bucle principal completo (modo
    /// `MC_BENCH_FRAMES` — fps medio del benchmark). NO se persiste.
    pub bench_total_ns: u128,
    /// Slot seleccionado de la hotbar (0..8, índices del inventario).
    pub slot: usize,
    /// Inventario del jugador (36 ranuras; wiki Inventory).
    pub inventory: Inventory,
    /// Drops-entidad en el mundo (wiki Item (entity)).
    pub drops: DropManager,
    /// Partículas procedurales (polvo, esquirlas, ascuas; Fase 6).
    /// Transitorias de sesión: NO se persisten.
    pub particles: particles::ParticleSystem,
    /// Rejilla de fabricación (Fase 5): 9 celdas fila-mayor. La pantalla
    /// de inventario usa las celdas 0..3 (2x2); la mesa de trabajo, 0..8
    /// (3x3). Al cerrar ambas pantallas el contenido se suelta junto al
    /// jugador (comportamiento de Java 1.0).
    pub craft_grid: [Slot; 9],
    /// Fase 15A (wiki Enchanting): estado de la GUI de la mesa de
    /// encantamiento. `open_enchant` = posición de la mesa abierta
    /// (None = cerrada); `ench_item` = ítem en la ranura de la mesa;
    /// `ench_options` = las 3 opciones visibles; `ench_gen_item` = ítem
    /// para el que se generaron las opciones (al cambiar el ítem se
    /// REGENERAN — wiki: "You can take the item off and place it on the
    /// table again for a different set of enchantments"); `ench_seed` =
    /// semilla del PRNG de generación (se incrementa por generación —
    /// determinista en tests). NO se persisten (la GUI no se guarda).
    pub open_enchant: Option<(i32, i32, i32)>,
    pub ench_item: Slot,
    pub ench_options: [Option<crate::enchant::EnchantOption>; 3],
    pub ench_gen_item: u16,
    pub ench_seed: u64,
    /// Estado de minado manteniendo el clic (Fase 6; wiki Breaking):
    /// blanco + progreso [0,1).
    pub miner: tools::Miner,
    /// Registro de hornos del mundo (Fase 7; wiki Furnace): posición del
    /// bloque -> estado (ranuras, llama, progreso). Los hornos ticksueguan
    /// 20 veces por segundo de juego mientras el mundo está activo.
    pub furnaces: crate::furnace::FurnaceRegistry,
    /// Posición del horno cuya GUI está abierta (Fase 7), o None.
    pub open_furnace: Option<(i32, i32, i32)>,
    /// Acumulador de MILISEGUNDOS de juego para los ticks de los hornos
    /// (Fase 7): cada [`crate::furnace::TICK_MS`] se tickúa todos los
    /// hornos. Entero para evitar la deriva de f32.
    pub furnace_tick_ms: u32,
    /// Acumulador de MILISEGUNDOS de juego para los ticks de fluidos
    /// (Fase 11; wiki Fluid): mismo patrón entero que los hornos, 20
    /// ticks/s.
    pub fluid_tick_ms: u32,
    /// Acumulador de MILISEGUNDOS de juego para los ticks del Nether
    /// (Fase 13D): crecimiento de warts + generadores de mobs, 20
    /// ticks/s (mismo patrón entero que los fluidos).
    pub nether_tick_ms: u32,
    /// Acumulador de MILISEGUNDOS de juego para el crecimiento de la
    /// caña de azúcar (Fase 15A; wiki Sugar Cane): 20 ticks/s (mismo
    /// patrón entero que los fluidos).
    pub cane_tick_ms: u32,
    /// Acumulador de MILISEGUNDOS de juego para el crecimiento de los
    /// tallos de melón (Fase 16C; wiki Melon_Seeds_2011): 20 ticks/s
    /// (mismo patrón entero que la caña).
    pub stem_tick_ms: u32,
    /// Acumulador de MILISEGUNDOS de juego para el cultivo de trigo y
    /// la farmland (Fase 18A; wiki Wheat_2011 / Farmland_2011): 20
    /// ticks/s (mismo patrón entero que la caña).
    pub crop_tick_ms: u32,
    /// Celda de los pies pisoteada en el frame anterior (Fase 18A;
    /// ROADMAP 18A §3.6): permite distinguir «pisar una celda NUEVA»
    /// (caminar) de «aterrizar en la misma» (salto). Runtime.
    pub last_trample_cell: Option<(i32, i32, i32)>,
    /// Bobber de pesca (Fase 18C; ROADMAP 18C §3; wiki
    /// Fishing_Rod_2011): la línea lanzada ahora mismo. None = sin
    /// línea. UN solo bobber (el jugador solo puede sostener una
    /// caña). NO se persiste (save v22 SIN cambios — documentado: la
    /// línea se pierde al guardar/cargar y al cruzar de dimensión).
    pub fishing: Option<crate::fishing::Bobber>,
    /// Acumulador de MILISEGUNDOS de juego para los ticks del bobber
    /// (Fase 18C): 20 ticks/s (mismo patrón entero que los fluidos).
    pub fish_tick_ms: u32,
    /// Acumulador de MILISEGUNDOS de juego para el escaneo de "pop" de
    /// las setas por luz (Fase 16C; wiki Mushroom_2011: "pop out of
    /// the ground if the light level goes above 12"): 20 ticks/s.
    pub mushroom_tick_ms: u32,
    /// Acumulador de MILISEGUNDOS de juego para los ticks de redstone
    /// (Fase 12): mismo patrón entero, 20 ticks/s.
    pub redstone_tick_ms: u32,
    /// Multiplicador de sensibilidad del ratón (teclas `[` y `]`).
    pub sens_mult: f32,
    pub frame: u32,
    /// Última lectura de `mouse_position()` en píxeles (para el delta FPS).
    pub last_mouse_px: Vec2,
    /// Falso hasta la primera lectura de posición de ratón.
    pub mouse_inited: bool,
    /// True si el cursor está capturado (afecta al cálculo del delta).
    pub mouse_grabbed: bool,
    /// Tiempo restante de la animación de golpeo del brazo en primera
    /// persona, en segundos (bug #1; rango [0, SWING_DUR], 0 = reposo).
    pub swing: f32,
    /// Fase 16A (wiki Bow 2011): ¿el clic derecho se MANTIENE con el
    /// arco seleccionado (cargando)? Al soltarse, dispara. Se
    /// cancela si cambia la ranura, el jugador muere o se abre otro
    /// menú. NO se persiste (transitorio como el swing).
    pub bow_charging: bool,
    /// Fase 16A: acumulador de ms para tickear la carga del arco a
    /// 20 ticks/s (mismo patrón que los subsistemas). NO se persiste.
    pub bow_charge_ms: u32,
    /// True si el cursor del ratón está OCULTO ahora mismo (bug #3; se
    /// oculta mientras se juega). Se rastrea para solo llamar a
    /// `show_mouse` en los cambios de estado (las llamadas X11 cuestan).
    pub cursor_hidden: bool,
    /// Textura de corazones del HUD de vida (3 tiles: lleno/medio/vacío).
    pub hearts: Texture2D,
    /// Corazones DORADOS del HUD hardcore (Fase 17A; wiki Hardcore
    /// trivia: los iconos de vida son distintos en hardcore).
    pub hearts_gold: Texture2D,
    /// Textura de escudos del HUD de armadura (Fase 16B; wiki Armor:
    /// "a separate health bar that reaches 10 armor points" — 3 tiles:
    /// lleno/medio/vacío).
    pub armor_tex: Texture2D,
    /// Estado de comida (Fase 9; wiki Food/Hunger): hambre, saturación y
    /// agotamiento. Se consume con acciones.energy-intitivas y se restaura
    /// comiendo (clic derecho con comida en la mano).
    pub food: FoodState,
    /// Mobs del mundo (Fase 10; wiki Mob): simulación a 20 ticks/s con
    /// spawn natural, IA, cría, esquilado y explosiones. NO se persisten
    /// en la partida (reaparecen de forma natural; ver ROADMAP).
    pub mobs: mobs::MobManager,
    /// Vagonetas del mundo (Fase 12B; wiki Minecart): física a 20
    /// ticks/s (raíles, pendiente, horno de carbón, montaje). SÍ se
    /// persisten en la partida (save.rs v9).
    pub carts: minecarts::CartManager,
    /// Acumulador de MILISEGUNDOS de juego para los ticks de vagonetas
    /// (Fase 12B): mismo patrón entero que los hornos, 20 ticks/s.
    pub cart_tick_ms: u32,
    /// Acumulador de MILISEGUNDOS de juego para los ticks de FUEGO
    /// (Fase 13A; wiki Fire): mismo patrón entero, [`crate::fire::TICK_MS`]
    /// (4 ticks/s).
    pub fire_tick_ms: u32,
    /// Contador determinista de ticks de fuego (la elección de la celda
    /// de propagación de [`crate::fire`] lo mezcla con la posición).
    pub fire_tick: u64,
    /// Fase 23: acumulador de ticks (20 Hz) para TNT encendida y caída de
    /// arena/grava. NO se persiste.
    pub block_tick_ms: u32,
    /// Registro de cofres SUELTOS del mundo (Fase 12C; wiki Chest):
    /// posición del bloque -> 27 ranuras. SÍ se persiste (save.rs v10).
    pub chests: crate::chest::ChestRegistry,
    /// Contenedor cuya GUI de cofre (27 ranuras) está abierta (Fase 12C;
    /// wiki Chest / Minecart with Chest), o None.
    pub open_chest: Option<crate::chest::ChestOpen>,
    /// Registro de mesas de brewing del mundo (Fase 15B; wiki Brewing
    /// Stand): posición del bloque -> estado (1 reactivo + 3 botellas +
    /// progreso). Tickúan con el mundo activo y SÍ se persisten (save
    /// v16).
    pub brewing: std::collections::BTreeMap<(i32, i32, i32), crate::potions::BrewState>,
    /// Posición de la mesa de brewing cuya GUI está abierta (Fase
    /// 15B), o None.
    pub open_brewing: Option<(i32, i32, i32)>,
    /// Acumulador de MILISEGUNDOS de juego para los ticks de las mesas
    /// de brewing (Fase 15B): 20 ticks/s (mismo patrón entero que los
    /// hornos).
    pub brew_tick_ms: u32,
    /// Registro de jukeboxes del mundo (Fase 17B; wiki Jukebox):
    /// posición del bloque -> estado (disco insertado + reproduciendo
    /// + segundos reproducidos). Tickúan con el mundo activo y SÍ se
    /// persisten (save v21).
    pub jukeboxes: crate::jukebox::JukeboxRegistry,
    /// Mejora 5: audio original procedural (música ambiental, jukebox y
    /// efectos). Estado de runtime; NO se persiste.
    pub audio: audio::AudioManager,
    /// Acumulador de MILISEGUNDOS de juego para los ticks de los
    /// jukeboxes (Fase 17B): 20 ticks/s (mismo patrón entero que los
    /// hornos).
    pub juke_tick_ms: u32,
    /// Acumulador de MILISEGUNDOS de juego para los ticks de los
    /// efectos de poción (Fase 15B): 20 ticks/s (mismo patrón entero).
    pub potion_tick_ms: u32,
    /// Acumulador de MILISEGUNDOS de juego para los ticks del clima
    /// (Fase 16F): 20 ticks/s (mismo patrón entero que hornos/fuego).
    pub weather_tick_ms: u32,
    /// Logros del mundo (Fase 17D; wiki Achievement_2011): máscara
    /// persistida (save v22) + cola de popups «Achievement Get!»
    /// (UI en vivo, NO persistida).
    pub achv: crate::achievements::Achievements,
    /// Textura de muslos del HUD de hambre (3 tiles: lleno/medio/vacío).
    pub hunger: Texture2D,
    /// Punto de aparición del mundo (destino del respawn). Dormir en una
    /// cama (Fase 8; wiki Bed) lo cambia a la cama.
    pub spawn: Vec3,
    /// Reloj del mundo (Fase 8; wiki Daytime): ciclo día/noche de 24000
    /// ticks. Avanza solo con el mundo activo (en pausa se detiene).
    pub time: TimeState,
    /// Clima del Overworld (Fase 16F; wiki Weather): eventos de lluvia/
    /// nieve/tormenta con sus temporizadores. SÍ se persisten los
    /// temporizadores (save v19); el RNG del clima no (determinismo de
    /// tests).
    pub weather: crate::weather::WeatherState,
    /// Cola de chunks por remallar porque cambió la luz de cielo interna
    /// (Fase 8): se procesan [`RELIGHT_CHUNKS_PER_FRAME`] por frame.
    pub relight_queue: std::collections::VecDeque<usize>,
    /// Pantalla actual (menú principal / jugando / pausa / opciones).
    pub screen: menu::Screen,
    /// Botón seleccionado del menú actual.
    pub menu_sel: usize,
    /// Pantalla a la que vuelven las Opciones (menú principal o pausa).
    pub options_return: menu::Screen,
    /// Campo de visión en grados (30..=110, ajustable en Opciones).
    pub fov_deg: f32,
    /// Optimización (rendimiento): límite de FPS del bucle (30/60/120;
    /// 0 = ilimitado). Por defecto 60. Ajustable en Opciones. NO se persiste.
    pub fps_limit: u32,
    /// Optimización (rendimiento): porcentaje de resolución a la que se
    /// renderiza el mundo 3D (50/75/100 %) y se escala a la ventana.
    /// 100 = directo (sin render target, como siempre). NO se persiste.
    pub render_scale_pct: u32,
    /// Shaders opcionales: preset de calidad gráfica seleccionable en
    /// Opciones (Clásico por defecto, Mejorado, Alto o Ultra) o vía
    /// `MC_GRAPHICS`. NO se persiste.
    pub graphics_quality: GraphicsQuality,
    /// Mirada del frame anterior (para el motion blur de cámara de Ultra).
    /// Transitorio de sesión. NO se persiste.
    pub prev_forward: Option<(f32, f32, f32)>,
    /// Vector suavizado de motion blur de cámara en UV (Ultra).
    pub cam_blur: [f32; 2],
    /// Última vida vista por el render para disparar el destello de daño
    /// del postproceso (transitorio de sesión). NO se persiste.
    pub last_health: i32,
    /// Intensidad 0..1 del destello rojo de daño reciente; decae en render.
    /// Transitorio de sesión. NO se persiste.
    pub hurt_flash: f32,
    /// Render target con profundidad reutilizado cuando `render_scale_pct
    /// < 100` o cuando Mejorado/Alto necesitan postproceso (se recrea solo
    /// si cambia el tamaño). NO se persiste.
    pub world_rt: Option<RenderTarget>,
    /// Ruta del archivo de guardado del mundo (mundo clásico o mundo con
    /// nombre dentro de `mundos/`).
    pub save_path: String,
    /// Nombre visible del mundo actual (se graba en los metadatos v24).
    pub world_name: String,
    /// Cliente multijugador (conexión TCP en hilo aparte; `poll` no bloquea).
    pub net: net::NetClient,
    /// Dirección escrita en la pantalla Multijugador.
    pub mp_address: String,
    /// Nombre de jugador editable en Multijugador (su inventario se
    /// guarda por nombre en el servidor). Por defecto, el usuario del SO.
    pub player_name: String,
    /// Foco del formulario Multijugador: 0 = IP, 1 = nombre, 2 = contraseña.
    pub mp_focus: u8,
    /// Contraseña opcional de la cuenta multijugador (no se guarda en disco).
    pub mp_password: String,
    /// Servidores guardados/recientes del cliente.
    pub mp_saved: Vec<net::SavedServer>,
    /// Caché no bloqueante de pings/estado de servidores.
    pub mp_ping: net::PingCache,
    /// Escáner LAN (se crea al abrir Multijugador por primera vez).
    pub mp_lan: Option<net::LanScanner>,
    /// Temporizador para refrescar pings de la lista.
    pub mp_ping_timer: f32,
    /// Último enlace de invitación del servidor local creado.
    pub mp_invite: String,
    /// Ruta del archivo local de identidad/servidores del cliente.
    pub client_data_path: std::path::PathBuf,
    /// Entrada de chat abierta (tecla T en multijugador).
    pub chat_open: bool,
    /// Texto que se está escribiendo en el chat.
    pub chat_input: String,
    /// Desplazamiento del historial de chat (0 = último).
    pub chat_scroll: usize,
    /// Longitud del log de chat vista en el frame anterior (para novedades).
    pub chat_last_seen: usize,
    /// Segundos restantes del panel de normas/ayuda al entrar al servidor.
    pub rules_overlay_timer: f32,
    /// Ediciones de red por dimensión (clave (x,y,z) -> (block, variant)).
    pub net_edits_by_dim: [std::collections::BTreeMap<(i32, i32, i32), (u8, u8)>; 3],
    /// Ediciones locales enviadas al servidor pendientes de ACK/rechazo.
    pub net_pending_edits: std::collections::HashMap<(u8, i32, i32, i32), PendingNetEdit>,
    /// PvP activado por el servidor (estado compartido).
    pub mp_pvp: bool,
    /// Este cliente es el anfitrión autoritativo de la simulación de mobs.
    pub net_is_host: bool,
    /// Último estado sincronizado de contenedores del servidor.
    pub net_containers_cache: std::collections::HashMap<(i32, i32, i32), net::NetContainer>,
    /// Acumulador de ms para enviar instantáneas de entidades (20 Hz, anfitrión).
    pub net_mob_ms: u32,
    /// Orbes de XP recogidos localmente por un invitado a la espera de que
    /// desaparezcan de la siguiente instantánea del anfitrión.
    pub net_xp_suppressed: std::collections::HashSet<u32>,
    /// Estado/último mensaje de conexión multijugador para la UI.
    pub mp_status: String,
    /// Etiqueta del servidor conectado (HUD en partida).
    pub mp_server_label: String,
    /// Versión del servidor conectado (se muestra junto a la del cliente).
    pub mp_server_version: String,
    /// Protocolo del servidor conectado (0 = sin conectar).
    pub mp_server_protocol: u16,
    /// Acumulador de ms para enviar el estado del jugador a 20 Hz.
    pub net_state_ms: u32,
    /// Lista cacheada de mundos guardados para la pantalla `Worlds`
    /// (se recarga al abrirla). NO se persiste.
    pub worlds: Vec<save::SaveInfo>,
    /// Fila seleccionada en la pantalla `Worlds`.
    pub worlds_sel: usize,
    /// Primera fila visible (scroll) en la pantalla `Worlds`.
    pub worlds_scroll: usize,
    /// Texto en edición en la pantalla `WorldName`.
    pub name_input: String,
    /// Propósito de la pantalla `WorldName` (nuevo mundo o Guardar como).
    pub name_purpose: menu::NamePurpose,
    /// Aviso breve en pausa (p. ej. «Mundo guardado»). NO se persiste.
    pub menu_notice: Option<String>,
    /// Fase 17A (wiki Hardcore): el mundo es hardcore — variante de
    /// Survival SIN respawn (al morir, pantalla de fin de juego con el
    /// único botón de borrar el guardado). Se persiste (save v20, byte
    /// al FINAL de la cola). Los mundos creados con «Jugar — nuevo
    /// mundo» y los <= v19 son survival normal.
    pub hardcore: bool,
    /// Modo 1 jugador con trucos (v28): permite comandos en el chat
    /// local como `/gamemode creative`, `/give`, `/tp`, `/time` o
    /// `/weather`. Se persiste en el guardado; los mundos viejos migran
    /// con `false` y se puede activar desde la pausa o al crear mundo.
    pub cheats_enabled: bool,
    /// Trucos elegidos en la pantalla de creación de mundo (se traslada
    /// a `cheats_enabled` al crear la partida). NO se persiste.
    pub pending_cheats: bool,
    /// Historial del chat/comandos del modo 1 jugador (separado del log
    /// de red multijugador). NO se persiste.
    pub sp_chat_log: Vec<String>,
    /// Fase 17A: ¿el mundo en memoria fue CARGADO de un archivo? Lo
    /// ponen la auto-carga inicial y `load <ruta>`; lo LIMPIA
    /// `start_new_world`. Gate del autosave de muerte hardcore: un
    /// mundo recién creado no tiene archivo que sobrescribir (así la
    /// sonda prueba el ciclo completo en rutas temporales sin tocar
    /// `mundo.mcworld`). NO se persiste (transitorio de sesión).
    pub loaded_from_file: bool,
    /// Fase 17A: one-shot de la muerte hardcore (autosave + GameOver
    /// ya emitidos para esta muerte). Se rearma en
    /// [`respawn_from_death`] (nunca se ejecuta en hardcore — por
    /// definición no hay respawn — pero el flag se rearma igual por
    /// simetría con `xp_death_handled`). NO se persiste.
    pub hardcore_death_handled: bool,
    /// Corrección A1: variante pedida (hardcore o normal) mientras la
    /// pantalla `ConfirmOverwrite` espera la decisión del jugador.
    /// NO se persiste.
    pub pending_hardcore: bool,
    /// Mejora 1 (17-dic-2026): la confirmación de sobrescritura pedía
    /// modo creativo (en vez de normal) al pulsar «Jugar · mundo creativo».
    /// NO se persiste.
    pub pending_creative: bool,
    /// Varios mundos con nombre: nombre pendiente mientras
    /// `ConfirmOverwrite` espera la decisión del jugador. NO se persiste.
    pub pending_world_name: String,
    /// Mejora 1: estado transitorio del inventario creativo (búsqueda,
    /// foco del cuadro de búsqueda, pestaña y página). NO se persiste.
    pub creative_search: String,
    pub creative_search_focused: bool,
    pub creative_category: usize,
    pub creative_page: usize,
    /// Corrección A2: último error de carga que se muestra en el menú
    /// principal («No se pudo cargar la partida: …»). Se limpia al
    /// cargar con éxito o al empezar un mundo nuevo. NO se persiste.
    pub menu_error: Option<String>,
    /// Corrección C3 (F3, como el depurador de Minecraft): overlay de
    /// depuración (FPS, Pos, Modo/Vuelo, Apuntando, Sensibilidad).
    /// OCULTO por defecto; F3 en partida lo alterna. Solo se dibuja en
    /// `Screen::Playing`. NO se persiste.
    pub debug_hud: bool,
    /// Material «cutout» del pase opaco del mundo (corrección del bug de
    /// flores/bloques con textura transparente): igual que el material
    /// por defecto de macroquad (blend alfa, depth test/write,
    /// iluminación por color de vértice) pero DESCARTANDO los texels con
    /// alfa < 0.5 (alpha test, como Minecraft 1.0). Sin esto, los texels
    /// transparentes de las cruces (flores, hierba alta, setas, trigo,
    /// fuego, brewing stand, barras, escaleras…) y del cristal escribían
    /// profundidad y ocultaban la geometría dibujada después (el cielo
    /// asomaba en el hueco del quad). Se carga perezosamente en el
    /// primer render (necesita contexto GL). NO se persiste.
    pub cutout_material: Option<Material>,
    /// Renderizador GPU estático del mundo (VBO/IB por chunk, ver
    /// `world_gpu.rs`). Si falla el pipeline o `MC_NO_GPU_WORLD=1`, se usa
    /// el camino anterior de `draw_mesh`. NO se persiste.
    pub world_gpu: world_gpu::WorldGpu,
    /// Ya se intentó crear los materiales propios (aunque fallaran): no
    /// reintentar cada frame. NO se persiste.
    pub materials_init: bool,
    /// Material del sprite 2D del ítem en la mano: mismo alpha-test
    /// «cutout» que el mundo, pero SIN depth test (se dibuja siempre
    /// encima del brazo/mundo, como el ítem en primera persona de MC) y
    /// sin escribir profundidad (no tapa el contorno del bloque ni las
    /// grietas que se dibujan después). Antes el ítem (profundidad 0.94)
    /// quedaba recortado por la cara superior del brazo, que a esos
    /// píxeles estaba más cerca (0.3..1.09) → la mitad del arma
    /// desaparecía tras el brazo. Carga perezosa en render. NO se persiste.
    pub hand_item_material: Option<Material>,
    /// Shaders opcionales: material 2D de postproceso del preset Mejorado
    /// (Fases 1 + 2). Carga perezosa en render; `None` si el driver no
    /// compila el shader (fallback clásico).
    pub postprocess_material: Option<Material>,
    /// Shaders opcionales: material 2D de postproceso del preset Alto
    /// (Fases 1 + 2 + 3 + 4). Si no compila se usa el de Mejorado o Clásico.
    pub postprocess_high_material: Option<Material>,
    /// Bloom multi-pase del preset Alto: extracción de brillos y blur.
    pub bloom_bright_material: Option<Material>,
    pub bloom_blur_material: Option<Material>,
    /// Render targets de cuarto de resolución para el bloom (color, sin
    /// profundidad); se recrean si cambia el tamaño del render target.
    pub bloom_rt: Option<RenderTarget>,
    pub bloom_tmp_rt: Option<RenderTarget>,
}

impl Boot {
    /// Ejecuta la cadena de bloom del preset Alto: extracción de brillos y
    /// blur gaussiano separable (H → V) en cuartos de resolución. Devuelve la
    /// textura final del bloom para enlazarla como `BloomTex` en el shader
    /// final de Alto; `None` si faltan materiales (fallback a Mejorado).
    fn run_bloom_chain(&mut self, world_tex: &Texture2D, bloom_params: [f32; 4]) -> Option<Texture2D> {
        let bright = self.bloom_bright_material.clone()?;
        let blur = self.bloom_blur_material.clone()?;
        let w = world_tex.width().round().max(8.0) as u32;
        let h = world_tex.height().round().max(8.0) as u32;
        let bw = (w / 4).max(8);
        let bh = (h / 4).max(8);
        let need_new = match (&self.bloom_rt, &self.bloom_tmp_rt) {
            (Some(a), Some(b)) => {
                a.texture.width() as u32 != bw
                    || a.texture.height() as u32 != bh
                    || b.texture.width() as u32 != bw
                    || b.texture.height() as u32 != bh
            }
            _ => true,
        };
        if need_new {
            let mk = || {
                let rt = macroquad::texture::render_target_ex(
                    bw,
                    bh,
                    macroquad::texture::RenderTargetParams {
                        sample_count: 1,
                        depth: false,
                    },
                );
                rt.texture.set_filter(macroquad::miniquad::FilterMode::Linear);
                rt
            };
            self.bloom_rt = Some(mk());
            self.bloom_tmp_rt = Some(mk());
        }
        let a = self.bloom_rt.clone()?;
        let b = self.bloom_tmp_rt.clone()?;
        draw_fullscreen_material_to(
            world_tex,
            &bright,
            &a,
            bw,
            bh,
            &[("BloomParams", bloom_params)],
        );
        let dx = 2.2 / bw as f32;
        draw_fullscreen_material_to(
            &a.texture,
            &blur,
            &b,
            bw,
            bh,
            &[("BlurDir", [dx, 0.0, 0.0, 0.0])],
        );
        let dy = 2.2 / bh as f32;
        draw_fullscreen_material_to(
            &b.texture,
            &blur,
            &a,
            bw,
            bh,
            &[("BlurDir", [0.0, dy, 0.0, 0.0])],
        );
        Some(a.texture.clone())
    }

    /// Fase 14A (wiki The End): luz de cielo interna a hornear en las
    /// mallas. El End no tiene ciclo día/noche: luz CONSTANTE tenue
    /// ([`END_AMBIENT_SKY`]); las demás dimensiones usan el reloj del
    /// mundo (Fase 8).
    pub fn internal_sky(&self) -> u8 {
        if self.dim == Dim::End {
            END_AMBIENT_SKY
        } else {
            // Fase 16F (wiki Rain_2011): la luz de cielo EFECTIVA
            // lleva la penalización del clima (precip −3, tormenta
            // −8; clamp ≥ 0 — la noche ya es 0). Sólo Overworld: el
            // Nether no tiene cielo y el End su luz tenue constante
            // ([`WeatherState::fx`] filtra por dimensión).
            let penalty = self.weather.fx(self.dim).sky_penalty;
            crate::weather::WeatherState::effective_sky(self.time.internal_sky(), penalty)
        }
    }

    /// El mundo de la dimensión `d` con modelo único: el activo vive en
    /// `world`; los inactivos, en `parks[d]` (invariante de
    /// [`switch_dimension`]: `parks[d]` es `Some` para toda dimensión
    /// inactiva).
    pub fn parked(&self, d: Dim) -> Option<&World> {
        if d == self.dim {
            Some(&self.world)
        } else {
            self.parks[d.index()].as_ref()
        }
    }

    /// Versión mutable de [`parked`]: el mundo de la dimensión `d`
    /// prestado como `&mut` (activo -> `world`; inactivo -> `parks[d]`).
    pub fn parked_mut(&mut self, d: Dim) -> &mut World {
        if d == self.dim {
            &mut self.world
        } else {
            self.parks[d.index()]
                .as_mut()
                .expect("mundo de dimensión inactiva aparcado")
        }
    }

    pub fn new() -> Boot {
        let atlas = build_atlas();
        let mut world = World::new(world::WORLD_SEED);

        // Punto de aparición en el centro del mundo, sobre la superficie.
        let spawn_x = (world::WORLD_SIZE_X / 2) as i32;
        let spawn_z = (world::WORLD_SIZE_Z / 2) as i32;
        world.clear_spawn_area(spawn_x, spawn_z);
        let spawn_h = world.height_at(spawn_x as usize, spawn_z as usize);
        let spawn = vec3(spawn_x as f32 + 0.5, spawn_h as f32 + 1.0, spawn_z as f32 + 0.5);
        let player = Player::new(spawn);

        // Mallas por chunk (algunos chunks producen varias mallas). Los
        // fluidos (Fase 11) se mallan aparte para dibujarlos después.
        let mut meshes: Vec<Vec<Mesh>> = (0..world.chunk_count()).map(|_| Vec::new()).collect();
        let mut fluid_meshes: Vec<Vec<Mesh>> =
            (0..world.chunk_count()).map(|_| Vec::new()).collect();
        let mut world_gpu = world_gpu::WorldGpu::new();
        world_gpu.mark_all_dirty(world.chunk_count());
        remesh_dirty(
            &mut world,
            &mut meshes,
            &mut fluid_meshes,
            &atlas,
            15,
            &mut world_gpu,
        );

        // Estadísticas de generación (evidencia en consola).
        let mut total_verts = 0usize;
        let mut total_faces = 0usize;
        for m in meshes.iter().flatten() {
            total_verts += m.vertices.len();
            total_faces += m.indices.len() / 6;
        }
        println!(
            "[mundo] {}x{} bloques, {} chunks, {} vértices mallados, {} caras visibles",
            world::WORLD_SIZE_X,
            world::WORLD_SIZE_Z,
            world.chunk_count(),
            total_verts,
            total_faces
        );
        println!("[spawn] ({}, {}) superficie y={}", spawn_x, spawn_z, spawn_h);

        let mut cam = Camera3D::default();
        cam.fovy = 70.0_f32.to_radians();
        cam.up = vec3(0.0, 1.0, 0.0);
        cam.z_near = 0.05;
        cam.z_far = 600.0;

        // Fase 13C/14A (wiki The Nether / The End — "a second map" /
        // "a third map"): los TRES mundos se generan YA al arrancar
        // (Nether: semilla derivada determinista, coste comparable al
        // del Overworld; End: void + isla pequeña, barato). El jugador
        // empieza en el Overworld; `parks` guarda los otros dos (la
        // ranura de la dimensión activa queda `None`: invariante del
        // doble intercambio de [`switch_dimension`]).
        let nether = World::new_nether(World::nether_seed(world::WORLD_SEED));
        let end = World::new_end(world::WORLD_SEED);

        Boot {
            atlas,
            item_icons: build_item_icons_texture(),
            world,
            parks: [None, Some(nether), Some(end)],
            dim: Dim::Overworld,
            // Fase 14C: un mundo nuevo empieza SIN el decorado del End
            // generado (se genera en la primera entrada) y con el
            // dragón vivo (batalla pendiente).
            end_decor: false,
            dragon_dead: false,
            xp_death_handled: false,
            inventory_death_handled: false,
            credits_t: 0.0,
            portal_charge: 0.0,
            portal_must_exit: false,
            player,
            meshes,
            fluid_meshes,
            cam,
            // Fase 17E: el culling nace ACTIVO (MC_CULL=0 lo apaga en
            // main() para el baseline A/B del benchmark).
            cull: true,
            drawn_chunks: 0,
            chunk_stream: chunk_stream::ChunkStreamer::from_world_pos(spawn.x, spawn.z),
            active_chunks: 0,
            bench_world_ns: 0,
            bench_total_ns: 0,
            slot: 0,
            // Un mundo nuevo de supervivencia empieza con el inventario
            // vacío (fiel a Java 1.0) y sin drops.
            inventory: Inventory::new(),
            drops: DropManager::new(),
            particles: particles::ParticleSystem::new(),
            craft_grid: [Slot::EMPTY; 9],
            // Fase 15A: la GUI de la mesa empieza cerrada y sin ítem.
            // `ench_gen_item` vale u16::MAX para que la PRIMERA
            // generación ocurra en el primer frame de apertura (el ítem
            // vacío 0 nunca casa con MAX).
            open_enchant: None,
            ench_item: Slot::EMPTY,
            ench_options: [None, None, None],
            ench_gen_item: u16::MAX,
            ench_seed: 0,
            miner: tools::Miner::new(),
            furnaces: crate::furnace::FurnaceRegistry::new(),
            open_furnace: None,
            furnace_tick_ms: 0,
            fluid_tick_ms: 0,
            nether_tick_ms: 0,
            cane_tick_ms: 0,
            stem_tick_ms: 0,
            crop_tick_ms: 0,
            last_trample_cell: None,
            // Fase 18C: sin línea de pesca al empezar.
            fishing: None,
            fish_tick_ms: 0,
            mushroom_tick_ms: 0,
            redstone_tick_ms: 0,
            sens_mult: 1.0,
            frame: 0,
            last_mouse_px: Vec2::ZERO,
            mouse_inited: false,
            mouse_grabbed: false,
            // Bug #1/#3: brazo en reposo y cursor visible (menú inicial).
            swing: 0.0,
            // Fase 16A: arco sin cargar.
            bow_charging: false,
            bow_charge_ms: 0,
            cursor_hidden: false,
            hearts: build_hearts_texture(),
            hearts_gold: build_hearts_texture_gold(),
            // Fase 16B: escudos del HUD de armadura.
            armor_tex: build_armor_texture(),
            // Fase 9: un mundo nuevo empieza con el hambre llena (20/20)
            // y 5.0 de saturación (wiki Food).
            food: FoodState::new(),
            // Fase 10: los mobs empiezan con el PRNG derivado de la semilla
            // del mundo (spawn natural determinista).
            mobs: mobs::MobManager::new(world::WORLD_SEED as u64 ^ 0xFA5E_10A0),
            // Fase 12B: sin vagonetas al empezar.
            carts: minecarts::CartManager::new(),
            cart_tick_ms: 0,
            // Fase 13A: sin fuego al empezar.
            fire_tick_ms: 0,
            fire_tick: 0,
            block_tick_ms: 0,
            // Fase 12C: sin cofres sueltos ni GUI de cofre al empezar.
            chests: crate::chest::ChestRegistry::new(),
            open_chest: None,
            // Fase 15B: sin mesas de brewing, GUI cerrada ni efectos.
            brewing: std::collections::BTreeMap::new(),
            open_brewing: None,
            brew_tick_ms: 0,
            // Fase 17B: sin jukeboxes al empezar.
            jukeboxes: crate::jukebox::JukeboxRegistry::new(),
            audio: audio::AudioManager::new(),
            juke_tick_ms: 0,
            potion_tick_ms: 0,
            weather_tick_ms: 0,
            // Fase 17D: mundo nuevo sin logros consecuídos.
            achv: crate::achievements::Achievements::new(),
            hunger: build_hunger_texture(),
            spawn,
            // Fase 8: los mundos nuevos empiezan al inicio del día (tick 0,
            // wiki Daytime).
            time: TimeState::new(),
            // Fase 16F: clima despejado con el primer evento a un
            // intervalo determinista de la semilla del mundo.
            weather: crate::weather::WeatherState::new(world::WORLD_SEED),
            relight_queue: std::collections::VecDeque::new(),
            screen: menu::Screen::MainMenu,
            menu_sel: 0,
            options_return: menu::Screen::MainMenu,
            fov_deg: 70.0,
            fps_limit: TARGET_FPS as u32,
            render_scale_pct: 100,
            graphics_quality: std::env::var("MC_GRAPHICS")
                .ok()
                .and_then(|s| GraphicsQuality::from_token(&s))
                .unwrap_or(GraphicsQuality::Classic),
            prev_forward: None,
            cam_blur: [0.0, 0.0],
            last_health: MAX_HEALTH,
            hurt_flash: 0.0,
            world_rt: None,
            save_path: save::SAVE_PATH.to_string(),
            world_name: "Mundo principal".to_string(),
            net: {
                let mut n = net::NetClient::new();
                n.set_client_data_path(Some(net::default_client_data_path()));
                n
            },
            mp_address: "127.0.0.1:25565".to_string(),
            player_name: net::default_player_name(),
            mp_focus: 0,
            mp_password: String::new(),
            mp_saved: Vec::new(),
            mp_ping: net::PingCache::new(),
            mp_lan: None,
            mp_ping_timer: 0.0,
            mp_invite: String::new(),
            client_data_path: net::default_client_data_path(),
            chat_open: false,
            chat_input: String::new(),
            chat_scroll: 0,
            chat_last_seen: 0,
            rules_overlay_timer: 0.0,
            net_edits_by_dim: [
                std::collections::BTreeMap::new(),
                std::collections::BTreeMap::new(),
                std::collections::BTreeMap::new(),
            ],
            net_pending_edits: std::collections::HashMap::new(),
            mp_pvp: true,
            net_is_host: false,
            net_containers_cache: std::collections::HashMap::new(),
            net_mob_ms: 0,
            net_xp_suppressed: std::collections::HashSet::new(),
            mp_status: String::new(),
            mp_server_label: String::new(),
            mp_server_version: String::new(),
            mp_server_protocol: 0,
            net_state_ms: 0,
            worlds: Vec::new(),
            worlds_sel: 0,
            worlds_scroll: 0,
            name_input: String::new(),
            name_purpose: menu::NamePurpose::NewSurvival,
            menu_notice: None,
            hardcore: false,
            cheats_enabled: false,
            pending_cheats: false,
            sp_chat_log: Vec::new(),
            loaded_from_file: false,
            hardcore_death_handled: false,
            pending_hardcore: false,
            pending_creative: false,
            pending_world_name: String::new(),
            creative_search: String::new(),
            creative_search_focused: false,
            creative_category: 0,
            creative_page: 0,
            menu_error: None,
            debug_hud: false,
            cutout_material: None,
            hand_item_material: None,
            postprocess_material: None,
            postprocess_high_material: None,
            bloom_bright_material: None,
            bloom_blur_material: None,
            bloom_rt: None,
            bloom_tmp_rt: None,
            world_gpu,
            materials_init: false,
        }
    }

    /// Dibuja un frame completo (3D + HUD). Devuelve (bloque apuntado, su id).
    pub fn render(&mut self) -> (Option<RayHit>, Option<u8>) {
        // Optimización (rendimiento): el menú principal tapa TODO con un
        // fondo opaco (draw_menu pinta el rectángulo completo). Antes se
        // seguían dibujando el mundo 3D, fluidos, entidades y HUD detrás
        // (≈35–42 % de un núcleo en release en el menú). Ahora se salta
        // todo el pase 3D: solo fondo + menú 2D. El resultado en pantalla
        // es idéntico.
        if matches!(
            self.screen,
            menu::Screen::MainMenu
                | menu::Screen::Worlds
                | menu::Screen::WorldName
                | menu::Screen::Multiplayer
        ) {
            clear_background(Color::new(0.04, 0.05, 0.08, 1.0));
            set_default_camera();
            menu::draw_menu(self);
            self.frame += 1;
            return (None, None);
        }
        // Fase 1 shaders opcionales: inicializar una sola vez los materiales
        // propios (cutout, ítem en mano y postproceso Mejorado). Se hace
        // antes de crear el render target para saber si hay postproceso.
        if !self.materials_init {
            self.materials_init = true;
            self.cutout_material = build_cutout_material();
            self.hand_item_material = build_hand_item_material();
            self.postprocess_material = build_postprocess_material(false);
            self.postprocess_high_material = build_postprocess_material(true);
            self.bloom_bright_material = build_bloom_material(true);
            self.bloom_blur_material = build_bloom_material(false);
        }
        let quality = self.graphics_quality;
        let enhanced = quality != GraphicsQuality::Classic;
        let ultra_on = quality == GraphicsQuality::Ultra;
        let bloom_ready = self.postprocess_high_material.is_some()
            && self.bloom_bright_material.is_some()
            && self.bloom_blur_material.is_some();
        let postprocess_active = match quality {
            GraphicsQuality::Classic => false,
            GraphicsQuality::Enhanced => self.postprocess_material.is_some(),
            GraphicsQuality::High | GraphicsQuality::Ultra => {
                bloom_ready || self.postprocess_material.is_some()
            }
        };
        // Fase 2: destello de daño reciente (decae con tiempo real).
        let frame_dt_vis = get_frame_time().clamp(0.0, 0.05);
        if self.player.health < self.last_health {
            self.hurt_flash = 1.0;
        }
        self.last_health = self.player.health;
        self.hurt_flash = (self.hurt_flash - frame_dt_vis * 2.4).max(0.0);
        let screen_fx = crate::graphics::screen_fx_uniform(
            self.hurt_flash,
            self.player.burning > 0.0,
            self.player.health,
        );
        // Partículas procedurales (Fase 6): física barata + ascuas de
        // antorchas/fuego cercanas; sin texturas ni draw calls extra.
        let particle_wind = if self.dim == Dim::Overworld {
            0.30 + if ultra_on { 0.45 } else { 0.0 }
        } else {
            0.05
        };
        self.particles
            .tick_ambient(&self.world, self.player.eye_pos(), frame_dt_vis);
        self.particles.update(frame_dt_vis, particle_wind);
        // Mejora 5: streaming de chunks — actualizar la ventana activa
        // alrededor del jugador antes de remallar/dibujar.
        self.sync_chunk_stream();
        // Fase 8: remallado progresivo de los chunks pendientes de relight
        // (cambios en la luz de cielo interna horneada en las mallas).
        for _ in 0..RELIGHT_CHUNKS_PER_FRAME {
            match self.relight_queue.pop_front() {
                Some(ci) => {
                    // Los chunks sucios ya se remallan abajo con la luz actual.
                    if ci < self.meshes.len()
                        && self.chunk_stream.is_active(ci)
                        && !self.world.is_dirty(ci)
                    {
                        self.meshes[ci] =
                            mesh_chunk(&self.world, ci, &self.atlas, self.internal_sky());
                        self.fluid_meshes[ci] = mesh_fluids(
                            &self.world,
                            ci,
                            &self.atlas,
                            self.internal_sky(),
                        );
                        // La malla GPU de este chunk quedó obsoleta: re-subir.
                        self.world_gpu.mark_dirty(ci);
                    }
                }
                None => break,
            }
        }
        let sky = self.internal_sky();
        remesh_dirty_streamed(
            &mut self.world,
            &mut self.meshes,
            &mut self.fluid_meshes,
            &self.atlas,
            sky,
            &mut self.world_gpu,
            &self.chunk_stream.active,
        );

        // Fase 11: animación de los fluidos — los tiles de flujo del atlas
        // se actualizan EN VIVO (todas las mallas comparten la misma
        // Texture2D; no hay que reconstruir nada). Ciclo de 4 frames cada
        // 6 frames de render.
        if self.frame % 6 == 0 {
            let f = ((self.frame / 6) % 4) as u8;
            update_fluid_tile(&self.atlas, blocks::tile::WATER_FLOW, f);
            update_fluid_tile(&self.atlas, blocks::tile::LAVA_FLOW, f);
            // Fase 13A (wiki Fire: "animated face"): el fuego comparte
            // el ciclo de 4 frames (mismo mecanismo update_part).
            update_fire_tile(&self.atlas, blocks::tile::FIRE, f);
            // Fase 13B (wiki Nether Portal: "vortex animated block"):
            // el vórtice púrpura comparte el mismo ciclo de 4 frames.
            update_portal_tile(&self.atlas, blocks::tile::NETHER_PORTAL, f);
        }

        // Fase 8 (wiki Daytime): el color del cielo depende de la hora.
        // Fase 13C (wiki The Nether): el cielo del Nether es "dull dark
        // red" — no hay ciclo día/noche allí (el techo de bedrock no
        // deja ver el cielo; el color solo asoma por las cuevas).
        // Fase 14A (wiki The End): el cielo del End es oscuro y SIN
        // estrellas ("starless"): negro violáceo fijo.
        let weather_fx = self.weather.fx(self.dim);
        let (sr, sg, sb) = match self.dim {
            Dim::Nether => (0.15, 0.02, 0.02),
            Dim::End => (0.012, 0.006, 0.025),
            Dim::Overworld => {
                let (r, g, b) = crate::time::sky_color(self.time.tick);
                // Fase 16F (wiki Rain/Weather): la precipitación
                // oscurece el cielo hacia un gris (lerp ~0.55; la
                // tormenta más oscuro aún — ROADMAP 16F §5). El
                // Nether y el End no tienen clima.
                if weather_fx.precip {
                    let k = if weather_fx.storm { 0.30 } else { 0.55 };
                    (r * k, g * k, b * k)
                } else {
                    (r, g, b)
                }
            }
        };
        let sky_col = Color::new(sr, sg, sb, 1.0);
        let underwater = self.player.eye_in_water(&self.world);
        let visuals = crate::graphics::VisualAtmosphere::for_quality(
            quality,
            self.dim,
            self.time.tick,
            weather_fx.precip,
            weather_fx.storm,
            underwater,
        );
        let fog = if enhanced {
            world_gpu::FogSettings {
                color: visuals.fog_color,
                start: visuals.fog_start,
                end: visuals.fog_end,
                strength: visuals.fog_strength,
            }
        } else {
            world_gpu::FogSettings::default()
        };
        let sun_params = crate::graphics::sun_screen_params(
            self.dim,
            self.time.tick,
            weather_fx.precip,
            self.player.forward(),
            Vec3::Y,
            self.cam.fovy,
            screen_width().max(1.0) / screen_height().max(1.0),
        );
        // Ultra (Fase 5): vector de giro de cámara suavizado → motion blur.
        // La mirada actual se proyecta sobre la base derecha/arriba de la
        // vista; saltos grandes (teletransporte/carga) se descartan.
        let cur_fwd = self.player.forward();
        let look_delta = if let Some((px, py, pz)) = self.prev_forward {
            crate::graphics::look_motion_delta(vec3(px, py, pz), cur_fwd)
        } else {
            [0.0, 0.0]
        };
        self.prev_forward = Some((cur_fwd.x, cur_fwd.y, cur_fwd.z));
        let tx_blur = (look_delta[0] * 0.55).clamp(-0.012, 0.012);
        let ty_blur = (look_delta[1] * 0.55).clamp(-0.012, 0.012);
        self.cam_blur[0] = self.cam_blur[0] * 0.58 + tx_blur * 0.42;
        self.cam_blur[1] = self.cam_blur[1] * 0.58 + ty_blur * 0.42;
        if self.cam_blur[0].abs() < 1e-5 {
            self.cam_blur[0] = 0.0;
        }
        if self.cam_blur[1].abs() < 1e-5 {
            self.cam_blur[1] = 0.0;
        }
        let ultra_params = if ultra_on {
            [1.0, 0.0035, self.cam_blur[0], self.cam_blur[1]]
        } else {
            [0.0, 0.0, 0.0, 0.0]
        };
        let wind = if ultra_on && self.dim == Dim::Overworld {
            world_gpu::WindSettings {
                time: self.frame as f32 / 60.0,
                strength: 1.0,
            }
        } else {
            world_gpu::WindSettings::default()
        };
        // Mejorado+ (coste casi nulo): sombras de nubes procedurales sobre
        // el terreno y dispersión direccional de la niebla hacia el Sol.
        let cloud = if enhanced && self.dim == Dim::Overworld {
            world_gpu::CloudSettings {
                strength: 1.0,
                time: self.frame as f32 / 60.0,
                scale: 0.017,
                storm: if weather_fx.storm {
                    1.0
                } else if weather_fx.precip {
                    0.55
                } else {
                    0.0
                },
            }
        } else {
            world_gpu::CloudSettings::default()
        };
        let atmo = if enhanced && self.dim == Dim::Overworld && !weather_fx.precip {
            let (sx, sy, sz) = crate::time::sun_dir(self.time.tick);
            let day = crate::time::day_factor(self.time.tick);
            let above = ((sy + 0.04) / 0.22).clamp(0.0, 1.0);
            world_gpu::AtmoSettings {
                sun_dir: [sx, sy, sz],
                glow: day * above * 0.42,
            }
        } else {
            world_gpu::AtmoSettings::default()
        };
        let sky_view = if ultra_on {
            crate::graphics::sky_settings(
                self.dim,
                self.time.tick,
                weather_fx.precip,
                weather_fx.storm,
                [sr, sg, sb],
                cur_fwd,
                Vec3::Y,
                self.cam.fovy,
                screen_width().max(1.0) / screen_height().max(1.0),
                self.frame as f32 / 60.0,
            )
        } else {
            None
        };
        // Optimización (escala de render, Opciones): con <100 % el mundo 3D
        // se dibuja en un render target con profundidad de tamaño reducido y
        // se escala a la ventana antes del HUD (menos relleno en iGPU /
        // software). Al 100 % con Clásico se dibuja directo al framebuffer,
        // como siempre; Mejorado usa el render target también al 100 % para
        // aplicar el postproceso 2D sobre el mundo (nunca sobre el HUD).
        let sw_px = screen_width();
        let sh_px = screen_height();
        let scale_pct = self.render_scale_pct.clamp(50, 100);
        let mut rt_pass: Option<macroquad::miniquad::RenderPass> = None;
        if (scale_pct < 100 || postprocess_active) && sw_px >= 32.0 && sh_px >= 32.0 {
            let rw = ((sw_px * scale_pct as f32) / 100.0).round().max(8.0) as u32;
            let rh = ((sh_px * scale_pct as f32) / 100.0).round().max(8.0) as u32;
            let need_new = match &self.world_rt {
                Some(rt) => rt.texture.width() as u32 != rw || rt.texture.height() as u32 != rh,
                None => true,
            };
            if need_new {
                let rt = macroquad::texture::render_target_ex(
                    rw,
                    rh,
                    macroquad::texture::RenderTargetParams {
                        sample_count: 1,
                        depth: true,
                    },
                );
                rt.texture.set_filter(macroquad::miniquad::FilterMode::Linear);
                self.world_rt = Some(rt);
            }
            self.cam.render_target = self.world_rt.clone();
            rt_pass = self
                .world_rt
                .as_ref()
                .map(|rt| rt.render_pass.raw_miniquad_id());
            clear_background(sky_col);
        } else {
            self.cam.render_target = None;
            if self.world_rt.is_some() {
                self.world_rt = None;
            }
            clear_background(sky_col);
        }
        let eye = self.player.eye_pos();
        self.cam.position = eye;
        self.cam.target = eye + self.player.forward();
        set_camera(&self.cam);

        // Fase 17E (ROADMAP 17E §3): frustum culling — la esfera
        // envolvente de cada chunk (√1152 ≈ 33.94) se testea contra
        // los 6 planos de la frustum view-projection; los chunks
        // enteramente fuera se saltan (la GPU los habría clipeado
        // igual — culling CONSERVADOR: nunca pula geometría visible).
        // MC_CULL=0 deja los bucles IDÉNTICOS al de 17D (baseline del
        // benchmark A/B). `drawn_chunks` cuenta los chunks que pasan
        // el culling en el pase opaco (test de wiring §31).
        let t_world = std::time::Instant::now();
        let frustum = if self.cull {
            Some(culling::Frustum::from_matrix(self.cam.matrix()))
        } else {
            None
        };
        let mut drawn = 0usize;
        // Pase 1: TODA la geometría opaca del mundo.
        // Camino rápido GPU (optimización): VBO/IB estáticos por chunk y
        // pipeline propio (world_gpu.rs) — sin reenviar ~25 MB/frame por el
        // batcher de macroquad. Si el pipeline no está disponible (driver
        // antiguo, MC_NO_GPU_WORLD=1) devuelve None y se usa el camino
        // anterior con draw_mesh + material «cutout».
        if let Some(drawn_gpu) = self.world_gpu.render(
            &self.meshes,
            &self.atlas,
            frustum.as_ref(),
            self.cam.matrix(),
            eye,
            fog,
            wind,
            cloud,
            atmo,
            sky_view,
            rt_pass.map(|pass| (pass, (sr, sg, sb))),
            &self.chunk_stream.active,
            self.world.chunk_positions(),
        ) {
            drawn = drawn_gpu;
            // Mallas sin textura (raíles con color de vértice): las dibuja
            // macroquad (textura blanca) en el mismo orden de siempre.
            gl_use_default_material();
            for chunk_meshes in self.meshes.iter() {
                for m in chunk_meshes.iter() {
                    if m.texture.is_none()
                        && !m.vertices.is_empty()
                        && !m.indices.is_empty()
                    {
                        draw_mesh(m);
                    }
                }
            }
        } else {
            // Camino de respaldo (macroquads draw_mesh en streaming). Si
            // hay render target (escala <100 %), limpiarlo antes: los
            // draw_mesh se vuelcan después en ese mismo pase.
            if let Some(pass) = rt_pass {
                let mut gl = unsafe { macroquad::window::get_internal_gl() };
                gl.flush();
                gl.quad_context.begin_pass(
                    Some(pass),
                    macroquad::miniquad::PassAction::clear_color(sr, sg, sb, 1.0),
                );
                gl.quad_context.end_render_pass();
            }
            // Bug de flores/bloques con textura transparente: el material
            // por defecto de macroquad escribe profundidad también en los
            // texels con alfa 0/parcial; el material «cutout» (alpha test
            // por `discard`) evita que los texels transparentes tapen la
            // geometría dibujada después.
            if let Some(m) = &self.cutout_material {
                gl_use_material(m);
            } else {
                gl_use_default_material();
            }
            for (ci, chunk_meshes) in self.meshes.iter().enumerate() {
                if !self.chunk_stream.is_active(ci) {
                    continue;
                }
                if let Some(f) = &frustum {
                    let (cx, cz) = self.world.chunk_coords(ci);
                    if !culling::chunk_visible_coords(f, cx, cz) {
                        continue;
                    }
                }
                drawn += 1;
                for m in chunk_meshes.iter() {
                    if !m.vertices.is_empty() {
                        draw_mesh(m);
                    }
                }
            }
        }
        // Volver al material por defecto para fluidos, cielo, entidades…
        gl_use_default_material();
        self.drawn_chunks = drawn;
        // Pase 2: los FLUIDOS de todos los chunks (Fase 11): dibujarlos
        // después de toda la geometría opaca evita ordenar transparencia
        // entre chunks (el agua se ve bien desde cualquier ángulo).
        // Mismo culling que el pase opaco (17E).
        for (ci, chunk_meshes) in self.fluid_meshes.iter().enumerate() {
            if !self.chunk_stream.is_active(ci) {
                continue;
            }
            if let Some(f) = &frustum {
                let (cx, cz) = self.world.chunk_coords(ci);
                if !culling::chunk_visible_coords(f, cx, cz) {
                    continue;
                }
            }
            for m in chunk_meshes.iter() {
                if !m.vertices.is_empty() {
                    draw_mesh(m);
                }
            }
        }
        self.bench_world_ns += t_world.elapsed().as_nanos();

        // Fase 8: Sol, Luna y estrellas (billboards a distancia fija; el
        // test de profundidad los oculta bajo el horizonte tras el terreno).
        // Fase 13C: el Nether NO tiene sol, luna ni estrellas (dimensión
        // de cuevas; wiki The Nether la describe "dimly lit" — su luz
        // viene de lava, glowstone, fuego y portales). Fase 14A: el End
        // tampoco ("starless": sin sol, luna ni estrellas — wiki The End).
        if self.dim == Dim::Overworld {
            self.draw_celestial(eye);
            // Fase 16F (wiki Thunderstorm_2011): el haz del último
            // rayo — una CRUZ de dos planos verticales (mismo esquema
            // de doble bobinado que `cross_geometry` del fuego) en la
            // columna del impacto, visible mientras dura el destello
            // (`flash`, 4 ticks). ROADMAP 16F §5.
            if self.weather.flash > 0 {
                if let Some((bx, by, bz)) = self.weather.last_strike {
                    let a = 0.8 * (self.weather.flash as f32
                        / crate::weather::FLASH_TICKS as f32);
                    let col = Color::new(1.0, 1.0, 0.9, a);
                    let cx = bx as f32 + 0.5;
                    let cz = bz as f32 + 0.5;
                    let y0 = by as f32;
                    let y1 = y0 + 26.0;
                    let w = 0.18;
                    let mut verts: Vec<macroquad::models::Vertex> =
                        Vec::with_capacity(8);
                    let mut idx: Vec<u16> = Vec::with_capacity(24);
                    // (esquina, altura): 0 = base, 1 = techo.
                    let mut plane = |ax: f32, az: f32| {
                        let b = verts.len() as u16;
                        for &(px, pz, py) in &[
                            (cx - ax, cz - az, y0),
                            (cx + ax, cz + az, y0),
                            (cx + ax, cz + az, y1),
                            (cx - ax, cz - az, y1),
                        ] {
                            verts.push(macroquad::models::Vertex::new2(
                                vec3(px, py, pz),
                                vec2(0.0, 0.0),
                                col,
                            ));
                        }
                        // DOBLE bobinado (sin culling de caras — el
                        // haz se ve desde cualquier lado).
                        idx.extend_from_slice(&[
                            b, b + 1, b + 2, b, b + 2, b + 3, b, b + 2, b + 1, b, b + 3,
                            b + 2,
                        ]);
                    };
                    plane(w, w);
                    plane(w, -w);
                    draw_mesh(&macroquad::models::Mesh {
                        vertices: verts,
                        indices: idx,
                        texture: None,
                    });
                }
            }
        }

        // Drops (Fase 4, wiki Item (entity)): los de bloque se dibujan como
        // mini-cubos 0.25 con el atlas; los ítems no-bloque, como billboards
        // con la rejilla de iconos. Balanceo vertical senoidal.
        self.draw_drops();
        // Fase 23: arena/grava cayendo y TNT encendida.
        self.draw_dynamic_blocks();

        // Fase 15A: orbes de experiencia (billboards verdes con pulso).
        self.draw_xp_orbs();

        // Sombras de contacto suaves bajo mobs y jugadores (Fase 6).
        self.draw_contact_shadows();
        // Mobs y flechas (Fase 10; wiki Mob): modelos de cajas originales.
        self.draw_mobs();
        // Multijugador: jugadores remotos (modelos de cajas simples).
        self.draw_remote_players();
        // Partículas procedurales (polvo, esquirlas, ascuas).
        self.draw_particles();

        // Fase 14C: haces de curación cristal → dragón (líneas 3D
        // púrpuras; wiki End Crystal: "The healing beam is not
        // obstructed by entities or blocks").
        self.draw_heal_beams();

        // Vagonetas (Fase 12B; wiki Minecart): modelos de cajas originales.
        self.draw_carts();

        // Bobber + línea de pesca (Fase 18C; wiki Fishing_Rod_2011).
        self.draw_fishing();

        // Bug #1 (MC 1.0): brazo en primera persona + objeto en la mano.
        // Se dibuja EN el pase del mundo (misma cámara): el test de
        // profundidad lo pone delante de la geometría lejana y, como en
        // el vanilla, puede recortarse contra bloques muy próximos.
        if self.screen == menu::Screen::Playing {
            // El brazo/bloque/arco usa el material «cutout» del mundo
            // (huecos transparentes sin escribir profundidad); el sprite
            // 2D del ítem cambia a `hand_item_material` (alpha-test +
            // depth test Always) para dibujarse completo por delante del
            // brazo. Sin shader (driver antiguo) se usa el material por
            // defecto: el juego sigue funcionando.
            if let Some(m) = &self.cutout_material {
                gl_use_material(m);
            } else {
                gl_use_default_material();
            }
            self.draw_hand();
            gl_use_default_material();
        }

        // Contorno del bloque apuntado.
        let hit = self.player.raycast(&self.world);
        if let Some(h) = hit {
            draw_block_outline(h.block.x, h.block.y, h.block.z);
        }
        // Progreso de minado (Fase 6; wiki Breaking): el bloque apuntado se
        // oscurece progresivamente y se le marcan grietas.
        if self.screen == menu::Screen::Playing {
            if let (Some(h), Some((mx, my, mz))) = (hit, self.miner.target) {
                if (h.block.x, h.block.y, h.block.z) == (mx, my, mz)
                    && self.miner.progress > 0.0
                {
                    draw_mining_crack(mx, my, mz, self.miner.progress);
                }
            }
        }
        let hit_id = hit.map(|h| self.world.get(h.block.x, h.block.y, h.block.z));

        // HUD 2D.
        set_default_camera();
        // Escala de render: volcar el mundo 3D del render target a la
        // ventana; el HUD/menús se dibujan después a resolución nativa.
        if let Some(rt) = self.world_rt.clone() {
            let high_ready = self.postprocess_high_material.is_some()
                && self.bloom_bright_material.is_some()
                && self.bloom_blur_material.is_some();
            let active: Option<(Material, bool)> = if postprocess_active {
                match quality {
                    GraphicsQuality::Classic => None,
                    GraphicsQuality::Enhanced => {
                        self.postprocess_material.clone().map(|m| (m, false))
                    }
                    GraphicsQuality::High | GraphicsQuality::Ultra => {
                        if high_ready {
                            self.postprocess_high_material.clone().map(|m| (m, true))
                        } else {
                            self.postprocess_material.clone().map(|m| (m, false))
                        }
                    }
                }
            } else {
                None
            };
            if let Some((mat, is_high)) = active {
                let texel = [
                    1.0 / rt.texture.width().max(1.0),
                    1.0 / rt.texture.height().max(1.0),
                ];
                let u = visuals.postprocess_uniforms(
                    self.frame as f32 / 60.0,
                    texel,
                    screen_fx,
                    sun_params,
                    ultra_params,
                );
                if is_high {
                    if let Some(bloom_tex) = self.run_bloom_chain(&rt.texture, u.bloom_params) {
                        mat.set_texture("BloomTex", bloom_tex);
                    }
                }
                mat.set_uniform("GradeTint", u.grade_tint);
                mat.set_uniform("GradeAdjust", u.grade_adjust);
                mat.set_uniform("WaterColor", u.water_color);
                mat.set_uniform("FxParams", u.fx_params);
                mat.set_uniform("BloomParams", u.bloom_params);
                mat.set_uniform("DetailParams", u.detail_params);
                mat.set_uniform("ScreenFx", u.screen_fx);
                mat.set_uniform("TexelSize", u.texel_size);
                mat.set_uniform("SunParams", u.sun_params);
                mat.set_uniform("UltraParams", u.ultra_params);
                gl_use_material(&mat);
                draw_texture_ex(
                    &rt.texture,
                    0.0,
                    0.0,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(vec2(screen_width(), screen_height())),
                        flip_y: true,
                        ..Default::default()
                    },
                );
                gl_use_default_material();
            } else {
                draw_texture_ex(
                    &rt.texture,
                    0.0,
                    0.0,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(vec2(screen_width(), screen_height())),
                        flip_y: true,
                        ..Default::default()
                    },
                );
            }
        }
        // Fase 11: overlays de inmersión — bajo el agua, velo azul
        // (wiki Water: la vista bajo el agua es azulada); ardiendo, velo
        // rojizo (wiki Fire). El velo NO tapa el HUD (se dibuja antes).
        // Con el postproceso Mejorado el velo y la ondulación subacuáticos
        // ya los aplica el shader 2D al mundo; se omite el rectángulo para
        // no duplicar el tinte.
        if underwater && !postprocess_active {
            draw_rectangle(
                0.0,
                0.0,
                screen_width(),
                screen_height(),
                Color::new(0.04, 0.13, 0.42, 0.35),
            );
        }
        if self.player.burning > 0.0 && !postprocess_active {
            draw_rectangle(
                0.0,
                0.0,
                screen_width(),
                screen_height(),
                Color::new(0.85, 0.28, 0.02, 0.22),
            );
        }
        // Fase 13C (wiki Nether Portal): velo PÚRPURA mientras se carga
        // el teletransporte dentro del portal ("stands in a Nether
        // portal block for a few seconds"); la opacidad crece con la
        // carga. Salir del portal antes lo cancela (la carga se resetea).
        if self.portal_charge > 0.0 && !self.player.dead {
            let t = (self.portal_charge / nether::PORTAL_CHARGE_SECONDS).clamp(0.0, 1.0);
            draw_rectangle(
                0.0,
                0.0,
                screen_width(),
                screen_height(),
                Color::new(0.45, 0.08, 0.65, 0.16 + 0.40 * t),
            );
        }
        // Fase 16F (wiki Rain/Weather/Snow): precipitación en screen
        // space (rayas de lluvia o puntos de nieve según la columna
        // del jugador) + destello blanco del rayo. ROADMAP 16F §5.
        self.draw_weather_screen_fx();
        // Multijugador: etiquetas de nombre encima de los jugadores
        // remotos (proyectadas de mundo a pantalla).
        self.draw_remote_player_names();
        // Corrección B2 (como Java 1.0: la capa HUD solo se dibuja en
        // partida; las pantallas de GUI/menús la sustituyen): antes se
        // llamaba a draw_hud SIEMPRE y corazones/hambre/hotbar/mira/
        // ayuda asomaban detrás de inventarios, cofres, hornos, pausa…
        if self.screen == menu::Screen::Playing {
            let debug = if self.debug_hud {
                let (px, py, pz) = (self.player.pos.x, self.player.pos.y, self.player.pos.z);
                let cell = (px.floor() as i32, py.floor() as i32, pz.floor() as i32);
                Some(DebugOverlayInfo {
                    fps: get_fps() as f32,
                    frame_ms: get_frame_time() * 1000.0,
                    fps_limit: self.fps_limit,
                    render_scale_pct: self.render_scale_pct,
                    pos: (px, py, pz),
                    chunk: (cell.0.div_euclid(16), cell.2.div_euclid(16)),
                    dim: self.dim.name(),
                    clock: crate::time::clock_string(self.time.tick),
                    tick: self.time.tick,
                    light: self.world.light_at(cell.0, cell.1, cell.2, sky),
                    sky,
                    gpu_active: self.world_gpu.is_gpu_active(),
                    drawn_chunks: self.drawn_chunks,
                    biome: self
                        .world
                        .biome_at(cell.0, cell.2)
                        .label(),
                    active_chunks: self.active_chunks,
                    total_chunks: self.world.chunk_count(),
                })
            } else {
                None
            };
            draw_hud(
                &self.atlas,
                &self.item_icons,
                if self.hardcore {
                    &self.hearts_gold
                } else {
                    &self.hearts
                },
                &self.armor_tex,
                &self.hunger,
                &self.food,
                &self.player,
                &self.inventory,
                self.slot,
                hit,
                hit_id,
                self.sens_mult,
                debug.as_ref(),
                self.screen,
            );
            self.draw_device_overlay();
            // Estado multijugador (conectado o último aviso) arriba a la
            // izquierda, con las versiones de cliente y servidor siempre
            // visibles y el error de versión resaltado en rojo.
            if !self.mp_status.is_empty() || self.net.is_connected() {
                let connected = self.net.is_connected();
                let line = if connected {
                    let names: Vec<String> = self
                        .net
                        .remote_players()
                        .map(|r| r.name.clone())
                        .collect();
                    let me = self.net.local_name();
                    let role = self.net.local_role().name();
                    if names.is_empty() {
                        format!(
                            "Multijugador · {} · {} [{}] (solo tú)",
                            self.mp_server_label, me, role
                        )
                    } else {
                        format!(
                            "Multijugador · {} · {} jugadores [{}] (tú: {}; {})",
                            self.mp_server_label,
                            self.net.player_count(),
                            role,
                            me,
                            names.join(", ")
                        )
                    }
                } else {
                    self.mp_status.clone()
                };
                let row = if self.mp_status.starts_with("Error")
                    || self.mp_status.contains("ERROR DE VERSIÓN")
                    || self.mp_status.contains("ERROR:")
                {
                    1u8
                } else {
                    2u8
                };
                let line2 = if connected {
                    let sv = if self.mp_server_version.is_empty() {
                        "desconocida"
                    } else {
                        self.mp_server_version.as_str()
                    };
                    let ok = net::versions_compatible(save::GAME_VERSION, sv)
                        && self.mp_server_protocol == net::PROTOCOL_VERSION;
                    if ok {
                        format!(
                            "Cliente: MineRust v{}  ·  Servidor: MineRust v{}  ·  protocolo v{}  ·  VERSIONES OK",
                            save::GAME_VERSION, sv, self.mp_server_protocol
                        )
                    } else {
                        format!(
                            "ERROR DE VERSIÓN: cliente MineRust v{} != servidor MineRust v{} (protocolo cliente v{}, servidor v{})",
                            save::GAME_VERSION,
                            sv,
                            net::PROTOCOL_VERSION,
                            self.mp_server_protocol
                        )
                    }
                } else if !self.mp_status.contains("ERROR DE VERSIÓN") {
                    format!(
                        "Cliente: MineRust v{} (protocolo v{})  ·  sin servidor conectado",
                        save::GAME_VERSION,
                        net::PROTOCOL_VERSION
                    )
                } else {
                    String::new()
                };
                let col = if row == 1 {
                    Color::new(1.0, 0.80, 0.76, 1.0)
                } else {
                    Color::new(0.92, 1.0, 0.93, 1.0)
                };
                let col2 = if connected
                    && net::versions_compatible(save::GAME_VERSION, &self.mp_server_version)
                    && self.mp_server_protocol == net::PROTOCOL_VERSION
                {
                    Color::new(0.68, 1.0, 0.76, 1.0)
                } else {
                    Color::new(1.0, 0.62, 0.56, 1.0)
                };
                let bg = if row == 1 {
                    Color::new(0.20, 0.03, 0.03, 0.86)
                } else {
                    Color::new(0.02, 0.04, 0.06, 0.78)
                };
                let w1 = measure_text(&line, None, 16, 1.0).width;
                let w2 = if row == 2 && !line2.is_empty() {
                    measure_text(&line2, None, 15, 1.0).width
                } else {
                    0.0
                };
                let bw = w1.max(w2) + 20.0;
                let bh = if row == 2 && !line2.is_empty() { 46.0 } else { 26.0 };
                draw_rectangle(6.0, 6.0, bw, bh, bg);
                draw_rectangle_lines(
                    6.0,
                    6.0,
                    bw,
                    bh,
                    1.5,
                    if row == 1 {
                        Color::new(1.0, 0.42, 0.36, 1.0)
                    } else {
                        Color::new(0.45, 0.72, 0.88, 0.8)
                    },
                );
                draw_text(&line, 16.0, 24.0, 16.0, col);
                if row == 2 && !line2.is_empty() {
                    draw_text(&line2, 16.0, 43.0, 15.0, col2);
                }
            }
            draw_net_chat_overlay(self);
        }

        // Fase 14C (wiki Ender Dragon): barra del jefe mientras el
        // dragón esté vivo (en cualquier pantalla: el mundo congelado
        // la mantiene visible, como en vanilla).
        if let Some(hp) = self.mobs.dragon_health() {
            draw_boss_bar(hp);
        }

        // Overlay de menús (menú principal / pausa / opciones) encima de todo.
        if self.screen == menu::Screen::Credits {
            // Fase 14C: créditos del End (texto original; el mundo
            // queda congelado detrás).
            draw_credits(self);
        } else if self.screen != menu::Screen::Playing {
            menu::draw_menu(self);
        }
        // Pantalla de inventario (Fase 4): overlay encima del mundo.
        if self.screen == menu::Screen::Inventory {
            inventory_ui::draw_inventory(self);
        }
        // Mesa de trabajo (Fase 5): overlay encima del mundo.
        if self.screen == menu::Screen::CraftingTable {
            inventory_ui::draw_crafting_table(self);
        }
        // Horno (Fase 7): overlay encima del mundo.
        if self.screen == menu::Screen::Furnace {
            inventory_ui::draw_furnace(self);
        }
        // Cofre (Fase 12C): overlay encima del mundo (bloque Chest o
        // vagoneta con cofre comparten la GUI de 27 ranuras).
        if self.screen == menu::Screen::Chest {
            inventory_ui::draw_chest(self);
        }
        // Mesa de encantamiento (Fase 15A): overlay encima del mundo.
        if self.screen == menu::Screen::EnchantingTable {
            inventory_ui::draw_enchanting(self);
        }
        // Mesa de brewing (Fase 15B): overlay encima del mundo.
        if self.screen == menu::Screen::BrewingStand {
            inventory_ui::draw_brewing(self);
        }
        // Árbol de logros (Fase 17D; wiki Achievement): overlay a
        // pantalla completa (fondo procedural + rejilla de iconos con
        // líneas de prerrequisito — ROADMAP 17D §5). Encima del
        // oscurecido de draw_menu (que para esta pantalla no pinta).
        if self.screen == menu::Screen::Achievements {
            achievements::draw_tree(self);
        }
        // Popup «¡Logro conseguido!» (Fase 17D): parte de la capa HUD
        // (esquina superior derecha). Corrección B5 (como Java 1.0: el
        // popup vive en el HUD y no en las pantallas de GUI): solo se
        // dibuja en Playing; su temporizador sí avanza siempre (ver
        // bucle principal), así que nunca queda congelado ni tapa el
        // contador de Logros, títulos de pausa u otros botones.
        if self.screen == menu::Screen::Playing {
            achievements::draw_popup(self);
        }
        self.frame += 1;
        (hit, hit_id)
    }

    /// Fase 23: cubos de arena/grava cayendo y de TNT encendida (la TNT
    /// parpadea en blanco en los últimos instantes, como en 1.0).
    fn draw_dynamic_blocks(&self) {
        if self.world.falling_blocks.is_empty() && self.world.primed_tnt.is_empty() {
            return;
        }
        let mut verts: Vec<macroquad::models::Vertex> = Vec::new();
        let mut idx: Vec<u16> = Vec::new();
        let mut add_cube = |center: Vec3, tiles: [usize; 3]| {
            let (mut v, i) = meshing::mini_cube(center, 0.98, tiles);
            let base = verts.len() as u16;
            verts.append(&mut v);
            for ix in i {
                idx.push(ix + base);
            }
        };
        for fb in &self.world.falling_blocks {
            let def = blocks::def(fb.block);
            add_cube(
                vec3(fb.x as f32 + 0.5, fb.y as f32 + 0.5, fb.z as f32 + 0.5),
                [def.tiles[0], def.tiles[1], def.tiles[2]],
            );
        }
        let tnt_tiles = [
            blocks::tile::TNT_TOP,
            blocks::tile::TNT_SIDE,
            blocks::tile::TNT_BOTTOM,
        ];
        for t in &self.world.primed_tnt {
            add_cube(vec3(t.x, t.y, t.z), tnt_tiles);
        }
        if !verts.is_empty() {
            let m = macroquad::models::Mesh {
                vertices: verts,
                indices: idx,
                texture: Some(self.atlas.weak_clone()),
            };
            draw_mesh(&m);
        }
        for t in &self.world.primed_tnt {
            if (t.fuse / 4) % 2 == 0 {
                draw_cube(
                    vec3(t.x, t.y, t.z),
                    vec3(0.99, 0.99, 0.99),
                    None,
                    Color::new(1.0, 1.0, 1.0, 0.32),
                );
            }
        }
    }

    /// Fase 23 (wiki Compass_2011 / Clock_2011): aguja de la brújula
    /// (apunta al spawn) y marcador del reloj (hora del mundo) dibujados
    /// sobre la ranura seleccionada de la hotbar. En Nether/End ambos
    /// giran erráticamente, como en 1.0.
    fn draw_device_overlay(&self) {
        let sel = self.inventory.selected(self.slot);
        if sel.is_empty() || (sel.item != items::COMPASS && sel.item != items::CLOCK) {
            return;
        }
        let sw = screen_width();
        let sh = screen_height();
        let slot = 48.0f32;
        let gap = 5.0f32;
        let n = inventory::HOTBAR_SLOTS as f32;
        let total = n * slot + (n - 1.0) * gap;
        let start_x = (sw - total) / 2.0;
        let bar_y = sh - slot - 18.0;
        let x = start_x + self.slot as f32 * (slot + gap);
        let c = vec2(x + slot / 2.0, bar_y + slot / 2.0);
        let spin = (get_time() as f32 * 7.0).rem_euclid(std::f32::consts::TAU);
        if sel.item == items::COMPASS {
            let ang = if self.dim == Dim::Overworld {
                compass_angle(
                    self.player.pos.x,
                    self.player.pos.z,
                    self.player.yaw,
                    self.spawn.x,
                    self.spawn.z,
                )
            } else {
                spin
            };
            let dir = vec2(ang.sin(), -ang.cos());
            let r = 12.0;
            draw_line(
                c.x - dir.x * r * 0.6,
                c.y - dir.y * r * 0.6,
                c.x + dir.x * r,
                c.y + dir.y * r,
                3.0,
                Color::new(0.88, 0.12, 0.12, 1.0),
            );
            draw_circle_lines(c.x, c.y, r, 1.5, Color::new(0.95, 0.95, 0.95, 0.9));
        } else {
            let ang = if self.dim == Dim::Overworld {
                clock_angle(self.time.tick)
            } else {
                spin
            };
            let dir = vec2(ang.sin(), -ang.cos());
            draw_circle_lines(c.x, c.y, 12.0, 1.5, Color::new(0.98, 0.86, 0.35, 1.0));
            draw_line(
                c.x,
                c.y,
                c.x + dir.x * 10.0,
                c.y + dir.y * 10.0,
                3.0,
                Color::new(1.0, 0.92, 0.45, 1.0),
            );
            draw_circle(c.x, c.y, 2.0, Color::new(0.25, 0.25, 0.3, 1.0));
        }
    }

    /// Mallado y dibujo de los drops del mundo (Fase 4). Se reconstruye cada
    /// frame porque los drops se mueven; son pocas entidades, el coste es
    /// despreciable. Bloques -> mini-cubos (atlas); ítems -> billboard
    /// (rejilla de iconos).
    fn draw_drops(&mut self) {
        if self.drops.is_empty() {
            return;
        }
        // Base horizontal de la cámara (para los billboards). OJO: la
        // derecha correcta es (cos yaw, 0, +sin yaw) —la misma de
        // `Player::right`—; con el signo de sin invertido los iconos se
        // espejaban al mirar al este/oeste.
        let yaw = self.player.yaw;
        let right = vec3(yaw.cos(), 0.0, yaw.sin());
        let up = vec3(0.0, 1.0, 0.0);

        let mut block_verts: Vec<macroquad::models::Vertex> = Vec::new();
        let mut block_idx: Vec<u16> = Vec::new();
        let mut item_verts: Vec<macroquad::models::Vertex> = Vec::new();
        let mut item_idx: Vec<u16> = Vec::new();

        for d in &self.drops.drops {
            // Fase 13C: solo se dibujan los drops de la dimensión activa
            // (los de la otra están congelados con el jugador ausente).
            if d.dim != self.dim {
                continue;
            }
            // Balanceo flotante (wiki Item (entity): los ítems flotan).
            let bob = (d.age * 3.0).sin() * 0.05;
            let center = vec3(d.pos.x, d.pos.y + bob, d.pos.z);
            if let Some(bid) = items::to_block(d.item) {
                let def = blocks::def(bid);
                let (mut v, i) = meshing::mini_cube(
                    center,
                    drops::DROP_SIZE,
                    [def.tiles[0], def.tiles[1], def.tiles[2]],
                );
                let base = block_verts.len() as u16;
                block_verts.append(&mut v);
                for &ix in &i {
                    block_idx.push(ix + base);
                }
            } else if let Some(icon) = items::icon_index(d.item) {
                let (u0, v0, u1, v1) = textures::item_icon_uv(icon);
                let h = drops::DROP_HALF + 0.03; // un pelín más grande que el hitbox
                let base = item_verts.len() as u16;
                // Cuatro esquinas del billboard (siempre mira a la cámara).
                // UV en el mismo orden que las esquinas (v0 = fila
                // SUPERIOR del icono; antes iba invertido en vertical).
                let corners = [
                    (-1.0, -1.0, u0, v1),
                    (1.0, -1.0, u1, v1),
                    (1.0, 1.0, u1, v0),
                    (-1.0, 1.0, u0, v0),
                ];
                for &(sx, sy, u, v) in &corners {
                    let pos = center + right * (sx * h) + up * (sy * h);
                    item_verts.push(macroquad::models::Vertex::new2(
                        pos,
                        vec2(u, v),
                        WHITE,
                    ));
                }
                item_idx.extend_from_slice(&[
                    base,
                    base + 1,
                    base + 2,
                    base,
                    base + 2,
                    base + 3,
                ]);
            }
        }

        if !block_verts.is_empty() {
            let m = macroquad::models::Mesh {
                vertices: block_verts,
                indices: block_idx,
                texture: Some(self.atlas.weak_clone()),
            };
            draw_mesh(&m);
        }
        if !item_verts.is_empty() {
            let m = macroquad::models::Mesh {
                vertices: item_verts,
                indices: item_idx,
                texture: Some(self.item_icons.weak_clone()),
            };
            draw_mesh(&m);
        }
    }

    /// Fase 15A (wiki Experience): orbes de experiencia — pequeños
    /// billboards VERDES con pulso que miran a la cámara (el juego no
    /// tiene partículas: decisión documentada en el ROADMAP 15A). Solo
    /// se dibujan los de la dimensión activa; balanceo vertical por
    /// orbe (desfasado por su valor, determinista).
    fn draw_xp_orbs(&self) {
        if self.mobs.xp.is_empty() {
            return;
        }
        let yaw = self.player.yaw;
        let right = vec3(yaw.cos(), 0.0, yaw.sin());
        let up = vec3(0.0, 1.0, 0.0);
        let t = get_time() as f32;
        // Pulso verde-amarillo (los orbes de XP parpadean en el real).
        let pulse = 0.75 + 0.25 * (t * 6.0).sin();
        let col = col((0.45 * pulse, 0.95 * pulse, 0.20 * pulse));
        let h = 0.11; // medio lado del quad.
        let mut verts: Vec<macroquad::models::Vertex> = Vec::new();
        let mut idx: Vec<u16> = Vec::new();
        for o in &self.mobs.xp.orbs {
            if o.dim != self.dim {
                continue;
            }
            let bob = (t * 3.0 + o.value as f32 * 0.7).sin() * 0.04;
            let center = vec3(o.pos.x, o.pos.y + bob, o.pos.z);
            let base = verts.len() as u16;
            for &(sx, sy) in &[(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                verts.push(macroquad::models::Vertex::new2(
                    center + right * (sx * h) + up * (sy * h),
                    vec2(0.0, 0.0),
                    col,
                ));
            }
            idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        if verts.is_empty() {
            return;
        }
        let m = macroquad::models::Mesh {
            vertices: verts,
            indices: idx,
            texture: None,
        };
        draw_mesh(&m);
    }

    /// Dibuja los mobs y las flechas (Fase 10; wiki Mob): modelos de cajas
    /// ORIGINALES (diseños propios, no copias de las skins de Mojang)
    /// construidos como una malla de cubos rotados por el yaw del mob.
    /// Bebé = escala 0.5; el creeper con mecha parpadea en blanco; el mob
    /// en llamas recibe un tinte naranja. Las flechas son cubos finos.
    fn draw_mobs(&mut self) {
        if self.mobs.is_empty()
            && self.mobs.arrows().is_empty()
            && self.mobs.fireballs().is_empty()
            && self.mobs.pearls().is_empty()
            && self.mobs.eyes().is_empty()
            && self.mobs.splashes().is_empty()
        {
            return;
        }
        let alpha = self.mobs.interp_alpha();
        for m in self.mobs.mobs() {
            let flash = m.kind == mobs::MobKind::Creeper
                && m.fuse.is_some()
                && (self.mobs.ticks / 4) % 2 == 0;
            // Movimiento fluido: los mobs simulan a 20 Hz pero se dibujan
            // interpolados entre `prev_pos` y `pos` con el alpha del frame.
            let (pos, yaw) = m.pose_at(alpha);
            let hurt = m.hurt_amount(alpha);
            draw_mob_model(m, flash, pos, yaw, hurt);
        }
        for a in self.mobs.arrows() {
            draw_cube(
                a.pos,
                vec3(0.07, 0.07, 0.55),
                None,
                Color::new(0.78, 0.78, 0.82, 1.0),
            );
        }
        // Fase 13D: fireballs de Ghast (naranja, 0.45) y de Blaze
        // (amarillo, 0.3). Los desviados parpadean más pálidos.
        for fb in self.mobs.fireballs() {
            let (size, base) = match fb.kind {
                mobs::FireballKind::Ghast => (0.45f32, FIREBALL_GHAST),
                mobs::FireballKind::Blaze => (0.30f32, FIREBALL_BLAZE),
            };
            let c = if fb.deflected {
                Color::new(base.0, base.1 * 1.15, base.2 + 0.15, 1.0)
            } else {
                col(base)
            };
            draw_cube(fb.pos, vec3(size, size, size), None, c);
        }
        // Fase 14B: perlas de Ender (verde azulado, 0.2) y ojos de
        // Ender (púrpura, 0.25) lanzados por el jugador.
        for pl in self.mobs.pearls() {
            draw_cube(pl.pos, vec3(0.2, 0.2, 0.2), None, col(PEARL_COL));
        }
        for ey in self.mobs.eyes() {
            draw_cube(ey.pos, vec3(0.25, 0.25, 0.25), None, col(EYE_THROWN_COL));
        }
        // Fase 15C: Splash Potions lanzadas por el jugador (cubo 0.2
        // teñido con el color del líquido de cada splash).
        for sp in self.mobs.splashes() {
            let c = potions::splash_color(sp.item);
            draw_cube(
                sp.pos,
                vec3(0.2, 0.2, 0.2),
                None,
                col((
                    c[0] as f32 / 255.0,
                    c[1] as f32 / 255.0,
                    c[2] as f32 / 255.0,
                )),
            );
        }
    }

    /// Fase 14C: haz de curación cristal → dragón. Se dibuja una línea
    /// 3D púrpura por cada cristal VIVO a ≤ [`mobs::CRYSTAL_HEAL_RANGE`]
    /// de un dragón vivo (el tick solo cura en ese rango; el haz
    /// visualiza esa curación). Wiki End Crystal: "The healing beam is
    /// not obstructed by entities or blocks" — sin línea de visión.
    fn draw_heal_beams(&self) {
        let dcenter = match self
            .mobs
            .mobs()
            .iter()
            .find(|m| m.kind == mobs::MobKind::EnderDragon && m.health > 0)
        {
            Some(d) => d.pos + vec3(0.0, 1.5, 0.0),
            None => return,
        };
        for m in self.mobs.mobs() {
            if m.kind != mobs::MobKind::EndCrystal || m.health <= 0 {
                continue;
            }
            let ccenter = m.pos + vec3(0.0, 0.4, 0.0);
            if (dcenter - ccenter).length() <= mobs::CRYSTAL_HEAL_RANGE {
                draw_line_3d(ccenter, dcenter, Color::new(0.72, 0.30, 0.95, 0.8));
            }
        }
    }

    /// Jugadores remotos con skin básica original: cabeza con cara por
    /// defecto (ojos, pupilas, boca y pelo), torso del color determinista
    /// del jugador, brazos y piernas articulados que se balancean al
    /// caminar y más al esprintar, todo orientado según yaw/pitch.
    /// Partículas procedurales en mundo 3D como billboards mirando a la
    /// cámara (un solo draw call batcheado; depth test normal).
    fn draw_particles(&self) {
        if self.particles.is_empty() {
            return;
        }
        let fwd = (self.cam.target - self.cam.position).normalize_or_zero();
        let right_raw = fwd.cross(vec3(0.0, 1.0, 0.0));
        let right = if right_raw.length_squared() > 1e-6 {
            right_raw.normalize()
        } else {
            self.player.right()
        };
        let up = right.cross(fwd);
        self.particles.draw(right, up);
    }

    /// Sombras de contacto suaves (discos negros con alfa radial) bajo
    /// mobs, jugador local y jugadores remotos. Coste ~0: un mesh pequeño
    /// batcheado; la altura sobre el suelo y la opacidad se adaptan.
    fn draw_contact_shadows(&self) {
        let mut verts: Vec<macroquad::models::Vertex> = Vec::new();
        let mut idx: Vec<u16> = Vec::new();
        let mut add = |x: f32, y: f32, z: f32, radius: f32, alpha: f32| {
            if let Some((top, _)) = crate::particles::surface_below(&self.world, x, y, z, 8) {
                let h = (y - top).max(0.0);
                if h >= 8.0 {
                    return;
                }
                let fade = 1.0 - (h / 8.0) * 0.85;
                push_contact_shadow(
                    &mut verts,
                    &mut idx,
                    x,
                    top + 0.025,
                    z,
                    radius * (0.85 + 0.15 * fade),
                    alpha * fade,
                );
            }
        };
        let alpha = self.mobs.interp_alpha();
        for m in self.mobs.mobs() {
            if m.health <= 0 {
                continue;
            }
            let (pos, _) = m.pose_at(alpha);
            let mut scale = if m.baby { 0.5 } else { 1.0 };
            if m.kind == mobs::MobKind::MagmaCube {
                scale *= [0.2f32, 0.4, 1.0][m.size as usize];
            }
            if m.kind == mobs::MobKind::Slime {
                scale *= [0.25f32, 0.5, 1.0, 2.0][m.size.min(3) as usize];
            }
            let radius = (m.kind.stats().width * 0.55 * scale).clamp(0.20, 2.2);
            add(pos.x, pos.y, pos.z, radius, 0.34);
        }
        if self.screen == menu::Screen::Playing && !self.player.dead {
            let p = self.player.pos;
            add(p.x, p.y, p.z, 0.34, 0.30);
        }
        if self.net.is_connected() {
            for rp in self.net.remote_players() {
                if rp.state.dim != self.dim.as_u8() {
                    continue;
                }
                add(rp.state.x, rp.state.y, rp.state.z, 0.33, 0.30);
            }
        }
        if !verts.is_empty() {
            let mesh = macroquad::models::Mesh {
                vertices: verts,
                indices: idx,
                texture: None,
            };
            draw_mesh(&mesh);
        }
    }

    fn draw_remote_players(&self) {
        if !self.net.is_connected() {
            return;
        }
        let mut verts: Vec<macroquad::models::Vertex> = Vec::new();
        let mut idx: Vec<u16> = Vec::new();
        for rp in self.net.remote_players() {
            if rp.state.dim != self.dim.as_u8() {
                continue;
            }
            let base = vec3(rp.state.x, rp.state.y, rp.state.z);
            let yaw = rp.state.yaw;
            let [right, up, back] = player_axes(yaw);
            let [h_right, h_up, h_back] = player_head_axes(yaw, rp.state.pitch);
            let shirt = Color::new(
                rp.color[0] as f32 / 255.0,
                rp.color[1] as f32 / 255.0,
                rp.color[2] as f32 / 255.0,
                1.0,
            );
            let skin = Color::new(0.85, 0.67, 0.51, 1.0);
            let skin_shadow = Color::new(0.68, 0.50, 0.37, 1.0);
            let hair = Color::new(0.21, 0.13, 0.08, 1.0);
            let pants = Color::new(0.18, 0.22, 0.40, 1.0);
            let shoes = Color::new(0.16, 0.14, 0.13, 1.0);
            let eye_white = Color::new(0.96, 0.96, 0.96, 1.0);
            let eye_dark = Color::new(0.10, 0.10, 0.16, 1.0);
            let mouth = Color::new(0.42, 0.22, 0.19, 1.0);
            let amp = net::swing_amplitude(rp.speed, rp.state.is_sprinting());
            let swing = amp * rp.walk_phase.sin();
            // Brazos y piernas: izquierda/derecha en oposición (marcha
            // natural). Al esprintar la amplitud es mayor.
            let leg_l = swing;
            let leg_r = -swing;
            let arm_l = -swing * 0.92;
            let arm_r = swing * 0.92;
            let limb = |verts: &mut Vec<macroquad::models::Vertex>,
                        idx: &mut Vec<u16>,
                        pivot: Vec3,
                        angle: f32,
                        offset: f32,
                        length: f32,
                        half_w: f32,
                        half_d: f32,
                        color: Color| {
                let axes = player_limb_axes(yaw, angle);
                let center = base + right * pivot.x + up * pivot.y + back * pivot.z
                    - axes[1] * (offset + length * 0.5);
                push_player_box(
                    verts,
                    idx,
                    center,
                    axes,
                    vec3(half_w, length * 0.5, half_d),
                    color,
                );
            };
            // Piernas: pantalón + zapato.
            limb(&mut verts, &mut idx, vec3(-0.125, 0.70, 0.0), leg_l, 0.0, 0.56, 0.115, 0.125, pants);
            limb(&mut verts, &mut idx, vec3(-0.125, 0.70, 0.0), leg_l, 0.56, 0.14, 0.120, 0.135, shoes);
            limb(&mut verts, &mut idx, vec3(0.125, 0.70, 0.0), leg_r, 0.0, 0.56, 0.115, 0.125, pants);
            limb(&mut verts, &mut idx, vec3(0.125, 0.70, 0.0), leg_r, 0.56, 0.14, 0.120, 0.135, shoes);
            // Torso (camiseta del color del jugador).
            push_player_box(
                &mut verts,
                &mut idx,
                base + up * 1.01,
                [right, up, back],
                vec3(0.25, 0.31, 0.14),
                shirt,
            );
            // Brazos: manga + antebrazo/mano.
            limb(&mut verts, &mut idx, vec3(-0.34, 1.29, 0.0), arm_l, 0.0, 0.27, 0.085, 0.100, shirt);
            limb(&mut verts, &mut idx, vec3(-0.34, 1.29, 0.0), arm_l, 0.27, 0.35, 0.078, 0.090, skin);
            limb(&mut verts, &mut idx, vec3(0.34, 1.29, 0.0), arm_r, 0.0, 0.27, 0.085, 0.100, shirt);
            limb(&mut verts, &mut idx, vec3(0.34, 1.29, 0.0), arm_r, 0.27, 0.35, 0.078, 0.090, skin);
            // Cabeza orientada según yaw y pitch (mira hacia donde mira
            // el jugador; un leve giro vertical inclina la cara).
            let head_c = base + up * 1.54;
            push_player_box(
                &mut verts,
                &mut idx,
                head_c,
                [h_right, h_up, h_back],
                vec3(0.21, 0.21, 0.21),
                skin,
            );
            // Pelo: tapa superior, nuca, patillas y flequillo.
            push_player_box(
                &mut verts,
                &mut idx,
                head_c + h_up * 0.205,
                [h_right, h_up, h_back],
                vec3(0.22, 0.035, 0.22),
                hair,
            );
            push_player_box(
                &mut verts,
                &mut idx,
                head_c + h_back * 0.21 - h_up * 0.01,
                [h_right, h_up, h_back],
                vec3(0.22, 0.17, 0.025),
                hair,
            );
            push_player_box(
                &mut verts,
                &mut idx,
                head_c - h_back * 0.205 + h_up * 0.145,
                [h_right, h_up, h_back],
                vec3(0.21, 0.045, 0.018),
                hair,
            );
            for side in [-1.0f32, 1.0] {
                push_player_box(
                    &mut verts,
                    &mut idx,
                    head_c + h_right * (0.205 * side) + h_back * 0.06 + h_up * 0.10,
                    [h_right, h_up, h_back],
                    vec3(0.020, 0.075, 0.13),
                    hair,
                );
            }
            // Cara por defecto en el plano FRONTAL (-back): ojos blancos,
            // pupilas oscuras y boca.
            let face = |verts: &mut Vec<macroquad::models::Vertex>,
                        idx: &mut Vec<u16>,
                        x: f32,
                        y: f32,
                        z: f32,
                        half: Vec3,
                        color: Color| {
                push_player_box(
                    verts,
                    idx,
                    head_c + h_right * x + h_up * y + h_back * z,
                    [h_right, h_up, h_back],
                    half,
                    color,
                );
            };
            for side in [-1.0f32, 1.0] {
                face(&mut verts, &mut idx, side * 0.085, 0.040, -0.213, vec3(0.038, 0.044, 0.008), eye_white);
                face(&mut verts, &mut idx, side * 0.080, 0.034, -0.222, vec3(0.017, 0.026, 0.006), eye_dark);
                // Ceja/marca sutil sobre cada ojo.
                face(&mut verts, &mut idx, side * 0.085, 0.092, -0.214, vec3(0.042, 0.010, 0.006), hair);
            }
            face(&mut verts, &mut idx, 0.0, -0.105, -0.214, vec3(0.065, 0.016, 0.007), mouth);
            // Pequeñas mejillas sombreadas para dar volumen a la cara.
            for side in [-1.0f32, 1.0] {
                face(&mut verts, &mut idx, side * 0.155, -0.045, -0.211, vec3(0.020, 0.030, 0.004), skin_shadow);
            }
        }
        if verts.is_empty() {
            return;
        }
        let mesh = macroquad::models::Mesh {
            vertices: verts,
            indices: idx,
            texture: None,
        };
        draw_mesh(&mesh);
    }

    /// Nombres de jugador encima de la cabeza, proyectados de mundo a
    /// pantalla y dibujados en la pasada 2D (siempre legibles, con fondo
    /// semitransparente). Solo jugadores de la dimensión activa y a una
    /// distancia razonable.
    fn draw_remote_player_names(&self) {
        if !self.net.is_connected() {
            return;
        }
        let sw = screen_width();
        let sh = screen_height();
        if sw <= 0.0 || sh <= 0.0 {
            return;
        }
        for rp in self.net.remote_players() {
            if rp.state.dim != self.dim.as_u8() {
                continue;
            }
            let anchor = vec3(rp.state.x, rp.state.y + 2.08, rp.state.z);
            let dist = (anchor - self.cam.position).length();
            if dist > 96.0 {
                continue;
            }
            let Some(pos) = project_world_to_screen(&self.cam, anchor, sw, sh) else {
                continue;
            };
            let size = (22.0 - dist * 0.09).clamp(11.0, 20.0) as u16;
            let tw = measure_text(&rp.name, None, size, 1.0).width;
            let x = pos.x - tw * 0.5;
            let h = size as f32;
            draw_rectangle(
                x - 5.0,
                pos.y - h - 2.0,
                tw + 10.0,
                h + 5.0,
                Color::new(0.02, 0.02, 0.03, 0.62),
            );
            draw_text(&rp.name, x + 1.0, pos.y + 1.0, h, Color::new(0.0, 0.0, 0.0, 0.85));
            draw_text(&rp.name, x, pos.y, h, Color::new(1.0, 1.0, 1.0, 1.0));
        }
    }

    /// Fase 12B: vagonetas (wiki Minecart): modelos de cajas ORIGINALES
    /// (diseño propio; los assets de Mojang no se distribuyen).
    fn draw_carts(&mut self) {
        for c in self.carts.carts.iter() {
            // Fase 13C: solo las vagonetas de la dimensión activa.
            if c.dim != self.dim {
                continue;
            }
            draw_cart_model(c);
        }
    }

    /// Bobber y línea de pesca (Fase 18C; ROADMAP 18C §3; wiki
    /// Fishing_Rod_2011): el bobber son DOS cajas pequeñas (mitad
    /// inferior BLANCA / superior ROJA — 0.2 bloques en total, SIN
    /// tiles del atlas) y la línea es `draw_line_3d` desde la punta
    /// de la caña (ojos + forward×0.55 − up×0.25) hasta el bobber.
    /// El bobbleo en agua (seno) y el hundimiento de la picada
    /// ([`crate::fishing::BITE_SINK`]) son SOLO VISUALES — la
    /// física vive en `fishing.rs`.
    fn draw_fishing(&self) {
        let bob = match self.fishing {
            Some(b) => b,
            None => return,
        };
        // Offset visual: bobbleo en agua / hundimiento al picar.
        let mut y = bob.pos.y;
        match bob.state {
            crate::fishing::BobberState::Water => {
                y += 0.05 * (self.frame as f32 * 0.2).sin();
            }
            crate::fishing::BobberState::Bite => {
                y -= crate::fishing::BITE_SINK;
            }
            crate::fishing::BobberState::Flying | crate::fishing::BobberState::Stuck => {}
        }
        let center = vec3(bob.pos.x, y, bob.pos.z);
        // Mitad blanca (abajo) + roja (arriba): cada una 0.2×0.1×0.2.
        draw_cube(
            center - vec3(0.0, 0.05, 0.0),
            vec3(0.2, 0.1, 0.2),
            None,
            Color::new(0.94, 0.94, 0.94, 1.0),
        );
        draw_cube(
            center + vec3(0.0, 0.05, 0.0),
            vec3(0.2, 0.1, 0.2),
            None,
            Color::new(0.78, 0.16, 0.12, 1.0),
        );
        // Línea: punta de la caña → bobber.
        let eye = self.player.eye_pos();
        let fwd = self.player.forward();
        let tip = eye + fwd * 0.55 - vec3(0.0, 0.25, 0.0);
        draw_line_3d(tip, center, Color::new(0.85, 0.85, 0.88, 0.8));
    }

    /// Brazo y objeto en la mano en primera persona (bug #1; wiki
    /// Item_2011: los ítems son sprites 2D en el inventario pero 3D en
    /// el mundo — el bloque en la mano es un CUBO 3D con texturas del
    /// atlas y el ítem no-bloque, un quad con su icono mirando a la
    /// cámara). Diseño de cajas ORIGINAL: brazo de color piel que rota
    /// `self.swing` radianes alrededor del eje derecho de la vista
    /// (minado, ataque, clic derecho). Se dibuja en el pase del mundo
    /// (misma cámara): la profundidad lo pone delante y, como en el
    /// vanilla 1.0, puede recortarse contra bloques muy próximos.
    fn draw_hand(&self) {
        // Base de la vista desde yaw/pitch (misma convención que
        // `Player::forward`): f adelante, r derecha horizontal (la de
        // `Player::right`: (cos yaw, 0, +sin yaw)), u arriba.
        let yaw = self.player.yaw;
        let pitch = self.player.pitch;
        let cp = pitch.cos();
        let f = vec3(yaw.sin() * cp, pitch.sin(), -yaw.cos() * cp);
        let r = self.player.right();
        let u = r.cross(f);
        let eye = self.player.eye_pos();

        // Golpeo: fase 0..1 durante SWING_DUR; la amplitud sigue una
        // curva senoidal (la punta sube y vuelve). En reposo => theta 0.
        let theta = if self.swing > 0.0 {
            let phase = 1.0 - self.swing / SWING_DUR;
            SWING_AMP * (std::f32::consts::PI * phase).sin()
        } else {
            0.0
        };
        let (st, ct) = (theta.sin(), theta.cos());
        // Ejes del brazo rotados theta alrededor de r: d = eje del brazo
        // (la punta sube con theta), v = dirección perpendicular que gira
        // con el brazo (la "parte de arriba"), s = eje de rotación
        // (invariante). (d, s, v) es ortonormal con la misma handedness
        // que (f, r, u) porque theta es una rotación propia.
        let d = f * ct + u * st;
        let v = u * ct - f * st;
        let s = r;

        // Muñeca en la esquina inferior-derecha de la pantalla, algo por
        // delante del ojo: con fovy 70° y aspect 16:9 la punta del brazo
        // cae cerca del centro-inferior (como la mano de MC 1.0).
        let pivot = eye + r * 0.50 - u * 0.40 + f * 0.30;
        let len = 0.79_f32; // longitud del brazo
        let w = 0.22_f32; // sección cuadrada

        // --- Malla del brazo (caja de color piel, sombreado por cara) ---
        // Convención de quad: esquinas p0..p3 en sentido antihorario
        // vistas DESDE FUERA (e1 × e2 = normal exterior), índices
        // [0,1,2, 0,2,3] — la misma de los billboards de `draw_drops`.
        let mut verts: Vec<macroquad::models::Vertex> = Vec::with_capacity(24);
        let mut idx: Vec<u16> = Vec::with_capacity(36);
        // Tono de piel: recreación original (estilo Steve, años 2011).
        let skin = [0.97_f32, 0.71, 0.55];
        let mut face = |o: Vec3, e1: Vec3, e2: Vec3, shade: f32| {
            let base = verts.len() as u16;
            let col = Color::new(skin[0] * shade, skin[1] * shade, skin[2] * shade, 1.0);
            for &(a, b) in &[(0.0_f32, 0.0_f32), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                verts.push(macroquad::models::Vertex::new2(
                    o + e1 * a + e2 * b,
                    vec2(0.0, 0.0),
                    col,
                ));
            }
            idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        };
        let dl = d * len;
        let sl = s * w;
        let vl = v * w;
        // Extremo de la mano (+d), hombro (−d), arriba (+v), abajo (−v),
        // derecha (+s), izquierda (−s). Sombreado: arriba el más claro,
        // abajo el más oscuro (como las caras del mundo).
        face(pivot + dl - vl * 0.5 - sl * 0.5, vl, sl, 0.88);
        face(pivot - sl * 0.5 - vl * 0.5, sl, vl, 0.60);
        face(pivot - sl * 0.5 + vl * 0.5, sl, dl, 1.00);
        face(pivot - sl * 0.5 - vl * 0.5, dl, sl, 0.48);
        face(pivot + sl * 0.5 - vl * 0.5, dl, vl, 0.76);
        face(pivot - sl * 0.5 - vl * 0.5, vl, dl, 0.66);
        let arm = macroquad::models::Mesh {
            vertices: verts,
            indices: idx,
            texture: None,
        };
        draw_mesh(&arm);

        // --- Objeto en la mano (si la ranura seleccionada trae algo) ---
        let sel = self.inventory.selected(self.slot);
        if sel.is_empty() {
            return;
        }
        // Puño: justo más allá del extremo del brazo.
        let hand = pivot + d * (len + 0.05);
        // Fase 16A (wiki Bow 2011): mientras se CARGA el arco, la mano
        // muestra el modelo caja ORIGINAL (empúñadura + dos brazos
        // curvos) con la cuerda tensa que se retrasa con la carga, en
        // vez del icono. El arco usa la base SIN rotar (f, r, u): no
        // hereda el bamboleo del golpeo.
        if sel.item == items::BOW && self.bow_charging {
            self.draw_bow_model(pivot + f * (len + 0.05), r, u, f);
        } else if let Some(bid) = items::to_block(sel.item) {
            // Bloque en la mano: cubo 3D con las texturas del atlas
            // (wiki Item_2011: los bloques son 3D en la mano). tiles =
            // [arriba, lado, abajo], igual que `meshing::mini_cube`.
            let def = blocks::def(bid);
            let h = 0.17_f32; // semilado
            let c = hand + d * h * 0.6;
            let mut bverts: Vec<macroquad::models::Vertex> = Vec::with_capacity(24);
            let mut bidx: Vec<u16> = Vec::with_capacity(36);
            // (origen, e1, e2, tile, sombra) por cara; winding como el brazo.
            let faces: [(Vec3, Vec3, Vec3, usize, f32); 6] = [
                (c + d * h - v * h - s * h, v * 2.0 * h, s * 2.0 * h, def.tiles[1], 0.76),
                (c - d * h - s * h - v * h, s * 2.0 * h, v * 2.0 * h, def.tiles[1], 0.60),
                (c + v * h - s * h - d * h, s * 2.0 * h, d * 2.0 * h, def.tiles[0], 1.00),
                (c - v * h - s * h - d * h, d * 2.0 * h, s * 2.0 * h, def.tiles[2], 0.48),
                (c + s * h - d * h - v * h, d * 2.0 * h, v * 2.0 * h, def.tiles[1], 0.88),
                (c - s * h - d * h - v * h, v * 2.0 * h, d * 2.0 * h, def.tiles[1], 0.66),
            ];
            for &(o, e1, e2, tile, shade) in &faces {
                let (u0, v0, u1, v1) = textures::tile_uv(tile);
                let base = bverts.len() as u16;
                let col = Color::new(shade, shade, shade, 1.0);
                let uvs = [(u0, v1), (u1, v1), (u1, v0), (u0, v0)];
                for (k, &(a, b)) in [(0.0_f32, 0.0_f32), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
                    .iter()
                    .enumerate()
                {
                    let (uu, vv) = uvs[k];
                    bverts.push(macroquad::models::Vertex::new2(
                        o + e1 * a + e2 * b,
                        vec2(uu, vv),
                        col,
                    ));
                }
                bidx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
            let bm = macroquad::models::Mesh {
                vertices: bverts,
                indices: bidx,
                texture: Some(self.atlas.weak_clone()),
            };
            draw_mesh(&bm);
        } else if let Some(tm) = {
            // Herramientas y armas (pico, hacha, pala, espada, azada en
            // madera/piedra/hierro/oro/diamante): MODELO 3D procedural
            // (cajas de colores) en la mano. Se sitúa en la misma
            // proyección que el sprite pero a media profundidad, por
            // delante del brazo, y se dibuja con el material «cutout»
            // (depth-test normal: las caras del modelo se ocluyen bien).
            let c_old = pivot
                + d * HAND_ITEM_DEPTH
                + v * HAND_ITEM_UP
                + s * HAND_ITEM_RIGHT;
            let origin = eye + (c_old - eye) * HAND_TOOL_SCALE;
            let (rs, rc) = (HAND_ITEM_ROLL.sin(), HAND_ITEM_ROLL.cos());
            let x_axis = s * rc + v * rs;
            let y_axis = v * rc - s * rs;
            let z_axis = x_axis.cross(y_axis);
            hand_tool_geometry(sel.item, origin, x_axis, y_axis, z_axis)
        } {
            draw_mesh(&tm);
        } else if let Some(icon) = items::icon_index(sel.item) {
            // Ítem no-bloque en la mano (comida, palos, materiales…):
            // sprite 2D GRANDE y DELANTE del brazo (corrección «armas
            // enanas»): antes era un quad de 0.36 centrado al final del
            // puño y la cara del brazo lo tapaba casi por completo.
            // Ahora se ancla al brazo (hereda el bamboleo del golpeo)
            // más cerca de la cámara que la cara del puño, con medio
            // lado HAND_ITEM_HALF y girado HAND_ITEM_ROLL en el plano
            // de la vista. UV corregidas (v0 = fila superior del icono;
            // antes se pintaba invertido en vertical).
            let (u0, v0, u1, v1) = textures::item_icon_uv(icon);
            let c = pivot
                + d * HAND_ITEM_DEPTH
                + v * HAND_ITEM_UP
                + s * HAND_ITEM_RIGHT;
            let (rs, rc) = (HAND_ITEM_ROLL.sin(), HAND_ITEM_ROLL.cos());
            let x_axis = s * rc + v * rs;
            let y_axis = v * rc - s * rs;
            let corners = [
                (-1.0_f32, -1.0, u0, v1), // abajo-izquierda
                (1.0, -1.0, u1, v1),      // abajo-derecha
                (1.0, 1.0, u1, v0),       // arriba-derecha
                (-1.0, 1.0, u0, v0),      // arriba-izquierda
            ];
            let mut iverts: Vec<macroquad::models::Vertex> = Vec::with_capacity(4);
            for &(sx, sy, uu, vv) in &corners {
                iverts.push(macroquad::models::Vertex::new2(
                    c + x_axis * (sx * HAND_ITEM_HALF)
                        + y_axis * (sy * HAND_ITEM_HALF),
                    vec2(uu, vv),
                    WHITE,
                ));
            }
            let im = macroquad::models::Mesh {
                vertices: iverts,
                indices: vec![0, 1, 2, 0, 2, 3],
                texture: Some(self.item_icons.weak_clone()),
            };
            // Sobre el brazo y el mundo (depth test Always, sin escribir
            // profundidad): el arma se ve entera en primer plano. Luego
            // se restaura el material «cutout» que espera el llamador.
            if let Some(m) = &self.hand_item_material {
                gl_use_material(m);
            }
            draw_mesh(&im);
            if let Some(m) = &self.cutout_material {
                gl_use_material(m);
            } else {
                gl_use_default_material();
            }
        }
    }

    /// Fase 16A (wiki Bow 2011): modelo caja ORIGINAL del arco en la
    /// mano mientras se carga — empúñadura + dos brazos curvos (cajas
    /// en la base de la mano) + cuerda tensa cuyo punto de tiro se
    /// retrasa con la carga (ratio 0: recta; ratio 1: retrasada).
    /// A carga COMPLETA tiembla: "The Bow also shakes when fully
    /// charged… it seems to not affect your aim" — offset cosético
    /// ±0.02 que NO afecta a la dirección del disparo.
    fn draw_bow_model(&self, c0: Vec3, r: Vec3, u: Vec3, f: Vec3) {
        let ratio = (self.player.bow_charge as f32
            / crate::mobs::BOW_CHARGE_MAX as f32)
            .clamp(0.0, 1.0);
        let t = get_time() as f32;
        let (ox, oy) = if ratio >= 1.0 {
            ((t * 43.0).sin() * 0.02, (t * 37.0).cos() * 0.02)
        } else {
            (0.0, 0.0)
        };
        let c = c0 + r * ox + u * oy;
        // Caja centrada en `oc` con aristas completas (es, ev, ed) en
        // la base (r, u, f); winding antihorario visto DESDE FUERA
        // (e1 × e2 = normal exterior) — misma convención que el brazo.
        let mut verts: Vec<macroquad::models::Vertex> = Vec::with_capacity(24 * 7);
        let mut idx: Vec<u16> = Vec::with_capacity(36 * 7);
        let mut box_at = |oc: Vec3, es: f32, ev: f32, ed: f32, col: Color| {
            let (es_v, ev_v, ed_v) = (r * es, u * ev, f * ed);
            // (esquina, arista1, arista2, sombra): arriba la más
            // clara, abajo la más oscura — convención del brazo.
            let faces: [(Vec3, Vec3, Vec3, f32); 6] = [
                (oc - es_v * 0.5 - ed_v * 0.5 + ev_v * 0.5, es_v, ed_v, 1.00),
                (oc - ed_v * 0.5 - es_v * 0.5 - ev_v * 0.5, ed_v, es_v, 0.55),
                (oc - ev_v * 0.5 - es_v * 0.5 + ed_v * 0.5, ev_v, es_v, 0.85),
                (oc - es_v * 0.5 - ev_v * 0.5 - ed_v * 0.5, es_v, ev_v, 0.65),
                (oc - ed_v * 0.5 - ev_v * 0.5 + es_v * 0.5, ed_v, ev_v, 0.78),
                (oc - ev_v * 0.5 - ed_v * 0.5 - es_v * 0.5, ev_v, ed_v, 0.60),
            ];
            for &(o, e1, e2, shade) in &faces {
                let base = verts.len() as u16;
                let cc = Color::new(col.r * shade, col.g * shade, col.b * shade, col.a);
                for &(a, b) in &[(0.0f32, 0.0f32), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                    verts.push(macroquad::models::Vertex::new2(
                        o + e1 * a + e2 * b,
                        vec2(0.0, 0.0),
                        cc,
                    ));
                }
                idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        };
        let wood = Color::new(0.58, 0.38, 0.20, 1.0);
        let wood_dark = Color::new(0.42, 0.26, 0.12, 1.0);
        // Empúñadura central + dos brazos (cada uno, dos segmentos
        // que curvan hacia delante).
        box_at(c, 0.038, 0.105, 0.038, wood_dark);
        box_at(c + u * 0.075 + f * 0.012, 0.030, 0.055, 0.030, wood);
        box_at(c + u * 0.125 + f * 0.035, 0.026, 0.052, 0.026, wood);
        box_at(c - u * 0.075 + f * 0.012, 0.030, 0.055, 0.030, wood);
        box_at(c - u * 0.125 + f * 0.035, 0.026, 0.052, 0.026, wood);
        // Cuerda tensa: de punta a punta, con el punto de tiro
        // retrasado según la carga. macroquad 0.4 no tiene líneas 3D:
        // cada tramo es una caja FINA con marco propio (ex a lo largo
        // del tramo; ey/ez perpendiculares construidas con la referencia
        // f, que NO es paralela a ningún tramo — los tramos son
        // casi verticales). Winding e1 × e2 = normal exterior.
        let tip_t = c + u * 0.15 + f * 0.035;
        let tip_b = c - u * 0.15 + f * 0.035;
        let pull = c + f * (0.035 - 0.16 * ratio);
        let string_col = Color::new(0.93, 0.93, 0.89, 1.0);
        let mut seg = |a: Vec3, b: Vec3, t: f32| {
            let ex = b - a;
            let ey = ex.cross(f).normalize() * t;
            let ez = ex.cross(ey).normalize() * t;
            // (esquina, arista1, arista2, sombra) por cara.
            let faces: [(Vec3, Vec3, Vec3, f32); 6] = [
                (a - ez * 0.5 + ey * 0.5, ez, ex, 0.85),
                (a - ey * 0.5 - ez * 0.5, ex, ez, 0.60),
                (a - ey * 0.5 + ez * 0.5, ex, ey, 1.00),
                (a + ey * 0.5 - ez * 0.5, ey, ex, 0.55),
                (a + ex - ey * 0.5 - ez * 0.5, ey, ez, 0.75),
                (a - ey * 0.5 - ez * 0.5, ez, ey, 0.65),
            ];
            for &(o, e1, e2, shade) in &faces {
                let base = verts.len() as u16;
                let cc = Color::new(
                    string_col.r * shade,
                    string_col.g * shade,
                    string_col.b * shade,
                    string_col.a,
                );
                for &(s, w) in &[(0.0f32, 0.0f32), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                    verts.push(macroquad::models::Vertex::new2(
                        o + e1 * s + e2 * w,
                        vec2(0.0, 0.0),
                        cc,
                    ));
                }
                idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        };
        seg(tip_t, pull, 0.012);
        seg(pull, tip_b, 0.012);
        let mesh = macroquad::models::Mesh {
            vertices: verts,
            indices: idx,
            texture: None,
        };
        draw_mesh(&mesh);
    }

    /// Dibuja el Sol, la Luna y las estrellas (Fase 8; wiki Daytime: el Sol
    /// y la Luna salen por el ESTE). Billboards (quads que miran a la
    /// cámara) a [`CELESTIAL_DIST`] del ojo; el test de profundidad los
    /// oculta cuando están bajo el horizonte (detrás del terreno). Las
    /// estrellas solo se dibujan de noche (alpha = 1 - día).
    fn draw_celestial(&mut self, eye: Vec3) {
        // Base de la cámara para orientar los quads.
        let fwd = (self.cam.target - self.cam.position).normalize();
        let right = fwd.cross(vec3(0.0, 1.0, 0.0)).normalize();
        let up = right.cross(fwd);

        use macroquad::models::{Mesh, Vertex};
        let mut verts: Vec<Vertex> = Vec::with_capacity((2 + 140) * 4);
        let mut idx: Vec<u16> = Vec::with_capacity((2 + 140) * 6);
        // Quad centrado en `center`, orientado a la cámara, de arista 2*size.
        let mut quad = |center: Vec3, size: f32, color: Color| {
            let base = verts.len() as u16;
            for &(sx, sy) in &[(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                verts.push(Vertex::new2(
                    center + right * (sx * size) + up * (sy * size),
                    vec2(0.0, 0.0),
                    color,
                ));
            }
            idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        };

        // Fase 16F (wiki Weather): con precipitación el cielo está
        // cubierto — el Sol, la Luna y las estrellas NO se ven
        // (ROADMAP 16F §5).
        let celestial_visible = !self.weather.fx(self.dim).precip;
        if celestial_visible {
            // Sol: disco cálido. Luna: disco pálido (dirección opuesta).
            let (sx, sy, sz) = crate::time::sun_dir(self.time.tick);
            quad(eye + vec3(sx, sy, sz) * CELESTIAL_DIST, 20.0, Color::new(1.0, 0.96, 0.78, 1.0));
            let (mx, my, mz) = crate::time::moon_dir(self.time.tick);
            quad(eye + vec3(mx, my, mz) * CELESTIAL_DIST, 12.0, Color::new(0.85, 0.88, 1.0, 1.0));

            // Estrellas: puntos blancos con alpha = noche.
            let night = 1.0 - crate::time::day_factor(self.time.tick);
            if night > 0.05 {
                for &(dx, dy, dz) in crate::time::star_dirs() {
                    quad(
                        eye + vec3(dx, dy, dz) * CELESTIAL_DIST,
                        1.1,
                        Color::new(1.0, 1.0, 1.0, night),
                    );
                }
            }
        }

        let m = Mesh {
            vertices: verts,
            indices: idx,
            texture: None,
        };
        draw_mesh(&m);
    }

    /// Overlay de clima en screen space (Fase 16F; wiki Rain/Weather/
    /// Snow): ~80 rayas de lluvia o puntos de nieve (PRNG determinista
    /// indexado por frame — ROADMAP 16F §5) + destello blanco del rayo
    /// (`flash`). Sólo Overworld con precipitación y si la columna del
    /// OJO está expuesta al cielo (bajo techo no llueve). La columna
    /// del jugador decide el tipo: z < [`COLD_BAND_Z`] nieva.
    fn draw_weather_screen_fx(&self) {
        // Destello del rayo (independiente de la exposición: ilumina
        // toda la pantalla — wiki Thunderstorm: el destello es global).
        if self.weather.flash > 0 {
            let a = 0.5 * (self.weather.flash as f32 / crate::weather::FLASH_TICKS as f32);
            draw_rectangle(
                0.0,
                0.0,
                screen_width(),
                screen_height(),
                Color::new(1.0, 1.0, 0.95, a),
            );
        }
        let fx = self.weather.fx(self.dim);
        if self.dim != Dim::Overworld || !fx.precip {
            return;
        }
        let eye = self.player.eye_pos();
        let exposed = self.world.sky_light_at(
            eye.x.floor() as i32,
            eye.y.floor() as i32,
            eye.z.floor() as i32,
        ) >= 14;
        if !exposed {
            return;
        }
        let sw = screen_width();
        let sh = screen_height();
        let snow = (eye.z.floor() as i32) < crate::weather::COLD_BAND_Z;
        let frame = self.frame as f32;
        for i in 0..80u32 {
            // PRNG determinista indexado por i (splitmix64): la X es
            // FIJA por gota/copos y la caída avanza con el frame —
            // mismo dibujo por frame (determinista para el smoke test).
            let mut h = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            h ^= h >> 31;
            let x0 = ((h >> 32) as f32 / (u32::MAX as f32)) * sw;
            let y0 = ((h >> 8) as f32 / (u32::MAX as f32)) * sh;
            if snow {
                // Punto de nieve: caída lenta + vaivén senoidal.
                let y = (y0 + frame * 1.2).rem_euclid(sh);
                let x = (x0 + (frame * 0.06 + i as f32 * 0.7).sin() * 8.0).rem_euclid(sw);
                draw_rectangle(x, y, 2.5, 2.5, Color::new(1.0, 1.0, 1.0, 0.85));
            } else {
                // Raya de lluvia: caída rápida, ligeramente inclinada.
                let y = (y0 + frame * 11.0).rem_euclid(sh);
                draw_line(
                    x0,
                    y,
                    x0 + 2.0,
                    y + 14.0,
                    1.4,
                    Color::new(0.62, 0.70, 0.88, 0.40),
                );
            }
        }
    }
}

/// Arranca un mundo nuevo (menú "Jugar"/"Jugar — mundo hardcore" y
/// comando IA `new_world [hardcore]`): regenera terreno, spawn, jugador
/// y mallas, y entra en la pantalla de juego. Determinista: la semilla
/// fija produce siempre el mismo mundo.
///
/// Fase 17A (wiki Hardcore): `hardcore=true` crea un mundo hardcore —
/// al morir, fin de juego SIN respawn. Un mundo nuevo NACE sin archivo
/// (`loaded_from_file=false`): el autosave de muerte hardcore no tiene
/// dónde escribir hasta un `save` explícito (aisla la sonda).
pub fn start_new_world(boot: &mut Boot, hardcore: bool) {
    start_new_world_mode(boot, hardcore, GameMode::Survival);
}

/// Como [`start_new_world`] pero eligiendo el modo de juego inicial
/// (mejora 1: «Jugar · mundo creativo»). Hardcore siempre es Survival
/// (variante de supervivencia sin respawn).
pub fn start_new_world_mode(boot: &mut Boot, hardcore: bool, mode: GameMode) {
    let _ = start_new_world_named(boot, hardcore, mode, None);
}

/// Crea un mundo nuevo con nombre (varios mundos con nombre): si `name`
/// es `None` genera un nombre libre tipo «Mundo 1» / «Mundo creativo 1» /
/// «Mundo hardcore 1». La ruta de guardado es determinista dentro de
/// `mundos/` y el archivo NO se escribe hasta guardar. Devuelve el nombre
/// elegido.
pub fn start_new_world_named(
    boot: &mut Boot,
    hardcore: bool,
    mode: GameMode,
    name: Option<&str>,
) -> String {
    start_new_world_named_cheats(boot, hardcore, mode, name, false)
}

/// Como [`start_new_world_named`] pero eligiendo si el mundo nace con
/// trucos activados (opción «Trucos: SÍ/NO» de la pantalla de nombre).
pub fn start_new_world_named_cheats(
    boot: &mut Boot,
    hardcore: bool,
    mode: GameMode,
    name: Option<&str>,
    cheats: bool,
) -> String {
    let world_name = match name {
        Some(n) => save::sanitize_world_name(n),
        None => {
            let prefix = if hardcore {
                "Mundo hardcore"
            } else if mode == GameMode::Creative {
                "Mundo creativo"
            } else {
                "Mundo"
            };
            save::next_world_name_in(save::SAVES_DIR, prefix)
        }
    };
    let save_path = save::named_save_path(&world_name);
    let mut world = World::new(world::WORLD_SEED);
    let spawn_x = (world::WORLD_SIZE_X / 2) as i32;
    let spawn_z = (world::WORLD_SIZE_Z / 2) as i32;
    world.clear_spawn_area(spawn_x, spawn_z);
    let spawn_h = world.height_at(spawn_x as usize, spawn_z as usize);
    let spawn = vec3(spawn_x as f32 + 0.5, spawn_h as f32 + 1.0, spawn_z as f32 + 0.5);

    boot.world = world;
    // Fase 13C/14A (wiki The Nether / The End): un mundo nuevo genera
    // sus DOS mapas alternativos deterministas; el jugador empieza en
    // el Overworld (parks[0] queda `None`: la ranura de la dimensión
    // activa). (drops/carts se recrean abajo con `new()`, que etiqueta
    // dim=Overworld.)
    boot.parks = [
        None,
        Some(World::new_nether(World::nether_seed(world::WORLD_SEED))),
        Some(World::new_end(world::WORLD_SEED)),
    ];
    boot.dim = Dim::Overworld;
    boot.portal_charge = 0.0;
    boot.portal_must_exit = false;
    boot.spawn = spawn;
    let keep_difficulty = boot.player.difficulty;
    let mut player = Player::new(spawn);
    player.difficulty = keep_difficulty;
    if !hardcore && mode == GameMode::Creative {
        player.set_mode(GameMode::Creative);
    }
    boot.player = player;
    boot.net.disconnect();
    boot.mp_server_label.clear();
    boot.mp_server_version.clear();
    boot.mp_server_protocol = 0;
    boot.mp_status.clear();
    boot.net_state_ms = 0;
    for m in boot.net_edits_by_dim.iter_mut() { m.clear(); }
    boot.net_pending_edits.clear();
    boot.chat_open = false;
    boot.chat_input.clear();
    boot.chat_scroll = 0;
    boot.chat_last_seen = 0;
    boot.sp_chat_log.clear();
    boot.rules_overlay_timer = 0.0;
    boot.mp_password.clear();
    boot.mp_invite.clear();
    boot.mp_pvp = true;
    boot.net_is_host = false;
    boot.net_containers_cache.clear();
    boot.net_mob_ms = 0;
    boot.net_xp_suppressed.clear();
    boot.drops.net_authoritative = false;
    // Fase 17D: un mundo nuevo empieza SIN logros consecuídos.
    boot.achv = crate::achievements::Achievements::new();
    // Fase 8: un mundo nuevo empieza al inicio del día (tick 0, wiki
    // Daytime) y sin cola de relight pendiente.
    boot.time = TimeState::new();
    boot.relight_queue.clear();
    boot.meshes = (0..boot.world.chunk_count()).map(|_| Vec::new()).collect();
    boot.fluid_meshes = (0..boot.world.chunk_count()).map(|_| Vec::new()).collect();
    boot.world_gpu.mark_all_dirty(boot.world.chunk_count());
    let sky = boot.internal_sky();
    remesh_dirty(
        &mut boot.world,
        &mut boot.meshes,
        &mut boot.fluid_meshes,
        &boot.atlas,
        sky,
        &mut boot.world_gpu,
    );
    // Mundo nuevo: inventario vacío (supervivencia 1.0) y sin drops.
    boot.inventory = Inventory::new();
    boot.drops = DropManager::new();
    // Fase 9: hambre llena + saturación inicial (wiki Food).
    boot.food = FoodState::new();
    // Fase 7: sin hornos (el registro es estado del mundo anterior).
    boot.furnaces = crate::furnace::FurnaceRegistry::new();
    boot.open_furnace = None;
    // Fase 15A: la GUI de la mesa de encantamiento no se persiste — se
    // resetea con el mundo nuevo.
    boot.open_enchant = None;
    boot.ench_item = Slot::EMPTY;
    boot.ench_options = [None, None, None];
    boot.ench_gen_item = u16::MAX;
    boot.furnace_tick_ms = 0;
    // Fase 11: los fluidos del mundo nuevo son fuentes estables (los
    // océanos generados no programan nada); acumulador a cero.
    boot.fluid_tick_ms = 0;
    // Fase 12: la redstone del mundo nuevo (mineral generado) no tiene
    // componentes colocados; acumulador a cero.
    boot.redstone_tick_ms = 0;
    // Fase 12B: el mundo nuevo no tiene vagonetas.
    boot.carts = minecarts::CartManager::new();
    boot.cart_tick_ms = 0;
    // Fase 12C: el mundo nuevo no tiene cofres sueltos ni GUI abierta.
    boot.chests = crate::chest::ChestRegistry::new();
    boot.open_chest = None;
    // Fase 15B: el mundo nuevo no tiene mesas de brewing, GUI cerrada y
    // acumuladores a cero (los efectos ya los limpia `Player::new`).
    boot.brewing = std::collections::BTreeMap::new();
    boot.open_brewing = None;
    boot.brew_tick_ms = 0;
    // Fase 17B: el mundo nuevo no tiene jukeboxes.
    boot.jukeboxes = crate::jukebox::JukeboxRegistry::new();
    boot.juke_tick_ms = 0;
    boot.potion_tick_ms = 0;
    // Fase 13A: el mundo nuevo no tiene fuego.
    boot.fire_tick_ms = 0;
    boot.fire_tick = 0;
    boot.block_tick_ms = 0;
    // Fase 16F: el mundo nuevo empieza despejado (el primer evento
    // sale del RNG determinista de la semilla).
    boot.weather = crate::weather::WeatherState::new(world::WORLD_SEED);
    boot.weather_tick_ms = 0;
    // Fase 17A (wiki Hardcore): flag del mundo nuevo + gate de autosave
    // a false (sin archivo hasta un save explícito) + one-shot rearmed.
    boot.hardcore = hardcore;
    boot.cheats_enabled = cheats;
    boot.pending_cheats = false;
    boot.loaded_from_file = false;
    boot.hardcore_death_handled = false;
    boot.inventory_death_handled = false;
    boot.xp_death_handled = false;
    boot.pending_hardcore = false;
    boot.pending_creative = false;
    boot.pending_world_name.clear();
    boot.world_name = world_name.clone();
    boot.save_path = save_path;
    boot.menu_error = None;
    boot.menu_notice = None;
    boot.chunk_stream = chunk_stream::ChunkStreamer::from_world_pos(spawn.x, spawn.z);
    boot.active_chunks = boot.chunk_stream.loaded_count;
    boot.creative_search.clear();
    boot.creative_search_focused = false;
    boot.creative_category = 0;
    boot.creative_page = 0;
    boot.craft_grid = [Slot::EMPTY; 9];
    boot.miner.reset();
    boot.particles.clear();
    boot.slot = 0;
    boot.screen = menu::Screen::Playing;
    boot.menu_sel = 0;
    println!(
        "[mundo] nuevo mundo {}generado: «{}» ({}) spawn ({}, {}) superficie y={} trucos={}",
        if hardcore {
            "HARDCORE "
        } else if boot.player.mode == GameMode::Creative {
            "CREATIVO "
        } else {
            ""
        },
        world_name,
        boot.save_path,
        spawn_x, spawn_z, spawn_h,
        if cheats { "SÍ" } else { "NO" }
    );
    world_name
}

/// Aplica una edición de red a un mundo local (bloque + variante).
fn apply_net_edit_to_world(world: &mut World, e: &net::BlockEdit) {
    let old_variant = world.variant_at(e.x, e.y, e.z);
    world.apply_network_block(e.x, e.y, e.z, e.block);
    if blocks::needs_variant(e.block) {
        if old_variant != e.variant || world.variant_at(e.x, e.y, e.z) != e.variant {
            world.set_variant(e.x, e.y, e.z, e.variant);
            world.mark_dirty(e.x, e.y, e.z);
        }
    } else if world.variants.remove(&(e.x, e.y, e.z)).is_some() {
        world.mark_dirty(e.x, e.y, e.z);
    }
}

/// Aplica un mapa de ediciones (x,y,z)->(bloque,variante) a un mundo.
fn apply_net_edit_map(
    world: &mut World,
    map: &std::collections::BTreeMap<(i32, i32, i32), (u8, u8)>,
) {
    if map.is_empty() {
        return;
    }
    let raw: Vec<(i32, i32, i32, u8)> = map
        .iter()
        .map(|(&(x, y, z), &(block, _))| (x, y, z, block))
        .collect();
    world.apply_network_batch(&raw);
    for (&(x, y, z), &(block, variant)) in map.iter() {
        if blocks::needs_variant(block) {
            world.set_variant(x, y, z, variant);
        }
    }
}

/// Registra una edición recibida del servidor en el mapa por dimensión y la
/// aplica al mundo activo si corresponde.
pub fn apply_network_edit(boot: &mut Boot, e: &net::BlockEdit) {
    let dim = e.dim.min(2) as usize;
    boot.net_edits_by_dim[dim].insert((e.x, e.y, e.z), (e.block, e.variant));
    if e.dim == boot.dim.as_u8() {
        apply_net_edit_to_world(&mut boot.world, e);
    }
}

pub fn net_profile_from_boot(boot: &Boot) -> net::NetPlayerProfile {
    let p = &boot.player;
    net::NetPlayerProfile {
        x: p.pos.x,
        y: p.pos.y,
        z: p.pos.z,
        health: p.health,
        hunger: boot.food.food,
        saturation: boot.food.saturation,
        exhaustion: boot.food.exhaustion,
        xp: p.xp,
        mode: if p.mode == GameMode::Creative { 1 } else { 0 },
        dim: boot.dim.as_u8(),
        spawn: [boot.spawn.x, boot.spawn.y, boot.spawn.z],
        achievements: boot.achv.mask,
        dead: p.dead,
    }
    .sanitized()
}

fn slot_to_net_slot(s: Slot) -> net::NetSlot {
    net::NetSlot { item: s.item, count: s.count, dur: s.dur, ench: s.ench }
}

fn net_slot_to_slot(s: net::NetSlot) -> Slot {
    if s.is_empty() {
        Slot::EMPTY
    } else {
        Slot { item: s.item, count: s.count, dur: s.dur, ench: s.ench }
    }
}

fn net_containers_from_boot(
    boot: &Boot,
) -> std::collections::HashMap<(i32, i32, i32), net::NetContainer> {
    let mut out = std::collections::HashMap::new();
    for (&(x, y, z), slots) in boot.chests.iter() {
        let mut ns = [net::NetSlot::EMPTY; net::CHEST_SLOTS_NET];
        for (i, s) in slots.iter().enumerate() {
            ns[i] = slot_to_net_slot(*s);
        }
        out.insert(
            (x, y, z),
            net::NetContainer::Chest { x, y, z, slots: ns }.sanitized(),
        );
    }
    for (&(x, y, z), f) in boot.furnaces.iter() {
        out.insert(
            (x, y, z),
            net::NetContainer::Furnace {
                x,
                y,
                z,
                slots: [
                    slot_to_net_slot(f.slots[0]),
                    slot_to_net_slot(f.slots[1]),
                    slot_to_net_slot(f.slots[2]),
                ],
                burn: f.burn,
                burn_max: f.burn_max,
                cook: f.cook,
                cook_item: f.cook_item,
            }
            .sanitized(),
        );
    }
    for (&(x, y, z), b) in boot.brewing.iter() {
        out.insert(
            (x, y, z),
            net::NetContainer::Brewing {
                x,
                y,
                z,
                ingredient: slot_to_net_slot(b.ingredient),
                bottles: [
                    slot_to_net_slot(b.bottles[0]),
                    slot_to_net_slot(b.bottles[1]),
                    slot_to_net_slot(b.bottles[2]),
                ],
                progress: b.progress,
            }
            .sanitized(),
        );
    }
    for (&(x, y, z), j) in boot.jukeboxes.iter() {
        out.insert(
            (x, y, z),
            net::NetContainer::Jukebox {
                x,
                y,
                z,
                disc: j.disc,
                playing: j.playing,
                elapsed: j.elapsed,
            }
            .sanitized(),
        );
    }
    out
}

fn apply_net_container_to_boot(boot: &mut Boot, c: &net::NetContainer) {
    let c = c.sanitized();
    let pos = c.pos();
    match &c {
        net::NetContainer::Chest { slots, .. } => {
            let mut out = crate::chest::empty();
            for (i, s) in slots.iter().enumerate() {
                out[i] = net_slot_to_slot(*s);
            }
            boot.chests.insert(pos, out);
        }
        net::NetContainer::Furnace {
            slots,
            burn,
            burn_max,
            cook,
            cook_item,
            ..
        } => {
            boot.furnaces.insert(
                pos,
                crate::furnace::FurnaceState {
                    slots: [
                        net_slot_to_slot(slots[0]),
                        net_slot_to_slot(slots[1]),
                        net_slot_to_slot(slots[2]),
                    ],
                    burn: *burn,
                    burn_max: *burn_max,
                    cook: *cook,
                    cook_item: *cook_item,
                },
            );
        }
        net::NetContainer::Brewing {
            ingredient,
            bottles,
            progress,
            ..
        } => {
            boot.brewing.insert(
                pos,
                crate::potions::BrewState {
                    ingredient: net_slot_to_slot(*ingredient),
                    bottles: [
                        net_slot_to_slot(bottles[0]),
                        net_slot_to_slot(bottles[1]),
                        net_slot_to_slot(bottles[2]),
                    ],
                    progress: *progress,
                },
            );
        }
        net::NetContainer::Jukebox { disc, playing, elapsed, .. } => {
            boot.jukeboxes.insert(
                pos,
                crate::jukebox::JukeboxState { disc: *disc, playing: *playing, elapsed: *elapsed },
            );
        }
    }
    boot.net_containers_cache.insert(pos, c);
}

fn remove_net_container_from_boot(boot: &mut Boot, pos: (i32, i32, i32)) {
    boot.chests.remove(&pos);
    boot.furnaces.remove(&pos);
    boot.brewing.remove(&pos);
    boot.jukeboxes.remove(&pos);
    boot.net_containers_cache.remove(&pos);
    if boot.open_chest == Some(crate::chest::ChestOpen::Block(pos)) {
        boot.open_chest = None;
        if boot.screen == menu::Screen::Chest {
            boot.screen = menu::Screen::Playing;
        }
    }
    if boot.open_furnace == Some(pos) {
        boot.open_furnace = None;
        if boot.screen == menu::Screen::Furnace {
            boot.screen = menu::Screen::Playing;
        }
    }
    if boot.open_brewing == Some(pos) {
        boot.open_brewing = None;
        if boot.screen == menu::Screen::BrewingStand {
            boot.screen = menu::Screen::Playing;
        }
    }
}

fn sync_net_containers(boot: &mut Boot) {
    let current = net_containers_from_boot(boot);
    let mut updates: Vec<net::NetContainer> = Vec::new();
    let mut removals: Vec<(i32, i32, i32)> = Vec::new();
    for (pos, c) in current.iter() {
        if boot.net_containers_cache.get(pos) != Some(c) {
            updates.push(c.clone());
        }
    }
    for pos in boot.net_containers_cache.keys() {
        if !current.contains_key(pos) {
            removals.push(*pos);
        }
    }
    for pos in removals {
        boot.net.send_container_remove(pos.0, pos.1, pos.2);
        boot.net_containers_cache.remove(&pos);
    }
    for c in updates {
        let pos = c.pos();
        boot.net.send_container(&c);
        boot.net_containers_cache.insert(pos, c);
    }
}

fn apply_net_world_state(boot: &mut Boot) {
    let ws = boot.net.world_state();
    if boot.time.tick != ws.time % 24000 {
        boot.time.set_tick(ws.time);
    }
    boot.player.difficulty = match ws.difficulty {
        0 => crate::difficulty::Difficulty::Peaceful,
        1 => crate::difficulty::Difficulty::Easy,
        3 => crate::difficulty::Difficulty::Hard,
        _ => crate::difficulty::Difficulty::Normal,
    };
    let kind = match ws.weather_kind {
        0 => crate::weather::Kind::Clear,
        1 => crate::weather::Kind::Precip,
        _ => crate::weather::Kind::Storm,
    };
    if boot.weather.kind != kind {
        boot.weather.force(kind);
    }
    boot.mp_pvp = ws.pvp;
}

/// ¿La pantalla actual está editando texto y consume `get_char_pressed()`
/// en este frame? Fuera de estos casos el bucle drena la cola de caracteres
/// al final del frame para que WASD/teclas de juego no se acumulen y
/// aparezcan de golpe en el campo de IP/nombre/contraseña al reconectar.
fn text_input_active(boot: &Boot) -> bool {
    match boot.screen {
        menu::Screen::Multiplayer | menu::Screen::WorldName => true,
        menu::Screen::Playing => boot.chat_open,
        menu::Screen::Inventory => boot.creative_search_focused,
        _ => false,
    }
}

/// Añade una línea al log del chat local del modo 1 jugador, partiendo
/// las líneas largas para que quepan en el overlay (máx. 200 entradas).
pub fn push_sp_chat(boot: &mut Boot, line: &str) {
    let mut cur = String::new();
    for word in line.split_whitespace() {
        let candidate = if cur.is_empty() {
            word.to_string()
        } else {
            format!("{} {}", cur, word)
        };
        if cur.chars().count() + word.chars().count() > 104 && !cur.is_empty() {
            boot.sp_chat_log.push(std::mem::take(&mut cur));
            cur.push_str(word);
        } else {
            cur = candidate;
        }
    }
    if !cur.is_empty() {
        boot.sp_chat_log.push(cur);
    }
    while boot.sp_chat_log.len() > 200 {
        boot.sp_chat_log.remove(0);
    }
}

/// Entrada del chat en partida: T (o `/`) abre, Enter envía, Esc cierra,
/// ↑/↓/RePág/AvPág recorren el historial; Ctrl+V/Cmd+V/Shift+Insert pegan.
/// En multijugador envía al servidor; en 1 jugador con trucos activados
/// ejecuta comandos `/...` (ver `commands.rs`). Mientras está abierto, el
/// resto de entradas de juego se bloquean.
pub fn handle_chat_input(boot: &mut Boot) {
    let connected = boot.net.is_connected();
    if boot.screen != menu::Screen::Playing || (!connected && boot.player.dead) {
        boot.chat_open = false;
        boot.chat_scroll = 0;
        boot.chat_input.clear();
        return;
    }
    let len = if connected {
        boot.net.chat_log().len()
    } else {
        boot.sp_chat_log.len()
    };
    if len != boot.chat_last_seen {
        boot.chat_last_seen = len;
        boot.chat_scroll = 0;
    }
    if boot.chat_open {
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);
        let cmd = is_key_down(KeyCode::LeftSuper) || is_key_down(KeyCode::RightSuper);
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        if menu::paste_shortcut_pressed(
            ctrl,
            cmd,
            shift,
            is_key_pressed(KeyCode::V),
            is_key_pressed(KeyCode::Insert),
        ) {
            if let Some(pasted) = macroquad::miniquad::window::clipboard_get() {
                for c in pasted.chars() {
                    if c.is_control() {
                        continue;
                    }
                    if boot.chat_input.chars().count() >= net::MAX_CHAT_LEN {
                        break;
                    }
                    boot.chat_input.push(c);
                }
            }
            if ctrl || cmd {
                while get_char_pressed().is_some() {}
            }
        }
        while let Some(c) = get_char_pressed() {
            if c.is_control() {
                continue;
            }
            if boot.chat_input.chars().count() < net::MAX_CHAT_LEN {
                boot.chat_input.push(c);
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            boot.chat_input.pop();
        }
        let max_scroll = len.saturating_sub(1);
        if is_key_pressed(KeyCode::Up) {
            boot.chat_scroll = (boot.chat_scroll + 1).min(max_scroll);
        }
        if is_key_pressed(KeyCode::Down) {
            boot.chat_scroll = boot.chat_scroll.saturating_sub(1);
        }
        if is_key_pressed(KeyCode::PageUp) {
            boot.chat_scroll = (boot.chat_scroll + 8).min(max_scroll);
        }
        if is_key_pressed(KeyCode::PageDown) {
            boot.chat_scroll = boot.chat_scroll.saturating_sub(8);
        }
        if is_key_pressed(KeyCode::Enter) {
            let text = boot.chat_input.trim().to_string();
            if !text.is_empty() {
                if connected {
                    boot.net.send_chat(&text);
                } else if text.starts_with('/') {
                    let lines = commands::execute_sp(boot, &text);
                    for line in lines {
                        push_sp_chat(boot, &line);
                    }
                } else {
                    push_sp_chat(boot, &format!("<Yo> {}", text));
                }
            }
            boot.chat_input.clear();
            boot.chat_open = false;
            boot.chat_scroll = 0;
        }
        if is_key_pressed(KeyCode::Escape) {
            boot.chat_input.clear();
            boot.chat_open = false;
            boot.chat_scroll = 0;
        }
    } else if is_key_pressed(KeyCode::T) || is_key_pressed(KeyCode::Slash) {
        boot.chat_open = true;
        boot.chat_input = if is_key_pressed(KeyCode::Slash) {
            "/".to_string()
        } else {
            String::new()
        };
        boot.chat_scroll = 0;
        boot.rules_overlay_timer = 0.0;
        while get_char_pressed().is_some() {}
    }
    if boot.rules_overlay_timer > 0.0 {
        boot.rules_overlay_timer =
            (boot.rules_overlay_timer - get_frame_time().clamp(0.0, 0.05)).max(0.0);
        if !boot.chat_open && is_key_pressed(KeyCode::H) {
            boot.rules_overlay_timer = 0.0;
        }
    }
}

fn draw_net_chat_overlay(boot: &crate::Boot) {
    let sw = screen_width();
    let sh = screen_height();
    let connected = boot.net.is_connected();
    let raw_len = if connected {
        boot.net.chat_log().len()
    } else {
        boot.sp_chat_log.len()
    };
    if raw_len > 0
        && (connected || boot.screen == menu::Screen::Playing)
        && (boot.chat_open || boot.rules_overlay_timer <= 0.0)
    {
        let max_lines = if boot.chat_open { 10usize } else { 6usize };
        let end = raw_len.saturating_sub(boot.chat_scroll.min(raw_len.saturating_sub(1)));
        let start = end.saturating_sub(max_lines);
        let mut lines: Vec<String> = Vec::with_capacity(end - start);
        let mut max_w = 0.0f32;
        if connected {
            for (id, txt) in &boot.net.chat_log()[start..end] {
                let line = if *id == 0 {
                    txt.clone()
                } else {
                    format!("{}: {}", boot.net.player_name_by_id(*id), txt)
                };
                max_w = max_w.max(measure_text(&line, None, 15, 1.0).width);
                lines.push(line);
            }
        } else {
            for txt in &boot.sp_chat_log[start..end] {
                max_w = max_w.max(measure_text(txt, None, 15, 1.0).width);
                lines.push(txt.clone());
            }
        }
        let box_w = (max_w + 16.0).min(sw - 16.0);
        let box_h = lines.len() as f32 * 19.0 + 8.0;
        let box_top = if connected { 58.0 } else { 34.0 };
        draw_rectangle(6.0, box_top, box_w, box_h, Color::new(0.0, 0.0, 0.0, 0.58));
        let mut y = box_top + 18.0;
        for line in &lines {
            draw_text(line, 12.0, y, 16.0, Color::new(0.98, 0.98, 0.95, 1.0));
            y += 19.0;
        }
    }
    if boot.chat_open {
        let bw = (sw - 120.0).min(760.0).max(360.0);
        let bx = (sw - bw) / 2.0;
        let by = (sh - 280.0).max(110.0);
        draw_rectangle(bx, by, bw, 42.0, Color::new(0.05, 0.06, 0.09, 0.92));
        draw_rectangle_lines(bx, by, bw, 42.0, 2.0, Color::new(0.45, 0.85, 1.0, 1.0));
        let label = if connected { "Chat" } else { "Chat/comandos" };
        let text = format!("{}: {}|", label, boot.chat_input);
        draw_text(&text, bx + 12.0, by + 27.0, 20.0, WHITE);
        let hint = if connected {
            "Enter: enviar · Esc: cerrar · Arriba/Abajo: historial · /help: comandos · /msg <jugador> <texto>"
        } else if boot.cheats_enabled {
            "Trucos activados · /gamemode creative · /give · /tp · /time · /weather · /help"
        } else {
            "Trucos desactivados · actívalos en el menú de pausa (Trucos: SÍ) o al crear un mundo"
        };
        let hw = measure_text(hint, None, 15, 1.0).width;
        draw_text(hint, (sw - hw) / 2.0, by + 62.0, 15.0, Color::new(0.88, 0.92, 0.98, 1.0));
    }
    if boot.rules_overlay_timer > 0.0 && connected {
        let pw = 620.0f32.min(sw - 24.0);
        let px = sw - pw - 12.0;
        let py = 62.0;
        let ph = 166.0;
        draw_rectangle(px, py, pw, ph, Color::new(0.04, 0.06, 0.10, 0.82));
        draw_rectangle_lines(px, py, pw, ph, 2.0, Color::new(0.55, 0.75, 0.95, 0.9));
        let lines = [
            format!("Bienvenido/a, {} · MineRust multijugador", boot.net.local_name()),
            "Normas: respeta a los demás, no griefes ni robes.".to_string(),
            "Spawn protegido 33×33 · inventario y armadura por nombre.".to_string(),
            "Controles: T chat · E inventario · 1-9 hotbar · M silenciar.".to_string(),
            "Objetivo inicial: madera, herramientas y refugio; explora y construye.".to_string(),
            "Pulsa H para cerrar esta ayuda · /help muestra comandos.".to_string(),
        ];
        for (i, line) in lines.iter().enumerate() {
            let col = if i == 0 {
                Color::new(0.95, 0.98, 1.0, 1.0)
            } else {
                Color::new(0.82, 0.88, 0.95, 0.95)
            };
            draw_text(line, px + 14.0, py + 25.0 + i as f32 * 23.0, 16.0, col);
        }
    }
}

fn guest_online(boot: &Boot) -> bool {
    boot.net.is_connected() && !boot.net_is_host
}

fn mob_kind_to_u8(k: mobs::MobKind) -> u8 {
    mobs::MobKind::ALL
        .iter()
        .position(|&x| x == k)
        .unwrap_or(0) as u8
}

fn mob_kind_from_u8(v: u8) -> Option<mobs::MobKind> {
    mobs::MobKind::ALL.get(v as usize).copied()
}

fn send_mob_action(boot: &Boot, action: net::NetMobAction) {
    if boot.net.is_connected() {
        boot.net.send_mob_action(&net::encode_mob_action(&action));
    }
}

/// Serializa las entidades de la dimensión activa del anfitrión para los
/// invitados. Se envía a 20 Hz desde `pump_net_playing`.
fn net_snapshot_from_boot(boot: &Boot) -> net::NetMobSnapshot {
    use net::*;
    let mobs = boot
        .mobs
        .mobs
        .iter()
        .map(|m| {
            let mut flags = 0u8;
            if m.baby {
                flags |= NET_MOB_FLAG_BABY;
            }
            if m.on_ground {
                flags |= NET_MOB_FLAG_ON_GROUND;
            }
            if m.burning {
                flags |= NET_MOB_FLAG_BURNING;
            }
            if m.sheared {
                flags |= NET_MOB_FLAG_SHEARED;
            }
            if m.saddled {
                flags |= NET_MOB_FLAG_SADDLED;
            }
            if m.charged {
                flags |= NET_MOB_FLAG_CHARGED;
            }
            NetMobState {
                id: m.id,
                kind: mob_kind_to_u8(m.kind),
                x: m.pos.x,
                y: m.pos.y,
                z: m.pos.z,
                px: m.prev_pos.x,
                py: m.prev_pos.y,
                pz: m.prev_pos.z,
                vx: m.vel.x,
                vy: m.vel.y,
                vz: m.vel.z,
                yaw: m.yaw,
                prev_yaw: m.prev_yaw,
                hurt_anim: m.hurt_anim.min(u16::MAX as u32) as u16,
                hurt_dx: m.hurt_dir.x,
                hurt_dz: m.hurt_dir.z,
                health: m.health,
                age: m.age,
                fuse: m.fuse.map(|v| v.min(i16::MAX as u32) as i16).unwrap_or(-1),
                color: m.color & 15,
                size: m.size,
                love: m.love.min(u16::MAX as u32) as u16,
                flags,
            }
        })
        .collect();
    let xp = boot
        .mobs
        .xp
        .orbs
        .iter()
        .map(|o| NetXpOrbState {
            id: o.net_id,
            x: o.pos.x,
            y: o.pos.y,
            z: o.pos.z,
            value: o.value,
            dim: o.dim.as_u8(),
        })
        .collect();
    let pt = |p: Vec3| NetPoint3 { x: p.x, y: p.y, z: p.z };
    let arrows = boot.mobs.arrows().iter().map(|a| pt(a.pos)).collect();
    let fireballs = boot
        .mobs
        .fireballs()
        .iter()
        .map(|f| NetFireballState {
            x: f.pos.x,
            y: f.pos.y,
            z: f.pos.z,
            kind: match f.kind {
                mobs::FireballKind::Ghast => 0,
                mobs::FireballKind::Blaze => 1,
            },
            deflected: f.deflected,
        })
        .collect();
    let pearls = boot.mobs.pearls().iter().map(|p| pt(p.pos)).collect();
    let eyes = boot.mobs.eyes().iter().map(|e| pt(e.pos)).collect();
    let splashes = boot
        .mobs
        .splashes()
        .iter()
        .map(|s| NetSplashState { x: s.pos.x, y: s.pos.y, z: s.pos.z, item: s.item })
        .collect();
    let snowballs = boot.mobs.snowballs().iter().map(|s| pt(s.pos)).collect();
    NetMobSnapshot {
        dim: boot.dim.as_u8(),
        ticks: boot.mobs.ticks,
        mobs,
        xp,
        arrows,
        fireballs,
        pearls,
        eyes,
        splashes,
        snowballs,
    }
}

/// Aplica una instantánea del anfitrión en un cliente invitado.
fn apply_mob_snapshot(boot: &mut Boot, data: &[u8]) {
    if !guest_online(boot) {
        return;
    }
    let Some(snap) = net::decode_mob_snapshot(data) else {
        return;
    };
    if snap.dim != boot.dim.as_u8() {
        boot.mobs.apply_net_snapshot(
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            snap.ticks,
        );
        return;
    }
    let present: std::collections::HashSet<u32> = snap.xp.iter().map(|o| o.id).collect();
    boot.net_xp_suppressed.retain(|id| present.contains(id));
    let mobs: Vec<mobs::Mob> = snap
        .mobs
        .iter()
        .filter_map(|m| {
            let kind = mob_kind_from_u8(m.kind)?;
            let pos = vec3(m.x, m.y, m.z);
            let mut mob = mobs::Mob::net_placeholder(m.id, kind, pos);
            mob.prev_pos = vec3(m.px, m.py, m.pz);
            mob.vel = vec3(m.vx, m.vy, m.vz);
            mob.yaw = m.yaw;
            mob.prev_yaw = m.prev_yaw;
            mob.hurt_anim = m.hurt_anim as u32;
            mob.hurt_dir = vec3(m.hurt_dx, 0.0, m.hurt_dz);
            mob.health = m.health;
            mob.age = m.age;
            mob.fuse = if m.fuse >= 0 { Some(m.fuse as u32) } else { None };
            mob.color = m.color & 15;
            mob.size = m.size;
            mob.love = m.love as u32;
            mob.baby = m.flags & net::NET_MOB_FLAG_BABY != 0;
            mob.on_ground = m.flags & net::NET_MOB_FLAG_ON_GROUND != 0;
            mob.burning = m.flags & net::NET_MOB_FLAG_BURNING != 0;
            mob.sheared = m.flags & net::NET_MOB_FLAG_SHEARED != 0;
            mob.saddled = m.flags & net::NET_MOB_FLAG_SADDLED != 0;
            mob.charged = m.flags & net::NET_MOB_FLAG_CHARGED != 0;
            Some(mob)
        })
        .collect();
    let xp_orbs: Vec<crate::xp::XpOrb> = snap
        .xp
        .iter()
        .filter(|o| !boot.net_xp_suppressed.contains(&o.id))
        .map(|o| crate::xp::XpOrb {
            pos: vec3(o.x, o.y, o.z),
            vel: Vec3::ZERO,
            value: o.value,
            dim: Dim::from_u8(o.dim),
            net_id: o.id,
        })
        .collect();
    let arrows: Vec<mobs::Arrow> = snap
        .arrows
        .iter()
        .map(|p| mobs::Arrow {
            pos: vec3(p.x, p.y, p.z),
            vel: Vec3::ZERO,
            damage: 0,
            age: 0,
            by_player: false,
            stuck: false,
            anchor: None,
            origin: vec3(p.x, p.y, p.z),
        })
        .collect();
    let fireballs: Vec<mobs::Fireball> = snap
        .fireballs
        .iter()
        .map(|f| mobs::Fireball {
            pos: vec3(f.x, f.y, f.z),
            vel: Vec3::ZERO,
            kind: if f.kind == 0 { mobs::FireballKind::Ghast } else { mobs::FireballKind::Blaze },
            age: 0,
            deflected: f.deflected,
        })
        .collect();
    let pearls: Vec<mobs::Pearl> = snap
        .pearls
        .iter()
        .map(|p| mobs::Pearl { pos: vec3(p.x, p.y, p.z), vel: Vec3::ZERO, age: 0 })
        .collect();
    let eyes: Vec<mobs::ThrownEye> = snap
        .eyes
        .iter()
        .map(|p| mobs::ThrownEye {
            pos: vec3(p.x, p.y, p.z),
            vel: Vec3::ZERO,
            age: 0,
            floating: false,
        })
        .collect();
    let splashes: Vec<mobs::SplashProjectile> = snap
        .splashes
        .iter()
        .map(|f| mobs::SplashProjectile {
            pos: vec3(f.x, f.y, f.z),
            vel: Vec3::ZERO,
            age: 0,
            item: f.item,
        })
        .collect();
    let snowballs: Vec<mobs::Snowball> = snap
        .snowballs
        .iter()
        .map(|p| mobs::Snowball { pos: vec3(p.x, p.y, p.z), vel: Vec3::ZERO, age: 0 })
        .collect();
    boot.mobs.apply_net_snapshot(
        mobs,
        arrows,
        fireballs,
        pearls,
        eyes,
        splashes,
        snowballs,
        xp_orbs,
        snap.ticks,
    );
}

/// Aplica en el anfitrión una acción reenviada por un invitado.
fn apply_mob_action(boot: &mut Boot, data: &[u8]) {
    if !boot.net_is_host {
        return;
    }
    let Some(action) = net::decode_mob_action(data) else {
        return;
    };
    match action {
        net::NetMobAction::Attack { id, damage, kb, looting, fire_aspect } => {
            if fire_aspect > 0 {
                boot.mobs.set_fire_aspect(id, fire_aspect);
            }
            let _ = boot.mobs.hit_mob(
                id,
                damage as i32,
                vec3(kb[0], kb[1], kb[2]),
                &mut boot.drops,
                looting,
            );
        }
        net::NetMobAction::DeflectFireball(i) => {
            let _ = boot.mobs.deflect_fireball(i as usize);
        }
        net::NetMobAction::Feed(id) => {
            boot.mobs.feed(id);
        }
        net::NetMobAction::Shear(id) => {
            let _ = boot.mobs.shear(id, &mut boot.drops);
        }
        net::NetMobAction::Paint { id, item } => {
            let _ = boot.mobs.paint(id, item);
        }
        net::NetMobAction::Saddle(id) => {
            boot.mobs.saddle(id);
        }
        net::NetMobAction::Pearl { from, dir } => {
            boot.mobs.spawn_pearl(
                vec3(from[0], from[1], from[2]),
                vec3(dir[0], dir[1], dir[2]),
            );
        }
        net::NetMobAction::Eye { from, dir } => {
            boot.mobs.spawn_eye(
                vec3(from[0], from[1], from[2]),
                vec3(dir[0], dir[1], dir[2]),
            );
        }
        net::NetMobAction::Splash { from, dir, item } => {
            boot.mobs.spawn_splash(
                vec3(from[0], from[1], from[2]),
                vec3(dir[0], dir[1], dir[2]),
                item,
            );
        }
        net::NetMobAction::Snowball { from, dir } => {
            boot.mobs.spawn_snowball(
                vec3(from[0], from[1], from[2]),
                vec3(dir[0], dir[1], dir[2]),
            );
        }
        net::NetMobAction::Arrow { from, dir, ratio } => {
            boot.mobs.spawn_player_arrow(
                vec3(from[0], from[1], from[2]),
                vec3(dir[0], dir[1], dir[2]),
                ratio,
            );
        }
        net::NetMobAction::XpPickup { id, x, y, z } => {
            let pos = vec3(x, y, z);
            let ok = boot
                .mobs
                .xp
                .orbs
                .iter()
                .any(|o| o.net_id == id && (o.pos - pos).length() <= 4.0);
            if ok {
                boot.mobs.xp.remove_net_id(id);
            }
        }
        net::NetMobAction::XpSpawn { x, y, z, total, dim } => {
            let total = total.min(1_000_000);
            if total > 0 {
                let old_dim = boot.mobs.xp.dim;
                boot.mobs.xp.dim = Dim::from_u8(dim);
                boot.mobs.xp.spawn_value(vec3(x, y, z), total);
                boot.mobs.xp.dim = old_dim;
            }
        }
    }
}

fn record_played_server(boot: &Boot, info: &net::WelcomeInfo) {
    let addr = boot.net.address().trim();
    if addr.is_empty() || addr.starts_with("local:") {
        return;
    }
    let mut data = net::ClientData::load(&boot.client_data_path);
    data.record_server(
        addr,
        &info.name,
        &info.motd,
        boot.net.player_count().min(u16::MAX as usize) as u16,
        info.max_players,
    );
    let _ = data.save(&boot.client_data_path);
}

/// Procesa la respuesta del servidor a una edición local: ACK actualiza la
/// base autoritativa; rechazo revierte el bloque/variante local si la celda
/// aún refleja el intento rechazado (elimina el bloque fantasma).
fn apply_net_block_result(boot: &mut Boot, e: &net::BlockEdit, accepted: bool) {
    let dim = e.dim.min(2);
    let key = (dim, e.x, e.y, e.z);
    let mut revert: Option<(u8, u8)> = None;
    let mut remove = false;
    if let Some(p) = boot.net_pending_edits.get_mut(&key) {
        if !p.attempts.is_empty() {
            p.attempts.pop_front();
        }
        if accepted {
            p.base_block = e.block;
            p.base_variant = e.variant;
            if p.attempts.is_empty() {
                remove = true;
            }
        } else if p.attempts.is_empty() {
            revert = Some((p.base_block, p.base_variant));
            remove = true;
        }
    }
    if remove {
        boot.net_pending_edits.remove(&key);
    }
    if accepted {
        boot.net_edits_by_dim[dim as usize]
            .insert((e.x, e.y, e.z), (e.block, e.variant));
        return;
    }
    let Some((base_block, base_variant)) = revert else {
        return;
    };
    if dim != boot.dim.as_u8() {
        boot.net_edits_by_dim[dim as usize]
            .insert((e.x, e.y, e.z), (base_block, base_variant));
        return;
    }
    let cur_block = boot.world.get(e.x, e.y, e.z);
    let cur_variant = boot.world.variant_at(e.x, e.y, e.z);
    let same_attempt = cur_block == e.block
        && (!blocks::needs_variant(e.block) || cur_variant == e.variant.min(15));
    if same_attempt {
        let rev = net::BlockEdit {
            x: e.x,
            y: e.y,
            z: e.z,
            block: base_block,
            variant: base_variant,
            dim,
        };
        apply_network_edit(boot, &rev);
    }
}

/// Aplica a la víctima un golpe PvP validado por el servidor: daño con
/// armadura/resistencia (Player::damage), retroceso físico y Fire Aspect.
fn apply_player_hit(boot: &mut Boot, hit: net::NetPlayerHit) {
    if boot.net.player_id() != Some(hit.target) || boot.player.dead {
        return;
    }
    if boot.player.mode == GameMode::Creative {
        return;
    }
    if hit.damage > 0 {
        boot.player.damage(hit.damage as i32);
    }
    if !boot.player.dead {
        let mult = 1.0 + 0.5 * hit.knockback as f32;
        boot.player.knockback(hit.kx, hit.kz, 7.5 * mult, 4.2);
        if hit.fire_aspect > 0 {
            let secs = 4.0 * hit.fire_aspect as f32;
            if boot.player.burning < secs {
                boot.player.burning = secs;
            }
        }
    }
}

/// Aplica los eventos de red pendientes (no bloqueante) y, si la conexión
/// termina el handshake, construye el mundo multijugador y entra a jugar.
pub fn poll_network(boot: &mut Boot) {
    let events = boot.net.poll();
    let mut disconnect_after = false;
    for ev in events {
        match ev {
            net::NetEvent::Joined { info, edits } => {
                join_network_world(boot, &info, &edits);
            }
            net::NetEvent::Block(e) => {
                if boot.net.is_connected() {
                    apply_network_edit(boot, &e);
                }
            }
            net::NetEvent::BlockAck(e) => {
                apply_net_block_result(boot, &e, true);
            }
            net::NetEvent::BlockReject(e) => {
                apply_net_block_result(boot, &e, false);
            }
            net::NetEvent::PlayerHit(hit) => {
                apply_player_hit(boot, hit);
            }
            net::NetEvent::World(ws) => {
                boot.mp_pvp = ws.pvp;
            }
            net::NetEvent::Container(c) => {
                apply_net_container_to_boot(boot, &c);
            }
            net::NetEvent::ContainerRemoved(pos) => {
                remove_net_container_from_boot(boot, pos);
            }
            net::NetEvent::DropSpawn(d) => {
                boot.drops.insert_net_drop(drops::ItemDrop {
                    pos: vec3(d.x, d.y, d.z),
                    vel: vec3(0.0, 1.5, 0.0),
                    item: d.item,
                    count: d.count,
                    dur: d.dur,
                    ench: d.ench,
                    age: d.age,
                    dim: Dim::from_u8(d.dim),
                    pickup_delay: d.pickup_delay,
                    net_id: d.id,
                });
            }
            net::NetEvent::DropRemoved(id) => {
                boot.drops.remove_net_drop(id);
            }
            net::NetEvent::MobSnapshot(data) => {
                apply_mob_snapshot(boot, &data);
            }
            net::NetEvent::MobAction(data) => {
                apply_mob_action(boot, &data);
            }
            net::NetEvent::Host(is_host) => {
                boot.net_is_host = is_host;
                boot.net_mob_ms = 0;
                if is_host {
                    boot.net_xp_suppressed.clear();
                }
            }
            net::NetEvent::Corrected(st) => {
                if boot.net.is_connected() {
                    if st.dim != boot.dim.as_u8() {
                        switch_dimension(boot, Dim::from_u8(st.dim));
                    }
                    boot.player.pos = vec3(st.x, st.y, st.z);
                    boot.player.vel = Vec3::ZERO;
                    boot.player.fall_distance = 0.0;
                    boot.player.on_ground = true;
                }
            }
            net::NetEvent::Error(msg) => {
                boot.mp_status = format!("Error: {}", msg);
                boot.mp_server_version.clear();
                boot.mp_server_protocol = 0;
                disconnect_after = true;
            }
            net::NetEvent::Disconnected(msg) => {
                boot.world.net_client_mode = false;
                let _ = boot.world.drain_net_outbox();
                boot.mp_status = format!("Desconectado: {}", msg);
                boot.mp_server_version.clear();
                boot.mp_server_protocol = 0;
                disconnect_after = true;
            }
        }
    }
    if disconnect_after {
        boot.net.disconnect();
        boot.net_is_host = false;
        boot.net_containers_cache.clear();
        boot.net_mob_ms = 0;
        boot.net_xp_suppressed.clear();
        boot.drops.net_authoritative = false;
        boot.drops.net_spawn_outbox.clear();
        boot.drops.net_picked.clear();
        boot.net_pending_edits.clear();
    }
}

/// Convierte el inventario y la armadura del cliente al formato neutral de
/// `net` (para sincronizarlos con el servidor y persistirlos por nombre).
pub fn net_inventory_from_inventory(
    inv: &Inventory,
    armor: &[Slot; items::ARMOR_PIECES],
) -> net::NetInventory {
    let mut out = net::NetInventory::empty();
    let n = inventory::SLOTS.min(net::INVENTORY_SLOTS);
    for i in 0..n {
        let s = inv.slots[i];
        out.slots[i] = net::NetSlot {
            item: s.item,
            count: s.count,
            dur: s.dur,
            ench: s.ench,
        };
    }
    out.cursor = net::NetSlot {
        item: inv.cursor.item,
        count: inv.cursor.count,
        dur: inv.cursor.dur,
        ench: inv.cursor.ench,
    };
    let na = items::ARMOR_PIECES.min(net::ARMOR_SLOTS);
    for i in 0..na {
        let s = armor[i];
        if s.item != 0 && s.count != 0 && items::is_armor(s.item) {
            out.armor[i] = net::NetSlot {
                item: s.item,
                count: s.count,
                dur: s.dur,
                ench: s.ench,
            };
        }
    }
    out.sanitized()
}

/// Convierte el inventario recibido del servidor al inventario del juego.
pub fn inventory_from_net_inventory(niv: &net::NetInventory) -> Inventory {
    let mut inv = Inventory::new();
    let n = inventory::SLOTS.min(net::INVENTORY_SLOTS);
    for i in 0..n {
        let s = niv.slots[i];
        if s.item != 0 && s.count != 0 {
            inv.slots[i] = Slot {
                item: s.item,
                count: s.count,
                dur: s.dur,
                ench: s.ench,
            };
        }
    }
    let c = niv.cursor;
    if c.item != 0 && c.count != 0 {
        inv.cursor = Slot {
            item: c.item,
            count: c.count,
            dur: c.dur,
            ench: c.ench,
        };
    }
    inv
}

/// Convierte la armadura equipada recibida del servidor al formato del juego.
pub fn armor_from_net_inventory(niv: &net::NetInventory) -> [Slot; items::ARMOR_PIECES] {
    let mut armor = [Slot::EMPTY; items::ARMOR_PIECES];
    let n = items::ARMOR_PIECES.min(net::ARMOR_SLOTS);
    for i in 0..n {
        let s = niv.armor[i];
        if s.item != 0 && s.count != 0 && items::is_armor(s.item) {
            armor[i] = Slot {
                item: s.item,
                count: s.count,
                dur: s.dur,
                ench: s.ench,
            };
        }
    }
    armor
}

/// Envía al servidor los edits locales pendientes (con deduplicación por
/// celda) y el estado del jugador a 20 Hz. Se llama cada frame en CUALQUIER
/// pantalla mientras haya conexión (no solo en Playing): abrir inventario,
/// pausa o menús no debe provocar un timeout del servidor. Sin conexión
/// solo limpia la cola.
fn pump_net_playing(boot: &mut Boot, dt: f32) {
    if !boot.net.is_connected() {
        let _ = boot.world.drain_net_outbox();
        return;
    }
    // El estado del jugador va ANTES que las ediciones del mismo frame: el
    // servidor valida alcance/posición con su último estado conocido.
    boot.net_state_ms = boot.net_state_ms.saturating_add((dt.max(0.0) * 1000.0).round() as u32);
    if boot.net_state_ms >= net::STATE_MS {
        boot.net_state_ms = 0;
        let p = &boot.player;
        let mut flags = 0u8;
        if p.sneaking {
            flags |= net::FLAG_SNEAKING;
        }
        if p.flying {
            flags |= net::FLAG_FLYING;
        }
        if p.mode == GameMode::Creative {
            flags |= net::FLAG_CREATIVE;
        }
        if p.on_ground {
            flags |= net::FLAG_ON_GROUND;
        }
        if p.sprinting {
            flags |= net::FLAG_SPRINTING;
        }
        boot.net.send_state(net::PlayerNetState {
            x: p.pos.x,
            y: p.pos.y,
            z: p.pos.z,
            yaw: p.yaw,
            pitch: p.pitch,
            flags,
            dim: boot.dim.as_u8(),
        });
    }
    apply_net_world_state(boot);
    let inv_to_send = net_inventory_from_inventory(&boot.inventory, &boot.player.armor);
    boot.net.sync_inventory(inv_to_send);
    boot.net.sync_profile(net_profile_from_boot(boot));
    // Las ediciones de bloque van ANTES que los contenedores/drops del mismo
    // frame: el servidor valida que el bloque exista al aceptar el contenedor.
    for (x, y, z, block, old_block, old_variant) in boot.world.drain_net_outbox() {
        // Protección del spawn también en cliente: si un jugador normal
        // intenta editar dentro del radio protegido, se revierte al instante
        // (el servidor rechazaría la edición igualmente).
        let radius = boot.net.world_state().spawn_protection as i32;
        let protected = boot.dim == Dim::Overworld
            && radius > 0
            && !boot.net.local_role().at_least(net::Role::Mod)
            && (x - 96).abs() <= radius
            && (z - 96).abs() <= radius;
        if protected {
            boot.world.apply_network_block(x, y, z, old_block);
            if blocks::needs_variant(old_block) {
                boot.world.set_variant(x, y, z, old_variant);
            }
            continue;
        }
        let variant = boot.world.variant_at(x, y, z).min(15);
        let dim = boot.dim.as_u8();
        match boot.net_pending_edits.entry((dim, x, y, z)) {
            std::collections::hash_map::Entry::Vacant(v) => {
                let mut attempts = std::collections::VecDeque::new();
                attempts.push_back((block, variant));
                v.insert(PendingNetEdit {
                    base_block: old_block,
                    base_variant: old_variant,
                    attempts,
                });
            }
            std::collections::hash_map::Entry::Occupied(mut o) => {
                o.get_mut().attempts.push_back((block, variant));
            }
        }
        boot.net.send_block(net::BlockEdit {
            x,
            y,
            z,
            block,
            variant,
            dim,
        });
    }
    sync_net_containers(boot);
    for d in boot.drops.take_net_spawn_outbox() {
        boot.net.send_drop_spawn(net::NetDrop {
            id: 0,
            x: d.pos.x,
            y: d.pos.y,
            z: d.pos.z,
            dim: d.dim.as_u8(),
            item: d.item,
            count: d.count,
            dur: d.dur,
            ench: d.ench,
            age: d.age,
            pickup_delay: d.pickup_delay,
        });
    }
    for (id, remaining) in boot.drops.take_net_picked() {
        boot.net.send_drop_pick(id, remaining);
    }
    // Instantánea autoritativa de entidades (20 Hz) del anfitrión.
    if boot.net_is_host {
        boot.net_mob_ms = boot
            .net_mob_ms
            .saturating_add((dt.max(0.0) * 1000.0).round() as u32);
        if boot.net_mob_ms >= 50 {
            boot.net_mob_ms = 0;
            let bytes = net::encode_mob_snapshot(&net_snapshot_from_boot(boot));
            if bytes.len() <= 60_000 {
                boot.net.send_mob_snapshot(&bytes);
            }
        }
    } else {
        boot.net_mob_ms = 0;
    }
}

/// Construye el mundo del servidor (misma semilla determinista + edits) y
/// entra en pantalla de juego como cliente multijugador.
pub fn join_network_world(boot: &mut Boot, info: &net::WelcomeInfo, edits: &[net::BlockEdit]) {
    let seed = info.seed;
    let mut edits_by_dim: [std::collections::BTreeMap<(i32, i32, i32), (u8, u8)>; 3] = [
        std::collections::BTreeMap::new(),
        std::collections::BTreeMap::new(),
        std::collections::BTreeMap::new(),
    ];
    for e in edits {
        edits_by_dim[e.dim.min(2) as usize].insert((e.x, e.y, e.z), (e.block, e.variant));
    }
    boot.net_edits_by_dim = edits_by_dim;
    boot.net_pending_edits.clear();
    let mut world = World::new(seed);
    apply_net_edit_map(&mut world, &boot.net_edits_by_dim[0]);
    world.net_client_mode = true;
    let spawn_x = (world::WORLD_SIZE_X / 2) as i32;
    let spawn_z = (world::WORLD_SIZE_Z / 2) as i32;
    let spawn_h = world.height_at(spawn_x as usize, spawn_z as usize);
    let spawn = vec3(spawn_x as f32 + 0.5, spawn_h as f32 + 1.0, spawn_z as f32 + 0.5);
    let mut nether = World::new_nether(World::nether_seed(seed));
    apply_net_edit_map(&mut nether, &boot.net_edits_by_dim[1]);
    nether.net_client_mode = true;
    let mut end_world = World::new_end(seed);
    apply_net_edit_map(&mut end_world, &boot.net_edits_by_dim[2]);
    end_world.net_client_mode = true;
    boot.world = world;
    boot.parks = [None, Some(nether), Some(end_world)];
    boot.dim = Dim::Overworld;
    boot.portal_charge = 0.0;
    boot.portal_must_exit = false;
    boot.spawn = spawn;
    let keep_difficulty = boot.player.difficulty;
    let mut player = Player::new(spawn);
    player.difficulty = keep_difficulty;
    boot.player = player;
    boot.achv = crate::achievements::Achievements::with_mask(info.profile.achievements);
    boot.time = TimeState::new();
    boot.time.set_tick(info.world.time);
    boot.relight_queue.clear();
    if boot.world.chunk_count() != boot.meshes.len() {
        boot.meshes = (0..boot.world.chunk_count()).map(|_| Vec::new()).collect();
        boot.fluid_meshes = (0..boot.world.chunk_count()).map(|_| Vec::new()).collect();
    }
    boot.world_gpu.mark_all_dirty(boot.world.chunk_count());
    let sky = boot.internal_sky();
    remesh_dirty(
        &mut boot.world,
        &mut boot.meshes,
        &mut boot.fluid_meshes,
        &boot.atlas,
        sky,
        &mut boot.world_gpu,
    );
    boot.inventory = inventory_from_net_inventory(&info.inventory);
    boot.player.armor = armor_from_net_inventory(&info.inventory);
    if !info.name.is_empty() {
        boot.player_name = net::sanitize_name(&info.name);
    }
    boot.net_containers_cache.clear();
    boot.net_mob_ms = 0;
    boot.net_xp_suppressed.clear();
    boot.net_is_host = info.is_host;
    boot.drops = DropManager::new();
    boot.drops.net_authoritative = true;
    boot.food = FoodState::new();
    boot.furnaces = crate::furnace::FurnaceRegistry::new();
    boot.open_furnace = None;
    boot.open_enchant = None;
    boot.ench_item = Slot::EMPTY;
    boot.ench_options = [None, None, None];
    boot.ench_gen_item = u16::MAX;
    boot.furnace_tick_ms = 0;
    boot.fluid_tick_ms = 0;
    boot.redstone_tick_ms = 0;
    boot.carts = minecarts::CartManager::new();
    boot.cart_tick_ms = 0;
    boot.chests = crate::chest::ChestRegistry::new();
    boot.open_chest = None;
    boot.brewing = std::collections::BTreeMap::new();
    boot.open_brewing = None;
    boot.brew_tick_ms = 0;
    boot.jukeboxes = crate::jukebox::JukeboxRegistry::new();
    boot.juke_tick_ms = 0;
    boot.potion_tick_ms = 0;
    boot.fire_tick_ms = 0;
    boot.fire_tick = 0;
    boot.block_tick_ms = 0;
    boot.weather = crate::weather::WeatherState::new(seed);
    boot.weather.force(match info.world.weather_kind {
        0 => crate::weather::Kind::Clear,
        1 => crate::weather::Kind::Precip,
        _ => crate::weather::Kind::Storm,
    });
    boot.weather_tick_ms = 0;
    boot.mobs = mobs::MobManager::new(seed as u64 ^ 0xFA5E_10A0);
    boot.hardcore = false;
    boot.cheats_enabled = false;
    boot.pending_cheats = false;
    boot.sp_chat_log.clear();
    boot.loaded_from_file = false;
    boot.hardcore_death_handled = false;
    boot.xp_death_handled = false;
    boot.inventory_death_handled = false;
    boot.pending_hardcore = false;
    boot.pending_creative = false;
    boot.pending_world_name.clear();
    boot.menu_error = None;
    boot.menu_notice = None;
    boot.creative_search.clear();
    boot.creative_search_focused = false;
    boot.creative_category = 0;
    boot.creative_page = 0;
    boot.craft_grid = [Slot::EMPTY; 9];
    boot.miner.reset();
    boot.slot = 0;
    boot.net_state_ms = net::STATE_MS;
    boot.chat_open = false;
    boot.chat_input.clear();
    boot.chat_scroll = 0;
    boot.mp_pvp = info.world.pvp;
    boot.mp_server_label = boot.net.address().to_string();
    boot.mp_server_version = info.server_version.clone();
    boot.mp_server_protocol = info.protocol;
    boot.rules_overlay_timer = if info.profile_initialized { 0.0 } else { 16.0 };
    // Restaura perfil persistente (posición, vida, hambre, XP, modo, cama,
    // logros y dimensión) si la cuenta ya jugó antes.
    if info.profile_initialized {
        let prof = info.profile;
        boot.spawn = vec3(prof.spawn[0], prof.spawn[1], prof.spawn[2]);
        boot.player.health = if prof.dead { 0 } else { prof.health.max(1) };
        boot.player.mode = if prof.mode == 1 { GameMode::Creative } else { GameMode::Survival };
        boot.player.xp = prof.xp;
        boot.player.dead = prof.dead;
        boot.food.food = prof.hunger;
        boot.food.saturation = prof.saturation;
        boot.food.exhaustion = prof.exhaustion;
        boot.player.pos = vec3(prof.x, prof.y, prof.z);
        boot.player.vel = Vec3::ZERO;
        boot.player.on_ground = true;
        boot.player.fall_distance = 0.0;
        let target_dim = Dim::from_u8(prof.dim);
        if target_dim != Dim::Overworld {
            boot.screen = menu::Screen::Playing;
            switch_dimension(boot, target_dim);
        }
        // El jugador que murió no reaparece automáticamente: verá la
        // pantalla de muerte y podrá pulsar Espacio para respawnear.
        if boot.player.dead {
            boot.player.health = 0;
        }
    }
    boot.chunk_stream = chunk_stream::ChunkStreamer::from_world_pos(boot.player.pos.x, boot.player.pos.z);
    {
        let cx = (boot.player.pos.x.floor() as i32).div_euclid(16);
        let cz = (boot.player.pos.z.floor() as i32).div_euclid(16);
        let r = boot.chunk_stream.radius;
        boot.chunk_stream = chunk_stream::ChunkStreamer::new(r, cx, cz);
        boot.chunk_stream.reset_to_world(&boot.world, cx, cz);
    }
    boot.active_chunks = boot.chunk_stream.loaded_count;
    boot.world_name = format!("Multijugador {}", boot.net.address());
    boot.mp_status = format!(
        "Conectado a {} como {} [{}] ({} jugador(es)) · semilla {} · Cliente v{} = Servidor v{} (protocolo v{})",
        boot.mp_server_label,
        net::sanitize_name(&boot.player_name),
        boot.net.local_role().name(),
        boot.net.player_count(),
        seed,
        save::GAME_VERSION,
        info.server_version,
        info.protocol
    );
    boot.chat_last_seen = boot.net.chat_log().len();
    boot.screen = menu::Screen::Playing;
    boot.menu_sel = 0;
    apply_net_world_state(boot);
    // El servidor debe conocer la posición real del jugador antes de aceptar
    // sus primeras ediciones (la protección de alcance usa su estado).
    if boot.net.is_connected() {
        boot.net.send_teleport(
            boot.player.pos.x,
            boot.player.pos.y,
            boot.player.pos.z,
            boot.dim.as_u8(),
        );
    }
    record_played_server(boot, info);
    println!(
        "[multijugador] conectado a {} como {} [{}] ({}) · semilla {}, {} edits, spawn ({},{}) y={}",
        boot.mp_server_label,
        net::sanitize_name(&boot.player_name),
        boot.net.local_role().name(),
        boot.net.account_id(),
        seed,
        edits.len(),
        spawn_x,
        spawn_z,
        spawn_h
    );
}

/// Carga el archivo de guardado `path` y reconstruye el estado completo del
/// juego (mundo, jugador, spawn, slot, sensibilidad y FOV). Devuelve un
/// mensaje de resumen o el error legible. Compartido por el menú "Continuar"
/// y el comando IA `load`.
pub fn load_save_into_boot(boot: &mut Boot, path: &str) -> Result<String, String> {
    let mut data = save::load_world(path).map_err(|e| e.to_string())?;
    boot.net.disconnect();
    boot.mp_server_label.clear();
    boot.mp_server_version.clear();
    boot.mp_server_protocol = 0;
    boot.mp_status.clear();
    boot.net_state_ms = 0;
    for m in boot.net_edits_by_dim.iter_mut() { m.clear(); }
    boot.net_pending_edits.clear();
    boot.chat_open = false;
    boot.chat_input.clear();
    boot.chat_scroll = 0;
    boot.chat_last_seen = 0;
    boot.sp_chat_log.clear();
    boot.rules_overlay_timer = 0.0;
    boot.mp_password.clear();
    boot.mp_invite.clear();
    boot.mp_pvp = true;
    boot.net_is_host = false;
    boot.net_containers_cache.clear();
    boot.net_mob_ms = 0;
    boot.net_xp_suppressed.clear();
    boot.drops.net_authoritative = false;
    let mut extra_ow = std::mem::take(&mut data.extra_chunks[0]);
    let mut extra_ne = std::mem::take(&mut data.extra_chunks[1]);
    let mut extra_en = std::mem::take(&mut data.extra_chunks[2]);

    // Fase 13C/14A (wiki The Nether / The End — "a second map" / "a
    // third map"): la v13 guarda las TRES dimensiones. Los legacy no
    // traían End (v12 y anteriores) ni Nether (v11 y anteriores): se
    // regeneran determinista con `World::new_nether` / `World::new_end`
    // (las ediciones de esas dimensiones se pierden; no existían antes).
    // Si la partida se guardó en otra dimensión, el mundo activo al
    // cargar es ÉSE (el jugador despierta donde se fue a dormir… el
    // byte `dim` lo dice; los v12 traían el bool `in_nether` migrado).
    let mut worlds: [Option<World>; 3] = [
        // Fase 14A: el Overworld se reconstruye con `from_chunks_dim`
        // (NO `from_chunks`) para que el layout de strongholds se
        // RECALCULE de la semilla — sin esto, un guardado cargado
        // traería el layout vacío y `ensure_strongholds` no excavaría
        // las salas faltantes.
        Some(World::from_chunks_dim_extended(
            data.seed,
            data.chunks,
            std::mem::take(&mut extra_ow),
            Dim::Overworld,
        )),
        Some(match data.nether_chunks {
            Some(chunks) => World::from_chunks_dim_extended(
                World::nether_seed(data.seed),
                chunks,
                std::mem::take(&mut extra_ne),
                Dim::Nether,
            ),
            None => World::new_nether(World::nether_seed(data.seed)),
        }),
        Some(match data.end_chunks {
            Some(chunks) => World::from_chunks_dim_extended(
                data.seed,
                chunks,
                std::mem::take(&mut extra_en),
                Dim::End,
            ),
            None => World::new_end(data.seed),
        }),
    ];
    // Fase 16E (wiki Stairs_2011 / Slab_2011): restaurar las variantes
    // de bloque (orientación de escalera / mitad de losa) repartidas
    // por su tag de dimensión. Los guardados <= v17 migran sin
    // variantes (`data.variants` vacío — el bloque no existía).
    for (d, x, y, z, v) in &data.variants {
        if let Some(Some(w)) = worlds.get_mut(Dim::from_u8(*d).index()) {
            w.set_variant(*x, *y, *z, *v);
        }
    }
    let dim = Dim::from_u8(data.dim);
    boot.world = worlds[dim.index()].take().expect("mundo activo presente");
    boot.parks = worlds;
    boot.dim = dim;
    // Fase 14C: flags del End (pilares generados / dragón muerto). Los
    // guardados <= v13 migran con ambos a false (la primera entrada al
    // End genera los pilares y el dragón vuelve a aparecer).
    boot.end_decor = data.end_decor != 0;
    boot.dragon_dead = data.dragon_dead != 0;
    // Fase 14A: los mundos guardados antes de la 14A (v12 y anteriores)
    // no tienen los strongholds excavados en sus voxels: se excavan
    // ahora en el Overworld (detecte o no, el layout ya está
    // recalculado; `ensure_strongholds` solo reconstruye lo faltante).
    // Los guardados v13+ (incluidos los mapas externos de MapForge)
    // ya deciden sus propios voxels: no se les inyectan strongholds.
    if data.format_version <= 12 {
        if let Some(ow) = boot.parks[Dim::Overworld.index()].as_mut() {
            ow.ensure_strongholds();
        } else if boot.dim == Dim::Overworld {
            boot.world.ensure_strongholds();
        }
    }
    // Al cargar dentro (o cerca) de un portal, el jugador debe SALIR antes
    // de que la carga cuente de nuevo (el tick lo limpia si no hay portal).
    boot.portal_charge = 0.0;
    boot.portal_must_exit = true;
    boot.meshes = (0..boot.world.chunk_count()).map(|_| Vec::new()).collect();
    boot.fluid_meshes = (0..boot.world.chunk_count()).map(|_| Vec::new()).collect();
    boot.world_gpu.mark_all_dirty(boot.world.chunk_count());

    let mut p = Player::new(data.spawn);
    p.pos = data.player_pos;
    p.yaw = data.yaw;
    p.pitch = data.pitch;
    p.health = data.health;
    p.fall_distance = data.fall_distance;
    p.on_ground = data.on_ground;
    p.flying = data.flying;
    p.dead = data.dead;
    p.difficulty = data.difficulty;
    p.set_mode(data.mode);
    // Fase 11: aire y fuego persistidos (v8); los legacy migran con el
    // aire lleno y sin arder.
    p.air = data.air;
    p.burning = data.burning as f32;
    // Fase 15A (wiki Experience): la experiencia se persiste desde la
    // v15; los guardados <= v14 migran con 0 puntos.
    p.xp = data.xp;
    // Fase 15B (wiki Potion): los efectos de poción se persisten desde
    // la v16; los guardados <= v15 migran sin efectos.
    p.effects = crate::potions::PotionEffects::unpack(data.effects);
    p.effects.unpack_extra(data.effects_extra);
    // Fase 16B (wiki Armor): la armadura equipada se persiste desde la
    // v17; los guardados <= v16 migran sin armadura.
    p.armor = data.armor;
    boot.player = p;
    boot.chunk_stream = chunk_stream::ChunkStreamer::from_world_pos(boot.player.pos.x, boot.player.pos.z);
    {
        let cx = (boot.player.pos.x.floor() as i32).div_euclid(16);
        let cz = (boot.player.pos.z.floor() as i32).div_euclid(16);
        let radius = boot.chunk_stream.radius;
        boot.chunk_stream = chunk_stream::ChunkStreamer::new(radius, cx, cz);
        boot.chunk_stream.reset_to_world(&boot.world, cx, cz);
    }
    boot.active_chunks = boot.chunk_stream.loaded_count;
    // Reconstruir ya las mallas de los chunks activos (antes se dependía de
    // que el centro del streamer cambiara en el primer render; al cargar
    // justo en el spawn podían quedar vacías).
    {
        let sky = boot.internal_sky();
        remesh_dirty_streamed(
            &mut boot.world,
            &mut boot.meshes,
            &mut boot.fluid_meshes,
            &boot.atlas,
            sky,
            &mut boot.world_gpu,
            &boot.chunk_stream.active,
        );
    }

    boot.spawn = data.spawn;
    boot.slot = data.slot;
    boot.pending_hardcore = false;
    boot.pending_creative = false;
    boot.pending_cheats = false;
    boot.pending_world_name.clear();
    boot.menu_notice = None;
    boot.menu_error = None;
    boot.save_path = path.to_string();
    boot.world_name = match data.world_name.clone() {
        Some(n) if !n.trim().is_empty() => save::sanitize_world_name(&n),
        _ => {
            if path == save::SAVE_PATH {
                "Mundo principal".to_string()
            } else {
                std::path::Path::new(path)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Mundo".to_string())
            }
        }
    };
    boot.creative_search.clear();
    boot.creative_search_focused = false;
    boot.creative_category = 0;
    boot.creative_page = 0;
    boot.sens_mult = data.sens_mult;
    boot.fov_deg = data.fov_deg;
    boot.cam.fovy = data.fov_deg.to_radians();
    // Inventario y drops (Fase 4). Los guardados legacy v2 no los traían:
    // se regenera la hotbar clásica (9 bloques ×64) para que el mundo siga
    // siendo jugable.
    match data.inventory {
        Some(inv) => boot.inventory = inv,
        None => {
            let mut inv = Inventory::new();
            inv.default_hotbar();
            boot.inventory = inv;
        }
    }
    boot.drops = DropManager {
        drops: data.drops.unwrap_or_default(),
        // Fase 13C/14A: los drops etiquetados con la dimensión del
        // jugador al cargar (los legacy migran con Overworld dentro de
        // data.drops).
        dim,
        net_authoritative: false,
        net_spawn_outbox: Vec::new(),
        net_picked: Vec::new(),
    };
    // Fase 15A: los orbes de XP NO se persisten (decisión ROADMAP 15A,
    // mismo trato que los mobs): se vacían al cargar y la etiqueta de
    // dimensión sigue a la del jugador.
    boot.mobs.xp.clear();
    boot.mobs.xp.dim = dim;
    boot.xp_death_handled = false;
    boot.inventory_death_handled = false;
    // Hornos (Fase 7): estado completo (ranuras, llama, progreso). Los
    // guardados legacy (v2-v4) no los traían: registro vacío.
    boot.furnaces = data.furnaces.into_iter().collect();
    boot.open_furnace = None;
    // Fase 15A: la GUI de la mesa de encantamiento no se persiste.
    boot.open_enchant = None;
    boot.ench_item = Slot::EMPTY;
    boot.ench_options = [None, None, None];
    boot.ench_gen_item = u16::MAX;
    boot.furnace_tick_ms = 0;
    // Fase 11: los fluidos EN FLUJO guardados siguen fluyendo al cargar
    // (World::from_chunks los programa); acumulador de ticks a cero.
    boot.fluid_tick_ms = 0;
    // Fase 12: la redstone se asentó al cargar (scan_on_load); acumulador
    // de ticks a cero.
    boot.redstone_tick_ms = 0;
    // Fase 12B: las vagonetas se persisten (v9); los guardados legacy
    // (v2-v8) no las traían: gestor vacío. El jugador montado no se
    // persiste (la vagoneta queda en la vía).
    boot.carts = minecarts::CartManager::from_saved(data.carts);
    // Fase 13C/14A: las vagonetas etiquetan con la dimensión del
    // jugador al cargar (los legacy migran con Overworld dentro de
    // data.carts).
    boot.carts.dim = dim;
    boot.cart_tick_ms = 0;
    // Fase 12C: los cofres sueltos y el contenido de cofre de las
    // vagonetas se persisten (v10); los guardados legacy (v2-v9) no los
    // traían: registro vacío y vagonetas con cofre vacío.
    boot.chests = data.chests.into_iter().collect();
    boot.carts.apply_chest_slot_sets(data.cart_chest_slots);
    boot.open_chest = None;
    // Fase 15B: las mesas de brewing se persisten (v16); los guardados
    // <= v15 no las traían: registro vacío y GUI cerrada.
    boot.brewing = data.brewing.into_iter().collect();
    boot.open_brewing = None;
    boot.brew_tick_ms = 0;
    // Fase 17B: los jukeboxes se persisten (v21); los guardados <= v20
    // no los traían: registro vacío.
    boot.jukeboxes = data.jukeboxes.into_iter().collect();
    boot.juke_tick_ms = 0;
    boot.potion_tick_ms = 0;
    // Fase 13A: el fuego NO persiste — `World::from_chunks` ya apagó los
    // voxels FIRE guardados; acumulador y contador a cero.
    boot.fire_tick_ms = 0;
    boot.fire_tick = 0;
    boot.block_tick_ms = 0;
    // Fase 16F: el clima SÍ persiste sus temporizadores (save v19);
    // los guardados legacy (≤v18) migran con clima despejado y un
    // temporizador fresco (el RNG del clima no se persiste).
    boot.weather = data
        .weather
        .unwrap_or_else(|| crate::weather::WeatherState::new(world::WORLD_SEED));
    boot.weather_tick_ms = 0;
    // Fase 17A (wiki Hardcore): el flag hardcore se persiste (v20);
    // los guardados <= v19 migran con false (survival normal). El mundo
    // cargado DE UN ARCHIVO: el autosave de muerte hardcore tiene
    // destino (gate `loaded_from_file`).
    boot.hardcore = data.hardcore;
    boot.cheats_enabled = data.cheats;
    boot.pending_cheats = false;
    boot.loaded_from_file = true;
    boot.hardcore_death_handled = false;
    // Fase 17D (wiki Achievement): los logros se persisten (save v22);
    // los guardados <= v21 migran SIN logros (máscara 0 — el sistema
    // no existía entonces). Los popups nunca se persisten (UI en vivo).
    boot.achv = crate::achievements::Achievements::with_mask(data.achv_mask);
    // Fase 12B: los raíles de detector con vagoneta encima se
    // recomputan con las posiciones cargadas (scan_on_load no las tiene).
    let cart_pos = boot.carts.positions();
    crate::redstone::refresh_detectors_on_load(&mut boot.world, &cart_pos);
    // Fase 8: el reloj del mundo se persiste (v6); los guardados legacy
    // (v2-v5) migran con el ciclo en el tick 0 (inicio del día).
    boot.time = TimeState::new();
    boot.time.set_tick(data.world_time);
    boot.relight_queue.clear();
    // Fase 9: el estado de comida se persiste (v7); los guardados legacy
    // (v2-v6) migran con hambre llena y saturación inicial.
    boot.food = data.food;
    // La rejilla de fabricación es estado transitorio de la UI: al cargar
    // un mundo queda vacía.
    boot.craft_grid = [Slot::EMPTY; 9];
    boot.screen = menu::Screen::Playing;
    boot.menu_sel = 0;
    // Fase 17A (wiki Hardcore): «Exiting the client and loading the world
    // again only reloads the game at the game over screen» — un mundo
    // hardcore cargado MUERTO arranca DIRECTO en la pantalla de fin de
    // juego (sin respawn; el botón único borra el guardado).
    if boot.hardcore && boot.player.dead {
        boot.hardcore_death_handled = true;
        boot.screen = menu::Screen::GameOver;
    }
    // Fase 14C: si la partida se cargó DENTRO del End, se garantiza su
    // contenido (pilares la primera vez, cristales desde los voxels y
    // dragón si `dragon_dead` es false).
    ensure_end_content(boot);

    Ok(format!(
        "mundo '{}' cargado: jugador ({:.1}, {:.1}, {:.1}), vida {}, slot {}, modo {}, drops {}, hora {}",
        path,
        boot.player.pos.x,
        boot.player.pos.y,
        boot.player.pos.z,
        boot.player.health,
        boot.slot + 1,
        boot.player.mode.name(),
        boot.drops.len(),
        crate::time::clock_string(boot.time.tick)
    ))
}

/// Fase 14C: termina los créditos del End (saltarlos con
/// Espacio/Enter/clic o cuando el texto ha scrollado entero). El
/// jugador despierta en el spawn del Overworld (fiel: tras los
/// créditos el jugador reaparece en el punto de aparición del mundo).
/// Pub para que el autotest lo conduzca de forma determinista.
pub fn skip_credits(boot: &mut Boot) {
    // Fase 17A (wiki Hardcore): en hardcore NO hay respawn — si el
    // jugador murió (p.ej. durante la batalla del dragón), los
    // créditos derivan a la pantalla de fin de juego en vez de
    // reaposicionarlo. Con el jugador VIVO el comportamiento es el
    // actual (despierta en el spawn del Overworld).
    if boot.hardcore && boot.player.dead {
        boot.screen = menu::Screen::GameOver;
        println!("[end] créditos: mundo hardcore muerto — fin de juego");
        return;
    }
    boot.screen = menu::Screen::Playing;
    respawn_from_death(boot);
    println!("[end] créditos: el jugador despierta en el spawn del Overworld");
}

/// Fase 17A (wiki Hardcore): one-shot de MUERTE hardcore — autosave
/// inmediato (SOLO si el mundo fue CARGADO de un archivo: un mundo
/// recién creado con `start_new_world` no tiene archivo que
/// sobrescribir; así la sonda prueba el ciclo completo en rutas
/// temporales sin tocar `mundo.mcworld`) + pantalla de fin de juego.
/// Lo llama el bucle principal cuando `player.dead && hardcore`. Pub
/// para que el autotest lo conduzca de forma determinista.
pub fn tick_hardcore_death(boot: &mut Boot) {
    if boot.hardcore_death_handled {
        return;
    }
    boot.hardcore_death_handled = true;
    drop_inventory_on_death(boot);
    if boot.loaded_from_file {
        let p = boot.save_path.clone();
        match save_boot_to(boot, &p) {
            Ok(_) => println!(
                "[hardcore] muerte: autosave en '{}' (muerte persistida)",
                p
            ),
            Err(e) => eprintln!("[hardcore] muerte: autosave FALLÓ ({}): {}", p, e),
        }
    }
    boot.screen = menu::Screen::GameOver;
}

/// Fase 13C: desmonta al jugador de su vagoneta si la está montando (la
/// vagoneta se queda en su dimensión; el jugador teletransporta a pie).
fn dismount_if_riding(boot: &mut Boot) {
    if let Some(cid) = boot.player.riding_cart {
        if let Some(i) = boot.carts.find(cid) {
            boot.carts.carts[i].rider = false;
        }
        boot.player.riding_cart = None;
        boot.player.vel = vec3(0.0, 0.0, 0.0);
    }
    // Fase 18D (ROADMAP 18D §3.9): el cerdo NO cruza dimensiones (los
    // mobs se retiran en el swap de mundos) — el jugador baja y
    // teletransporta a pie. La silla se pierde con el cerdo.
    if boot.player.riding_pig.take().is_some() {
        boot.player.vel = vec3(0.0, 0.0, 0.0);
    }
}

/// Al morir el jugador pierde TODO su inventario (ranuras, cursor,
/// armadura equipada y rejilla de crafteo) y lo deja como drops en el
/// suelo, en la posición y dimensión de la muerte. One-shot por muerte
/// (`inventory_death_handled`); devuelve cuántas pilas soltó.
pub fn drop_inventory_on_death(boot: &mut Boot) -> usize {
    if !boot.player.dead || boot.inventory_death_handled {
        return 0;
    }
    boot.inventory_death_handled = true;
    let p = boot.player.pos;
    let dim = boot.dim;
    let mut count = crate::drops::scatter_death_drops(
        &mut boot.drops,
        &mut boot.inventory,
        &mut boot.craft_grid,
        &mut boot.player.armor,
        p,
        dim,
    );
    // La ranura de la mesa de encantamiento también es del jugador: si
    // muere con ella abierta, su contenido cae al suelo (no reaparece en
    // el inventario al cerrar la GUI o cambiar de dimensión).
    if !boot.ench_item.is_empty() {
        let extra = boot.ench_item;
        boot.ench_item = Slot::EMPTY;
        if crate::drops::spawn_death_slot(&mut boot.drops, extra, count, p) {
            count += 1;
        }
    }
    count
}

/// Fase 13C/14A (wiki The Nether: "If the player dies in the Nether, ...
/// the player respawns in the overworld."; el End se comporta igual —
/// simplificación documentada, el wiki 2011 no da regla propia):
/// respawn tras morir. Si el jugador murió en el Nether o en el End,
/// se vuelve al Overworld ANTES de respawnar (sin portal de por medio
/// — es un respawn directo).
pub fn respawn_from_death(boot: &mut Boot) {
    // Soltar el inventario en la dimensión y posición de la muerte antes de
    // volver al Overworld (también cubre llamadas directas en tests/IA).
    drop_inventory_on_death(boot);
    if boot.dim != Dim::Overworld {
        switch_dimension(boot, Dim::Overworld);
    }
    boot.player.respawn(boot.spawn);
    if boot.net.is_connected() {
        boot.net.send_teleport(
            boot.player.pos.x,
            boot.player.pos.y,
            boot.player.pos.z,
            boot.dim.as_u8(),
        );
    }
    // Fase 15A: la soltura de orbes por muerte es one-shot — se
    // rearma para la próxima muerte.
    boot.xp_death_handled = false;
    boot.inventory_death_handled = false;
    // Fase 17A: el one-shot de muerte hardcore se rearma por simetría
    // (en hardcore nunca se llega aquí — no hay respawn — pero si el
    // flag quedara a true tras una muerte, una partida futura sin
    // muerte previa no debería emitir GameOver indebidamente).
    boot.hardcore_death_handled = false;
}

/// Fase 13C: tick de carga del portal (wiki Nether Portal). Extraído a
/// función pública para que el autotest lo conduzca de forma
/// determinista (el bucle principal lo llama con el dt del frame).
/// Fase 14A (wiki The End): "Nether portals will not activate in the
/// End" — en el End no hay carga; el End Portal se entra en DIRECTO
/// (sin segundos de carga: al pisar una celda de portal ya se viaja).
pub fn tick_portal_charge(boot: &mut Boot, dt: f32) {
    if boot.dim == Dim::End {
        boot.portal_charge = 0.0;
        boot.portal_must_exit = false;
        // Fase 14C (wiki The End): pisar el portal de SALIDA del End
        // (celda END_PORTAL bajo los pies — el del santuario que se
        // genera al morir el dragón) muestra los CRÉDITOS. El portal
        // PERSISTE: entrar otra vez los repite (fiel). El portal del
        // stronghold es solo del Overworld — no hay conflicto. La
        // pantalla se salta con Espacio/Enter/clic (simplificación
        // documentada: el texto es original y mucho más breve).
        if end_portal_at_feet(boot) && !boot.player.dead {
            boot.screen = menu::Screen::Credits;
            boot.credits_t = 0.0;
        }
        return;
    }
    // Fase 14A (wiki End Portal): una celda END_PORTAL bajo los pies
    // teletransporta al End de inmediato (la sala del stronghold se
    // activa al insertar los 12 ojos; ver `insert_eye_of_ender`).
    if end_portal_at_feet(boot) {
        teleport_to_end(boot);
        return;
    }
    if nether::player_in_portal(&boot.world, &boot.player) {
        if !boot.portal_must_exit {
            boot.portal_charge += dt;
            if boot.portal_charge >= nether::PORTAL_CHARGE_SECONDS {
                teleport_dimension(boot);
            }
        }
    } else {
        boot.portal_charge = 0.0;
        boot.portal_must_exit = false;
    }
}

/// Fase 14A: ¿hay una celda de End Portal bajo los pies del jugador?
/// (El portal del End es NO sólido: el jugador lo pisa a la altura de
/// los tobillos — la celda de los pies es la del portal.)
fn end_portal_at_feet(boot: &Boot) -> bool {
    let p = &boot.player;
    let fx = p.pos.x.floor() as i32;
    let fy = p.pos.y.floor() as i32;
    let fz = p.pos.z.floor() as i32;
    blocks::is_end_portal(boot.world.get(fx, fy, fz))
}

/// Fase 14A (wiki The End / End Portal): teletransporte DIRECTO al End
/// (entrada al End Portal de la sala del stronghold, o comando IA
/// `dim end`). El jugador llega sobre la plataforma de llegada 5×5 de
/// obsidiana del centro del mundo ([`World::end_arrival_pos`]:
/// adaptación del (0, 72, 0) del wiki a este mundo de 256 capas).
pub fn teleport_to_end(boot: &mut Boot) {
    dismount_if_riding(boot);
    switch_dimension(boot, Dim::End);
    boot.player.pos = world::end_arrival_pos();
    boot.player.vel = vec3(0.0, 0.0, 0.0);
    // El daño de caída no cruza dimensiones.
    boot.player.fall_distance = 0.0;
    boot.portal_charge = 0.0;
    boot.portal_must_exit = true;
    println!(
        "[end] llegada al End: plataforma de obsidiana ({}, {})",
        world::WORLD_SIZE_X / 2,
        world::WORLD_SIZE_Z / 2
    );
    // Fase 14C: pilares (la primera vez) + cristales + dragón.
    ensure_end_content(boot);
}

/// Fase 14C: garantiza el contenido del End al entrar (o al cargar una
/// partida guardada dentro del End):
/// 1. Generación PEREZOSA del decorado (los 8 pilares de obsidiana con
///    remate de bedrock) — solo la primera vez (flag `end_decor`,
///    guardado v14). La obsidiana es inmune a la destrucción del
///    dragón, así que los pilares persisten.
/// 2. Reconstrucción de los END CRYSTALS desde los voxels: la celda
///    sobre el remate de un pilar NO es bedrock ⟺ cristal vivo
///    ([`mobs::MobManager::sync_end_crystals`], idempotente).
/// 3. (Re)aparición del Ender Dragon si `dragon_dead` es false y no
///    hay dragón vivo. Los mobs NO se persisten (política existente):
///    el dragón reaparece en cada entrada al End hasta que muera
///    (simplificación documentada — en vanilla permanece en el
///    parque de la dimensión).
pub fn ensure_end_content(boot: &mut Boot) {
    if boot.dim != Dim::End {
        return;
    }
    if !boot.end_decor {
        boot.world.generate_end_decor(boot.world.seed());
        boot.world.mark_all_dirty();
        boot.end_decor = true;
        println!(
            "[end] decorado generado: pilares de obsidiana (semilla {})",
            boot.world.seed()
        );
    }
    boot.mobs.sync_end_crystals(&boot.world);
    spawn_ender_dragon(boot);
}

/// Fase 14C (wiki Ender Dragon: "only one Enderdragon exists"):
/// (re)hace aparecer al dragón SOBRE el centro de la isla del End
/// (superficie de End Stone + 10 bloques; clampeado por encima de
/// [`mobs::DRAGON_MIN_Y`]). Solo si `dragon_dead` es false y NO hay
/// dragón vivo (guarda de "uno solo"). Lo llaman [`ensure_end_content`]
/// y el comando IA `mob spawn enderdragon`.
pub fn spawn_ender_dragon(boot: &mut Boot) {
    if boot.dragon_dead || boot.mobs.dragon_alive() {
        return;
    }
    let cx = (world::WORLD_SIZE_X / 2) as f32;
    let cz = (world::WORLD_SIZE_Z / 2) as f32;
    let sy = boot.world.end_surface_y(cx as i32, cz as i32);
    let mut y = if sy >= 0 { (sy + 10) as f32 } else { 40.0 };
    y = y.max(mobs::DRAGON_MIN_Y + 2.0);
    let id = boot.mobs.spawn_at(mobs::MobKind::EnderDragon, vec3(cx, y, cz));
    println!(
        "[end] Ender Dragon aparece: id={} en ({:.1}, {:.1}, {:.1})",
        id, cx, y, cz
    );
}

/// Fase 13C/14A: intercambia el mundo activo con el park de la
/// dimensión destino (doble intercambio que mantiene la invariante:
/// con `dim = d`, `parks[d]` es `None` y `parks[i≠d]` guarda los
/// chunks de la dimensión `i`). Después del cambio `boot.world` sigue
/// siendo "la dimensión ACTIVA del jugador", así que render, ticks,
/// minado e IA no necesitan cambios. Todos los chunks se marcan sucios
/// (las mallas guardadas en `Boot` corresponden a los chunks del otro
/// mundo), la cola de relight se vacía, las GUI abiertas se cierran y
/// el estado transitorio se resetea.
pub fn switch_dimension(boot: &mut Boot, to: Dim) {
    let from = boot.dim;
    if from == to {
        return;
    }
    // Doble intercambio:
    //  1. `world` recibe los chunks de `to` (el incoming pasa a ser el
    //     mundo saliente).
    //  2. Los chunks salientes se aparcan en `parks[from]`; la ranura
    //     de `to` queda `None` (ahora es la activa).
    let mut incoming = boot.parks[to.index()].take();
    if incoming.is_none() {
        // Invariante violada (no debería ocurrir): se regenera el
        // mundo destino de forma determinista.
        incoming = Some(fresh_dim_world(to, boot.world.seed()));
    }
    std::mem::swap(&mut boot.world, incoming.as_mut().unwrap());
    boot.parks[from.index()] = Some(incoming.unwrap());
    boot.parks[to.index()] = None;
    boot.dim = to;
    boot.world.net_client_mode = boot.net.is_connected();
    // Fase 17D (wiki Achievement): cruzar al Nether dispara We Need to
    // Go Deeper («Received once you go through the portal») y al End
    // dispara The End? («Received when you go into the End»). El
    // comando IA `dim` pasa por aquí (canal de depuración — ROADMAP
    // 17D §2); la muerte/respawn va al Overworld y NO dispara.
    boot.achv.on_dimension(to);
    boot.world.mark_all_dirty();
    for slot in boot.parks.iter_mut().flatten() {
        slot.mark_all_dirty();
    }
    // Las mallas GPU guardadas son del mundo saliente: todas se re-suben
    // cuando `remesh_dirty` reconstruya los chunks con la luz/cielo de la
    // dimensión nueva.
    boot.world_gpu.mark_all_dirty(boot.world.chunk_count());
    boot.relight_queue.clear();
    // Cerrar GUI y resetear transitorio (el minado no cruza dimensiones).
    boot.screen = menu::Screen::Playing;
    boot.open_furnace = None;
    boot.open_chest = None;
    // Fase 18C (ROADMAP 18C §3): la línea de pesca NO cruza
    // dimensiones — el bobber pertenece al mundo activo y se pierde
    // al cruzar (documentado: la wiki no habla de persistencia del
    // bobber; mismo criterio que el guardado).
    boot.fishing = None;
    boot.fish_tick_ms = 0;
    // Fase 15B: la GUI de la mesa de brewing cierra al cruzar de
    // dimensión; su contenido PERMANECE en el registro (mismo patrón
    // que horno/cofre — la mesa sigue destilando en su dimensión).
    boot.open_brewing = None;
    // Fase 15A: la GUI de la mesa de encantamiento cierra al cruzar de
    // dimensión (el ítem de la ranura vuelve al inventario — patrón
    // cofre/horno, resuelto por el llamador de switch_dimension).
    if !boot.ench_item.is_empty() {
        boot.inventory.add_slot(boot.ench_item);
    }
    boot.ench_item = Slot::EMPTY;
    boot.ench_options = [None, None, None];
    boot.ench_gen_item = u16::MAX;
    boot.open_enchant = None;
    boot.craft_grid = [Slot::EMPTY; 9];
    boot.miner.reset();
    // Fase 13C: la etiqueta de dimensión de drops/vagonetas NUEVOS
    // sigue al jugador (los existentes conservan la suya).
    boot.drops.dim = to;
    boot.carts.dim = to;
    // Fase 15A: los orbes de XP NUEVOS también siguen al jugador.
    boot.mobs.xp.dim = to;
    // Fase 13D/14A: los mobs NO cruzan dimensiones (cada dimensión
    // tiene los suyos: wiki The Nether; el End no tiene mobs nativos
    // hasta la Fase 14B). Al saltar, se retiran los mobs que no
    // pertenecen a la dimensión activa y el aggro de manada del Zombie
    // Pigman se limpia (wiki Zombified Piglin: perdonan y vuelven a su
    // estado neutral).
    boot.mobs.remove_foreign(to);
    boot.mobs.clear_pigman_aggro();
    if boot.net.is_connected() {
        // Reaplicar ediciones de red de la dimensión destino (las que
        // llegaron mientras estaba aparcada) y avisar del cambio.
        {
            let map = &boot.net_edits_by_dim[to.index()];
            for (&(x, y, z), &(block, variant)) in map.iter() {
                boot.world.apply_network_block(x, y, z, block);
                if blocks::needs_variant(block) {
                    boot.world.set_variant(x, y, z, variant);
                }
            }
        }
        boot.net.send_teleport(
            boot.player.pos.x,
            boot.player.pos.y,
            boot.player.pos.z,
            to.as_u8(),
        );
    }
}

/// Regenera el mundo de la dimensión `dim` desde cero (determinista).
/// Solo es una red de seguridad del doble intercambio: la invariante
/// de `parks` garantiza que el mundo destino siempre está aparcado.
fn fresh_dim_world(dim: Dim, seed: u32) -> World {
    match dim {
        Dim::Overworld => World::new(seed),
        Dim::Nether => World::new_nether(World::nether_seed(seed)),
        Dim::End => World::new_end(seed),
    }
}

/// Fase 13C (wiki Nether Portal § "Linkage between Overworld and
/// Nether"): teletransporta al jugador a la otra dimensión. Pasos
/// congelados de la wiki:
/// 1. `{X, Y, Z} → {floor(X) ×/÷ 8, Y, floor(Z) ×/÷ 8}` (proporción
///    1:8 horizontal; la Y NO se modifica).
/// 2. Buscar el portal ACTIVO más cercano dentro de 128 bloques
///    (caja 257×257×128 recortada al mundo finito); activo = celda de
///    portal sin otra de portal debajo.
/// 3. Si no hay, crear uno en la posición válida más cercana de la
///    columna 33×33 ("on solid ground" + espacio), preferiendo la
///    orientación del portal de entrada y luego las otras 3.
/// 4. Rezago: portal FORZADO en la coordenada de destino (Y clampeada),
///    convirtiendo los bloques del camino, con 4 obsidianas extra a
///    cada lado ("to prevent the player from falling").
/// El jugador llega con los pies en la fila interior inferior del
/// portal; el yaw/pitch NO se tocan (wiki Trivia: "If you warp from
/// world to world, the direction you are facing is maintained").
fn teleport_dimension(boot: &mut Boot) {
    // Fase 14A (wiki The End): "Nether portals will not activate in the
    // End" — la lógica de portal 1:8 SOLO aplica entre Overworld y
    // Nether. Quien esté en el End usa `teleport_to_end` /
    // `switch_dimension` directos.
    if boot.dim == Dim::End {
        return;
    }
    dismount_if_riding(boot);
    // Eje del portal de salida (preferencia de orientación del paso 3).
    let p = boot.player.pos;
    let axis = nether::portal_axis_at(
        &boot.world,
        p.x.floor() as i32,
        p.y.floor() as i32,
        p.z.floor() as i32,
    );
    // Paso 1: conversión 1:8 (la Y se conserva tal cual).
    let (tx, tz) = nether::convert_coords(boot.dim == Dim::Nether, p.x, p.z);
    let ty = p.y.floor() as i32;
    // Intercambiar dimensiones (Overworld <-> Nether).
    let from_name = boot.dim.name();
    let to = if boot.dim == Dim::Nether {
        Dim::Overworld
    } else {
        Dim::Nether
    };
    switch_dimension(boot, to);
    // Pasos 2-4: encontrar o crear el portal de destino.
    let arrive = if let Some(cell) = nether::find_active_portal(&boot.world, tx, ty, tz) {
        // Paso 2: portal activo más cercano. El jugador llega con los
        // pies en la base de esa celda (sobre la obsidiana del marco).
        vec3(cell.0 as f32 + 0.5, cell.1 as f32, cell.2 as f32 + 0.5)
    } else {
        // Paso 3 (posición válida más cercana) o paso 4 (forzado).
        let fb = match nether::find_creation_spot(&boot.world, tx, ty, tz, axis) {
            Some(fb) => {
                // Wiki Trivia: el portal generado automáticamente trae
                // las 14 obsidianas ("the full 14 blocks").
                nether::build_portal(&mut boot.world, fb);
                fb
            }
            None => nether::build_forced_portal(&mut boot.world, tx, ty, tz, axis),
        };
        nether::player_spawn_in_portal(fb)
    };
    boot.player.pos = arrive;
    boot.player.vel = vec3(0.0, 0.0, 0.0);
    // El daño de caída no cruza dimensiones.
    boot.player.fall_distance = 0.0;
    boot.portal_charge = 0.0;
    boot.portal_must_exit = true;
    println!(
        "[nether] {} -> {}: destino ({}, {})",
        from_name,
        to.name(),
        tx,
        tz
    );
}

/// Fase 17A: serializa el Boot a `path` con la MISMA serialización del
/// comando IA `save` (orden canónico Overworld→Nether→End + byte `dim`
/// + todas las secciones v14..v20 al FINAL de la cola). La usan el
/// comando `save`, el menú «Guardar y salir» y el AUTOSAVE de muerte
/// hardcore (gated por `loaded_from_file`).
pub fn save_boot_to(boot: &Boot, path: &str) -> std::io::Result<u64> {
    save_boot_to_named(boot, path, &boot.world_name)
}

/// Como [`save_boot_to`] pero grabando `world_name` como nombre del mundo
/// en los metadatos v24 (lo usa «Guardar como...» y el comando `saveas`).
pub fn save_boot_to_named(boot: &Boot, path: &str, world_name: &str) -> std::io::Result<u64> {
    let ow = boot
        .parked(Dim::Overworld)
        .expect("overworld siempre presente");
    let ne = boot.parked(Dim::Nether).expect("nether siempre aparcado");
    let en = boot.parked(Dim::End).expect("end siempre aparcado");
    save::save_world_named_cheats(
        path,
        ow,
        ne,
        en,
        boot.dim.as_u8(),
        &boot.player,
        boot.spawn,
        boot.slot,
        boot.sens_mult,
        boot.fov_deg,
        &boot.inventory,
        &boot.drops,
        &boot.furnaces,
        boot.time.tick,
        &boot.food,
        &boot.carts,
        &boot.chests,
        boot.end_decor as u8,
        boot.dragon_dead as u8,
        &boot.brewing,
        &boot.weather,
        boot.hardcore,
        &boot.jukeboxes,
        // Fase 17D (wiki Achievement): máscara de logros (save v22).
        boot.achv.mask,
        // v28: trucos del modo 1 jugador.
        boot.cheats_enabled,
        world_name,
    )
}

/// Guarda el mundo actual como un mundo con nombre dentro de `mundos/`
/// (botón «Guardar como...» y comando IA `saveas`). Actualiza
/// `world_name`, `save_path` y `loaded_from_file` solo si el guardado
/// tiene éxito. Devuelve `(nombre, ruta, bytes)`.
pub fn save_as_named_world(
    boot: &mut Boot,
    raw_name: &str,
) -> std::io::Result<(String, String, u64)> {
    let name = save::sanitize_world_name(raw_name);
    let path = save::named_save_path(&name);
    let bytes = save_boot_to_named(boot, &path, &name)?;
    boot.save_path = path.clone();
    boot.world_name = name.clone();
    boot.loaded_from_file = true;
    Ok((name, path, bytes))
}

/// Comandos de IA que necesitan el Boot completo (persistencia y menús).
/// Se interceptan antes de construir `AiCtx` (que presta referencias
/// parciales). Devuelve true si el comando fue gestionado.
/// Pub para que el autotest conduzca `menu delete_world` / `save` /
/// `new_world` de forma determinista (Fase 17A).
pub fn handle_boot_command(
    boot: &mut Boot,
    out: &mut Vec<String>,
    cmd: &str,
    quit: &mut bool,
) -> bool {
    let mut words = cmd.split_whitespace();
    let verb = words.next().unwrap_or("");
    match verb {
        // Fase 17C (wiki Commands: «save-all - Forces the server to
        // write all pending changes to the world to disk»): alias de
        // `save` (el clon no tiene cola de escritura — `save` ya
        // vuelca todo). El mensaje interpola el verbo usado.
        "save" | "save-all" => {
            let explicit_path = words.next().map(String::from);
            let path = explicit_path
                .clone()
                .unwrap_or_else(|| boot.save_path.clone());
            // Fase 17A: `save <ruta>` ACTUALIZA boot.save_path — el
            // autosave de muerte hardcore y `menu delete_world` deben
            // apuntar al archivo correcto (la sonda guarda su mundo
            // hardcore en una ruta temporal y la borra al final).
            match save_boot_to(boot, &path) {
                Ok(bytes) => {
                    if let Some(p) = explicit_path {
                        boot.save_path = p;
                    }
                    out.push(format!("AI> OK {} {} ({} bytes)", verb, path, bytes))
                }
                Err(e) => out.push(format!("AI> ERR {} {}: {}", verb, path, e)),
            }
            true
        }
        // Varios mundos con nombre: guarda el mundo actual como
        // `mundos/<slug>-<hash>.mcworld` con metadatos de nombre y
        // versión del juego (equivale a «Guardar como...»).
        "saveas" | "save_as" => {
            let raw_name = cmd.trim_start_matches(verb).trim();
            if raw_name.is_empty() {
                out.push("AI> ERR uso: saveas <nombre del mundo>".to_string());
            } else {
                match save_as_named_world(boot, raw_name) {
                    Ok((name, path, bytes)) => out.push(format!(
                        "AI> OK {} {} ({} bytes) name=\"{}\" version={}",
                        verb, path, bytes, name, save::GAME_VERSION
                    )),
                    Err(e) => out.push(format!("AI> ERR {} {}: {}", verb, raw_name, e)),
                }
            }
            true
        }
        // Lista los mundos guardados (clásico + mundos con nombre) con
        // su versión del juego y formato.
        "worlds" => {
            let list = save::list_saves();
            for info in &list {
                let ver = info.game_version.as_deref().unwrap_or("-");
                let state = match &info.error {
                    Some(e) => format!("danado: {}", e),
                    None => format!(
                        "{} {}",
                        if info.hardcore { "hardcore" } else { info.mode.name() },
                        info.difficulty.name()
                    ),
                };
                out.push(format!(
                    "AI> WORLD path=\"{}\" name=\"{}\" version={} format=v{} {}",
                    info.path.replace('"', "\\\""),
                    info.name.replace('"', "\\\""),
                    ver,
                    info.format_version,
                    state
                ));
            }
            out.push(format!("AI> OK worlds {}", list.len()));
            true
        }
        // Fase 17C (wiki Commands: «stop - Gracefully shuts down the
        // server»): el clon es single-player (no hay servidor que
        // apagar) — `stop` es alias de `quit` (salida limpia).
        "stop" => {
            *quit = true;
            out.push("AI> OK stop".to_string());
            true
        }
        "load" => {
            let path = words
                .next()
                .map(String::from)
                .unwrap_or_else(|| boot.save_path.clone());
            match load_save_into_boot(boot, &path) {
                Ok(msg) => out.push(format!("AI> OK load {}", msg)),
                Err(e) => out.push(format!("AI> ERR load {}: {}", path, e)),
            }
            true
        }
        "new_world" => {
            // Fase 17A (wiki Hardcore): `new_world [hardcore]` — el
            // argumento opcional crea un mundo hardcore (muerte = fin
            // de juego, sin respawn). Mejora 1: `new_world creative`
            // crea un mundo nuevo directamente en modo Creativo.
            // Varios mundos: los tokens restantes (si hay) son el nombre.
            let arg = words.next().unwrap_or("");
            let hardcore = arg == "hardcore";
            let creative = arg == "creative";
            let rest: String = if hardcore || creative || arg.is_empty() {
                words.collect::<Vec<_>>().join(" ")
            } else {
                let mut v = vec![arg.to_string()];
                v.extend(words.map(String::from));
                v.join(" ")
            };
            let name = if rest.trim().is_empty() {
                None
            } else {
                Some(save::sanitize_world_name(&rest))
            };
            start_new_world_named(
                boot,
                hardcore,
                if creative {
                    GameMode::Creative
                } else {
                    GameMode::Survival
                },
                name.as_deref(),
            );
            out.push(if hardcore {
                "AI> OK new_world hardcore".to_string()
            } else if creative {
                "AI> OK new_world creative".to_string()
            } else {
                "AI> OK new_world".to_string()
            });
            true
        }
        "cheats" | "trucos" => {
            // v28: modo 1 jugador — activa/desactiva/consulta los trucos.
            let arg = words.next().unwrap_or("");
            match arg {
                "" | "get" => out.push(format!(
                    "AI> CHEATS {}",
                    if boot.cheats_enabled { "on" } else { "off" }
                )),
                "on" | "true" | "1" => {
                    boot.cheats_enabled = true;
                    out.push("AI> OK cheats on".to_string());
                }
                "off" | "false" | "0" => {
                    boot.cheats_enabled = false;
                    out.push("AI> OK cheats off".to_string());
                }
                "toggle" => {
                    boot.cheats_enabled = !boot.cheats_enabled;
                    out.push(format!(
                        "AI> OK cheats {}",
                        if boot.cheats_enabled { "on" } else { "off" }
                    ));
                }
                _ => out.push("AI> ERR uso: cheats [get|on|off|toggle]".to_string()),
            }
            true
        }
        "dim" => {
            // Fase 13C/14A (wiki The Nether / The End — "a second map" /
            // "a third map"): dimensión del jugador. `dim` consulta;
            // `dim overworld|nether|end` fuerza el salto. Entre
            // Overworld y Nether equivale a caminar hasta un portal
            // (conversión 1:8 + creación del portal de destino); el End
            // NO tiene portales del Nether ("Nether portals will not
            // activate in the End"): llegar es directo (plataforma de
            // llegada) y salir es directo al spawn del Overworld.
            let arg = words.next().unwrap_or("");
            let want = match arg {
                "" => None,
                "overworld" => Some(Dim::Overworld),
                "nether" => Some(Dim::Nether),
                "end" => Some(Dim::End),
                _ => {
                    out.push(
                        "AI> ERR dim: usa 'dim' (consulta) o 'dim overworld|nether|end'".to_string(),
                    );
                    return true;
                }
            };
            if let Some(want) = want {
                if want != boot.dim {
                    if want == Dim::End {
                        // Entrada directa al End (sin portal activo).
                        teleport_to_end(boot);
                    } else if boot.dim == Dim::End {
                        // Salida del End: salto directo al spawn del
                        // Overworld (no hay portales de vuelta en el
                        // End; la salida real es la Fase 14C).
                        switch_dimension(boot, want);
                        boot.player.pos = boot.spawn;
                        boot.player.vel = vec3(0.0, 0.0, 0.0);
                        boot.player.fall_distance = 0.0;
                    } else {
                        teleport_dimension(boot);
                    }
                }
            }
            out.push(format!("AI> OK dim={}", boot.dim.name()));
            true
        }
        "time" => {
            // Fase 8 (wiki Daytime): reloj del mundo.
            //   time get          -> tick actual + reloj HH:MM.
            //   time set <valor>  -> fija el tick. Nombres wiki: day=1000,
            //   noon=6000, sunset=12000, night=13000, midnight=18000,
            //   sunrise=23000. Encola el relight progresivo de todos los
            //   chunks (la luz de cielo interna cambió).
            let sub = words.next().unwrap_or("");
            if sub == "get" {
                out.push(format!(
                    "AI> TIME {} ({})",
                    boot.time.tick,
                    crate::time::clock_string(boot.time.tick)
                ));
            } else if sub == "set" {
                let tok = words.next().unwrap_or("");
                let named = match crate::ai::normalize_name(tok).as_str() {
                    "day" => Some(1000),
                    "noon" => Some(6000),
                    "sunset" => Some(12000),
                    "night" => Some(13000),
                    "midnight" => Some(18000),
                    "sunrise" | "dawn" => Some(23000),
                    _ => None,
                };
                match named.or_else(|| tok.parse::<u32>().ok()) {
                    Some(t) => {
                        boot.time.set_tick(t);
                        boot.relight_queue.clear();
                        boot.relight_queue.extend(0..boot.world.chunk_count());
                        out.push(format!(
                            "AI> OK time set {} ({})",
                            boot.time.tick,
                            crate::time::clock_string(boot.time.tick)
                        ));
                    }
                    None => out.push(
                        "AI> ERR uso: time set <ticks|day|noon|sunset|night|midnight|sunrise>"
                            .to_string(),
                    ),
                }
            } else if sub == "add" {
                // Fase 17C (wiki Commands: «time <set|add> <number>»,
                // «you can also subtract … by using a negative value»):
                // suma delta (admite NEGATIVOS) al tick actual con
                // reduce modular 24000. Mismo relight que `set`.
                let tok = words.next().unwrap_or("");
                match tok.parse::<i64>().ok() {
                    Some(delta) => {
                        let cur = boot.time.tick as i64;
                        let wrapped = ((cur + delta) % 24000 + 24000) % 24000;
                        boot.time.set_tick(wrapped as u32);
                        boot.relight_queue.clear();
                        boot.relight_queue.extend(0..boot.world.chunk_count());
                        out.push(format!(
                            "AI> OK time add {} ({})",
                            delta,
                            crate::time::clock_string(boot.time.tick)
                        ));
                    }
                    None => out.push(
                        "AI> ERR uso: time add <ticks (admite negativos)>".to_string(),
                    ),
                }
            } else {
                out.push(
                    "AI> ERR uso: time get | time set <ticks|day|noon|sunset|night|midnight|sunrise> | time add <n>"
                        .to_string(),
                );
            }
            true
        }
        "pause" => {
            if boot.screen == menu::Screen::Playing {
                boot.screen = menu::Screen::Paused;
                boot.menu_sel = 0;
                out.push("AI> OK pause".to_string());
            } else {
                out.push(format!(
                    "AI> ERR pause: solo en juego (pantalla actual: {})",
                    boot.screen.name()
                ));
            }
            true
        }
        "menu" => {
            let tok = words.next().unwrap_or("");
            // Fase 17A (wiki Hardcore): `menu delete_world` mapea el
            // botón único del fin de juego. SÓLO es válido con
            // screen=game_over (fuera de él, ERR).
            if tok == "delete_world" {
                if boot.screen != menu::Screen::GameOver {
                    out.push(format!(
                        "AI> ERR menu delete_world: sólo en game over (pantalla actual: {})",
                        boot.screen.name()
                    ));
                    return true;
                }
                menu::apply_action(boot, menu::MenuAction::DeleteWorld, quit);
                out.push("AI> OK menu delete_world".to_string());
                return true;
            }
            let action = match tok {
                "play" => menu::MenuAction::Play,
                "play_creative" => menu::MenuAction::PlayCreative,
                "play_hardcore" => menu::MenuAction::PlayHardcore,
                "continue" => menu::MenuAction::Continue,
                "worlds" => menu::MenuAction::OpenWorlds,
                "worlds_back" => menu::MenuAction::BackFromWorlds,
                "worlds_load" => menu::MenuAction::LoadSelectedWorld,
                "options" => menu::MenuAction::OpenOptions,
                "multiplayer" => menu::MenuAction::OpenMultiplayer,
                "disconnect" => menu::MenuAction::DisconnectServer,
                "back" => menu::MenuAction::BackFromOptions,
                "quit" => menu::MenuAction::QuitApp,
                "resume" => menu::MenuAction::Resume,
                "save_now" => menu::MenuAction::SaveNow,
                "save_as" => menu::MenuAction::OpenSaveAs,
                "confirm_name" => menu::MenuAction::ConfirmWorldName,
                "cancel_name" => menu::MenuAction::CancelWorldName,
                "save_quit" => menu::MenuAction::SaveAndQuit,
                "quit_no_save" => menu::MenuAction::QuitNoSave,
                "sens+" => menu::MenuAction::SensUp,
                "sens-" => menu::MenuAction::SensDown,
                "fov+" => menu::MenuAction::FovUp,
                "fov-" => menu::MenuAction::FovDown,
                "fps+" => menu::MenuAction::FpsUp,
                "fps-" => menu::MenuAction::FpsDown,
                "scale+" => menu::MenuAction::ScaleUp,
                "scale-" => menu::MenuAction::ScaleDown,
                "graphics" => menu::MenuAction::GraphicsCycle,
                "cheats_toggle" | "trucos" => menu::MenuAction::CheatsToggle,
                _ => {
                    out.push(
                        "AI> ERR uso: menu <play|play_creative|play_hardcore|continue|worlds|worlds_back|worlds_load|delete_world|options|multiplayer|disconnect|back|quit|resume|save_now|save_as|confirm_name|cancel_name|save_quit|quit_no_save|sens+|sens-|fov+|fov-|fps+|fps-|scale+|scale-|graphics>"
                            .to_string(),
                    );
                    return true;
                }
            };
            menu::apply_action(boot, action, quit);
            out.push(format!("AI> OK menu {}", tok));
            true
        }
        _ => false,
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let ai_mode = std::env::var("MC_AI").is_ok();
    let autotest_mode = std::env::var("MC_AUTOTEST").is_ok();
    let smoke = std::env::var("MC_SMOKE").is_ok();
    // Fase 17E (ROADMAP 17E §4): benchmark A/B del frustum culling —
    // MC_BENCH_FRAMES=<n> entra directo al juego (como smoke), renderiza
    // n frames con la vista de spawn fija, imprime las medias
    // ([bench] culling=ON/OFF ...) y sale. MC_CULL=0 apaga el culling
    // (baseline idéntico al de 17D).
    let bench_frames: Option<u32> = std::env::var("MC_BENCH_FRAMES")
        .ok()
        .and_then(|s| s.parse().ok());

    let mut boot = Boot::new();
    boot.cull = std::env::var("MC_CULL")
        .map(|v| v != "0")
        .unwrap_or(true);
    if smoke || bench_frames.is_some() {
        // El modo smoke entra directo al juego (los menús tienen sus propios
        // tests: autotest y sonda de IA). Idem el bench 17E.
        boot.screen = menu::Screen::Playing;
    }
    // Fase 17D (hook de desarrollo): MC_ACHV_SCREEN=1 abre el árbol de
    // logros directamente. Se usa junto a MC_SMOKE para la verificación
    // visual del popup/rejilla con PIL (ROADMAP 17D §8); en producción
    // la pantalla solo se abre desde el botón «Logros» de la pausa.
    if std::env::var("MC_ACHV_SCREEN").is_ok() {
        boot.screen = menu::Screen::Achievements;
    }

    // Captura de ratón para el look FPS. Solo mientras se juega (en los
    // menús se suelta para poder hacer clic); se difiere al primer frame
    // (la ventana ya está mapeada y XGrabPointer tiene más éxito) y se puede
    // desactivar con MC_NO_GRAB en entornos sin eventos raw XI2 (Xvfb,
    // algunos compositores): sin grab, el delta se calcula con la posición
    // absoluta del puntero.
    let no_grab = std::env::var("MC_NO_GRAB").is_ok();

    // ----- Modo autotest: guion determinista + código de salida -----
    if autotest_mode {
        let code = autotest::run(&mut boot).await;
        std::process::exit(code);
    }

    // ----- Modo IA: hilo lector de stdin -> canal -----
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    if ai_mode {
        println!("[ai] modo IA activo: comandos por stdin ('help' para la lista)");
        let _ = std::io::stdout().flush();
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::stdin().lock().lines() {
                match line {
                    Ok(l) => {
                        let t = l.trim().to_string();
                        if !t.is_empty() && tx.send(t).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            let _ = tx.send(String::new()); // centinela de fin de stdin
        });
    }

    let mut held: Vec<(KeyCode, u32)> = Vec::new();
    let mut pending_frames: Option<(u32, String)> = None;
    let mut pending_shot: Option<String> = None;
    let smoke_frames = 60u32;
    let mut quit = false;
    // Optimización: estado de pantalla completa (F11) para alternar.
    let mut fullscreen = false;
    // Tamaño de ventana recordado antes de entrar en pantalla completa
    // para intentar restaurarlo al salir (F11).
    let mut windowed_size: Option<(f32, f32)> = None;
    let mut restore_window_frames: u8 = 0;

    // ----- Bucle principal -----
    while !quit {
        let dt = get_frame_time().clamp(0.0, 0.05);
        // F11: alternar pantalla completa (ventana escalable; la UI y el
        // render se adaptan solos a screen_width()/screen_height()).
        if is_key_pressed(KeyCode::F11) {
            if fullscreen {
                fullscreen = false;
                macroquad::miniquad::window::set_fullscreen(false);
                // Algunos WMs (KWin/X11) dejan la ventana maximizada al
                // salir; se pide el tamaño recordado durante un par de
                // frames para restaurar la ventana de 1280×720.
                restore_window_frames = 3;
            } else {
                windowed_size = Some((screen_width(), screen_height()));
                fullscreen = true;
                macroquad::miniquad::window::set_fullscreen(true);
            }
        } else if restore_window_frames > 0 && !fullscreen {
            restore_window_frames -= 1;
            if let Some((w, h)) = windowed_size {
                macroquad::miniquad::window::set_window_size(
                    w.round().max(320.0) as u32,
                    h.round().max(240.0) as u32,
                );
            }
        }
        // Mejora 5: M silencia/reactiva el audio (sin afectar al inventario
        // cuando se está escribiendo en el buscador creativo).
        if is_key_pressed(KeyCode::M)
            && !(boot.screen == menu::Screen::Inventory && boot.creative_search_focused)
            && boot.screen != menu::Screen::WorldName
            && boot.screen != menu::Screen::Multiplayer
        {
            boot.audio.toggle_mute();
        }
        // Fase 17E: cronómetro del frame completo (modo MC_BENCH_FRAMES).
        let t_frame = std::time::Instant::now();

        // --- Captura de cursor: solo mientras se juega (menús la sueltan) ---
        if boot.screen == menu::Screen::Playing {
            if !no_grab && !boot.mouse_grabbed && boot.frame >= 1 {
                set_cursor_grab(true);
                boot.mouse_grabbed = true;
            }
        } else if boot.mouse_grabbed {
            set_cursor_grab(false);
            boot.mouse_grabbed = false;
        }

        // Bug #3: el cursor se OCULTA mientras se juega (comportamiento
        // vanilla: el puntero queda capturado para controlar la vista y
        // nunca se pinta); en los menús se vuelve a mostrar. Solo se
        // conmuta en el cambio de estado (las llamadas X11 cuestan).
        let want_hidden = boot.screen == menu::Screen::Playing;
        if want_hidden != boot.cursor_hidden {
            show_mouse(!want_hidden);
            boot.cursor_hidden = want_hidden;
        }

        // --- Ratón: delta en píxeles con signo correcto. Se rastrea también
        // en menús (para que al volver al juego no haya salto de cámara),
        // pero la cámara solo reacciona mientras se juega. ---
        let mp = vec2(mouse_position().0, mouse_position().1);
        if !boot.mouse_inited {
            boot.last_mouse_px = mp;
            boot.mouse_inited = true;
        } else {
            let d = mouse_delta_px(
                boot.last_mouse_px,
                mp,
                vec2(screen_width(), screen_height()),
                boot.mouse_grabbed,
            );
            boot.last_mouse_px = mp;
            if boot.screen == menu::Screen::Playing && !boot.chat_open {
                boot.player.look(d.x * boot.sens_mult, d.y * boot.sens_mult);
            }
        }

        // --- Comandos de IA desde stdin (funcionan en cualquier pantalla) ---
        if ai_mode {
            let mut out: Vec<String> = Vec::new();
            while let Ok(cmd) = rx.try_recv() {
                if cmd.is_empty() {
                    // stdin cerrado (EOF): salir limpiamente.
                    quit = true;
                    break;
                }
                if cmd == "quit" {
                    out.push("AI> OK quit".to_string());
                    quit = true;
                    break;
                }
                // Comandos que necesitan el Boot completo (persistencia y
                // menús): se interceptan antes de prestar referencias.
                if handle_boot_command(&mut boot, &mut out, &cmd, &mut quit) {
                    continue;
                }
                let hit = boot.player.raycast(&boot.world);
                let mut ctx = AiCtx {
                    world: &mut boot.world,
                    player: &mut boot.player,
                    slot: &mut boot.slot,
                    sens_mult: &mut boot.sens_mult,
                    held: &mut held,
                    pending_frames: &mut pending_frames,
                    pending_shot: &mut pending_shot,
                    hit,
                    spawn: &mut boot.spawn,
                    time: &mut boot.time,
                    // Fase 9 (wiki Food/Hunger): estado de comida.
                    food: &mut boot.food,
                    screen: &mut boot.screen,
                    inventory: &mut boot.inventory,
                    drops: &mut boot.drops,
                    craft_grid: &mut boot.craft_grid,
                    furnaces: &mut boot.furnaces,
                    open_furnace: &mut boot.open_furnace,
                    open_chest: &mut boot.open_chest,
                    open_enchant: &mut boot.open_enchant,
                    // Fase 15B (wiki Brewing Stand): mesas de brewing
                    // y su GUI abierta.
                    brewing: &mut boot.brewing,
                    open_brewing: &mut boot.open_brewing,
                    // Fase 17B (wiki Jukebox): registro de jukeboxes.
                    jukeboxes: &mut boot.jukeboxes,
                    // Fase 12B: vagonetas.
                    carts: &mut boot.carts,
                    // Fase 18C: bobber de pesca (comandos fish).
                    fishing: &mut boot.fishing,
                    // Fase 12C: cofres sueltos.
                    chests: &mut boot.chests,
                    // Fase 13C/14A: dimensión del jugador (STATE "dim").
                    dim: boot.dim,
                    // Fase 17A (wiki Hardcore): flag del mundo (STATE
                    // "hardcore" + comando respawn).
                    hardcore: boot.hardcore,
                    world_name: &boot.world_name,
                    game_version: save::GAME_VERSION,
                    cheats: boot.cheats_enabled,
                    // Fase 10 (wiki Mob): mobs del mundo.
                    mobs: &mut boot.mobs,
                    // Fase 16F: clima (comandos weather/lightning).
                    weather: &mut boot.weather,
                    // Fase 17D: logros (comando inventory open).
                    achv: &mut boot.achv,
                    frame: boot.frame,
                    mining: boot.miner.progress,
                    swing: boot.swing,
                    out: &mut out,
                };
                let is_respawn_cmd = cmd.split_whitespace().next() == Some("respawn");
                ai::dispatch(&mut ctx, &cmd);
                if is_respawn_cmd && !boot.hardcore && !boot.player.dead {
                    // El comando IA `respawn` revive directamente; rearmar
                    // los one-shot de muerte igual que respawn_from_death.
                    boot.inventory_death_handled = false;
                    boot.xp_death_handled = false;
                }
            }
            for line in &out {
                println!("{}", line);
            }
            if !out.is_empty() {
                let _ = std::io::stdout().flush();
            }
        }

        // --- Multijugador: drenar eventos de red (no bloqueante) y
        // enviar estado/edits SIEMPRE que haya conexión, esté en la
        // pantalla que esté (pausa, inventario, menús…): así el servidor
        // no expulsa al jugador por inactividad mientras está conectado.
        poll_network(&mut boot);
        boot.net.update_animations(dt);
        pump_net_playing(&mut boot, dt);
        let chat_was_open = boot.chat_open;
        handle_chat_input(&mut boot);

        // --- Cuenta atrás de teclas virtuales (IA) ---
        for (_, n) in held.iter_mut() {
            *n = n.saturating_sub(1);
        }
        held.retain(|&(_, n)| n > 0);

        // Fuera del juego el minado se cancela (Fase 6).
        if boot.screen != menu::Screen::Playing {
            boot.miner.reset();
        }

        // --- Fase 14C: créditos del End (overlay; mundo congelado) ---
        // Se salta con Espacio/Enter/clic izquierdo; también termina
        // solo cuando el texto ha scrollado entero (simplificación
        // documentada: el texto es ORIGINAL y mucho más breve que el
        // End Poem de vanilla, ~8 minutos). Al salir, el jugador
        // reaparece en el spawn del Overworld (fiel: tras los créditos
        // el jugador despierta en el punto de aparición del mundo).
        if boot.screen == menu::Screen::Credits {
            boot.credits_t += dt;
            let skipped = is_key_pressed(KeyCode::Space)
                || is_key_pressed(KeyCode::Enter)
                || is_mouse_button_pressed(MouseButton::Left);
            let finished = boot.credits_t * CREDITS_SCROLL_PX_S
                > screen_height() + (CREDITS_LINES.len() as f32 + 1.0) * CREDITS_LINE_H;
            if skipped || finished {
                skip_credits(&mut boot);
            }
        }

        if boot.screen == menu::Screen::Playing {
            // Streaming/generación automática de chunks ANTES de la física
            // del frame (el render lo vuelve a llamar de forma idempotente).
            boot.sync_chunk_stream();
            // --- Teclas de sensibilidad ---
            if !boot.chat_open && is_key_pressed(KeyCode::LeftBracket) {
                boot.sens_mult = (boot.sens_mult / 1.25).max(0.1);
            }
            if !boot.chat_open && is_key_pressed(KeyCode::RightBracket) {
                boot.sens_mult = (boot.sens_mult * 1.25).min(10.0);
            }

            // --- Entrada de movimiento (teclas físicas + virtuales) ---
            let held_w = held.iter().any(|&(k, _)| k == KeyCode::W);
            let held_s = held.iter().any(|&(k, _)| k == KeyCode::S);
            let held_a = held.iter().any(|&(k, _)| k == KeyCode::A);
            let held_d = held.iter().any(|&(k, _)| k == KeyCode::D);
            let held_space = held.iter().any(|&(k, _)| k == KeyCode::Space);
            let held_shift = held.iter().any(|&(k, _)| k == KeyCode::LeftShift);
            let held_ctrl = held.iter().any(|&(k, _)| k == KeyCode::LeftControl);

            let fwd = boot.player.horizontal_forward();
            let right = boot.player.right();
            let mut wish = vec3(0.0, 0.0, 0.0);
            if !boot.chat_open && (is_key_down(KeyCode::W) || held_w) {
                wish += fwd;
            }
            if !boot.chat_open && (is_key_down(KeyCode::S) || held_s) {
                wish -= fwd;
            }
            if !boot.chat_open && (is_key_down(KeyCode::D) || held_d) {
                wish += right;
            }
            if !boot.chat_open && (is_key_down(KeyCode::A) || held_a) {
                wish -= right;
            }
            let sprint_want = !boot.chat_open && (is_key_down(KeyCode::LeftShift) || held_shift);
            let up = !boot.chat_open && (is_key_down(KeyCode::Space) || held_space);
            let down = !boot.chat_open && (is_key_down(KeyCode::LeftControl) || held_ctrl);
            // Fase 9 (wiki Hunger § Sprinting): esprintar requiere hambre
            // ≥ 7; por debajo se pierde hasta recuperarla. Agacharse
            // (Ctrl sin volar) impide esprintar.
            let sprint = sprint_want && !down && boot.food.can_sprint();

            // Corrección C3: F3 (como el depurador de Minecraft) alterna el
            // overlay de depuración; oculto por defecto.
            if !boot.chat_open && is_key_pressed(KeyCode::F3) {
                boot.debug_hud = !boot.debug_hud;
            }
            if !boot.chat_open && is_key_pressed(KeyCode::F) && !boot.player.dead {
                // El vuelo solo está disponible en creativo (wiki Game mode).
                if boot.player.mode == crate::player::GameMode::Creative {
                    boot.player.flying = !boot.player.flying;
                    boot.player.vel.y = 0.0;
                }
            }
            // Corrección C7 (Minecraft 1.0: en supervivencia no existe una
            // tecla para cambiar de modo de juego): la conmutación
            // supervivencia <-> creativo con G queda SOLO para las sesiones
            // de testeo con IA (MC_AI=1, que la usan con entrada real:
            // ai_probe/selftest). En una partida normal G no hace nada.
            if ai_mode && !boot.chat_open && is_key_pressed(KeyCode::G) && !boot.player.dead {
                boot.player.set_mode(boot.player.mode.other());
            }
            if !boot.chat_open && is_key_pressed(KeyCode::E) && !boot.player.dead {
                // Wiki Inventory: la tecla E abre el inventario.
                boot.screen = menu::Screen::Inventory;
                // Fase 17D (wiki Achievement): abrir el inventario
                // dispara Taking Inventory (cualquier modo — wiki).
                boot.achv.on_inventory_open();
            }
            if !chat_was_open && !boot.chat_open && is_key_pressed(KeyCode::Escape) {
                // Wiki Game Menu: Esc pausa el juego y abre el menú de pausa
                // (no sale: para salir está "Guardar y salir" / "Salir").
                // Si el chat estaba abierto, Esc solo lo cierra.
                boot.screen = menu::Screen::Paused;
                boot.menu_sel = 0;
            }

            if boot.player.dead {
                if boot.hardcore {
                    // Fase 17A (wiki Hardcore): «When the player dies,
                    // the game over screen only offers a button to
                    // delete the world save instead of survival mode's
                    // Respawn or Title menu buttons» — SIN respawn:
                    // one-shot por muerte = autosave (SOLO si el mundo
                    // vino de un archivo; un `new_world` recién creado
                    // no tiene archivo que sobrescribir) + pantalla de
                    // fin de juego. El mundo queda congelado hasta
                    // pulsar el botón (o cerrar la ventana).
                    tick_hardcore_death(&mut boot);
                } else {
                    // Pantalla de muerte: física congelada; Espacio o clic
                    // izq. respawn en el punto de aparición del mundo.
                    if !boot.chat_open
                        && (is_key_pressed(KeyCode::Space)
                            || is_mouse_button_pressed(MouseButton::Left))
                    {
                        respawn_from_death(&mut boot);
                    }
                }
            } else {
                // Q (wiki Controls): soltar 1 objeto de la ranura
                // seleccionada; Ctrl+Q suelta la pila completa. Se lanza
                // 2 celdas delante (fuera del radio de recogida) con un
                // pequeño retardo para que sea útil incluso con el
                // inventario lleno.
                if !boot.chat_open && is_key_pressed(KeyCode::Q) {
                    let whole_stack = is_key_down(KeyCode::LeftControl)
                        || is_key_down(KeyCode::RightControl);
                    drop_selected_item(&mut boot, whole_stack);
                }
                // Fase 9 (wiki Exhaustion): el movimiento esprintado, los
                // saltos y el daño recibido acumulan agotamiento. Valores
                // de la época 1.0: esprint 0.1/m, salto 0.2, salto
                // esprintando 0.8, daño 0.3 (acumulado en el jugador).
                let pos_before = boot.player.pos;
                let was_on_ground = boot.player.on_ground;
                // Fase 12B (wiki Minecart: para bajar de la vagoneta se
                // pulsa la tecla de AGACHARSE — en Java Shift, aquí Ctrl,
                // pues Shift es esprintar). También sigue valiendo el clic
                // derecho sobre la vagoneta (`try_cart_interact`).
                if boot.player.riding_cart.is_some()
                    && (is_key_pressed(KeyCode::LeftControl)
                        || is_key_pressed(KeyCode::RightControl))
                {
                    dismount_cart(&mut boot);
                }
                // Fase 12B (wiki Minecart): el jugador MONTADO no se mueve
                // por sus propios medios ("the player cannot move"): su
                // posición sigue a la vagoneta, que corre a 20 Hz en
                // `tick_carts`.
                if boot.player.riding_cart.is_some() {
                    boot.player.sprinting = false;
                    sync_rider(&mut boot);
                } else if boot.player.riding_pig.is_some() {
                    // Fase 18D (ROADMAP 18D §3.3): montado en un cerdo
                    // ensillado — el jugador es LLEVADO por el cerdo
                    // (mismo patrón que la vagoneta 12B: la física
                    // propia se omite; el cerdo corre a 20 Hz en
                    // `mobs.update`).
                    boot.player.sprinting = false;
                    sync_rider_pig(&mut boot);
                } else {
                    boot.player.update(&boot.world, dt, wish, up, down, sprint);
                }
                // Fase 18A (ROADMAP 18A §3.6): pisoteo del jugador
                // (función extraída — el autotest la llama igual que
                // el bucle principal).
                player_trample_step(&mut boot, was_on_ground);
                // Fase 6: polvo de pasos/aterrizaje (coste despreciable).
                if boot.player.riding_cart.is_none() && boot.player.riding_pig.is_none() {
                    let moved_h = ((boot.player.pos.x - pos_before.x).powi(2)
                        + (boot.player.pos.z - pos_before.z).powi(2))
                        .sqrt();
                    let feet = boot.player.pos;
                    boot.particles.footstep(
                        &boot.world,
                        feet,
                        moved_h,
                        sprint,
                        boot.player.on_ground,
                        boot.player.flying,
                    );
                    if !was_on_ground && boot.player.on_ground && !boot.player.flying {
                        boot.particles.land_puff(&boot.world, feet);
                    }
                }
                // Fase 18D (ROADMAP 18D §3.3): montado en cerdo el
                // desgaste por movimiento se OMITE (el jugador no se
                // mueve por sus propios medios — mismo criterio que
                // la vagoneta).
                if boot.player.mode == GameMode::Survival
                    && boot.player.riding_cart.is_none()
                    && boot.player.riding_pig.is_none()
                {
                    let moved = ((boot.player.pos.x - pos_before.x).powi(2)
                        + (boot.player.pos.z - pos_before.z).powi(2))
                        .sqrt();
                    if sprint && moved > 0.0 {
                        boot.food.add_exhaustion(crate::food::EXH_SPRINT_PER_M * moved);
                    }
                    if was_on_ground && up && !boot.player.on_ground && !boot.player.flying {
                        let cost = if sprint {
                            crate::food::EXH_SPRINT_JUMP
                        } else {
                            crate::food::EXH_JUMP
                        };
                        boot.food.add_exhaustion(cost);
                    }
                    if boot.player.dmg_exhaustion > 0.0 {
                        boot.food.add_exhaustion(boot.player.dmg_exhaustion);
                        boot.player.dmg_exhaustion = 0.0;
                    }
                }
                // Fase 12B (wiki Minecart): caminar contra una vagoneta
                // la empuja (se puede "push the minecart yourself and
                // then jump in"). Fase 13C: solo las de la dimensión
                // activa (las de la otra están congeladas).
                push_carts(&mut boot, dt);
                // Drops (Fase 4): gravedad, atracción y recogida. Los de
                // la OTRA dimensión se congelan dentro del propio gestor
                // (ItemDrop.dim, Fase 13C).
                // Fase 17D (wiki Achievement): los ítems RECOGIDOS por
                // contacto disparan los logros de pickup (Getting Wood,
                // Cow Tipper, DIAMONDS!, Into Fire — ROADMAP 17D §2).
                // Fase 22A: los cactus colapsados por una COLOCACIÓN
                // (lista read-before-write de do_place) sueltan aquí sus
                // ítems (×1 cada uno — sin gate de herramienta).
                if !boot.world.cactus_pending_drops.is_empty() {
                    let loot = items::drops_for(blocks::CACTUS, 0.0, None);
                    for &(cx, cy, cz) in &boot.world.cactus_pending_drops {
                        for (item, count) in &loot {
                            boot.drops.spawn(drops::spawn_pos(cx, cy, cz), *item, *count);
                        }
                    }
                    boot.world.cactus_pending_drops.clear();
                }
                let picked =
                    boot.drops.update(&boot.world, &boot.player, &mut boot.inventory, dt);
                if !picked.is_empty() {
                    boot.audio.play_cue(audio::AudioCue::Pickup);
                }
                for item in picked {
                    boot.achv.on_pickup(item);
                }
                // Fase 15A (wiki Experience): orbes de XP — gravedad
                // suave, imán y recogida. Los de la OTRA dimensión se
                // congelan dentro del propio gestor (XpOrb.dim). En
                // multijugador el invitado no simula la física: las
                // posiciones llegan del anfitrión y solo detecta contacto.
                if guest_online(&boot) {
                    let got = boot.mobs.xp.collect_net_client(&mut boot.player);
                    for id in got {
                        boot.net_xp_suppressed.insert(id);
                        let p = boot.player.pos;
                        send_mob_action(
                            &boot,
                            net::NetMobAction::XpPickup {
                                id,
                                x: p.x,
                                y: p.y + 0.9,
                                z: p.z,
                            },
                        );
                    }
                } else {
                    boot.mobs.xp.update(&boot.world, &mut boot.player, dt);
                }
                // Fase 13C (wiki Nether Portal: "When the player stands
                // in a Nether portal block for a few seconds, the player
                // is taken to The Nether. The player can step out of a
                // portal before it completes its animation to abort the
                // teleport."). Basta intersectar UNA celda de portal con
                // la caja del jugador ("It only takes one block of
                // portal to teleport"); salir antes cancela la carga.
                tick_portal_charge(&mut boot, dt);
            }

            // --- Interacción con bloques (ratón físico) ---
            // Bug #1: el golpeo decae cada frame mientras se juega.
            boot.swing = (boot.swing - dt).max(0.0);
            let hit = boot.player.raycast(&boot.world);
            let hit_id = hit.map(|h| boot.world.get(h.block.x, h.block.y, h.block.z));

            if ai_mode {
                // Evidencia de eventos físicos para el conductor IA.
                if is_mouse_button_pressed(MouseButton::Left) {
                    println!("AI> EVENT left_pressed looking={}", look_str(hit, hit_id));
                }
                if is_mouse_button_released(MouseButton::Left) {
                    println!("AI> EVENT left_released looking={}", look_str(hit, hit_id));
                }
                if is_mouse_button_pressed(MouseButton::Right) {
                    println!("AI> EVENT right_pressed looking={}", look_str(hit, hit_id));
                }
                // Fase 16A: soltar el clic derecho con el arco cargado
                // dispara la flecha (wiki Bow: "when released").
                if is_mouse_button_released(MouseButton::Right) {
                    println!("AI> EVENT right_released looking={}", look_str(hit, hit_id));
                }
            }
            if !boot.player.dead {
                let creative = boot.player.mode == GameMode::Creative;
                // Mejora 1 (MC 1.0: «pick block» en creativo): clic central
                // sobre un bloque copia su forma de ítem a la ranura
                // seleccionada con pila completa (64 / 1).
                if !boot.chat_open && creative && is_mouse_button_pressed(MouseButton::Middle) {
                    if let Some(h) = hit {
                        let b = boot.world.get(h.block.x, h.block.y, h.block.z);
                        if let Some(slot) = creative::pick_block_slot(b) {
                            boot.inventory.slots[boot.slot] = slot;
                        }
                    }
                }
                let sel = boot.inventory.selected(boot.slot);
                let tool = items::tool_info(sel.item);
                if !boot.chat_open && is_mouse_button_pressed(MouseButton::Left) {
                    // Bug #1 (MC 1.0): todo clic izquierdo mueve el brazo
                    // (ataque a mobs/vagonetas, rotura instantánea, o al
                    // aire — en el vanilla también se golpea al aire).
                    boot.swing = SWING_DUR;
                    // Fase 10 (wiki Sword/Damage): el ataque cuerpo a
                    // cuerpo contra mobs o jugadores remotos (PvP) tiene
                    // PRIORIDAD: raycast desde los ojos a sus cajas; si el
                    // objetivo está más cerca que el bloque apuntado (o no
                    // hay bloque), se golpea. Daño de espada 1.0: madera 4,
                    // piedra 5, hierro 6, diamante 7 (a mano limpia 1). Cada
                    // golpe gasta 1 de durabilidad (wiki Durability) y
                    // aplica knockback.
                    let mut attacked = false;
                    let aimed_player = aimed_remote_player(&boot);
                    // Fase 13D (wiki Ghast): "The player can reflect
                    // fireballs by hitting them with anything before
                    // they impact, even bare hands" — el golpe desvía
                    // el fireball de Ghast más cercano en alcance. Los
                    // de Blaze NO son desviables (wiki Blaze: "cannot
                    // be deflected") y el golpe no gasta durabilidad
                    // (no es un mob). Prioridad sobre mobs/bloques.
                    if let Some((fi, _)) = boot.mobs.raycast_fireballs(
                        boot.player.eye_pos(),
                        boot.player.forward(),
                        crate::player::REACH,
                    ) {
                        if guest_online(&boot) {
                            send_mob_action(
                                &boot,
                                net::NetMobAction::DeflectFireball(fi as u16),
                            );
                            attacked = true;
                        } else if boot.mobs.deflect_fireball(fi) {
                            attacked = true;
                        }
                    }
                    if !attacked {
                        if let Some((mid, mdist)) = aimed_mob(&boot) {
                            let bdist = hit.map(|h| {
                                let c = vec3(
                                    h.block.x as f32 + 0.5,
                                    h.block.y as f32 + 0.5,
                                    h.block.z as f32 + 0.5,
                                );
                                (c - boot.player.eye_pos()).length()
                            });
                            let player_closer = aimed_player
                                .map_or(false, |(_, pdist)| pdist < mdist);
                            if !player_closer && bdist.map_or(true, |bd| mdist < bd) {
                                let sel = boot.inventory.selected(boot.slot);
                                let ench = sel.ench;
                                let mut dmg = items::melee_damage(sel.item);
                                // Fase 15B (wiki Potion of Strength):
                                // "Adds 3 damage to all attacks, with or
                                // without weapons" (+3/nivel; la II suma
                                // 6 = +3×nivel 2). Mejora 2 (Weakness):
                                // −4 de daño melee por nivel.
                                dmg = (dmg + boot.player.effects.strength_bonus()
                                    - boot.player.effects.weakness_penalty())
                                    .max(0);
                                // Fase 15A (wiki Enchanting, efectos de
                                // armas): Sharpness +1 HP/nivel; Smite
                                // +2 HP/nivel contra Zombie/Skeleton/
                                // ZombiePigman; Bane of Arthropods +2
                                // HP/nivel contra Spider (único
                                // arácnido del clon — decisión ROADMAP).
                                if let Some(mk) = boot.mobs.get(mid).map(|m| m.kind) {
                                    if crate::enchant::has(ench, crate::enchant::SHARPNESS) {
                                        dmg += crate::enchant::get(ench, crate::enchant::SHARPNESS) as i32;
                                    }
                                    if matches!(
                                        mk,
                                        mobs::MobKind::Zombie
                                            | mobs::MobKind::Skeleton
                                            | mobs::MobKind::ZombiePigman
                                    ) && crate::enchant::has(ench, crate::enchant::SMITE)
                                    {
                                        dmg += 2 * crate::enchant::get(ench, crate::enchant::SMITE) as i32;
                                    }
                                    if mk == mobs::MobKind::Spider
                                        && crate::enchant::has(ench, crate::enchant::BANE_OF_ARTHROPODS)
                                    {
                                        dmg += 2 * crate::enchant::get(ench, crate::enchant::BANE_OF_ARTHROPODS) as i32;
                                    }
                                }
                                // Knockback: el knockback HORIZONTAL del
                                // golpe ×(1 + 0.5×nivel) (valor
                                // documentado — ROADMAP 15A).
                                let kb_mult = if crate::enchant::has(ench, crate::enchant::KNOCKBACK) {
                                    1.0 + 0.5 * crate::enchant::get(ench, crate::enchant::KNOCKBACK) as f32
                                } else {
                                    1.0
                                };
                                // 17-dic-2026 (pedido del usuario): el
                                // golpe cuerpo a cuerpo hace retroceder
                                // LEVEMENTE al mob (antes vel.x/z ni se
                                // integraba; ahora mobs.rs lo aplica con
                                // fricción: ~0.5–0.9 bloques de retroceso).
                                let kb = match boot.mobs.get(mid) {
                                    Some(m) => {
                                        let d = mobs::toward(boot.player.pos, m.pos);
                                        vec3(d.x * 4.0 * kb_mult, 3.0, d.z * 4.0 * kb_mult)
                                    }
                                    None => vec3(0.0, 3.0, 0.0),
                                };
                                // Fire Aspect: el golpe ENCIENDE al mob
                                // (wiki: "Sets the target on fire").
                                let fire_aspect = if crate::enchant::has(
                                    ench,
                                    crate::enchant::FIRE_ASPECT,
                                ) {
                                    crate::enchant::get(ench, crate::enchant::FIRE_ASPECT)
                                } else {
                                    0
                                };
                                // Looting: +nivel al máximo de los drops.
                                let looting = crate::enchant::get(ench, crate::enchant::LOOTING);
                                // Fase 17D (wiki Overkill): «Deal 8
                                // hearts of damage in a single hit» —
                                // 8 corazones = 16 HP. Se cuenta el daño
                                // INFLIGIDO (aunque el mob sobreviva).
                                boot.achv.on_big_hit(dmg);
                                if guest_online(&boot) {
                                    // Invitado: el anfitrión aplica el golpe
                                    // sobre su simulación y difunde el botín.
                                    send_mob_action(
                                        &boot,
                                        net::NetMobAction::Attack {
                                            id: mid,
                                            damage: dmg.max(0).min(u16::MAX as i32) as u16,
                                            kb: [kb.x, kb.y, kb.z],
                                            looting,
                                            fire_aspect,
                                        },
                                    );
                                } else {
                                    if fire_aspect > 0 {
                                        boot.mobs.set_fire_aspect(mid, fire_aspect);
                                    }
                                    let _ = boot.mobs.hit_mob(
                                        mid,
                                        dmg,
                                        kb,
                                        &mut boot.drops,
                                        looting,
                                    );
                                }
                                if !creative {
                                    damage_tool(&mut boot.inventory, boot.slot, frame_roll(boot.frame));
                                }
                                attacked = true;
                            }
                        }
                    }
                    if !attacked {
                        // PvP: golpear a un jugador remoto si está en el
                        // punto de mira, más cerca que el bloque apuntado
                        // y el servidor tiene PvP activado.
                        if let Some((pid, pdist)) = aimed_player {
                            let bdist = hit.map(|h| {
                                let c = vec3(
                                    h.block.x as f32 + 0.5,
                                    h.block.y as f32 + 0.5,
                                    h.block.z as f32 + 0.5,
                                );
                                (c - boot.player.eye_pos()).length()
                            });
                            if bdist.map_or(true, |bd| pdist < bd)
                                && attack_remote_player(&mut boot, pid)
                            {
                                attacked = true;
                            }
                        }
                    }
                    if !attacked {
                        // Fase 12B (wiki Minecart): golpear una vagoneta
                        // la RECOGE como ítem; tiene prioridad sobre el
                        // bloque apuntado si está más cerca (mismo
                        // criterio que el ataque a mobs).
                        if let Some((cid, cdist)) = aimed_cart(&boot) {
                            let bdist = hit.map(|h| {
                                let c = vec3(
                                    h.block.x as f32 + 0.5,
                                    h.block.y as f32 + 0.5,
                                    h.block.z as f32 + 0.5,
                                );
                                (c - boot.player.eye_pos()).length()
                            });
                            if bdist.map_or(true, |bd| cdist < bd) {
                                grab_cart(&mut boot, cid);
                                attacked = true;
                            }
                        }
                    }
                    if !attacked {
                        if let Some(h) = hit {
                            let id = boot.world.get(h.block.x, h.block.y, h.block.z);
                            // Fase 13B (wiki Nether Portal): "As of the
                            // 1.9 prerelease, it is possible to smash
                            // portals by simply punching them" — un
                            // GOLPE (clic izquierdo) apaga el portal
                            // ENTERO (la agrupación conectada de celdas;
                            // wiki: "Like Bedrock, portal blocks cannot
                            // be broken (although they can disappear)").
                            // Sin drops y sin desgaste: el desgaste del
                            // FAS es del clic DERECHO (wiki FAS). El
                            // minado por progreso no aplica (el portal
                            // no es `breakable`).
                            if id == blocks::NETHER_PORTAL {
                                crate::portal::deactivate_at(
                                    &mut boot.world,
                                    h.block.x,
                                    h.block.y,
                                    h.block.z,
                                );
                                boot.miner.reset();
                            }
                            // Creativo: romper al instante (wiki Game mode).
                            // Supervivencia: los bloques instantáneos (dureza
                            // <= 0, p.ej. la Antorcha) también; el resto se
                            // mina manteniendo el clic (wiki Breaking).
                            // Fase 22B (wiki Shears_2011 trivia): las
                            // tijeras sobre CUALQUIER lana rompen
                            // INSTANTÁNEO (la dureza 0.8 se ignora).
                            let instant = creative
                                || (sel.item == items::SHEARS && blocks::is_wool_any(id))
                                || tools::break_seconds(id, tool.as_ref()) <= 0.0;
                            if instant && blocks::breakable(id) {
                                break_with_tool(
                                    &mut boot.world,
                                    h,
                                    &mut boot.drops,
                                    &mut boot.inventory,
                                    boot.slot,
                                    creative,
                                    frame_roll(boot.frame),
                                    &mut boot.furnaces,
                                    &mut boot.chests,
                                    &mut boot.brewing,
                                    &mut boot.jukeboxes,
                                    &mut boot.food,
                                );
                                boot.particles.block_break_burst(
                                    vec3(
                                        h.block.x as f32 + 0.5,
                                        h.block.y as f32 + 0.5,
                                        h.block.z as f32 + 0.5,
                                    ),
                                    id,
                                );
                                boot.audio.play_cue(audio::AudioCue::Break);
                                boot.miner.reset();
                            }
                        }
                    }
                }
                // Minado con el clic mantenido (Fase 6).
                if !boot.chat_open && !creative && is_mouse_button_down(MouseButton::Left) {
                    if let Some(h) = hit {
                        let id = boot.world.get(h.block.x, h.block.y, h.block.z);
                        // Fase 11 (wiki Water): minar bajo el agua es 5×
                        // más lento y, estando también en el aire, 25×.
                        // Fase 15A (wiki Enchanting, Efficiency): +10%
                        // de velocidad de minado por nivel (tiempo /
                        // (1 + 0.1×nivel)); solo si la herramienta
                        // coincide con la categoría del bloque (mismo
                        // criterio que el speed del material).
                        let eff = crate::enchant::get(sel.ench, crate::enchant::EFFICIENCY);
                        let eff_mult = if eff > 0
                            && matches!(&tool, Some(t) if blocks::def(id).tool == t.kind.category())
                        {
                            1.0 + 0.1 * eff as f32
                        } else {
                            1.0
                        };
                        // Fase 22B (wiki Shears_2011 trivia): tijeras
                        // sobre lana = INSTANTÁNEO. Miner::update con
                        // secs<=0 devuelve false (el caso instantáneo
                        // lo gestiona el llamador) — se resuelve aquí.
                        let shears_wool =
                            sel.item == items::SHEARS && blocks::is_wool_any(id);
                        let secs = if shears_wool {
                            0.0
                        } else {
                            tools::break_seconds(id, tool.as_ref()) / eff_mult
                                * boot.player.mining_time_multiplier(&boot.world)
                        };
                        let mined = if shears_wool {
                            boot.miner.reset();
                            true
                        } else {
                            boot.miner.update(
                                dt,
                                true,
                                Some((h.block.x, h.block.y, h.block.z)),
                                secs,
                            )
                        };
                        if mined {
                            break_with_tool(
                                &mut boot.world,
                                h,
                                &mut boot.drops,
                                &mut boot.inventory,
                                boot.slot,
                                creative,
                                frame_roll(boot.frame),
                                &mut boot.furnaces,
                                &mut boot.chests,
                                &mut boot.brewing,
                                &mut boot.jukeboxes,
                                &mut boot.food,
                            );
                            boot.particles.block_break_burst(
                                vec3(
                                    h.block.x as f32 + 0.5,
                                    h.block.y as f32 + 0.5,
                                    h.block.z as f32 + 0.5,
                                ),
                                id,
                            );
                            boot.audio.play_cue(audio::AudioCue::Break);
                        }
                    } else {
                        boot.miner.reset();
                    }
                    // Bug #1: golpeo CONTINUO mientras se mina (MC 1.0
                    // repite la animación del brazo mientras el clic se
                    // mantiene sobre el bloque).
                    if boot.miner.target.is_some() && boot.swing <= 0.0 {
                        boot.swing = SWING_DUR;
                    }
                } else {
                    boot.miner.reset();
                }
                if !boot.chat_open && is_mouse_button_pressed(MouseButton::Right) {
                    // Bug #1 (MC 1.0): el clic derecho también mueve el
                    // brazo (interactuar, colocar, comer, encender...).
                    boot.swing = SWING_DUR;
                    // Fase 16A (wiki Bow 2011): el clic con el arco
                    // seleccionado INICIA la carga y se CONSUME — el
                    // arco no interactúa con vagonetas, mobs ni
                    // bloques en 1.0 ("bows often failed to interact
                    // with objects, but would instead shoot").
                    if try_bow_press(&mut boot) {
                        // Consumido: el clic no llega a nada más.
                    } else if boot.inventory.selected(boot.slot).item
                        == items::FISHING_ROD
                    {
                        // Fase 18C (ROADMAP 18C §3; wiki
                        // Fishing_Rod_2011): con la CAÑA en la mano el
                        // clic derecho LANZA o RECOGE la línea — no
                        // requiere apuntar a nada y tiene prioridad
                        // sobre vagonetas/mobs/bloques (el enganche de
                        // mobs/barcas es desviación documentada —
                        // ROADMAP 18C §6).
                        player_fish_step(&mut boot);
                    } else if try_cart_interact(&mut boot, hit) {
                        // Fase 12B (wiki Minecart): la interacción con
                        // vagonetas tiene PRIORIDAD sobre mobs y bloques:
                        // montar/desmontar, o echar combustible a la
                        // vagoneta con horno con carbón en la mano.
                        // Consumido: el clic no llega a mobs/bloques.
                    } else {
                        // Fase 10 (wiki Breeding/Shears): la interacción con
                        // mobs tiene prioridad sobre bloques: con TRIGO en la
                        // mano el pasivo mira entra en modo amor (se consume 1
                        // de trigo); con TIJERAS se esquila una oveja (2–4 de
                        // lana y 1 de durabilidad; wiki Shears 1.0).
                        let mut used_on_mob = false;
                        if let Some((mid, mdist)) = aimed_mob(&boot) {
                            let bdist = hit.map(|h| {
                                let c = vec3(
                                    h.block.x as f32 + 0.5,
                                    h.block.y as f32 + 0.5,
                                    h.block.z as f32 + 0.5,
                                );
                                (c - boot.player.eye_pos()).length()
                            });
                            if bdist.map_or(true, |bd| mdist < bd) {
                                let sel_item = boot.inventory.selected(boot.slot).item;
                                // Fase 18D (ROADMAP 18D §3.4/§3.6):
                                // ¿montando ESTE cerdo? Cualquier clic
                                // derecho lo desmonta («The player can
                                // climb off and on the pig as they
                                // please») — prioridad sobre el ítem en
                                // la mano. Orden de la rama (diseño
                                // §3.6): desmontar → trigo (feed) →
                                // tijeras (shear) → tinte (paint, Fase
                                // 22B) → SILLA → MONTAR → ordeño (milk).
                                if boot.player.riding_pig == Some(mid) {
                                    let _ = player_ride_step(&mut boot, mid);
                                    used_on_mob = true;
                                } else if sel_item == items::WHEAT && boot.mobs.feed(mid) {
                                    boot.inventory.remove(boot.slot, 1);
                                    if guest_online(&boot) {
                                        send_mob_action(
                                            &boot,
                                            net::NetMobAction::Feed(mid),
                                        );
                                    }
                                    used_on_mob = true;
                                } else if sel_item == items::SHEARS
                                    && shear_mob_step(&mut boot, mid)
                                {
                                    if !creative {
                                        damage_tool(&mut boot.inventory, boot.slot, frame_roll(boot.frame));
                                    }
                                    used_on_mob = true;
                                } else if {
                                    let ok = boot.mobs.paint(mid, sel_item).is_some();
                                    if ok && guest_online(&boot) {
                                        send_mob_action(
                                            &boot,
                                            net::NetMobAction::Paint {
                                                id: mid,
                                                item: sel_item,
                                            },
                                        );
                                    }
                                    ok
                                } {
                                    // Fase 22B (ROADMAP 22B §3.2; wiki
                                    // Sheep_2011/Dye_2011): PINTAR la
                                    // oveja con el tinte en mano — solo
                                    // si NO está esquilada («before
                                    // shearing»); consume 1 tinte (mismo
                                    // patrón que el trigo de feed).
                                    boot.inventory.remove(boot.slot, 1);
                                    used_on_mob = true;
                                } else if player_saddle_step(&mut boot, mid) {
                                    // Fase 18D (ROADMAP 18D §3.1):
                                    // ensillar el cerdo con la silla en
                                    // la mano — cuerpo compartido
                                    // `player_saddle_step`.
                                    used_on_mob = true;
                                } else if player_ride_step(&mut boot, mid)
                                    == RideOutcome::Mounted
                                {
                                    // Fase 18D (ROADMAP 18D §3.2):
                                    // montar el cerdo ENSILLADO.
                                    used_on_mob = true;
                                } else if player_milk_step(&mut boot, mid) {
                                    // Fase 18B (ROADMAP 18B §3):
                                    // ordeño de la vaca con cubo
                                    // vacío — cuerpo compartido
                                    // `player_milk_step` (lo llama
                                    // también el autotest §33, mismo
                                    // patrón que
                                    // `player_trample_step`).
                                    used_on_mob = true;
                                }
                            }
                        }
                        if !used_on_mob {
                            // Fase 15B (wiki Potion): con una BEBIDA con
                            // efecto en la mano el clic derecho BEBE (la
                            // poción se consume y devuelve 1 Glass Bottle —
                            // wiki Glass Bottle); tiene prioridad sobre la
                            // comida (una ranura no puede ser las dos cosas).
                            // Fase 9 (wiki Food): con comida en la mano el
                            // clic derecho come (el uso con comida ES comer;
                            // no se interactúa ni se coloca el bloque).
                            // Fase 18B (ROADMAP 18B §4; wiki
                            // Milk_Bucket_2011): con un cubo de LECHE
                            // lleno se BEBE (cancela todos los efectos
                            // y devuelve el cubo). Ítems distintos de
                            // las pociones — sin conflicto de orden.
                            if try_drink_milk(&mut boot) {
                                // Bebido: el clic se consume.
                            } else if try_drink(&mut boot) {
                                // Bebido: el clic se consume.
                            } else if try_eat(&mut boot) {
                                // Comido: el clic se consume.
                            } else if let Some(h) = hit {
                                // Fase 18B (ROADMAP 18B §5; wiki
                                // Cake_2011): clic derecho sobre un
                                // pastel COLOCADO come una porción
                                // (no se come en la mano — la rama
                                // `try_eat` de arriba no lo cubre
                                // porque el pastel no es comida normal).
                                if try_eat_cake(&mut boot, h) {
                                    // Comido: el clic se consume.
                                } else if try_fill_bottle(
                                    &mut boot.world,
                                    &mut boot.player,
                                    &mut boot.inventory,
                                    boot.slot,
                                    h,
                                    &mut boot.drops,
                                ) {
                                    // Llenada: el clic se consume.
                                } else {
                                // Fase 11 (wiki Bucket): el cubo se usa sobre
                                // las FUENTES de fluido (recoger/vaciar) antes
                                // de interactuar con bloques.
                                if use_bucket(
                                    &mut boot.world,
                                    &mut boot.player,
                                    &mut boot.inventory,
                                    boot.slot,
                                    h,
                                    boot.dim,
                                ) {
                                    // Usado: el clic se consume.
                                } else if use_flint_and_steel(
                                    &mut boot.world,
                                    &mut boot.inventory,
                                    boot.slot,
                                    h,
                                    creative,
                                    boot.dim,
                                ) {
                                    // Fase 13A (wiki Flint and Steel): el clic
                                    // se consume (coloca fuego o no pasa nada).
                                } else if {
                                    if boot.net.is_connected()
                                        && boot.dim == Dim::Overworld
                                        && boot.time.can_sleep()
                                        && boot.world.get(h.block.x, h.block.y, h.block.z)
                                            == blocks::BED
                                    {
                                        boot.net.send_sleep();
                                    }
                                    !try_interact(
                                        &mut boot.world,
                                        h,
                                        &mut boot.screen,
                                        &mut boot.open_furnace,
                                        &mut boot.open_chest,
                                        &mut boot.open_enchant,
                                        &mut boot.open_brewing,
                                        &mut boot.jukeboxes,
                                        &mut boot.time,
                                        &mut boot.spawn,
                                        &mut boot.inventory,
                                        boot.slot,
                                        creative,
                                        &mut boot.mobs,
                                        &mut boot.drops,
                                        &mut boot.player,
                                    )
                                } {
                                    // Fase 14B (wiki Ender Pearl / Eye of
                                    // Ender): los lanzables se LANZAN con el
                                    // clic derecho cuando el bloque no los
                                    // consume (el ojo entra en el marco vía
                                    // try_interact con prioridad).
                                    if !try_throw_splash(&mut boot)
                                        && !try_throw_snowball(&mut boot)
                                        && !try_throw_ender_item(&mut boot)
                                    {
                                        // Wiki Crafting Table / Furnace / Bed: el clic
                                        // derecho sobre la mesa abre su rejilla 3x3,
                                        // sobre el horno su GUI y sobre la cama de
                                        // noche permite dormir (Fase 8), en vez de
                                        // colocar un bloque.
                                        let sel = boot.inventory.selected(boot.slot);
                                        if sel.item == items::MINECART
                                            || sel.item == items::MINECART_FURNACE
                                            || sel.item == items::MINECART_CHEST
                                        {
                                            // Fase 12B/12C (wiki Rail/Minecart/
                                            // Minecart with Chest): la vagoneta
                                            // se coloca SOBRE un raíl.
                                            try_place_cart(&mut boot, h, sel.item);
                                        } else if sel.item == items::BONE_MEAL
                                            || sel.item == items::MELON_SEEDS
                                            || sel.item == items::WHEAT_SEEDS
                                            || items::is_hoe(sel.item)
                                        {
                                            // Fase 16C (wiki Bone_Meal_2011 /
                                            // Melon_Seeds_2011): bone meal
                                            // sobre setas/tallos y semillas
                                            // de melón sobre hierba/tierra
                                            // (ROADMAP 16C §5/§6).
                                            // Fase 18A (ROADMAP 18A §3.1/§3.2):
                                            // azada sobre GRASS/DIRT ara la
                                            // farmland; semillas de trigo
                                            // sobre farmland plantan el
                                            // cultivo (wiki Hoe_2011 /
                                            // Wheat_Seeds_2011).
                                            try_farm_use(&mut boot, h, sel.item);
                                        } else if let Some(bid) = items::to_block(sel.item) {
                                            // Coloca el bloque de la ranura
                                            // seleccionada (si lo hay). El
                                            // cielo interno se calcula
                                            // ANTES (evita el doble
                                            // préstamo de `boot`).
                                            let sky = boot.internal_sky();
                                            if do_place(
                                                &mut boot.world,
                                                h,
                                                bid,
                                                &boot.player,
                                                &mut boot.inventory,
                                                boot.slot,
                                                sky,
                                            ) {
                                                boot.audio.play_cue(audio::AudioCue::Place);
                                                // Fase 19 (ROADMAP 19 §3.2):
                                                // pop-out de flores alrededor
                                                // de la celda colocada (flor
                                                // oscura «se coloca y cae»;
                                                // la flor de debajo queda
                                                // tapada).
                                                flower_popout_around_place(
                                                    &mut boot.world,
                                                    &mut boot.drops,
                                                    h.adjacent.x,
                                                    h.adjacent.y,
                                                    h.adjacent.z,
                                                );
                                            }
                                        }
                                    }
                                }
                                } // cierra el `else` de try_fill_bottle
                            } else if !try_throw_splash(&mut boot)
                                && !try_throw_snowball(&mut boot)
                                && !try_throw_ender_item(&mut boot)
                            {
                                // Sin bloque apuntado y sin lanzable: el clic
                                // no hace nada.
                            }
                        }
                    }
                }
                // Fase 16A (wiki Bow 2011): soltar el clic derecho con
                // el arco cargado DISPARA la flecha ("when released").
                if !boot.chat_open && is_mouse_button_released(MouseButton::Right) {
                    try_bow_release(&mut boot);
                }
            }

            // --- Hotbar: teclas 1-9 y rueda ---
            if !boot.chat_open {
                for (i, key) in NUM_KEYS.iter().enumerate() {
                    if is_key_pressed(*key) {
                        boot.slot = i;
                    }
                }
                let wheel_y = mouse_wheel().1;
                if wheel_y > 0.0 {
                    boot.slot = (boot.slot + inventory::HOTBAR_SLOTS - 1) % inventory::HOTBAR_SLOTS;
                } else if wheel_y < 0.0 {
                    boot.slot = (boot.slot + 1) % inventory::HOTBAR_SLOTS;
                }
            }
        } else if boot.screen == menu::Screen::Inventory {
            // --- Inventario abierto (Fase 4): mundo congelado; clics en
            // ranuras y rejilla 2x2; E o Esc cierra y devuelve la pila del
            // cursor. ---
            if inventory_ui::handle_inventory_input(&mut boot) {
                return_cursor_to_world(&mut boot);
                boot.screen = menu::Screen::Playing;
            }
        } else if boot.screen == menu::Screen::CraftingTable {
            // --- Mesa de trabajo (Fase 5): mundo congelado; rejilla 3x3 +
            // inventario; E o Esc cierra. El contenido de la rejilla se
            // suelta junto al jugador (comportamiento de Java 1.0). ---
            if inventory_ui::handle_crafting_table_input(&mut boot) {
                return_cursor_to_world(&mut boot);
                close_crafting_screen(&mut boot);
                boot.screen = menu::Screen::Playing;
            }
        } else if boot.screen == menu::Screen::Furnace {
            // --- Horno (Fase 7): mundo congelado pero los hornos SIGUEN
            // procesando (wiki Furnace); E o Esc cierra y la pila del
            // cursor vuelve al mundo. El contenido del horno NO se suelta
            // (permanece en sus ranuras). ---
            if inventory_ui::handle_furnace_input(&mut boot) {
                return_cursor_to_world(&mut boot);
                boot.open_furnace = None;
                boot.screen = menu::Screen::Playing;
            }
        } else if boot.screen == menu::Screen::Chest {
            // --- Cofre (Fase 12C; wiki Chest / Minecart with Chest):
            // mundo congelado; rejilla de 27 ranuras + inventario; E o
            // Esc cierra y la pila del cursor vuelve al mundo. El
            // contenido PERMANECE en el contenedor. ---
            if inventory_ui::handle_chest_input(&mut boot) {
                return_cursor_to_world(&mut boot);
                boot.open_chest = None;
                boot.screen = menu::Screen::Playing;
            }
        } else if boot.screen == menu::Screen::EnchantingTable {
            // --- Mesa de encantamiento (Fase 15A; wiki Enchanting):
            // mundo congelado; ranura de ítem + 3 opciones +
            // inventario; E o Esc cierra y la pila del cursor vuelve al
            // mundo. El ítem de la ranura VUELVE AL INVENTARIO (si no
            // cabe, se suelta a los pies del jugador). ---
            if inventory_ui::handle_enchanting_input(&mut boot) {
                return_cursor_to_world(&mut boot);
                if !boot.ench_item.is_empty() {
                    let item = boot.ench_item.item;
                    let left = boot.inventory.add_slot(boot.ench_item);
                    if left > 0 {
                        let p = boot.player.pos;
                        boot.drops.spawn(
                            vec3(p.x, p.y + 1.0, p.z),
                            item,
                            left,
                        );
                    }
                    boot.ench_item = Slot::EMPTY;
                }
                boot.ench_options = [None, None, None];
                boot.ench_gen_item = u16::MAX;
                boot.open_enchant = None;
                boot.screen = menu::Screen::Playing;
            }
        } else if boot.screen == menu::Screen::BrewingStand {
            // --- Mesa de brewing (Fase 15B; wiki Brewing Stand): el
            // mundo se congela pero la mesa SIGUE destilando (vanilla:
            // las burbujas y la flecha se ven animados mientras se
            // espera); E o Esc cierra y la pila del cursor vuelve al
            // mundo. El contenido de la mesa NO se suelta: PERMANECE en
            // el registro (persistente por posición, patrón horno). ---
            if inventory_ui::handle_brewing_input(&mut boot) {
                return_cursor_to_world(&mut boot);
                boot.open_brewing = None;
                boot.screen = menu::Screen::Playing;
            }
        } else if boot.screen == menu::Screen::Achievements {
            // --- Árbol de logros (Fase 17D; wiki Achievement): overlay
            // propio (achievements::draw_tree dibuja el fondo + la
            // rejilla); mundo congelado. Esc vuelve a la PAUSA (la
            // pantalla solo se abre desde el botón «Logros» de la
            // pausa — ROADMAP 17D §5). ---
            if achievements::handle_tree_input() {
                menu::apply_action(
                    &mut boot,
                    menu::MenuAction::BackFromAchievements,
                    &mut quit,
                );
            }
        } else {
            // --- Menús (principal / pausa / opciones / confirmación):
            // mundo congelado. Corrección A1: `interactive_menu_step`
            // intercepta «Jugar» con guardado existente y abre la
            // confirmación (el comando IA `menu play` no pasa por aquí) ---
            let action = menu::interactive_menu_step(&mut boot);
            menu::apply_action(&mut boot, action, &mut quit);
        }

        // Cola de caracteres de macroquad: si la pantalla actual no edita
        // texto, se descarta lo tecleado en este frame (movimiento WASD,
        // atajos, etc.). Sin esto se acumulaba durante la partida y al
        // volver a Multijugador se volcaba entera en el campo de IP.
        if !text_input_active(&boot) {
            while get_char_pressed().is_some() {}
        }

        // --- Hornos (Fase 7): 20 ticks de juego por segundo; solo con el
        // mundo activo (Playing o la GUI del horno abierta). ---
        tick_furnaces(&mut boot, dt);

        // --- Fluidos (Fase 11; wiki Fluid): 20 ticks de juego por
        // segundo, solo con el mundo activo (mismo criterio que los
        // hornos). El agua se recalcula rápido (retardo 0) y la lava lento
        // (1 s por paso). ---
        tick_fluids(&mut boot, dt);

        // --- Bobber de pesca (Fase 18C; wiki Fishing_Rod_2011): 20
        // ticks de juego por segundo, solo con el mundo activo
        // (mismo criterio que los fluidos). ---
        tick_fishing(&mut boot, dt);

        // --- Vagonetas (Fase 12B; wiki Minecart): 20 ticks de juego por
        // segundo, solo con el mundo activo. CORREN ANTES de la
        // redstone para que los raíles de detector vean las posiciones
        // actualizadas de las vagonetas. ---
        tick_carts(&mut boot, dt);

        // --- Redstone (Fase 12): 20 ticks de juego por segundo, solo con
        // el mundo activo (mismo criterio que los fluidos). Procesa
        // botones/minerales/cuentas de repetidores, recomputa las placas
        // pisadas y recalcula la red conectada. ---
        tick_redstone(&mut boot, dt);

        // --- Fuego (Fase 13A; wiki Fire): 4 ticks por segundo, solo con
        // el mundo activo. Vida, propagación, extinción y llama de
        // jugador/mobs. ---
        tick_fire(&mut boot, dt);

        // --- Fase 23: TNT encendida y caída de arena/grava (20 Hz) ---
        tick_dynamic_blocks(&mut boot, dt);

        // --- Clima (Fase 16F; wiki Weather): 20 ticks por segundo, solo
        // con el mundo activo. Lluvia/nieve/tormenta, rayos y nieve de
        // la franja fría. ---
        tick_weather(&mut boot, dt);

        // --- Reloj del mundo (Fase 8; wiki Daytime): mismo criterio de
        // "mundo activo" y relight progresivo al cambiar la luz interna. ---
        tick_time(&mut boot, dt);

        // --- Hambre (Fase 9; wiki Food/Hunger): regeneración con hambre
        // ≥ 18 y hambruna a 0 (Normal: se detiene a 1 HP). ---
        tick_food(&mut boot, dt);

        // --- Fase 17D (wiki Achievement): temporizador del popup
        // «¡Logro conseguido!». Corrección B5: avanza SIEMPRE con tiempo
        // real (antes se congelaba en pausa/opciones/logros/cofre/
        // encantamiento, dejando el toast pegado indefinidamente). El
        // dibujo del popup está limitado a Screen::Playing (capa HUD),
        // así que nunca tapa contadores ni botones de otras pantallas.
        // El FIFO avanza solo: al expirar el actual se saca el siguiente
        // de la cola (POPUP_SECS cada uno). ---
        boot.achv.tick(dt);

        // --- Fase 15A (wiki Experience): al MORIR el jugador suelta la
        // MITAD de sus puntos de experiencia como orbes en el lugar de
        // la muerte (regla clásica de la época: se pierden ~la mitad).
        // Se sueltan floor(xp/2) puntos y el XP del jugador queda a 0.
        // One-shot por muerte (`xp_death_handled` se rearma en
        // `respawn_from_death`). ---
        if boot.player.dead && !boot.xp_death_handled {
            boot.xp_death_handled = true;
            let half = crate::xp::death_drop(boot.player.xp);
            boot.player.xp = 0;
            if half > 0 {
                if guest_online(&boot) {
                    let p = boot.player.pos;
                    send_mob_action(
                        &boot,
                        net::NetMobAction::XpSpawn {
                            x: p.x,
                            y: p.y,
                            z: p.z,
                            total: half,
                            dim: boot.dim.as_u8(),
                        },
                    );
                } else {
                    boot.mobs.xp.spawn_value(boot.player.pos, half);
                }
            }
        }
        if boot.player.dead && !boot.inventory_death_handled {
            drop_inventory_on_death(&mut boot);
        }

        // --- Mobs (Fase 10; wiki Mob): 20 ticks de juego por segundo, con
        // el mismo criterio de "mundo activo" que el reloj. Los mobs siguen
        // vivos con el jugador muerto (no dañan a un cadáver: player.damage
        // lo ignora). NO se persisten en la partida (ver ROADMAP).
        // Fase 13D: los mobs se tickean EN AMBAS dimensiones — el Nether
        // tiene los suyos propios (ghast, blaze, pigman, magma cube; wiki
        // The Nether: "The Nether is home to four Mobs"). Los mobs NO
        // cruzan dimensiones: swap_dimensions retira los ajenos.
        if matches!(
            boot.screen,
            menu::Screen::Playing
                | menu::Screen::Inventory
                | menu::Screen::CraftingTable
                | menu::Screen::Furnace
                // Fase 15B: la GUI de la mesa de brewing se comporta
                // como la del horno (el mundo sigue corriendo).
                | menu::Screen::BrewingStand
        ) {
            if guest_online(&boot) {
                // Invitado: los mobs/proyectiles/XP llegan en instantáneas
                // del anfitrión; solo se avanza la interpolación visual.
                boot.mobs.advance_net_interp(dt);
            } else {
                boot.mobs.update(
                    dt,
                    &mut boot.world,
                    &mut boot.player,
                    &boot.time,
                    &mut boot.drops,
                    &boot.weather.fx(boot.dim),
                );
                // Fase 16A (wiki Arrow): el jugador recoge al acercarse las
                // flechas PROPIAS clavadas en bloques (+1 Arrow al
                // inventario). Va por frame (no por tick) para que la
                // recogida se sienta fluida; el autotest la llama
                // explícitamente tras cada tick.
                boot.mobs.collect_stuck_arrows(&boot.player, &mut boot.inventory);
            }
        }
        // Fase 17D (wiki Achievement): las rutas de muerte de mobs.rs
        // ENCOLAN eventos (Monster Hunter, Sniper Duel, Return to
        // Sender) porque MobManager no conoce al Boot. Se vacían la
        // cola AQUÍ (fuera del `matches!`: un evento encolado en el
        // último tick antes de un cambio de pantalla no se pierde) y
        // se aplican al sistema de logros.
        if !boot.mobs.achv_events.is_empty() {
            for ev in boot.mobs.achv_events.drain(..) {
                boot.achv.apply_event(ev);
            }
        }

        // Fase 14C: el dragón murió en algún tick (la explosión de
        // bloques + el santuario con el Dragon Egg ya se construyeron
        // en `tick_end_bosses`): se fija el flag PERSISTIDO
        // `dragon_dead` (guardado v14). Se comprueba en CUALQUIER
        // pantalla (el comando IA `mob ticks` también tickea mobs).
        // La explosión de muerte NO daña al jugador (desviación
        // documentada: se extrae la parte "solo bloques" de
        // `explode_with_power`).
        if boot.mobs.dragon_just_died {
            boot.mobs.dragon_just_died = false;
            boot.dragon_dead = true;
            // Fase 17D (wiki Achievement): derrotar al dragón dispara
            // The End. (prereq The End? — sin él, el evento se descarta
            // y NO hay disparo retroactivo).
            boot.achv.on_dragon_killed();
            println!("[end] ¡EL ENDER DRAGON HA CAÍDO! santuario + Dragon Egg generados");
        }

        // --- Nether (Fase 13D): warts + generadores de mobs, 20 ticks
        // de juego por segundo con el mismo criterio de "mundo activo".
        // El crecimiento de warts solo corre en el Nether (guard interno
        // de `tick_warts`); los generadores solo existen en fortalezas.
        tick_nether(&mut boot, dt);

        // --- Caña de azúcar (Fase 15A; wiki Sugar Cane): crecimiento,
        // 20 ticks de juego por segundo con el mismo criterio de
        // "mundo activo". ---
        tick_cane(&mut boot, dt);

        // --- Tallos de melón (Fase 16C; wiki Melon_Seeds_2011):
        // crecimiento, 20 ticks de juego por segundo con el mismo
        // criterio de "mundo activo" que la caña. ---
        tick_stem(&mut boot, dt);

        // --- Cultivo de trigo y farmland (Fase 18A; wiki Wheat_2011 /
        // Farmland_2011): crecimiento + hidratación/decaimiento, 20
        // ticks de juego por segundo con el mismo criterio de "mundo
        // activo" que la caña. ---
        tick_crop(&mut boot, dt);

        // --- "Pop" de setas por luz (Fase 16C; wiki Mushroom_2011):
        // escaneo a 20 ticks de juego por segundo; las setas con luz
        // > 12 se rompen y sueltan su ítem. ---
        tick_mushrooms(&mut boot, dt);

        // --- Mesas de brewing (Fase 15B; wiki Brewing Stand):
        // destilación a 20 ticks de juego por segundo, solo con el
        // mundo activo (Playing o la GUI de la mesa abierta — mismo
        // criterio que el horno: la mesa sigue destilando mientras se
        // mira). ---
        tick_brewing(&mut boot, dt);

        // --- Jukeboxes (Fase 17B; wiki Jukebox): estado a 20 ticks de
        // juego por segundo, solo con el mundo activo. Al terminar la
        // duración del disco la pista PARA (one-shot); el audio original
        // lo sincroniza `audio.tick` en cada frame. ---
        tick_jukeboxes(&mut boot, dt);

        // --- Efectos de poción (Fase 15B; wiki Potion): veneno y
        // regeneración a 20 ticks de juego por segundo, con el mismo
        // criterio de "mundo activo" que los mobs (incluida la GUI de
        // la mesa de brewing). ---
        tick_effects(&mut boot, dt);

        // --- Carga del arco (Fase 16A; wiki Bow): ticks de juego por
        // segundo mientras el clic derecho se mantiene con el arco
        // seleccionado. Se cancela solo (muerte / cambio de ranura /
        // otro menú). ---
        tick_bow_charge(&mut boot, dt);

        // --- Mejora 5: audio original (ambiental, jukebox, daño) ---
        boot.audio.tick(dt, &boot.player, &boot.jukeboxes, boot.screen);

        // --- Espera de frames pendiente (IA) ---
        if let Some((n, resp)) = pending_frames.as_mut() {
            *n = n.saturating_sub(1);
            if *n == 0 {
                println!("AI> {}", resp);
                let _ = std::io::stdout().flush();
                pending_frames = None;
            }
        }

        // --- Render + captura pendiente (antes del swap de buffers) ---
        // Optimización: con la ventana minimizada algunos backends dan un
        // framebuffer de tamaño 0 (Windows); no se dibuja para evitar
        // errores/desperdicio de GPU (la simulación sigue viva).
        if screen_width() > 0.0 && screen_height() > 0.0 {
            boot.render();
            if let Some(path) = pending_shot.take() {
                get_screen_data().export_png(&path);
                println!("AI> SHOT {} guardada", path);
                let _ = std::io::stdout().flush();
            }
        }

        // --- Modo smoke: capturar y salir ---
        if smoke && boot.frame >= smoke_frames {
            get_screen_data().export_png("smoke.png");
            println!(
                "[smoke] OK: {} frames renderizados, captura guardada en smoke.png",
                boot.frame
            );
            println!(
                "[smoke] jugador en ({:.1}, {:.1}, {:.1})",
                boot.player.pos.x, boot.player.pos.y, boot.player.pos.z
            );
            quit = true;
        }

        // --- Modo bench 17E: medir y salir (ROADMAP 17E §4) ---
        if let Some(n) = bench_frames {
            if boot.frame >= n {
                let frames = boot.frame.max(1) as f64;
                let world_ms = boot.bench_world_ns as f64 / 1e6 / frames;
                let frame_ms = boot.bench_total_ns as f64 / 1e6 / frames;
                println!(
                    "[bench] culling={} frames={} world_ms={:.3} frame_ms={:.3} fps={:.1}",
                    if boot.cull { "ON" } else { "OFF" },
                    boot.frame,
                    world_ms,
                    frame_ms,
                    frames / (boot.bench_total_ns.max(1) as f64 / 1e9),
                );
                let _ = std::io::stdout().flush();
                quit = true;
            }
        }

        boot.bench_total_ns += t_frame.elapsed().as_nanos();
        // Corrección B7 (límite de fotogramas, como el ajuste de
        // rendimiento de Java): XWayland no aplica el vsync solicitado y
        // el bucle llegaba a ~205 FPS también con el mundo congelado
        // (~63 % de un núcleo en reposo). Se limita el ritmo a 60 FPS
        // durmiendo el tiempo restante del fotograma (si el frame ya
        // tardó más — p. ej. render por software — no se duerme nada).
        let sleep_s = frame_sleep_secs_for(t_frame.elapsed().as_secs_f64(), boot.fps_limit);
        if sleep_s > 0.0 {
            std::thread::sleep(std::time::Duration::from_secs_f64(sleep_s));
        }
        next_frame().await;
    }
}

impl Boot {
    /// Mejora 5: actualiza la ventana de chunks activa alrededor del
    /// jugador; al entrar un chunk reconstruye sus mallas CPU y marca su
    /// VBO sucio; al salir libera las mallas CPU (el renderizador GPU
    /// libera sus buffers al ver la máscara inactiva).
    fn sync_chunk_stream(&mut self) {
        // Generación automática de chunks del Overworld al acercarse al
        // borde de la región inicial (o al estar ya fuera): anillo
        // inmediato obligatorio + 1 chunk más por frame en orden de
        // cercanía. En el centro de la región inicial no hace nada.
        let generated = self.world.ensure_chunks_near(
            self.player.pos.x,
            self.player.pos.z,
            self.chunk_stream.radius,
            2,
            1,
        );
        let total = self.world.chunk_count();
        while self.meshes.len() < total {
            self.meshes.push(Vec::new());
            self.fluid_meshes.push(Vec::new());
        }
        if self.meshes.len() > total {
            self.meshes.truncate(total);
            self.fluid_meshes.truncate(total);
        }
        self.world_gpu.ensure_chunks(total);
        let cx = (self.player.pos.x.floor() as i32).div_euclid(16);
        let cz = (self.player.pos.z.floor() as i32).div_euclid(16);
        if !self.chunk_stream.needs_update_world(&self.world, cx, cz) {
            self.active_chunks = self.chunk_stream.loaded_count;
            return;
        }
        let (load, unload) = self.chunk_stream.update_world(&self.world, cx, cz);
        for ci in unload {
            if ci < self.meshes.len() {
                self.meshes[ci].clear();
                self.fluid_meshes[ci].clear();
            }
        }
        let sky = self.internal_sky();
        for ci in load {
            if ci < self.meshes.len() {
                self.meshes[ci] = mesh_chunk(&self.world, ci, &self.atlas, sky);
                self.fluid_meshes[ci] = mesh_fluids(&self.world, ci, &self.atlas, sky);
                self.world_gpu.mark_dirty(ci);
                self.world.clear_dirty(ci);
            }
        }
        let _ = generated;
        self.active_chunks = self.chunk_stream.loaded_count;
    }
}

/// Reconstruye las mallas de los chunks marcados como sucios. `internal_sky`
/// es la luz de cielo interna actual (Fase 8): se hornea en el brillo de
/// los vértices. Fase 11: reconstruye también las mallas de fluidos.
fn remesh_dirty(
    world: &mut World,
    meshes: &mut Vec<Vec<Mesh>>,
    fluid_meshes: &mut Vec<Vec<Mesh>>,
    atlas: &Texture2D,
    internal_sky: u8,
    world_gpu: &mut world_gpu::WorldGpu,
) {
    for i in 0..world.chunk_count() {
        if world.is_dirty(i) {
            meshes[i] = mesh_chunk(world, i, atlas, internal_sky);
            fluid_meshes[i] = mesh_fluids(world, i, atlas, internal_sky);
            world_gpu.mark_dirty(i);
            world.clear_dirty(i);
        }
    }
}

/// Variante con streaming: solo reconstruye chunks activos (los inactivos
/// conservan su flag `dirty` hasta que vuelvan a entrar en la ventana).
fn remesh_dirty_streamed(
    world: &mut World,
    meshes: &mut Vec<Vec<Mesh>>,
    fluid_meshes: &mut Vec<Vec<Mesh>>,
    atlas: &Texture2D,
    internal_sky: u8,
    world_gpu: &mut world_gpu::WorldGpu,
    active: &[bool],
) {
    for i in 0..world.chunk_count() {
        if active.get(i).copied().unwrap_or(false) && world.is_dirty(i) {
            meshes[i] = mesh_chunk(world, i, atlas, internal_sky);
            fluid_meshes[i] = mesh_fluids(world, i, atlas, internal_sky);
            world_gpu.mark_dirty(i);
            world.clear_dirty(i);
        }
    }
}

/// Fase 24: celdas vecinas que perderán el soporte cuando `hit` deje de
/// ser sólido/soporte (para soltar sus drops antes de escribir AIR).
fn support_dependents_lost_by_break(
    world: &World,
    hit: (i32, i32, i32),
) -> Vec<((i32, i32, i32), u8)> {
    let mut out = Vec::new();
    for &(dx, dy, dz) in &[
        (1i32, 0i32, 0i32),
        (-1, 0, 0),
        (0, 1, 0),
        (0, -1, 0),
        (0, 0, 1),
        (0, 0, -1),
    ] {
        let c = (hit.0 + dx, hit.1 + dy, hit.2 + dz);
        let id = world.get(c.0, c.1, c.2);
        if !blocks::support_dependent(id) {
            continue;
        }
        // Caña, cactus, trampillas y pastel tienen su propio tratamiento
        // explícito más abajo (columnas / variante / sin drop).
        if id == blocks::SUGAR_CANE
            || id == blocks::TRAPDOOR
            || id == blocks::CAKE
        {
            continue;
        }
        if !world.support_valid_if_removed(c.0, c.1, c.2, id, hit) {
            out.push((c, id));
        }
    }
    out
}

/// Rompe el bloque apuntado si es rompible. Devuelve true si mutó el mundo.
/// Compartido por el ratón físico, el modo IA y el autotest.
///
/// Drops (wiki Drops / Game mode): en supervivencia el bloque suelta sus
/// ítems como entidades-objeto (`drops`) según las reglas de `items` con
/// la herramienta usada (Fase 6: la piedra y los minerales requieren
/// pico para cosechar); en creativo no suelta nada.
/// `rng_roll` es un float [0,1) para las probabilidades (manzana de las
/// hojas); el llamador lo genera con su PRNG. `tool` es la herramienta de
/// la ranura seleccionada (None = a mano).
fn do_break(
    world: &mut World,
    hit: RayHit,
    drops: &mut DropManager,
    creative: bool,
    rng_roll: f32,
    tool: Option<crate::items::ToolInfo>,
    ench: u64,
    furnaces: &mut crate::furnace::FurnaceRegistry,
    chests: &mut crate::chest::ChestRegistry,
    // Fase 15B (wiki Brewing Stand): al romper la mesa se sueltan sus
    // contenidos (reactivo + botellas) y la entrada del registro se
    // elimina (mismo patrón que horno/cofre).
    brewing: &mut std::collections::BTreeMap<(i32, i32, i32), crate::potions::BrewState>,
    // Fase 17B (wiki Jukebox): al romper el jukebox se suelta el disco
    // que hubiera dentro y la entrada del registro se elimina (mismo
    // patrón que brewing).
    jukeboxes: &mut crate::jukebox::JukeboxRegistry,
) -> bool {
    let b = world.get(hit.block.x, hit.block.y, hit.block.z);
    // Fase 13D (wiki Nether Wart): la etapa de crecimiento del Moco
    // se LEE ANTES de romperlo — `world.set(AIR)` borra la entrada
    // del registro `warts` (sincronización de voxel/registro).
    let wart_stage = if b == blocks::NETHER_WART {
        world
            .warts
            .get(&(hit.block.x, hit.block.y, hit.block.z))
            .copied()
            .unwrap_or(0)
    } else {
        0
    };
    // Fase 13B (wiki Obsidian/Nether Portal): romper una obsidiana del
    // marco DESTRUYE la puerta entera ("break one of the blocks in the
    // gate ... This destroys the gate", wiki Obsidian). Debe ejecutarse
    // ANTES de poner AIR la obsidiana: el anillo sigue completo en ese
    // momento y así se identifica el marco asociado.
    if b == blocks::OBSIDIAN {
        crate::portal::deactivate_frames_around(
            world,
            hit.block.x,
            hit.block.y,
            hit.block.z,
        );
    }
    if blocks::breakable(b) {
        // Fase 12 (wiki Wooden Door): la puerta ocupa DOS celdas; romper
        // cualquiera de las dos elimina AMBAS y suelta una Wooden Door.
        if blocks::is_door(b) {
            let bottom = if blocks::is_door_top(b) {
                (hit.block.x, hit.block.y - 1, hit.block.z)
            } else {
                (hit.block.x, hit.block.y, hit.block.z)
            };
            world.set(bottom.0, bottom.1, bottom.2, blocks::AIR);
            world.set(bottom.0, bottom.1 + 1, bottom.2, blocks::AIR);
            if !creative {
                for (item, count) in items::drops_for(b, rng_roll, tool) {
                    drops.spawn(drops::spawn_pos(hit.block.x, hit.block.y, hit.block.z), item, count);
                }
            }
            return true;
        }
        // Fase 15A (wiki Sugar Cane): "removing a lower portion of the
        // plant causes all the sections above it to drop" — se
        // RECogen los segmentos superiores antes de poner AIR la celda
        // rota (se sueltan como ítems y se borran; en creativo solo se
        // borran).
        let cane_above: Vec<(i32, i32, i32)> =
            if world.get(hit.block.x, hit.block.y + 1, hit.block.z) == blocks::SUGAR_CANE {
                let mut v = Vec::new();
                let mut y = hit.block.y + 1;
                while world.get(hit.block.x, y, hit.block.z) == blocks::SUGAR_CANE {
                    v.push((hit.block.x, y, hit.block.z));
                    y += 1;
                }
                v
            } else {
                Vec::new()
            };
        // Fase 21B (wiki Trapdoor_2011: «If that block is destroyed, the
        // trapdoor will break off into a resource»): al romper el
        // bloque B, las TRAMPILLAS vecinas que usaban B como soporte se
        // ROMPEN TAMBIÉN y sueltan su drop ×1 (con el gate de pico —
        // `drops_for` con la herramienta actual). Debe ejecutarse ANTES
        // de poner AIR el soporte: el hook `on_block_changed` las
        // rompería en silencio (sin drops) — patrón obsidiana/puerta
        // (lectura ANTES de la escritura).
        let trapped: Vec<(i32, i32, i32)> = {
            let mut v = Vec::new();
            for &(dx, dy, dz) in &[
                (1i32, 0i32, 0i32),
                (-1, 0, 0),
                (0, 1, 0),
                (0, -1, 0),
                (0, 0, 1),
                (0, 0, -1),
            ] {
                let n = (hit.block.x + dx, hit.block.y + dy, hit.block.z + dz);
                if world.get(n.0, n.1, n.2) != blocks::TRAPDOOR {
                    continue;
                }
                let variant = world.variant_at(n.0, n.1, n.2);
                if blocks::trapdoor_support_cell(n.0, n.1, n.2, variant)
                    == (hit.block.x, hit.block.y, hit.block.z)
                {
                    v.push(n);
                }
            }
            v
        };
        for n in trapped {
            world.set(n.0, n.1, n.2, blocks::AIR);
            if !creative {
                for (item, count) in items::drops_for(blocks::TRAPDOOR, rng_roll, tool) {
                    drops.spawn(drops::spawn_pos(n.0, n.1, n.2), item, count);
                }
            }
        }
        // Fase 22A (wiki Cactus_2011: «harvested easily by mining the
        // block underneath ... or directly by hand safely»): la
        // COLUMNA de CACTUS sobre la celda rota (el propio cactus o su
        // soporte SAND/CACTUS) pierde el soporte → colapsa CON drops.
        // Se LEE ANTES de poner AIR (patrón trapped/cane_above: el
        // hook silencioso de `world.set` los quitaría sin drops).
        let cactus_doomed: Vec<(i32, i32, i32)> = {
            let mut v = Vec::new();
            let mut y = hit.block.y + 1;
            while world.get(hit.block.x, y, hit.block.z) == blocks::CACTUS {
                v.push((hit.block.x, y, hit.block.z));
                y += 1;
            }
            v
        };
        // Fase 24: dependientes por soporte (nieve, hiervas, flores, setas,
        // cultivos, antorchas, escaleras, raíles, cables, puertas, placas…)
        // se capturan ANTES de escribir AIR; `World::set` los retirará y
        // aquí se sueltan sus drops con la herramienta actual.
        let support_lost = support_dependents_lost_by_break(
            world,
            (hit.block.x, hit.block.y, hit.block.z),
        );
        world.set(hit.block.x, hit.block.y, hit.block.z, blocks::AIR);
        // Fase 23 (wiki Ice_2011): el hielo roto con un bloque sólido
        // debajo se convierte en agua (si no, se deshace sin soltar
        // nada — drops_for(ICE) ya es vacío).
        if blocks::is_ice(b)
            && blocks::is_solid(world.get(
                hit.block.x,
                hit.block.y - 1,
                hit.block.z,
            ))
        {
            world.set(hit.block.x, hit.block.y, hit.block.z, blocks::water_id(0));
        }
        // Fase 18B (ROADMAP 18B §5; wiki Cake_2011: «Breaking the cake
        // block or the block underneath it will destroy the cake and
        // not return anything»): si la celda DE ENCIMA de la rota
        // (el pastel que el bloque roto SOPORTABA) contiene un
        // pastel, se DESTRUYE sin drop (sin variant —
        // `world.set(AIR)` la borra sola). Romper el propio pastel
        // cubre la otra mitad de la frase (`drops_for(CAKE)` = vacío
        // en cualquier estado de porciones). Solo soporte directo:
        // los pasteles flotantes en cara lateral se toleran —
        // documentado.
        if world.get(hit.block.x, hit.block.y + 1, hit.block.z) == blocks::CAKE {
            world.set(hit.block.x, hit.block.y + 1, hit.block.z, blocks::AIR);
        }
        for &((cx, cy, cz), id) in &support_lost {
            if world.get(cx, cy, cz) == id {
                if blocks::is_door_bottom(id) {
                    world.set(cx, cy, cz, blocks::AIR);
                    world.set(cx, cy + 1, cz, blocks::AIR);
                } else {
                    world.set(cx, cy, cz, blocks::AIR);
                }
            }
            // Las flores conservan su drop en creativo (mismo trato que
            // `flower_popout_step`, wiki Flower_2011).
            if !creative || blocks::is_flower(id) {
                let pos = drops::spawn_pos(cx, cy, cz);
                if id == blocks::NETHER_WART {
                    drops.spawn(pos, blocks::NETHER_WART as u16, 1);
                } else {
                    for (item, count) in items::drops_for(id, rng_roll, tool) {
                        drops.spawn(pos, item, count);
                    }
                }
            }
        }
        for &(cx, cy, cz) in &cane_above {
            world.set(cx, cy, cz, blocks::AIR);
            if !creative {
                drops.spawn(
                    drops::spawn_pos(cx, cy, cz),
                    blocks::SUGAR_CANE as u16,
                    1,
                );
            }
        }
        // Fase 22A: la columna de cactus colapsada suelta sus drops
        // (×1 cada uno — `drops_for(CACTUS)` no tiene gate de
        // herramienta). Las celdas ya están AIR (el hook silencioso
        // las quitó durante el `set` del soporte o las quita este
        // bucle): el spawn es idéntico al patrón cane_above.
        for &(cx, cy, cz) in &cactus_doomed {
            world.set(cx, cy, cz, blocks::AIR);
            if !creative {
                for (item, count) in items::drops_for(blocks::CACTUS, rng_roll, tool) {
                    drops.spawn(drops::spawn_pos(cx, cy, cz), item, count);
                }
            }
        }
        if !creative {
            // Fase 13D (wiki Nether Wart): la cosecha depende de la
            // etapa — "During the first two stages, it will yield one
            // Nether Wart. On the final, largest stage, breaking
            // Nether Wart will produce 2-4". El drop es el bloque Moco
            // (107) como ítem colocable. El generador de mobs NO suelta
            // nada (wiki Monster Spawner: "Spawners do not drop
            // resources when destroyed"; lo resuelve drops_for).
            if b == blocks::NETHER_WART {
                let count = if wart_stage >= 2 {
                    2 + (rng_roll * 3.0) as u8 // 2..=4.
                } else {
                    1
                };
                drops.spawn(
                    drops::spawn_pos(hit.block.x, hit.block.y, hit.block.z),
                    blocks::NETHER_WART as u16,
                    count,
                );
            } else {
                // Fase 15A (wiki Enchanting, Silk Touch): el bloque
                // suelta A SÍ MISMO en vez del drop transformado
                // (stone→stone, minerales→bloque de mineral,
                // grass→grass block, glowstone→bloque, gravel→grava).
                // El requisito de herramienta SIGUE aplicándose: si
                // drops_for viene vacío por la herramienta, NO se
                // suelta nada (decisión ROADMAP 15A).
                let silk = crate::enchant::has(ench, crate::enchant::SILK_TOUCH);
                let fortune = crate::enchant::get(ench, crate::enchant::FORTUNE);
                // Grava + Fortune (wiki: "Increases the chance for
                // Gravel to drop Flint instead of itself, up to 100%
                // at III"): la prob sube 10% -> 40/70/100%.
                let list = if silk {
                    // Fase 16C (ROADMAP 16C §6): la COPA de hongo
                    // grande con Silk Touch suelta el BLOQUE aunque
                    // la tirada normal diera 0 champiñones (la rama
                    // genérica se quedaría vacía con base vacía). El
                    // stalk NO suelta nada ni con Silk (ID compartido
                    // por color — desviación documentada).
                    if b == blocks::MUSHROOM_BROWN_CAP || b == blocks::MUSHROOM_RED_CAP {
                        vec![(b as u16, 1)]
                    } else {
                        let base = items::drops_for(b, rng_roll, tool);
                        if base.is_empty() {
                            Vec::new()
                        } else {
                            vec![(b as u16, 1)]
                        }
                    }
                } else if b == blocks::GRAVEL && fortune > 0 {
                    let p = match fortune {
                        1 => 0.40,
                        2 => 0.70,
                        _ => 1.00,
                    };
                    if rng_roll < p {
                        vec![(items::FLINT, 1)]
                    } else {
                        vec![(blocks::GRAVEL as u16, 1)]
                    }
                } else {
                    items::drops_for(b, rng_roll, tool)
                };
                for (k, (item, count)) in list.iter().enumerate() {
                    // Fase 15A (wiki Enchanting, Fortune): "Only
                    // applies to item drops" (id >= 128). Las
                    // manzanas de hojas QUEDAN EXCLUIDAS (wiki: no
                    // multiplica "things that can be user recreated
                    // such as trees, and wood products" — decisión
                    // ROADMAP 15A: solo la manzana).
                    let mult = if fortune > 0
                        && *item >= items::FIRST_NON_BLOCK
                        && !(b == blocks::OAK_LEAVES && *item == items::APPLE)
                    {
                        fortune_mult(fortune, derived_roll(rng_roll, k as u32))
                    } else {
                        1
                    };
                    drops.spawn(
                        drops::spawn_pos(hit.block.x, hit.block.y, hit.block.z),
                        *item,
                        ((*count as u32) * (mult as u32)).min(u8::MAX as u32) as u8,
                    );
                }
            }
            // Horno (Fase 7; wiki Furnace): al romperlo se sueltan TODOS
            // sus contenidos (entrada, combustible y resultado); la llama
            // en curso se pierde. En creativo no se suelta nada.
            if b == blocks::FURNACE {
                if let Some(f) = furnaces.remove(&(hit.block.x, hit.block.y, hit.block.z)) {
                    for s in f.slots {
                        if !s.is_empty() {
                            drops.spawn_with_dur(
                                drops::spawn_pos(hit.block.x, hit.block.y, hit.block.z),
                                s.item,
                                s.count,
                                s.dur,
                            );
                        }
                    }
                }
            }
            // Cofre (Fase 12C; wiki Chest): al romperlo se suelta TODO
            // su contenido (wiki: "Destruction of a chest containing
            // items will drop all of its contents in the surrounding
            // area"). En creativo no se suelta nada.
            if b == blocks::CHEST {
                if let Some(slots) = chests.remove(&(hit.block.x, hit.block.y, hit.block.z)) {
                    crate::chest::drop_contents(
                        drops,
                        drops::spawn_pos(hit.block.x, hit.block.y, hit.block.z),
                        &slots,
                    );
                }
            }
            // Mesa de brewing (Fase 15B; wiki Brewing Stand): al
            // romperla se sueltan TODOS sus contenidos (reactivo + las
            // 3 botellas); el progreso de destilación en curso se
            // pierde. En creativo no se suelta nada (patrón horno).
            if b == blocks::BREWING_STAND {
                if let Some(st) = brewing.remove(&(hit.block.x, hit.block.y, hit.block.z)) {
                    let sp = drops::spawn_pos(hit.block.x, hit.block.y, hit.block.z);
                    if !st.ingredient.is_empty() {
                        drops.spawn(sp, st.ingredient.item, st.ingredient.count);
                    }
                    for s in st.bottles {
                        if !s.is_empty() {
                            drops.spawn(sp, s.item, s.count);
                        }
                    }
                }
            }
            // Jukebox (Fase 17B; wiki Jukebox): «When a jukebox with a
            // Music Disc is destroyed, both the jukebox and Music Disc
            // are dropped» — se suelta el disco que hubiera dentro; el
            // bloque suelta A SÍ MISMO vía drops_for (rama genérica —
            // es madera, NO exige pico). En creativo no se suelta nada
            // (patrón horno/cofre/brewing).
            if b == blocks::JUKEBOX {
                if let Some(st) = jukeboxes.remove(&(hit.block.x, hit.block.y, hit.block.z)) {
                    drops.spawn(
                        drops::spawn_pos(hit.block.x, hit.block.y, hit.block.z),
                        st.disc,
                        1,
                    );
                }
            }
        }
        true
    } else {
        false
    }
}

/// Desgasta la herramienta de la ranura `slot` en 1 uso (wiki Durability:
/// romper un bloque consume 1 de durabilidad; en Java 1.0 también con
/// bloques instantáneos — el beneficio llegó en 1.4.2). Fase 10: golpear
/// un mob con espada y esquilar con tijeras también gastan 1 (wiki
/// Durability/Shears). Si llega a 0 la herramienta SE ROMPE (la ranura
/// queda vacía; en el juego real suena "item break"). `roll` ∈ [0,1):
/// dado determinista del Unbreaking (Fase 15A). Devuelve true si la
/// herramienta se rompió este uso.
pub fn damage_tool(inv: &mut Inventory, slot: usize, roll: f32) -> bool {
    if let Some(s) = inv.slots.get_mut(slot) {
        // Fase 13A: el Flint and Steel también pierde usos al encender
        // fuego (wiki Flint and Steel: "durability=65").
        if (s.is_tool()
            || s.item == items::SHEARS
            || s.item == items::FLINT_AND_STEEL
            // Fase 18A (wiki Hoe_2011: durabilidad por usos — arar
            // gasta 1 uso; las azadas NO están en TOOLS porque no son
            // herramienta de minado ni encantable).
            || items::is_hoe(s.item))
            && s.dur > 0
        {
            // Fase 15A (wiki Enchanting, Unbreaking): prob
            // 60/(nivel+1)% de NO gastar durabilidad (fórmula clásica
            // documentada — la wiki 2011 no da la fórmula). Solo
            // afecta a pico/hacha/pala (categoría herramienta); las
            // espadas NO pueden llevar Unbreaking y tijeras/FAS no son
            // encantables, así que su roll es irrelevante.
            let unb = crate::enchant::get(s.ench, crate::enchant::UNBREAKING);
            if unb > 0 && roll < 60.0 / (unb as f32 + 1.0) {
                return false; // el uso NO gasta durabilidad.
            }
            s.dur -= 1;
            if s.dur == 0 {
                *s = Slot::EMPTY;
                return true;
            }
        }
    }
    false
}

/// Roll determinista derivado de `rng_roll` para el índice `k` de un
/// drop (Fase 15A, Fortune): permite varios dados a partir del único
/// roll que ya recibe `do_break`, sin PRNG global (testeable: mismo
/// rng_roll -> mismos multiplicadores).
fn derived_roll(rng_roll: f32, k: u32) -> f32 {
    let v = rng_roll * 7919.0 + k as f32 * 0.618_033_988_7;
    v - v.floor()
}

/// Multiplicador de Fortune (wiki Enchanting 2011, porcentajes
/// EXACTOS de la tabla): I: 30% ×2; II: 25% ×2 + 25% ×3; III: 20% ×2
/// + 20% ×3 + 20% ×4. Selección MUTUAMENTE EXCLUYENTE (un roll): los
/// promedios de la wiki ("30% more" / "75% more" / "120% more") salen
/// exactos — 1.3 / 1.75 / 2.2.
fn fortune_mult(level: u8, roll: f32) -> u8 {
    match level {
        1 => {
            if roll < 0.30 {
                2
            } else {
                1
            }
        }
        2 => {
            if roll < 0.25 {
                2
            } else if roll < 0.50 {
                3
            } else {
                1
            }
        }
        _ => {
            if roll < 0.20 {
                2
            } else if roll < 0.40 {
                3
            } else if roll < 0.60 {
                4
            } else {
                1
            }
        }
    }
}

/// Rompe el bloque aplicando todas las reglas de Fase 6: drops con la
/// herramienta correcta + desgaste de durabilidad en supervivencia.
/// Compartido por el ratón físico, el comando IA `break` y el autotest.
/// `slot` es la ranura de la hotbar con la herramienta (0..8). Fase 7: el
/// registro de hornos permite volcar los contenidos al romper un Furnace.
/// Fase 12C: el registro de cofres permite volcar los contenidos al
/// romper un Chest. Fase 15B: el registro de mesas de brewing permite
/// volcar reactivo + botellas al romper una Brewing Stand. Fase 9:
/// romper un bloque acumula agotamiento (wiki Exhaustion).
pub fn break_with_tool(
    world: &mut World,
    hit: RayHit,
    drops: &mut DropManager,
    inv: &mut Inventory,
    slot: usize,
    creative: bool,
    rng_roll: f32,
    furnaces: &mut crate::furnace::FurnaceRegistry,
    chests: &mut crate::chest::ChestRegistry,
    brewing: &mut std::collections::BTreeMap<(i32, i32, i32), crate::potions::BrewState>,
    // Fase 17B (wiki Jukebox): se pasa a `do_break` para soltar el
    // disco de un jukebox roto con disco dentro.
    jukeboxes: &mut crate::jukebox::JukeboxRegistry,
    food: &mut FoodState,
) -> bool {
    let sel = inv.selected(slot);
    let tool = items::tool_info(sel.item);
    // Fase 13A (wiki Fire): "Hitting fire with a tool does not use up
    // any uses for the tool" — apagar fuego NO gasta durabilidad.
    let was_fire = blocks::is_fire(world.get(hit.block.x, hit.block.y, hit.block.z));
    // Fase 20: se CAPTURA ANTES de do_break (la celda ya queda AIR).
    let was_fence = world.get(hit.block.x, hit.block.y, hit.block.z) == blocks::FENCE;
    if !do_break(
        world,
        hit,
        drops,
        creative,
        rng_roll,
        tool,
        sel.ench,
        furnaces,
        chests,
        brewing,
        jukeboxes,
    ) {
        return false;
    }
    if !creative {
        // Fase 9 (wiki Exhaustion, época 1.0): romper un bloque acumula
        // 0.025 de agotamiento por bloque (la 1.11 lo rebajó a 0.005).
        food.add_exhaustion(crate::food::EXH_BREAK_BLOCK);
    }
    if !creative && tool.is_some() && !was_fire {
        // Nota Fase 22B (wiki Shears_2011 trivia): las TIJERAS sobre
        // lana NO gastan durabilidad — no son ToolCategory, así que
        // tool_info(SHEARS) es None y esta rama no aplica (la
        // rotura INSTANTÁNEA vive en el bucle de minado; ROADMAP
        // 22B §3.3).
        // Fase 15A: rng_roll como dado del Unbreaking.
        damage_tool(inv, slot, rng_roll);
        // Fase 20 (wiki Fence_2011): «Fences are one of the many
        // blocks that are broken more quickly with a sword, but deals
        // DOUBLE DAMAGE to it» — romper una valla con espada gasta 2
        // durabilidades (segunda llamada con el mismo dado de
        // Unbreaking; ROADMAP 20 §3.6). La velocidad ya la aplica
        // `tools::break_seconds`. `was_fence` se capturó ANTES del
        // rompimiento (la celda ya es AIR aquí).
        if was_fence && tool.map(|t| t.kind) == Some(items::ToolKind::Sword) {
            damage_tool(inv, slot, rng_roll);
        }
    }
    // Fase 19 (ROADMAP 19 §3.2): pop-out de flores alrededor de la
    // celda rota — la flor de ENCIMA pierde el soporte y la DEBAJO
    // puede perder cobertura/luz (p. ej. la antorcha que la alumbraba
    // fue rota).
    flower_popout_around_break(world, drops, hit.block.x, hit.block.y, hit.block.z);
    true
}

/// Fase 19 (ROADMAP 19 §3.2; wiki Flower_2011: «To survive, they
/// must be planted on a grass or dirt block that either does not
/// have a block any altitude above it to obstruct sun/moonlight, or
/// is lit with at least a light level of 8. If neither of these
/// conditions exist, the flower will quickly pop out»): evalúa UNA
/// celda de flor — si no tiene soporte de hierba/tierra o está a
/// oscuras, la elimina y suelta su ítem. Devuelve true si popping.
///
/// Simplificación documentada: el clon no tiene random-ticks; el
/// pop-out se evalúa SOLO en ediciones (colocar/romper alrededor),
/// no en tick. Oscuridad = `sky_at == 0` (sin vista de cielo — una
/// losa/cristal encima NO la bloquea) + `block_at_light < 8`: bajo
/// techo la luz interna de cielo es 0 en todo caso, así que el
/// resultado coincide con `final_light`.
pub fn flower_popout_step(
    world: &mut World,
    drops: &mut DropManager,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    let b = world.get(x, y, z);
    if !blocks::is_flower(b) {
        return false;
    }
    let below = world.get(x, y - 1, z);
    let support_ok = below == blocks::GRASS_BLOCK || below == blocks::DIRT;
    let dark = world.sky_light_at(x, y, z) == 0 && world.block_light_at(x, y, z) < 8;
    if support_ok && !dark {
        return false;
    }
    world.set(x, y, z, blocks::AIR);
    let pos = crate::drops::spawn_pos(x, y, z);
    for &(item, n) in &items::drops_for(b, 0.5, None) {
        drops.spawn(pos, item, n);
    }
    true
}

/// Fase 19 (ROADMAP 19 §3.2): tras COLOCAR un bloque en (x,y,z) —
/// evalúa la celda colocada (si es una flor a oscuras → «se coloca
/// y cae») y la flor DEBAJO (acaba de quedar tapada por el bloque).
pub fn flower_popout_around_place(
    world: &mut World,
    drops: &mut DropManager,
    x: i32,
    y: i32,
    z: i32,
) {
    flower_popout_step(world, drops, x, y, z);
    flower_popout_step(world, drops, x, y - 1, z);
}

/// Fase 19 (ROADMAP 19 §3.2): tras ROMPER un bloque en (x,y,z) —
/// la flor de ENCIMA pierde el soporte y la DEBAJO puede perder
/// cobertura o la luz de una fuente rompida.
pub fn flower_popout_around_break(
    world: &mut World,
    drops: &mut DropManager,
    x: i32,
    y: i32,
    z: i32,
) {
    flower_popout_step(world, drops, x, y + 1, z);
    flower_popout_step(world, drops, x, y - 1, z);
}

/// Coloca `place_id` en la celda vacía adyacente a la cara apuntada.
/// Compartido por el ratón físico, el modo IA y el autotest.
///
/// Economía de ítems (wiki Game mode): en creativo los bloques son
/// infinitos (no se consume nada); en supervivencia la ranura seleccionada
/// `slot` del inventario debe contener ese bloque y se consume 1 unidad.
fn do_place(
    world: &mut World,
    hit: RayHit,
    place_id: u8,
    player: &Player,
    inv: &mut Inventory,
    slot: usize,
    internal_sky: u8,
) -> bool {
    let (px, py, pz) = (hit.adjacent.x, hit.adjacent.y, hit.adjacent.z);
    let creative = player.mode == GameMode::Creative;
    // Fase 22A: la lista de cactus colapsados se REINICIA en cada
    // colocación (el bucle principal la drena para soltar los drops;
    // los tests la leen directamente).
    world.cactus_pending_drops.clear();
    if !creative {
        // Supervivencia: la ranura seleccionada debe tener el bloque.
        let sel = inv.selected(slot);
        if sel.is_empty() || items::to_block(sel.item) != Some(place_id) {
            return false;
        }
    }
    // Fase 21A (wiki Ladder_2011 «Placement»; ROADMAP 21A §3.1): la
    // escalera se coloca SOLO en caras LATERALES de un soporte sólido
    // de cubo completo («They can only be placed on the sides of other
    // blocks» + «cannot be placed on glass» + History B1.6 glowstone).
    // La celda destino puede ser AIR o FLUIDO — si es fluido se limpia
    // a AIR (bolsa de aire: «they resist water and will create an air
    // pocket»). Rama separada del genérico porque éste exige AIR.
    if place_id == blocks::LADDER {
        let normal_x = hit.adjacent.x - hit.block.x;
        let normal_z = hit.adjacent.z - hit.block.z;
        let normal_y = hit.adjacent.y - hit.block.y;
        // Solo caras laterales (la cara del raycast debe ser vertical).
        if normal_y != 0 {
            return false;
        }
        // Soporte válido (cubo sólido completo, sin vidrio/glowstone/
        // vallas/paneles/escaleras/losas/calabazas).
        let support = world.get(hit.block.x, hit.block.y, hit.block.z);
        if !blocks::ladder_support_ok(support) {
            return false;
        }
        // Celda destino: AIR o FLUIDO (el fluido se limpia a AIR).
        let target = world.get(px, py, pz);
        if target != blocks::AIR && !blocks::is_fluid(target) {
            return false;
        }
        if block_intersects_player(px, py, pz, player) {
            return false;
        }
        if !creative {
            inv.remove(slot, 1);
        }
        world.set(px, py, pz, blocks::LADDER);
        // Variante = dirección HACIA el soporte (0=+X, 1=−X, 2=+Z, 3=−Z).
        let variant = blocks::ladder_variant_from_normal(normal_x, normal_z);
        world.set_variant(px, py, pz, variant);
        return true;
    }
    // Fase 21B (wiki Trapdoor_2011 «Placement»; ROADMAP 21B §3.2): la
    // trampilla se coloca «anywhere with a solid block directly
    // adjacent» — el bloque CLICADO es el soporte (is_solid: vidrio/
    // glowstone TAMBIÉN valen, a diferencia de la escalera). La celda
    // destino debe ser AIR. La cara = −normal del raycast (dirección
    // HACIA el soporte); la bisagra sale del yaw del jugador. Rama
    // separada del genérico (soporte + variante propia).
    if place_id == blocks::TRAPDOOR {
        let normal_x = hit.adjacent.x - hit.block.x;
        let normal_y = hit.adjacent.y - hit.block.y;
        let normal_z = hit.adjacent.z - hit.block.z;
        // Soporte: el bloque clicado debe ser sólido (wiki literal).
        let support = world.get(hit.block.x, hit.block.y, hit.block.z);
        if !blocks::is_solid(support) {
            return false;
        }
        // Celda destino: AIR (el genérico ya exige AIR; aquí explícito).
        if world.get(px, py, pz) != blocks::AIR {
            return false;
        }
        if block_intersects_player(px, py, pz, player) {
            return false;
        }
        if !creative {
            inv.remove(slot, 1);
        }
        world.set(px, py, pz, blocks::TRAPDOOR);
        // Variante = cara HACIA el soporte (bits 0-2) | bisagra
        // (bits 4-5, desde el yaw). Bit open = 0 (cerrada).
        let face = blocks::trapdoor_face_from_normal(normal_x, normal_y, normal_z);
        let hinge = blocks::trapdoor_hinge_from_yaw(player.yaw, face);
        world.set_variant(px, py, pz, face | (hinge << 4));
        return true;
    }
    if blocks::def(place_id).placeable
        && world.get(px, py, pz) == blocks::AIR
        && !block_intersects_player(px, py, pz, player)
    {
        // Fase 8 (wiki Torch): la antorcha necesita soporte: puede
        // colocarse sobre la cara SUPERIOR o en las caras LATERALES de un
        // bloque sólido, nunca colgando del techo (cara inferior).
        // Fase 16E (wiki Stairs: "If one attempts to place a torch on
        // top of a stair block, the torch will be placed instead on the
        // closest available non-stair block"; wiki Slab Trivia: "you
        // cannot place torches or other fixtures on them"): sobre
        // escalera/losa-simple la antorcha FRACASA (el redirect a "el
        // bloque no-escalera más cercano" queda fuera — simplificación
        // documentada en ROADMAP 16E §6).
        if place_id == blocks::TORCH {
            let normal_y = hit.adjacent.y - hit.block.y;
            let clicked = world.get(hit.block.x, hit.block.y, hit.block.z);
            if normal_y < 0 || !blocks::is_solid(clicked) {
                return false;
            }
            if blocks::is_stair(clicked) || blocks::is_slab_single(clicked) {
                return false;
            }
        }
        // Fase 13D (wiki Nether Wart): el Moco solo se planta sobre
        // Arena de Almas — "Nether Wart planted in Soul Sand ... will
        // grow" (se coloca como una semilla, clic derecho). Crece SOLO
        // en el Nether (wiki: "only grow whilst you are in the
        // Nether"); el guard de dimensión vive en `tick_warts`.
        if place_id == blocks::NETHER_WART && world.get(px, py - 1, pz) != blocks::SOUL_SAND {
            return false;
        }
        // Fase 15A (wiki Sugar Cane): la caña se planta "on the grass,
        // dirt, and sand blocks adjacent to water" — el sustrato debe
        // ser hierba/tierra/arena y el agua debe ser ortogonal a la
        // MISMA altura que la celda de caña (el agua fluyente también
        // cuenta; decisión ROADMAP 15A).
        if place_id == blocks::SUGAR_CANE {
            let below = world.get(px, py - 1, pz);
            if below != blocks::GRASS_BLOCK && below != blocks::DIRT && below != blocks::SAND {
                return false;
            }
            let adjacent_water = [
                (px - 1, py, pz),
                (px + 1, py, pz),
                (px, py, pz - 1),
                (px, py, pz + 1),
            ]
            .iter()
            .any(|&(wx, wy, wz)| blocks::is_water(world.get(wx, wy, wz)));
            if !adjacent_water {
                return false;
            }
        }
        // Fase 22A (wiki Cactus_2011: «found naturally on Sand ... with
        // no horizontally adjacent solid blocks»): el cactus se coloca
        // sobre AIR (el genérico ya lo exige + sin intersección con el
        // jugador) con SAND o CACTUS debajo (la columna) y las 4
        // vecindades horizontales NO sólidas. SIN crecimiento natural
        // (ROADMAP 22A §3.2 — el clon no tiene random ticks).
        if place_id == blocks::CACTUS {
            let below = world.get(px, py - 1, pz);
            if below != blocks::SAND && below != blocks::CACTUS {
                return false;
            }
            let clear = [
                (px - 1, py, pz),
                (px + 1, py, pz),
                (px, py, pz - 1),
                (px, py, pz + 1),
            ]
            .iter()
            .all(|&(wx, wy, wz)| !blocks::def(world.get(wx, wy, wz)).solid);
            if !clear {
                return false;
            }
        }
        // Fase 16C (wiki Mushroom_2011 rev 207675: "planted on the
        // ground in light levels below 13"): las setas pequeñas solo
        // se plantan sobre tierra/hierba/netherrack (aproximación
        // documentada — el clon no tiene mycelium ni podzol) y con
        // luz final < 13 con el cielo interno actual (día-noche).
        if place_id == blocks::MUSHROOM_BROWN || place_id == blocks::MUSHROOM_RED {
            if !world.mushroom_site_ok((px, py, pz), internal_sky) {
                return false;
            }
        }
        // Fase 16C (wiki Melon_Seeds_2011): el tallo de melón se
        // planta sobre hierba/tierra (el clon NO tiene tierra de
        // cultivo — desviación análoga a la caña 15A, ROADMAP 16C
        // §5). La siembra desde la SEMILLA (ítem) vive en la cadena
        // de clic derecho (`try_farm_use`); esta regla cubre el
        // bloque colocado directamente (p. ej. creativo con `give`).
        if place_id == blocks::MELON_STEM {
            let below = world.get(px, py - 1, pz);
            if below != blocks::GRASS_BLOCK && below != blocks::DIRT {
                return false;
            }
        }
        // Fase 19 (wiki Flower_2011: «While they can be planted on
        // [[grass]] and [[dirt]] blocks»): la flor solo se planta
        // sobre hierba/tierra. El pop-out por oscuridad (ROADMAP 19
        // §3.2) lo evalúa el LLAMADOR tras colocar («the flower will
        // quickly pop out» — se coloca y cae).
        if blocks::is_flower(place_id) {
            let below = world.get(px, py - 1, pz);
            if below != blocks::GRASS_BLOCK && below != blocks::DIRT {
                return false;
            }
        }
        // Fase 19 (wiki Pumpkin_2011: «Pumpkins cannot be placed
        // without a block under them»): calabaza y Jack-O-Lantern
        // necesitan soporte inferior NO-AIR solo en la colocación
        // («you can place them and remove the block directly beneath
        // and it will remain in place» — quitar el soporte después
        // NO la rompe).
        if blocks::is_pumpkin_family(place_id) && world.get(px, py - 1, pz) == blocks::AIR {
            return false;
        }
        // Fase 16E (wiki Stairs_2011 / Slab_2011; ROADMAP 16E §6):
        // orientación de escaleras, mitad de losas y fusión en apilado.
        // La variante vive en World.variants (NO en el ID — fidelidad
        // de apilado del ítem, §3 del diseño).
        let mut variant: Option<u8> = None;
        // Fase 18B (ROADMAP 18B §5; wiki Cake_2011): el pastel colocado
        // empieza con 6 porciones RESTANTES — viajan en `variants`
        // (persisten en el save v22, sin migración). No es variante de
        // forma (`needs_variant` = false), así que se fija explícitamente
        // tras `set` (que borra la entrada anterior).
        if place_id == blocks::CAKE {
            variant = Some(6);
        }
        if blocks::is_stair(place_id) {
            // "Stairs are placed facing the player so they may be
            // immediately climbed" (Alpha 1.2+): la orientación es la
            // dirección hacia la que MIRA el escalón = la del jugador
            // respecto a la celda objetivo (eje dominante; empate → X).
            let dx = player.pos.x - (px as f32 + 0.5);
            let dz = player.pos.z - (pz as f32 + 0.5);
            variant = Some(blocks::stair_dir_from_offsets(dx, dz));
        } else if blocks::is_pumpkin_family(place_id) {
            // Fase 19 (wiki Pumpkin_2011: «When placed, pumpkins
            // automatically face the player»): la cara tallada MIRA
            // al jugador — dirección de la celda hacia el jugador
            // (misma codificación que escaleras: 0=+X, 1=−X, 2=+Z,
            // 3=−Z).
            let dx = player.pos.x - (px as f32 + 0.5);
            let dz = player.pos.z - (pz as f32 + 0.5);
            variant = Some(blocks::stair_dir_from_offsets(dx, dz));
        } else if blocks::is_slab_single(place_id) {
            let normal_y = hit.adjacent.y - hit.block.y;
            let clicked = world.get(hit.block.x, hit.block.y, hit.block.z);
            if normal_y != 0
                && blocks::is_slab_single(clicked)
                && blocks::same_slab_material(clicked, place_id)
            {
                // FUSIÓN en apilado: "The second slab always gets placed
                // directly on top of the first, making a double slab"
                // (wiki Slab Trivia) — la losa DOBLE ocupa la celda de
                // la PRIMERA losa; la celda objetivo queda AIR. Cara
                // superior o inferior únicamente (lateral → colocación
                // normal). "different slab types cannot be mixed in this
                // way": material distinto → rama normal.
                if block_intersects_player(
                    hit.block.x,
                    hit.block.y,
                    hit.block.z,
                    player,
                ) {
                    // La celda clicada pasa a CUBO completo: si el
                    // jugador la interseca (p. ej. está encima de la
                    // losa), la fusión se rechaza (en Java 1.0 esto
                    // atascaba al jugador — simplificación documentada).
                    return false;
                }
                let double = blocks::slab_double_of(clicked).unwrap();
                world.set(hit.block.x, hit.block.y, hit.block.z, double);
                if !creative {
                    inv.remove(slot, 1);
                }
                return true;
            }
            // Mitad según la cara clicada (relleno documentado — la
            // wiki 2011 no lo registra; ROADMAP 16E §6): cara superior
            // → mitad inferior (apoyada); cara inferior → mitad
            // superior (cuelga); lateral → mitad inferior.
            variant = Some(blocks::slab_half_from_normal(normal_y));
        } else if blocks::is_fence_gate(place_id) {
            // Fase 21B (wiki Fence_Gate_2011: «When placed, fence gates
            // will automatically face towards the player» + «always
            // open away from the player»): el panel se extiende
            // PERPENDICULAR al eje dominante de la mirada y barre hacia
            // el lado opuesto al colocador (variante desde el yaw).
            // SIN soporte (como la valla 20: «placed indirectly on top
            // of one another» — el genérico ya exige AIR).
            variant = Some(blocks::fence_gate_variant_from_yaw(player.yaw));
        } else if blocks::is_door(place_id) {
            // 17-dic-2026 (pedido del usuario): la puerta se coloca como
            // DOS celdas (inferior + superior) y con orientación: su cara
            // frontal mira al jugador (misma codificación que escaleras:
            // 0=+X, 1=−X, 2=+Z, 3=−Z). La variante se fija en AMBAS celdas
            // y se conserva al abrir/cerrar (blocks::needs_variant).
            let dx = player.pos.x - (px as f32 + 0.5);
            let dz = player.pos.z - (pz as f32 + 0.5);
            variant = Some(blocks::door_variant_from_offsets_with_hinge(dx, dz));
        }
        // Fase 12 (redstone): reglas de colocación por componente (wiki
        // Redstone Wire/Torch, Lever, Button, Pressure Plates, Wooden
        // Door, Redstone Repeater). El repetidor se coloca con la salida
        // apuntando en la dirección horizontal hacia la que mira el
        // jugador (su yaw). Fase 12B: los raíles también pasen por sus
        // reglas (wiki Rail: "can be placed on a block").
        let mut placed = place_id;
        if crate::blocks::is_redstone_component(place_id)
            || blocks::is_door(place_id)
            || blocks::is_rail(place_id)
        {
            let target = (px, py, pz);
            let clicked = (hit.block.x, hit.block.y, hit.block.z);
            if !crate::redstone::can_place(world, target, clicked, place_id) {
                return false;
            }
            if blocks::is_door(place_id) {
                // La puerta ocupa DOS celdas: la superior tampoco puede
                // intersectar al jugador.
                if block_intersects_player(px, py + 1, pz, player) {
                    return false;
                }
            }
            if blocks::is_repeater(place_id) {
                let dir = crate::redstone::repeater_dir_from_yaw(player.yaw);
                placed = blocks::repeater_id(dir, 1, false);
            }
        }
        // Fase 22A (wiki Cactus_2011: «no horizontally adjacent solid
        // blocks»): un bloque SÓLIDO adyacente en horizontal invalida
        // los cactus vecinos y su columna (pierden soporte). Se
        // recogen ANTES de `set` (read-before-write: el hook
        // silencioso los quitaría SIN drops) — el bucle principal
        // drena `cactus_pending_drops` y suelta los ítems. En
        // creativo no se suelta nada (coherente con do_break).
        if !creative && blocks::def(placed).solid {
            for &(dx, dz) in &[(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                let n = (px + dx, py, pz + dz);
                if world.get(n.0, n.1, n.2) == blocks::CACTUS {
                    world.cactus_pending_drops.push(n);
                    // Cascada: la columna de encima pierde soporte.
                    let mut yy = py + 1;
                    while world.get(n.0, yy, n.2) == blocks::CACTUS {
                        world.cactus_pending_drops.push((n.0, yy, n.2));
                        yy += 1;
                    }
                }
            }
        }
        world.set(px, py, pz, placed);
        // Fase 16E: la variante (orientación/mitad) se fija DESPUÉS de
        // `set` (que solo la BORRA si el bloque nuevo no la necesita).
        if let Some(v) = variant {
            world.set_variant(px, py, pz, v);
        }
        // 17-dic-2026: la puerta ocupa DOS celdas — colocar también la
        // mitad superior (antes solo se ponía la inferior: parecía un
        // bloque de 1 alto y al abrirla desaparecía).
        if blocks::is_door(placed) {
            world.set(px, py + 1, pz, blocks::WOOD_DOOR_CLOSED_TOP);
            if let Some(v) = variant {
                world.set_variant(px, py + 1, pz, v);
            }
        }
        if !creative {
            inv.remove(slot, 1);
        }
        true
    } else {
        false
    }
}

/// Fase 16C (wiki Bone_Meal_2011 rev 204678 + Melon_Seeds_2011 rev
/// 196960 + Huge_Mushroom_2011 rev 207867 + ROADMAP 16C §5/§6) +
/// Fase 18A (wiki Wheat_2011 / Wheat_Seeds_2011 / Farmland_2011 /
/// Hoe_2011 + ROADMAP 18A §3): usos del clic derecho con BONE_MEAL,
/// MELON_SEEDS, WHEAT_SEEDS y azadas:
/// - **Bone meal sobre una seta pequeña** (marrón/roja): sustrato
///   debajo ∈ {DIRT, GRASS, NETHERRACK} y luz final < 13 (guarda
///   ANTES de consumir — interpretación documentada de wiki Farming:
///   "unless a torch is nearby") → se consume 1 y tirada p=0.40
///   (relleno documentado; la wiki 2011 solo dice "a chance of
///   failure") para crecer un hongo grande. Si el jugador intersecta
///   la estructura: 2 HP de daño + knockback (no creativo — wiki:
///   "harmed and knocked back... damage is minimal", 2 HP
///   documentado).
/// - **Bone meal sobre un tallo de melón JOVEN**: lo madura (consume
///   1); ya maduro = nada (no consume).
/// - **Bone meal sobre un cultivo de trigo INMADURO** (Fase 18A;
///   ROADMAP 18A §3.8): madura a la etapa 7 al instante (consume 1);
///   ya maduro = nada.
/// - **Bone meal sobre GRASS_BLOCK con AIR encima** (Fase 18A;
///   ROADMAP 18A §3.8 + 19 §3.5): crece TALL_GRASS encima (consume
///   1) + ocasionalmente (roll 0.30) UNA flor rosa/diente en una
///   celda adyacente cualificada (wiki Bone_Meal_2011: «tall grass,
///   and occasionally flowers, form around and on the grass
///   block»). Sobre caña/cactus/hierva alta no hace nada (wiki
///   Bone_Meal_2011).
/// - **Semillas de melón** sobre GRASS/DIRT con AIR encima: planta
///   MELON_STEM etapa joven (el melón SIGUE plantándose en
///   GRASS/DIRT — desviación 16C §5 conservada en 18A §5 para no
///   romper pruebas congeladas; la farmland existe desde 18A).
///   Fase 19: las **semillas de calabaza** reciben el mismo trato
///   (ROADMAP 19 §3.4 → PUMPKIN_STEM).
/// - **Semillas de trigo** sobre FARMLAND_DRY/WET con AIR encima
///   (Fase 18A; ROADMAP 18A §3.2): planta WHEAT_CROP_0 (consume 1).
/// - **Azada** sobre GRASS_BLOCK/DIRT (Fase 18A; ROADMAP 18A §3.1):
///   ara la celda a FARMLAND_DRY en el sitio (consume 1 de
///   durabilidad; en creativo la durabilidad NO se degrada).
///
/// Devuelve true si el clic se consumió.
fn try_farm_use(boot: &mut Boot, h: RayHit, sel_item: u16) -> bool {
    // El cielo interno se calcula ANTES (mismo patrón que el clic
    // derecho físico: evita el doble préstamo de `boot`).
    let sky = boot.internal_sky();
    try_farm_use_p(
        &mut boot.world,
        &mut boot.player,
        &mut boot.inventory,
        boot.slot,
        boot.frame,
        sky,
        h,
        sel_item,
    )
}

/// Cuerpo parametrizado de [`try_farm_use`]: lo replica el comando
/// `interact` de la IA (src/ai.rs), que presta referencias en vez del
/// Boot completo (mismo patrón que `eat_selected`/`drink`).
#[allow(clippy::too_many_arguments)]
pub fn try_farm_use_p(
    world: &mut World,
    player: &mut Player,
    inventory: &mut Inventory,
    slot: usize,
    frame: u32,
    internal_sky: u8,
    h: RayHit,
    sel_item: u16,
) -> bool {
    let creative = player.mode == GameMode::Creative;
    let (bx, by, bz) = (h.block.x, h.block.y, h.block.z);
    if sel_item == items::BONE_MEAL {
        let b = world.get(bx, by, bz);
        if b == blocks::MUSHROOM_BROWN || b == blocks::MUSHROOM_RED {
            // Guardas ANTES de consumir (ROADMAP 16C §6).
            let below = world.get(bx, by - 1, bz);
            if below != blocks::DIRT
                && below != blocks::GRASS_BLOCK
                && below != blocks::NETHERRACK
            {
                return false;
            }
            if world.light_at(bx, by, bz, internal_sky) >= 13 {
                return false;
            }
            // Tirada de crecimiento (determinista por frame).
            if frame_roll(frame) < 0.40 {
                if let Some(cells) = world.grow_huge_mushroom((bx, by, bz), b == blocks::MUSHROOM_BROWN)
                {
                    // Wiki Huge_Mushroom_2011: el jugador que
                    // intersecta la estructura recibe daño + knockback.
                    if !creative
                        && cells
                            .iter()
                            .any(|&(p, _)| block_intersects_player(p.0, p.1, p.2, player))
                    {
                        player.damage(2);
                        let d = mobs::toward(
                            vec3(bx as f32 + 0.5, by as f32, bz as f32 + 0.5),
                            player.pos,
                        );
                        player.vel = vec3(-d.x * 6.0, 4.5, -d.z * 6.0);
                    }
                }
            }
            if !creative {
                inventory.remove(slot, 1);
            }
            return true;
        } else if let Some(stage) = blocks::wheat_crop_stage(b) {
            // Fase 18A (ROADMAP 18A §3.8; wiki Bone_Meal_2011:
            // fertilizante): cultivo INMADURO → etapa 7 al instante
            // (consume 1). Ya maduro = nada; el clic no se consume.
            if stage < 7 {
                world.set(bx, by, bz, blocks::WHEAT_CROP_7);
                if !creative {
                    inventory.remove(slot, 1);
                }
                return true;
            }
            return false;
        } else if b == blocks::GRASS_BLOCK {
            // Fase 18A (ROADMAP 18A §3.8): GRASS_BLOCK con AIR encima
            // → TALL_GRASS (consume 1). Fase 19 (ROADMAP 19 §3.5; wiki
            // Bone_Meal_2011: «When applied to a grass block, one bone
            // meal is consumed and tall grass, and occasionally
            // flowers, form around and on the grass block»): roll
            // determinista → UNA flor (rosa/diente 50-50) en la
            // PRIMERA celda adyacente cualificada (GRASS_BLOCK con AIR
            // encima; orden +X, −X, +Z, −Z). Simplificación
            // documentada: «around» a lo sumo 1 flor por uso; la
            // celda de encima SIGUE siendo hierva alta (preserva la
            // prueba congelada 18A). Resuelve la desviación PARCIAL
            // «el clon no tiene flores» de 18A §3.8.
            let (ax, ay, az) = (h.adjacent.x, h.adjacent.y, h.adjacent.z);
            if ay == by + 1 && world.get(ax, ay, az) == blocks::AIR {
                world.set(ax, ay, az, blocks::TALL_GRASS);
                if frame_roll(frame) < 0.30 {
                    let flower = if frame_roll(frame.wrapping_add(7)) < 0.5 {
                        blocks::ROSE
                    } else {
                        blocks::DANDELION
                    };
                    for &(dx, dz) in &[(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                        let (nx, nz) = (ax + dx, az + dz);
                        if world.get(nx, by, nz) == blocks::GRASS_BLOCK
                            && world.get(nx, by + 1, nz) == blocks::AIR
                        {
                            world.set(nx, by + 1, nz, flower);
                            break;
                        }
                    }
                }
                if !creative {
                    inventory.remove(slot, 1);
                }
                return true;
            }
            return false;
        } else if b == blocks::MELON_STEM || b == blocks::PUMPKIN_STEM {
            // Joven → maduro; ya maduro (o sin registro) = nada.
            // Fase 19 (ROADMAP 19 §3.4): el tallo de calabaza recibe
            // el mismo trato que el de melón.
            if world.stems.get(&(bx, by, bz)) == Some(&0) {
                world.stems.insert((bx, by, bz), 1);
                if !creative {
                    inventory.remove(slot, 1);
                }
                return true;
            }
            return false;
        }
        // Caña/cactus/hierva alta: el bone meal NO hace nada (wiki
        // Bone_Meal_2011). El clic no se consume.
        return false;
    }
    if sel_item == items::MELON_SEEDS {
        // Plantar sobre GRASS/DIRT con AIR encima (ROADMAP 16C §5).
        let below = world.get(bx, by, bz);
        if below != blocks::GRASS_BLOCK && below != blocks::DIRT {
            return false;
        }
        let (ax, ay, az) = (h.adjacent.x, h.adjacent.y, h.adjacent.z);
        if world.get(ax, ay, az) != blocks::AIR {
            return false;
        }
        if block_intersects_player(ax, ay, az, player) {
            return false;
        }
        // `world.set` registra el tallo en etapa 0 (sincronización de
        // `World::set`, Fase 16C).
        world.set(ax, ay, az, blocks::MELON_STEM);
        if !creative {
            inventory.remove(slot, 1);
        }
        return true;
    }
    if sel_item == items::PUMPKIN_SEEDS {
        // Fase 19 (ROADMAP 19 §3.4; espejo exacto del melón 16C §5):
        // plantar sobre GRASS/DIRT con AIR encima → PUMPKIN_STEM
        // etapa 0 (consume 1 semilla, no en creativo). `world.set`
        // registra el tallo.
        let below = world.get(bx, by, bz);
        if below != blocks::GRASS_BLOCK && below != blocks::DIRT {
            return false;
        }
        let (ax, ay, az) = (h.adjacent.x, h.adjacent.y, h.adjacent.z);
        if world.get(ax, ay, az) != blocks::AIR {
            return false;
        }
        if block_intersects_player(ax, ay, az, player) {
            return false;
        }
        world.set(ax, ay, az, blocks::PUMPKIN_STEM);
        if !creative {
            inventory.remove(slot, 1);
        }
        return true;
    }
    if sel_item == items::WHEAT_SEEDS {
        // Fase 18A (ROADMAP 18A §3.2; wiki Wheat_Seeds_2011): plantar
        // sobre FARMLAND_DRY/WET con AIR DIRECTAMENTE encima (y sin
        // intersectar al jugador) → WHEAT_CROP_0; consume 1 semilla
        // (no en creativo).
        if !blocks::is_farmland(world.get(bx, by, bz)) {
            return false;
        }
        let (ax, ay, az) = (h.adjacent.x, h.adjacent.y, h.adjacent.z);
        if ay != by + 1 || world.get(ax, ay, az) != blocks::AIR {
            return false;
        }
        if block_intersects_player(ax, ay, az, player) {
            return false;
        }
        // `world.set` registra el cultivo en el reloj de 20 Hz
        // (sincronización de `World::set`, Fase 18A).
        world.set(ax, ay, az, blocks::WHEAT_CROP_0);
        if !creative {
            inventory.remove(slot, 1);
        }
        return true;
    }
    if items::is_hoe(sel_item) {
        // Fase 18A (ROADMAP 18A §3.1; wiki Hoe_2011: «Used to till the
        // ground... grass or dirt blocks»): clic derecho con cualquier
        // azada sobre GRASS_BLOCK/DIRT → ese bloque pasa a
        // FARMLAND_DRY en el sitio; consume 1 de durabilidad (en
        // creativo la durabilidad NO se degrada — decisión congelada).
        let b = world.get(bx, by, bz);
        if b != blocks::GRASS_BLOCK && b != blocks::DIRT {
            return false;
        }
        world.set(bx, by, bz, blocks::FARMLAND_DRY);
        if !creative {
            damage_tool(inventory, slot, frame_roll(frame));
        }
        return true;
    }
    false
}

/// Roll determinista por frame (PRNG barata) para las probabilidades de
/// drop (manzana de las hojas). Determinista: el mismo frame siempre da el
/// mismo valor, lo que hace reproducibles los autotests.
/// `pub(crate)`: el autotest (§36, flores del bone meal) necesita
/// buscar frames con el roll deseado.
#[inline]
pub(crate) fn frame_roll(frame: u32) -> f32 {
    ((frame.wrapping_mul(2654435761) >> 8) % 10_000) as f32 / 10_000.0
}

/// Raycast desde los ojos hacia mobs en alcance (Fase 10; wiki Sword: el
/// ataque cuerpo a cuerpo apunta a la caja del mob). Devuelve
/// (id, distancia) del mob más cercano o None.
fn aimed_mob(boot: &Boot) -> Option<(u32, f32)> {
    let eye = boot.player.eye_pos();
    let dir = boot.player.forward();
    boot.mobs.raycast_mobs(eye, dir, crate::player::REACH)
}

/// Raycast desde los ojos hacia jugadores remotos (PvP) dentro del alcance
/// cuerpo a cuerpo. Solo activo con conexión y PvP habilitado por el
/// servidor; devuelve (id, distancia) del más cercano.
pub(crate) fn aimed_remote_player(boot: &Boot) -> Option<(u32, f32)> {
    if !boot.net.is_connected() || !boot.mp_pvp {
        return None;
    }
    let eye = boot.player.eye_pos();
    let dir = boot.player.forward();
    let max_dist = crate::player::REACH;
    let dim = boot.dim.as_u8();
    let half = crate::player::HALF_WIDTH;
    let height = crate::player::HEIGHT;
    let mut best: Option<(u32, f32)> = None;
    for rp in boot.net.remote_players() {
        if rp.state.dim != dim {
            continue;
        }
        let min = vec3(rp.state.x - half, rp.state.y, rp.state.z - half);
        let max = vec3(rp.state.x + half, rp.state.y + height, rp.state.z + half);
        if let Some(t) = crate::mobs::ray_aabb(eye, dir, min, max) {
            if t <= max_dist && best.map_or(true, |(_, bd)| t < bd) {
                best = Some((rp.id, t));
            }
        }
    }
    best
}

/// Golpea a un jugador remoto: calcula el daño de Minecraft 1.0 (espada
/// 4/5/6/7 + Fuerza/Debilidad + Sharpness), envía el ataque al servidor
/// (que valida PvP/alcance) y gasta 1 de durabilidad en supervivencia.
pub(crate) fn attack_remote_player(boot: &mut Boot, target: u32) -> bool {
    if target == 0 || !boot.net.is_connected() || !boot.mp_pvp || boot.player.dead {
        return false;
    }
    let sel = boot.inventory.selected(boot.slot);
    let ench = sel.ench;
    let mut dmg = items::melee_damage(sel.item);
    dmg = (dmg + boot.player.effects.strength_bonus()
        - boot.player.effects.weakness_penalty())
        .max(0);
    if crate::enchant::has(ench, crate::enchant::SHARPNESS) {
        dmg += crate::enchant::get(ench, crate::enchant::SHARPNESS) as i32;
    }
    let knockback = if crate::enchant::has(ench, crate::enchant::KNOCKBACK) {
        crate::enchant::get(ench, crate::enchant::KNOCKBACK).min(3)
    } else {
        0
    };
    let fire_aspect = if crate::enchant::has(ench, crate::enchant::FIRE_ASPECT) {
        crate::enchant::get(ench, crate::enchant::FIRE_ASPECT).min(2)
    } else {
        0
    };
    boot.net.send_player_attack(net::NetPlayerAttack {
        target,
        damage: dmg.clamp(0, net::MAX_PLAYER_HIT_DAMAGE as i32) as u16,
        knockback,
        fire_aspect,
    });
    if boot.player.mode != GameMode::Creative {
        damage_tool(&mut boot.inventory, boot.slot, frame_roll(boot.frame));
    }
    true
}

// ---------------------------------------------------------------------------
// Fase 12B/12C — Vagonetas (wiki Minecart / Minecart with Furnace /
// Minecart with Chest)
// ---------------------------------------------------------------------------

/// Raycast del jugador contra las vagonetas en alcance (mismo patrón que
/// [`aimed_mob`]: la caja de la vagoneta apunta con el clic derecho).
fn aimed_cart(boot: &Boot) -> Option<(u32, f32)> {
    let eye = boot.player.eye_pos();
    let dir = boot.player.forward();
    boot.carts.raycast_carts(eye, dir, crate::player::REACH)
}

/// ¿Cabe el jugador (AABB 0.6×1.8 con los pies en `pos`) sin intersectar
/// bloques sólidos? (desmontaje de vagoneta en un hueco libre).
fn player_fits_at(world: &World, pos: Vec3) -> bool {
    let eps = 1e-3;
    let x0 = (pos.x - HALF_WIDTH).floor() as i32;
    let x1 = (pos.x + HALF_WIDTH).floor() as i32;
    let y0 = pos.y.floor() as i32;
    let y1 = (pos.y + HEIGHT).floor() as i32;
    let z0 = (pos.z - HALF_WIDTH).floor() as i32;
    let z1 = (pos.z + HALF_WIDTH).floor() as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            for z in z0..=z1 {
                // El jugador encaja si ningún borde de celda lo cruza con
                // un sólido (mismo criterio que block_intersects_player).
                let cx0 = x as f32;
                let cy0 = y as f32;
                let cz0 = z as f32;
                if pos.x + HALF_WIDTH - eps > cx0
                    && pos.x - HALF_WIDTH + eps < cx0 + 1.0
                    && pos.y + HEIGHT - eps > cy0
                    && pos.y + eps < cy0 + 1.0
                    && pos.z + HALF_WIDTH - eps > cz0
                    && pos.z - HALF_WIDTH + eps < cz0 + 1.0
                    && blocks::is_solid(world.get(x, y, z))
                {
                    return false;
                }
            }
        }
    }
    true
}

/// Fase 12B/12C (wiki Minecart/Minecart with Furnace/Minecart with
/// Chest): golpear una vagoneta la RECOGE como ítems. La vagoneta con
/// horno suelta la vagoneta NORMAL y el HORNO (el combustible se
/// pierde; wiki Minecart with Furnace: "Breaking a Minecart with Furnace
/// gives a plain cart and the furnace back (but any fuel inside will be
/// lost)"). La vagoneta con cofre suelta TODO su contenido + una
/// vagoneta normal + un bloque de cofre (wiki Minecart with Chest:
/// "Breaking a Storage Minecart will cause everything inside to be
/// dumped out as well as a Minecart and Chest block"). En creativo
/// también se suelta como ítem (fiel a 1.0: los raíles/vagonetas se
/// recogen golpeándolas).
pub fn grab_cart(boot: &mut Boot, cid: u32) {
    let (kind, pos, contents) = match boot.carts.get(cid) {
        Some(c) => (
            c.kind,
            c.pos + vec3(0.0, 0.35, 0.0),
            if c.kind == CartKind::Chest {
                Some(c.chest_slots)
            } else {
                None
            },
        ),
        None => return,
    };
    if boot.carts.remove(cid).is_some() {
        if boot.player.riding_cart == Some(cid) {
            boot.player.riding_cart = None;
        }
        // Si la GUI de su cofre estaba abierta, se cierra (defensivo:
        // con la GUI abierta el mundo está congelado).
        if boot.open_chest == Some(crate::chest::ChestOpen::Cart(cid)) {
            boot.open_chest = None;
        }
        match kind {
            CartKind::Empty => boot.drops.spawn(pos, items::MINECART, 1),
            CartKind::Furnace => {
                boot.drops.spawn(pos, items::MINECART, 1);
                boot.drops.spawn(pos, blocks::FURNACE as u16, 1);
            }
            CartKind::Chest => {
                if let Some(slots) = contents {
                    crate::chest::drop_contents(&mut boot.drops, pos, &slots);
                }
                boot.drops.spawn(pos, items::MINECART, 1);
                boot.drops.spawn(pos, blocks::CHEST as u16, 1);
            }
        }
    }
}

/// Baja al jugador de su vagoneta (tecla de agacharse/Ctrl como en
/// Minecraft, o clic derecho sobre la vagoneta). Busca un hueco libre:
/// primero a un lado de la vagoneta, luego encima y, si no hay más
/// remedio, en la misma celda. Devuelve true si estaba montado.
pub fn dismount_cart(boot: &mut Boot) -> bool {
    let Some(cid) = boot.player.riding_cart else {
        return false;
    };
    if let Some(i) = boot.carts.find(cid) {
        let cpos = boot.carts.carts[i].pos;
        boot.carts.carts[i].rider = false;
        for cand in [
            cpos + vec3(1.0, 0.0, 0.0),
            cpos + vec3(-1.0, 0.0, 0.0),
            cpos + vec3(0.0, 0.0, 1.0),
            cpos + vec3(0.0, 0.0, -1.0),
            cpos + vec3(0.0, 1.0, 0.0),
            cpos,
        ] {
            if player_fits_at(&boot.world, cand) {
                boot.player.pos = cand;
                break;
            }
        }
    }
    boot.player.riding_cart = None;
    boot.player.vel = vec3(0.0, 0.0, 0.0);
    boot.player.fall_distance = 0.0;
    boot.player.sneaking = false;
    true
}

/// Fase 12B/12C (wiki Minecart/Minecart with Furnace/Minecart with
/// Chest): interacción con clic derecho sobre vagonetas. Un jugador
/// MONTADO se desmonta con la tecla de agacharse (Ctrl; véase
/// [`dismount_cart`]) o con otro clic derecho; a pie, el clic monta la
/// vagoneta; con CARBÓN en la mano sobre una vagoneta con horno se echa
/// combustible (1 carbón ≈ 4 minutos) y la marcha se orienta hacia la
/// dirección horizontal hacia la que mira el jugador (wiki Minecart with
/// Furnace: "you want to face the direction you want it to travel"); la
/// vagoneta con cofre abre su GUI de 27 ranuras y NO se puede montar
/// (wiki Minecart with Chest: "they cannot be ridden in"). `hit` es el
/// raycast de bloques del frame: la vagoneta debe estar MÁS CERCA que el
/// bloque para tener prioridad. Devuelve true si el clic se consumió.
fn try_cart_interact(boot: &mut Boot, hit: Option<RayHit>) -> bool {
    // ¿Montando? Otro clic derecho = desmontar.
    if boot.player.riding_cart.is_some() {
        dismount_cart(boot);
        return true;
    }
    let Some((cid, cdist)) = aimed_cart(&boot) else {
        return false;
    };
    // Prioridad: la vagoneta debe estar más cerca que el bloque apuntado.
    if let Some(h) = hit {
        let c = vec3(
            h.block.x as f32 + 0.5,
            h.block.y as f32 + 0.5,
            h.block.z as f32 + 0.5,
        );
        if (c - boot.player.eye_pos()).length() <= cdist {
            return false;
        }
    }
    let Some(kind) = boot.carts.get(cid).map(|c| c.kind) else {
        return false;
    };
    let sel_item = boot.inventory.selected(boot.slot).item;
    // Vagoneta con horno + carbón en la mano: echar combustible y
    // orientar la marcha. (El carbón vegetal de la wiki no existe en
    // este clon: solo Carbón.)
    if kind == CartKind::Furnace && sel_item == items::COAL {
        if let Some(i) = boot.carts.find(cid) {
            boot.carts.carts[i].fuel =
                boot.carts.carts[i].fuel.saturating_add(FUEL_TICKS_PER_COAL);
            let yaw = boot.player.yaw;
            let fx = yaw.sin();
            let fz = -yaw.cos();
            let dir = if fx.abs() > fz.abs() {
                if fx > 0.0 {
                    0
                } else {
                    1
                }
            } else if fz > 0.0 {
                2
            } else {
                3
            };
            boot.carts.carts[i].heading = crate::minecarts::move_heading(dir, 0);
        }
        boot.inventory.remove(boot.slot, 1);
        return true;
    }
    // Vagoneta con cofre (Fase 12C; wiki Minecart with Chest): NO se
    // puede montar ("they cannot be ridden in"); el clic derecho abre
    // la GUI de 27 ranuras ("right click it ... an interface the same
    // as a Chest's"), sea cual sea el ítem en la mano.
    if kind == CartKind::Chest {
        boot.open_chest = Some(crate::chest::ChestOpen::Cart(cid));
        boot.screen = menu::Screen::Chest;
        return true;
    }
    // Montar (wiki Minecart: "ridden by right-clicking them").
    if let Some(i) = boot.carts.find(cid) {
        boot.carts.carts[i].rider = true;
        boot.player.riding_cart = Some(cid);
    }
    true
}

/// Fase 12B (wiki Rail/Minecart): colocar una vagoneta sobre un raíl.
/// La vagoneta aparece en la celda de raíl apuntada: si el bloque clicado
/// ES un raíl, se usa esa celda; si no, la celda adyacente a la cara
/// clicada (wiki: las vagonetas se colocan "on a track"). En creativo son
/// infinitas; en supervivencia se consume 1 del inventario. Devuelve true
/// si se colocó.
fn try_place_cart(boot: &mut Boot, hit: RayHit, item: u16) -> bool {
    let kind = if item == items::MINECART {
        CartKind::Empty
    } else if item == items::MINECART_FURNACE {
        CartKind::Furnace
    } else if item == items::MINECART_CHEST {
        CartKind::Chest
    } else {
        return false;
    };
    let creative = boot.player.mode == GameMode::Creative;
    if !creative {
        let sel = boot.inventory.selected(boot.slot);
        if sel.is_empty() || sel.item != item {
            return false;
        }
    }
    let clicked = (hit.block.x, hit.block.y, hit.block.z);
    let target = if blocks::is_rail(boot.world.get(clicked.0, clicked.1, clicked.2)) {
        clicked
    } else {
        (hit.adjacent.x, hit.adjacent.y, hit.adjacent.z)
    };
    // La celda destino debe contener un raíl y estar libre de vagonetas.
    if !blocks::is_rail(boot.world.get(target.0, target.1, target.2)) {
        return false;
    }
    if boot.carts.carts.iter().any(|c| c.cell == target) {
        return false;
    }
    boot.carts.spawn(target, kind);
    if !creative {
        boot.inventory.remove(boot.slot, 1);
    }
    true
}

/// Fase 12B: la posición del jugador montado sigue a su vagoneta (la
/// física la corre `tick_carts` a 20 Hz; wiki Minecart: el jugador no se
/// mueve por sus propios medios mientras va dentro). Si la vagoneta
/// desaparece (rotura), desmonta donde esté.
fn sync_rider(boot: &mut Boot) {
    let Some(cid) = boot.player.riding_cart else {
        return;
    };
    match boot.carts.find(cid) {
        Some(i) => {
            let cpos = boot.carts.carts[i].pos;
            boot.player.pos = cpos;
            boot.player.vel = vec3(0.0, 0.0, 0.0);
            boot.player.on_ground = true;
            boot.player.fall_distance = 0.0;
        }
        None => {
            boot.player.riding_cart = None;
        }
    }
}

/// Fase 12B (wiki Minecart): caminar contra una vagoneta la empuja con
/// un impulso proporcional a la componente de la velocidad del jugador a
/// lo largo del heading de la vagoneta ("It is possible to push the
/// minecart yourself and then jump in").
fn push_carts(boot: &mut Boot, dt: f32) {
    if boot.player.riding_cart.is_some() {
        return;
    }
    let ppos = boot.player.pos;
    let pvel = boot.player.vel;
    let ids: Vec<u32> = boot
        .carts
        .carts
        .iter()
        .filter(|c| c.dim == boot.dim)
        .map(|c| c.id)
        .collect();
    for cid in ids {
        let Some(i) = boot.carts.find(cid) else {
            continue;
        };
        let c = &boot.carts.carts[i];
        // Solapamiento AABB: jugador (0.6×1.8) vs vagoneta.
        let overlap = ppos.x + HALF_WIDTH > c.pos.x - CART_HALF
            && ppos.x - HALF_WIDTH < c.pos.x + CART_HALF
            && ppos.z + HALF_WIDTH > c.pos.z - CART_HALF
            && ppos.z - HALF_WIDTH < c.pos.z + CART_HALF
            && ppos.y + HEIGHT > c.pos.y
            && ppos.y < c.pos.y + CART_HEIGHT;
        if overlap {
            let push = pvel.x * c.heading.x + pvel.z * c.heading.z;
            if push.abs() > 0.5 {
                boot.carts.push(cid, push, dt);
            }
        }
    }
}

/// Retardo de recogida de un objeto lanzado con Q (0,5 s): evita que el
/// propio jugador lo recupere al instante.
pub const THROW_DROP_PICKUP_DELAY: f32 = 0.5;

/// Posición a 2 celdas de distancia en la dirección cardinal dominante de
/// la mirada: queda fuera del radio de recogida por contacto (3×3 celdas)
/// para poder soltar objetos aunque el inventario esté lleno.
fn throw_drop_pos(player: &Player) -> Vec3 {
    let f = player.horizontal_forward();
    let (mut dx, mut dz) = if f.x.abs() >= f.z.abs() {
        (if f.x >= 0.0 { 2 } else { -2 }, 0)
    } else {
        (0, if f.z >= 0.0 { 2 } else { -2 })
    };
    let px = player.pos.x.floor() as i32;
    let pz = player.pos.z.floor() as i32;
    let wx = crate::world::WORLD_SIZE_X as i32;
    let wz = crate::world::WORLD_SIZE_Z as i32;
    if px + dx < 0 || px + dx >= wx {
        dx = if px < wx / 2 { 2 } else { -2 };
    }
    if pz + dz < 0 || pz + dz >= wz {
        dz = if pz < wz / 2 { 2 } else { -2 };
    }
    vec3(
        px as f32 + dx as f32 + 0.5,
        player.eye_pos().y - 0.35,
        pz as f32 + dz as f32 + 0.5,
    )
}

/// Suelta con Q uno o toda la pila de la ranura seleccionada (conservando
/// durabilidad y encantamientos) como drop delante del jugador. Devuelve
/// true si había algo que soltar. En multijugador pasa por la cola de
/// altas del servidor como cualquier drop local.
pub fn drop_selected_item(boot: &mut Boot, whole_stack: bool) -> bool {
    if boot.player.dead {
        return false;
    }
    let slot = boot.slot.min(crate::inventory::SLOTS - 1);
    let s = boot.inventory.get(slot);
    if s.is_empty() || s.item == 0 || s.count == 0 {
        return false;
    }
    let want = if whole_stack { s.count } else { 1 };
    let removed = boot.inventory.remove(slot, want);
    if removed == 0 {
        return false;
    }
    let pos = throw_drop_pos(&boot.player);
    boot.drops.spawn_full_delayed(
        pos,
        s.item,
        removed,
        s.dur,
        s.ench,
        THROW_DROP_PICKUP_DELAY,
    );
    true
}

/// Devuelve la pila del cursor al inventario; lo que no cupo se tira al
/// suelo como drop junto al jugador (como haría el juego al soltar la pila).
fn return_cursor_to_world(boot: &mut Boot) {
    let cursor_item = boot.inventory.cursor.item;
    let cursor_dur = boot.inventory.cursor.dur;
    let left = boot.inventory.return_cursor();
    if left > 0 {
        let p = boot.player.pos;
        boot.drops.spawn_with_dur(
            vec3(p.x, p.y + 1.0, p.z),
            cursor_item,
            left,
            cursor_dur,
        );
    }
}

/// Cierra la mesa de trabajo (Fase 5): el contenido de la rejilla se suelta
/// como drops junto al jugador. Comportamiento de Java 1.0 (la wiki confirma
/// que devolver la rejilla al inventario llegó en 1.12: "Closing the
/// crafting interface now returns the items from the crafting grid to the
/// inventory"). Los drops cercanos los recoge el jugador al instante.
pub fn close_crafting_screen(boot: &mut Boot) {
    let p = boot.player.pos;
    for s in boot.craft_grid.iter_mut() {
        if !s.is_empty() {
            // spawn_with_dur: si la rejilla contiene una herramienta
            // (Fase 6), el drop conserva su durabilidad.
            boot.drops.spawn_with_dur(
                vec3(p.x, p.y + 1.0, p.z),
                s.item,
                s.count,
                s.dur,
            );
            *s = Slot::EMPTY;
        }
    }
}

/// Comer (Fase 9; wiki Food § Eating): clic derecho con comida en la mano.
/// Compartido por el ratón físico, el modo IA (`eat`) y el autotest.
///
/// Wiki "Eating while at full hunger": en supervivencia NO se puede comer
/// con el hambre llena (20/20); en creativo cualquier comida a cualquier
/// hora. Si el ítem de la ranura seleccionada es comida y se puede comer,
/// se consume 1 unidad y se aplican los valores de wiki (hambre +
/// saturación). Devuelve true si comió (el llamador NO interactúa ni
/// coloca bloque: en Minecraft el uso con comida es comer).
pub fn try_eat(boot: &mut Boot) -> bool {
    if boot.player.dead {
        return false;
    }
    let creative = boot.player.mode == GameMode::Creative;
    let sel = boot.inventory.selected(boot.slot);
    if sel.is_empty() {
        return false;
    }
    if !boot.food.eat(sel.item, creative) {
        return false;
    }
    boot.inventory.remove(boot.slot, 1);
    // Fase 16C (wiki Mushroom_Stew_2011 rev 204916: "Eating the stew
    // ... returns the bowl to the player"): el bowl se DEVUELVE. Con
    // 1 estofado la ranura pasa a Bowl×1; con más, el bowl va al
    // inventario y si este va lleno se suelta a los pies (patrón
    // `try_drink`).
    if sel.item == items::MUSHROOM_STEW {
        if sel.count == 1 {
            if let Some(s) = boot.inventory.slots.get_mut(boot.slot) {
                *s = Slot {
                    item: items::BOWL,
                    count: 1,
                    dur: 0,
                    ench: 0,
                };
            }
        } else {
            let left = boot.inventory.add(items::BOWL, 1);
            if left > 0 {
                let p = boot.player.pos;
                boot.drops.spawn(vec3(p.x, p.y + 1.0, p.z), items::BOWL, left);
            }
        }
    }
    true
}

/// Fase 15B (wiki Potion / Glass Bottle): BEBER la bebida de la ranura
/// seleccionada. La poción se consume (1), su efecto se aplica
/// (REFRESCA — decisión documentada en ROADMAP 15B §5) y se devuelve
/// 1 Glass Bottle ("after drinking, the player is left with an empty
/// glass bottle" — wiki Glass Bottle); si el inventario va lleno, la
/// botella se suelta a los pies (patrón `return_cursor_to_world`).
///
/// La Water Bottle y las bases sin efecto (Awkward/Mundane/Thick) NO
/// se pueden beber (interpretación documentada). En creativo también
/// se puede beber (el veneno no daña: `damage()` es no-op en creativo
/// y el suelo de 1 HP se aplica igual).
///
/// Devuelve true si el clic se consumió por el trago.
pub fn try_drink(boot: &mut Boot) -> bool {
    if boot.player.dead {
        return false;
    }
    let sel = boot.inventory.selected(boot.slot);
    if sel.is_empty() || !crate::potions::is_drinkable(sel.item) {
        return false;
    }
    // Fase 16C (wiki Brewing_2011: Potion of Healing "Restores
    // healthbar|6 per potion. Instant"): la curación es un caso
    // especial — el enum `Effect` es de DURACIÓN, así que el heal
    // instantáneo vive en [`crate::potions::instant_heal`] y se
    // aplica aquí. `effects.drink` es no-op para la curación.
    if let Some(hp) = crate::potions::instant_heal(sel.item) {
        boot.player.heal(hp);
    }
    // Mejora 2 (Harming / Instant Damage): la poción de Daño quita HP al
    // beberse (en creativo `damage` la ignora).
    if let Some(dmg) = crate::potions::instant_damage(sel.item) {
        boot.player.damage(dmg);
    }
    boot.player.effects.drink(sel.item);
    boot.inventory.remove(boot.slot, 1);
    // Devuelve la botella vacía (wiki Glass Bottle).
    let left = boot.inventory.add(items::GLASS_BOTTLE, 1);
    if left > 0 {
        let p = boot.player.pos;
        boot.drops.spawn(vec3(p.x, p.y + 1.0, p.z), items::GLASS_BOTTLE, left);
    }
    true
}

/// Fase 18B (ROADMAP 18B §4; wiki Milk_Bucket_2011 §Usage): «Right
/// clicking with a full bucket of milk will start the eating animation.
/// It doesn't fill up the hunger bar, but will immediately cure the
/// Player of any status changes or cancel the effect of poison and
/// other potion effects».
///
/// Beber leche: `effects.clear()` cancela TODOS los efectos activos
/// (speed/poison/regen/strength — el enum completo vive en
/// `PotionEffects`), el hambre NO cambia y la ranura devuelve un cubo
/// vacío (los cubos no apilan; si el inventario va lleno se suelta a
/// los pies — patrón botella de [`try_drink`]).
///
/// Devuelve true si el clic se consumió por beber.
pub fn try_drink_milk(boot: &mut Boot) -> bool {
    if boot.player.dead {
        return false;
    }
    let sel = boot.inventory.selected(boot.slot);
    if sel.is_empty() || sel.item != items::MILK_BUCKET {
        return false;
    }
    // Cancela TODOS los efectos (wiki: «cure ... any status changes or
    // cancel the effect of poison and other potion effects»).
    boot.player.effects.clear();
    // La leche se bebe; el cubo se queda (no se consume).
    boot.inventory.remove(boot.slot, 1);
    let left = boot.inventory.add(items::BUCKET, 1);
    if left > 0 {
        let p = boot.player.pos;
        boot.drops.spawn(vec3(p.x, p.y + 1.0, p.z), items::BUCKET, left);
    }
    true
}

/// Fase 18B (ROADMAP 18B §5; wiki Cake_2011 + Food_2011): clic derecho
/// sobre un pastel COLOCADO come una porción («Slices are removed each
/// time the cake is used»; «heals {{hungerbar|2}} every use» — tabla
/// Food_2011: por porción hambre +2 / saturación +0.4).
///
/// El pastel NO se come en la mano (wiki: «must be placed on a
/// suitable surface») — por eso [`crate::food::values`] no lo incluye y
/// [`crate::food::FoodState::eat_cake_slice`] aplica los números
/// directamente. La ÚLTIMA porción (1→0) DESTRUYE el bloque sin drops
/// (`drops_for(CAKE)` ya es vacío; aquí ni siquiera se pasa por
/// [`do_break`]) y `world.set(AIR)` borra su variant.
///
/// Variant normalizada: 0 = entero (6 porciones) — cubre pasteles
/// colocados por el comando `set` de la IA, que no pasan por
/// [`do_place`] y por tanto no tienen variant explícita.
///
/// Devuelve true si el clic se consumió por comer.
pub fn try_eat_cake(boot: &mut Boot, h: RayHit) -> bool {
    if boot.player.dead {
        return false;
    }
    let (bx, by, bz) = (h.block.x, h.block.y, h.block.z);
    if !blocks::is_cake(boot.world.get(bx, by, bz)) {
        return false;
    }
    let creative = boot.player.mode == GameMode::Creative;
    if !boot.food.eat_cake_slice(creative) {
        return false;
    }
    // Una porción menos (wiki: «Slices are removed each time the cake
    // is used»). La variant guarda las porciones RESTANTES (6 = entero;
    // 0 = sin variant → se normaliza a 6).
    let v = boot.world.variant_at(bx, by, bz);
    let cur = if v == 0 { 6 } else { v };
    let left = cur.saturating_sub(1);
    if left == 0 {
        // Última porción: el pastel desaparece sin drop (variant se borra
        // sola — AIR no necesita variante).
        boot.world.set(bx, by, bz, blocks::AIR);
    } else {
        boot.world.set_variant(bx, by, bz, left);
    }
    true
}

/// Fase 18B (ROADMAP 18B §2; wiki Cake_2011: «After the cake is
/// crafted, the three milk buckets are replaced with empty buckets»):
/// devuelve 3 cubos vacíos tras fabricar un pastel. Lo llaman la GUI
/// de crafteo (inventory_ui.rs) y el crafteo IA (ai.rs `craft_output`
/// y `craft`) — crafting.rs es puro y no toca inventarios. El desborde
/// se suelta a los pies del jugador (mismo patrón que el bowl del
/// estofado 16C — los cubos NO apilan, hacen falta 3 ranuras).
pub fn cake_return_buckets(inv: &mut Inventory, drops: &mut DropManager, pos: Vec3) {
    let left = inv.add(items::BUCKET, 3);
    if left > 0 {
        drops.spawn(vec3(pos.x, pos.y + 1.0, pos.z), items::BUCKET, left);
    }
}

/// Fase 15B (wiki Glass Bottle): "It is possible to pick up water for
/// potions" — con una Glass Bottle en la mano, el clic derecho sobre
/// AGUA (cualquier nivel: simplificación documentada — la wiki no
/// distingue fuente/flujo para llenar) la convierte en 1 Water
/// Bottle. La botella usada se consume; si el inventario va lleno, la
/// nueva se suelta a los pies.
///
/// Devuelve true si el clic se consumió por el llenado.
pub fn try_fill_bottle(
    world: &mut World,
    player: &mut Player,
    inv: &mut Inventory,
    slot: usize,
    hit: RayHit,
    drops: &mut DropManager,
) -> bool {
    if player.dead {
        return false;
    }
    let sel = inv.selected(slot);
    if sel.is_empty() || sel.item != items::GLASS_BOTTLE {
        return false;
    }
    let id = world.get(hit.block.x, hit.block.y, hit.block.z);
    // Fase 23 (wiki Cauldron_2011): una botella vacía saca una porción
    // de agua del caldero (nivel 1..3). Al vaciarlo, el caldero queda.
    if blocks::is_cauldron(id) {
        let level = world.variant_at(hit.block.x, hit.block.y, hit.block.z).min(3);
        if level == 0 {
            return false;
        }
        world.set_variant(hit.block.x, hit.block.y, hit.block.z, level - 1);
        world.mark_dirty(hit.block.x, hit.block.y, hit.block.z);
        inv.remove(slot, 1);
        let left = inv.add(items::WATER_BOTTLE, 1);
        if left > 0 {
            let p = player.pos;
            drops.spawn(vec3(p.x, p.y + 1.0, p.z), items::WATER_BOTTLE, left);
        }
        return true;
    }
    if !blocks::is_water(id) {
        return false;
    }
    inv.remove(slot, 1);
    let left = inv.add(items::WATER_BOTTLE, 1);
    if left > 0 {
        let p = player.pos;
        drops.spawn(vec3(p.x, p.y + 1.0, p.z), items::WATER_BOTTLE, left);
    }
    true
}

/// Fase 14B: lanza el ítem de la ranura si es lanzable (wiki Ender
/// Pearl / Eye of Ender: "right clicking will throw it").
///
/// - **Ender Pearl**: el teleport al impacto + 5 de daño vive en el
///   tick de proyectiles de [`mobs::MobManager`]. "It does not work in
///   Creative mode" (wiki Ender Pearl) → en creativo el clic no hace
///   nada. Se consume 1 perla.
/// - **Eye of Ender**: la homeización hacia el stronghold "only works
///   in the Overworld" (wiki Eye of Ender, trivia); en otras
///   dimensiones viaja recto y cae como ítem recogible (decisión
///   documentada en el ROADMAP 14B). En creativo se lanza igual pero
///   NO se consume.
///
/// Devuelve true si el clic se consumió por el lanzamiento.
pub fn try_throw_ender_item(boot: &mut Boot) -> bool {
    if boot.player.dead {
        return false;
    }
    let creative = boot.player.mode == GameMode::Creative;
    let sel_item = boot.inventory.selected(boot.slot).item;
    let dir = boot.player.forward();
    let from = boot.player.eye_pos() + dir * 0.5;
    if sel_item == items::ENDER_PEARL {
        if creative {
            return false;
        }
        if guest_online(boot) {
            send_mob_action(
                boot,
                net::NetMobAction::Pearl {
                    from: [from.x, from.y, from.z],
                    dir: [dir.x, dir.y, dir.z],
                },
            );
        } else {
            boot.mobs.spawn_pearl(from, dir);
        }
        boot.inventory.remove(boot.slot, 1);
        return true;
    }
    if sel_item == items::EYE_OF_ENDER {
        if guest_online(boot) {
            send_mob_action(
                boot,
                net::NetMobAction::Eye {
                    from: [from.x, from.y, from.z],
                    dir: [dir.x, dir.y, dir.z],
                },
            );
        } else {
            boot.mobs.spawn_eye(from, dir);
        }
        if !creative {
            boot.inventory.remove(boot.slot, 1);
        }
        return true;
    }
    false
}

/// Fase 16A (wiki Bow 2011): el clic derecho con el Bow seleccionado
/// INICIA la carga y CONSUME el clic — el arco en 1.0 no interactúa
/// con objetos ("Previous to 1.8, bows often failed to interact with
/// objects, but would instead shoot"): ni bloques, ni puertas, ni
/// mobs. Devuelve true si el clic se consumió.
pub fn try_bow_press(boot: &mut Boot) -> bool {
    if boot.inventory.selected(boot.slot).item != items::BOW {
        return false;
    }
    // La pantalla de muerte ya filtra el clic (gate !dead del input),
    // pero se defensiva: muerto no se carga.
    if boot.player.dead {
        return true;
    }
    boot.bow_charging = true;
    boot.player.bow_charge = 0;
    boot.bow_charge_ms = 0;
    true
}

/// Fase 16A (wiki Bow 2011): soltar el clic derecho DISPARA la flecha
/// con la carga acumulada (`ratio = bow_charge / BOW_CHARGE_MAX`).
/// Supervivencia: requiere 1 flecha EN CUALQUIER ranura ("there must
/// be arrows somewhere in the player's inventory; they do not need to
/// be on the action bar") y consume 1 + 1 de durabilidad del arco
/// (385 usos; a 0 se rompe). Creativo: NO requiere ni consume
/// flechas ("bows do not need arrows to fire them in Creative Mode")
/// ni durabilidad. El estado de carga se reinicia SIEMPRE.
pub fn try_bow_release(boot: &mut Boot) {
    if !boot.bow_charging {
        return;
    }
    let charge = boot.player.bow_charge;
    boot.bow_charging = false;
    boot.player.bow_charge = 0;
    boot.bow_charge_ms = 0;
    if boot.player.dead {
        return;
    }
    if boot.inventory.selected(boot.slot).item != items::BOW {
        return;
    }
    let ratio = charge as f32 / crate::mobs::BOW_CHARGE_MAX as f32;
    let creative = boot.player.mode == GameMode::Creative;
    if !creative {
        // Munición: 1 flecha de cualquier ranura; sin ella NO se
        // dispara (documentado en ROADMAP 16A §3).
        if boot.inventory.count_of(items::ARROW) == 0 {
            return;
        }
        boot.inventory.remove_item(items::ARROW, 1);
        // Durabilidad: -1 por disparo. INLINE (no pasa por
        // [`damage_tool`], que también golpearía al atacar con el
        // arco en la mano — en vanilla solo dispara gasta). El Bow
        // NO es encantable (wiki Enchanting 2011: "bows ... not
        // enchantable"), así que Unbreaking no aplica.
        if let Some(s) = boot.inventory.slots.get_mut(boot.slot) {
            if s.item == items::BOW && s.dur > 0 {
                s.dur -= 1;
                if s.dur == 0 {
                    *s = Slot::EMPTY;
                }
            }
        }
    }
    let dir = boot.player.forward();
    let from = boot.player.eye_pos() + dir * 0.5;
    if guest_online(boot) {
        send_mob_action(
            boot,
            net::NetMobAction::Arrow {
                from: [from.x, from.y, from.z],
                dir: [dir.x, dir.y, dir.z],
                ratio,
            },
        );
    } else {
        boot.mobs.spawn_player_arrow(from, dir, ratio);
    }
}

/// Fase 16A (wiki Bow 2011): tickea la carga del arco a 20 ticks de
/// juego por segundo (mismo patrón que los subsistemas) mientras el
/// clic derecho se mantiene. Topa en [`crate::mobs::BOW_CHARGE_MAX`].
/// CANCELA la carga si el jugador muere, la ranura seleccionada deja
/// de ser el Bow o se abre otro menú (pantalla != Playing).
pub fn tick_bow_charge(boot: &mut Boot, dt: f32) -> u32 {
    if !boot.bow_charging {
        return 0;
    }
    let sel_item = boot.inventory.selected(boot.slot).item;
    if boot.player.dead || sel_item != items::BOW || boot.screen != menu::Screen::Playing {
        boot.bow_charging = false;
        boot.player.bow_charge = 0;
        boot.bow_charge_ms = 0;
        return 0;
    }
    boot.bow_charge_ms += (dt.max(0.0) * 1000.0).round() as u32;
    let max_ticks = 20u32;
    let mut applied = 0u32;
    while boot.bow_charge_ms >= crate::furnace::TICK_MS && applied < max_ticks {
        boot.bow_charge_ms -= crate::furnace::TICK_MS;
        applied += 1;
        if boot.player.bow_charge < crate::mobs::BOW_CHARGE_MAX {
            boot.player.bow_charge += 1;
        }
    }
    if applied == max_ticks {
        boot.bow_charge_ms = 0;
    }
    applied
}

/// Fase 15C (wiki Splash Potion: "may be thrown as a weapon"): con una
/// SPLASH en la ranura seleccionada el clic derecho la LANZA (NO se
/// bebe — [`try_drink`] solo cubre las bebibles; `potions::
/// splash_info` las excluye). Se consume 1 en supervivencia, NO en
/// creativo (mismo patrón que el Eye of Ender, documentado). El
/// proyectil estalla al impactar (`mobs::MobManager::splash_burst`).
pub fn try_throw_splash(boot: &mut Boot) -> bool {
    if boot.player.dead {
        return false;
    }
    let sel_item = boot.inventory.selected(boot.slot).item;
    if !items::is_splash_potion(sel_item) {
        return false;
    }
    let creative = boot.player.mode == GameMode::Creative;
    let dir = boot.player.forward();
    let from = boot.player.eye_pos() + dir * 0.5;
    if guest_online(boot) {
        send_mob_action(
            boot,
            net::NetMobAction::Splash {
                from: [from.x, from.y, from.z],
                dir: [dir.x, dir.y, dir.z],
                item: sel_item,
            },
        );
    } else {
        boot.mobs.spawn_splash(from, dir, sel_item);
    }
    if !creative {
        boot.inventory.remove(boot.slot, 1);
    }
    true
}

/// Fase 16F (wiki Snowball_2011 rev 207838): con una SNOWBALL en la
/// ranura seleccionada el clic derecho la LANZA ("can be thrown by
/// right-clicking"). Se consume 1 en supervivencia, NO en creativo
/// (mismo patrón que la Splash Potion / Eye of Ender, documentado).
/// El proyectil impacta en mobs (daño a Blaze/Ender Dragon +
/// knockback; [`crate::mobs::MobManager::tick`]) o en bloques
/// (despawn sin drop).
pub fn try_throw_snowball(boot: &mut Boot) -> bool {
    if boot.player.dead {
        return false;
    }
    let sel_item = boot.inventory.selected(boot.slot).item;
    if sel_item != items::SNOWBALL {
        return false;
    }
    let creative = boot.player.mode == GameMode::Creative;
    let dir = boot.player.forward();
    let from = boot.player.eye_pos() + dir * 0.5;
    if guest_online(boot) {
        send_mob_action(
            boot,
            net::NetMobAction::Snowball {
                from: [from.x, from.y, from.z],
                dir: [dir.x, dir.y, dir.z],
            },
        );
    } else {
        boot.mobs.spawn_snowball(from, dir);
    }
    if !creative {
        boot.inventory.remove(boot.slot, 1);
    }
    true
}

/// Fase 13A (wiki Flint and Steel, data=259): con Flint and Steel en la
/// mano, el clic derecho coloca FUEGO en la celda de aire adyacente:
/// "When used with right-click on top of a solid, fully opaque block or
/// on the sides of a flammable block, flint and steel places fire in the
/// air block directly adjacent to the surface on which it is used".
///
/// - Cara SUPERIOR de un bloque sólido Y opaco -> fuego encima.
/// - LADO de un bloque INFLAMABLE (wiki Fire: Wood/Logs/Leaves/Wool…)
///   -> fuego al lado.
/// - La cara se deduce de la celda `adjacent` del raycast (la de aire
///   por la que llegó el rayo).
///
/// Durabilidad (wiki Flint and Steel: "When right-clicked to place
/// fire, a point of durability is drained WHETHER OR NOT the surface it
/// is used on is correct for the placement of fire"): TODO clic derecho
/// gasta 1 uso (65 en total; al llegar a 0 el ítem se rompe), aunque no
/// se pueda colocar fuego. En creativo no se gasta. (Rotura con clic
/// izquierdo: SIN desgaste — "it is not a block-breaking tool".)
///
/// Devuelve true si el clic se consumió por el ítem (SIEMPRE que lo
/// haya: en 1.0 el clic derecho con Flint and Steel no interactúa con
/// el bloque ni coloca bloques, aunque no hubiese fuego).
/// Compartido por el ratón físico y el modo IA (`interact`).
pub fn use_flint_and_steel(
    world: &mut World,
    inv: &mut Inventory,
    slot: usize,
    hit: RayHit,
    creative: bool,
    // Fase 14A (wiki The End): "Nether portals will not activate in
    // the End" — la ignición de portales del Nether está vetada allí
    // (el fuego SÍ se coloca: la wiki 2011 no veta el fuego en el End).
    dim: Dim,
) -> bool {
    if inv.selected(slot).item != items::FLINT_AND_STEEL {
        return false;
    }
    let (bx, by, bz) = (hit.block.x, hit.block.y, hit.block.z);
    let (ax, ay, az) = (hit.adjacent.x, hit.adjacent.y, hit.adjacent.z);
    let id = world.get(bx, by, bz);
    // Fase 23 (wiki TNT): mechero sobre TNT la enciende sin colocar fuego.
    if blocks::is_tnt(id) {
        world.set(bx, by, bz, blocks::AIR);
        world.prime_tnt(
            bx as f32 + 0.5,
            by as f32 + 0.5,
            bz as f32 + 0.5,
            TNT_FUSE_TICKS,
        );
        if !creative {
            damage_tool(inv, slot, 1.0);
        }
        return true;
    }
    // Fase 13B (wiki Nether Portal): "the player then sets the space
    // inside the frame on fire, using a Flint and Steel ... This
    // creates 6 portal blocks inside the frame". FAS sobre obsidiana
    // que pertenezca a un marco 4×5 válido (esquinas opcionales)
    // ENCIENDE el portal: el interior 2×3 se rellena con NETHER_PORTAL
    // y el clic se consume (si enciende, NO se coloca fuego — la
    // obsidiana no es inflamable de todos modos). La durabilidad se
    // gasta IGUAL (wiki FAS: todo clic derecho gasta 1 uso).
    if id == blocks::OBSIDIAN
        && dim != Dim::End
        && crate::portal::try_ignite(world, bx, by, bz)
    {
        if !creative {
            // El FAS no es encantable: roll irrelevante (nunca hay
            // Unbreaking que procs).
            damage_tool(inv, slot, 1.0);
        }
        return true;
    }
    // Cara golpeada: la celda `adjacent` está sobre (+y), debajo (−y) o
    // al lado (igual y) del bloque apuntado.
    let face_top = ay > by;
    let face_side = ay == by;
    let target = if face_top && blocks::is_solid(id) && blocks::is_opaque(id) {
        Some((ax, ay, az))
    } else if face_side && blocks::flammable(id) {
        Some((ax, ay, az))
    } else {
        None
    };
    if let Some((tx, ty, tz)) = target {
        if world.get(tx, ty, tz) == blocks::AIR {
            world.set(tx, ty, tz, blocks::FIRE);
        }
    }
    // Wiki: el uso se GASTA TANTO si se coloca fuego como si no
    // ("whether or not the surface ... is correct").
    if !creative {
        damage_tool(inv, slot, 1.0); // FAS no encantable: roll irrelevante.
    }
    true
}

/// Uso del cubo (Fase 11; wiki Bucket): clic derecho sobre una FUENTE de
/// agua o lava la RECOGE ("only water spring/source blocks can be
/// collected, not shallow, running fluids") — la fuente NUNCA se consume
/// (las fuentes son infinitas) y el cubo se llena. Con un cubo lleno se
/// coloca una FUENTE en la celda vacía adyacente a la cara apuntada.
///
/// Efectos secundarios (wiki Water/Bucket/Fire):
/// - Recoger agua con los ojos bajo el agua recarga el aire (el truco de
///   la "bolsa de aire": "an air pocket can be created by scooping water
///   while submerged").
/// - Colocar agua mientras se arde apaga el fuego.
///
/// Economía (wiki Game mode): en creativo el cubo no se consume (la ranura
/// queda igual); en supervivencia el cubo lleno se convierte en vacío al
/// vaciarlo. Compartido por el ratón físico y el modo IA (`interact`).
/// Devuelve true si el clic se consumió.
pub fn use_bucket(
    world: &mut World,
    player: &mut Player,
    inv: &mut Inventory,
    slot: usize,
    hit: RayHit,
    // Fase 13C/14A (wiki The Nether): la dimensión del jugador. El agua
    // no puede existir en el Nether (en el End SÍ: la wiki 2011 solo
    // veta el Nether).
    dim: Dim,
) -> bool {
    if player.dead {
        return false;
    }
    let creative = player.mode == GameMode::Creative;
    let sel = inv.selected(slot).item;
    let (bx, by, bz) = (hit.block.x, hit.block.y, hit.block.z);
    let id = world.get(bx, by, bz);

    if sel == items::BUCKET {
        // Recoger: SOLO fuentes (nivel 0); el flujo no se recoge.
        if !blocks::is_fluid(id) || blocks::fluid_level(id) != 0 {
            return false;
        }
        let water = blocks::is_water(id);
        let filled = if water {
            items::WATER_BUCKET
        } else {
            items::LAVA_BUCKET
        };
        if !creative {
            inv.slots[slot] = Slot::of(filled, 1);
        }
        // Bolsa de aire (wiki Water): recoger agua bajo el agua recarga.
        if water && player.eye_in_water(world) {
            player.air = crate::player::MAX_AIR;
        }
        return true;
    }

    // Fase 13C (wiki The Nether): "Using Water Buckets will only cause
    // the Water to sizzle and leave smoke." — el agua NO puede colocarse
    // en el Nether: evapora con siseo (en supervivencia el cubo se vacía).
    // Este clon no tiene sistema de partículas: el humo se omite
    // (simplificación documentada). La lava SÍ se puede colocar (fluido
    // nativeño del Nether).
    if dim == Dim::Nether && sel == items::WATER_BUCKET {
        if !creative {
            inv.slots[slot] = Slot::of(items::BUCKET, 1);
        }
        return true;
    }
    // Fase 23 (wiki Cauldron_2011): un cubo de agua llena un caldero
    // vacío (almacena 3 botellas). En el Nether ya salió arriba por la
    // evaporación.
    if sel == items::WATER_BUCKET
        && blocks::is_cauldron(id)
        && world.variant_at(bx, by, bz) == 0
    {
        world.set_variant(bx, by, bz, 3);
        world.mark_dirty(bx, by, bz);
        if !creative {
            inv.slots[slot] = Slot::of(items::BUCKET, 1);
        }
        return true;
    }
    // Cubo lleno: colocar una fuente en la celda vacía adyacente. (No se
    // comprueba intersección con el jugador: el agua no es sólida y en la
    // lava se puede caer dentro — wiki Lava.)
    let fluid = if sel == items::WATER_BUCKET {
        Some(blocks::water_id(0))
    } else if sel == items::LAVA_BUCKET {
        Some(blocks::lava_id(0))
    } else {
        None
    };
    let fluid = match fluid {
        Some(f) => f,
        None => return false,
    };
    let (px, py, pz) = (hit.adjacent.x, hit.adjacent.y, hit.adjacent.z);
    if world.get(px, py, pz) != blocks::AIR {
        return false;
    }
    world.set(px, py, pz, fluid);
    // Colocar agua ardiendo apaga el fuego (wiki Fire).
    if sel == items::WATER_BUCKET && player.burning > 0.0 {
        player.extinguish();
    }
    if !creative {
        // Supervivencia: el cubo lleno se convierte en vacío.
        inv.slots[slot] = Slot::of(items::BUCKET, 1);
    }
    true
}

/// Fase 14C (wiki Dragon Egg): el clic derecho sobre el huevo
/// teletransporta al jugador. Volumen: 31×31×11 centrado en el huevo
/// (dx, dz ∈ −15..15; dy ∈ −5..5 — diseño congelado del ROADMAP). Se
/// intentan hasta 24 posiciones candidate; cada una aterriza en el
/// PRIMER sólido bajo el punto candidato (pies encima). Sin suelo
/// sólido bajo la columna, o con la celda de pies/cabeza ocupada:
/// esa posición no vale. Sentadura instantánea: vel a 0, `on_ground`
/// y `fall_distance` a 0 (SIN daño de caída — los clones no tienen
/// física de bloque cayendo; simplificación documentada). Si ningún
/// intento vale: NO se teletransporta (el jugador se queda donde
/// está).
fn dragon_egg_teleport(world: &World, player: &mut Player, ex: i32, ey: i32, ez: i32) {
    for _ in 0..24 {
        // gen_range de quad_rand: [low, high) truncado → −15..15 y
        // −5..5 inclusivos.
        let dx = macroquad::rand::gen_range(-15i32, 16i32);
        let dy = macroquad::rand::gen_range(-5i32, 6i32);
        let dz = macroquad::rand::gen_range(-15i32, 16i32);
        let cx = ex + dx;
        let cz = ez + dz;
        if cx < 1
            || cz < 1
            || cx >= world::WORLD_SIZE_X as i32 - 1
            || cz >= world::WORLD_SIZE_Z as i32 - 1
        {
            continue;
        }
        // Aterrizaje: primer sólido bajo (ey+dy) en la columna.
        let mut gy = -1i32;
        for y in (0..=(ey + dy)).rev() {
            if blocks::is_solid(world.get(cx, y, cz)) {
                gy = y;
                break;
            }
        }
        if gy < 0 {
            continue; // sin suelo sólido: no hay teletransporte.
        }
        let fy = gy + 1;
        // Espacio de aterrizaje libre (pies + cabeza).
        if blocks::is_solid(world.get(cx, fy, cz)) || blocks::is_solid(world.get(cx, fy + 1, cz)) {
            continue;
        }
        player.pos = vec3(cx as f32 + 0.5, fy as f32, cz as f32 + 0.5);
        player.vel = vec3(0.0, 0.0, 0.0);
        player.on_ground = true;
        player.fall_distance = 0.0; // sentadura instantánea.
        println!(
            "[end] el Dragon Egg teletransporta al jugador a ({}, {}, {})",
            cx, fy, cz
        );
        return;
    }
    // Ningún candidato válido: el jugador NO se teletransporta.
}

/// Interacción con el bloque apuntado (clic derecho; wiki use/interact).
/// Fase 5: la Crafting Table abre su rejilla 3x3. Fase 7: el Furnace abre
/// su GUI (se registra la posición en `open_furnace`). Fase 8 (wiki Bed):
/// la Bed permite DORMIR solo con hora de noche (ticks 12542..=23459); al
/// dormir el ciclo avanza al alba (tick 0) y el punto de reaparición pasa
/// a ser la cama. En ambos casos interactivos se devuelve true (el
/// llamador NO coloca bloque). El resto de bloques no son interactivos
/// todavía (devuelve false).
/// Fase 14A (wiki Eye of Ender): inserta el ojo en el marco clicado.
/// El ojo pasa a formar parte del bloque (END_PORTAL_FRAME_EYE —
/// "la persistencia es gratis", mismo patrón que puertas y palancas:
/// el estado del ojo es PROGRESO del jugador y DEBE persistir). En
/// creativo el ojo no se consume (mismo trato que colocar bloques).
/// Tras insertar, se comprueba si el anillo 4×4 que contiene el marco
/// está completo (12/12 ojos): si lo está, el portal se ACTIVIZA y el
/// interior 2×2 se convierte en End Portal (wiki End Portal: "up to a
/// dozen Eyes will be needed to activate" it; la wiki 2011 no fija si
/// los ojos se consumen al activar — aquí el ojo ya vive en el
/// bloque).
fn insert_eye_of_ender(
    world: &mut World,
    inv: &mut Inventory,
    slot: usize,
    creative: bool,
    fx: i32,
    fy: i32,
    fz: i32,
) {
    world.set(fx, fy, fz, blocks::END_PORTAL_FRAME_EYE);
    if !creative {
        inv.remove(slot, 1);
    }
    // ¿Anillo completo? El marco clicado pertenece como máximo a 4
    // anillos 4×4 candidatos (offsets 0..3 en cada eje); se prueba
    // cada uno cuyo perímetro contenga el marco.
    for ox in (fx - 3)..=fx {
        for oz in (fz - 3)..=fz {
            let ax = fx - ox;
            let az = fz - oz;
            if !(ax == 0 || ax == 3 || az == 0 || az == 3) {
                continue; // el marco no es del perímetro de este anillo.
            }
            let mut complete = true;
            for dz in 0..4i32 {
                for dx in 0..4 {
                    let edge = dx == 0 || dx == 3 || dz == 0 || dz == 3;
                    if edge && !blocks::frame_has_eye(world.get(ox + dx, fy, oz + dz)) {
                        complete = false;
                        break;
                    }
                }
                if !complete {
                    break;
                }
            }
            if complete {
                // ¡Activado! El interior 2×2 se convierte en End Portal.
                for dz in 1..=2i32 {
                    for dx in 1..=2 {
                        world.set(ox + dx, fy, oz + dz, blocks::END_PORTAL);
                    }
                }
                return;
            }
        }
    }
}

pub fn try_interact(
    world: &mut World,
    hit: RayHit,
    screen: &mut menu::Screen,
    open_furnace: &mut Option<(i32, i32, i32)>,
    open_chest: &mut Option<crate::chest::ChestOpen>,
    // Fase 15A (wiki Enchanting): posición de la mesa de encantamiento
    // abierta (la GUI la gestiona inventory_ui; el ítem de la ranura no
    // vive aquí — vive en Boot.ench_item).
    open_enchant: &mut Option<(i32, i32, i32)>,
    // Fase 15B (wiki Brewing Stand): posición de la mesa de brewing
    // abierta (el contenido de sus ranuras vive en Boot.brewing).
    open_brewing: &mut Option<(i32, i32, i32)>,
    // Fase 17B (wiki Jukebox): registro de jukeboxes del mundo — el
    // clic derecho inserta/eyecta discos (reproducción silenciosa).
    jukeboxes: &mut crate::jukebox::JukeboxRegistry,
    time: &mut TimeState,
    spawn: &mut Vec3,
    // Fase 14A (wiki Eye of Ender): el inventario y la ranura
    // seleccionada para INSERTAR el ojo de Ender en un End Portal
    // Frame; `creative` marca si el ítem se consume o no.
    inv: &mut Inventory,
    slot: usize,
    creative: bool,
    // Fase 14B (wiki Bed): la cama EXPLOTA en el Nether y el End —
    // la explosión vive en el gestor de mobs.
    mobs: &mut mobs::MobManager,
    drops: &mut DropManager,
    player: &mut Player,
) -> bool {
    if *screen != menu::Screen::Playing {
        return false;
    }
    let id = world.get(hit.block.x, hit.block.y, hit.block.z);
    // Fase 14A (wiki Eye of Ender / Technical blocks § End Portal
    // Frame): clic derecho sobre un marco SIN ojo con el Eye of Ender
    // en la ranura lo inserta ("inserts them to the top of the
    // blocks"). El ojo vive en el ID del bloque (END_PORTAL_FRAME_EYE
    // — "la persistencia es gratis", mismo patrón que puertas y
    // palancas). Con los 12 ojos del anillo, el portal se ACTIVIZA:
    // el interior 2×2 se convierte en End Portal.
    if blocks::is_end_portal_frame(id)
        && !blocks::frame_has_eye(id)
        && inv.selected(slot).item == items::EYE_OF_ENDER
    {
        insert_eye_of_ender(world, inv, slot, creative, hit.block.x, hit.block.y, hit.block.z);
        return true;
    }
    if id == blocks::CRAFTING_TABLE {
        *screen = menu::Screen::CraftingTable;
        return true;
    }
    if id == blocks::FURNACE {
        *open_furnace = Some((hit.block.x, hit.block.y, hit.block.z));
        *screen = menu::Screen::Furnace;
        return true;
    }
    if id == blocks::ENCHANTMENT_TABLE {
        // Fase 15A (wiki Enchanting): clic derecho → GUI de la mesa.
        // La posición se guarda para contar las estanterías válidas
        // alrededor (enchant::count_bookshelves) al generar opciones.
        *open_enchant = Some((hit.block.x, hit.block.y, hit.block.z));
        *screen = menu::Screen::EnchantingTable;
        return true;
    }
    if id == blocks::BREWING_STAND {
        // Fase 15B (wiki Brewing Stand): "When right-clicked, the
        // brewing stand interface shows" — GUI de 1 reactivo + 3
        // botellas. El contenido de las ranuras vive en Boot.brewing
        // (registro persistente por posición, patrón horno).
        *open_brewing = Some((hit.block.x, hit.block.y, hit.block.z));
        *screen = menu::Screen::BrewingStand;
        return true;
    }
    if id == blocks::CHEST {
        // Fase 12C (wiki Chest): clic derecho abre la GUI de 27 ranuras.
        *open_chest = Some(crate::chest::ChestOpen::Block((
            hit.block.x,
            hit.block.y,
            hit.block.z,
        )));
        *screen = menu::Screen::Chest;
        return true;
    }
    if id == blocks::BED {
        // Fase 14B (wiki Bed: "Beds placed in the Nether will explode
        // when the player tries to sleep" ... "Placing a bed in The End
        // and sleeping in it will explode as well"): en el Nether y el
        // End el clic derecho sobre la cama la HACE EXPLOTAR (la cama
        // se suelta como ítem — wiki — y la explosión usa
        // BED_EXPLOSION_POWER). El Overworld no cambia.
        if world.dim == crate::world::Dim::Nether || world.dim == crate::world::Dim::End {
            mobs.bed_explode(
                (hit.block.x, hit.block.y, hit.block.z),
                world,
                player,
                drops,
            );
            return true;
        }
        if time.can_sleep() {
            // wiki Bed/Daytime: dormir lleva el ciclo al alba (tick 0) y
            // fija el respawn en la cama (el pie queda un bloque encima;
            // la cama no es sólida, el jugador aterriza en el suelo).
            time.set_tick(0);
            *spawn = vec3(
                hit.block.x as f32 + 0.5,
                hit.block.y as f32 + 1.0,
                hit.block.z as f32 + 0.5,
            );
            return true;
        }
        // De día la cama no es interactiva (wiki: "beds can no longer be
        // used" fuera de la ventana): el clic pasa a la colocación.
        return false;
    }
    if id == blocks::DRAGON_EGG {
        // Fase 14C (wiki Dragon Egg): el clic derecho sobre el huevo
        // TELETRANSPORTA al jugador a una posición aleatoria del
        // volumen 31×31×11 centrado en él (diseño congelado del
        // ROADMAP). Aterrizaje: primer sólido bajo el punto candidato
        // (sentadura instantánea — los clones no tienen física de
        // bloque cayendo; SIN daño de caída). Sin suelo sólido bajo
        // el destino o con el espacio de aterrizaje ocupado: NO hay
        // teletransporte.
        dragon_egg_teleport(
            world,
            player,
            hit.block.x,
            hit.block.y,
            hit.block.z,
        );
        return true;
    }
    if id == blocks::JUKEBOX {
        // Fase 17B (wiki Jukebox_2011 rev 205714): «Right clicking …
        // while a Music Disc is equipped will make it play … Right
        // clicking on the jukebox again will stop the music and eject
        // the disc. Music discs only play once». La reproducción es
        // SILENCIOSA (ROADMAP 17B §4): el estado vive en el registro
        // `jukeboxes` (persistente) y el tick lo gestiona
        // `tick_jukeboxes`. El clic SIEMPRE se consume (bloque
        // interactivo: no coloca bloques en su cara).
        let pos = (hit.block.x, hit.block.y, hit.block.z);
        if let Some(st) = jukeboxes.get(&pos) {
            // CON disco (playing o no): parar si estaba sonando y
            // EYECTAR el disco como ítem-drop (wiki: "eject the
            // disc"; «ejects» = ítem entidad, documentado). El estado
            // se limpia; el ítem en la mano NO se ve afectado.
            let disc = st.disc;
            jukeboxes.remove(&pos);
            drops.spawn(drops::spawn_pos(pos.0, pos.1, pos.2), disc, 1);
        } else if items::is_music_disc(inv.selected(slot).item) {
            // VACÍO + disco en la mano: insertar + reproducir
            // (one-shot: el tick para la pista al terminar). Se
            // consume 1 de la ranura salvo en creativo (mismo criterio
            // que el Eye of Ender).
            let disc = inv.selected(slot).item;
            jukeboxes.insert(pos, crate::jukebox::JukeboxState::insert(disc));
            if !creative {
                inv.remove(slot, 1);
            }
        }
        // Vacío + mano sin disco: no-op (el clic igual se consume).
        return true;
    }
    // Fase 12 (redstone): palanca/botón/puerta se conmutan al clic, el
    // repetidor ajusta su retardo y el mineral de redstone se enciende
    // (wiki Lever/Button/Wooden Door/Redstone Repeater/Redstone Ore).
    // Fase 21B: trampilla y portón de valla también se conmutan al clic
    // derecho (wiki Trapdoor_2011 / Fence_Gate_2011: «only opened by
    // right-clicking»).
    if blocks::is_lever(id)
        || blocks::is_button(id)
        || blocks::is_door(id)
        || blocks::is_repeater(id)
        || blocks::is_trapdoor(id)
        || blocks::is_fence_gate(id)
        || id == blocks::REDSTONE_ORE
        || id == blocks::GLOWING_REDSTONE_ORE
    {
        return crate::redstone::interact(world, (hit.block.x, hit.block.y, hit.block.z));
    }
    false
}

/// Fase 23: constante de potencia de la explosión de TNT (wiki TNT:
/// power 4, mayor que el creeper 3) y mecha de 80 ticks = 4 s.
pub const TNT_POWER: f32 = 4.0;
pub const TNT_FUSE_TICKS: u32 = 80;

/// Fase 23: tick a 20 Hz de los bloques dinámicos (TNT encendida con
/// gravedad/mecha/explosión y caída de arena/grava). Devuelve los ticks
/// aplicados. Se llama desde el bucle principal con el mundo activo.
pub fn tick_dynamic_blocks(boot: &mut Boot, dt: f32) -> u32 {
    let active = matches!(
        boot.screen,
        menu::Screen::Playing
            | menu::Screen::Inventory
            | menu::Screen::CraftingTable
            | menu::Screen::Furnace
            | menu::Screen::BrewingStand
    );
    if !active {
        return 0;
    }
    boot.block_tick_ms += (dt.max(0.0) * 1000.0).round() as u32;
    let max_ticks = 20u32;
    let mut applied = 0u32;
    while boot.block_tick_ms >= crate::furnace::TICK_MS && applied < max_ticks {
        boot.block_tick_ms -= crate::furnace::TICK_MS;
        applied += 1;
        boot.world.tick_falling();
        let old = std::mem::take(&mut boot.world.primed_tnt);
        let mut keep = Vec::with_capacity(old.len());
        let mut explode = Vec::new();
        for mut t in old {
            if t.fuse > 0 {
                t.fuse -= 1;
            }
            if t.fuse == 0 {
                explode.push(t);
                continue;
            }
            // Física aproximada de 1.0: gravedad, rebote/aterrizaje y
            // colisión horizontal básica con bloques sólidos.
            t.vy = (t.vy - 0.04).max(-1.5);
            let cy = (t.y - 0.49).floor() as i32;
            let nx = t.x + t.vx;
            if blocks::is_solid(boot.world.get(nx.floor() as i32, cy, t.z.floor() as i32)) {
                t.vx = 0.0;
            } else {
                t.x = nx;
            }
            let nz = t.z + t.vz;
            if blocks::is_solid(boot.world.get(t.x.floor() as i32, cy, nz.floor() as i32)) {
                t.vz = 0.0;
            } else {
                t.z = nz;
            }
            let ny = t.y + t.vy;
            let below_cell = (ny - 0.49).floor() as i32;
            if t.vy <= 0.0
                && blocks::is_solid(boot.world.get(
                    t.x.floor() as i32,
                    below_cell,
                    t.z.floor() as i32,
                ))
            {
                t.y = below_cell as f32 + 1.0 + 0.49;
                t.vy = 0.0;
                t.vx = 0.0;
                t.vz = 0.0;
            } else {
                t.y = ny;
            }
            if t.y < -2.0 {
                continue;
            }
            keep.push(t);
        }
        boot.world.primed_tnt = keep;
        for t in explode {
            boot.mobs.explode_with_power(
                vec3(t.x, t.y, t.z),
                &mut boot.world,
                &mut boot.player,
                &mut boot.drops,
                TNT_POWER,
            );
        }
    }
    if applied == max_ticks {
        boot.block_tick_ms = 0;
    }
    applied
}

/// Fase 23: ángulo (radianes, 0 = arriba) de la aguja de la brújula hacia
/// el spawn relativo al yaw del jugador (0 mira −Z).
pub fn compass_angle(px: f32, pz: f32, yaw: f32, spawn_x: f32, spawn_z: f32) -> f32 {
    let dx = spawn_x - px;
    let dz = spawn_z - pz;
    if dx.abs() + dz.abs() < 1e-4 {
        return 0.0;
    }
    let fx = yaw.sin();
    let fz = -yaw.cos();
    let rx = yaw.cos();
    let rz = yaw.sin();
    let forward = dx * fx + dz * fz;
    let right = dx * rx + dz * rz;
    right.atan2(forward)
}

/// Fase 23: ángulo del marcador del reloj (0 = arriba = mediodía).
pub fn clock_angle(tick: u32) -> f32 {
    let frac = (tick % 24000) as f32 / 24000.0;
    // tick 0 = amanecer (sol al este); 6000 = mediodía (arriba).
    (frac - 0.25) * std::f32::consts::TAU
}

/// Ticks de los hornos del mundo (Fase 7; wiki Furnace): Minecraft corre
/// los tile entities a 20 ticks/s. Solo con el mundo activo (`Playing` o
/// la GUI del horno abierta — el horno procesa aunque estés mirándolo).
/// `dt` es el delta de frames ya clampeado; se acumula en ENTEROS de
/// milisegundos (sin deriva de f32) y se tickúa cada
/// [`crate::furnace::TICK_MS`]. Devuelve cuántos ticks de juego se
/// aplicaron (para logs/tests).
pub fn tick_furnaces(boot: &mut Boot, dt: f32) -> u32 {
    if boot.net.is_connected() {
        return 0; // el servidor multijugador tickea los hornos
    }
    if boot.screen != menu::Screen::Playing && boot.screen != menu::Screen::Furnace {
        return 0;
    }
    if boot.furnaces.is_empty() {
        boot.furnace_tick_ms = 0;
        return 0;
    }
    boot.furnace_tick_ms += (dt.max(0.0) * 1000.0).round() as u32;
    // Tope de seguridad: una pausa larga (dt grande) no puede generar un
    // bucle infinito; el sobrante se descarta. El tick se aplica ANTES de
    // comprobar el tope para que `applied` == ticks realmente aplicados.
    let max_ticks = 20u32;
    let mut applied = 0u32;
    while boot.furnace_tick_ms >= crate::furnace::TICK_MS && applied < max_ticks {
        boot.furnace_tick_ms -= crate::furnace::TICK_MS;
        applied += 1;
        // Fase 13C (wiki The Nether — "a second map"): el registro de
        // hornos es compartido entre las dos dimensiones (posición ->
        // estado). Un horno solo tickúa si su bloque SIGUE EXISTIENDO en
        // el mundo activo: así los hornos de la OTRA dimensión quedan
        // congelados mientras el jugador está ausente (aproximación de la
        // pausa de simulación por dimensión). Limitación documentada: dos
        // hornos a la MISMA posición en dimensiones distintas comparten
        // entrada del registro.
        let positions: Vec<(i32, i32, i32)> = boot.furnaces.keys().copied().collect();
        for pos in positions {
            if boot.world.get(pos.0, pos.1, pos.2) == blocks::FURNACE {
                if let Some(f) = boot.furnaces.get_mut(&pos) {
                    // Fase 17D (wiki Achievement): el ítem JUSTO
                    // completado dispara Acquire Hardware si es un
                    // lingote de hierro («Smelt an iron ingot» — la
                    // wiki 2011 dice FUNDIR; ROADMAP 17D §2/§6).
                    if let Some(out) = f.tick() {
                        boot.achv.on_smelt(out);
                    }
                }
            }
        }
    }
    if applied == max_ticks {
        boot.furnace_tick_ms = 0;
    }
    applied
}

/// Ticks de las mesas de brewing (Fase 15B; wiki Brewing Stand): la
/// destilación corre a 20 ticks de juego por segundo con el mismo
/// acumulador entero de milisegundos que los hornos (sin deriva de
/// f32). Solo con el mundo activo (`Playing` o la GUI de la mesa
/// abierta — vanilla: la barra de flecha avanza MIENTRAS se espera
/// ante la mesa). Una mesa solo tickúa si su bloque SIGUE EXISTIENDO
/// en el mundo activo (mismo criterio/pausa por dimensión que los
/// hornos — limitación documentada). Devuelve cuántos ticks de juego
/// se aplicaron (para logs/tests).
pub fn tick_brewing(boot: &mut Boot, dt: f32) -> u32 {
    if boot.net.is_connected() {
        return 0; // el servidor multijugador tickea las mesas de brewing
    }
    if boot.screen != menu::Screen::Playing && boot.screen != menu::Screen::BrewingStand {
        return 0;
    }
    if boot.brewing.is_empty() {
        boot.brew_tick_ms = 0;
        return 0;
    }
    boot.brew_tick_ms += (dt.max(0.0) * 1000.0).round() as u32;
    let max_ticks = 20u32;
    let mut applied = 0u32;
    while boot.brew_tick_ms >= crate::furnace::TICK_MS && applied < max_ticks {
        boot.brew_tick_ms -= crate::furnace::TICK_MS;
        applied += 1;
        let positions: Vec<(i32, i32, i32)> = boot.brewing.keys().copied().collect();
        for pos in positions {
            if boot.world.get(pos.0, pos.1, pos.2) == blocks::BREWING_STAND {
                if let Some(st) = boot.brewing.get_mut(&pos) {
                    // Fase 17D (wiki Achievement): «Brew a potion» —
                    // se captura el ítem de las botellas ANTES del
                    // tick; si la operación COMPLETA (`st.tick()` ==
                    // true) y al menos una botella se transformó,
                    // dispara Local Brewery (ROADMAP 17D §2).
                    let before = [
                        st.bottles[0].item,
                        st.bottles[1].item,
                        st.bottles[2].item,
                    ];
                    let done = st.tick();
                    if done {
                        let changed = (0..3).any(|i| st.bottles[i].item != before[i]);
                        if changed {
                            boot.achv.on_brew();
                        }
                    }
                }
            }
        }
    }
    if applied == max_ticks {
        boot.brew_tick_ms = 0;
    }
    applied
}

/// Ticks de los jukeboxes (Fase 17B; wiki Jukebox): 20 ticks de juego
/// por segundo con el mismo acumulador entero de milisegundos que los
/// hornos (sin deriva de f32). Solo con el mundo activo (`Playing` — el
/// jukebox NO tiene GUI propia). Un jukebox solo tickúa si su bloque
/// SIGUE EXISTIENDO en el mundo activo (mismo criterio/pausa por
/// dimensión que los hornos — limitación documentada). La reproducción
/// es SILENCIOSA (el clon no tiene motor de audio): sólo avanza el
/// contador `elapsed` y, al superar la duración del disco, PARA la
/// pista («Music discs only play once» — el disco queda dentro).
/// Devuelve cuántos ticks de juego se aplicaron (para logs/tests).
pub fn tick_jukeboxes(boot: &mut Boot, dt: f32) -> u32 {
    if boot.net.is_connected() {
        return 0; // el servidor multijugador tickea los jukeboxes
    }
    if boot.screen != menu::Screen::Playing {
        return 0;
    }
    if boot.jukeboxes.is_empty() {
        boot.juke_tick_ms = 0;
        return 0;
    }
    boot.juke_tick_ms += (dt.max(0.0) * 1000.0).round() as u32;
    let max_ticks = 20u32;
    let mut applied = 0u32;
    while boot.juke_tick_ms >= crate::furnace::TICK_MS && applied < max_ticks {
        boot.juke_tick_ms -= crate::furnace::TICK_MS;
        applied += 1;
        let positions: Vec<(i32, i32, i32)> = boot.jukeboxes.keys().copied().collect();
        for pos in positions {
            if boot.world.get(pos.0, pos.1, pos.2) == blocks::JUKEBOX {
                if let Some(st) = boot.jukeboxes.get_mut(&pos) {
                    crate::jukebox::tick_state(st);
                }
            }
        }
    }
    if applied == max_ticks {
        boot.juke_tick_ms = 0;
    }
    applied
}

/// Ticks de los efectos de poción (Fase 15B; wiki Potion): 20 ticks
/// de juego por segundo con el mismo acumulador entero que los
/// hornos. Corre con el mismo criterio de "mundo activo" que los
/// mobs (Playing/Inventory/CraftingTable/Furnace/BrewingStand).
/// Aplica el VENENO (1 de daño por pulso de 20 ticks; NUNCA baja de
/// 1 HP — wiki: "reducing the health to 1 at most"; en creativo el
/// daño es no-op) y la REGENERACIÓN (cura hasta MAX_HEALTH). Devuelve
/// cuántos ticks de juego se aplicaron (para logs/tests).
pub fn tick_effects(boot: &mut Boot, dt: f32) -> u32 {
    if !matches!(
        boot.screen,
        menu::Screen::Playing
            | menu::Screen::Inventory
            | menu::Screen::CraftingTable
            | menu::Screen::Furnace
            | menu::Screen::BrewingStand
    ) {
        return 0;
    }
    if boot.player.dead {
        boot.potion_tick_ms = 0;
        return 0;
    }
    boot.potion_tick_ms += (dt.max(0.0) * 1000.0).round() as u32;
    let max_ticks = 20u32;
    let mut applied = 0u32;
    while boot.potion_tick_ms >= crate::furnace::TICK_MS && applied < max_ticks {
        boot.potion_tick_ms -= crate::furnace::TICK_MS;
        applied += 1;
        let (dmg, heal) = boot.player.effects.tick();
        if dmg > 0 && boot.player.mode != GameMode::Creative {
            // El veneno respeta el suelo de 1 HP (wiki Poison).
            boot.player.health = (boot.player.health - dmg).max(1);
        }
        if heal > 0 && boot.player.health < MAX_HEALTH {
            boot.player.health = (boot.player.health + heal).min(MAX_HEALTH);
        }
    }
    if applied == max_ticks {
        boot.potion_tick_ms = 0;
    }
    applied
}

/// Ticks de fluidos del mundo (Fase 11; wiki Fluid): la simulación corre a
/// 20 ticks de juego por segundo con el mismo acumulador de ENTEROS de
/// milisegundos que los hornos (sin deriva de f32). Solo con el mundo
/// activo (`Playing`). Devuelve cuántos ticks de juego se aplicaron (para
/// logs/tests).
/// Ticks del Nether (Fase 13D): crecimiento del Moco (wiki Nether Wart:
/// "only grow whilst you are in the Nether") + ciclo de spawn de los
/// generadores de mobs (wiki Monster Spawner). 20 ticks de juego por
/// segundo con el acumulador entero de milisegundos (mismo patrón que
/// los fluidos). Solo con el mundo activo (`Playing`).
pub fn tick_nether(boot: &mut Boot, dt: f32) -> u32 {
    if boot.screen != menu::Screen::Playing {
        return 0;
    }
    if boot.world.warts.is_empty() && boot.world.spawners.is_empty() {
        boot.nether_tick_ms = 0;
        return 0;
    }
    boot.nether_tick_ms += (dt.max(0.0) * 1000.0).round() as u32;
    let max_ticks = 20u32;
    let mut applied = 0u32;
    while boot.nether_tick_ms >= crate::furnace::TICK_MS && applied < max_ticks {
        boot.nether_tick_ms -= crate::furnace::TICK_MS;
        applied += 1;
        boot.world.tick_warts();
        if !guest_online(boot) {
            boot.mobs.tick_spawners(&mut boot.world, &boot.player);
        }
    }
    if applied == max_ticks {
        boot.nether_tick_ms = 0;
    }
    applied
}

/// Ticks de la caña de azúcar (Fase 15A; wiki Sugar Cane): crecimiento
/// con prob 1/6400 por tick y columna (las 16 fases visuales se
/// colapsan en un único timer — decisión ROADMAP 15A). 20 ticks de
/// juego por segundo con el acumulador entero de milisegundos (mismo
/// patrón que los fluidos). Solo con el mundo activo (`Playing`).
pub fn tick_cane(boot: &mut Boot, dt: f32) -> u32 {
    if boot.screen != menu::Screen::Playing {
        return 0;
    }
    if boot.world.canes.is_empty() {
        boot.cane_tick_ms = 0;
        return 0;
    }
    boot.cane_tick_ms += (dt.max(0.0) * 1000.0).round() as u32;
    let max_ticks = 20u32;
    let mut applied = 0u32;
    while boot.cane_tick_ms >= crate::furnace::TICK_MS && applied < max_ticks {
        boot.cane_tick_ms -= crate::furnace::TICK_MS;
        applied += 1;
        boot.world.tick_cane();
    }
    if applied == max_ticks {
        boot.cane_tick_ms = 0;
    }
    applied
}

/// Ticks de los tallos de melón (Fase 16C; wiki Melon_Seeds_2011
/// rev 196960): crecimiento joven→maduro (p=1/200 por tick; ×2 con
/// agua a ≤4) y maduro→melón (p=1/24000 por tick — ~20 min, DENTRO
/// del rango wiki 10-30 min). 20 ticks de juego por segundo con el
/// acumulador entero de milisegundos (mismo patrón que la caña).
/// Solo con el mundo activo (`Playing`).
pub fn tick_stem(boot: &mut Boot, dt: f32) -> u32 {
    if boot.screen != menu::Screen::Playing {
        return 0;
    }
    if boot.world.stems.is_empty() {
        boot.stem_tick_ms = 0;
        return 0;
    }
    boot.stem_tick_ms += (dt.max(0.0) * 1000.0).round() as u32;
    let max_ticks = 20u32;
    let mut applied = 0u32;
    while boot.stem_tick_ms >= crate::furnace::TICK_MS && applied < max_ticks {
        boot.stem_tick_ms -= crate::furnace::TICK_MS;
        applied += 1;
        boot.world.tick_stem();
    }
    if applied == max_ticks {
        boot.stem_tick_ms = 0;
    }
    applied
}

/// Ticks del cultivo de trigo y la farmland (Fase 18A; wiki
/// Wheat_2011 / Wheat_Seeds_2011 / Farmland_2011 + ROADMAP 18A §3.3-
/// §3.5): crecimiento (dado determinista cada 100 ticks; hidratada
/// p=1/34, seca p=1/100 — VALOR RELLENO), hidratación por agua/lluvia
/// y decaimiento/secado a los 12000 ticks. 20 ticks de juego por
/// segundo con el acumulador entero de milisegundos (mismo patrón que
/// la caña). Solo con el mundo activo (`Playing`). El pisoteo (§3.6)
/// lo gestiona la física (jugador en el bucle, mobs en `mobs.rs`).
pub fn tick_crop(boot: &mut Boot, dt: f32) -> u32 {
    if boot.screen != menu::Screen::Playing {
        return 0;
    }
    if boot.world.crops.is_empty() && boot.world.farmlands.is_empty() {
        boot.crop_tick_ms = 0;
        return 0;
    }
    boot.crop_tick_ms += (dt.max(0.0) * 1000.0).round() as u32;
    let max_ticks = 20u32;
    let mut applied = 0u32;
    let raining = boot.weather.fx(boot.dim).precip;
    let sky = boot.internal_sky();
    while boot.crop_tick_ms >= crate::furnace::TICK_MS && applied < max_ticks {
        boot.crop_tick_ms -= crate::furnace::TICK_MS;
        applied += 1;
        boot.world.tick_crops(raining, sky);
    }
    if applied == max_ticks {
        boot.crop_tick_ms = 0;
    }
    applied
}

/// Pisoteo del jugador (Fase 18A; ROADMAP 18A §3.6; wiki Wheat_2011:
/// «They only drop wheat if the crop was fully grown» + pisoteo de
/// Farmland_2011): el jugador pisotea al ATERRIZAR (`was_on_ground`
/// false → ahora en el suelo) o al pisar una celda NUEVA: el cultivo
/// de la celda de los pies se destruye (maduro suelta 1 WHEAT;
/// inmaduro nada) y la farmland de soporte debajo acumula pasos
/// (umbral 1..10 runtime vía [`World::trample`]). El sigilo (Ctrl sin
/// volar) evita el pisoteo (wiki Farmland_2011). En creativo no se
/// sueltan drops (mismo
/// criterio que `do_break`). Montado en vagoneta o en vuelo: no
/// pisotea (la posición la fija `tick_carts` / el vuelo).
/// `was_on_ground`: estado del frame anterior (lo captura el bucle
/// principal ANTES de la física).
pub fn player_trample_step(boot: &mut Boot, was_on_ground: bool) {
    // Mejora 2 (wiki Farmland_2011): agacharse (sigilo) evita pisar/
    // destrozar cultivos y aplanar farmland.
    if boot.player.sneaking
        || !boot.player.on_ground
        || boot.player.flying
        || boot.player.riding_cart.is_some()
    {
        boot.last_trample_cell = None;
        return;
    }
    let cell = (
        boot.player.pos.x.floor() as i32,
        boot.player.pos.y.floor() as i32,
        boot.player.pos.z.floor() as i32,
    );
    let landed = !was_on_ground;
    if landed || boot.last_trample_cell != Some(cell) {
        let (crop, _rev) = boot.world.trample(cell, boot.frame);
        if crop == Some(7) && boot.player.mode != GameMode::Creative {
            boot.drops.spawn(
                drops::spawn_pos(cell.0, cell.1, cell.2),
                items::WHEAT,
                1,
            );
        }
    }
    boot.last_trample_cell = Some(cell);
}

/// Fase 18B (ROADMAP 18B §3; wiki Milk_Bucket_2011): paso FÍSICO del
/// ordeño — el bucle principal lo llama al hacer clic derecho sobre
/// una VACA con un cubo VACÍO en la mano («obtained from cows by
/// right-clicking on their udders with an empty Bucket»; ILIMITADO —
/// «Cows can be milked an infinite number of times»). La ranura pasa
/// a Milk Bucket×1 (los cubos no apilan). En creativo la ranura NO se
/// reemplaza pero el clic se consume (patrón `use_bucket`).
/// Simplificación documentada: sin puntería de ubre.
///
/// Devuelve true si el clic se consumió por el ordeño.
/// Esquilar una oveja: en partidas locales/multijugador anfitrión aplica
/// directamente sobre `boot.drops`; en un invitado valida con un gestor
/// temporal (sin duplicar el botín) y reenvía la acción al anfitrión.
fn shear_mob_step(boot: &mut Boot, mid: u32) -> bool {
    if guest_online(boot) {
        let mut scratch = DropManager::new();
        let ok = boot.mobs.shear(mid, &mut scratch).is_some();
        if ok {
            send_mob_action(boot, net::NetMobAction::Shear(mid));
        }
        ok
    } else {
        boot.mobs.shear(mid, &mut boot.drops).is_some()
    }
}

pub fn player_milk_step(boot: &mut Boot, mid: u32) -> bool {
    if boot.inventory.selected(boot.slot).item != items::BUCKET {
        return false;
    }
    if !boot.mobs.milk(mid) {
        return false;
    }
    let creative = boot.player.mode == GameMode::Creative;
    if !creative {
        boot.inventory.remove(boot.slot, 1);
        boot.inventory.add(items::MILK_BUCKET, 1);
    }
    true
}

/// Núcleo del ensillado — COMPARTIDO entre el clic derecho físico
/// ([`player_saddle_step`]) y el verbo IA `mob saddle` (ai.rs no
/// conoce el Boot). Wiki Saddle_2011: «Saddles are items that can be
/// placed on pigs» y «Saddles cannot be placed on any other mobs»:
/// el cerdo queda ensillado y la silla se CONSUME (1; en creativo NO
/// se consume — mismo patrón que el ordeño [`player_milk_step`]). No
/// hay «des-ensillar» («cannot be recovered»). Devuelve false si la
/// ranura no lleva la silla o el mob no es un cerdo ensillable.
pub fn saddle_core(
    player: &Player,
    inv: &mut Inventory,
    slot: usize,
    mobs: &mut mobs::MobManager,
    mid: u32,
) -> bool {
    if inv.selected(slot).item != items::SADDLE {
        return false;
    }
    if !mobs.saddle(mid) {
        return false;
    }
    if player.mode != GameMode::Creative {
        inv.remove(slot, 1);
    }
    true
}

/// Fase 18D (ROADMAP 18D §3.1): paso FÍSICO del clic derecho con la
/// SILLA en la mano sobre un cerdo (cuerpo compartido
/// [`saddle_core`]).
pub fn player_saddle_step(boot: &mut Boot, mid: u32) -> bool {
    let ok = saddle_core(
        &boot.player,
        &mut boot.inventory,
        boot.slot,
        &mut boot.mobs,
        mid,
    );
    if ok && guest_online(boot) {
        send_mob_action(boot, net::NetMobAction::Saddle(mid));
    }
    ok
}

/// Resultado del paso de montar/bajar un cerdo (Fase 18D; patrón
/// [`RideOutcome`] extraído para el autotest, mismo trato que
/// `player_milk_step`/`player_fish_step`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RideOutcome {
    /// Montado en un cerdo ENSILLADO (wiki Saddle_2011: «allows the
    /// player to ride them by right-clicking the saddle»).
    Mounted,
    /// Bajado del cerdo («The player can climb off and on the pig as
    /// they please»).
    Dismounted,
    /// No aplicable: el mob no es un cerdo ensillado, ya se monta
    /// otra cosa (vagoneta/cerdo) o el cerdo no existe.
    Noop,
}

/// Núcleo de montar/bajar — COMPARTIDO entre el clic derecho físico
/// ([`player_ride_step`]) y los verbos IA `mob ride`/`mob dismount`
/// (ai.rs no conoce el Boot). Requisitos: no montar ya nada (la
/// vagoneta de 12B y el cerdo son mutuamente excluyentes); el cerdo
/// debe existir, ser un cerdo y estar ENSILLADO (un cerdo SIN silla
/// rechaza — la silla es lo que «allows the player to ride them»).
/// Wiki Saddle_2011: «The player can climb off and on the pig as
/// they please».
pub fn ride_core(player: &mut Player, mobs: &mobs::MobManager, mid: u32) -> RideOutcome {
    // ¿Ya montado? → bajada («climb off ... as they please»).
    if player.riding_pig == Some(mid) {
        player.riding_pig = None;
        player.vel = vec3(0.0, 0.0, 0.0);
        return RideOutcome::Dismounted;
    }
    // Mutuamente excluyente con la vagoneta (12B) y con montar otro
    // cerdo.
    if player.riding_cart.is_some() || player.riding_pig.is_some() {
        return RideOutcome::Noop;
    }
    let saddled_pig = match mobs.get(mid) {
        Some(m) => m.kind == mobs::MobKind::Pig && m.saddled,
        None => false,
    };
    if !saddled_pig {
        return RideOutcome::Noop;
    }
    player.riding_pig = Some(mid);
    RideOutcome::Mounted
}

/// Fase 18D (ROADMAP 18D §3.2/§3.4): paso EXTRAÍDO de montar/bajar
/// un cerdo ENSILLADO — lo llaman el clic derecho físico Y el verbo
/// IA. Al bajar, el jugador se suelta en la posición del cerdo y la
/// gravedad termina el trayecto (simplificación documentada §3.4).
pub fn player_ride_step(boot: &mut Boot, mid: u32) -> RideOutcome {
    ride_core(&mut boot.player, &boot.mobs, mid)
}

/// Fase 18D (ROADMAP 18D §3.3): mientras el jugador monta un cerdo
/// ensillado, su posición SIGUE a la del cerdo (pies sobre el lomo —
/// el cerdo mide 0.9 de alto; wiki Pig). Velocidad a cero, en el
/// suelo y SIN daño por caída acumulado: en 1.0 el jugador NO
/// recibe daño por caída montado («as of Beta 1.6» —
/// Achievement_2011; desviación documentada §3.5). El movimiento
/// del cerdo NO se controla («the pig's movement cannot be
/// controlled by the Player») — su IA de paseo sigue igual. Si el
/// cerdo muere/desaparece, auto-bajada (mismo patrón que
/// [`sync_rider`]; la silla se PIERDE con el cerdo — wiki: «will be
/// lost if the pig ... is killed»).
pub fn sync_rider_pig(boot: &mut Boot) {
    let Some(pid) = boot.player.riding_pig else {
        return;
    };
    match boot.mobs.get(pid) {
        Some(m) => {
            boot.player.pos = m.pos + vec3(0.0, 0.9, 0.0);
            boot.player.vel = vec3(0.0, 0.0, 0.0);
            boot.player.on_ground = true;
            boot.player.fall_distance = 0.0;
        }
        None => {
            boot.player.riding_pig = None;
        }
    }
}

/// Fase 18C (ROADMAP 18C §3; wiki Fishing_Rod_2011): paso FÍSICO del
/// clic derecho con la CAÑA DE PESCAR en la mano — «Players can cast
/// the line using the right mouse button. Right-clicking again will
/// reel the line in». SIN línea → LANZA el bobber desde los ojos en
/// la dirección de la mirada; CON línea → RECOGE aplicando las
/// reglas de durabilidad de la wiki (captura 1 uso, clavado en
/// sólido 2, agua sin captura / vuelo 0 — cuerpo compartido
/// [`crate::fishing::reel`], lo llama también el comando IA
/// `fish reel`). Devuelve false si la ranura no lleva la caña.
/// El desgaste en creativo NO aplica (mismo patrón que el ordeño).
pub fn player_fish_step(boot: &mut Boot) -> bool {
    if boot.inventory.selected(boot.slot).item != items::FISHING_ROD {
        return false;
    }
    match boot.fishing {
        None => {
            // Lanzamiento: el bobber nace en los ojos con la velocidad
            // de la mirada × CAST_SPEED (la física de `fishing.rs`
            // hace el resto — apuntar hacia arriba permite piscinas
            // 1×1, wiki: «the bobber's initial velocity is wasted
            // moving up»).
            let eye = boot.player.eye_pos();
            let dir = boot.player.forward();
            let roll = frame_roll(boot.frame);
            boot.fishing = Some(crate::fishing::Bobber::cast(eye, dir, roll));
            true
        }
        Some(bob) => {
            let creative = boot.player.mode == GameMode::Creative;
            let player_pos = boot.player.pos;
            let _ = crate::fishing::reel(
                &bob,
                &mut boot.inventory,
                boot.slot,
                &mut boot.drops,
                player_pos,
                creative,
            );
            boot.fishing = None;
            boot.fish_tick_ms = 0;
            true
        }
    }
}

/// Ticks del bobber (Fase 18C; wiki Fishing_Rod_2011): física a 20
/// ticks/s con el mismo acumulador entero de ms que los fluidos.
/// Solo con el mundo activo (`Playing`) — en pausa/menús la línea se
/// congela. Auto-recogida (wiki literal): «The line will be reeled
/// in automatically if the player wanders more than 34 blocks away
/// from the place the bobber is stuck in» → el bobber DESAPARECE sin
/// gastar durabilidad (documentado: la wiki no da valor; coherente
/// con «agua sin captura = 0 usos»). También se poda si el bobber cae
/// por debajo del mundo (y < −16). Devuelve los ticks aplicados.
pub fn tick_fishing(boot: &mut Boot, dt: f32) -> u32 {
    if boot.screen != menu::Screen::Playing {
        return 0;
    }
    let mut bob = match boot.fishing {
        Some(b) => b,
        None => {
            boot.fish_tick_ms = 0;
            return 0;
        }
    };
    // Auto-recogida por distancia (>34 bloques del jugador).
    if (boot.player.pos - bob.pos).length() > crate::fishing::AUTO_REEL_DIST
        || bob.pos.y < -16.0
    {
        boot.fishing = None;
        boot.fish_tick_ms = 0;
        return 0;
    }
    boot.fish_tick_ms += (dt.max(0.0) * 1000.0).round() as u32;
    let max_ticks = 20u32;
    let mut applied = 0u32;
    while boot.fish_tick_ms >= crate::furnace::TICK_MS && applied < max_ticks {
        boot.fish_tick_ms -= crate::furnace::TICK_MS;
        applied += 1;
        // Roll por tick derivado del frame (el retardo de picada se
        // sorts al entrar en el agua / al escapar una captura).
        let roll = frame_roll(boot.frame.wrapping_add(applied));
        bob.tick(&boot.world, roll);
        // Poda defensiva: si el bobber quedó bajo el mundo (no
        // debería — la auto-recogida ya la cubre), se libera.
        if bob.pos.y < -16.0 {
            break;
        }
    }
    if applied == max_ticks {
        boot.fish_tick_ms = 0;
    }
    boot.fishing = if bob.pos.y < -16.0 { None } else { Some(bob) };
    applied
}

/// Ticks del "pop" de setas por luz (Fase 16C; wiki Mushroom_2011
/// rev 207675: "will pop out of the ground if the light level goes
/// above 12"): cada tick de juego se escanean las setas registradas
/// y las que superan la luz 12 (antorcha/fuego/cielo día-noche) se
/// ROMPEN y sueltan su ítem. El registro se desregistra solo
/// (`pop_bright_mushrooms`). 20 ticks de juego por segundo. Solo
/// con el mundo activo (`Playing`).
pub fn tick_mushrooms(boot: &mut Boot, dt: f32) -> u32 {
    if boot.screen != menu::Screen::Playing {
        return 0;
    }
    if boot.world.mushrooms.is_empty() {
        boot.mushroom_tick_ms = 0;
        return 0;
    }
    boot.mushroom_tick_ms += (dt.max(0.0) * 1000.0).round() as u32;
    let max_ticks = 20u32;
    let mut applied = 0u32;
    let sky = boot.internal_sky();
    while boot.mushroom_tick_ms >= crate::furnace::TICK_MS && applied < max_ticks {
        boot.mushroom_tick_ms -= crate::furnace::TICK_MS;
        applied += 1;
        for pos in boot.world.pop_bright_mushrooms(sky) {
            let id = boot.world.get(pos.0, pos.1, pos.2);
            if id == blocks::MUSHROOM_BROWN || id == blocks::MUSHROOM_RED {
                boot.world.set(pos.0, pos.1, pos.2, blocks::AIR);
                if boot.player.mode != GameMode::Creative {
                    boot.drops.spawn(
                        drops::spawn_pos(pos.0, pos.1, pos.2),
                        id as u16,
                        1,
                    );
                }
            }
        }
    }
    if applied == max_ticks {
        boot.mushroom_tick_ms = 0;
    }
    applied
}

pub fn tick_fluids(boot: &mut Boot, dt: f32) -> u32 {
    if boot.screen != menu::Screen::Playing {
        return 0;
    }
    if boot.world.fluid_pending.is_empty() {
        boot.fluid_tick_ms = 0;
        return 0;
    }
    boot.fluid_tick_ms += (dt.max(0.0) * 1000.0).round() as u32;
    // Tope de seguridad: una pausa larga no puede generar un bucle
    // infinito; el sobrante se descarta (mismo criterio que hornos).
    let max_ticks = 20u32;
    let mut applied = 0u32;
    while boot.fluid_tick_ms >= crate::furnace::TICK_MS && applied < max_ticks {
        boot.fluid_tick_ms -= crate::furnace::TICK_MS;
        applied += 1;
        boot.world.tick_fluids();
    }
    if applied == max_ticks {
        boot.fluid_tick_ms = 0;
    }
    // Fase 12B (wiki Rail): el agua en flujo DESTRUYE los raíles y los
    // suelta como recurso ("drop the track as a resource, similar to
    // Torches"). La simulación de fluidos no tiene DropManager: los
    // drops pendientes los materializa este wrapper.
    if !boot.world.fluid_rail_drops.is_empty() {
        let rails = std::mem::take(&mut boot.world.fluid_rail_drops);
        for (x, y, z) in rails {
            boot.drops.spawn(
                drops::spawn_pos(x, y, z),
                blocks::RAIL as u16,
                1,
            );
        }
    }
    applied
}

/// Ticks de vagonetas (Fase 12B; wiki Minecart): 20 ticks de juego por
/// segundo con el mismo acumulador de ENTEROS de milisegundos. Solo con
/// el mundo activo (`Playing`). Corre ANTES de la redstone para que los
/// raíles de detector vean las posiciones actualizadas. Devuelve cuántos
/// ticks se aplicaron.
pub fn tick_carts(boot: &mut Boot, dt: f32) -> u32 {
    if boot.screen != menu::Screen::Playing {
        return 0;
    }
    if boot.carts.is_empty() {
        boot.cart_tick_ms = 0;
        return 0;
    }
    boot.cart_tick_ms += (dt.max(0.0) * 1000.0).round() as u32;
    let max_ticks = 20u32;
    let mut applied = 0u32;
    while boot.cart_tick_ms >= crate::furnace::TICK_MS && applied < max_ticks {
        boot.cart_tick_ms -= crate::furnace::TICK_MS;
        applied += 1;
        // Obstáculos (wiki Minecart: las vagonetas se detienen al chocar
        // con ítems tirados y mobs): posiciones de mobs e ítems. El
        // jugador MONTADO se excluye (va dentro de su vagoneta).
        let mut obstacles: Vec<Vec3> = Vec::with_capacity(boot.mobs.mobs.len() + boot.drops.drops.len());
        if boot.player.riding_cart.is_none() {
            obstacles.push(boot.player.pos);
        }
        for m in boot.mobs.mobs.iter() {
            obstacles.push(m.pos);
        }
        for d in boot.drops.drops.iter() {
            obstacles.push(d.pos);
        }
        let world = &boot.world;
        let carts = &mut boot.carts;
        carts.tick(world, crate::furnace::TICK_MS as f32 / 1000.0, &obstacles);
    }
    if applied == max_ticks {
        boot.cart_tick_ms = 0;
    }
    applied
}

/// Ticks de redstone (Fase 12): 20 ticks de juego por segundo con el mismo
/// acumulador de ENTEROS de milisegundos que fluidos/hornos. Solo con el
/// mundo activo (`Playing`). A diferencia de los fluidos, SIEMPRE corre
/// (las placas y el mineral pisado dependen de las ENTIDADES, que se
/// mueven aunque la red esté estable); [`crate::redstone::tick`] es barato
/// cuando no hay nada que hacer. Devuelve cuántos ticks se aplicaron.
pub fn tick_redstone(boot: &mut Boot, dt: f32) -> u32 {
    if boot.screen != menu::Screen::Playing {
        return 0;
    }
    boot.redstone_tick_ms += (dt.max(0.0) * 1000.0).round() as u32;
    let max_ticks = 20u32;
    let mut applied = 0u32;
    while boot.redstone_tick_ms >= crate::furnace::TICK_MS && applied < max_ticks {
        boot.redstone_tick_ms -= crate::furnace::TICK_MS;
        applied += 1;
        // Posiciones de las entidades para placas y mineral pisado: los
        // PIESES del jugador y los mobs; los ítems tirados (solo la placa
        // de madera los cuenta).
        let mut standers: Vec<Vec3> = Vec::with_capacity(boot.mobs.mobs.len() + 1);
        standers.push(boot.player.pos);
        for m in boot.mobs.mobs.iter() {
            standers.push(m.pos);
        }
        let items: Vec<Vec3> = boot.drops.drops.iter().map(|d| d.pos).collect();
        // Fase 12B: las vagonetas activan los raíles de detector.
        let carts = boot.carts.positions();
        crate::redstone::tick(&mut boot.world, &standers, &items, &carts);
    }
    if applied == max_ticks {
        boot.redstone_tick_ms = 0;
    }
    applied
}

/// Ticks de FUEGO (Fase 13A; wiki Fire): [`crate::fire::TICK_MS`] ms por
/// tick (4/s) con el mismo acumulador de ENTEROS que fluidos/redstone.
/// Solo con el mundo activo (`Playing`). La vida de cada fuego decae,
/// se propaga por inflamables, se apaga con agua/arena-grava y RENUEVA
/// la llama de jugador/mobs que la tocan (el daño 1 HP/s lo aplica el
/// sistema de burning). Devuelve cuántos ticks se aplicaron.
pub fn tick_fire(boot: &mut Boot, dt: f32) -> u32 {
    if boot.screen != menu::Screen::Playing {
        return 0;
    }
    boot.fire_tick_ms += (dt.max(0.0) * 1000.0).round() as u32;
    let max_ticks = 8u32;
    let mut applied = 0u32;
    while boot.fire_tick_ms >= crate::fire::TICK_MS && applied < max_ticks {
        boot.fire_tick_ms -= crate::fire::TICK_MS;
        applied += 1;
        boot.fire_tick = boot.fire_tick.wrapping_add(1);
        crate::fire::tick(
            &mut boot.world,
            &mut boot.player,
            &mut boot.mobs,
            boot.fire_tick,
            crate::fire::TICK_DT,
            &boot.weather.fx(boot.dim),
        );
    }
    if applied == max_ticks {
        boot.fire_tick_ms = 0;
    }
    applied
}

/// Ticks de CLIMA (Fase 16F; wiki Weather): 20 ticks por segundo con
/// el mismo acumulador de ENTEROS que hornos/fuego, solo con el mundo
/// activo. Eventos de lluvia/nieve/tormenta, rayos y el pass de nieve
/// de la franja fría. Cuando cambia la PENALIZACIÓN de luz de cielo
/// (arranque/fin de evento) se encola el relight progresivo de todos
/// los chunks: el brillo va horneado en las mallas (Fase 8). Devuelve
/// cuántos ticks se aplicaron.
pub fn tick_weather(boot: &mut Boot, dt: f32) -> u32 {
    let active = matches!(
        boot.screen,
        menu::Screen::Playing
            | menu::Screen::Inventory
            | menu::Screen::CraftingTable
            | menu::Screen::Furnace
            // Fase 15B: la GUI de brewing también deja el mundo corriendo.
            | menu::Screen::BrewingStand
    );
    if !active {
        return 0;
    }
    boot.weather_tick_ms += (dt.max(0.0) * 1000.0).round() as u32;
    let max_ticks = 20u32;
    let mut applied = 0u32;
    let prev_penalty = boot.weather.fx(boot.dim).sky_penalty;
    // El clima es una simulación local de cada cliente (lluvia/nieve/rayos):
    // sus ediciones de bloque no deben viajar al servidor (quedan fuera del
    // alcance permitido y saturarían de rechazos/rollbacks el inicio de la
    // lluvia). Se conserva el resto de `net_suppress`.
    let prev_suppress = boot.world.net_suppress;
    if boot.world.net_client_mode {
        boot.world.net_suppress = true;
    }
    while boot.weather_tick_ms >= crate::weather::TICK_MS && applied < max_ticks {
        boot.weather_tick_ms -= crate::weather::TICK_MS;
        applied += 1;
        boot.weather.tick(&mut boot.world, &mut boot.mobs, &mut boot.player, boot.dim);
    }
    boot.world.net_suppress = prev_suppress;
    if applied == max_ticks {
        boot.weather_tick_ms = 0;
    }
    if boot.weather.fx(boot.dim).sky_penalty != prev_penalty {
        boot.relight_queue.clear();
        boot.relight_queue.extend(0..boot.world.chunk_count());
    }
    applied
}

/// Ticks de hambre (Fase 9; wiki Food/Hunger): regeneración natural
/// (hambre ≥ 18 → 1 HP cada 4 s = 80 ticks) y hambruna (hambre 0 → 1 daño
/// cada 4 s). Mismo criterio de "mundo activo" que el reloj del mundo; en
/// pausa, creativo o muerto los temporizadores se congelan. La hambruna
/// respeta la dificultad Normal (la única de este clon): el daño se
/// detiene con 1 HP o menos — en Normal la hambruna NO mata (wiki
/// Starvation). Se aplica directamente (sin `damage()`) para no acumular
/// el agotamiento por daño (la hambruna no cuenta como "daño recibido"
/// con armadura).
pub fn tick_food(boot: &mut Boot, dt: f32) {
    let active = matches!(
        boot.screen,
        menu::Screen::Playing
            | menu::Screen::Inventory
            | menu::Screen::CraftingTable
            | menu::Screen::Furnace
    ) && !boot.player.dead
        && boot.player.mode == GameMode::Survival;
    let ev = boot.food.tick(dt.max(0.0) * 1000.0, active);
    if ev.healed > 0 {
        boot.player.heal(ev.healed);
    }
    if ev.starved > 0 {
        let diff = boot.player.difficulty;
        for _ in 0..ev.starved {
            boot.player.starve(diff);
        }
    }
}

/// Avanza el reloj del mundo (Fase 8; wiki Daytime): 20 ticks de juego por
/// segundo real, solo con el mundo activo (jugando o con una GUI abierta
/// encima — en pausa y en los menús el ciclo se detiene). Cuando cambia el
/// NIVEL ENTERO de la luz de cielo interna (ocaso/amanecer, ~cada 160
/// ticks) se encolan todos los chunks para un remallado progresivo: el
/// brillo va horneado en las mallas (Fase 8).
pub fn tick_time(boot: &mut Boot, dt: f32) {
    let active = matches!(
        boot.screen,
        menu::Screen::Playing
            | menu::Screen::Inventory
            | menu::Screen::CraftingTable
            | menu::Screen::Furnace
    );
    let prev = boot.internal_sky();
    boot.time.advance(dt, active);
    if boot.internal_sky() != prev {
        boot.relight_queue.clear();
        boot.relight_queue.extend(0..boot.world.chunk_count());
    }
}

/// Texto del bloque apuntado para los logs de la IA.
fn look_str(hit: Option<RayHit>, id: Option<u8>) -> String {
    match (hit, id) {
        (Some(h), Some(i)) => format!(
            "{}({},{},{})",
            blocks::name(i),
            h.block.x,
            h.block.y,
            h.block.z
        ),
        _ => "none".to_string(),
    }
}

/// ¿El bloque en (bx,by,bz) solapa la caja del jugador? (para no colocarse
/// dentro de sí mismo).
fn block_intersects_player(bx: i32, by: i32, bz: i32, p: &Player) -> bool {
    let eps = 1e-3;
    let pminx = p.pos.x - HALF_WIDTH;
    let pmaxx = p.pos.x + HALF_WIDTH;
    let pminy = p.pos.y;
    let pmaxy = p.pos.y + HEIGHT;
    let pminz = p.pos.z - HALF_WIDTH;
    let pmaxz = p.pos.z + HALF_WIDTH;

    pmaxx > bx as f32 + eps
        && pminx < (bx + 1) as f32 - eps
        && pmaxy > by as f32 + eps
        && pminy < (by + 1) as f32 - eps
        && pmaxz > bz as f32 + eps
        && pminz < (bz + 1) as f32 - eps
}

/// Overlay de minado (Fase 6; wiki Breaking): cubo negro semitransparente
/// que oscurece el bloque según el progreso + grietas deterministas
/// proyectadas sobre sus caras (más y más densas por etapas). Simplificación
/// documentada de las 10 etapas de grietas del juego original.
fn draw_mining_crack(x: i32, y: i32, z: i32, progress: f32) {
    let p = progress.clamp(0.0, 1.0);
    // Oscurecimiento progresivo (ligeramente inflado: sin z-fighting).
    draw_cube(
        vec3(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5),
        vec3(1.02, 1.02, 1.02),
        None,
        Color::new(0.0, 0.0, 0.0, 0.10 + 0.50 * p),
    );
    // Grietas: segmento aleatorio determinista por (bloque, etapa) sobre
    // una de las 6 caras, desplazado 0.02 hacia fuera.
    let stage = (p * 5.0).min(4.0) as i32; // 0..=4
    let mut seed = (x.wrapping_mul(73_856_093)
        ^ y.wrapping_mul(19_349_663)
        ^ z.wrapping_mul(83_492_791)
        ^ stage.wrapping_mul(265_443_571)) as u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(101_390_423);
        ((seed >> 8) as f32) / 16_777_216.0
    };
    let c = Color::new(0.05, 0.05, 0.05, 0.9);
    let e = 0.02f32;
    for _ in 0..(2 + stage * 2) {
        let face = (next() * 6.0) as i32; // 0..=5
        let (u1, v1, u2, v2) = (next(), next(), next(), next());
        let pt = |u: f32, v: f32| match face {
            0 => vec3(x as f32 + 1.0 + e, y as f32 + u, z as f32 + v), // +X
            1 => vec3(x as f32 - e, y as f32 + u, z as f32 + v), // -X
            2 => vec3(x as f32 + u, y as f32 + 1.0 + e, z as f32 + v), // +Y
            3 => vec3(x as f32 + u, y as f32 - e, z as f32 + v), // -Y
            4 => vec3(x as f32 + u, y as f32 + v, z as f32 + 1.0 + e), // +Z
            _ => vec3(x as f32 + u, y as f32 + v, z as f32 - e), // -Z
        };
        draw_line_3d(pt(u1, v1), pt(u2, v2), c);
    }
}

// ---------------------------------------------------------------------------
// Modelos de mobs (Fase 10): cajas ORIGINALES rotadas por yaw.
//
// Diseños propios (no copias de las skins de Mojang, que son material con
// copyright): cuadrupedos (cerdo, oveja, vaca), ave (gallina), bípedos
// (zombie, esqueleto), creper y araña. Espacio local: +Z = frente del mob,
// Y arriba, origen en el centro de los pies.
// ---------------------------------------------------------------------------

/// Esquinas de las 6 caras de una caja (offsets {−1,+1}); mismo orden y
/// winding que el mallado de chunks (+X, −X, +Y, −Y, +Z, −Z).
const BOX_FACE_SIGNS: [[(f32, f32, f32); 4]; 6] = [
    // +X
    [
        (-1.0, -1.0, -1.0),
        (-1.0, 1.0, -1.0),
        (-1.0, 1.0, 1.0),
        (-1.0, -1.0, 1.0),
    ],
    // -X
    [
        (-1.0, -1.0, 1.0),
        (-1.0, 1.0, 1.0),
        (-1.0, 1.0, -1.0),
        (-1.0, -1.0, -1.0),
    ],
    // +Y (techo)
    [
        (-1.0, 1.0, -1.0),
        (1.0, 1.0, -1.0),
        (1.0, 1.0, 1.0),
        (-1.0, 1.0, 1.0),
    ],
    // -Y (suelo)
    [
        (-1.0, -1.0, -1.0),
        (1.0, -1.0, -1.0),
        (1.0, -1.0, 1.0),
        (-1.0, -1.0, 1.0),
    ],
    // +Z (frente)
    [
        (-1.0, -1.0, 1.0),
        (1.0, -1.0, 1.0),
        (1.0, 1.0, 1.0),
        (-1.0, 1.0, 1.0),
    ],
    // -Z (espalda)
    [
        (1.0, -1.0, -1.0),
        (-1.0, -1.0, -1.0),
        (-1.0, 1.0, -1.0),
        (1.0, 1.0, -1.0),
    ],
];

/// Sombreado por dirección (mismos valores que meshing.rs, /255).
const BOX_SHADE: [f32; 6] = [150.0, 150.0, 255.0, 128.0, 200.0, 200.0];

/// Paleta original por especie.
const PIG_BODY: (f32, f32, f32) = (0.91, 0.60, 0.63);
const PIG_DARK: (f32, f32, f32) = (0.78, 0.48, 0.52);
/// Silla de cuero (Fase 18D; ROADMAP 18D §3.8) — [120, 75, 45]/255,
/// mismo marrón del icono de la silla en la rejilla de ítems.
const SADDLE_COL: (f32, f32, f32) = (0.47, 0.29, 0.18);
const SHEEP_FACE: (f32, f32, f32) = (0.80, 0.74, 0.68);
const SHEEP_SHORN: (f32, f32, f32) = (0.88, 0.83, 0.80);
/// Fase 22B (ROADMAP 22B §3.1): paleta de lana de OVEJA por data
/// value 0-15 — los mismos RGB (÷255) que los tiles/iconos de las
/// lanas de 22B y los tintes de 22A (índice 0 = white
/// (0.92, 0.92, 0.90), el WOOL_WHITE histórico). El cuerpo NO
/// esquilado se tiñe con el color de la oveja; el render esquilado
/// existente se mantiene (simplificación documentada).
const SHEEP_WOOL_COLORS: [(f32, f32, f32); 16] = [
    (0.92, 0.92, 0.90), // 0 white
    (0.88, 0.50, 0.13), // 1 orange
    (0.75, 0.25, 0.69), // 2 magenta
    (0.38, 0.56, 0.88), // 3 light blue
    (0.91, 0.78, 0.19), // 4 yellow
    (0.53, 0.82, 0.19), // 5 lime
    (0.88, 0.53, 0.66), // 6 pink
    (0.38, 0.38, 0.38), // 7 gray
    (0.69, 0.69, 0.69), // 8 light gray
    (0.16, 0.66, 0.69), // 9 cyan
    (0.53, 0.22, 0.66), // 10 purple
    (0.15, 0.29, 0.66), // 11 blue
    (0.49, 0.31, 0.17), // 12 brown
    (0.25, 0.66, 0.25), // 13 green
    (0.77, 0.16, 0.16), // 14 red
    (0.13, 0.13, 0.16), // 15 black
];
const COW_BODY: (f32, f32, f32) = (0.30, 0.24, 0.20);
const COW_DARK: (f32, f32, f32) = (0.22, 0.18, 0.15);
const COW_WHITE: (f32, f32, f32) = (0.90, 0.88, 0.85);
const CHICK_WHITE: (f32, f32, f32) = (0.93, 0.93, 0.91);
const CHICK_ORANGE: (f32, f32, f32) = (0.90, 0.62, 0.16);
const CHICK_RED: (f32, f32, f32) = (0.80, 0.20, 0.18);
const ZOMBIE_SKIN: (f32, f32, f32) = (0.42, 0.60, 0.42);
const ZOMBIE_SHIRT: (f32, f32, f32) = (0.20, 0.45, 0.50);
const ZOMBIE_PANTS: (f32, f32, f32) = (0.25, 0.25, 0.45);
const BONE_WHITE: (f32, f32, f32) = (0.85, 0.85, 0.82);
const CREEPER_GREEN: (f32, f32, f32) = (0.30, 0.62, 0.30);
const CREEPER_LEG: (f32, f32, f32) = (0.24, 0.52, 0.24);
const CREEPER_DARK: (f32, f32, f32) = (0.10, 0.12, 0.10);
const SPIDER_BODY: (f32, f32, f32) = (0.28, 0.22, 0.18);
const SPIDER_LEG: (f32, f32, f32) = (0.20, 0.16, 0.13);
const SPIDER_EYE_RED: (f32, f32, f32) = (0.85, 0.16, 0.14);
const EYE_DARK: (f32, f32, f32) = (0.08, 0.08, 0.10);
// Fase 13D: paleta de los mobs del Nether (diseños de cajas ORIGINALES;
// los assets de Mojang no se distribuyen).
const GHAST_BODY: (f32, f32, f32) = (0.92, 0.89, 0.89);
const GHAST_TENTACLE: (f32, f32, f32) = (0.85, 0.80, 0.80);
const BLAZE_BODY: (f32, f32, f32) = (0.95, 0.75, 0.15);
const BLAZE_DARK: (f32, f32, f32) = (0.80, 0.45, 0.08);
const PIGMAN_BODY: (f32, f32, f32) = (0.78, 0.58, 0.58);
const PIGMAN_DARK: (f32, f32, f32) = (0.62, 0.44, 0.44);
const MAGMA_OUTER: (f32, f32, f32) = (0.88, 0.42, 0.10);
const MAGMA_CORE: (f32, f32, f32) = (0.38, 0.14, 0.05);
// Fase 16D (wiki Slime: "animate, green, gelatinous, ... cube";
// paleta original propia — los assets de Mojang no se distribuyen).
const SLIME_OUTER: (f32, f32, f32) = (0.36, 0.78, 0.28);
const SLIME_CORE: (f32, f32, f32) = (0.16, 0.44, 0.14);
const FIREBALL_GHAST: (f32, f32, f32) = (0.95, 0.55, 0.12);
const FIREBALL_BLAZE: (f32, f32, f32) = (0.98, 0.80, 0.20);
// Fase 14B (wiki Enderman: "black creature ... glowing purple eyes";
// paleta original propia — los assets de Mojang no se distribuyen).
const ENDER_BODY: (f32, f32, f32) = (0.05, 0.05, 0.08);
const ENDER_EYE: (f32, f32, f32) = (0.72, 0.30, 0.95);
// Fase 14C (wiki Ender Dragon / End Crystal): paleta ORIGINAL propia
// (negro-púrpura del dragón + cristal púrpura; los assets de Mojang no
// se distribuyen).
const DRAGON_BODY: (f32, f32, f32) = (0.09, 0.06, 0.13);
const DRAGON_WING: (f32, f32, f32) = (0.14, 0.09, 0.19);
const DRAGON_EYE: (f32, f32, f32) = (0.85, 0.35, 0.98);
const DRAGON_CRYSTAL: (f32, f32, f32) = (0.55, 0.25, 0.78);
const DRAGON_CRYSTAL_CORE: (f32, f32, f32) = (0.92, 0.82, 0.97);
// Fase 22A (wiki Squid_2011): paleta ORIGINAL azul-grisácea del
// calamar (los assets de Mojang no se distribuyen — diseño de cajas
// propio: manto + 8 tentáculos con animación de apertura/cierre).
const SQUID_BODY: (f32, f32, f32) = (0.38, 0.42, 0.52);
const SQUID_DARK: (f32, f32, f32) = (0.26, 0.30, 0.40);
const SQUID_TENTACLE: (f32, f32, f32) = (0.30, 0.34, 0.44);
// Proyectiles del jugador: perla (verde azulado) y ojo (púrpura).
const PEARL_COL: (f32, f32, f32) = (0.20, 0.75, 0.70);
const EYE_THROWN_COL: (f32, f32, f32) = (0.55, 0.25, 0.78);

#[inline]
fn col(t: (f32, f32, f32)) -> Color {
    Color::new(t.0, t.1, t.2, 1.0)
}

// ------------------------------------------------------------------
// Modelo de jugador remoto (skin básica original, sin assets Mojang)
// ------------------------------------------------------------------

/// Ejes del cuerpo para un yaw: [derecha, arriba, espalda]. `forward` es
/// `-back` (yaw 0 mira hacia -Z, como `Player::forward`).
#[inline]
fn player_axes(yaw: f32) -> [Vec3; 3] {
    let (s, c) = yaw.sin_cos();
    [vec3(c, 0.0, s), vec3(0.0, 1.0, 0.0), vec3(-s, 0.0, c)]
}

/// Ejes de la cabeza con pitch (positivo = mirar arriba): rota alrededor
/// del eje derecha del cuerpo.
#[inline]
fn player_head_axes(yaw: f32, pitch: f32) -> [Vec3; 3] {
    let [right, up, back] = player_axes(yaw);
    let forward = -back;
    let (sp, cp) = pitch.sin_cos();
    let up_h = up * cp - forward * sp;
    let back_h = back * cp - up * sp;
    [right, up_h, back_h]
}

/// Ejes de un brazo/pierna que cuelga del pivote y gira `angle` radianes
/// alrededor del eje derecha (positivo = extremo hacia delante).
#[inline]
fn player_limb_axes(yaw: f32, angle: f32) -> [Vec3; 3] {
    let [right, up, back] = player_axes(yaw);
    let forward = -back;
    let (sa, ca) = angle.sin_cos();
    let up_rot = up * ca - forward * sa;
    let back_rot = back * ca - up * sa;
    [right, up_rot, back_rot]
}

/// Empuja una caja orientada por `axes` (derecha, arriba, espalda; base
/// dextrógira) a la malla de colores `verts/indices`, con sombreado por
/// cara según la dirección de la luz.
fn push_player_box(
    verts: &mut Vec<macroquad::models::Vertex>,
    indices: &mut Vec<u16>,
    center: Vec3,
    axes: [Vec3; 3],
    half: Vec3,
    color: Color,
) {
    let light = vec3(0.35, 0.85, 0.40).normalize();
    // (eje normal, signo, eje u, eje v) con u × v = normal exterior.
    let faces: [(usize, f32, usize, usize); 6] = [
        (0, 1.0, 1, 2),
        (0, -1.0, 2, 1),
        (1, 1.0, 2, 0),
        (1, -1.0, 0, 2),
        (2, 1.0, 0, 1),
        (2, -1.0, 1, 0),
    ];
    for (n_ix, sign, u_ix, v_ix) in faces {
        let normal = axes[n_ix] * sign;
        let n_half = match n_ix {
            0 => half.x,
            1 => half.y,
            _ => half.z,
        };
        let u_half = match u_ix {
            0 => half.x,
            1 => half.y,
            _ => half.z,
        };
        let v_half = match v_ix {
            0 => half.x,
            1 => half.y,
            _ => half.z,
        };
        let c = center + normal * n_half;
        let u = axes[u_ix];
        let v = axes[v_ix];
        let p0 = c - u * u_half - v * v_half;
        let p1 = c + u * u_half - v * v_half;
        let p2 = c + u * u_half + v * v_half;
        let p3 = c - u * u_half + v * v_half;
        let shade = 0.58 + 0.42 * normal.dot(light).max(0.0);
        let col = Color::new(color.r * shade, color.g * shade, color.b * shade, 1.0);
        let base = verts.len() as u16;
        for p in [p0, p1, p2, p3] {
            verts.push(macroquad::models::Vertex::new2(p, vec2(0.0, 0.0), col));
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// Proyecta un punto del mundo a pantalla con la cámara 3D actual.
/// Devuelve `None` si queda detrás de la cámara o fuera del frustum.
fn project_world_to_screen(cam: &Camera3D, p: Vec3, sw: f32, sh: f32) -> Option<Vec2> {
    if sw <= 0.0 || sh <= 0.0 {
        return None;
    }
    let aspect = sw / sh;
    let view = Mat4::look_at_rh(cam.position, cam.target, cam.up);
    let proj = Mat4::perspective_rh_gl(cam.fovy, aspect, cam.z_near, cam.z_far);
    let clip = proj * view * Vec4::new(p.x, p.y, p.z, 1.0);
    if clip.w <= 0.01 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    if ndc.x < -1.1 || ndc.x > 1.1 || ndc.y < -1.1 || ndc.y > 1.1 || ndc.z < -1.0 || ndc.z > 1.0 {
        return None;
    }
    Some(vec2(
        (ndc.x * 0.5 + 0.5) * sw,
        (0.5 - ndc.y * 0.5) * sh,
    ))
}

/// Partes del modelo de un mob: (offset, tamaño, color) en espacio local.
fn mob_parts(m: &mobs::Mob) -> Vec<(Vec3, Vec3, Color)> {
    use mobs::MobKind;
    let mut p: Vec<(Vec3, Vec3, Color)> = Vec::new();
    match m.kind {
        MobKind::Pig => {
            for &(lx, lz) in &[(-0.22f32, -0.28f32), (0.22, -0.28), (-0.22, 0.28), (0.22, 0.28)] {
                p.push((vec3(lx, 0.15, lz), vec3(0.18, 0.30, 0.18), col(PIG_DARK)));
            }
            p.push((vec3(0.0, 0.51, 0.0), vec3(0.62, 0.42, 0.85), col(PIG_BODY)));
            // Fase 18D (ROADMAP 18D §3.8): silla sobre el lomo del
            // cerdo ENSILLADO (mismo patrón que `sheared` en la
            // oveja; la escala del bebé la aplica draw_mob_model).
            if m.saddled {
                p.push((vec3(0.0, 0.76, 0.0), vec3(0.40, 0.10, 0.44), col(SADDLE_COL)));
            }
            p.push((vec3(0.0, 0.62, 0.55), vec3(0.42, 0.40, 0.36), col(PIG_BODY)));
            p.push((vec3(0.0, 0.56, 0.76), vec3(0.20, 0.14, 0.08), col(PIG_DARK)));
            p.push((vec3(-0.13, 0.72, 0.735), vec3(0.07, 0.07, 0.02), col(EYE_DARK)));
            p.push((vec3(0.13, 0.72, 0.735), vec3(0.07, 0.07, 0.02), col(EYE_DARK)));
            p.push((vec3(-0.14, 0.86, 0.50), vec3(0.10, 0.10, 0.06), col(PIG_DARK)));
            p.push((vec3(0.14, 0.86, 0.50), vec3(0.10, 0.10, 0.06), col(PIG_DARK)));
        }
        MobKind::Sheep => {
            for &(lx, lz) in &[(-0.20f32, -0.26f32), (0.20, -0.26), (-0.20, 0.26), (0.20, 0.26)] {
                p.push((vec3(lx, 0.20, lz), vec3(0.16, 0.40, 0.16), col(SHEEP_FACE)));
            }
            if m.sheared {
                // Esquilada: cuerpo más fino y rosado (wiki Shears).
                p.push((vec3(0.0, 0.50, 0.0), vec3(0.60, 0.34, 0.82), col(SHEEP_SHORN)));
            } else {
                // Fase 22B (ROADMAP 22B §3.1): el cuerpo NO esquilado
                // se TIÑE con el color de la lana de la oveja (data
                // value 0-15; mask defensivo — el color siempre nace
                // en 0..=15).
                p.push((
                    vec3(0.0, 0.62, 0.0),
                    vec3(0.66, 0.55, 0.90),
                    col(SHEEP_WOOL_COLORS[(m.color & 15) as usize]),
                ));
            }
            p.push((vec3(0.0, 0.72, 0.58), vec3(0.34, 0.34, 0.30), col(SHEEP_FACE)));
            p.push((vec3(-0.10, 0.78, 0.735), vec3(0.06, 0.06, 0.02), col(EYE_DARK)));
            p.push((vec3(0.10, 0.78, 0.735), vec3(0.06, 0.06, 0.02), col(EYE_DARK)));
        }
        MobKind::Cow => {
            for &(lx, lz) in &[(-0.22f32, -0.28f32), (0.22, -0.28), (-0.22, 0.28), (0.22, 0.28)] {
                p.push((vec3(lx, 0.22, lz), vec3(0.18, 0.45, 0.18), col(COW_DARK)));
            }
            p.push((vec3(0.0, 0.70, 0.0), vec3(0.64, 0.50, 0.90), col(COW_BODY)));
            p.push((vec3(0.16, 0.82, -0.10), vec3(0.30, 0.26, 0.34), col(COW_WHITE)));
            p.push((vec3(0.0, 0.78, 0.58), vec3(0.40, 0.40, 0.34), col(COW_BODY)));
            p.push((vec3(0.0, 0.70, 0.78), vec3(0.24, 0.16, 0.06), col(COW_WHITE)));
            p.push((vec3(-0.14, 0.88, 0.755), vec3(0.07, 0.07, 0.02), col(EYE_DARK)));
            p.push((vec3(0.14, 0.88, 0.755), vec3(0.07, 0.07, 0.02), col(EYE_DARK)));
        }
        MobKind::Chicken => {
            p.push((vec3(-0.08, 0.10, 0.0), vec3(0.06, 0.20, 0.06), col(CHICK_ORANGE)));
            p.push((vec3(0.08, 0.10, 0.0), vec3(0.06, 0.20, 0.06), col(CHICK_ORANGE)));
            p.push((vec3(0.0, 0.37, 0.0), vec3(0.30, 0.35, 0.45), col(CHICK_WHITE)));
            p.push((vec3(-0.17, 0.40, 0.0), vec3(0.04, 0.20, 0.30), col(CHICK_WHITE)));
            p.push((vec3(0.17, 0.40, 0.0), vec3(0.04, 0.20, 0.30), col(CHICK_WHITE)));
            p.push((vec3(0.0, 0.62, 0.18), vec3(0.18, 0.20, 0.18), col(CHICK_WHITE)));
            p.push((vec3(0.0, 0.60, 0.30), vec3(0.10, 0.06, 0.08), col(CHICK_ORANGE)));
            p.push((vec3(0.0, 0.75, 0.18), vec3(0.05, 0.08, 0.12), col(CHICK_RED)));
            p.push((vec3(-0.07, 0.66, 0.275), vec3(0.04, 0.04, 0.02), col(EYE_DARK)));
            p.push((vec3(0.07, 0.66, 0.275), vec3(0.04, 0.04, 0.02), col(EYE_DARK)));
        }
        MobKind::Zombie => {
            p.push((vec3(-0.12, 0.36, 0.0), vec3(0.20, 0.72, 0.20), col(ZOMBIE_PANTS)));
            p.push((vec3(0.12, 0.36, 0.0), vec3(0.20, 0.72, 0.20), col(ZOMBIE_PANTS)));
            p.push((vec3(0.0, 1.02, 0.0), vec3(0.48, 0.60, 0.24), col(ZOMBIE_SHIRT)));
            // Brazos extendidos hacia delante (pose clásica del zombi).
            p.push((vec3(-0.33, 1.18, 0.32), vec3(0.18, 0.18, 0.55), col(ZOMBIE_SKIN)));
            p.push((vec3(0.33, 1.18, 0.32), vec3(0.18, 0.18, 0.55), col(ZOMBIE_SKIN)));
            p.push((vec3(0.0, 1.56, 0.0), vec3(0.44, 0.44, 0.44), col(ZOMBIE_SKIN)));
            p.push((vec3(-0.11, 1.60, 0.225), vec3(0.08, 0.08, 0.02), col(EYE_DARK)));
            p.push((vec3(0.11, 1.60, 0.225), vec3(0.08, 0.08, 0.02), col(EYE_DARK)));
            p.push((vec3(0.0, 1.46, 0.225), vec3(0.14, 0.05, 0.02), col(EYE_DARK)));
        }
        MobKind::Skeleton => {
            p.push((vec3(-0.10, 0.36, 0.0), vec3(0.14, 0.72, 0.14), col(BONE_WHITE)));
            p.push((vec3(0.10, 0.36, 0.0), vec3(0.14, 0.72, 0.14), col(BONE_WHITE)));
            p.push((vec3(0.0, 1.00, 0.0), vec3(0.40, 0.56, 0.20), col(BONE_WHITE)));
            p.push((vec3(-0.28, 1.15, 0.28), vec3(0.12, 0.12, 0.50), col(BONE_WHITE)));
            p.push((vec3(0.28, 1.15, 0.28), vec3(0.12, 0.12, 0.50), col(BONE_WHITE)));
            p.push((vec3(0.0, 1.52, 0.0), vec3(0.40, 0.40, 0.40), col(BONE_WHITE)));
            p.push((vec3(-0.10, 1.56, 0.205), vec3(0.08, 0.08, 0.02), col(EYE_DARK)));
            p.push((vec3(0.10, 1.56, 0.205), vec3(0.08, 0.08, 0.02), col(EYE_DARK)));
        }
        MobKind::Creeper => {
            for &(lx, lz) in &[(-0.14f32, -0.16f32), (0.14, -0.16), (-0.14, 0.16), (0.14, 0.16)] {
                p.push((vec3(lx, 0.13, lz), vec3(0.18, 0.26, 0.18), col(CREEPER_LEG)));
            }
            p.push((vec3(0.0, 0.68, 0.0), vec3(0.40, 0.84, 0.32), col(CREEPER_GREEN)));
            p.push((vec3(0.0, 1.38, 0.0), vec3(0.50, 0.50, 0.50), col(CREEPER_GREEN)));
            // Cara clásica: dos ojos + boca con dos patas.
            p.push((vec3(-0.11, 1.46, 0.255), vec3(0.12, 0.12, 0.02), col(CREEPER_DARK)));
            p.push((vec3(0.11, 1.46, 0.255), vec3(0.12, 0.12, 0.02), col(CREEPER_DARK)));
            p.push((vec3(0.0, 1.32, 0.255), vec3(0.14, 0.16, 0.02), col(CREEPER_DARK)));
            p.push((vec3(-0.10, 1.20, 0.255), vec3(0.06, 0.10, 0.02), col(CREEPER_DARK)));
            p.push((vec3(0.10, 1.20, 0.255), vec3(0.06, 0.10, 0.02), col(CREEPER_DARK)));
        }
        MobKind::Spider => {
            p.push((vec3(0.0, 0.45, -0.15), vec3(0.70, 0.40, 0.80), col(SPIDER_BODY)));
            p.push((vec3(0.0, 0.42, 0.38), vec3(0.40, 0.35, 0.35), col(SPIDER_BODY)));
            p.push((vec3(-0.10, 0.48, 0.56), vec3(0.07, 0.07, 0.02), col(SPIDER_EYE_RED)));
            p.push((vec3(0.10, 0.48, 0.56), vec3(0.07, 0.07, 0.02), col(SPIDER_EYE_RED)));
            for &lz in &[-0.35f32, -0.12, 0.12, 0.35] {
                p.push((vec3(-0.52, 0.30, lz), vec3(0.44, 0.07, 0.07), col(SPIDER_LEG)));
                p.push((vec3(0.52, 0.30, lz), vec3(0.44, 0.07, 0.07), col(SPIDER_LEG)));
            }
        }
        // ---- Fase 13D: mobs del Nether (diseños de cajas originales;
        // wiki Ghast: cuerpo 4×4×4 + 9 tentáculos; wiki Blaze; wiki
        // Zombified Piglin; wiki Magma Cube). ----
        MobKind::Ghast => {
            // Cuerpo 4×4×4 (wiki Ghast: "4x4x4 blocks large") con
            // falda inferior y 9 tentáculos (3×3) colgando.
            p.push((vec3(0.0, 2.80, 0.0), vec3(3.60, 2.00, 3.60), col(GHAST_BODY)));
            p.push((vec3(0.0, 1.70, 0.0), vec3(2.80, 0.70, 2.80), col(GHAST_BODY)));
            for &tx in &[-0.95f32, 0.0, 0.95] {
                for &tz in &[-0.95f32, 0.0, 0.95] {
                    p.push((vec3(tx, 0.65, tz), vec3(0.24, 1.20, 0.24), col(GHAST_TENTACLE)));
                }
            }
            // Cara: ojos oscuros + boca (frente local +Z).
            p.push((vec3(-0.60, 3.00, 1.83), vec3(0.34, 0.40, 0.06), col(EYE_DARK)));
            p.push((vec3(0.60, 3.00, 1.83), vec3(0.34, 0.40, 0.06), col(EYE_DARK)));
            p.push((vec3(0.0, 2.45, 1.83), vec3(0.55, 0.20, 0.06), col(EYE_DARK)));
        }
        MobKind::Blaze => {
            // Cabeza + torso + 4 piernas de varilla + anillo de varas
            // de blaze (wiki Blaze: criatura de fuego amarilla).
            p.push((vec3(0.0, 1.55, 0.0), vec3(0.52, 0.50, 0.52), col(BLAZE_BODY)));
            p.push((vec3(-0.12, 1.58, 0.27), vec3(0.10, 0.10, 0.02), col(EYE_DARK)));
            p.push((vec3(0.12, 1.58, 0.27), vec3(0.10, 0.10, 0.02), col(EYE_DARK)));
            p.push((vec3(0.0, 1.00, 0.0), vec3(0.36, 0.60, 0.36), col(BLAZE_DARK)));
            for &(lx, lz) in &[(-0.13f32, -0.13f32), (0.13, -0.13), (-0.13, 0.13), (0.13, 0.13)] {
                p.push((vec3(lx, 0.35, lz), vec3(0.09, 0.70, 0.09), col(BLAZE_DARK)));
            }
            // Varas giratorias (simplificación estática del anillo).
            p.push((vec3(-0.38, 1.05, 0.0), vec3(0.07, 0.55, 0.07), col(BLAZE_BODY)));
            p.push((vec3(0.38, 1.05, 0.0), vec3(0.07, 0.55, 0.07), col(BLAZE_BODY)));
            p.push((vec3(0.0, 1.05, -0.38), vec3(0.07, 0.55, 0.07), col(BLAZE_BODY)));
            p.push((vec3(0.0, 1.05, 0.38), vec3(0.07, 0.55, 0.07), col(BLAZE_BODY)));
        }
        MobKind::ZombiePigman => {
            // Cuerpo de puerco con rasgos de zombie (wiki Zombified
            // Piglin): tono rosado-verdish, hocico, orejas y brazos
            // caídos.
            for &(lx, lz) in &[(-0.18f32, -0.26f32), (0.18, -0.26), (-0.18, 0.26), (0.18, 0.26)] {
                p.push((vec3(lx, 0.16, lz), vec3(0.16, 0.32, 0.16), col(PIGMAN_DARK)));
            }
            p.push((vec3(0.0, 0.55, 0.0), vec3(0.58, 0.46, 0.86), col(PIGMAN_BODY)));
            p.push((vec3(0.0, 0.66, 0.56), vec3(0.42, 0.42, 0.36), col(PIGMAN_BODY)));
            p.push((vec3(0.0, 0.60, 0.76), vec3(0.20, 0.14, 0.08), col(PIGMAN_DARK)));
            p.push((vec3(-0.13, 0.76, 0.735), vec3(0.07, 0.07, 0.02), col(EYE_DARK)));
            p.push((vec3(0.13, 0.76, 0.735), vec3(0.07, 0.07, 0.02), col(EYE_DARK)));
            p.push((vec3(-0.15, 0.90, 0.50), vec3(0.10, 0.12, 0.06), col(PIGMAN_DARK)));
            p.push((vec3(0.15, 0.90, 0.50), vec3(0.10, 0.12, 0.06), col(PIGMAN_DARK)));
            // Brazos caídos de zombie (frente local +Z).
            p.push((vec3(-0.36, 0.62, 0.30), vec3(0.14, 0.14, 0.44), col(PIGMAN_BODY)));
            p.push((vec3(0.36, 0.62, 0.30), vec3(0.14, 0.14, 0.44), col(PIGMAN_BODY)));
        }
        MobKind::MagmaCube => {
            // Cubo de magma: cáscara naranja + núcleo oscuro. El
            // tamaño lo aplica draw_mob_model (m.size: 0/1/2).
            let s = 2.0f32; // gran base (wiki Magma Cube: Big 2×2×2).
            p.push((vec3(0.0, s * 0.5, 0.0), vec3(s, s, s), col(MAGMA_OUTER)));
            p.push((vec3(0.0, s * 0.5, 0.0), vec3(s * 0.55, s * 0.55, s * 0.55), col(MAGMA_CORE)));
        }
        MobKind::Slime => {
            // Fase 16D (wiki Slime: "green, gelatinous ... cube" +
            // trivia "the large, cartoonish face"): diseño de cajas
            // ORIGINAL siguiendo el patrón Magma Cube — cáscara verde
            // (lado base 2.4 = BIG de la galería wiki Slime 2011) +
            // núcleo interior oscuro + dos ojitos en la cara frontal
            // local (+Z). El tamaño lo aplica draw_mob_model
            // (m.size: 0-3 → 0.6/1.2/2.4/4.8). No se copian las
            // texturas de Mojang.
            let s = 2.4f32;
            p.push((vec3(0.0, s * 0.5, 0.0), vec3(s, s, s), col(SLIME_OUTER)));
            p.push((vec3(0.0, s * 0.5, 0.0), vec3(s * 0.55, s * 0.55, s * 0.55), col(SLIME_CORE)));
            // Ojitos frontales (protruyen 0.05 de la cara).
            p.push((vec3(-0.38, s * 0.62, s * 0.5 + 0.02), vec3(0.16, 0.16, 0.06), col(EYE_DARK)));
            p.push((vec3(0.38, s * 0.62, s * 0.5 + 0.02), vec3(0.16, 0.16, 0.06), col(EYE_DARK)));
        }
        MobKind::Enderman => {
            // Fase 14B (wiki Enderman): "a 3 block-high, black creature
            // with long arms and legs, glowing purple eyes". Diseño de
            // cajas ORIGINAL proporcional a su hitbox 0.6×0.6×2.9:
            // piernas largas (0→1.30), torso (1.30→2.36), brazos col
            // hasta las rodillas, cabeza con ojos púrpuras brillantes
            // en la cara frontal (+Z).
            let body = col(ENDER_BODY);
            for lx in [-0.11f32, 0.11] {
                p.push((vec3(lx, 0.65, 0.0), vec3(0.14, 1.30, 0.14), body));
            }
            p.push((vec3(0.0, 1.83, 0.0), vec3(0.34, 1.05, 0.22), body));
            for lx in [-0.25f32, 0.25] {
                p.push((vec3(lx, 1.62, 0.0), vec3(0.12, 1.35, 0.12), body));
            }
            p.push((vec3(0.0, 2.66, 0.0), vec3(0.40, 0.42, 0.40), body));
            let eye = col(ENDER_EYE);
            for lx in [-0.10f32, 0.10] {
                p.push((vec3(lx, 2.70, 0.21), vec3(0.10, 0.06, 0.03), eye));
            }
        }
        MobKind::EnderDragon => {
            // Fase 14C (wiki Ender Dragon): "a huge black dragon with
            // purple eyes" — modelo de cajas ORIGINAL (6 extremidades:
            // 2 alas, 2 piernas y 2 brazos — trivia wiki). Hitbox
            // 5×3×5; frente local +Z. Cuerpo alargado + cabeza + ojos
            // púrpuras brillantes + alas planas anchas + cola.
            let body = col(DRAGON_BODY);
            let wing = col(DRAGON_WING);
            // Torso alargado a lo largo de Z.
            p.push((vec3(0.0, 1.9, -0.2), vec3(1.5, 1.3, 3.0), body));
            // Cuello + cabeza hacia el frente (+Z).
            p.push((vec3(0.0, 2.2, 1.6), vec3(1.0, 0.9, 1.2), body));
            p.push((vec3(0.0, 2.3, 2.5), vec3(1.2, 0.9, 1.0), body));
            // Ojos púrpuras en la cara frontal de la cabeza.
            let eye = col(DRAGON_EYE);
            for lx in [-0.35f32, 0.35] {
                p.push((vec3(lx, 2.45, 3.01), vec3(0.28, 0.16, 0.04), eye));
            }
            // Alas: cajas planas y anchas a los lados (X).
            for lx in [-1.8f32, 1.8] {
                p.push((vec3(lx, 2.4, -0.3), vec3(2.0, 0.22, 1.7), wing));
            }
            // Piernas (atrás, -Z) y brazos (adelante, +Z).
            for lx in [-0.55f32, 0.55] {
                p.push((vec3(lx, 0.7, -1.3), vec3(0.5, 1.4, 0.5), body));
                p.push((vec3(lx, 1.0, 1.1), vec3(0.4, 1.0, 0.4), body));
            }
            // Cola (detrás, -Z).
            p.push((vec3(0.0, 1.7, -2.2), vec3(0.6, 0.6, 1.6), body));
        }
        MobKind::EndCrystal => {
            // Fase 14C (wiki End Crystal): cristal púrpura flotante
            // sobre el remate de bedrock del pilar. Diseño de cajas
            // ORIGINAL: núcleo brillante + capa púrpura (gira con el
            // yaw, que el paso especial anima).
            p.push((vec3(0.0, 0.45, 0.0), vec3(0.5, 0.7, 0.5), col(DRAGON_CRYSTAL)));
            p.push((vec3(0.0, 0.45, 0.0), vec3(0.26, 0.5, 0.26), col(DRAGON_CRYSTAL_CORE)));
        }
        MobKind::Squid => {
            // Fase 22A (wiki Squid_2011 «the squid's tentacles open
            // and close, giving them an appearance of pushing
            // themselves forward»; ROADMAP 22A §3.1): modelo de cajas
            // ORIGINAL — manto ~0.75×0.85×0.75 + OCHO tentáculos finos
            // (0.08×0.45×0.08) en rejilla 4×2 bajo el manto.
            // `pos` = centro de los pies = base de los tentáculos.
            // Animación de apertura/cierre: la APERTURA de los
            // tentáculos oscila con la edad del mob (m.age — runtime,
            // determinista por mob); en tierra (inmóvil) la animación
            // se congela suave igual (ciclo continuo — simplificación
            // documentada).
            let phase = (m.age as f32 * 0.12).sin();
            let spread = 0.70 + 0.30 * phase; // 0.40..1.00
            // Tentáculos (rejilla 4×2 bajo el manto; la separación en
            // X se abre/cierra con `spread`).
            for &lx in &[-0.27f32, -0.09, 0.09, 0.27] {
                for &lz in &[-0.135f32, 0.135] {
                    p.push((
                        vec3(lx * spread, 0.225, lz),
                        vec3(0.08, 0.45, 0.08),
                        col(SQUID_TENTACLE),
                    ));
                }
            }
            // Manto (cepellón): caja 0.75×0.85×0.75 sobre los
            // tentáculos (y 0.45..1.30).
            p.push((vec3(0.0, 0.875, 0.0), vec3(0.75, 0.85, 0.75), col(SQUID_BODY)));
            // Falda oscura en la base del manto (donde nacen los
            // tentáculos).
            p.push((vec3(0.0, 0.50, 0.0), vec3(0.60, 0.10, 0.60), col(SQUID_DARK)));
            // Ojos: dos cajas oscuras en la cara frontal (local +Z).
            p.push((vec3(-0.16, 1.05, 0.385), vec3(0.10, 0.10, 0.03), col(EYE_DARK)));
            p.push((vec3(0.16, 1.05, 0.385), vec3(0.10, 0.10, 0.03), col(EYE_DARK)));
        }
    }
    p
}

/// Dibuja un mob como una malla de cajas rotadas por su yaw (frente local
/// +Z mapeado a la dirección frontal del motor). `flash` parpadea el
/// creeper en blanco con la mecha; `burning` tiñe de naranja.
/// Añade un disco de sombra de contacto (abanico de 12 triángulos, doble
/// winding) con centro oscuro y borde alfa 0. `cy` es la altura del suelo.
fn push_contact_shadow(
    verts: &mut Vec<macroquad::models::Vertex>,
    indices: &mut Vec<u16>,
    cx: f32,
    cy: f32,
    cz: f32,
    radius: f32,
    alpha: f32,
) {
    if alpha <= 0.01 || radius <= 0.01 {
        return;
    }
    let base = verts.len() as u16;
    let center = Color::new(0.01, 0.015, 0.02, alpha);
    let edge = Color::new(0.01, 0.015, 0.02, 0.0);
    verts.push(macroquad::models::Vertex::new2(
        vec3(cx, cy, cz),
        vec2(0.0, 0.5),
        center,
    ));
    let segs: u16 = 12;
    for i in 0..segs {
        let a = std::f32::consts::TAU * i as f32 / segs as f32;
        verts.push(macroquad::models::Vertex::new2(
            vec3(cx + a.cos() * radius, cy, cz + a.sin() * radius),
            vec2(0.0, 0.0),
            edge,
        ));
    }
    for i in 0..segs {
        let a = base + 1 + i;
        let b = base + 1 + ((i + 1) % segs);
        // Doble winding: visible desde ambos lados aunque haya culling.
        indices.extend_from_slice(&[base, a, b, base, b, a]);
    }
}

fn draw_mob_model(m: &mobs::Mob, flash: bool, pos: Vec3, yaw: f32, hurt_t: f32) {
    let parts = mob_parts(m);
    let mut scale = if m.baby { 0.5 } else { 1.0 };
    // Fase 13D: los Magma Cubes varían por tamaño (wiki Magma Cube:
    // Tiny/Small/Big); el modelo base es el GRANDE (2×2×2).
    if m.kind == mobs::MobKind::MagmaCube {
        scale *= [0.2f32, 0.4, 1.0][m.size as usize];
    }
    // Fase 16D: los Slimes varían por tamaño (wiki Slime, galería:
    // Tiny 0.6 / Small 1.2 / Big 2.4 + Huge 4.8 por duplicación); el
    // modelo base es el GRANDE (lado 2.4).
    if m.kind == mobs::MobKind::Slime {
        scale *= [0.25f32, 0.5, 1.0, 2.0][m.size.min(3) as usize];
    }
    // Animación de daño (Fase 4): squash vertical + ensanchado + tinte
    // rojo + inclinación en la dirección del empuje. El golpe hace que el
    // cuerpo se eche hacia atrás y "rebote" visualmente, además del
    // retroceso físico que ya integra `vel.x/z`.
    let hurt = hurt_t.clamp(0.0, 1.0);
    let scale_xz = scale * (1.0 + 0.045 * hurt);
    let scale_y = scale * (1.0 - 0.10 * hurt);
    let lean = mobs::HURT_TILT_RAD.tan() * hurt;
    let (sin, cos) = yaw.sin_cos();
    let mut verts: Vec<macroquad::models::Vertex> = Vec::with_capacity(parts.len() * 24);
    let mut idx: Vec<u16> = Vec::with_capacity(parts.len() * 36);
    for &(off, size, base_col) in &parts {
        let hx = size.x * 0.5 * scale_xz;
        let hy = size.y * 0.5 * scale_y;
        let hz = size.z * 0.5 * scale_xz;
        let cx = off.x * scale_xz;
        let cy = off.y * scale_y;
        let cz = off.z * scale_xz;
        let mut c = base_col;
        if flash {
            c = Color::new(
                c.r + (1.0 - c.r) * 0.75,
                c.g + (1.0 - c.g) * 0.75,
                c.b + (1.0 - c.b) * 0.75,
                1.0,
            );
        } else if m.burning {
            c = Color::new(c.r * 0.65 + 0.35, c.g * 0.45 + 0.10, c.b * 0.30, 1.0);
        }
        if hurt > 0.0 {
            // Destaque rojo/blanco del golpe (como el flash de daño clásico).
            let k = (hurt * 1.15).min(1.0);
            c = Color::new(
                c.r + (1.0 - c.r) * 0.58 * k,
                c.g + (0.30 - c.g) * 0.58 * k,
                c.b + (0.22 - c.b) * 0.58 * k,
                1.0,
            );
        }
        for d in 0..6 {
            let shade = BOX_SHADE[d] / 255.0;
            let base = verts.len() as u16;
            for &(sx, sy, sz) in &BOX_FACE_SIGNS[d] {
                let lx = cx + sx * hx;
                let ly = cy + sy * hy;
                let lz = cz + sz * hz;
                // Rotación Y: local +Z -> frontal (sin yaw, −cos yaw).
                let wx0 = lx * cos + lz * sin;
                let wz0 = lx * sin - lz * cos;
                // Inclinación de daño: shear hacia atrás proporcional a la
                // altura sobre los pies (los pies quedan anclados al suelo).
                let wx = pos.x + wx0 + m.hurt_dir.x * ly * lean;
                let wz = pos.z + wz0 + m.hurt_dir.z * ly * lean;
                let wy = pos.y + ly;
                verts.push(macroquad::models::Vertex::new2(
                    vec3(wx, wy, wz),
                    vec2(0.0, 0.0),
                    Color::new(c.r * shade, c.g * shade, c.b * shade, 1.0),
                ));
            }
            idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    let mesh = macroquad::models::Mesh {
        vertices: verts,
        indices: idx,
        texture: None,
    };
    draw_mesh(&mesh);
}

/// Modelo de vagoneta (Fase 12B/12C; wiki Minecart): cajas ORIGINALES —
/// base oscura (chasis/ejes) + cuerpo trapezoide de hierro. La vagoneta
/// con horno (wiki Minecart with Furnace) lleva una caja de horno arriba;
/// con combustible, la caja de fuego briza en naranja. La vagoneta con
/// cofre (wiki Minecart with Chest) lleva un cofre de madera arriba:
/// caja marrón + banda oscura + herradura gris (paleta de la textura del
/// cofre, diseño de cajas original).
fn draw_cart_model(c: &minecarts::Cart) {
    let iron = Color::new(0.62, 0.62, 0.66, 1.0);
    let iron_dark = Color::new(0.40, 0.40, 0.44, 1.0);
    // Caja ABIERTA POR ARRIBA (hueco interior visible): chasis, suelo y
    // cuatro paredes finas — antes era un cubo cerrado y el jugador
    // parecía ir sentado encima de una caja maciza.
    let mut parts: Vec<(Vec3, Vec3, Color)> = vec![
        (vec3(0.0, 0.09, 0.0), vec3(0.70, 0.10, 0.70), iron_dark),
        // Suelo interior (oscuro) y paredes laterales de hierro.
        (vec3(0.0, 0.21, 0.0), vec3(0.80, 0.05, 0.80), iron_dark),
        (vec3(0.0, 0.415, 0.405), vec3(0.88, 0.37, 0.07), iron),
        (vec3(0.0, 0.415, -0.405), vec3(0.88, 0.37, 0.07), iron),
        (vec3(0.405, 0.415, 0.0), vec3(0.07, 0.37, 0.74), iron),
        (vec3(-0.405, 0.415, 0.0), vec3(0.07, 0.37, 0.74), iron),
    ];
    if c.kind == CartKind::Furnace {
        parts.push((
            vec3(0.0, 0.78, 0.0),
            vec3(0.60, 0.42, 0.60),
            Color::new(0.30, 0.30, 0.33, 1.0),
        ));
        if c.fuel > 0 {
            // Caja de fuego encendida (cara frontal del horno).
            parts.push((
                vec3(0.0, 0.72, 0.31),
                vec3(0.30, 0.22, 0.02),
                Color::new(1.0, 0.62, 0.15, 1.0),
            ));
        }
    }
    if c.kind == CartKind::Chest {
        // Cofre de madera: cuerpo + banda oscura + herradura frontal.
        parts.push((
            vec3(0.0, 0.78, 0.0),
            vec3(0.66, 0.42, 0.66),
            Color::new(0.55, 0.38, 0.20, 1.0),
        ));
        parts.push((
            vec3(0.0, 0.90, 0.0),
            vec3(0.68, 0.07, 0.68),
            Color::new(0.33, 0.22, 0.11, 1.0),
        ));
        parts.push((
            vec3(0.0, 0.80, 0.34),
            vec3(0.12, 0.14, 0.03),
            Color::new(0.72, 0.72, 0.76, 1.0),
        ));
    }
    let mut verts: Vec<macroquad::models::Vertex> = Vec::with_capacity(parts.len() * 24);
    let mut idx: Vec<u16> = Vec::with_capacity(parts.len() * 36);
    for &(off, size, base_col) in &parts {
        let hx = size.x * 0.5;
        let hy = size.y * 0.5;
        let hz = size.z * 0.5;
        for d in 0..6 {
            let shade = BOX_SHADE[d] / 255.0;
            let base = verts.len() as u16;
            for &(sx, sy, sz) in &BOX_FACE_SIGNS[d] {
                verts.push(macroquad::models::Vertex::new2(
                    vec3(
                        c.pos.x + off.x + sx * hx,
                        c.pos.y + off.y + sy * hy,
                        c.pos.z + off.z + sz * hz,
                    ),
                    vec2(0.0, 0.0),
                    Color::new(base_col.r * shade, base_col.g * shade, base_col.b * shade, 1.0),
                ));
            }
            idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    let mesh = macroquad::models::Mesh {
        vertices: verts,
        indices: idx,
        texture: None,
    };
    draw_mesh(&mesh);
}
/// Wireframe del bloque apuntado (12 aristas, ligeramente inflado para evitar
/// z-fighting con las caras).
fn draw_block_outline(x: i32, y: i32, z: i32) {
    let e = 0.01f32;
    let (x0, y0, z0) = (x as f32 - e, y as f32 - e, z as f32 - e);
    let (x1, y1, z1) = (x as f32 + 1.0 + e, y as f32 + 1.0 + e, z as f32 + 1.0 + e);
    let c = Color::new(0.05, 0.05, 0.05, 0.85);

    let v = |x: f32, y: f32, z: f32| vec3(x, y, z);
    // Cuatro aristas horizontales inferiores y superiores.
    let bottom = [
        (v(x0, y0, z0), v(x1, y0, z0)),
        (v(x1, y0, z0), v(x1, y0, z1)),
        (v(x1, y0, z1), v(x0, y0, z1)),
        (v(x0, y0, z1), v(x0, y0, z0)),
    ];
    let top = [
        (v(x0, y1, z0), v(x1, y1, z0)),
        (v(x1, y1, z0), v(x1, y1, z1)),
        (v(x1, y1, z1), v(x0, y1, z1)),
        (v(x0, y1, z1), v(x0, y1, z0)),
    ];
    let verticals = [
        (v(x0, y0, z0), v(x0, y1, z0)),
        (v(x1, y0, z0), v(x1, y1, z0)),
        (v(x1, y0, z1), v(x1, y1, z1)),
        (v(x0, y0, z1), v(x0, y1, z1)),
    ];
    for &(a, b) in bottom.iter().chain(top.iter()).chain(verticals.iter()) {
        draw_line_3d(a, b, c);
    }
}

// ---------------------------------------------------------------------------
// Fase 14C — Créditos del End (wiki The End) + barra del jefe.
// ---------------------------------------------------------------------------

/// Separación entre líneas (px) y velocidad de scroll (px/s) de los
/// créditos. El bloque de texto empieza ENTERO bajo la pantalla y
/// sube; termina solo cuando la última línea sale por arriba.
const CREDITS_LINE_H: f32 = 34.0;
const CREDITS_SCROLL_PX_S: f32 = 30.0;

/// Fase 14C: texto ORIGINAL de los créditos del End. NO es el End Poem
/// de Mojang — ese texto es un asset del juego y no se distribuye
/// (simplificación documentada en el ROADMAP 14C; también se recorta
/// su duración: el vanilla tarda ~8 minutos, aquí el texto es breve y
/// la pantalla se salta con Espacio/Enter/clic).
const CREDITS_LINES: [&str; 12] = [
    "El dragón ha caído.",
    "El End exhala, y su cielo por fin se apaga.",
    "",
    "Mundo de bloques, generado píxel a píxel,",
    "con nombres prestados y texturas propias.",
    "",
    "Gracias por construir, minar y explorar.",
    "Gracias por los caminos bajo la tierra",
    "y las torres que alzaste hacia el cielo.",
    "",
    "Esto no es el final: es un umbral.",
    "Vuelve cuando quieras. El mundo te espera.",
];

/// Fase 14C: dibuja el overlay de créditos del End (fondo negro +
/// texto original subiendo). `boot.credits_t` conduce el scroll.
fn draw_credits(boot: &Boot) {
    let w = screen_width();
    let h = screen_height();
    draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 1.0));
    let scroll = boot.credits_t * CREDITS_SCROLL_PX_S;
    for (i, line) in CREDITS_LINES.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        // Corrección C4: la primera línea arranca justo encima de la banda
        // del pie (y = h - 44) y todo el bloque sube desde ahí; las líneas
        // solo se dibujan cuando caben ENTERAS por encima de la banda
        // (h - 36), así nunca se superponen a «Espacio / Enter / clic para
        // saltar» ni aparecen con los descendentes cortados. La primera
        // línea ya es visible en el primer fotograma (antes asomaba bajo el
        // aviso).
        let y = (h - 44.0) + i as f32 * CREDITS_LINE_H - scroll;
        if y < -CREDITS_LINE_H || y > h - 44.0 {
            continue;
        }
        let tw = measure_text(line, None, 22, 1.0).width;
        draw_text(line, (w - tw) * 0.5, y, 22.0, Color::new(0.88, 0.80, 0.96, 1.0));
    }
    // Corrección C4: banda inferior OPACA que reserva el pie para el aviso
    // de salto — las líneas que entran/salen por abajo quedan recortadas
    // por la banda y ya no se superponen a «Espacio / Enter / clic para
    // saltar» (antes ambos textos se mezclaban desde el primer fotograma).
    const HINT_BAND: f32 = 36.0;
    draw_rectangle(0.0, h - HINT_BAND, w, HINT_BAND, Color::new(0.0, 0.0, 0.0, 1.0));
    // Pista de salto (menor, abajo).
    let hint = "Espacio / Enter / clic para saltar";
    let hw = measure_text(hint, None, 17, 1.0).width;
    draw_text(
        hint,
        (w - hw) * 0.5,
        h - 12.0,
        17.0,
        Color::new(0.90, 0.92, 0.98, 1.0),
    );
}

/// Fase 14C (wiki Ender Dragon): barra del JEFE arriba de la pantalla
/// mientras el dragón está vivo (proporción de vida sobre
/// [`mobs::DRAGON_MAX_HEALTH`]). Diseño original: fondo oscuro con
/// borde, relleno púrpura-rosa y etiqueta centrada.
fn draw_boss_bar(hp: i32) {
    let w = screen_width();
    let bar_w = (w * 0.6).max(200.0);
    let bar_h = 14.0;
    let x = (w - bar_w) * 0.5;
    let y = 26.0;
    draw_rectangle(
        x - 2.0,
        y - 2.0,
        bar_w + 4.0,
        bar_h + 4.0,
        Color::new(0.0, 0.0, 0.0, 0.85),
    );
    let frac = (hp as f32 / mobs::DRAGON_MAX_HEALTH as f32).clamp(0.0, 1.0);
    draw_rectangle(x, y, bar_w * frac, bar_h, Color::new(0.78, 0.30, 0.90, 1.0));
    let label = "Ender Dragon";
    let tw = measure_text(label, None, 18, 1.0).width;
    draw_text(
        label,
        (w - tw) * 0.5,
        y - 6.0,
        18.0,
        Color::new(0.98, 0.94, 1.0, 1.0),
    );
}

/// HUD: mira, corazones de vida, hotbar del inventario con iconos y
/// cantidades, nombre del ítem, datos de depuración y pantalla de muerte.
// ----------------------------------------------------------------------
// 17-dic-2026 (pedido del usuario): modelos 3D simples de herramientas en
// la mano. Cajas de colores (sin textura) con sombreado por cara; el
// vértice usa `texture: None` (textura blanca × color de vértice) y el
// material «cutout» del mundo.
// ----------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum HandToolShape {
    Pickaxe,
    Axe,
    Shovel,
    Sword,
    Hoe,
}

/// Forma + color de la cabeza de una herramienta/arma; `None` para ítems
/// que no son herramientas (se siguen dibujando como sprite 2D).
fn hand_tool_style(item: u16) -> Option<(HandToolShape, [f32; 3])> {
    fn mat_color(m: items::Material) -> [f32; 3] {
        match m {
            items::Material::Wood => [0.62, 0.44, 0.22],
            items::Material::Stone => [0.58, 0.58, 0.56],
            items::Material::Iron => [0.86, 0.87, 0.90],
            items::Material::Diamond => [0.30, 0.88, 0.86],
        }
    }
    if let Some(t) = items::tool_of(item) {
        let shape = match t.kind {
            items::ToolKind::Pickaxe => HandToolShape::Pickaxe,
            items::ToolKind::Axe => HandToolShape::Axe,
            items::ToolKind::Shovel => HandToolShape::Shovel,
            items::ToolKind::Sword => HandToolShape::Sword,
        };
        return Some((shape, mat_color(t.material)));
    }
    let hoe = match item {
        items::WOODEN_HOE => Some([0.62, 0.44, 0.22]),
        items::STONE_HOE => Some([0.58, 0.58, 0.56]),
        items::IRON_HOE => Some([0.86, 0.87, 0.90]),
        items::GOLDEN_HOE => Some([0.98, 0.82, 0.22]),
        items::DIAMOND_HOE => Some([0.30, 0.88, 0.86]),
        _ => None,
    };
    hoe.map(|c| (HandToolShape::Hoe, c))
}

/// Empuja una caja alineada con los ejes locales de la herramienta
/// (`ax, ay, az` unitarios en el mundo) con sombreado por cara (luz fija
/// superior-derecha-frontal) y escala [`HAND_TOOL_SCALE`].
#[allow(clippy::too_many_arguments)]
fn push_hand_box(
    verts: &mut Vec<macroquad::models::Vertex>,
    indices: &mut Vec<u16>,
    origin: Vec3,
    ax: Vec3,
    ay: Vec3,
    az: Vec3,
    center: Vec3,
    half: (f32, f32, f32),
    color: [f32; 3],
) {
    let s = HAND_TOOL_SCALE;
    let c = origin + ax * (center.x * s) + ay * (center.y * s) + az * (center.z * s);
    let hx = ax * (half.0 * s);
    let hy = ay * (half.1 * s);
    let hz = az * (half.2 * s);
    // 6 caras: esquinas (sx, sy, sz) y normal local + luz (0.35, 0.8, 0.45).
    const FACES: [([(f32, f32, f32); 4], [f32; 3]); 6] = [
        ([(1., -1., -1.), (1., 1., -1.), (1., 1., 1.), (1., -1., 1.)], [1., 0., 0.]),
        ([(-1., -1., 1.), (-1., 1., 1.), (-1., 1., -1.), (-1., -1., -1.)], [-1., 0., 0.]),
        ([(-1., 1., -1.), (1., 1., -1.), (1., 1., 1.), (-1., 1., 1.)], [0., 1., 0.]),
        ([(-1., -1., -1.), (1., -1., -1.), (1., -1., 1.), (-1., -1., 1.)], [0., -1., 0.]),
        ([(-1., -1., 1.), (1., -1., 1.), (1., 1., 1.), (-1., 1., 1.)], [0., 0., 1.]),
        ([(1., -1., -1.), (-1., -1., -1.), (-1., 1., -1.), (1., 1., -1.)], [0., 0., -1.]),
    ];
    let light = {
        let l = vec3(0.35, 0.80, 0.45);
        l / l.length()
    };
    for &(corners, normal) in &FACES {
        let ndl = (normal[0] * light.x + normal[1] * light.y + normal[2] * light.z).max(0.0);
        let b = 0.55 + 0.45 * ndl;
        let col = Color::new(color[0] * b, color[1] * b, color[2] * b, 1.0);
        let base = verts.len() as u16;
        for &(sx, sy, sz) in &corners {
            verts.push(macroquad::models::Vertex::new2(
                c + hx * sx + hy * sy + hz * sz,
                vec2(0.0, 0.0),
                col,
            ));
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// Construye el modelo 3D de una herramienta/arma en la mano (o `None` si
/// el ítem no es herramienta). Coordenadas locales: x derecha, y arriba,
/// z grosor; las unidades son las del sprite de 0.48 (la escala final la
/// aplica [`push_hand_box`]). Diseño original simple: mango de madera y
/// cabeza con la forma característica de cada tipo.
fn hand_tool_geometry(
    item: u16,
    origin: Vec3,
    ax: Vec3,
    ay: Vec3,
    az: Vec3,
) -> Option<macroquad::models::Mesh> {
    let (shape, head) = hand_tool_style(item)?;
    let mut verts: Vec<macroquad::models::Vertex> = Vec::with_capacity(24 * 6);
    let mut indices: Vec<u16> = Vec::with_capacity(36 * 6);
    let mut add = |c: Vec3, half: (f32, f32, f32), col: [f32; 3]| {
        push_hand_box(&mut verts, &mut indices, origin, ax, ay, az, c, half, col);
    };
    // Mango común (todas las herramientas): palo de madera.
    add(
        vec3(0.0, -0.06, 0.0),
        (0.034, 0.20, 0.028),
        HAND_TOOL_WOOD,
    );
    match shape {
        HandToolShape::Pickaxe => {
            // Cabeza en arco (⊓): barra superior + dos puntas hacia abajo.
            add(vec3(0.0, 0.175, 0.0), (0.135, 0.038, 0.034), head);
            add(vec3(-0.145, 0.125, 0.0), (0.034, 0.075, 0.034), head);
            add(vec3(0.145, 0.125, 0.0), (0.034, 0.075, 0.034), head);
        }
        HandToolShape::Axe => {
            // Hacha: cabeza a un lado (filo) + contrapeso al otro.
            add(vec3(0.095, 0.145, 0.0), (0.090, 0.105, 0.036), head);
            add(vec3(0.198, 0.145, 0.0), (0.026, 0.118, 0.038), head);
            add(vec3(-0.055, 0.160, 0.0), (0.050, 0.065, 0.036), head);
        }
        HandToolShape::Shovel => {
            // Pala: hoja cuadrada arriba del mango.
            add(vec3(0.0, 0.170, 0.0), (0.082, 0.095, 0.028), head);
        }
        HandToolShape::Sword => {
            // Espada: pomo, guarda y hoja larga con punta (el mango común
            // de madera ya está añadido arriba).
            add(vec3(0.0, -0.235, 0.0), (0.052, 0.028, 0.040), head);
            add(vec3(0.0, -0.015, 0.0), (0.105, 0.025, 0.036), head);
            add(vec3(0.0, 0.145, 0.0), (0.048, 0.140, 0.022), head);
            add(vec3(0.0, 0.300, 0.0), (0.028, 0.025, 0.020), head);
        }
        HandToolShape::Hoe => {
            // Azada: cabeza horizontal en L con punta hacia abajo.
            add(vec3(0.085, 0.185, 0.0), (0.115, 0.036, 0.030), head);
            add(vec3(0.170, 0.135, 0.0), (0.034, 0.065, 0.030), head);
        }
    }
    Some(macroquad::models::Mesh {
        vertices: verts,
        indices,
        texture: None,
    })
}

/// Datos del overlay de depuración «dev» (F3, como el debug screen de
/// Minecraft). Se calcula solo cuando `debug_hud` está activo.
struct DebugOverlayInfo {
    fps: f32,
    frame_ms: f32,
    fps_limit: u32,
    render_scale_pct: u32,
    pos: (f32, f32, f32),
    chunk: (i32, i32),
    dim: &'static str,
    clock: String,
    tick: u32,
    light: u8,
    sky: u8,
    gpu_active: bool,
    drawn_chunks: usize,
    biome: &'static str,
    active_chunks: usize,
    total_chunks: usize,
}

fn draw_hud(
    atlas: &Texture2D,
    item_icons: &Texture2D,
    hearts: &Texture2D,
    armor_tex: &Texture2D,
    hunger_tex: &Texture2D,
    food: &FoodState,
    player: &Player,
    player_inventory: &Inventory,
    selected_slot: usize,
    hit: Option<RayHit>,
    hit_block_id: Option<u8>,
    sens_mult: f32,
    // Corrección C3 (F3, como el depurador de Java): el overlay de
    // depuración «dev» está OCULTO por defecto y F3 en partida lo alterna.
    // `Some(info)` trae FPS/ms, pos/chunk/dim, hora/luz, apuntado y estado
    // del renderizador (VBO estático GPU vs respaldo draw_mesh).
    debug: Option<&DebugOverlayInfo>,
    // Fase 17A: la pantalla actual — el overlay de muerte de supervivencia
    // («Pulsa ESPACIO para reaparecer») SÓLO se dibuja con screen=Playing;
    // en hardcore la muerte lleva a Screen::GameOver (menu.rs), que pone su
    // propio overlay con el botón único (sin hint de respawn — fiel a
    // «lack of the abilities to respawn»).
    screen: menu::Screen,
) {
    let sw = screen_width();
    let sh = screen_height();

    // Mira (crosshair).
    let cx = sw / 2.0;
    let cy = sh / 2.0;
    draw_line(cx - 10.0, cy, cx + 10.0, cy, 2.0, WHITE);
    draw_line(cx, cy - 10.0, cx, cy + 10.0, 2.0, WHITE);

    // Hotbar.
    let slot = 48.0f32;
    let gap = 5.0f32;
    let n = inventory::HOTBAR_SLOTS as f32;
    let total = n * slot + (n - 1.0) * gap;
    let start_x = (sw - total) / 2.0;
    let bar_y = sh - slot - 18.0;

    // Fila de corazones (vida): 10 corazones sobre la hotbar, a la
    // IZQUIERDA (wiki Hunger: la barra de vida va a la izquierda y la de
    // hambre a la derecha, opuestas); 1 HP = medio corazón (wiki Health).
    // Tiles: 0 lleno, 1 medio, 2 vacío. En creativo la barra de vida no se
    // muestra (wiki Game mode — Creative).
    if player.mode == crate::player::GameMode::Survival {
        let heart_sz = 18.0f32; // escala 2x del sprite 9x9
        let heart_gap = 20.0f32;
        let hearts_x = start_x;
        let hearts_y = bar_y - heart_sz - 8.0;
        for i in 0..10 {
            let hp = player.health - i * 2;
            let tile = if hp >= 2 {
                0
            } else if hp == 1 {
                1
            } else {
                2
            };
            let src = Rect {
                x: tile as f32 * 9.0,
                y: 0.0,
                w: 9.0,
                h: 9.0,
            };
            draw_texture_ex(
                hearts,
                hearts_x + i as f32 * heart_gap,
                hearts_y,
                WHITE,
                DrawTextureParams {
                    source: Some(src),
                    dest_size: Some(vec2(heart_sz, heart_sz)),
                    ..Default::default()
                },
            );
        }

        // Fila de escudos (Fase 16B; wiki Armor 2011: "Armor adds extra
        // protection via a separate health bar that reaches 10 armor
        // points"): SOBRE los corazones, misma alineación izquierda.
        // Tiles: 0 lleno, 1 medio, 2 vacío. 1 escudo = 1 punto de
        // armadura; solo se muestra con eff > 0. La fracción ≥ 0.5 se
        // dibuja como medio escudo (wiki Durability: el display
        // redondea hacia abajo — 3.16 → 3 escudos llenos).
        let eff = player.armor_points();
        if eff > 0.0 {
            let armor_sz = 18.0f32;
            let armor_gap = 20.0f32;
            let armor_y = hearts_y - armor_sz - 4.0;
            let full = eff.floor() as i32;
            let half = (eff - eff.floor()) >= 0.5;
            for i in 0..10 {
                let ii = i as i32;
                let tile = if ii < full {
                    0
                } else if ii == full && half {
                    1
                } else {
                    2
                };
                let src = Rect {
                    x: tile as f32 * 9.0,
                    y: 0.0,
                    w: 9.0,
                    h: 9.0,
                };
                draw_texture_ex(
                    armor_tex,
                    hearts_x + i as f32 * armor_gap,
                    armor_y,
                    WHITE,
                    DrawTextureParams {
                        source: Some(src),
                        dest_size: Some(vec2(armor_sz, armor_sz)),
                        ..Default::default()
                    },
                );
            }
        }

        // Fila de muslos (Fase 9; wiki Hunger): 10 muslos sobre la
        // hotbar, a la DERECHA (opuesta a la barra de vida). 1 punto de
        // hambre = medio muslo. Tiles: 0 lleno, 1 medio, 2 vacío.
        let hunger_sz = 18.0f32;
        let hunger_gap = 20.0f32;
        let hung_x = start_x + total - (10.0 * hunger_gap - 2.0);
        let hung_y = bar_y - hunger_sz - 8.0;
        for i in 0..10 {
            let pts = food.food - i * 2;
            let tile = if pts >= 2 {
                0
            } else if pts == 1 {
                1
            } else {
                2
            };
            let src = Rect {
                x: tile as f32 * 9.0,
                y: 0.0,
                w: 9.0,
                h: 9.0,
            };
            draw_texture_ex(
                hunger_tex,
                hung_x + i as f32 * hunger_gap,
                hung_y,
                WHITE,
                DrawTextureParams {
                    source: Some(src),
                    dest_size: Some(vec2(hunger_sz, hunger_sz)),
                    ..Default::default()
                },
            );
        }

        // Fase 11 (wiki Water): fila de burbujas (aire bajo el agua) —
        // solo se muestra cuando el aire NO está lleno. Encima de la
        // barra de hambre (derecha), con la misma alineación; se vacían
        // desde la derecha igual que el hambre. 1 burbuja = 30 ticks de
        // aire (300/10).
        if player.air < crate::player::MAX_AIR {
            let bubble_r = 8.0f32;
            let bubble_gap = 20.0f32;
            let full =
                ((player.air as f32 / crate::player::MAX_AIR as f32) * 10.0).ceil() as i32;
            let bubbles_y = hung_y - bubble_r * 2.0 - 6.0;
            for i in 0..10 {
                let x = hung_x + bubble_r + i as f32 * bubble_gap;
                let cy = bubbles_y + bubble_r;
                if i < full {
                    // Burbuja: círculo claro con borde oscuro.
                    draw_circle(x, cy, bubble_r, Color::new(0.75, 0.85, 1.0, 1.0));
                    draw_circle_lines(
                        x,
                        cy,
                        bubble_r,
                        1.5,
                        Color::new(0.2, 0.3, 0.6, 1.0),
                    );
                } else {
                    draw_circle(x, cy, bubble_r, Color::new(0.08, 0.08, 0.12, 0.6));
                }
            }
        }
    }

    // Ranuras de la hotbar: se dibujan desde el inventario (Fase 4). Cada
    // ranura muestra su icono (bloque: tile del atlas; ítem: rejilla de
    // iconos) y la cantidad de la pila.
    let icon = slot - 14.0;
    for i in 0..inventory::HOTBAR_SLOTS {
        let x = start_x + i as f32 * (slot + gap);
        // Fondo del slot.
        draw_rectangle(x, bar_y, slot, slot, Color::new(0.0, 0.0, 0.0, 0.5));
        let s = player_inventory.get(i);
        if !s.is_empty() {
            inventory_ui::draw_item_icon(
                atlas,
                item_icons,
                s.item,
                Rect {
                    x,
                    y: bar_y,
                    w: slot,
                    h: slot,
                },
                icon,
            );
            // Barra de durabilidad (Fase 6; wiki Durability: también se
            // muestra en la hotbar, no solo en el inventario).
            inventory_ui::draw_durability_bar(
                Rect {
                    x,
                    y: bar_y,
                    w: slot,
                    h: slot,
                },
                &s,
            );
            // Fase 15A: glint púrpura de los ítems encantados.
            if s.ench != 0 {
                inventory_ui::draw_glint(
                    Rect {
                        x,
                        y: bar_y,
                        w: slot,
                        h: slot,
                    },
                    icon,
                );
            }
            // Cantidad de la pila (esquina inferior derecha).
            if s.count > 1 {
                let t = s.count.to_string();
                let tw = measure_text(&t, None, 18, 1.0).width;
                draw_text(&t, x + slot - tw - 3.0, bar_y + slot - 4.0, 18.0, WHITE);
            }
        }
        // Borde del slot seleccionado.
        if i == selected_slot {
            draw_rectangle_lines(x - 3.0, bar_y - 3.0, slot + 6.0, slot + 6.0, 3.0, WHITE);
        }
    }

    // Fase 15A (wiki Experience): barra de experiencia VERDE pegada
    // sobre la hotbar + número de nivel centrado (solo supervivencia —
    // en creativo tampoco se muestra la barra de vida). El relleno es
    // el progreso hacia el siguiente nivel (xp_into_level/xp_to_next;
    // la tabla E(n) = 7n(n+1)/2 vive en player.rs).
    if player.mode == crate::player::GameMode::Survival {
        let xp_y = bar_y - 7.0;
        let xp_h = 5.0;
        draw_rectangle(start_x, xp_y, total, xp_h, Color::new(0.0, 0.0, 0.0, 0.6));
        let next = player.xp_to_next();
        let frac = if next > 0 {
            (player.xp_into_level() as f32 / next as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if frac > 0.0 {
            draw_rectangle(
                start_x,
                xp_y,
                total * frac,
                xp_h,
                Color::new(0.35, 0.85, 0.2, 1.0),
            );
        }
        // Número de nivel (verde, centrado sobre la barra — el centro
        // de la fila de corazones/hambre es libre).
        let lv = player.level().to_string();
        let lw = measure_text(&lv, None, 16, 1.0).width;
        draw_text(
            &lv,
            (sw - lw) / 2.0,
            xp_y - 2.0,
            16.0,
            Color::new(0.45, 0.95, 0.25, 1.0),
        );
    }

    // Nombre del ítem seleccionado (nombre original de Minecraft).
    // Fase 15A: sube a bar_y-32 para dejar la banda de la barra de XP.
    // Corrección B1: con la mano vacía NO se dibuja nada (antes se
    // pintaba «—», que la fuente mostraba como un recuadro □ flotante
    // encima de corazones y hambre).
    let sel_item = player_inventory.selected(selected_slot);
    if !sel_item.is_empty() {
        let name = items::name(sel_item.item);
        let name_w = measure_text(name, None, 24, 1.0).width;
        draw_rectangle(
            (sw - name_w) / 2.0 - 10.0,
            bar_y - 53.0,
            name_w + 20.0,
            28.0,
            Color::new(0.0, 0.0, 0.0, 0.55),
        );
        draw_text(name, (sw - name_w) / 2.0, bar_y - 32.0, 24.0, WHITE);
    }

    // Datos de depuración (esquina superior izquierda; F3 — oculto por
    // defecto, corrección C3). Cadenas sin «—» ni «−» (glifos ausentes),
    // y nombre del modo en español (corrección C2).
    if let Some(d) = debug {
        let look = match (hit, hit_block_id) {
            (Some(h), Some(id)) => format!(
                "Apuntando: {} ({}, {}, {})",
                blocks::name(id),
                h.block.x,
                h.block.y,
                h.block.z
            ),
            _ => "Apuntando: ninguno".to_string(),
        };
        let modo = match player.mode {
            crate::player::GameMode::Survival => "Supervivencia",
            crate::player::GameMode::Creative => "Creativo",
        };
        let limit = if d.fps_limit == 0 {
            "Ilimitado".to_string()
        } else {
            d.fps_limit.to_string()
        };
        let render = if d.gpu_active {
            "VBO/IB estáticos (GPU)"
        } else {
            "draw_mesh (respaldo)"
        };
        let dim = match d.dim {
            "overworld" => "Overworld",
            "nether" => "Nether",
            "end" => "End",
            other => other,
        };
        let lines = [
            format!(
                "FPS: {:.0} ({:.1} ms) · Límite: {} · Escala: {}%",
                d.fps, d.frame_ms, limit, d.render_scale_pct
            ),
            format!(
                "Pos: {:.1}, {:.1}, {:.1} · Chunk: ({}, {}) · Dim: {}",
                d.pos.0, d.pos.1, d.pos.2, d.chunk.0, d.chunk.1, dim
            ),
            format!(
                "Modo: {} · Vuelo: {} · Hora: {} (tick {})",
                modo,
                if player.flying { "SÍ" } else { "NO" },
                d.clock,
                d.tick
            ),
            format!(
                "Luz: {} · Cielo interno: {} · Bioma: {}",
                d.light, d.sky, d.biome
            ),
            look,
            format!(
                "Render: {} · Chunks visibles: {} · Activos: {}/{}",
                render, d.drawn_chunks, d.active_chunks, d.total_chunks
            ),
            format!(
                "Sens. ratón: [{:.2}x] · ajusta con las teclas [ y ]",
                sens_mult
            ),
        ];
        // Banda oscura semitransparente para que el texto «dev» se lea
        // sobre cielo o terreno claro (como el fondo del debug de Java).
        let wmax = lines
            .iter()
            .map(|l| measure_text(l, None, 18, 1.0).width)
            .fold(0.0f32, f32::max);
        draw_rectangle(
            4.0,
            4.0,
            wmax + 16.0,
            22.0 * lines.len() as f32 + 10.0,
            Color::new(0.0, 0.0, 0.0, 0.72),
        );
        for (i, l) in lines.iter().enumerate() {
            draw_text(l, 10.0, 22.0 + i as f32 * 22.0, 18.0, WHITE);
        }
    }

    // Ayuda de controles: una línea legible bajo la hotbar (sin taparla)
    // sobre una banda oscura estrecha.
    let help = "WASD mover · Ratón mirar · Espacio saltar · Clic izq: atacar/romper · Clic der: colocar/usar · E: inventario · Q: soltar · F: volar (creativo) · M: audio · F3: datos · Esc: pausa";
    let help_w = measure_text(help, None, 14, 1.0).width;
    let hx = ((sw - help_w) / 2.0).max(8.0);
    draw_rectangle(0.0, sh - 20.0, sw, 20.0, Color::new(0.0, 0.0, 0.0, 0.72));
    draw_text(help, hx, sh - 5.0, 14.0, Color::new(0.98, 0.99, 1.0, 1.0));

    // Pantalla de muerte: tinte rojo oscuro + mensaje centrado. Fase 17A:
    // SÓLO en screen=Playing (muerte de supervivencia a la espera del
    // respawn con Espacio/clic). En hardcore la muerte activa
    // Screen::GameOver (overlay propio de menú.rs con el botón «Borrar el
    // mundo») — aquí NO se muestra el hint de respawn (no existe en
    // hardcore; wiki: «lack of the abilities to respawn»).
    if player.dead && screen == menu::Screen::Playing {
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.45, 0.0, 0.0, 0.55));
        // Corrección C2: título en español (antes «You died!» en inglés
        // junto al subtítulo español).
        let t = "¡Has muerto!";
        let tw = measure_text(t, None, 48, 1.0).width;
        draw_text(t, (sw - tw) / 2.0, sh / 2.0 - 16.0, 48.0, WHITE);
        let t2 = "Pulsa ESPACIO o haz clic para reaparecer";
        let tw2 = measure_text(t2, None, 20, 1.0).width;
        draw_text(
            t2,
            (sw - tw2) / 2.0,
            sh / 2.0 + 34.0,
            20.0,
            Color::new(1.0, 1.0, 1.0, 0.85),
        );
    }
}

// ----------------------------------------------------------------------
// Unit tests (Fase 18B; ROADMAP 18B §8)
// ----------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::WORLD_SEED;

    /// Bug #4 (flores / bloques con textura transparente): el material
    /// «cutout» del mundo es el shader por defecto de macroquad con
    /// alpha-test (`discard`) para alfa < 0.5: los texels transparentes
    /// no escriben profundidad ni ocultan la geometría dibujada después.
    #[test]
    fn cutout_material_shader_discards_alpha_transparent_texels() {
        // El vertex shader conserva atributos/uniforms del default.
        for needle in [
            "attribute vec3 position;",
            "attribute vec2 texcoord;",
            "attribute vec4 color0;",
            "uniform mat4 Model;",
            "uniform mat4 Projection;",
            "color = color0 / 255.0;",
            "gl_Position = Projection * Model * vec4(position, 1);",
        ] {
            assert!(
                CUTOUT_VERTEX_SHADER.contains(needle),
                "falta en vertex shader: {}",
                needle
            );
        }
        // El fragment shader descarta el texel ANTES de escribir color
        // (y por tanto profundidad): el `discard` va antes del output.
        let frag = CUTOUT_FRAGMENT_SHADER;
        let disc_ix = frag.find("discard").expect("el shader debe descartar");
        let out_ix = frag.find("gl_FragColor").expect("gl_FragColor");
        assert!(disc_ix < out_ix, "discard ANTES de gl_FragColor");
        assert!(frag.contains("if (t.a < 0.5) discard;"));
        assert!(frag.contains("gl_FragColor = color * t;"));
        // El cristal tiene alfa 34 (interior, < 0.5 → descartado) y 150
        // (brillo, > 0.5 → se queda); el resto de tiles con transparencia
        // son binarios 0/255 (ver test de la política de alfa en
        // textures.rs). Por eso el umbral 0.5 es correcto.
    }

    #[test]
    fn starter_kit_uses_real_item_ids_and_durabilities() {
        let kit = net::starter_kit_inventory();
        assert_eq!(kit.slots[0].item, items::WOODEN_PICKAXE);
        assert_eq!(kit.slots[0].dur, items::max_durability(items::WOODEN_PICKAXE));
        assert_eq!(kit.slots[1].item, items::WOODEN_AXE);
        assert_eq!(kit.slots[2].item, items::WOODEN_SHOVEL);
        assert_eq!(kit.slots[3].item, items::WOODEN_SWORD);
        assert_eq!(kit.slots[1].dur, items::max_durability(items::WOODEN_AXE));
        assert_eq!(kit.slots[4].item, items::BREAD);
        assert_eq!(kit.slots[5].item, blocks::TORCH as u16);
        assert_eq!(kit.slots[7].item, blocks::COBBLESTONE as u16);
        assert!(kit.slots[..8].iter().all(|s| s.item != 0 && s.count > 0));
        assert!(kit.slots[8..].iter().all(|s| s.is_empty()));
    }

    #[test]
    fn net_inventory_conversion_roundtrip_preserves_slots_and_cursor() {
        let mut inv = Inventory::new();
        inv.slots[0] = Slot::of(blocks::DIRT as u16, 17);
        inv.slots[35] = Slot {
            item: items::DIAMOND_PICKAXE,
            count: 1,
            dur: 234,
            ench: 0x1234_5678_9ABC,
        };
        inv.cursor = Slot::of(items::COAL, 5);
        let mut armor = [Slot::EMPTY; items::ARMOR_PIECES];
        armor[1] = Slot {
            item: items::IRON_CHESTPLATE,
            count: 1,
            dur: 123,
            ench: 0x42,
        };
        armor[3] = Slot::of(blocks::DIRT as u16, 3); // basura no-armadura: se ignora
        let ni = net_inventory_from_inventory(&inv, &armor);
        assert_eq!(ni.slots[0].item, blocks::DIRT as u16);
        assert_eq!(ni.slots[35].dur, 234);
        assert_eq!(ni.slots[35].ench, 0x1234_5678_9ABC);
        assert_eq!(ni.cursor.item, items::COAL);
        assert_eq!(ni.armor[1].item, items::IRON_CHESTPLATE);
        assert_eq!(ni.armor[1].dur, 123);
        assert!(ni.armor[3].is_empty(), "solo se envía armadura válida");
        let back = inventory_from_net_inventory(&ni);
        assert_eq!(back.slots, inv.slots);
        assert_eq!(back.cursor, inv.cursor);
        let armor_back = armor_from_net_inventory(&ni);
        assert_eq!(armor_back[1].item, items::IRON_CHESTPLATE);
        assert_eq!(armor_back[1].dur, 123);
        assert_eq!(armor_back[1].ench, 0x42);
        assert!(armor_back[3].is_empty());
        let empty = net_inventory_from_inventory(&Inventory::new(), &[Slot::EMPTY; items::ARMOR_PIECES]);
        assert!(empty.is_empty(), "inventario vacío se serializa vacío");
        assert!(inventory_from_net_inventory(&empty).is_empty());
        assert!(armor_from_net_inventory(&empty).iter().all(|s| s.is_empty()));
    }

    #[test]
    fn contact_shadow_disc_is_radial_and_double_sided() {
        let mut verts = Vec::new();
        let mut idx = Vec::new();
        push_contact_shadow(&mut verts, &mut idx, 10.0, 20.0, 30.0, 0.5, 0.32);
        assert_eq!(verts.len(), 13, "centro + 12 vértices de borde");
        assert_eq!(idx.len(), 12 * 6, "12 sectores con doble winding");
        assert!(
            (verts[0].color[3] as f32 / 255.0 - 0.32).abs() < 0.02,
            "centro opaco: {}",
            verts[0].color[3]
        );
        assert!(verts[1..].iter().all(|v| v.color[3] == 0), "borde transparente");
        assert!(verts.iter().all(|v| (v.position.y - 20.0).abs() < 1e-4));
        // El disco no se emite si el alfa es nulo.
        let mut v2 = Vec::new();
        let mut i2 = Vec::new();
        push_contact_shadow(&mut v2, &mut i2, 0.0, 0.0, 0.0, 1.0, 0.0);
        assert!(v2.is_empty() && i2.is_empty());
    }

    /// Shaders opcionales Fases 1–5: ambos postprocesos declaran los diez
    /// uniforms `vec4` y el sampler del render target; Mejorado aplica
    /// bloom/FXAA/agua/daño, Alto añade bloom multi-pase, nitidez, mapeo
    /// tonal, grano, distorsión térmica y halo solar, y Ultra añade motion
    /// blur, aberración cromática y rayos crepusculares desde el bloom.
    #[test]
    fn postprocess_shaders_declare_uniforms_and_phase2_phase3_effects() {
        for needle in [
            "attribute vec3 position;",
            "attribute vec2 texcoord;",
            "attribute vec4 color0;",
            "uniform mat4 Model;",
            "uniform mat4 Projection;",
            "color = color0 / 255.0;",
        ] {
            assert!(
                POSTPROCESS_VERTEX_SHADER.contains(needle),
                "falta en vertex postproceso: {}",
                needle
            );
        }
        assert_eq!(
            POSTPROCESS_UNIFORMS,
            [
                "GradeTint",
                "GradeAdjust",
                "WaterColor",
                "FxParams",
                "BloomParams",
                "DetailParams",
                "ScreenFx",
                "TexelSize",
                "SunParams",
                "UltraParams"
            ]
        );
        for frag in [POSTPROCESS_FRAGMENT_SHADER, POSTPROCESS_HIGH_FRAGMENT_SHADER] {
            assert!(frag.contains("#version 100"));
            assert!(frag.contains("uniform sampler2D Texture;"));
            for uniform in POSTPROCESS_UNIFORMS {
                assert!(
                    frag.contains(&format!("uniform vec4 {};", uniform)),
                    "falta uniform {} en shader de postproceso",
                    uniform
                );
            }
            assert!(frag.contains("texture2D(Texture"));
            assert!(frag.contains("GradeTint.rgb"));
            assert!(frag.contains("GradeAdjust.x"), "saturación");
            assert!(frag.contains("GradeAdjust.w"), "viñeta");
            assert!(frag.contains("WaterColor.rgb"), "velo subacuático");
            assert!(frag.contains("FxParams.y"), "ondulación subacuática");
            assert!(frag.contains("BloomParams.w > 0.0"), "FXAA");
            assert!(frag.contains("BloomParams.y"), "bloom");
            assert!(frag.contains("ScreenFx.x"), "destello de daño");
            assert!(frag.contains("ScreenFx.y"), "ardiendo");
            assert!(frag.contains("ScreenFx.z"), "salud baja");
            assert!(frag.contains("uniform vec4 SunParams;"));
            assert!(frag.contains("clamp(c, 0.0, 1.0)"));
        }
        // Mejorado (Fase 2): bloom de un anillo = 8 muestras + FXAA + daño.
        let enhanced = POSTPROCESS_FRAGMENT_SHADER;
        assert!(enhanced.contains("BloomParams.y > 0.0"));
        assert_eq!(enhanced.matches("brightAt(p").count(), 8);
        assert!(enhanced.contains("bloom / 8.0"));
        assert!(enhanced.contains("lMax - lMin > max(0.0312, lMax * 0.125)"));
        // Alto (Fases 3+4): bloom multi-pase, nitidez, ACES, grano y halo solar.
        let high = POSTPROCESS_HIGH_FRAGMENT_SHADER;
        assert!(high.contains("uniform sampler2D BloomTex;"));
        assert!(high.contains("texture2D(BloomTex, uv)"));
        assert_eq!(high.matches("brightAt(p").count(), 0, "Alto usa bloom multi-pase");
        let bright = BLOOM_BRIGHT_FRAGMENT_SHADER;
        assert!(bright.contains("uniform vec4 BloomParams;"));
        assert!(bright.contains("float k = clamp((l - BloomParams.x)"));
        assert!(bright.contains("c * k * k"));
        let blur = BLOOM_BLUR_FRAGMENT_SHADER;
        assert!(blur.contains("uniform vec4 BlurDir;"));
        assert_eq!(blur.matches("texture2D(Texture").count(), 5, "blur 5 muestras");
        assert!(high.contains("DetailParams.x"), "nitidez unsharp");
        assert!(high.contains("DetailParams.y"), "tone mapping");
        assert!(high.contains("DetailParams.z"), "grano de película");
        assert!(high.contains("toneMap(c * 1.02)"));
        assert!(high.contains("sin(uv.y * 70.0"), "distorsión térmica");
        assert!(high.contains("43758.5453"), "grano determinista");
        assert!(high.contains("SunParams.z > 0.001"), "halo/destello solar");
        assert!(high.contains("ghostMask(uv"), "halos de lente");
        assert_eq!(high.matches("ghostMask(uv").count(), 4);
        assert!(high.contains("exp(-sd * 18.0)"), "halo solar");
        assert!(high.contains("exp(-abs(sp.y) * 90.0)"), "destello anamórfico");
        assert!(high.contains("TexelSize.z"), "aspecto para el halo");
        // Ultra (Fase 5): motion blur, aberración cromática y rayos desde bloom.
        assert!(high.contains("vec3 baseCol(vec2 p)"));
        assert!(high.contains("if (UltraParams.x > 0.5)"), "modo Ultra");
        assert!(high.contains("baseCol(p - mb * 0.5)"), "motion blur 5 taps");
        assert!(high.contains("baseCol(p + mb * 0.5)"));
        assert!(high.contains("center *= 0.2;"));
        assert!(high.contains("center.r = baseCol(p + ca).r;"), "aberración R");
        assert!(high.contains("center.b = baseCol(p - ca).b;"), "aberración B");
        assert!(high.contains("UltraParams.y > 0.0"));
        assert!(high.contains("UltraParams.x > 0.5 && SunParams.z > 0.001"), "rayos Ultra");
        assert_eq!(high.matches("texture2D(BloomTex").count(), 9, "1 bloom + 8 rayos");
        assert!(high.contains("uv + to_sun * 0.125"));
        assert!(high.contains("uv + to_sun * 0.875"));
        assert!(high.contains("texture2D(BloomTex, SunParams.xy)"));
        assert!(high.contains("* 0.60 * SunParams.z"));
        assert!(high.contains("UltraParams.x > 0.5 && WaterColor.a > 0.05"), "cáusticas");
        assert!(high.contains("vec2 wuv = uv * vec2(9.0, 5.0)"), "patrón de cáusticas");
        assert!(high.contains("vec3 cool = c * vec3(0.94, 1.0, 1.07)"), "split-tone");
        assert!(high.contains("smoothstep(0.15, 0.80, tl)"));
    }

    /// Armas/ítems en la mano: el sprite es grande (no «enano»), está en
    /// la mitad inferior derecha y se ve entero en pantalla a FOV 70 /
    /// 16:9 (el material `hand_item_material` lo pinta con depth test
    /// Always por delante del brazo; antes el brazo lo tapaba casi todo).
    #[test]
    fn hand_item_pose_is_large_in_right_hand_and_on_screen() {
        // Postura de reposo (swing = 0): r=derecha, u=arriba, f=adelante.
        let r = vec3(1.0f32, 0.0, 0.0);
        let u = vec3(0.0, 1.0, 0.0);
        let f = vec3(0.0, 0.0, -1.0);
        // Base del brazo igual que draw_hand (swing 0: d=f, v=u, s=r).
        let (d, v, s) = (f, u, r);
        let pivot = r * 0.50 - u * 0.40 + f * 0.30;
        let c = pivot + d * HAND_ITEM_DEPTH + v * HAND_ITEM_UP + s * HAND_ITEM_RIGHT;
        let depth = -c.z;
        assert!(
            (depth - (0.30 + HAND_ITEM_DEPTH)).abs() < 1e-5,
            "profundidad {}",
            depth
        );
        assert!(HAND_ITEM_HALF >= 0.24, "el sprite debe ser grande (>= 0.48)");
        assert!(HAND_ITEM_ROLL.abs() > 0.15, "el arma va inclinada en la mano");
        let tan_v = 35.0f32.to_radians().tan(); // FOV vertical 70°
        let tan_h = tan_v * 16.0 / 9.0;
        let cx = c.x / (depth * tan_h);
        let cy = c.y / (depth * tan_v);
        let (rs, rc) = (HAND_ITEM_ROLL.sin(), HAND_ITEM_ROLL.cos());
        let ext = HAND_ITEM_HALF * (rc.abs() + rs.abs());
        let hx = ext / (depth * tan_h);
        let hy = ext / (depth * tan_v);
        assert!(cx > 0.2 && cx < 0.8, "centro a la derecha: cx={}", cx);
        assert!(cy < -0.2 && cy > -0.8, "centro abajo: cy={}", cy);
        // Alto en pantalla: ~0.92 de la altura NDC (≈ 330 px de 720).
        assert!(2.0 * hy > 0.6, "altura NDC {} (debe ser grande)", 2.0 * hy);
        assert!(2.0 * hx > 0.35, "anchura NDC {}", 2.0 * hx);
        // No se sale por abajo de forma excesiva.
        assert!(cy - hy > -1.05, "borde inferior NDC {}", cy - hy);
        assert!(cy + hy < 0.05, "borde superior NDC {}", cy + hy);
    }

    /// 17-dic-2026 (pedido del usuario): herramientas y armas en la mano
    /// tienen modelo 3D simple (cajas de colores con grosor Z real), no
    /// sprite 2D. Todas las herramientas (16 de TOOLS + 5 azadas) generan
    /// malla; los ítems que no son herramienta siguen con sprite 2D (None).
    #[test]
    fn hand_tool_geometry_is_3d_for_all_tools() {
        let origin = vec3(0.0, 0.0, 0.0);
        let (ax, ay, az) = (
            vec3(1.0, 0.0, 0.0),
            vec3(0.0, 1.0, 0.0),
            vec3(0.0, 0.0, 1.0),
        );
        let mut items: Vec<u16> = items::TOOLS.iter().map(|(id, _, _)| *id).collect();
        items.extend_from_slice(&items::HOES);
        assert_eq!(items.len(), 21);
        let expected_boxes = |id: u16| -> usize {
            match items::tool_of(id).map(|t| t.kind) {
                Some(items::ToolKind::Pickaxe) | Some(items::ToolKind::Axe) => 4,
                Some(items::ToolKind::Shovel) => 2,
                Some(items::ToolKind::Sword) => 5,
                _ if items::is_hoe(id) => 3,
                _ => 0,
            }
        };
        for id in items {
            let m = hand_tool_geometry(id, origin, ax, ay, az)
                .unwrap_or_else(|| panic!("{} sin modelo 3D", items::name(id)));
            let boxes = expected_boxes(id);
            assert_eq!(m.vertices.len(), boxes * 24, "{} cajas", items::name(id));
            assert_eq!(m.indices.len(), boxes * 36);
            assert!(m.texture.is_none(), "modelo de color (sin textura)");
            let mut min = vec3(f32::MAX, f32::MAX, f32::MAX);
            let mut max = vec3(f32::MIN, f32::MIN, f32::MIN);
            for v in &m.vertices {
                min = min.min(v.position);
                max = max.max(v.position);
                assert_eq!(v.color[3], 255, "opaco");
            }
            let ext = max - min;
            // PROYECCIÓN / grosor: el eje Z tiene grosor real (3D, no quad).
            assert!(ext.z > 0.015, "{} grosor Z {}", items::name(id), ext.z);
            assert!(ext.y > 0.2 && ext.y < 0.35, "{} alto {}", items::name(id), ext.y);
            assert!(ext.x > 0.03, "{} ancho {}", items::name(id), ext.x);
        }
        // Pico: cabeza más ancha que el mango (arco ⊓ de 3 cajas).
        let pick = hand_tool_geometry(items::DIAMOND_PICKAXE, origin, ax, ay, az).unwrap();
        let xs: Vec<f32> = pick.vertices.iter().map(|v| v.position.x).collect();
        let width = xs.iter().cloned().fold(f32::MIN, f32::max)
            - xs.iter().cloned().fold(f32::MAX, f32::min);
        assert!(width > 0.16, "cabeza de pico ancha: {}", width);
        // Ítems no-herramienta: sin modelo 3D (siguen siendo sprite).
        for id in [items::APPLE, items::STICK, items::COAL, items::BOW] {
            assert!(hand_tool_style(id).is_none(), "{} no es herramienta", id);
            assert!(hand_tool_geometry(id, origin, ax, ay, az).is_none());
        }
        // El modelo se dibuja a media profundidad (misma proyección que el
        // sprite, por delante del brazo con depth-test normal).
        let r = vec3(1.0, 0.0, 0.0);
        let u = vec3(0.0, 1.0, 0.0);
        let f = vec3(0.0, 0.0, -1.0);
        let pivot = r * 0.50 - u * 0.40 + f * 0.30;
        let c_old = pivot + f * HAND_ITEM_DEPTH + u * HAND_ITEM_UP + r * HAND_ITEM_RIGHT;
        let origin3d = (c_old) * HAND_TOOL_SCALE;
        assert!((origin3d.z + 0.47).abs() < 1e-4, "profundidad 0.47: {:?}", origin3d);
        let tan_v = 35.0f32.to_radians().tan();
        let tan_h = tan_v * 16.0 / 9.0;
        let depth = -origin3d.z;
        let cx = origin3d.x / (depth * tan_h);
        let cy = origin3d.y / (depth * tan_v);
        // Misma posición en pantalla que el sprite (centro derecha-abajo).
        assert!((cx - 0.444).abs() < 0.02, "cx={}", cx);
        assert!((cy + 0.486).abs() < 0.02, "cy={}", cy);
    }

    /// Corrección B7: el limitador de FPS duerme justo lo que falta para
    /// 1/60 s y nada cuando el fotograma ya es más lento que 60 FPS.
    #[test]
    fn frame_cap_targets_60_fps() {
        let target = 1.0 / 60.0;
        assert!((frame_sleep_secs(0.0) - target).abs() < 1e-9);
        assert!((frame_sleep_secs(0.005) - (target - 0.005)).abs() < 1e-9);
        assert_eq!(frame_sleep_secs(target), 0.0);
        assert_eq!(frame_sleep_secs(0.05), 0.0);
    }

    /// Optimización: el tope de FPS configurable duerme lo justo para el
    /// periodo pedido (30/60/120) y no duerme nada en «Ilimitado» (0).
    #[test]
    fn frame_cap_honors_configurable_fps_limit() {
        assert_eq!(frame_sleep_secs_for(0.0, 0), 0.0);
        assert_eq!(frame_sleep_secs_for(0.001, 0), 0.0);
        assert!((frame_sleep_secs_for(0.0, 30) - 1.0 / 30.0).abs() < 1e-9);
        assert!((frame_sleep_secs_for(0.01, 30) - (1.0 / 30.0 - 0.01)).abs() < 1e-9);
        assert!((frame_sleep_secs_for(0.0, 120) - 1.0 / 120.0).abs() < 1e-9);
        assert_eq!(frame_sleep_secs_for(0.04, 30), 0.0);
        // El límite por defecto (60) coincide con la función histórica.
        assert_eq!(frame_sleep_secs(0.005), frame_sleep_secs_for(0.005, 60));
    }

    #[test]
    fn fase18b_cake_return_buckets() {
        // Wiki Cake_2011: «After the cake is crafted, the three milk
        // buckets are replaced with empty buckets» — cada pastel
        // fabricado devuelve 3 cubos vacíos.
        let mut inv = Inventory::new();
        let mut drops = DropManager::new();
        cake_return_buckets(&mut inv, &mut drops, vec3(96.5, 23.0, 96.5));
        // 3 ranuras SEPARADAS (los cubos no apilan: max_stack=1).
        let n = inv
            .slots
            .iter()
            .filter(|s| !s.is_empty() && s.item == items::BUCKET)
            .count();
        assert_eq!(n, 3);
        assert!(drops.drops.is_empty(), "sin desborde no se suelta nada");
        // Desborde: inventario lleno (36 ranuras de dirt×64) → los 3
        // cubos se sueltan a los pies del jugador como UN drop.
        let dirt = blocks::DIRT as u16;
        for _ in 0..36 {
            inv.add(dirt, 64);
        }
        cake_return_buckets(&mut inv, &mut drops, vec3(96.5, 23.0, 96.5));
        assert_eq!(drops.drops.len(), 1, "una entidad de drop");
        assert_eq!(drops.drops[0].item, items::BUCKET);
        assert_eq!(drops.drops[0].count, 3);
    }

    /// Fase 19 (ROADMAP 19 §3.1/§3.3): reglas de colocación de los
    /// bloques de decoración — flores solo sobre hierba/tierra, la
    /// familia calabaza necesita soporte inferior NO-AIR SOLO al
    /// colocar, y la cara tallada MIRA al jugador («When placed,
    /// pumpkins automatically face the player», wiki Pumpkin_2011).
    #[test]
    fn fase19_do_place_decoracion() {
        let mut world = World::new(WORLD_SEED);
        let mut inv = Inventory::new();
        let mut player = Player::new(vec3(0.0, 0.0, 0.0));
        player.mode = GameMode::Creative; // bloques infinitos
        // Plataforma de prueba en y=45 (el worldgen llega ~29).
        world.set(120, 45, 120, blocks::GRASS_BLOCK);
        world.set(121, 45, 120, blocks::DIRT);
        world.set(123, 45, 120, blocks::STONE);
        world.set(124, 45, 120, blocks::DIRT);
        let hit_above = |x: i32| RayHit {
            block: IVec3::new(x, 45, 120),
            adjacent: IVec3::new(x, 46, 120),
        };
        // Rosa sobre hierba: OK.
        assert!(do_place(
            &mut world, hit_above(120), blocks::ROSE, &player, &mut inv, 0, 15
        ));
        assert_eq!(world.get(120, 46, 120), blocks::ROSE);
        // Rosa sobre piedra: falla (solo hierba/tierra — wiki
        // Flower_2011: «planted on grass and dirt blocks»).
        assert!(!do_place(
            &mut world, hit_above(123), blocks::ROSE, &player, &mut inv, 0, 15
        ));
        assert_eq!(world.get(123, 46, 120), blocks::AIR);
        // Calabaza SIN soporte: falla («Pumpkins cannot be placed
        // without a block under them»).
        assert!(!do_place(
            &mut world,
            hit_above(125),
            blocks::PUMPKIN,
            &player,
            &mut inv,
            0,
            15
        ));
        // Calabaza sobre tierra: OK + la variante MIRA al jugador.
        // Jugador en +X de la celda (121,46,120) → variante 0.
        player.pos = vec3(122.5, 46.0, 120.5);
        assert!(do_place(
            &mut world, hit_above(121), blocks::PUMPKIN, &player, &mut inv, 0, 15
        ));
        assert_eq!(world.get(121, 46, 120), blocks::PUMPKIN);
        assert_eq!(world.variant_at(121, 46, 120), 0, "+X");
        // Jack-O-Lantern: jugador en −Z → variante 3.
        player.pos = vec3(124.5, 46.0, 118.5);
        assert!(do_place(
            &mut world,
            hit_above(124),
            blocks::JACK_O_LANTERN,
            &player,
            &mut inv,
            0,
            15
        ));
        assert_eq!(world.get(124, 46, 120), blocks::JACK_O_LANTERN);
        assert_eq!(world.variant_at(124, 46, 120), 3, "−Z");
        // Quitar el soporte DESPUÉS NO rompe la calabaza (wiki: «you
        // can place them and remove the block directly beneath and it
        // will remain in place») — el pop-out de calabazas NO existe.
        world.set(121, 45, 120, blocks::AIR);
        assert_eq!(world.get(121, 46, 120), blocks::PUMPKIN);
    }

    /// Fase 19 (ROADMAP 19 §3.2; wiki Flower_2011: «To survive, they
    /// must be planted on a grass or dirt block that either does not
    /// have a block any altitude above it to obstruct sun/moonlight,
    /// or is lit with at least a light level of 8. If neither of these
    /// conditions exist, the flower will quickly pop out»): el
    /// pop-out de flores se evalúa SOLO en ediciones (sin tick).
    #[test]
    fn fase19_flower_popout() {
        let mut world = World::new(WORLD_SEED);
        let mut drops = DropManager::new();

        // (a) Flor a pleno sol sobre hierba: NO poppea.
        world.set(130, 45, 130, blocks::GRASS_BLOCK);
        world.set(130, 46, 130, blocks::ROSE);
        assert!(!flower_popout_step(&mut world, &mut drops, 130, 46, 130));
        assert_eq!(world.get(130, 46, 130), blocks::ROSE);
        assert!(drops.drops.is_empty());

        // (b) Oscuridad TOTAL (caja de piedra sellando las 6 caras):
        //     sky_at=0 y luz de bloque 0 < 8 → POP (soporte OK pero
        //     la oscuridad sola ya basta).
        world.set(132, 45, 132, blocks::GRASS_BLOCK);
        world.set(132, 46, 132, blocks::DANDELION);
        for &(dx, dy, dz) in &[
            (0i32, 1i32, 0i32),
            (1, 0, 0),
            (-1, 0, 0),
            (0, 0, 1),
            (0, 0, -1),
        ] {
            world.set(132 + dx, 46 + dy, 132 + dz, blocks::STONE);
        }
        assert_eq!(world.light.sky_at(132, 46, 132), 0, "sin vista al cielo");
        assert!(world.light.block_at_light(132, 46, 132) < 8);
        assert!(flower_popout_step(&mut world, &mut drops, 132, 46, 132));
        assert_eq!(world.get(132, 46, 132), blocks::AIR);
        // Suelten su ítem (diente de León = 295) ×1.
        assert_eq!(drops.drops.len(), 1);
        assert_eq!(drops.drops[0].item, items::DANDELION);
        assert_eq!(drops.drops[0].count, 1);

        // (c) Pérdida de soporte: flor sobre piedra (iluminada) →
        //     POP aunque tenga cielo (el soporte es condición
        //     necesaria).
        world.set(134, 45, 134, blocks::STONE);
        world.set(134, 46, 134, blocks::ROSE);
        assert!(flower_popout_step(&mut world, &mut drops, 134, 46, 134));
        assert_eq!(world.get(134, 46, 134), blocks::AIR);

        // (d) around_place: tapar una flor iluminada con una caja la
        //     hace poppear («se coloca y cae» — el hook evalúa la
        //     celda colocada y la de debajo).
        world.set(136, 45, 136, blocks::GRASS_BLOCK);
        world.set(136, 46, 136, blocks::ROSE);
        for &(dx, dy, dz) in &[
            (0i32, 1i32, 0i32),
            (1, 0, 0),
            (-1, 0, 0),
            (0, 0, 1),
            (0, 0, -1),
        ] {
            world.set(136 + dx, 46 + dy, 136 + dz, blocks::STONE);
        }
        flower_popout_around_place(&mut world, &mut drops, 136, 47, 136);
        assert_eq!(world.get(136, 46, 136), blocks::AIR, "tapada → pop");

        // (e) around_break: romper el suelo DEBAJO de una flor la
        //     pierde el soporte → POP (el hook evalúa y+1 y y−1).
        world.set(138, 45, 138, blocks::GRASS_BLOCK);
        world.set(138, 46, 138, blocks::ROSE);
        world.set(138, 45, 138, blocks::AIR); // el llamador ya la rompió
        flower_popout_around_break(&mut world, &mut drops, 138, 45, 138);
        assert_eq!(world.get(138, 46, 138), blocks::AIR, "sin soporte → pop");

        // (f) Una flor NO sólida any no evalúa: celda con hierva alta
        //     a oscuras NO poppea (la regla es SOLO de flores).
        world.set(140, 45, 140, blocks::GRASS_BLOCK);
        world.set(140, 46, 140, blocks::TALL_GRASS);
        assert!(!flower_popout_step(&mut world, &mut drops, 140, 46, 140));
    }

    /// Fase 19 (ROADMAP 19 §3.4/§3.5): las ramas nuevas de
    /// `try_farm_use_p` — semillas de calabaza (espejo del melón),
    /// bone meal sobre tallo joven y las flores ocasionales del bone
    /// meal sobre hierba (wiki Bone_Meal_2011: «tall grass, and
    /// occasionally flowers, form around and on the grass block»).
    #[test]
    fn fase19_farm_calabaza_y_flores() {
        let mut world = World::new(WORLD_SEED);
        let mut player = Player::new(vec3(0.0, 0.0, 0.0));
        player.mode = GameMode::Survival;

        // (a) Semillas de calabaza sobre GRASS+AIR → PUMPKIN_STEM
        //     etapa 0; consume 1 semilla en supervivencia.
        world.set(140, 45, 140, blocks::GRASS_BLOCK);
        let mut inv = Inventory::new();
        inv.add(items::PUMPKIN_SEEDS, 3);
        let h_seed = RayHit {
            block: IVec3::new(140, 45, 140),
            adjacent: IVec3::new(140, 46, 140),
        };
        assert!(try_farm_use_p(
            &mut world, &mut player, &mut inv, 0, 0, 15, h_seed, items::PUMPKIN_SEEDS
        ));
        assert_eq!(world.get(140, 46, 140), blocks::PUMPKIN_STEM);
        assert_eq!(world.stems.get(&(140, 46, 140)), Some(&0));
        assert_eq!(inv.selected(0).count, 2, "consume 1 semilla");
        // Semillas sobre piedra: NO plantan.
        world.set(141, 45, 141, blocks::STONE);
        let h_stone = RayHit {
            block: IVec3::new(141, 45, 141),
            adjacent: IVec3::new(141, 46, 141),
        };
        assert!(!try_farm_use_p(
            &mut world, &mut player, &mut inv, 0, 0, 15, h_stone, items::PUMPKIN_SEEDS
        ));
        assert_eq!(world.get(141, 46, 141), blocks::AIR);

        // (b) Bone meal sobre el tallo JOVEN → etapa 1 (consume 1).
        let mut inv2 = Inventory::new();
        inv2.add(items::BONE_MEAL, 2);
        let h_stem = RayHit {
            block: IVec3::new(140, 46, 140),
            adjacent: IVec3::new(140, 47, 140),
        };
        assert!(try_farm_use_p(
            &mut world, &mut player, &mut inv2, 0, 0, 15, h_stem, items::BONE_MEAL
        ));
        assert_eq!(world.stems.get(&(140, 46, 140)), Some(&1));
        assert_eq!(inv2.selected(0).count, 1);
        // Tallo YA maduro: no hace nada.
        assert!(!try_farm_use_p(
            &mut world, &mut player, &mut inv2, 0, 0, 15, h_stem, items::BONE_MEAL
        ));

        // (c) Bone meal sobre hierba: TALL_GRASS SIEMPRE encima +
        //     flor ocasional (frame_roll < 0.30; rosa si el segundo
        //     roll < 0.5) en la PRIMERA celda adyacente cualificada
        //     (orden +X, −X, +Z, −Z).
        world.set(142, 45, 142, blocks::GRASS_BLOCK);
        world.set(143, 45, 142, blocks::GRASS_BLOCK);
        let h_grass = RayHit {
            block: IVec3::new(142, 45, 142),
            adjacent: IVec3::new(142, 46, 142),
        };
        let mut f_rose = u32::MAX;
        for f in 0..1000u32 {
            if frame_roll(f) < 0.30 && frame_roll(f.wrapping_add(7)) < 0.5 {
                f_rose = f;
                break;
            }
        }
        assert!(f_rose < u32::MAX, "existe frame con flor");
        let mut inv3 = Inventory::new();
        inv3.add(items::BONE_MEAL, 5);
        assert!(try_farm_use_p(
            &mut world, &mut player, &mut inv3, 0, f_rose, 15, h_grass, items::BONE_MEAL
        ));
        assert_eq!(world.get(142, 46, 142), blocks::TALL_GRASS, "siempre hierva");
        assert_eq!(world.get(143, 46, 142), blocks::ROSE, "flor en +X");

        // (d) Frame SIN flor (roll ≥ 0.30): solo hierva alta.
        let mut f_dry = 0u32;
        while frame_roll(f_dry) < 0.30 {
            f_dry += 1;
        }
        world.set(142, 46, 142, blocks::AIR);
        world.set(143, 46, 142, blocks::AIR);
        let mut inv4 = Inventory::new();
        inv4.add(items::BONE_MEAL, 5);
        assert!(try_farm_use_p(
            &mut world, &mut player, &mut inv4, 0, f_dry, 15, h_grass, items::BONE_MEAL
        ));
        assert_eq!(world.get(142, 46, 142), blocks::TALL_GRASS);
        assert_eq!(world.get(143, 46, 142), blocks::AIR, "sin flor este frame");

        // (e) Creativo: NO consume (bloques infinitos).
        player.mode = GameMode::Creative;
        world.set(144, 45, 144, blocks::GRASS_BLOCK);
        world.set(145, 45, 144, blocks::GRASS_BLOCK);
        let h_crea = RayHit {
            block: IVec3::new(144, 45, 144),
            adjacent: IVec3::new(144, 46, 144),
        };
        assert!(try_farm_use_p(
            &mut world, &mut player, &mut Inventory::new(), 0, f_dry, 15, h_crea, items::BONE_MEAL
        ));
        assert_eq!(world.get(144, 46, 144), blocks::TALL_GRASS);
    }

    /// Fase 22A (ROADMAP 22A §3.2/§3.3; wiki Cactus_2011: «found
    /// naturally on Sand ... that is not in standing water with no
    /// horizontally adjacent solid blocks» + «harvested easily by
    /// mining the block underneath»): reglas de colocación, colapso
    /// CON drops (do_break), colapso vía lista pendiente (do_place) y
    /// hook SILENCIOSO de `world.set`.
    #[test]
    fn fase22a_cactus_mecanicas() {
        // --- Reglas de colocación (creativo: bloques infinitos).
        let mut world = World::new(WORLD_SEED);
        let mut player = Player::new(vec3(0.0, 0.0, 0.0));
        player.mode = GameMode::Creative;
        // Plataforma de prueba en y=45 (el worldgen llega ~29).
        for x in 118..=128 {
            for z in 118..=122 {
                world.set(x, 44, z, blocks::STONE);
            }
        }
        let hit_above = |x: i32, z: i32| RayHit {
            block: IVec3::new(x, 45, z),
            adjacent: IVec3::new(x, 46, z),
        };
        let mut inv = Inventory::new();
        // SAND debajo: OK.
        world.set(120, 45, 120, blocks::SAND);
        assert!(do_place(
            &mut world,
            hit_above(120, 120),
            blocks::CACTUS,
            &player,
            &mut inv,
            0,
            15
        ));
        assert_eq!(world.get(120, 46, 120), blocks::CACTUS);
        // GRASS y DIRT debajo: falla (wiki: «found naturally on
        // Sand» — el clon exige SAND o CACTUS, ROADMAP 22A §3.2).
        world.set(121, 45, 120, blocks::GRASS_BLOCK);
        assert!(!do_place(
            &mut world,
            hit_above(121, 120),
            blocks::CACTUS,
            &player,
            &mut inv,
            0,
            15
        ));
        world.set(122, 45, 120, blocks::DIRT);
        assert!(!do_place(
            &mut world,
            hit_above(122, 120),
            blocks::CACTUS,
            &player,
            &mut inv,
            0,
            15
        ));
        // Vecino horizontal SÓLIDO: falla («no horizontally adjacent
        // solid blocks»).
        world.set(124, 45, 120, blocks::SAND);
        world.set(125, 46, 120, blocks::STONE);
        assert!(!do_place(
            &mut world,
            hit_above(124, 120),
            blocks::CACTUS,
            &player,
            &mut inv,
            0,
            15
        ));
        // Vecino horizontal de AGUA (no sólido): OK.
        world.set(127, 45, 120, blocks::SAND);
        world.set(127, 46, 119, blocks::WATER_BASE);
        assert!(do_place(
            &mut world,
            hit_above(127, 120),
            blocks::CACTUS,
            &player,
            &mut inv,
            0,
            15
        ));
        // Columna: CACTUS debajo: OK.
        let hit_col = RayHit {
            block: IVec3::new(120, 46, 120),
            adjacent: IVec3::new(120, 47, 120),
        };
        assert!(do_place(
            &mut world,
            hit_col,
            blocks::CACTUS,
            &player,
            &mut inv,
            0,
            15
        ));
        assert_eq!(world.get(120, 47, 120), blocks::CACTUS);
        // Vecino horizontal CACTUS (sólido): falla.
        world.set(120, 45, 121, blocks::SAND);
        assert!(!do_place(
            &mut world,
            hit_above(120, 121),
            blocks::CACTUS,
            &player,
            &mut inv,
            0,
            15
        ));
        // Celda objetivo donde está el jugador: falla.
        player.pos = vec3(120.5, 46.0, 121.5);
        assert!(!do_place(
            &mut world,
            hit_above(120, 121),
            blocks::CACTUS,
            &player,
            &mut inv,
            0,
            15
        ));
        // (El reset de player.pos que había aquí era código muerto —
        // player no se vuelve a leer; eliminado en 22B por el
        // requisito de 0 warnings.)

        // --- Colapso al ROMPER (do_break): minar el soporte SAND suelta
        // la columna entera (wiki: «harvested easily by mining the
        // block underneath»).
        let mut w2 = World::new(WORLD_SEED);
        for x in 130..=134 {
            for z in 130..=134 {
                w2.set(x, 44, z, blocks::STONE);
            }
        }
        w2.set(132, 45, 132, blocks::SAND);
        w2.set(132, 46, 132, blocks::CACTUS);
        w2.set(132, 47, 132, blocks::CACTUS);
        let mut drops = DropManager::new();
        let hit_sand = RayHit {
            block: IVec3::new(132, 45, 132),
            adjacent: IVec3::new(132, 44, 132),
        };
        let broke = do_break(
            &mut w2,
            hit_sand,
            &mut drops,
            false,
            0.0,
            None,
            0,
            &mut std::collections::BTreeMap::new(),
            &mut std::collections::BTreeMap::new(),
            &mut std::collections::BTreeMap::new(),
            &mut std::collections::BTreeMap::new(),
        );
        assert!(broke);
        assert_eq!(w2.get(132, 45, 132), blocks::AIR);
        assert_eq!(w2.get(132, 46, 132), blocks::AIR);
        assert_eq!(w2.get(132, 47, 132), blocks::AIR);
        // Drops de la columna: 2 × Cactus (más la arena misma).
        let cacti = drops
            .drops
            .iter()
            .filter(|d| d.item == items::CACTUS)
            .count();
        assert_eq!(cacti, 2, "la columna colapsa con drops");

        // Romper el cactus BASE: la columna de encima colapsa (pierde
        // soporte) y la base también suelta (sin gate de herramienta).
        w2.set(131, 45, 131, blocks::SAND);
        w2.set(131, 46, 131, blocks::CACTUS);
        w2.set(131, 47, 131, blocks::CACTUS);
        w2.set(131, 48, 131, blocks::CACTUS);
        let mut drops2 = DropManager::new();
        let hit_base = RayHit {
            block: IVec3::new(131, 46, 131),
            adjacent: IVec3::new(131, 46, 130),
        };
        assert!(do_break(
            &mut w2,
            hit_base,
            &mut drops2,
            false,
            0.0,
            None,
            0,
            &mut std::collections::BTreeMap::new(),
            &mut std::collections::BTreeMap::new(),
            &mut std::collections::BTreeMap::new(),
            &mut std::collections::BTreeMap::new(),
        ));
        for y in 46..=48 {
            assert_eq!(w2.get(131, y, 131), blocks::AIR);
        }
        // Base + columna de 2 = 3 drops de cactus.
        let cacti2 = drops2
            .drops
            .iter()
            .filter(|d| d.item == items::CACTUS)
            .count();
        assert_eq!(cacti2, 3, "base + columna colapsada");

        // --- Colapso al COLOCAR (lista pendiente): un bloque sólido
        // adyacente en horizontal invalida el cactus y su columna —
        // los drops los suelta el bucle principal (lista read-before-
        // write de do_place).
        let mut w3 = World::new(WORLD_SEED);
        for x in 140..=144 {
            for z in 140..=144 {
                w3.set(x, 44, z, blocks::STONE);
            }
        }
        w3.set(142, 45, 142, blocks::SAND);
        w3.set(142, 46, 142, blocks::CACTUS);
        w3.set(142, 47, 142, blocks::CACTUS);
        let mut p3 = Player::new(vec3(200.0, 46.0, 200.0));
        p3.mode = GameMode::Survival;
        let mut inv3 = Inventory::new();
        inv3.add(blocks::STONE as u16, 5);
        let hit_stone = RayHit {
            block: IVec3::new(143, 45, 142),
            adjacent: IVec3::new(143, 46, 142),
        };
        assert!(do_place(
            &mut w3,
            hit_stone,
            blocks::STONE,
            &p3,
            &mut inv3,
            0,
            15
        ));
        assert_eq!(w3.get(143, 46, 142), blocks::STONE);
        // Lista pendiente: el cactus + la columna en cascada.
        assert!(w3.cactus_pending_drops.contains(&(142, 46, 142)));
        assert!(w3.cactus_pending_drops.contains(&(142, 47, 142)));
        assert_eq!(w3.cactus_pending_drops.len(), 2);
        // El hook silencioso YA los quitó del mundo.
        assert_eq!(w3.get(142, 46, 142), blocks::AIR);
        assert_eq!(w3.get(142, 47, 142), blocks::AIR);

        // --- Hook SILENCIOSO de `world.set` (SIN drops): vecino sólido
        // o pérdida de soporte derrumban la columna.
        let mut w4 = World::new(WORLD_SEED);
        for x in 150..=154 {
            for z in 150..=154 {
                w4.set(x, 44, z, blocks::STONE);
            }
        }
        w4.set(152, 45, 152, blocks::SAND);
        w4.set(152, 46, 152, blocks::CACTUS);
        w4.set(152, 47, 152, blocks::CACTUS);
        assert!(w4.cactus_valid(152, 46, 152), "base de columna válida");
        assert!(w4.cactus_valid(152, 47, 152), "tope de columna válido");
        // Vecino sólido → colapso en cascada (sin drops: hook mudo).
        w4.set(153, 46, 152, blocks::STONE);
        assert_eq!(w4.get(152, 46, 152), blocks::AIR);
        assert_eq!(w4.get(152, 47, 152), blocks::AIR);
        assert!(w4.cactus_pending_drops.is_empty(), "el hook es mudo");
        // Pérdida de soporte → colapso.
        w4.set(151, 45, 151, blocks::SAND);
        w4.set(151, 46, 151, blocks::CACTUS);
        w4.set(151, 45, 151, blocks::AIR);
        assert_eq!(w4.get(151, 46, 151), blocks::AIR);
        // cactus_valid: soporte que no es SAND/CACTUS → false.
        w4.set(150, 45, 150, blocks::GRASS_BLOCK);
        assert!(!w4.cactus_valid(150, 46, 150), "soporte GRASS inválido");
    }

    /// Fase 22B (ROADMAP 22B §3.3; wiki Shears_2011 trivia): las
    /// tijeras sobre lana rompen INSTANTÁNEO y NO gastan
    /// durabilidad (no son ToolKind → tool_info es None → la guarda
    /// de desgaste de break_with_tool no aplica).
    #[test]
    fn fase22b_shears_wool_instant() {
        // Tijeras: NO son herramienta de minado.
        assert!(items::tool_info(items::SHEARS).is_none());
        assert!(!items::is_tool(items::SHEARS));
        assert_eq!(items::max_durability(items::SHEARS), 238);
        // La lana a mano NO es instantánea (dureza 0.8 > 0): el caso
        // instantáneo es la excepción tijeras+lana del bucle de
        // minado — aquí se verifica la precondición (break_seconds
        // > 0) y que el drop + la ausencia de desgaste viven en
        // break_with_tool.
        assert!(tools::break_seconds(blocks::WOOL, None) > 0.0);
        for id in [blocks::WOOL, blocks::ORANGE_WOOL, blocks::BLACK_WOOL] {
            assert!(blocks::is_wool_any(id));
            assert!(tools::break_seconds(id, None) > 0.0);
        }
        // break_with_tool con TIJERAS sobre lana blanca: rompe,
        // suelta 1 lana y las tijeras NO pierden durabilidad.
        let mut world = World::new(WORLD_SEED);
        world.set(120, 45, 120, blocks::WOOL);
        let hit = RayHit {
            block: IVec3::new(120, 45, 120),
            adjacent: IVec3::new(120, 46, 120),
        };
        let mut drops = DropManager::new();
        let mut inv = Inventory::new();
        inv.add(items::SHEARS, 1);
        let dur_before = inv.selected(0).dur;
        assert_eq!(dur_before, 238);
        let mut furnaces = crate::furnace::FurnaceRegistry::new();
        let mut chests = crate::chest::ChestRegistry::new();
        let mut brewing = std::collections::BTreeMap::new();
        let mut jukeboxes = crate::jukebox::JukeboxRegistry::new();
        let mut food = FoodState::new();
        assert!(break_with_tool(
            &mut world,
            hit,
            &mut drops,
            &mut inv,
            0,
            false,
            0.9,
            &mut furnaces,
            &mut chests,
            &mut brewing,
            &mut jukeboxes,
            &mut food,
        ));
        assert_eq!(world.get(120, 45, 120), blocks::AIR);
        assert_eq!(drops.drops.len(), 1);
        assert_eq!(drops.drops[0].item, blocks::WOOL as u16);
        assert_eq!(drops.drops[0].count, 1);
        assert_eq!(
            inv.selected(0).dur,
            dur_before,
            "las tijeras NO gastan durabilidad en lana"
        );
    }

    #[test]
    fn fase23_tnt_mechero_caldero_y_brújula_reloj() {
        // Brújula: mirando al norte (yaw 0) con el spawn delante → 0.
        let north = compass_angle(0.0, 0.0, 0.0, 0.0, -10.0);
        assert!(north.abs() < 1e-5, "norte: {}", north);
        let east = compass_angle(0.0, 0.0, 0.0, 10.0, 0.0);
        assert!((east - std::f32::consts::FRAC_PI_2).abs() < 1e-4, "este: {}", east);
        // Reloj: 6000 ticks = mediodía (arriba); 18000 = medianoche.
        assert!(clock_angle(6000).abs() < 1e-5);
        assert!((clock_angle(18000).abs() - std::f32::consts::PI).abs() < 1e-4);

        // TNT + mechero: se retira el bloque y nace la entidad primed.
        let mut world = World::new(WORLD_SEED);
        let mut inv = Inventory::new();
        let (bx, by, bz) = (120i32, 45i32, 120i32);
        world.set(bx, by, bz, blocks::TNT);
        inv.slots[0] = Slot::of(items::FLINT_AND_STEEL, 1);
        let hit_tnt = RayHit {
            block: IVec3::new(bx, by, bz),
            adjacent: IVec3::new(bx, by + 1, bz),
        };
        let dur0 = inv.selected(0).dur;
        assert!(use_flint_and_steel(
            &mut world,
            &mut inv,
            0,
            hit_tnt,
            false,
            crate::world::Dim::Overworld,
        ));
        assert_eq!(world.get(bx, by, bz), blocks::AIR);
        assert_eq!(world.primed_tnt.len(), 1);
        assert_eq!(world.primed_tnt[0].fuse, TNT_FUSE_TICKS);
        assert_eq!(inv.selected(0).dur, dur0 - 1, "el mechero gasta 1 uso");

        // Caldero: cubo de agua → 3 raciones; 3 botellas lo vacían.
        let (cx, cy, cz) = (130i32, 45i32, 130i32);
        world.set(cx, cy, cz, blocks::CAULDRON);
        assert_eq!(world.variant_at(cx, cy, cz), 0);
        let mut player = Player::new(vec3(cx as f32 + 2.5, cy as f32, cz as f32 + 0.5));
        inv.slots[0] = Slot::of(items::WATER_BUCKET, 1);
        let hit_c = RayHit {
            block: IVec3::new(cx, cy, cz),
            adjacent: IVec3::new(cx + 1, cy, cz),
        };
        assert!(use_bucket(
            &mut world,
            &mut player,
            &mut inv,
            0,
            hit_c,
            crate::world::Dim::Overworld,
        ));
        assert_eq!(world.variant_at(cx, cy, cz), 3);
        assert_eq!(inv.selected(0).item, items::BUCKET);
        let mut drops = DropManager::new();
        for esperado in [2u8, 1, 0] {
            inv = Inventory::new();
            inv.slots[0] = Slot::of(items::GLASS_BOTTLE, 1);
            assert!(try_fill_bottle(&mut world, &mut player, &mut inv, 0, hit_c, &mut drops));
            assert_eq!(world.variant_at(cx, cy, cz), esperado);
            assert_eq!(inv.count_of(items::WATER_BOTTLE), 1);
        }
        inv = Inventory::new();
        inv.slots[0] = Slot::of(items::GLASS_BOTTLE, 1);
        assert!(!try_fill_bottle(&mut world, &mut player, &mut inv, 0, hit_c, &mut drops));
        assert_eq!(world.get(cx, cy, cz), blocks::CAULDRON, "el caldero sigue vacío");
    }

    #[test]
    fn fase23_hielo_al_romperse_se_convierte_en_agua_si_tiene_soporte() {
        let mut world = World::new(WORLD_SEED);
        let mut drops = DropManager::new();
        let mut inv = Inventory::new();
        let mut furnaces = crate::furnace::FurnaceRegistry::new();
        let mut chests = crate::chest::ChestRegistry::new();
        let mut brewing = std::collections::BTreeMap::new();
        let mut jukeboxes = crate::jukebox::JukeboxRegistry::new();
        let mut food = FoodState::new();
        // Hielo con piedra debajo → agua fuente.
        let (x, y, z) = (120i32, 50i32, 120i32);
        world.set(x, y - 1, z, blocks::STONE);
        world.set(x, y, z, blocks::ICE);
        let hit = RayHit {
            block: IVec3::new(x, y, z),
            adjacent: IVec3::new(x, y + 1, z),
        };
        assert!(break_with_tool(
            &mut world,
            hit,
            &mut drops,
            &mut inv,
            0,
            false,
            0.5,
            &mut furnaces,
            &mut chests,
            &mut brewing,
            &mut jukeboxes,
            &mut food,
        ));
        assert_eq!(world.get(x, y, z), blocks::water_id(0), "hielo roto → agua");
        assert!(drops.drops.is_empty(), "el hielo no suelta ítem");
        // Hielo sin soporte debajo → se deshace sin agua.
        let (x2, y2, z2) = (124i32, 52i32, 120i32);
        for yy in 40..=52 {
            world.set_raw(x2, yy, z2, blocks::AIR);
        }
        world.set_raw(x2, y2, z2, blocks::ICE);
        let hit2 = RayHit {
            block: IVec3::new(x2, y2, z2),
            adjacent: IVec3::new(x2, y2 + 1, z2),
        };
        assert!(break_with_tool(
            &mut world,
            hit2,
            &mut drops,
            &mut inv,
            0,
            false,
            0.5,
            &mut furnaces,
            &mut chests,
            &mut brewing,
            &mut jukeboxes,
            &mut food,
        ));
        assert_eq!(world.get(x2, y2, z2), blocks::AIR, "sin soporte no hay agua");
    }


    #[test]
    fn fase24_modelo_jugador_orientacion_brazos_y_proyeccion() {
        // Ejes del cuerpo: yaw 0 mira a -Z; la espalda es +Z; la cara
        // queda en el plano frontal (-back = -Z).
        let [right, up, back] = player_axes(0.0);
        assert!((right - vec3(1.0, 0.0, 0.0)).length() < 1e-5);
        assert!((up - vec3(0.0, 1.0, 0.0)).length() < 1e-5);
        assert!((back - vec3(0.0, 0.0, 1.0)).length() < 1e-5);
        // Al girar 90° (yaw = +PI/2) mira hacia +X (forward = -back).
        let [r90, _, b90] = player_axes(std::f32::consts::FRAC_PI_2);
        let fwd90 = -b90;
        assert!((fwd90 - vec3(1.0, 0.0, 0.0)).length() < 1e-5);
        assert!((r90 - vec3(0.0, 0.0, 1.0)).length() < 1e-5);
        // Cabeza con pitch positivo (mirar arriba): el morro sube (+Y).
        let [_, h_up, h_back] = player_head_axes(0.0, 0.5);
        let h_fwd = -h_back;
        assert!(h_fwd.y > 0.4, "mira hacia arriba: {:?}", h_fwd);
        assert!(h_up.y > 0.8);
        // Brazo: a ángulo positivo el extremo cuelga hacia delante (-Z);
        // a ángulo negativo, hacia atrás (+Z).
        let up_pos = player_limb_axes(0.0, 0.5)[1];
        let up_neg = player_limb_axes(0.0, -0.5)[1];
        let down_pos = -up_pos;
        let down_neg = -up_neg;
        assert!(down_pos.z < -0.4, "brazo adelante: {:?}", down_pos);
        assert!(down_neg.z > 0.4, "brazo atrás: {:?}", down_neg);
        // Proyección: un punto centrado delante de la cámara cae en el
        // centro de la pantalla; detrás devuelve None.
        let mut cam = Camera3D::default();
        cam.position = vec3(0.0, 0.0, 0.0);
        cam.target = vec3(0.0, 0.0, -1.0);
        cam.up = vec3(0.0, 1.0, 0.0);
        cam.fovy = 70.0_f32.to_radians();
        cam.z_near = 0.05;
        cam.z_far = 600.0;
        let center = project_world_to_screen(&cam, vec3(0.0, 0.0, -10.0), 1280.0, 720.0)
            .expect("delante de la cámara");
        assert!((center.x - 640.0).abs() < 1.0 && (center.y - 360.0).abs() < 1.0, "{:?}", center);
        let right_pt = project_world_to_screen(&cam, vec3(1.0, 0.0, -10.0), 1280.0, 720.0)
            .expect("a la derecha");
        assert!(right_pt.x > 640.0, "{:?}", right_pt);
        let up_pt = project_world_to_screen(&cam, vec3(0.0, 1.0, -10.0), 1280.0, 720.0)
            .expect("arriba");
        assert!(up_pt.y < 360.0, "mundo +Y es arriba en pantalla: {:?}", up_pt);
        assert!(project_world_to_screen(&cam, vec3(0.0, 0.0, 5.0), 1280.0, 720.0).is_none());
    }


    #[test]
    fn net_recetas_y_duraciones_coinciden_con_el_juego() {
        for id in 0..=crate::net::MAX_NET_ITEM_ID {
            assert_eq!(
                crate::net::net_smelt_result(id),
                crate::furnace::smelt_result(id),
                "receta de horno para item {}",
                id
            );
            assert_eq!(
                crate::net::net_fuel_ticks(id),
                crate::furnace::fuel_ticks(id),
                "combustible para item {}",
                id
            );
            assert_eq!(
                crate::net::net_disc_duration(id),
                crate::jukebox::disc_duration(id),
                "duración de disco para item {}",
                id
            );
        }
        // Rango real de ítems del juego (IDs 0..=400): recetas de brewing
        // idénticas en ambos lados (54 aristas oficiales).
        for a in 0..=400u16 {
            for b in 0..=400u16 {
                assert_eq!(
                    crate::net::net_brew_output(a, b),
                    crate::potions::brew_output(a, b),
                    "brewing {} + {}",
                    a,
                    b
                );
            }
        }
    }

    /// Fase 24: bloques que se rompen al perder el soporte (nieve, hiervas,
    /// flores, setas, caña, cultivos, moco, antorchas, escaleras, puertas,
    /// placas/raíles/cables…) y drops con la herramienta del jugador.
    #[test]
    fn fase24_soporte_rompe_bloques_dependientes_y_suelta_drops() {
        let mut w = World::new(WORLD_SEED);
        let y = 50i32;
        let z = 150i32;
        let hit = |x: i32, yy: i32, zz: i32| RayHit {
            block: IVec3::new(x, yy, zz),
            adjacent: IVec3::new(x, yy + 1, zz),
        };
        // Helper de rotura real (do_break) con drops.
        let break_support = |w: &mut World,
                             drops: &mut DropManager,
                             x: i32,
                             yy: i32,
                             tool: Option<items::ToolInfo>,
                             roll: f32| {
            let mut furnaces = crate::furnace::FurnaceRegistry::new();
            let mut chests = crate::chest::ChestRegistry::new();
            let mut brewing = std::collections::BTreeMap::new();
            let mut jukeboxes = crate::jukebox::JukeboxRegistry::new();
            let ok = do_break(
                w,
                hit(x, yy, z),
                drops,
                false,
                roll,
                tool,
                0,
                &mut furnaces,
                &mut chests,
                &mut brewing,
                &mut jukeboxes,
            );
            assert!(ok, "do_break({},{},{})", x, yy, z);
        };

        // (a) Nieve: se rompe al quitar el bloque de debajo; con pala suelta
        //     una bola de nieve.
        w.set(10, y, z, blocks::STONE);
        w.set(10, y + 1, z, blocks::SNOW_LAYER);
        w.set(10, y, z, blocks::AIR);
        assert_eq!(w.get(10, y + 1, z), blocks::AIR, "nieve sin soporte");
        w.set(12, y, z, blocks::STONE);
        w.set(12, y + 1, z, blocks::SNOW_LAYER);
        let mut drops = DropManager::new();
        let shovel = Some(items::ToolInfo {
            kind: items::ToolKind::Shovel,
            material: items::Material::Wood,
        });
        break_support(&mut w, &mut drops, 12, y, shovel, 0.5);
        assert_eq!(w.get(12, y + 1, z), blocks::AIR);
        assert!(drops.drops.iter().any(|d| d.item == items::SNOWBALL));

        // (b) Flor, hierva alta y setas (con su drop; la flor cae incluso en
        //     rompimiento creativo-like del soporte, patrón flower_popout).
        w.set(14, y, z, blocks::GRASS_BLOCK);
        w.set(14, y + 1, z, blocks::ROSE);
        drops = DropManager::new();
        break_support(&mut w, &mut drops, 14, y, None, 0.5);
        assert_eq!(w.get(14, y + 1, z), blocks::AIR);
        assert!(drops.drops.iter().any(|d| d.item == items::ROSE));

        w.set(16, y, z, blocks::GRASS_BLOCK);
        w.set(16, y + 1, z, blocks::TALL_GRASS);
        drops = DropManager::new();
        break_support(&mut w, &mut drops, 16, y, None, 0.05);
        assert_eq!(w.get(16, y + 1, z), blocks::AIR);
        assert!(drops.drops.iter().any(|d| d.item == items::WHEAT_SEEDS));

        w.set(18, y, z, blocks::DIRT);
        w.set(18, y + 1, z, blocks::MUSHROOM_BROWN);
        w.set(18, y + 2, z, blocks::AIR);
        // Sustituir el sustrato por otro sólido mantiene la seta (Beta 1.6+).
        w.set(18, y, z, blocks::STONE);
        assert_eq!(w.get(18, y + 1, z), blocks::MUSHROOM_BROWN);
        drops = DropManager::new();
        break_support(&mut w, &mut drops, 18, y, None, 0.5);
        assert_eq!(w.get(18, y + 1, z), blocks::AIR);
        assert!(drops
            .drops
            .iter()
            .any(|d| d.item == blocks::MUSHROOM_BROWN as u16));

        // (c) Caña: el soporte roto tira TODA la columna con sus drops.
        w.set(20, y, z, blocks::GRASS_BLOCK);
        w.set(20, y + 1, z, blocks::SUGAR_CANE);
        w.set(20, y + 2, z, blocks::SUGAR_CANE);
        w.set(20, y + 3, z, blocks::SUGAR_CANE);
        drops = DropManager::new();
        break_support(&mut w, &mut drops, 20, y, None, 0.5);
        assert_eq!(w.get(20, y + 1, z), blocks::AIR);
        assert_eq!(w.get(20, y + 2, z), blocks::AIR);
        assert_eq!(w.get(20, y + 3, z), blocks::AIR);
        let cane_count: u32 = drops
            .drops
            .iter()
            .filter(|d| d.item == blocks::SUGAR_CANE as u16)
            .map(|d| d.count as u32)
            .sum();
        assert_eq!(cane_count, 3, "3 cañas caen");

        // (d) Trigo sobre farmland, tallo de melón y moco del Nether.
        w.set(22, y, z, blocks::FARMLAND_DRY);
        w.set(22, y + 1, z, blocks::WHEAT_CROP_7);
        drops = DropManager::new();
        break_support(&mut w, &mut drops, 22, y, None, 0.5);
        assert_eq!(w.get(22, y + 1, z), blocks::AIR);
        assert!(drops.drops.iter().any(|d| d.item == items::WHEAT));

        w.set(24, y, z, blocks::DIRT);
        w.set(24, y + 1, z, blocks::MELON_STEM);
        drops = DropManager::new();
        break_support(&mut w, &mut drops, 24, y, None, 0.5);
        assert_eq!(w.get(24, y + 1, z), blocks::AIR);
        assert!(drops.drops.iter().any(|d| d.item == items::MELON_SEEDS));

        w.set(26, y, z, blocks::SOUL_SAND);
        w.set(26, y + 1, z, blocks::NETHER_WART);
        drops = DropManager::new();
        break_support(&mut w, &mut drops, 26, y, None, 0.5);
        assert_eq!(w.get(26, y + 1, z), blocks::AIR);
        assert!(drops
            .drops
            .iter()
            .any(|d| d.item == blocks::NETHER_WART as u16));

        // (e) Antorcha, palanca, botón, placa, repetidor, raíl y cable.
        for (k, id) in [
            (30, blocks::TORCH),
            (32, blocks::STONE_BUTTON_UP),
            (34, blocks::WOOD_PLATE),
            (36, blocks::RAIL),
            (38, blocks::wire_id(0)),
            (40, blocks::repeater_id(0, 1, false)),
        ] {
            w.set(k, y, z, blocks::STONE);
            w.set(k, y + 1, z, id);
            drops = DropManager::new();
            break_support(&mut w, &mut drops, k, y, None, 0.5);
            assert_eq!(w.get(k, y + 1, z), blocks::AIR, "componente {}", k);
            assert!(!drops.drops.is_empty(), "drop de componente {}", k);
        }
        // Palanca en cara lateral de un bloque (sin otro soporte).
        w.set(42, y, z, blocks::STONE);
        w.set(43, y, z, blocks::LEVER_OFF);
        w.set(42, y, z, blocks::AIR);
        assert_eq!(w.get(43, y, z), blocks::AIR, "palanca lateral sin soporte");

        // (f) Escalera y puerta: soporte lateral/inferior y drops.
        w.set(48, y, z, blocks::STONE);
        w.set(47, y, z, blocks::LADDER);
        w.set_variant(47, y, z, 0); // soporte en +X (48,y,z).
        drops = DropManager::new();
        break_support(&mut w, &mut drops, 48, y, None, 0.5);
        assert_eq!(w.get(47, y, z), blocks::AIR, "escalera sin soporte");
        assert!(drops.drops.iter().any(|d| d.item == items::LADDER));

        w.set(50, y, z, blocks::STONE);
        w.set(50, y + 1, z, blocks::WOOD_DOOR_CLOSED_BOTTOM);
        w.set(50, y + 2, z, blocks::WOOD_DOOR_CLOSED_TOP);
        drops = DropManager::new();
        break_support(&mut w, &mut drops, 50, y, None, 0.5);
        assert_eq!(w.get(50, y + 1, z), blocks::AIR);
        assert_eq!(w.get(50, y + 2, z), blocks::AIR);
        assert!(drops.drops.iter().any(|d| d.item == items::WOOD_DOOR));

        // (g) Pastel: se destruye sin drop; cambiar hierba por tierra NO
        //     rompe la flor (sigue siendo sustrato válido).
        w.set(52, y, z, blocks::STONE);
        w.set(52, y + 1, z, blocks::CAKE);
        w.set(52, y, z, blocks::AIR);
        assert_eq!(w.get(52, y + 1, z), blocks::AIR, "pastel sin soporte");
        w.set(54, y, z, blocks::GRASS_BLOCK);
        w.set(54, y + 1, z, blocks::ROSE);
        w.set(54, y, z, blocks::DIRT);
        assert_eq!(w.get(54, y + 1, z), blocks::ROSE, "flor sobre tierra");
        w.set(54, y, z, blocks::AIR);
        assert_eq!(w.get(54, y + 1, z), blocks::AIR, "flor sin soporte");
    }
}
