//! Streaming de chunks (mejora 5, 17-dic-2026).
//!
//! La región inicial del Overworld mide 192×192×256 (12×12 chunks), pero la
//! generación automática añade chunks dinámicos al acercarse al borde. Este
//! módulo mantiene una **ventana activa de chunks** alrededor del jugador
//! (radio configurable con `MC_CHUNK_RADIUS`, 9 chunks por defecto): los
//! chunks que salen descargan sus mallas CPU/GPU y los que entran se
//! reconstruyen desde los voxels del mundo; las ediciones viven en `World`
//! (y en el guardado v28), nunca se pierden.
//!
//! La máscara activa se indexa igual que `World::chunks` (incluidos los
//! chunks dinámicos con coords negativas o >= CHUNKS) y crece cuando el
//! generador añade chunks nuevos.

use crate::world::{World, CHUNKS_X, CHUNKS_Z};

/// Radio por defecto en chunks (distancia euclídea en el plano de chunks).
pub const DEFAULT_RADIUS: i32 = 9;
/// Radio mínimo/máximo admitido por `MC_CHUNK_RADIUS`.
pub const MIN_RADIUS: i32 = 2;
pub const MAX_RADIUS: i32 = 16;

/// Gestor puro de la ventana activa de chunks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkStreamer {
    /// Radio en chunks.
    pub radius: i32,
    /// Centro actual en coordenadas de chunk.
    pub center: (i32, i32),
    /// Máscara de chunks activos (indexado lineal `cz * CHUNKS_X + cx`).
    pub active: Vec<bool>,
    /// Nº de chunks activos.
    pub loaded_count: usize,
}

impl ChunkStreamer {
    /// Radio desde `MC_CHUNK_RADIUS` (si falta o es inválido: 9).
    pub fn radius_from_env() -> i32 {
        std::env::var("MC_CHUNK_RADIUS")
            .ok()
            .and_then(|s| s.trim().parse::<i32>().ok())
            .map(|r| r.clamp(MIN_RADIUS, MAX_RADIUS))
            .unwrap_or(DEFAULT_RADIUS)
    }

    /// Crea el streamer con la ventana ya centrada en `(cx, cz)` (sin
    /// transiciones pendientes: el mundo recién generado ya tiene mallas).
    pub fn new(radius: i32, cx: i32, cz: i32) -> ChunkStreamer {
        let radius = radius.clamp(MIN_RADIUS, MAX_RADIUS);
        let active = Self::mask_for(cx, cz, radius);
        let loaded_count = active.iter().filter(|&&a| a).count();
        ChunkStreamer {
            radius,
            center: (cx, cz),
            active,
            loaded_count,
        }
    }

    /// Crea el streamer para la posición de mundo `(x,z)` con el radio del
    /// entorno.
    pub fn from_world_pos(x: f32, z: f32) -> ChunkStreamer {
        let cx = (x.floor() as i32).div_euclid(crate::world::CHUNK_SIZE as i32);
        let cz = (z.floor() as i32).div_euclid(crate::world::CHUNK_SIZE as i32);
        Self::new(Self::radius_from_env(), cx, cz)
    }

    /// Máscara de chunks iniciales (12×12) dentro de `radius` (distancia
    /// euclídea entre centros de chunk) para el centro `(cx, cz)`. API
    /// histórica de tests; para mundos con chunks dinámicos se usa
    /// [`ChunkStreamer::mask_for_world`].
    pub fn mask_for(cx: i32, cz: i32, radius: i32) -> Vec<bool> {
        let r2 = radius * radius;
        let mut out = Vec::with_capacity(CHUNKS_X * CHUNKS_Z);
        for czi in 0..CHUNKS_Z as i32 {
            for cxi in 0..CHUNKS_X as i32 {
                let dx = cxi - cx;
                let dz = czi - cz;
                out.push(dx * dx + dz * dz <= r2);
            }
        }
        out
    }

    /// Máscara de la ventana activa sobre TODOS los chunks actuales del
    /// mundo (incluidos los dinámicos con coordenadas negativas o
    /// >= CHUNKS), en el orden de índices de `World`.
    pub fn mask_for_world(world: &World, cx: i32, cz: i32, radius: i32) -> Vec<bool> {
        let r2 = radius * radius;
        let mut out = Vec::with_capacity(world.chunk_count());
        for i in 0..world.chunk_count() {
            let (ccx, ccz) = world.chunk_coords(i);
            let dx = ccx - cx;
            let dz = ccz - cz;
            out.push(dx * dx + dz * dz <= r2);
        }
        out
    }

    /// ¿Hay que recalcular la ventana considerando el mundo actual?
    #[inline]
    pub fn needs_update_world(&self, world: &World, cx: i32, cz: i32) -> bool {
        self.center != (cx, cz) || self.active.len() != world.chunk_count()
    }

    /// Actualiza la ventana sobre el mundo actual (admite crecimiento de
    /// chunks dinámicos). Devuelve (entran, salen) como índices.
    pub fn update_world(&mut self, world: &World, cx: i32, cz: i32) -> (Vec<usize>, Vec<usize>) {
        let next = Self::mask_for_world(world, cx, cz, self.radius);
        let mut load = Vec::new();
        let mut unload = Vec::new();
        let old_len = self.active.len();
        for i in 0..next.len() {
            let was = i < old_len && self.active[i];
            if next[i] && !was {
                load.push(i);
            } else if !next[i] && was {
                unload.push(i);
            }
        }
        self.active = next;
        self.center = (cx, cz);
        self.loaded_count = self.active.iter().filter(|&&a| a).count();
        (load, unload)
    }

    /// Como [`ChunkStreamer::reset_to`] pero para un mundo con chunks
    /// dinámicos (máscara del tamaño actual del mundo).
    pub fn reset_to_world(&mut self, world: &World, cx: i32, cz: i32) {
        self.center = (cx, cz);
        self.active = Self::mask_for_world(world, cx, cz, self.radius);
        self.loaded_count = self.active.iter().filter(|&&a| a).count();
    }

    #[inline]
    pub fn total(&self) -> usize {
        self.active.len()
    }

    #[inline]
    pub fn is_active(&self, ci: usize) -> bool {
        self.active.get(ci).copied().unwrap_or(false)
    }

    /// ¿Hay que recalcular la ventana para el centro `(cx, cz)`?
    #[inline]
    pub fn needs_update(&self, cx: i32, cz: i32) -> bool {
        self.center != (cx, cz)
    }

    /// Actualiza la ventana al centro `(cx, cz)`. Devuelve `(entran,
    /// salen)`: índices de chunks que pasan de inactivo a activo y de
    /// activo a inactivo, en orden estable.
    pub fn update(&mut self, cx: i32, cz: i32) -> (Vec<usize>, Vec<usize>) {
        let next = Self::mask_for(cx, cz, self.radius);
        let mut load = Vec::new();
        let mut unload = Vec::new();
        for i in 0..next.len().min(self.active.len()) {
            if next[i] && !self.active[i] {
                load.push(i);
            } else if !next[i] && self.active[i] {
                unload.push(i);
            }
        }
        self.active = next;
        self.center = (cx, cz);
        self.loaded_count = self.active.iter().filter(|&&a| a).count();
        (load, unload)
    }

    /// Fuerza una nueva ventana centrada en `(cx, cz)` sin devolver
    /// transiciones (usado al crear/cargar mundo con las mallas ya
    /// reconstruidas).
    pub fn reset_to(&mut self, cx: i32, cz: i32) {
        *self = Self::new(self.radius, cx, cz);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radio_por_defecto_cubre_el_mundo_desde_el_spawn() {
        let s = ChunkStreamer::new(DEFAULT_RADIUS, 6, 6); // spawn (96,96) -> chunk 6,6
        assert_eq!(s.total(), CHUNKS_X * CHUNKS_Z);
        assert_eq!(s.loaded_count, 144, "radio 9 cubre los 12x12 desde el centro");
        assert!(s.is_active(0));
        assert!(s.is_active(143));
    }

    #[test]
    fn ventana_pequena_y_transiciones() {
        let mut s = ChunkStreamer::new(2, 2, 2);
        // Radio 2: (dx²+dz² ≤ 4) = 13 chunks.
        assert_eq!(s.loaded_count, 13);
        assert!(s.is_active(2 + 2 * CHUNKS_X));
        assert!(!s.is_active(0));
        let (load, unload) = s.update(2, 8);
        assert_eq!(s.center, (2, 8));
        assert_eq!(s.loaded_count, 13);
        // Se desplaza 6 chunks en Z: deben salir los de arriba y entrar
        // los de abajo; nada se queda a medias.
        assert!(!unload.is_empty(), "salen chunks");
        assert!(!load.is_empty(), "entran chunks");
        for ci in unload {
            assert!(!s.is_active(ci));
        }
        for ci in load {
            assert!(s.is_active(ci));
        }
        // Actualizar al mismo centro no produce transiciones.
        let (l2, u2) = s.update(2, 8);
        assert!(l2.is_empty() && u2.is_empty());
        // El radio se acota al rango permitido.
        let small = ChunkStreamer::new(0, 6, 6);
        assert_eq!(small.radius, MIN_RADIUS);
        let huge = ChunkStreamer::new(999, 6, 6);
        assert_eq!(huge.radius, MAX_RADIUS);
    }

    #[test]
    fn mascara_coincide_con_distancia_euclidea() {
        for (cx, cz, r) in [(0, 0, 3), (11, 11, 4), (6, 6, 2), (3, 9, 5)] {
            let m = ChunkStreamer::mask_for(cx, cz, r);
            for iz in 0..CHUNKS_Z {
                for ix in 0..CHUNKS_X {
                    let dx = ix as i32 - cx;
                    let dz = iz as i32 - cz;
                    let expect = dx * dx + dz * dz <= r * r;
                    assert_eq!(m[ix + iz * CHUNKS_X], expect);
                }
            }
        }
    }

    #[test]
    fn from_world_pos_y_reset() {
        let s = ChunkStreamer::from_world_pos(96.5, 96.5);
        assert_eq!(s.center, (6, 6));
        assert_eq!(s.radius, ChunkStreamer::radius_from_env());
        let mut s2 = s.clone();
        s2.update(0, 0);
        assert_ne!(s2.center, s.center);
        s2.reset_to(6, 6);
        assert_eq!(s2, s);
    }

    #[test]
    fn ventana_dinamica_crece_con_chunks_generados() {
        let mut w = World::new(crate::world::WORLD_SEED);
        // Genera un chunk al este de la región inicial (más allá de 192).
        assert!(w.generate_chunk_at(CHUNKS_X as i32, 6).is_some());
        assert_eq!(w.chunk_count(), CHUNKS_X * CHUNKS_Z + 1);
        let mut s = ChunkStreamer::new(2, CHUNKS_X as i32 - 1, 6);
        assert!(s.needs_update_world(&w, CHUNKS_X as i32, 6));
        let (load, unload) = {
            let r = s.update_world(&w, CHUNKS_X as i32, 6);
            assert!(!s.needs_update_world(&w, CHUNKS_X as i32, 6));
            assert!(s.is_active(w.chunk_index_at_coord(CHUNKS_X as i32, 6).unwrap()));
            assert_eq!(s.active.len(), w.chunk_count());
            r
        };
        assert!(load.contains(&(w.chunk_index_at_coord(CHUNKS_X as i32, 6).unwrap())));
        assert!(!unload.is_empty(), "salen chunks al desplazar la ventana");
        // La máscara dinámica sigue la distancia euclídea en coords reales.
        let m = ChunkStreamer::mask_for_world(&w, CHUNKS_X as i32, 6, 2);
        assert_eq!(m.len(), w.chunk_count());
        // Solo existen los chunks generados: (12,6) + los iniciales cercanos
        // (11,5),(11,6),(11,7),(10,6) = 5 activos.
        assert_eq!(m.iter().filter(|&&a| a).count(), 5);
    }

}
