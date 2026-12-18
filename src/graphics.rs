//! Fase 1 de shaders opcionales: presets de calidad gráfica y atmósfera.
//!
//! - [`GraphicsQuality::Classic`] es el render clásico (por defecto): no usa
//!   niebla ni postproceso y mantiene el camino de respaldo `draw_mesh` /
//!   shader «cutout» exactamente como antes.
//! - [`GraphicsQuality::Enhanced`] activa niebla atmosférica en el shader del
//!   mundo ([`crate::world_gpu`]), tinte de dimensión/hora/clima y un
//!   postproceso 2D barato sobre el render target del mundo: gradación de
//!   color, viñeta y tinte/ondulación subacuática. El HUD y los menús se
//!   dibujan después a resolución nativa, así que nunca se ven afectados.
//!
//! La lógica pura vive aquí (sin OpenGL) para poder testear valores,
//! uniformes y neutralidad del modo clásico sin contexto gráfico.

use crate::world::Dim;

/// Preset de calidad gráfica seleccionable en Opciones.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GraphicsQuality {
    /// Render clásico (por defecto): pixel-art original sin postproceso.
    Classic,
    /// Efectos opcionales baratos: niebla, grading, viñeta y agua.
    Enhanced,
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
        }
    }

    /// Nombre estable para diagnóstico/tests.
    pub fn name(self) -> &'static str {
        match self {
            GraphicsQuality::Classic => "classic",
            GraphicsQuality::Enhanced => "enhanced",
        }
    }

    /// Siguiente preset al pulsar el botón «Gráficos» (alterna ambos).
    pub fn next(self) -> Self {
        match self {
            GraphicsQuality::Classic => GraphicsQuality::Enhanced,
            GraphicsQuality::Enhanced => GraphicsQuality::Classic,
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
}

/// Parámetros visuales de un frame (fog + grading + agua). En clásico todos
/// los efectos están neutros; en mejorado se calculan de forma determinista
/// a partir de dimensión, reloj, clima y si la cámara está bajo el agua.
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
}

impl VisualAtmosphere {
    /// Valores neutros del render clásico: fog strength 0 (el shader del
    /// mundo salta el mix), grading identidad, sin viñeta ni agua.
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
        }
    }

    /// Atmósfera del preset «Mejorado». Los valores son deliberadamente
    /// sutiles para no romper el estilo pixel-art ni la legibilidad.
    pub fn enhanced(
        dim: Dim,
        tick: u32,
        precip: bool,
        storm: bool,
        underwater: bool,
    ) -> Self {
        let mut v = Self {
            fog_color: [0.0, 0.0, 0.0],
            fog_start: 40.0,
            fog_end: 120.0,
            fog_strength: 0.80,
            tint: [1.0, 1.0, 1.0],
            tint_strength: 0.0,
            saturation: 1.0,
            contrast: 1.0,
            brightness: 1.0,
            vignette: 0.18,
            water_color: [0.06, 0.24, 0.48],
            water_amount: 0.0,
            water_wobble: 0.0,
        };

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

        v
    }

    /// Convierte la atmósfera en los cuatro `vec4` del material de
    /// postproceso. `time` (segundos) anima la ondulación subacuática.
    pub fn postprocess_uniforms(&self, time: f32) -> PostprocessUniforms {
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_toggle_cycles_between_classic_and_enhanced() {
        assert_eq!(GraphicsQuality::default(), GraphicsQuality::Classic);
        assert_eq!(GraphicsQuality::Classic.name(), "classic");
        assert_eq!(GraphicsQuality::Enhanced.name(), "enhanced");
        assert_eq!(GraphicsQuality::Classic.label(), "Clásico");
        assert_eq!(GraphicsQuality::Enhanced.label(), "Mejorado");
        assert_eq!(
            GraphicsQuality::Classic.next(),
            GraphicsQuality::Enhanced
        );
        assert_eq!(
            GraphicsQuality::Enhanced.next(),
            GraphicsQuality::Classic
        );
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
        let u = v.postprocess_uniforms(1.5);
        assert_eq!(u.grade_tint, [1.0, 1.0, 1.0, 0.0]);
        assert_eq!(u.grade_adjust, [1.0, 1.0, 1.0, 0.0]);
        assert_eq!(u.water_color[3], 0.0);
        assert_eq!(u.fx_params, [1.5, 0.0, 0.0, 0.0]);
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
        let u = water.postprocess_uniforms(3.0);
        assert!(u.water_color[3] > 0.2);
        assert_eq!(u.fx_params[0], 3.0);
        assert_eq!(u.fx_params[1], 1.0);
    }
}
