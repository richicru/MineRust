//! Partículas procedurales ligeras (Fase 6): polvo al caminar/aterrizar,
//! esquirlas al romper bloques y ascuas de antorchas/fuego. Sin texturas ni
//! assets: quads con color de vértice y alfa (1 draw call batcheado por
//! frame, tope de partículas). El coste es despreciable frente al mundo.

use macroquad::models::{Mesh, Vertex};
use macroquad::prelude::*;

use crate::blocks;
use crate::world::World;

/// Tope duro de partículas vivas (se recortan las más viejas al superarlo).
pub const MAX_PARTICLES: usize = 320;

/// Partícula billboard con física simple y decaimiento por vida.
#[derive(Clone, Copy, Debug)]
pub struct Particle {
    pub pos: Vec3,
    pub vel: Vec3,
    /// Edad y vida total en segundos.
    pub age: f32,
    pub life: f32,
    /// Semilado del quad en bloques.
    pub size: f32,
    /// Color RGBA base (el alfa se multiplica por el fade de vida).
    pub color: [f32; 4],
    /// Aceleración hacia abajo (negativa = flota, p.ej. ascuas).
    pub gravity: f32,
    /// Fricción exponencial aproximada (1/s).
    pub drag: f32,
    /// Sensibilidad al viento (0..1).
    pub wind_pull: f32,
}

/// Sistema de partículas determinista (PRNG propio; sin estado persistido).
#[derive(Clone, Debug)]
pub struct ParticleSystem {
    particles: Vec<Particle>,
    rng: u64,
    footstep_acc: f32,
    ember_timer: f32,
}

impl Default for ParticleSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl ParticleSystem {
    pub fn new() -> Self {
        Self {
            particles: Vec::new(),
            rng: 0x4D49_4E45_5255_5354,
            footstep_acc: 0.0,
            ember_timer: 0.25,
        }
    }

    pub fn len(&self) -> usize {
        self.particles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.particles.is_empty()
    }

    pub fn clear(&mut self) {
        self.particles.clear();
        self.footstep_acc = 0.0;
        self.ember_timer = 0.25;
    }

    pub fn particles(&self) -> &[Particle] {
        &self.particles
    }

    /// PRNG splitmix64 determinista en [0, 1).
    fn rand01(&mut self) -> f32 {
        self.rng = self.rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 40) as f32 / (1u32 << 24) as f32
    }

    fn rand_range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.rand01()
    }

    fn push(&mut self, p: Particle) {
        if self.particles.len() >= MAX_PARTICLES {
            let drop = self.particles.len() + 1 - MAX_PARTICLES;
            self.particles.drain(0..drop);
        }
        self.particles.push(p);
    }

    /// Avanza física y elimina las partículas muertas.
    pub fn update(&mut self, dt: f32, wind: f32) {
        let dt = dt.clamp(0.0, 0.1);
        if dt <= 0.0 {
            return;
        }
        let mut i = 0;
        while i < self.particles.len() {
            let p = &mut self.particles[i];
            p.age += dt;
            if p.age >= p.life {
                self.particles.swap_remove(i);
                continue;
            }
            let k = (1.0 - p.drag * dt).max(0.0);
            p.vel.x = p.vel.x * k + wind * p.wind_pull * dt;
            p.vel.z *= k;
            p.vel.y -= p.gravity * dt;
            p.pos += p.vel * dt;
            i += 1;
        }
    }

    /// Polvo al caminar/correr por el suelo (acumula distancia recorrida).
    pub fn footstep(
        &mut self,
        world: &World,
        feet: Vec3,
        moved: f32,
        sprint: bool,
        on_ground: bool,
        flying: bool,
    ) {
        if !on_ground || flying || moved <= 0.0 {
            return;
        }
        self.footstep_acc += moved;
        let step = if sprint { 1.15 } else { 1.9 };
        if self.footstep_acc < step {
            return;
        }
        self.footstep_acc = 0.0;
        let Some((top, block)) = surface_below(world, feet.x, feet.y, feet.z, 3) else {
            return;
        };
        if blocks::is_fluid(block) {
            return;
        }
        let col = block_color(block);
        let count = if sprint { 4 } else { 2 };
        self.spawn_dust(vec3(feet.x, top + 0.03, feet.z), col, count, sprint);
    }

    /// Nube de polvo al aterrizar tras un salto/caída.
    pub fn land_puff(&mut self, world: &World, feet: Vec3) {
        let Some((top, block)) = surface_below(world, feet.x, feet.y, feet.z, 4) else {
            return;
        };
        if blocks::is_fluid(block) {
            return;
        }
        let col = block_color(block);
        self.spawn_dust(vec3(feet.x, top + 0.03, feet.z), col, 6, true);
    }

    fn spawn_dust(&mut self, base: Vec3, col: [f32; 3], count: usize, strong: bool) {
        for _ in 0..count {
            let ang = self.rand01() * std::f32::consts::TAU;
            let sp = if strong { 1.4 } else { 0.9 };
            let v = self.rand_range(0.35, sp);
            let shade = self.rand_range(0.82, 1.08);
            let life = self.rand_range(0.32, 0.58);
            let size = self.rand_range(0.05, 0.10);
            let ox = self.rand_range(-0.18, 0.18);
            let oz = self.rand_range(-0.18, 0.18);
            let vy = self.rand_range(0.25, 0.8);
            let alpha = if strong { 0.50 } else { 0.40 };
            self.push(Particle {
                pos: base + vec3(ox, 0.02, oz),
                vel: vec3(ang.cos() * v, vy, ang.sin() * v),
                age: 0.0,
                life,
                size,
                color: [
                    (col[0] * shade).min(1.0),
                    (col[1] * shade).min(1.0),
                    (col[2] * shade).min(1.0),
                    alpha,
                ],
                gravity: 1.8,
                drag: 2.2,
                wind_pull: 0.8,
            });
        }
    }

    /// Esquirlas del color del bloque al romperlo.
    pub fn block_break_burst(&mut self, center: Vec3, block_id: u8) {
        let col = block_color(block_id);
        let count = 12usize;
        for i in 0..count {
            let ang = (i as f32 / count as f32) * std::f32::consts::TAU
                + self.rand_range(-0.35, 0.35);
            let sp = self.rand_range(1.1, 2.9);
            let shade = self.rand_range(0.78, 1.16);
            let size = self.rand_range(0.035, 0.075);
            let ox = self.rand_range(-0.28, 0.28);
            let oy = self.rand_range(-0.28, 0.28);
            let oz = self.rand_range(-0.28, 0.28);
            let vy = self.rand_range(1.2, 3.8);
            let life = self.rand_range(0.45, 0.85);
            self.push(Particle {
                pos: center + vec3(ox, oy, oz),
                vel: vec3(ang.cos() * sp, vy, ang.sin() * sp),
                age: 0.0,
                life,
                size,
                color: [
                    (col[0] * shade).min(1.0),
                    (col[1] * shade).min(1.0),
                    (col[2] * shade).min(1.0),
                    0.95,
                ],
                gravity: 14.0,
                drag: 0.25,
                wind_pull: 0.3,
            });
        }
    }

    fn spawn_ember(&mut self, base: Vec3) {
        let life = self.rand_range(0.70, 1.30);
        let size = self.rand_range(0.032, 0.062);
        let ox = self.rand_range(-0.14, 0.14);
        let oz = self.rand_range(-0.14, 0.14);
        let vx = self.rand_range(-0.22, 0.22);
        let vy = self.rand_range(0.55, 1.15);
        let vz = self.rand_range(-0.22, 0.22);
        let green = self.rand_range(0.36, 0.62);
        let blue = self.rand_range(0.05, 0.14);
        self.push(Particle {
            pos: base + vec3(ox, 0.0, oz),
            vel: vec3(vx, vy, vz),
            age: 0.0,
            life,
            size,
            color: [1.0, green, blue, 1.0],
            gravity: -0.35,
            drag: 0.65,
            wind_pull: 0.9,
        });
    }

    /// Ascuas ambientales de antorchas/fuego cercanas al foco (cámara).
    pub fn tick_ambient(&mut self, world: &World, focus: Vec3, dt: f32) {
        self.ember_timer -= dt;
        if self.ember_timer > 0.0 {
            return;
        }
        self.ember_timer = 0.14;
        let cx = focus.x.floor() as i32;
        let cy = focus.y.floor() as i32;
        let cz = focus.z.floor() as i32;
        let mut spawned = 0usize;
        'scan: for dy in -4..=4 {
            for dz in -7..=7 {
                for dx in -7..=7 {
                    let b = world.get(cx + dx, cy + dy, cz + dz);
                    let emits = b == blocks::TORCH || blocks::is_rs_torch(b) || b == blocks::FIRE;
                    if !emits {
                        continue;
                    }
                    if self.rand01() < 0.32 {
                        // Las ascuas nacen por encima de la llama (borde
                        // superior de la celda) para que se vean al subir.
                        let pos = vec3(
                            (cx + dx) as f32 + 0.5,
                            (cy + dy) as f32 + 0.72,
                            (cz + dz) as f32 + 0.5,
                        );
                        self.spawn_ember(pos);
                        spawned += 1;
                        if spawned >= 4 {
                            break 'scan;
                        }
                    }
                }
            }
        }
    }

    /// Dibuja todas las partículas como billboards cámara-derecha/arriba en
    /// un único mesh (1 draw call; el material por defecto ya mezcla alfa).
    pub fn draw(&self, cam_right: Vec3, cam_up: Vec3) {
        if self.particles.is_empty() {
            return;
        }
        let mut verts: Vec<Vertex> = Vec::with_capacity(self.particles.len() * 4);
        let mut idx: Vec<u16> = Vec::with_capacity(self.particles.len() * 6);
        for p in &self.particles {
            let t = (p.age / p.life).clamp(0.0, 1.0);
            let fade = (1.0 - t).powf(1.15);
            let alpha = p.color[3] * fade;
            if alpha <= 0.015 {
                continue;
            }
            let col = Color::new(p.color[0], p.color[1], p.color[2], alpha);
            let base = verts.len() as u16;
            let corners = [
                p.pos - cam_right * p.size - cam_up * p.size,
                p.pos + cam_right * p.size - cam_up * p.size,
                p.pos + cam_right * p.size + cam_up * p.size,
                p.pos - cam_right * p.size + cam_up * p.size,
            ];
            for c in corners {
                verts.push(Vertex::new2(c, vec2(0.0, 0.0), col));
            }
            idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        if verts.is_empty() {
            return;
        }
        let mesh = Mesh {
            vertices: verts,
            indices: idx,
            texture: None,
        };
        draw_mesh(&mesh);
    }
}

/// Color representativo (0..1) de un bloque para polvo/esquirlas. Original
/// y aproximado; suficiente para que las partículas casen con el bloque.
pub fn block_color(id: u8) -> [f32; 3] {
    if blocks::is_water(id) {
        return [0.20, 0.45, 0.80];
    }
    if blocks::is_lava(id) {
        return [0.95, 0.40, 0.08];
    }
    match id {
        blocks::AIR => [0.60, 0.64, 0.70],
        blocks::GRASS_BLOCK => [0.36, 0.62, 0.24],
        blocks::DIRT | blocks::FARMLAND_DRY | blocks::FARMLAND_WET => [0.46, 0.32, 0.21],
        blocks::STONE => [0.56, 0.56, 0.57],
        blocks::COBBLESTONE => [0.48, 0.48, 0.48],
        blocks::OAK_PLANKS | blocks::CRAFTING_TABLE => [0.60, 0.44, 0.25],
        blocks::OAK_LOG => [0.42, 0.30, 0.18],
        blocks::OAK_LEAVES => [0.25, 0.56, 0.22],
        blocks::SAND => [0.82, 0.75, 0.52],
        blocks::GRAVEL => [0.55, 0.53, 0.51],
        blocks::GLASS => [0.82, 0.92, 0.95],
        blocks::BEDROCK => [0.20, 0.20, 0.22],
        blocks::COAL_ORE => [0.30, 0.30, 0.32],
        blocks::IRON_ORE => [0.62, 0.54, 0.46],
        blocks::DIAMOND_ORE => [0.36, 0.72, 0.74],
        blocks::TORCH | blocks::CHEST | blocks::FURNACE => [0.52, 0.38, 0.22],
        blocks::BED => [0.72, 0.25, 0.25],
        blocks::WOOL => [0.90, 0.90, 0.88],
        blocks::OBSIDIAN => [0.12, 0.08, 0.18],
        blocks::NETHERRACK => [0.45, 0.18, 0.16],
        blocks::SOUL_SAND => [0.34, 0.27, 0.20],
        blocks::GLOWSTONE => [0.95, 0.78, 0.36],
        blocks::NETHER_BRICK => [0.24, 0.12, 0.14],
        blocks::END_STONE => [0.82, 0.82, 0.58],
        blocks::STONE_BRICK => [0.60, 0.60, 0.60],
        blocks::DRAGON_EGG => [0.10, 0.04, 0.14],
        blocks::MELON => [0.36, 0.58, 0.20],
        blocks::SNOW_LAYER | blocks::SNOW_BLOCK => [0.92, 0.95, 0.98],
        blocks::CLAY => [0.62, 0.64, 0.67],
        blocks::BRICKS => [0.62, 0.32, 0.25],
        blocks::ICE => [0.72, 0.86, 0.96],
        blocks::TNT => [0.78, 0.22, 0.16],
        blocks::TALL_GRASS => [0.36, 0.66, 0.24],
        blocks::ROSE => [0.82, 0.20, 0.24],
        blocks::DANDELION => [0.95, 0.82, 0.22],
        blocks::FIRE => [1.0, 0.48, 0.10],
        _ => {
            if blocks::is_flower(id) {
                [0.82, 0.40, 0.46]
            } else {
                [0.55, 0.55, 0.55]
            }
        }
    }
}

/// Busca hacia abajo la primera superficie sólida bajo `(x, y, z)`
/// (hasta `max_down` bloques). Devuelve `(altura_de_la_superficie, bloque)`.
/// Los fluidos y plantas no sólidos se atraviesan. `None` si no hay suelo.
pub fn surface_below(world: &World, x: f32, y: f32, z: f32, max_down: i32) -> Option<(f32, u8)> {
    let bx = x.floor() as i32;
    let bz = z.floor() as i32;
    let start = (y - 0.02).floor() as i32;
    for i in 0..=max_down.max(0) {
        let by = start - i;
        let b = world.get(bx, by, bz);
        if blocks::is_solid(b) {
            let top = if blocks::is_slab_single(b) {
                by as f32 + 0.5
            } else {
                by as f32 + 1.0
            };
            return Some((top, b));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particles_spawn_update_and_expire() {
        let mut sys = ParticleSystem::new();
        assert!(sys.is_empty());
        sys.block_break_burst(vec3(10.0, 20.0, 30.0), blocks::STONE);
        assert_eq!(sys.len(), 12);
        let first = sys.particles()[0];
        assert!(first.life > 0.0 && first.size > 0.0);
        assert!(first.pos.x > 9.0 && first.pos.x < 11.0);
        // Tras 0.2 s se han movido y siguen vivos.
        sys.update(0.2, 0.4);
        assert!(sys.len() > 0);
        // Tras 2 s simulados (pasos de 0.1 s) todas han expirado.
        for _ in 0..20 {
            sys.update(0.1, 0.4);
        }
        assert!(sys.is_empty(), "las partículas deben expirar");
    }

    #[test]
    fn particle_cap_and_determinism() {
        let mut a = ParticleSystem::new();
        let mut b = ParticleSystem::new();
        for _ in 0..60 {
            a.block_break_burst(vec3(1.0, 2.0, 3.0), blocks::DIRT);
            b.block_break_burst(vec3(1.0, 2.0, 3.0), blocks::DIRT);
        }
        assert_eq!(a.len(), MAX_PARTICLES, "tope de partículas");
        assert_eq!(b.len(), MAX_PARTICLES);
        assert_eq!(a.particles()[0].pos, b.particles()[0].pos, "determinista");
        assert_eq!(a.particles()[0].vel, b.particles()[0].vel);
    }

    #[test]
    fn block_colors_are_valid() {
        for id in [
            blocks::AIR,
            blocks::STONE,
            blocks::GRASS_BLOCK,
            blocks::DIRT,
            blocks::OAK_LEAVES,
            blocks::SAND,
            blocks::GLASS,
            blocks::OBSIDIAN,
            blocks::GLOWSTONE,
            blocks::TNT,
            blocks::FIRE,
            blocks::TALL_GRASS,
        ] {
            let c = block_color(id);
            assert!(c.iter().all(|&v| (0.0..=1.0).contains(&v)), "color {:?}", c);
        }
        assert!(block_color(blocks::GRASS_BLOCK)[1] > block_color(blocks::GRASS_BLOCK)[0]);
        assert!(block_color(blocks::FIRE)[0] > block_color(blocks::FIRE)[2]);
    }

    #[test]
    fn footstep_spawns_dust_and_surface_below_finds_ground() {
        let w = World::new(crate::world::WORLD_SEED);
        let (top, _) = surface_below(&w, 96.5, 60.0, 96.5, 40)
            .expect("hay suelo bajo el spawn");
        assert!(top < 60.0);
        let feet = vec3(96.5, top, 96.5);
        let mut sys = ParticleSystem::new();
        sys.footstep(&w, feet, 0.1, false, true, false);
        assert!(sys.is_empty(), "aún no toca el paso");
        // Avanza hasta superar el umbral de paso (1.9 bloques caminando).
        for _ in 0..25 {
            sys.footstep(&w, feet, 0.1, false, true, false);
        }
        assert!(!sys.is_empty(), "al recorrer distancia sale polvo");
        let n = sys.len();
        sys.footstep(&w, feet, 5.0, true, true, true);
        assert_eq!(sys.len(), n, "volando no sale polvo");
        // El polvo no debe aparecer si no está en el suelo.
        let mut sys2 = ParticleSystem::new();
        sys2.footstep(&w, feet, 5.0, true, false, false);
        assert!(sys2.is_empty());
    }

    #[test]
    fn ambient_embers_spawn_near_torch() {
        let mut w = World::new(crate::world::WORLD_SEED);
        // Antorcha en una celda de aire cerca del foco.
        w.set_raw(96, 60, 96, blocks::TORCH);
        let mut sys = ParticleSystem::new();
        // El temporizador arranca en 0.25 s; forzamos varios intentos.
        for _ in 0..20 {
            sys.tick_ambient(&w, vec3(96.5, 60.0, 96.5), 0.25);
        }
        assert!(sys.len() > 0, "las antorchas emiten ascuas");
        assert!(sys
            .particles()
            .iter()
            .all(|p| p.pos.distance(vec3(96.5, 60.0, 96.5)) < 12.0));
    }
}
