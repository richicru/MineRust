//! Fase 17E (ingeniería, ROADMAP 17E §2): frustum culling de chunks.
//!
//! `Boot::render()` dibuja los 144 chunks del mundo cada frame; la
//! cámara (fov y 70°, aspect 16:9 → fov x ≈ 96°) solo ve una
//! fracción. Este módulo extrae los 6 planos de la frustum
//! view-projection (Gribb-Hartmann, convención glam de vectores
//! columna + RH-GL de macroquad) y testea la ESFERA ENVOLVENTE de
//! cada chunk contra ellos: los chunks enteramente fuera se saltan
//! (la GPU los habría clipeado igual). El culling es CONSERVADOR —
//! la esfera contiene la caja del chunk — nunca pula geometría
//! visible.

use macroquad::math::{Mat4, Vec3, vec3};

/// Radio de la esfera envolvente de un chunk: medio-diagonal de la
/// caja 16×256×16 = √(8² + 128² + 8²) = √16512 ≈ 128.4990. (Literal
/// precomputado — `f32::sqrt`/`powi` no son const en este toolchain;
/// el test lo verifica contra el sqrt en runtime. Actualizado al subir
/// WORLD_HEIGHT de 128 a 256: el radio antiguo de 128 capas dejaba fuera
/// de la esfera las capas bajas y podía ocultar el terreno.)
pub const CHUNK_SPHERE_RADIUS: f32 = 128.49902;

/// Frustum de visión: 6 planos `[nx, ny, nz, d]` NORMALIZADOS; un
/// punto p está dentro si `n·p + d ≥ 0` para los 6.
#[derive(Debug, Clone)]
pub struct Frustum {
    pub planes: [[f32; 4]; 6],
}

impl Frustum {
    /// Extrae los 6 planos de una matriz view-projection — LA que
    /// construye macroquad (`Camera3D::matrix()`):
    /// `Mat4::perspective_rh_gl(fovy, aspect, z_near, z_far) *
    /// Mat4::look_at_rh(pos, target, up)`. Convención glam (vectores
    /// columna): `clip = M·p̃`, filas row0..row3 = clip x/y/z/w. Con
    /// RH-GL (`z_clip ∈ [−w, w]`, NDC [−1,1]) un punto está dentro
    /// iff `−w ≤ x,y,z ≤ w`, es decir `(row_i ± row_3)·p̃ ≥ 0`:
    /// left = row0+row3, right = row3−row0, bottom = row1+row3,
    /// top = row3−row1, near = row2+row3, far = row3−row2. Cada
    /// 4-vector se normaliza por ‖n‖ (d también).
    pub fn from_matrix(vp: Mat4) -> Frustum {
        let r0 = vp.row(0);
        let r1 = vp.row(1);
        let r2 = vp.row(2);
        let r3 = vp.row(3);
        let sums = [
            r0 + r3, // left   (x ≥ −w)
            r3 - r0, // right  (x ≤ w)
            r1 + r3, // bottom (y ≥ −w)
            r3 - r1, // top    (y ≤ w)
            r2 + r3, // near   (z ≥ −w)
            r3 - r2, // far    (z ≤ w)
        ];
        let mut planes = [[0.0f32; 4]; 6];
        for (i, p) in sums.into_iter().enumerate() {
            let n = Vec3::new(p.x, p.y, p.z);
            let len = n.length();
            if len > 1e-9 {
                planes[i] = [n.x / len, n.y / len, n.z / len, p.w / len];
            }
        }
        Frustum { planes }
    }

    /// ¿La esfera (centro `c`, radio `r`) intersecta el frustum?
    /// Fuente si AlgÚN plano la deja enteramente de un lado:
    /// `n·c + d < −r`.
    pub fn sphere_visible(&self, c: Vec3, r: f32) -> bool {
        self.planes.iter().all(|pl| {
            let d = pl[0] * c.x + pl[1] * c.y + pl[2] * c.z + pl[3];
            d >= -r
        })
    }
}

/// Centro de la esfera envolvente del chunk en coordenadas de chunk
/// (funciona con chunks dinámicos negativos o >= CHUNKS).
pub fn chunk_center_coords(cx: i32, cz: i32) -> Vec3 {
    let s = crate::world::CHUNK_SIZE as f32;
    vec3(
        cx as f32 * s + s / 2.0,
        crate::world::WORLD_HEIGHT as f32 / 2.0,
        cz as f32 * s + s / 2.0,
    )
}

/// Centro de la esfera envolvente del chunk `ci` — indexado histórico de
/// la región inicial (`ci = cz * CHUNKS_X + cx`).
#[allow(dead_code)]
pub fn chunk_center(ci: usize) -> Vec3 {
    let cx = (ci % crate::world::CHUNKS_X) as i32;
    let cz = (ci / crate::world::CHUNKS_X) as i32;
    chunk_center_coords(cx, cz)
}

/// ¿El chunk en coords (cx, cz) es visible (su esfera envolvente toca el
/// frustum)?
pub fn chunk_visible_coords(f: &Frustum, cx: i32, cz: i32) -> bool {
    f.sphere_visible(chunk_center_coords(cx, cz), CHUNK_SPHERE_RADIUS)
}

/// ¿El chunk inicial `ci` es visible (índice de la región 12×12)?
#[allow(dead_code)]
pub fn chunk_visible(f: &Frustum, ci: usize) -> bool {
    f.sphere_visible(chunk_center(ci), CHUNK_SPHERE_RADIUS)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// VP sintético con LA MISMA fórmula que `Camera3D::matrix()`
    /// (perspective_rh_gl * look_at_rh, up = +Y) — sin necesidad de
    /// ventana (los unit tests corren headless).
    fn vp(pos: Vec3, target: Vec3, fovy: f32, aspect: f32) -> Mat4 {
        Mat4::perspective_rh_gl(fovy, aspect, 0.05, 600.0)
            * Mat4::look_at_rh(pos, target, vec3(0.0, 1.0, 0.0))
    }

    const FOVY: f32 = 70.0_f32.to_radians();
    const ASPECT: f32 = 16.0 / 9.0;

    #[test]
    fn planos_normalizados() {
        let f = Frustum::from_matrix(vp(
            vec3(0.0, 32.0, 0.0),
            vec3(10.0, 32.0, 0.0),
            FOVY,
            ASPECT,
        ));
        for pl in f.planes.iter() {
            let n = vec3(pl[0], pl[1], pl[2]);
            assert!(
                (n.length() - 1.0).abs() < 1e-4,
                "plano no normalizado: {:?}",
                n
            );
        }
    }

    #[test]
    fn delante_visible_detras_pulido() {
        // Cámara en (0,32,0) mirando a +X.
        let f = Frustum::from_matrix(vp(
            vec3(0.0, 32.0, 0.0),
            vec3(10.0, 32.0, 0.0),
            FOVY,
            ASPECT,
        ));
        assert!(f.sphere_visible(vec3(50.0, 32.0, 0.0), 1.0));
        assert!(!f.sphere_visible(vec3(-50.0, 32.0, 0.0), 1.0));
    }

    #[test]
    fn plano_cercano_y_lejano_pulen() {
        let f = Frustum::from_matrix(vp(
            vec3(0.0, 0.0, 0.0),
            vec3(10.0, 0.0, 0.0),
            FOVY,
            ASPECT,
        ));
        // z_near = 0.05: esfera a 0.01 con r 0.001 → ENTERAMENTE tras
        // el plano cercano → pulida.
        assert!(!f.sphere_visible(vec3(0.01, 0.0, 0.0), 0.001));
        // … pero a 0.5 visible.
        assert!(f.sphere_visible(vec3(0.5, 0.0, 0.0), 0.1));
        // z_far = 600: a 300 visible; a 700 (r 1) pulida.
        assert!(f.sphere_visible(vec3(300.0, 0.0, 0.0), 1.0));
        assert!(!f.sphere_visible(vec3(700.0, 0.0, 0.0), 1.0));
    }

    #[test]
    fn pitch_arriba_y_abajo() {
        // Mirando ARRIBA (pitch > 0): la esfera de arriba es visible,
        // la de abajo (a 50 bajo el ojo) queda fuera.
        let up = Frustum::from_matrix(vp(
            vec3(0.0, 0.0, 0.0),
            vec3(0.0, 10.0, 1.0),
            FOVY,
            ASPECT,
        ));
        assert!(up.sphere_visible(vec3(0.0, 40.0, 4.0), 1.0));
        assert!(!up.sphere_visible(vec3(0.0, -50.0, 0.0), 1.0));
        // Mirando ABAJO: al revés.
        let down = Frustum::from_matrix(vp(
            vec3(0.0, 0.0, 0.0),
            vec3(0.0, -10.0, 1.0),
            FOVY,
            ASPECT,
        ));
        assert!(down.sphere_visible(vec3(0.0, -40.0, 4.0), 1.0));
        assert!(!down.sphere_visible(vec3(0.0, 50.0, 0.0), 1.0));
    }

    #[test]
    fn tangente_al_plano_cuenta_visible() {
        // Frontera inclusiva (d ≥ −r): esfera ENTERAMENTE tras el
        // plano cercano (0.03 + 0.01 = 0.04 < z_near 0.05) → pulida.
        // La tangencia EXACTA es frágil en f32 (normalizar el plano
        // introduce ~1e-7) → se prueba con márgenes de 1e-4 a cada
        // lado del borde (−0.0099 ≥ −0.01 visible / −0.0101 pulida).
        let f = Frustum::from_matrix(vp(
            vec3(0.0, 0.0, 0.0),
            vec3(10.0, 0.0, 0.0),
            FOVY,
            ASPECT,
        ));
        assert!(!f.sphere_visible(vec3(0.03, 0.0, 0.0), 0.01));
        assert!(f.sphere_visible(vec3(0.0401, 0.0, 0.0), 0.01));
        assert!(!f.sphere_visible(vec3(0.0399, 0.0, 0.0), 0.01));
        assert!(f.sphere_visible(vec3(0.06, 0.0, 0.0), 0.02));
    }

    #[test]
    fn chunk_center_indexado_como_world() {
        // ci = cz * CHUNKS_X + cx (world.rs).
        let c = chunk_center(54); // 54 = 4*12 + 6 → (cx=6, cz=4)
        assert!((c.x - 104.0).abs() < 1e-4); // 6*16 + 8
        assert!((c.y - 128.0).abs() < 1e-4); // 256/2
        assert!((c.z - 72.0).abs() < 1e-4); // 4*16 + 8
        // El literal del radio coincide con la media diagonal calculada
        // en runtime para la caja 16×WORLD_HEIGHT×16.
        let half_h = crate::world::WORLD_HEIGHT as f32 / 2.0;
        let expect = (8.0f32 * 8.0 + half_h * half_h + 8.0 * 8.0).sqrt();
        assert!((CHUNK_SPHERE_RADIUS - expect).abs() < 1e-3);
    }

    #[test]
    fn chunk_visible_spawn_mirando_minus_z() {
        // equivalents de juego: ojo en (96.5, 24.6, 96.5) mirando −Z
        // (yaw 0). El chunk de DELANTE (cz=4: z 64..80, ci=54) es
        // visible; con la esfera de 256 capas (radio ~128.5) los chunks
        // inmediatamente detrás siguen siendo conservadores (visibles),
        // pero los claramente alejados (cz=14: centro z=232) se pulen.
        let eye = vec3(96.5, 24.6, 96.5);
        let f = Frustum::from_matrix(vp(eye, eye + vec3(0.0, 0.0, -10.0), FOVY, ASPECT));
        assert!(chunk_visible(&f, 54)); // (cx=6, cz=4) delante
        assert!(chunk_visible_coords(&f, 6, 10)); // conservador: aún toca el frustum
        assert!(!chunk_visible_coords(&f, 6, 14)); // (z=232) detrás lejano
        assert!(!chunk_visible_coords(&f, 0, 14)); // esquina trasera lejana
    }

    #[test]
    fn sanidad_global_desde_el_centro() {
        // Desde el centro del mundo mirando al horizonte, una parte
        // (no toda) de los 144 chunks es visible.
        let eye = vec3(96.0, 32.0, 96.0);
        let f = Frustum::from_matrix(vp(eye, eye + vec3(0.0, 0.0, -10.0), FOVY, ASPECT));
        let vis = (0..crate::world::CHUNKS_X * crate::world::CHUNKS_Z)
            .filter(|&ci| chunk_visible(&f, ci))
            .count();
        assert!(vis > 0 && vis < crate::world::CHUNKS_X * crate::world::CHUNKS_Z);
    }
    #[test]
    fn esfera_cubre_las_256_capas() {
        // Regresión: al subir WORLD_HEIGHT a 256 el radio debe cubrir
        // desde y=0 hasta y=255; con el radio viejo (128 capas) el terreno
        // de y=4 podía quedar fuera y el culling ocultaba el suelo.
        let c = chunk_center(0);
        assert!(c.y - CHUNK_SPHERE_RADIUS <= 0.0);
        assert!(c.y + CHUNK_SPHERE_RADIUS >= crate::world::WORLD_HEIGHT as f32);
    }

}