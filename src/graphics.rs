//! Shaders opcionales por niveles: presets de calidad gráfica y atmósfera.
//!
//! - [`GraphicsQuality::Classic`] (por defecto): render original sin
//!   postproceso; mantiene el camino directo/fallback `draw_mesh` intacto.
//! - [`GraphicsQuality::Enhanced`]: Fase 1 + Fase 2. Niebla atmosférica en
//!   el shader del mundo, tinte dimensión/hora/clima, postproceso 2D con
//!   gradación de color, viñeta, agua, bloom suave, FXAA y efectos de
//!   daño/fuego en pantalla.
//! - [`GraphicsQuality::High`]: todo lo anterior con bloom **multi-pase**
//!   (prefiltro + blur separable en cuarto de resolución), mapeo tonal
//!   fílmico, nitidez adaptativa, grano de película sutil, mayor ondulación
//!   subacuática, distorsión térmica al arder y **halo solar/lunar con
//!   destello anamórfico y halos de lente** proyectados desde la cámara.
//! - [`GraphicsQuality::Ultra`]: opcional y más costoso; añade **cielo
//!   procedural con nubes fbm en movimiento**, **viento en hojas/plantas**
//!   (desplazamiento en el vertex shader del mundo), **rayos crepusculares
//!   suaves desde el bloom**, **aberración cromática** y **motion blur de
//!   cámara**. Solo los activa este preset (los demás quedan intactos).
//!
//! La lógica pura (presets, valores, uniformes) vive aquí sin OpenGL para
//! poder testearse de forma determinista; los shaders están en `main.rs`
//! (`POSTPROCESS_*`) y en `world_gpu.rs` (niebla, viento y cielo).

use crate::world::Dim;
use macroquad::prelude::Vec3;

/// Preset de calidad gráfica seleccionable en Opciones.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GraphicsQuality {
    /// Render clásico (por defecto): pixel-art original sin postproceso.
    Classic,
    /// Efectos opcionales de bajo/medio coste (Fase 1 + Fase 2).
    Enhanced,
    /// Efectos altos (Fase 1 + 2 + 3): más muestras y procesado de color.
    High,
    /// Efectos opcionales ultracinematográficos (cielo procedural, viento,
    /// rayos desde bloom, aberración cromática y motion blur).
    Ultra,
}

impl Default for GraphicsQuality {
    fn default() -> Self {
        GraphicsQuality::Classic
    }
}

impl GraphicsQuality {
    /// Etiqueta corta para la UI (botón/ayuda de Opciones).
    pub fn label(self) -> &'static str {
        match self {
            GraphicsQuality::Classic => "Clásico",
            GraphicsQuality::Enhanced => "Mejorado",
            GraphicsQuality::High => "Alto",
            GraphicsQuality::Ultra => "Ultra",
        }
    }

    /// Nombre estable para diagnóstico/tests/variable de entorno.
    pub fn name(self) -> &'static str {
        match self {
            GraphicsQuality::Classic => "classic",
            GraphicsQuality::Enhanced => "enhanced",
            GraphicsQuality::High => "high",
            GraphicsQuality::Ultra => "ultra",
        }
    }

    /// Siguiente preset al pulsar el botón «Gráficos».
    pub fn next(self) -> Self {
        match self {
            GraphicsQuality::Classic => GraphicsQuality::Enhanced,
            GraphicsQuality::Enhanced => GraphicsQuality::High,
            GraphicsQuality::High => GraphicsQuality::Ultra,
            GraphicsQuality::Ultra => GraphicsQuality::Classic,
        }
    }

    /// Parser tolerante para `MC_GRAPHICS` (y tests).
    pub fn from_token(token: &str) -> Option<Self> {
        match token.trim().to_lowercase().as_str() {
            "classic" | "clasico" | "clásico" => Some(GraphicsQuality::Classic),
            "enhanced" | "mejorado" => Some(GraphicsQuality::Enhanced),
            "high" | "alto" => Some(GraphicsQuality::High),
            "ultra" | "extremo" | "cinematic" | "cinemático" | "cinematico" => {
                Some(GraphicsQuality::Ultra)
            }
            _ => None,
        }
    }
}

/// Uniformes del material de postproceso 2D (todos `vec4` para que el bloque
/// de uniforms sea simple y compatible con GLSL 100 / OpenGL 2.1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PostprocessUniforms {
    /// `GradeTint`: rgb = tinte multiplicativo; a = intensidad 0..1.
    pub grade_tint: [f32; 4],
    /// `GradeAdjust`: x = saturación, y = contraste, z = brillo,
    /// w = intensidad de viñeta.
    pub grade_adjust: [f32; 4],
    /// `WaterColor`: rgb = color del velo subacuático; a = mezcla 0..1.
    pub water_color: [f32; 4],
    /// `FxParams`: x = tiempo en segundos, y = amplitud de ondulación
    /// subacuática (0 = sin ondulación), z/w reservados.
    pub fx_params: [f32; 4],
    /// `BloomParams`: x = umbral de brillo, y = fuerza, z = radio en texels,
    /// w = intensidad de FXAA (0 = desactivado).
    pub bloom_params: [f32; 4],
    /// `DetailParams`: x = nitidez (unsharp), y = mezcla de tone mapping
    /// fílmico, z = grano de película, w reservado (0).
    pub detail_params: [f32; 4],
    /// `ScreenFx`: x = destello de daño, y = ardiendo, z = salud baja
    /// (pulso rojo), w reservado.
    pub screen_fx: [f32; 4],
    /// `TexelSize`: x = 1/ancho, y = 1/alto del render target, z = aspecto
    /// (ancho/alto, para halos/rayos), w reservado.
    pub texel_size: [f32; 4],
    /// `SunParams`: xy = posición del Sol/Luna en UV del render target
    /// (0..1, origen inferior izquierdo GL), z = intensidad (0 = sin rayos),
    /// w = visible (1) / oculto (0).
    pub sun_params: [f32; 4],
    /// `UltraParams`: x = 1 activa el modo cinemático (rayos desde bloom,
    /// aberración cromática y motion blur; 0 en Clásico/Mejorado/Alto),
    /// y = fuerza de aberración cromática (en UV), z/w = vector de motion
    /// blur de cámara en UV por frame.
    pub ultra_params: [f32; 4],
}

/// Parámetros visuales de un frame (fog + grading + agua + postproceso).
/// En clásico todos los efectos están neutros; en mejorado/alto se calculan
/// de forma determinista a partir de dimensión, reloj, clima y agua.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisualAtmosphere {
    pub fog_color: [f32; 3],
    pub fog_start: f32,
    pub fog_end: f32,
    pub fog_strength: f32,
    pub tint: [f32; 3],
    pub tint_strength: f32,
    pub saturation: f32,
    pub contrast: f32,
    pub brightness: f32,
    pub vignette: f32,
    pub water_color: [f32; 3],
    pub water_amount: f32,
    pub water_wobble: f32,
    /// Fase 2: bloom suave (radio simple) y FXAA.
    pub bloom_threshold: f32,
    pub bloom_strength: f32,
    pub bloom_radius: f32,
    pub fxaa: f32,
    /// Fase 3 (Alto): nitidez, tone mapping fílmico y grano de película.
    pub sharpen: f32,
    pub tone_map: f32,
    pub film_grain: f32,
}

impl VisualAtmosphere {
    /// Valores neutros del render clásico: fog strength 0 (el shader del
    /// mundo salta el mix), grading identidad, sin viñeta, agua, bloom ni FXAA.
    pub fn classic() -> Self {
        Self {
            fog_color: [0.0, 0.0, 0.0],
            fog_start: 1.0,
            fog_end: 2.0,
            fog_strength: 0.0,
            tint: [1.0, 1.0, 1.0],
            tint_strength: 0.0,
            saturation: 1.0,
            contrast: 1.0,
            brightness: 1.0,
            vignette: 0.0,
            water_color: [0.06, 0.24, 0.48],
            water_amount: 0.0,
            water_wobble: 0.0,
            bloom_threshold: 1.0,
            bloom_strength: 0.0,
            bloom_radius: 1.0,
            fxaa: 0.0,
            sharpen: 0.0,
            tone_map: 0.0,
            film_grain: 0.0,
        }
    }

    /// Atmósfera del preset «Mejorado» (Fase 1 + Fase 2). Los valores son
    /// deliberadamente sutiles para no romper el estilo pixel-art.
    pub fn enhanced(
        dim: Dim,
        tick: u32,
        precip: bool,
        storm: bool,
        underwater: bool,
    ) -> Self {
        let mut v = Self::classic();
        v.fog_start = 40.0;
        v.fog_end = 120.0;
        v.fog_strength = 0.80;
        v.saturation = 1.0;
        v.contrast = 1.0;
        v.brightness = 1.0;
        v.vignette = 0.18;

        match dim {
            Dim::Nether => {
                // Niebla corta y cálida: refuerza la sensación de caverna.
                v.fog_color = [0.20, 0.045, 0.025];
                v.fog_start = 16.0;
                v.fog_end = 72.0;
                v.fog_strength = 0.88;
                v.tint = [1.08, 0.94, 0.88];
                v.tint_strength = 0.75;
                v.saturation = 1.06;
                v.contrast = 1.04;
                v.vignette = 0.22;
            }
            Dim::End => {
                // Bruma violácea fría y lejana, coherente con el cielo oscuro.
                v.fog_color = [0.035, 0.018, 0.065];
                v.fog_start = 30.0;
                v.fog_end = 118.0;
                v.fog_strength = 0.82;
                v.tint = [0.94, 0.92, 1.12];
                v.tint_strength = 0.80;
                v.saturation = 1.02;
                v.contrast = 1.03;
                v.vignette = 0.20;
            }
            Dim::Overworld => {
                if storm {
                    // Tormenta: bruma gris-azul más cercana y contraste suave.
                    let (r, g, b) = crate::time::sky_color(tick);
                    v.fog_color = [r * 0.30, g * 0.30, b * 0.30];
                    v.fog_start = 28.0;
                    v.fog_end = 92.0;
                    v.fog_strength = 0.92;
                    v.tint = [0.84, 0.90, 1.02];
                    v.tint_strength = 0.85;
                    v.saturation = 0.96;
                    v.contrast = 1.05;
                    v.vignette = 0.24;
                } else if precip {
                    // Lluvia/nieve: atmósfera más húmeda y algo más densa.
                    let (r, g, b) = crate::time::sky_color(tick);
                    v.fog_color = [r * 0.55, g * 0.55, b * 0.55];
                    v.fog_start = 36.0;
                    v.fog_end = 108.0;
                    v.fog_strength = 0.88;
                    v.tint = [0.92, 0.97, 1.04];
                    v.tint_strength = 0.75;
                    v.saturation = 0.98;
                    v.contrast = 1.03;
                    v.vignette = 0.20;
                } else {
                    // Día cálido ↔ noche fría (interpolación suave con el reloj).
                    let (r, g, b) = crate::time::sky_color(tick);
                    let day = crate::time::day_factor(tick);
                    v.fog_color = [r, g, b];
                    v.fog_start = 54.0;
                    v.fog_end = 148.0;
                    v.fog_strength = 0.80;
                    v.tint = [
                        0.90 + 0.15 * day,
                        0.94 + 0.06 * day,
                        1.06 - 0.13 * day,
                    ];
                    v.tint_strength = 0.55 + 0.10 * (1.0 - day);
                    v.saturation = 1.00 + 0.05 * day;
                    v.contrast = 1.02 + 0.02 * day;
                    v.vignette = 0.16 + 0.02 * (1.0 - day);
                }
            }
        }

        if underwater {
            // Bajo el agua la niebla se vuelve azul, muy corta, y el
            // postproceso añade velo + ondulación sutil de pantalla.
            v.fog_color = [0.055, 0.22, 0.46];
            v.fog_start = 1.2;
            v.fog_end = 26.0;
            v.fog_strength = 0.94;
            v.water_color = [0.06, 0.24, 0.48];
            v.water_amount = 0.28;
            v.water_wobble = 1.0;
            v.vignette = v.vignette.max(0.26);
        }

        // Fase 2: bloom suave de radio simple y FXAA (efectos opcionales).
        v.bloom_threshold = 0.70;
        v.bloom_strength = 0.28;
        v.bloom_radius = 3.0;
        v.fxaa = 1.0;
        v
    }

    /// Atmósfera del preset «Alto» (Fases 1–4): bloom multi-pase, mapeo
    /// tonal fílmico, nitidez adaptativa, grano sutil, agua/calor más
    /// expresivos y halo/destello solar con halos de lente.
    pub fn high(
        dim: Dim,
        tick: u32,
        precip: bool,
        storm: bool,
        underwater: bool,
    ) -> Self {
        let mut v = Self::enhanced(dim, tick, precip, storm, underwater);
        v.bloom_threshold = 0.60;
        v.bloom_strength = 0.55;
        v.bloom_radius = 4.5;
        v.sharpen = 0.32;
        v.tone_map = 0.65;
        v.film_grain = 0.008;
        v.saturation = (v.saturation + 0.03).min(1.15);
        v.contrast = (v.contrast + 0.03).min(1.12);
        v.vignette = (v.vignette + 0.03).min(0.34);
        v.fog_strength = (v.fog_strength + 0.03).min(0.96);
        if underwater {
            v.water_wobble = 1.5;
            v.water_amount = (v.water_amount + 0.03).min(0.45);
        }
        v
    }

    /// Atmósfera del preset «Ultra» (opcional): parte de Alto y sube
    /// ligeramente bloom, nitidez, contraste y agua. El cielo procedural,
    /// el viento, los rayos desde bloom, la aberración cromática y el motion
    /// blur se activan aparte para no alterar Clásico/Mejorado/Alto.
    pub fn ultra(
        dim: Dim,
        tick: u32,
        precip: bool,
        storm: bool,
        underwater: bool,
    ) -> Self {
        let mut v = Self::high(dim, tick, precip, storm, underwater);
        v.bloom_threshold = 0.55;
        v.bloom_strength = 0.64;
        v.bloom_radius = 5.5;
        v.sharpen = 0.36;
        v.tone_map = 0.72;
        v.film_grain = 0.010;
        v.saturation = (v.saturation + 0.02).min(1.16);
        v.contrast = (v.contrast + 0.02).min(1.14);
        v.vignette = (v.vignette + 0.02).min(0.36);
        if underwater {
            v.water_wobble = 1.8;
            v.water_amount = (v.water_amount + 0.02).min(0.47);
        }
        v
    }

    /// Atmósfera correspondiente al preset elegido.
    pub fn for_quality(
        quality: GraphicsQuality,
        dim: Dim,
        tick: u32,
        precip: bool,
        storm: bool,
        underwater: bool,
    ) -> Self {
        match quality {
            GraphicsQuality::Classic => Self::classic(),
            GraphicsQuality::Enhanced => Self::enhanced(dim, tick, precip, storm, underwater),
            GraphicsQuality::High => Self::high(dim, tick, precip, storm, underwater),
            GraphicsQuality::Ultra => Self::ultra(dim, tick, precip, storm, underwater),
        }
    }

    /// Convierte la atmósfera en los `vec4` del material de postproceso.
    /// `time` anima la ondulación/grano, `texel` es 1/tamaño del target y
    /// `screen_fx` trae [daño, fuego, salud_baja, reservado].
    pub fn postprocess_uniforms(
        &self,
        time: f32,
        texel: [f32; 2],
        screen_fx: [f32; 4],
        sun_params: [f32; 4],
        ultra_params: [f32; 4],
    ) -> PostprocessUniforms {
        PostprocessUniforms {
            grade_tint: [
                self.tint[0],
                self.tint[1],
                self.tint[2],
                self.tint_strength,
            ],
            grade_adjust: [
                self.saturation,
                self.contrast,
                self.brightness,
                self.vignette,
            ],
            water_color: [
                self.water_color[0],
                self.water_color[1],
                self.water_color[2],
                self.water_amount,
            ],
            fx_params: [time.max(0.0), self.water_wobble, 0.0, 0.0],
            bloom_params: [
                self.bloom_threshold,
                self.bloom_strength,
                self.bloom_radius,
                self.fxaa,
            ],
            detail_params: [self.sharpen, self.tone_map, self.film_grain, 0.0],
            screen_fx,
            texel_size: [
                texel[0].max(1.0 / 16_384.0),
                texel[1].max(1.0 / 16_384.0),
                (texel[1] / texel[0].max(1.0 / 16_384.0)).max(0.1),
                0.0,
            ],
            sun_params,
            ultra_params,
        }
    }
}

/// Cambio angular de la mirada entre dos frames proyectado sobre la base
/// derecha/arriba de la vista actual, para el motion blur de cámara de
/// «Ultra». Devuelve `[dx, dy]` (positivo = giro a la derecha / hacia
/// arriba); ceros si no hay cambio o si el salto es enorme (teletransporte,
/// cambio de mundo) para no emborronar la pantalla entera.
pub fn look_motion_delta(prev: Vec3, cur: Vec3) -> [f32; 2] {
    let cl = cur.length();
    let pl = prev.length();
    if cl < 1e-5 || pl < 1e-5 {
        return [0.0, 0.0];
    }
    let f = cur / cl;
    let pf = prev / pl;
    let df = f - pf;
    let dl = df.length();
    if !(0.0001..0.35).contains(&dl) {
        return [0.0, 0.0];
    }
    let right_raw = f.cross(Vec3::Y);
    if right_raw.length_squared() <= 1e-4 {
        return [0.0, 0.0];
    }
    let right = right_raw.normalize();
    let up = right.cross(f);
    [df.dot(right), df.dot(up)]
}

/// Cobertura de nubes del cielo procedural «Ultra» (0..1): despejado con
/// algunas nubes, más cubierto con lluvia y casi cerrado en tormenta.
pub fn cloud_cover(precip: bool, storm: bool) -> f32 {
    if storm {
        0.92
    } else if precip {
        0.65
    } else {
        0.31
    }
}

/// Construye los parámetros del cielo procedural «Ultra» para la vista
/// actual. Devuelve `None` fuera del Overworld (Nether/End conservan su
/// cielo plano clásico). `forward` es la mirada de la cámara y `up_hint`
/// su referencia vertical (normalmente +Y).
pub fn sky_settings(
    dim: Dim,
    tick: u32,
    precip: bool,
    storm: bool,
    sky_color: [f32; 3],
    forward: Vec3,
    up_hint: Vec3,
    fov_y_rad: f32,
    aspect: f32,
    cloud_time: f32,
) -> Option<crate::world_gpu::SkySettings> {
    if dim != Dim::Overworld {
        return None;
    }
    let fl = forward.length();
    if fl < 1e-5 {
        return None;
    }
    let f = forward / fl;
    let right_raw = f.cross(up_hint);
    let rl = right_raw.length();
    if rl < 1e-4 {
        return None;
    }
    let right = right_raw / rl;
    let up = right.cross(f);
    let day = crate::time::day_factor(tick);
    let night = 1.0 - day;
    let (sx, sy, sz) = crate::time::sun_dir(tick);
    let (mx, my, mz) = crate::time::moon_dir(tick);
    // El resplandor solar se apaga con lluvia/tormenta y bajo el horizonte;
    // la luna solo brilla de noche y con cielo despejado.
    let sun_vis = if precip {
        0.0
    } else {
        let up_t = ((sy + 0.08) / 0.18).clamp(0.0, 1.0);
        (0.30 + 0.70 * sy.max(0.0)) * up_t * (0.35 + 0.65 * day)
    };
    let moon_vis = if precip {
        0.0
    } else {
        let up_t = ((my + 0.08) / 0.18).clamp(0.0, 1.0);
        up_t * night * 0.85
    };
    let tan_y = (fov_y_rad * 0.5).tan().max(0.05);
    let tan_x = tan_y * aspect.max(0.1);
    let storm_fx = if storm {
        1.0
    } else if precip {
        0.55
    } else {
        0.0
    };
    Some(crate::world_gpu::SkySettings {
        sky_color,
        day,
        night,
        cloud_cover: cloud_cover(precip, storm),
        storm: storm_fx,
        time: cloud_time.max(0.0),
        sun_dir: [sx, sy, sz],
        sun_intensity: sun_vis,
        moon_dir: [mx, my, mz],
        moon_intensity: moon_vis,
        cam_right: [right.x, right.y, right.z],
        cam_up: [up.x, up.y, up.z],
        cam_forward: [f.x, f.y, f.z],
        tan_x,
        tan_y,
    })
}

/// Proyecta el Sol (de día) o la Luna (de noche) a UV del render target para
/// los rayos crepusculares/halo del preset Alto. Devuelve `[u, v, intensidad,
/// visible]`; todo ceros si no hay astro visible (Nether/End, lluvia/tormenta,
/// detrás de la cámara, bajo el horizonte o fuera de pantalla).
///
/// `u/v` usan el mismo espacio que el postproceso (origen inferior izquierdo:
/// u=0 izquierda, v=0 abajo), derivado de la base de cámara (`forward`,
/// `up_hint`), el FOV vertical y el aspecto. Es lógica pura (sin GL) para
/// poder testearla y para no depender de la matriz de proyección del backend.
pub fn sun_screen_params(
    dim: Dim,
    tick: u32,
    precip: bool,
    forward: Vec3,
    up_hint: Vec3,
    fov_y_rad: f32,
    aspect: f32,
) -> [f32; 4] {
    if dim != Dim::Overworld || precip {
        return [0.0; 4];
    }
    let fl = forward.length();
    if fl < 1e-5 {
        return [0.0; 4];
    }
    let f = forward / fl;
    let right_raw = f.cross(up_hint);
    let rl = right_raw.length();
    if rl < 1e-4 {
        // Mirando exactamente al cénit/nadir: base indeterminada.
        return [0.0; 4];
    }
    let right = right_raw / rl;
    let up = right.cross(f);

    let day = crate::time::day_factor(tick);
    let (sx, sy, sz) = crate::time::sun_dir(tick);
    let (mx, my, mz) = crate::time::moon_dir(tick);
    let (dir, intensity) = if sy > 0.03 && day > 0.05 {
        (Vec3::new(sx, sy, sz), day)
    } else if my > 0.03 {
        (Vec3::new(mx, my, mz), (1.0 - day) * 0.55)
    } else {
        return [0.0; 4];
    };
    let dir = dir.normalize_or_zero();
    if dir.length_squared() < 0.5 {
        return [0.0; 4];
    }
    let dotf = dir.dot(f);
    if dotf <= 0.05 {
        return [0.0; 4];
    }
    let tan_y = (fov_y_rad * 0.5).tan().max(0.05);
    let tan_x = tan_y * aspect.max(0.1);
    let nx = dir.dot(right) / (dotf * tan_x);
    let ny = dir.dot(up) / (dotf * tan_y);
    if nx.abs() > 1.45 || ny.abs() > 1.45 {
        return [0.0; 4];
    }
    let edge = ((1.45 - nx.abs()) / 0.45)
        .clamp(0.0, 1.0)
        .min(((1.45 - ny.abs()) / 0.45).clamp(0.0, 1.0));
    let strength = intensity * edge;
    if strength <= 0.01 {
        return [0.0; 4];
    }
    // NDC (-1..1, y arriba) → UV del render target (0..1, y arriba).
    [nx * 0.5 + 0.5, ny * 0.5 + 0.5, strength, 1.0]
}

/// Convierte el estado de juego en el `vec4` `ScreenFx` del postproceso:
/// x = destello de daño reciente, y = ardiendo, z = pulso de salud baja
/// (1 HP → 1.0, 6 HP → ~0.17, > 6 HP → 0), w reservado.
pub fn screen_fx_uniform(hurt_flash: f32, burning: bool, health: i32) -> [f32; 4] {
    let low_health = if (1..=6).contains(&health) {
        (7 - health) as f32 / 6.0
    } else {
        0.0
    };
    [
        hurt_flash.clamp(0.0, 1.0),
        if burning { 1.0 } else { 0.0 },
        low_health.clamp(0.0, 1.0),
        0.0,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_toggle_cycles_four_presets_and_parses_tokens() {
        assert_eq!(GraphicsQuality::default(), GraphicsQuality::Classic);
        assert_eq!(GraphicsQuality::Classic.name(), "classic");
        assert_eq!(GraphicsQuality::Enhanced.name(), "enhanced");
        assert_eq!(GraphicsQuality::High.name(), "high");
        assert_eq!(GraphicsQuality::Classic.label(), "Clásico");
        assert_eq!(GraphicsQuality::Enhanced.label(), "Mejorado");
        assert_eq!(GraphicsQuality::High.label(), "Alto");
        assert_eq!(GraphicsQuality::Ultra.name(), "ultra");
        assert_eq!(GraphicsQuality::Ultra.label(), "Ultra");
        let q1 = GraphicsQuality::Classic.next();
        let q2 = q1.next();
        let q3 = q2.next();
        let q4 = q3.next();
        assert_eq!(q1, GraphicsQuality::Enhanced);
        assert_eq!(q2, GraphicsQuality::High);
        assert_eq!(q3, GraphicsQuality::Ultra);
        assert_eq!(q4, GraphicsQuality::Classic);

        assert_eq!(
            GraphicsQuality::from_token("classic"),
            Some(GraphicsQuality::Classic)
        );
        assert_eq!(
            GraphicsQuality::from_token(" Clásico "),
            Some(GraphicsQuality::Classic)
        );
        assert_eq!(
            GraphicsQuality::from_token("MEJORADO"),
            Some(GraphicsQuality::Enhanced)
        );
        assert_eq!(
            GraphicsQuality::from_token("high"),
            Some(GraphicsQuality::High)
        );
        assert_eq!(GraphicsQuality::from_token("alto"), Some(GraphicsQuality::High));
        assert_eq!(GraphicsQuality::from_token("ultra"), Some(GraphicsQuality::Ultra));
        assert_eq!(GraphicsQuality::from_token("Cinemático"), Some(GraphicsQuality::Ultra));
        assert_eq!(GraphicsQuality::from_token("extremo"), Some(GraphicsQuality::Ultra));
    }

    #[test]
    fn classic_atmosphere_is_completely_neutral() {
        let v = VisualAtmosphere::classic();
        assert_eq!(v.fog_strength, 0.0);
        assert_eq!(v.tint_strength, 0.0);
        assert_eq!(v.saturation, 1.0);
        assert_eq!(v.contrast, 1.0);
        assert_eq!(v.brightness, 1.0);
        assert_eq!(v.vignette, 0.0);
        assert_eq!(v.water_amount, 0.0);
        assert_eq!(v.water_wobble, 0.0);
        assert_eq!(v.bloom_strength, 0.0);
        assert_eq!(v.fxaa, 0.0);
        assert_eq!(v.sharpen, 0.0);
        assert_eq!(v.tone_map, 0.0);
        assert_eq!(v.film_grain, 0.0);
        let u = v.postprocess_uniforms(1.5, [1.0 / 1280.0, 1.0 / 720.0], [0.0; 4], [0.0; 4], [0.0; 4]);
        assert_eq!(u.grade_tint, [1.0, 1.0, 1.0, 0.0]);
        assert_eq!(u.grade_adjust, [1.0, 1.0, 1.0, 0.0]);
        assert_eq!(u.water_color[3], 0.0);
        assert_eq!(u.fx_params, [1.5, 0.0, 0.0, 0.0]);
        assert_eq!(u.bloom_params[1], 0.0);
        assert_eq!(u.bloom_params[3], 0.0, "FXAA apagado en Clásico");
        assert_eq!(u.detail_params, [0.0, 0.0, 0.0, 0.0]);
        assert_eq!(u.screen_fx, [0.0; 4]);
        assert_eq!(u.texel_size[0], 1.0 / 1280.0);
        assert_eq!(u.ultra_params, [0.0; 4]);
    }

    #[test]
    fn enhanced_atmosphere_varies_by_dimension_weather_and_time() {
        let day_clear = VisualAtmosphere::enhanced(Dim::Overworld, 6000, false, false, false);
        let night_clear =
            VisualAtmosphere::enhanced(Dim::Overworld, 18000, false, false, false);
        let rain = VisualAtmosphere::enhanced(Dim::Overworld, 6000, true, false, false);
        let storm = VisualAtmosphere::enhanced(Dim::Overworld, 6000, true, true, false);
        let nether = VisualAtmosphere::enhanced(Dim::Nether, 6000, false, false, false);
        let end = VisualAtmosphere::enhanced(Dim::End, 6000, false, false, false);

        assert!(day_clear.fog_strength > 0.5 && day_clear.fog_start < day_clear.fog_end);
        assert!(rain.fog_end < day_clear.fog_end, "lluvia acerca la niebla");
        assert!(storm.fog_end < rain.fog_end, "tormenta acerca aún más la niebla");
        assert!(storm.vignette > day_clear.vignette);
        assert!(day_clear.tint[0] > night_clear.tint[0], "día más cálido que noche");
        assert!(night_clear.tint[2] > day_clear.tint[2], "noche más fría/azulada");
        assert!(nether.tint[0] > nether.tint[2], "Nether cálido");
        assert!(end.tint[2] > end.tint[0], "End violáceo/frío");
        assert!(nether.fog_end < day_clear.fog_end);
        assert!(end.fog_end < day_clear.fog_end);

        for v in [day_clear, night_clear, rain, storm, nether, end] {
            assert!(v.fog_strength > 0.0 && v.fog_strength <= 1.0);
            assert!(v.saturation > 0.8 && v.saturation < 1.3);
            assert!(v.contrast > 0.8 && v.contrast < 1.3);
            assert!(v.brightness > 0.8 && v.brightness < 1.3);
            assert!(v.vignette > 0.0 && v.vignette < 0.4);
            assert_eq!(v.water_amount, 0.0);
            assert_eq!(v.water_wobble, 0.0);
            // Fase 2 activa en Mejorado: bloom suave + FXAA; sin Fase 3.
            assert!(v.bloom_strength > 0.0 && v.bloom_strength <= 0.5);
            assert!(v.bloom_threshold > 0.3 && v.bloom_threshold < 0.9);
            assert!(v.bloom_radius >= 1.0);
            assert_eq!(v.fxaa, 1.0);
            assert_eq!(v.sharpen, 0.0);
            assert_eq!(v.tone_map, 0.0);
            assert_eq!(v.film_grain, 0.0);
        }
    }

    #[test]
    fn enhanced_underwater_tints_and_wobbles_the_screen() {
        let land = VisualAtmosphere::enhanced(Dim::Overworld, 6000, false, false, false);
        let water = VisualAtmosphere::enhanced(Dim::Overworld, 6000, false, false, true);
        assert!(water.fog_strength > land.fog_strength);
        assert!(water.fog_end < 30.0, "niebla subacuática corta");
        assert!(water.fog_color[2] > water.fog_color[0], "bruma azulada");
        assert!(water.water_amount > 0.2 && water.water_amount < 0.5);
        assert_eq!(water.water_wobble, 1.0);
        assert!(water.vignette >= 0.26);
        let u = water.postprocess_uniforms(
            3.0,
            [0.001, 0.002],
            [0.25, 0.5, 0.75, 0.0],
            [0.0; 4],
            [0.0; 4],
        );
        assert!(u.water_color[3] > 0.2);
        assert_eq!(u.fx_params[0], 3.0);
        assert_eq!(u.fx_params[1], 1.0);
        assert_eq!(u.screen_fx, [0.25, 0.5, 0.75, 0.0]);
    }

    #[test]
    fn high_adds_phase3_quality_over_enhanced() {
        let e = VisualAtmosphere::enhanced(Dim::Overworld, 6000, false, false, false);
        let h = VisualAtmosphere::high(Dim::Overworld, 6000, false, false, false);
        assert!(h.bloom_strength > e.bloom_strength, "bloom más intenso");
        assert!(h.bloom_threshold < e.bloom_threshold, "umbral de bloom más bajo");
        assert!(h.bloom_radius > e.bloom_radius, "radio de bloom mayor");
        assert_eq!(h.fxaa, 1.0);
        assert!(h.sharpen > 0.0 && h.sharpen < 1.0);
        assert!(h.tone_map > 0.0 && h.tone_map <= 1.0);
        assert!(h.film_grain > 0.0 && h.film_grain < 0.05);
        assert!(h.fog_strength > e.fog_strength && h.fog_strength <= 1.0);
        assert!(h.vignette >= e.vignette && h.vignette < 0.4);
        let sun_test = [0.25, 0.75, 0.8, 1.0];
        let land_u = h.postprocess_uniforms(0.0, [0.001, 0.0005], [0.0; 4], sun_test, [0.0; 4]);
        assert_eq!(land_u.detail_params[0], h.sharpen);
        assert_eq!(land_u.sun_params, sun_test);
        assert!((land_u.texel_size[2] - 0.5).abs() < 1e-5, "aspecto en TexelSize.z");
        assert_eq!(land_u.detail_params[1], h.tone_map);
        assert_eq!(land_u.detail_params[2], h.film_grain);
        assert_eq!(land_u.bloom_params[0], h.bloom_threshold);
        assert_eq!(land_u.bloom_params[1], h.bloom_strength);
        assert_eq!(land_u.bloom_params[2], h.bloom_radius);
        assert_eq!(land_u.bloom_params[3], 1.0);

        let ew = VisualAtmosphere::enhanced(Dim::Overworld, 6000, false, false, true);
        let hw = VisualAtmosphere::high(Dim::Overworld, 6000, false, false, true);
        assert!(hw.water_wobble > ew.water_wobble);
        assert!(hw.water_amount >= ew.water_amount);
        assert!(hw.water_amount < 0.5);

        assert_eq!(
            VisualAtmosphere::for_quality(GraphicsQuality::Classic, Dim::Overworld, 6000, false, false, false),
            VisualAtmosphere::classic()
        );
        assert_eq!(
            VisualAtmosphere::for_quality(GraphicsQuality::Enhanced, Dim::Nether, 6000, false, false, false),
            VisualAtmosphere::enhanced(Dim::Nether, 6000, false, false, false)
        );
        assert_eq!(
            VisualAtmosphere::for_quality(GraphicsQuality::High, Dim::End, 6000, false, false, false),
            VisualAtmosphere::high(Dim::End, 6000, false, false, false)
        );
    }

    #[test]
    fn look_motion_delta_detects_turns_and_ignores_teleports() {
        let fwd = Vec3::new(0.0, 0.0, -1.0);
        assert_eq!(look_motion_delta(fwd, fwd), [0.0, 0.0]);
        let right_turn = Vec3::new(0.1, 0.0, -1.0);
        let d = look_motion_delta(fwd, right_turn);
        assert!(d[0] > 0.05, "giro a la derecha positivo: {:?}", d);
        assert!(d[1].abs() < 1e-4);
        let up_turn = Vec3::new(0.0, 0.1, -1.0);
        let du = look_motion_delta(fwd, up_turn);
        assert!(du[1] > 0.05, "giro hacia arriba positivo: {:?}", du);
        assert!(du[0].abs() < 1e-4);
        // Teletransporte / cambio brusco de orientación → sin blur.
        assert_eq!(
            look_motion_delta(fwd, Vec3::new(1.0, 0.0, 0.0)),
            [0.0, 0.0]
        );
        assert_eq!(look_motion_delta(fwd, Vec3::ZERO), [0.0, 0.0]);
        assert_eq!(look_motion_delta(Vec3::Y, -Vec3::Y), [0.0, 0.0]);
    }

    #[test]
    fn ultra_extends_high_and_builds_procedural_sky_only_in_overworld() {
        let h = VisualAtmosphere::high(Dim::Overworld, 6000, false, false, false);
        let u = VisualAtmosphere::ultra(Dim::Overworld, 6000, false, false, false);
        assert!(u.bloom_strength > h.bloom_strength);
        assert!(u.bloom_threshold < h.bloom_threshold);
        assert!(u.bloom_radius > h.bloom_radius);
        assert!(u.sharpen >= h.sharpen);
        assert!(u.tone_map >= h.tone_map);
        assert!(u.film_grain >= h.film_grain);
        assert_eq!(
            VisualAtmosphere::for_quality(
                GraphicsQuality::Ultra,
                Dim::Nether,
                6000,
                false,
                false,
                false
            ),
            VisualAtmosphere::ultra(Dim::Nether, 6000, false, false, false)
        );
        let uparams = [1.0, 0.0035, 0.004, -0.002];
        let pu = u.postprocess_uniforms(2.0, [0.001, 0.001], [0.0; 4], [0.0; 4], uparams);
        assert_eq!(pu.ultra_params, uparams);

        assert_eq!(cloud_cover(false, false), 0.31);
        assert!(cloud_cover(true, false) > cloud_cover(false, false));
        assert!(cloud_cover(true, true) > cloud_cover(true, false));

        let fwd = Vec3::new(0.0, 0.0, -1.0);
        let clear = sky_settings(
            Dim::Overworld,
            6000,
            false,
            false,
            [0.55, 0.78, 0.95],
            fwd,
            Vec3::Y,
            70.0f32.to_radians(),
            16.0 / 9.0,
            12.0,
        )
        .expect("cielo Overworld");
        assert!(clear.day > 0.99 && clear.night < 0.01);
        assert!(clear.sun_intensity > 0.4, "sol visible de día");
        assert!(clear.cloud_cover > 0.2 && clear.cloud_cover < 0.6);
        assert!((clear.cam_right[0] - 1.0).abs() < 1e-4, "derecha = +X mirando a -Z");
        assert!((clear.cam_up[1] - 1.0).abs() < 1e-4);
        assert!(clear.tan_x > clear.tan_y, "16:9 ensancha el eje horizontal");
        assert_eq!(clear.time, 12.0);

        let storm = sky_settings(
            Dim::Overworld,
            6000,
            true,
            true,
            [0.2, 0.2, 0.25],
            fwd,
            Vec3::Y,
            70.0f32.to_radians(),
            16.0 / 9.0,
            0.0,
        )
        .unwrap();
        assert_eq!(storm.sun_intensity, 0.0, "sin sol con tormenta");
        assert_eq!(storm.moon_intensity, 0.0);
        assert!(storm.storm > 0.9 && storm.cloud_cover > 0.9);

        let night = sky_settings(
            Dim::Overworld,
            18000,
            false,
            false,
            [0.01, 0.02, 0.05],
            fwd,
            Vec3::Y,
            70.0f32.to_radians(),
            16.0 / 9.0,
            0.0,
        )
        .unwrap();
        assert!(night.day < 0.01 && night.night > 0.99);
        assert!(night.moon_intensity > 0.1, "luna visible de noche");
        assert_eq!(night.sun_intensity, 0.0, "sol bajo el horizonte");

        assert!(sky_settings(
            Dim::Nether,
            6000,
            false,
            false,
            [0.15, 0.02, 0.02],
            fwd,
            Vec3::Y,
            70.0f32.to_radians(),
            16.0 / 9.0,
            0.0,
        )
        .is_none());
        assert!(sky_settings(
            Dim::Overworld,
            6000,
            false,
            false,
            [0.55, 0.78, 0.95],
            Vec3::ZERO,
            Vec3::Y,
            70.0f32.to_radians(),
            16.0 / 9.0,
            0.0,
        )
        .is_none());
    }

    #[test]
    fn screen_fx_maps_damage_fire_and_low_health() {
        assert_eq!(screen_fx_uniform(0.0, false, 20), [0.0, 0.0, 0.0, 0.0]);
        assert_eq!(screen_fx_uniform(1.5, true, 1), [1.0, 1.0, 1.0, 0.0]);
        let mid = screen_fx_uniform(0.4, false, 4);
        assert!((mid[0] - 0.4).abs() < 1e-6);
        assert_eq!(mid[1], 0.0);
        assert!((mid[2] - 0.5).abs() < 1e-6);
        assert_eq!(screen_fx_uniform(0.0, false, 0)[2], 0.0, "muerto no pulsa");
        assert_eq!(screen_fx_uniform(0.0, false, 7)[2], 0.0);
    }

    #[test]
    fn sun_screen_projection_points_to_visible_celestial_in_uv_space() {
        // Tick 1000: Sol por el este, sobre el horizonte (day_factor=1).
        // Cámara mirando directamente al Sol: proyección al centro (0.5,0.5).
        let (sx, sy, sz) = crate::time::sun_dir(1000);
        let fwd = Vec3::new(sx, sy, sz);
        let p = sun_screen_params(
            Dim::Overworld,
            1000,
            false,
            fwd,
            Vec3::Y,
            70.0f32.to_radians(),
            16.0 / 9.0,
        );
        assert!((p[0] - 0.5).abs() < 0.02, "u centro: {}", p[0]);
        assert!((p[1] - 0.5).abs() < 0.02, "v centro: {}", p[1]);
        assert!(p[2] > 0.5, "intensidad diurna: {}", p[2]);
        assert_eq!(p[3], 1.0);

        // Mirando al lado opuesto: Sol detrás de la cámara → sin rayos.
        assert_eq!(
            sun_screen_params(
                Dim::Overworld,
                1000,
                false,
                -fwd,
                Vec3::Y,
                70.0f32.to_radians(),
                16.0 / 9.0
            ),
            [0.0; 4]
        );
        // Nether/End y precipitación no tienen Sol visible.
        for d in [Dim::Nether, Dim::End] {
            assert_eq!(
                sun_screen_params(
                    d,
                    1000,
                    false,
                    fwd,
                    Vec3::Y,
                    70.0f32.to_radians(),
                    16.0 / 9.0
                ),
                [0.0; 4]
            );
        }
        assert_eq!(
            sun_screen_params(
                Dim::Overworld,
                1000,
                true,
                fwd,
                Vec3::Y,
                70.0f32.to_radians(),
                16.0 / 9.0
            ),
            [0.0; 4]
        );
        // Noche (tick 18000): Luna en el cénit; cámara casi hacia arriba
        // (ligeramente inclinada para tener base válida) ve la Luna.
        let pn = sun_screen_params(
            Dim::Overworld,
            18000,
            false,
            Vec3::new(0.08, 0.995, 0.0),
            Vec3::Y,
            70.0f32.to_radians(),
            16.0 / 9.0,
        );
        assert!(pn[2] > 0.1 && pn[2] < 0.6, "brillo lunar moderado: {}", pn[2]);
        assert_eq!(pn[3], 1.0);
    }
}
