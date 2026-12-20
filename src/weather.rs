//! Fase 16F — Clima: lluvia, nieve, tormentas eléctricas y rayos.
//!
//! Wikis congeladas en `.wiki_research/` (revisiones anteriores a
//! 2011-11-20): **Rain_2011** (rev 205070), **Weather_2011** (rev
//! 194893), **Thunderstorm_2011** (rev 205457; Lightning_2011 es
//! redirect a ella), **Snow_2011** (capas, rev 202175),
//! **Snow_Block_2011** (rev 188777), **Snowball_2011** (rev 207838)
//! e **Ice_2011** (rev 206365, referencia — el hielo está fuera de
//! alcance). Diseño congelado en ROADMAP.md §16F.
//!
//! Mecánica (citas de la wiki 2011):
//! - "Instances of weather typically occur every 7 minecraft days
//!   (might differ in some worlds), and last for 15 minutes"
//!   (Weather) → intervalo 168000 ticks con jitter [126000, 210000]
//!   y duración 18000 ticks.
//! - "Rain and snowfalls decrease the light level by 3, to light
//!   level 12 in full daylight. Thunderstorms decrease light level
//!   to 7 in full daylight" (Rain) → [`Fx::sky_penalty`] 0/3/8.
//! - "snow falls on arctic biomes, while others get rain" (Weather):
//!   el clon no tiene biomas → sustituto documentado: franja fría
//!   z < [`COLD_BAND_Z`].
//! - "It does not solidify lava or put out torches, but it does put
//!   out fires" + "Rain prevents monsters from burning" (Rain) → el
//!   apagado de fuegos/mobs lo hacen fire.rs y mobs.rs con [`Fx`].
//! - Rayos (Thunderstorm): fuego donde cae, 2.5 corazones (5 HP) a
//!   quemados/cercanos, inmunes Zombie Pigmen y Ghasts, el cerdo se
//!   convierte en zombie pigman, el creeper se "supercharged" (y un
//!   segundo rayo lo mata), el marco del portal se activa (y el
//!   portal activo se desactiva).
//! - Nieve (Weather/Snow): "covering the top surface of all blocks
//!   exposed to the sky ... with the exception of transparent
//!   blocks"; "Snow will not form on top of glass or ice"; "Placing
//!   a light source will cause snow around it to melt" (Trivia:
//!   radio 3 desde lava/glowstone, 2 desde antorchas).
//!
//! El clima sólo existe en el Overworld (el Nether no tiene cielo y
//! el End usa [`crate::END_AMBIENT_SKY`] — documentado). El estado
//! del RNG NO se persiste (los temporizadores sí, save v19).

use macroquad::prelude::vec3;

use crate::blocks;
use crate::mobs::{mob_stats, MobKind, MobManager};
use crate::player::Player;
use crate::world::{Dim, World, WORLD_HEIGHT, WORLD_SIZE_X, WORLD_SIZE_Z};

/// Estado del evento de clima (wiki Weather: "temporary but global
/// occurrences").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Despejado.
    Clear,
    /// Precipitación (lluvia o nieve según la columna — ROADMAP
    /// 16F §3.2).
    Precip,
    /// Precipitación + tormentas eléctricas (Thunderstorm).
    Storm,
}

impl Kind {
    /// Nombre para el volcado STATE de la IA.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Clear => "clear",
            Kind::Precip => "precip",
            Kind::Storm => "storm",
        }
    }
    /// Etiqueta numérica para el guardado (save v19): 0=clear,
    /// 1=precip, 2=storm.
    pub fn as_u8(self) -> u8 {
        match self {
            Kind::Clear => 0,
            Kind::Precip => 1,
            Kind::Storm => 2,
        }
    }
    /// Inverso de [`Kind::as_u8`] (cualquier valor desconocido →
    /// despejado, tolerante con corrupción leve).
    pub fn from_u8(v: u8) -> Kind {
        match v {
            1 => Kind::Precip,
            2 => Kind::Storm,
            _ => Kind::Clear,
        }
    }
}

/// Snapshot de efectos para los ticks de mobs/fuego: lo produce
/// [`WeatherState::fx`] ya filtrado por dimensión, para no propagar
/// `Dim` por las firmas de mobs.rs/fire.rs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fx {
    /// Llueve o nieva (Overworld con evento activo).
    pub precip: bool,
    /// Tormenta eléctrica (rayos posibles).
    pub storm: bool,
    /// Penalización de luz de cielo: 0 / 3 / 8 (wiki Rain).
    pub sky_penalty: u8,
}

/// Duración de un evento: 15 minutos = 900 s × 20 ticks (wiki
/// Weather: "last for 15 minutes").
pub const EVENT_DURATION: u32 = 18000;
/// Intervalo típico entre eventos: 7 días minecraft = 7×24000 ticks
/// (wiki: "typically occur every 7 minecraft days").
pub const EVENT_INTERVAL: u32 = 168000;
/// Jitter del intervalo: "might differ in some worlds" → ±25%.
pub const EVENT_JITTER_LO: u32 = EVENT_INTERVAL * 3 / 4;
pub const EVENT_JITTER_HI: u32 = EVENT_INTERVAL * 5 / 4;
/// Probabilidad de que un evento sea TORMENTA (30% — valor de
/// relleno documentado: la wiki sólo dice que las tormentas
/// "might occur" durante la precipitación; ROADMAP 16F §3.1).
pub const STORM_PERCENT: u32 = 30;
/// Probabilidad de rayo por tick de tormenta: 1/150 (valor de
/// relleno documentado ≈ 1 cada 7,5 s; ROADMAP 16F §3.1).
pub const STRIKE_DEN: u32 = 150;
/// Distancia mínima/máxima del rayo al jugador (relleno documentado;
/// la wiki: "strikes randomly across the map" acotado a cerca del
/// jugador para que sea visible).
pub const STRIKE_R_MIN: f32 = 4.0;
pub const STRIKE_R_MAX: f32 = 40.0;
/// Daño del rayo: "two and a half hearts" = 5 HP (wiki
/// Thunderstorm/Rain).
pub const LIGHTNING_DAMAGE: i32 = 5;
/// Radio de daño del rayo (relleno documentado: "standing near a
/// lightning strike").
pub const LIGHTNING_RADIUS: f32 = 3.0;
/// Radio de conversión cerdo→zombie pigman y carga del creeper
/// (relleno documentado: "strikes a pig/creeper").
pub const CONVERSION_RADIUS: f32 = 2.0;
/// Frames (ticks) de destello visual por rayo (simplificación — el
/// clon no tiene audio ni渲染 de rayo 3D completo).
pub const FLASH_TICKS: u32 = 4;
/// Franja fría del mundo: z < 32 nieva, z ≥ 32 llueve (sustituto
/// documentado de tundra/taiga — el clon no tiene biomas; ROADMAP
/// 16F §3.2).
pub const COLD_BAND_Z: i32 = 32;
/// Cada cuántos ticks de precipitación corre el pass de nieve
/// (acumulación + derretimiento; 40 = 2 s — relleno documentado;
/// ROADMAP 16F §3.7/§3.8).
pub const SNOW_PASS_TICKS: u32 = 40;
/// Radio de derretimiento desde emisores de luz ≥ 15 (lava,
/// glowstone, fuego — wiki Snow Trivia: "up to 3 blocks from lava
/// and glowstone").
pub const MELT_RADIUS_BRIGHT: i32 = 3;
/// Radio de derretimiento desde emisores menores (antorchas etc. —
/// wiki Snow Trivia: "2 blocks from torches").
pub const MELT_RADIUS_DIM: i32 = 2;
/// Periodo del tick de clima: 50 ms (20 Hz — mismo ritmo que el
/// resto de sistemas del mundo).
pub const TICK_MS: u32 = 50;

/// PRNG determinista (splitmix64 — mismo esquema que textures.rs).
#[derive(Clone, Debug)]
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.wrapping_add(0x9e37_79b9_7f4a_7c15))
    }
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// Entero en [0, n).
    fn below(&mut self, n: u32) -> u32 {
        (self.next_u64() % n as u64) as u32
    }
    /// Float en [0, 1).
    fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / ((1u64 << 24) - 1) as f32
    }
}

/// Estado del clima (persiste en save v19: kind + remain + next).
#[derive(Clone, Debug)]
pub struct WeatherState {
    pub kind: Kind,
    /// Ticks restantes del evento activo (0 si Clear).
    pub remain: u32,
    /// Ticks hasta el próximo evento (si Clear).
    pub next: u32,
    /// Ticks de destello visual restantes (rayo).
    pub flash: u32,
    /// Acumulador del pass de nieve (se reinicia al empezar evento).
    pub pass: u32,
    /// Último rayo (celda del impacto) para el haz visual.
    pub last_strike: Option<(i32, i32, i32)>,
    rng: Rng,
}

impl WeatherState {
    /// Estado inicial: despejado, con el primer evento a un intervalo
    /// aleatorio determinista de la semilla.
    pub fn new(seed: u32) -> Self {
        let mut rng = Rng::new(seed as u64);
        let next = EVENT_JITTER_LO + rng.below(EVENT_JITTER_HI - EVENT_JITTER_LO + 1);
        WeatherState {
            kind: Kind::Clear,
            remain: 0,
            next,
            flash: 0,
            pass: 0,
            last_strike: None,
            rng,
        }
    }

    /// Snapshot de efectos para una dimensión (Overworld only — el
    /// Nether no tiene cielo climático y el End usa su luz tenue
    /// constante; documentado ROADMAP 16F §3.3).
    pub fn fx(&self, dim: Dim) -> Fx {
        if dim != Dim::Overworld {
            return Fx::default();
        }
        Fx {
            precip: self.kind != Kind::Clear,
            storm: self.kind == Kind::Storm,
            sky_penalty: match self.kind {
                Kind::Clear => 0,
                Kind::Precip => 3,
                Kind::Storm => 8,
            },
        }
    }

    /// Luz de cielo EFECTIVA (wiki Rain: −3 precip / −8 tormenta;
    /// "thunderstorms won't reduce the light levels to 0 during
    /// night" → clamp ≥ 0: la noche interna ya es 0 y se queda 0 —
    /// interpretación documentada ROADMAP 16F §3.3).
    pub fn effective_sky(internal: u8, penalty: u8) -> u8 {
        internal.saturating_sub(penalty)
    }

    /// Fuerza un estado (comando IA `weather`): determinista para
    /// tests/sonda. Clear no toca `next` (el temporizador sigue su
    /// curso); los eventos fijan `remain` completo.
    pub fn force(&mut self, kind: Kind) {
        self.kind = kind;
        self.pass = 0;
        self.remain = if kind == Kind::Clear {
            0
        } else {
            EVENT_DURATION
        };
    }

    /// Tick de clima a 20 Hz (solo Overworld para los efectos).
    pub fn tick(&mut self, world: &mut World, mobs: &mut MobManager, player: &mut Player, dim: Dim) {
        if self.flash > 0 {
            self.flash -= 1;
        }
        if dim != Dim::Overworld {
            return;
        }
        match self.kind {
            Kind::Clear => {
                if self.next > 0 {
                    self.next -= 1;
                }
                if self.next == 0 {
                    // Arranca el evento: 30% tormenta (relleno
                    // documentado).
                    self.remain = EVENT_DURATION;
                    self.kind = if self.rng.below(100) < STORM_PERCENT {
                        Kind::Storm
                    } else {
                        Kind::Precip
                    };
                    self.pass = 0;
                }
            }
            Kind::Precip | Kind::Storm => {
                if self.remain > 0 {
                    self.remain -= 1;
                }
                if self.remain == 0 {
                    self.kind = Kind::Clear;
                    self.next =
                        EVENT_JITTER_LO + self.rng.below(EVENT_JITTER_HI - EVENT_JITTER_LO + 1);
                }
                // Rayo aleatorio durante la tormenta.
                if self.kind == Kind::Storm && self.rng.below(STRIKE_DEN) == 0 {
                    let ang = self.rng.unit() * std::f32::consts::TAU;
                    let dist = STRIKE_R_MIN
                        + self.rng.unit() * (STRIKE_R_MAX - STRIKE_R_MIN);
                    let sx = (player.pos.x + ang.cos() * dist).floor() as i32;
                    let sz = (player.pos.z + ang.sin() * dist).floor() as i32;
                    if sx >= 0 && sz >= 0 && (sx as usize) < WORLD_SIZE_X && (sz as usize) < WORLD_SIZE_Z
                    {
                        self.do_strike(world, mobs, player, sx, sz);
                    }
                }
                // Pass de nieve cada SNOW_PASS_TICKS (la franja fría
                // filtra el tipo de precipitación por columna).
                self.pass += 1;
                if self.pass % SNOW_PASS_TICKS == 0 {
                    self.snow_pass(world);
                }
            }
        }
    }

    /// Rayo FORZADO en la columna (x, z) — comando IA `lightning`
    /// (tests deterministas de efectos sin esperar al azar).
    pub fn strike(&mut self, world: &mut World, mobs: &mut MobManager, player: &mut Player, x: i32, z: i32) {
        if x < 0 || z < 0 || (x as usize) >= WORLD_SIZE_X || (z as usize) >= WORLD_SIZE_Z {
            return;
        }
        self.do_strike(world, mobs, player, x, z);
    }

    /// El rayo de verdad: fuego + daño + conversiones + portal.
    fn do_strike(&mut self, world: &mut World, mobs: &mut MobManager, player: &mut Player, x: i32, z: i32) {
        let y_top = column_top(world, x, z);
        if y_top < 0 {
            return; // vacío: nada que golpear (wiki Bug: "strikes the
                      // void ... crash" — no se reproduce).
        }
        self.flash = FLASH_TICKS;
        self.last_strike = Some((x, y_top + 1, z));
        // (1) "Lightning creates fire where it strikes": fuego en la
        // celda de aire sobre el tope de la columna. World::set
        // registra la vida en `world.fires` automáticamente.
        if world.get(x, y_top + 1, z) == blocks::AIR {
            world.set(x, y_top + 1, z, blocks::FIRE);
        }
        // "it is possible for it to ignite wood and other flammable
        // blocks": 50% por vecino inflamable (relleno documentado).
        for &(dx, dy, dz) in &[
            (1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1),
        ] {
            let (nx, ny, nz) = (x + dx, y_top + dy, z + dz);
            let id = world.get(nx, ny, nz);
            if id != blocks::AIR && id != blocks::FIRE && blocks::flammable(id) && self.rng.below(2) == 0 {
                world.set(nx, ny, nz, blocks::FIRE);
            }
        }
        // (2) Mobs: conversión (radio 2) + daño (radio 3, inmunes
        // Zombie Pigmen y Ghasts — trivia Thunderstorm).
        let center = vec3(x as f32 + 0.5, (y_top + 1) as f32, z as f32 + 0.5);
        for i in 0..mobs.mobs.len() {
            if mobs.mobs[i].health <= 0 {
                continue;
            }
            let kind = mobs.mobs[i].kind;
            let d = (mobs.mobs[i].pos - center).length();
            if d <= CONVERSION_RADIUS {
                match kind {
                    // "If lightning strikes a pig, it morphs into
                    // a zombie pigman".
                    MobKind::Pig => {
                        let st = mob_stats(MobKind::ZombiePigman, 0);
                        mobs.mobs[i].kind = MobKind::ZombiePigman;
                        mobs.mobs[i].health = mobs.mobs[i].health.min(st.health);
                        mobs.mobs[i].provoked = false;
                        mobs.mobs[i].forgive_timer = 0;
                    }
                    // "If lightning strikes a creeper, it becomes
                    // supercharged" + trivia: "the next lightning
                    // hit will cause the Charged Creeper to die".
                    MobKind::Creeper => {
                        if mobs.mobs[i].charged {
                            mobs.mobs[i].health = 0;
                        } else {
                            mobs.mobs[i].charged = true;
                        }
                    }
                    _ => {}
                }
            }
            // Daño: 5 HP (2.5 corazones) a ≤ 3.0, inmunes los dos
            // kinds de la trivia; el creeper ya muerto por el
            // segundo rayo NO acumula daño (queda en 0 exacto). El
            // kind se RELEE tras la conversión: un pig recién
            // convertido es ZombiePigman → INMUNE (trivia).
            let kind_now = mobs.mobs[i].kind;
            if d <= LIGHTNING_RADIUS
                && kind_now != MobKind::ZombiePigman
                && kind_now != MobKind::Ghast
                && mobs.mobs[i].health > 0
            {
                mobs.mobs[i].health -= LIGHTNING_DAMAGE;
            }
        }
        // (3) Jugador: "Being struck by lightning or standing near a
        // lightning strike deals two and a half hearts" (creativo ya
        // es invulnerable en Player::damage).
        if (player.pos - center).length() <= LIGHTNING_RADIUS {
            player.damage(LIGHTNING_DAMAGE);
        }
        // (4) Portal: "If lightning manages to strike a portal frame,
        // it will activate the portal. Conversely, if it strikes an
        // active portal, the portal will be deactivated". En el clon
        // el marco es OBSIDIANA (portal::frame_ring_complete).
        let top_id = world.get(x, y_top, z);
        if top_id == blocks::OBSIDIAN {
            crate::portal::try_ignite(world, x, y_top, z);
        } else if top_id == blocks::NETHER_PORTAL {
            crate::portal::deactivate_at(world, x, y_top, z);
        }
    }

    /// Pass de nieve (acumulación + derretimiento) en la franja fría
    /// — cada [`SNOW_PASS_TICKS`] ticks de precipitación (wiki
    /// Weather: "covering the top surface of all blocks exposed to
    //  the sky ... with the exception of transparent blocks").
    pub fn snow_pass(&mut self, world: &mut World) {
        // Los cambios se aplican en lote al final: la capa de nieve es
        // transparente y el clima es local en multijugador, así que no
        // necesita el relight/rezo de World::set ni enviarse por red.
        let mut edits: Vec<(i32, i32, i32, u8)> = Vec::new();
        for z in 0..COLD_BAND_Z {
            for x in 0..WORLD_SIZE_X {
                let (x, z) = (x as i32, z as i32);
                let top = column_top(world, x, z);
                if top < 0 {
                    continue;
                }
                let id = world.get(x, top, z);
                if id == blocks::SNOW_LAYER {
                    // Derretimiento cerca de fuentes de luz (Trivia
                    // Snow: radio 3 lava/glowstone, 2 antorchas).
                    if near_light(world, x, top, z) {
                        edits.push((x, top, z, blocks::AIR));
                    }
                    continue;
                }
                // Acumulación: el tope debe ser sólido Y opaco
                // (excluye vidrio/agua/lava/fuego/antorchas/parciales
                // — "will not form on top of glass or ice"), la celda
                // de arriba AIR y no apilar (SNOW_LAYER no es solid →
                // ya excluido).
                if world.get(x, top + 1, z) == blocks::AIR
                    && blocks::def(id).solid
                    && blocks::def(id).opaque
                {
                    edits.push((x, top + 1, z, blocks::SNOW_LAYER));
                }
            }
        }
        if !edits.is_empty() {
            world.apply_snow_layer_edits(&edits);
        }
    }
}

/// Tope de la columna (primer voxel no-AIR desde el techo; −1 si la
/// columna está vacía).
fn column_top(world: &World, x: i32, z: i32) -> i32 {
    for y in (0..WORLD_HEIGHT as i32).rev() {
        if world.get(x, y, z) != blocks::AIR {
            return y;
        }
    }
    -1
}

/// ¿Hay una fuente de luz de bloque lo bastante cerca de la celda de
/// nieve? (wiki Snow Trivia: "up to 3 blocks from lava and
/// glowstone, 2 blocks from torches"; "except sunlight" — sólo
/// emisores de BLOQUE, y el cielo no es emisor de bloque ✓).
fn near_light(world: &World, x: i32, y: i32, z: i32) -> bool {
    for dz in -MELT_RADIUS_BRIGHT..=MELT_RADIUS_BRIGHT {
        for dy in -MELT_RADIUS_BRIGHT..=MELT_RADIUS_BRIGHT {
            for dx in -MELT_RADIUS_BRIGHT..=MELT_RADIUS_BRIGHT {
                let id = world.get(x + dx, y + dy, z + dz);
                let e = blocks::light_emission(id);
                if e == 0 {
                    continue;
                }
                let r = if e >= 15 {
                    MELT_RADIUS_BRIGHT
                } else {
                    MELT_RADIUS_DIM
                };
                if dx.abs().max(dy.abs()).max(dz.abs()) <= r {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobs::MobManager;
    use crate::player::{GameMode, Player};

    fn world_with(seed: u32) -> World {
        World::new(seed)
    }

    fn player_at(x: f32, y: f32, z: f32) -> Player {
        let mut p = Player::new(vec3(x, y, z));
        p.set_mode(GameMode::Survival);
        p
    }

    fn spawn(mobs: &mut MobManager, kind: MobKind, x: f32, y: f32, z: f32) -> usize {
        let id = mobs.spawn_at(kind, vec3(x, y, z));
        mobs.mobs.iter().position(|m| m.id == id).unwrap()
    }

    #[test]
    fn fase16f_estado_inicial_y_eventos() {
        let w = WeatherState::new(1337);
        assert_eq!(w.kind, Kind::Clear);
        assert!(
            (EVENT_JITTER_LO..=EVENT_JITTER_HI).contains(&w.next),
            "next={} fuera del jitter",
            w.next
        );
        // Forzar un evento: duración completa 15 min.
        let mut w = WeatherState::new(1337);
        w.force(Kind::Precip);
        assert_eq!(w.remain, EVENT_DURATION);
        assert_eq!(w.kind.name(), "precip");
        // Cuenta atrás: al agotarse vuelve a Clear con next en rango
        // (se acorta el remain para no simular 18000 ticks).
        w.remain = 2;
        let mut world = world_with(1);
        let mut mobs = MobManager::new(1);
        let mut player = player_at(96.0, 40.0, 96.0);
        w.tick(&mut world, &mut mobs, &mut player, Dim::Overworld);
        assert_eq!(w.remain, 1);
        w.tick(&mut world, &mut mobs, &mut player, Dim::Overworld);
        assert_eq!(w.kind, Kind::Clear);
        assert!((EVENT_JITTER_LO..=EVENT_JITTER_HI).contains(&w.next));
    }

    #[test]
    fn fase16f_penalizacion_luz_wiki() {
        // wiki Rain: precip −3 (12 a pleno día), tormenta −8 (7);
        // "won't reduce the light levels to 0 during night".
        let ow = Dim::Overworld;
        let mut w = WeatherState::new(7);
        assert_eq!(w.fx(ow).sky_penalty, 0);
        w.force(Kind::Precip);
        let fx = w.fx(ow);
        assert!(fx.precip && !fx.storm);
        assert_eq!(fx.sky_penalty, 3);
        w.force(Kind::Storm);
        let fx = w.fx(ow);
        assert!(fx.precip && fx.storm);
        assert_eq!(fx.sky_penalty, 8);
        assert_eq!(WeatherState::effective_sky(15, 3), 12);
        assert_eq!(WeatherState::effective_sky(15, 8), 7);
        assert_eq!(WeatherState::effective_sky(0, 8), 0, "noche → 0");
        assert_eq!(WeatherState::effective_sky(2, 3), 0, "clamp ≥ 0");
        // Otras dimensiones: sin clima.
        for d in [Dim::Nether, Dim::End] {
            let fx = w.fx(d);
            assert!(!fx.precip && !fx.storm && fx.sky_penalty == 0);
        }
    }

    #[test]
    fn fase16f_snow_pass_es_local_y_no_encola_red() {
        // La nieve del clima es local (no debe inundar net_outbox con miles
        // de ediciones ni relight por celda). Columna preparada en la franja
        // fría: Stone expuesta con AIR encima.
        let mut world = World::new(1);
        let (x, z) = (60, 20);
        let top = column_top(&world, x, z);
        assert!(top >= 0);
        world.set(x, top, z, blocks::STONE);
        world.set(x, top + 1, z, blocks::AIR);
        world.net_client_mode = true;
        world.net_outbox.clear();
        let mut w = WeatherState::new(1);
        w.snow_pass(&mut world);
        assert_eq!(
            world.get(x, top + 1, z),
            blocks::SNOW_LAYER,
            "la capa de nieve se acumula en la columna preparada"
        );
        assert!(
            world.net_outbox.is_empty(),
            "snow_pass no debe encolar ediciones de red"
        );
        w.snow_pass(&mut world);
        assert!(world.net_outbox.is_empty(), "el 2º pass tampoco encola");
    }

    #[test]
    fn fase16f_nieve_se_acumula_en_topes_expuestos() {
        // wiki Weather: "covering the top surface of all blocks
        // exposed to the sky ... with the exception of transparent
        // blocks"; Snow: "will not form on top of glass".
        let mut w = WeatherState::new(5);
        let mut world = world_with(5);
        // Franja fría (z=10): piedra expuesta → nieve encima.
        world.set(20, 40, 10, blocks::STONE);
        // Vidrio (transparente) → NO nieve.
        world.set(22, 40, 10, blocks::GLASS);
        // Fuera de la franja fría (z=40) → NO nieve.
        world.set(20, 40, 40, blocks::STONE);
        w.snow_pass(&mut world);
        assert_eq!(world.get(20, 41, 10), blocks::SNOW_LAYER, "piedra expuesta → capa");
        assert_eq!(world.get(22, 41, 10), blocks::AIR, "vidrio → sin nieve");
        assert_eq!(world.get(20, 41, 40), blocks::AIR, "z≥32 → sin nieve");
        // Sin apilado: un segundo pass NO pone otra capa.
        w.snow_pass(&mut world);
        assert_eq!(world.get(20, 41, 10), blocks::SNOW_LAYER);
        assert_eq!(world.get(20, 42, 10), blocks::AIR);
        // Sobre SNOW_BLOCK (sólido opaco) SÍ se acumula.
        world.set(24, 40, 10, blocks::SNOW_BLOCK);
        w.snow_pass(&mut world);
        assert_eq!(world.get(24, 41, 10), blocks::SNOW_LAYER);
    }

    #[test]
    fn fase16f_nieve_derrite_cerca_de_luz() {
        // wiki Snow Trivia: "up to 3 blocks from lava and glowstone,
        // 2 blocks from torches". Cada sub-caso queda suficientemente
        // lejos de los emisores de los casos anteriores (los boxes de
        // radio 3 se solaparían si no).
        let mut w = WeatherState::new(6);
        let mut world = world_with(6);
        // (A) Antorcha (emisión 14 < 15) radio 2: a distancia 2
        // DERRITE.
        world.set(30, 40, 10, blocks::STONE);
        world.set(30, 41, 10, blocks::SNOW_LAYER);
        world.set(32, 41, 10, blocks::TORCH); // dx=2 → r=2 → derrite
        w.snow_pass(&mut world);
        assert_eq!(world.get(30, 41, 10), blocks::AIR, "antorcha a 2 derrite");
        // (B) Antorcha a distancia 3 → VIVE (lejos del torch A).
        world.set(36, 40, 10, blocks::STONE);
        world.set(36, 41, 10, blocks::SNOW_LAYER);
        world.set(39, 41, 10, blocks::TORCH); // dx=3 > r=2 → vive
        w.snow_pass(&mut world);
        assert_eq!(world.get(36, 41, 10), blocks::SNOW_LAYER, "antorcha a 3 no derrite");
        // (C) Glowstone (emisión 15 ≥ 15) radio 3: a distancia 3
        // DERRITE.
        world.set(41, 40, 14, blocks::STONE);
        world.set(41, 41, 14, blocks::SNOW_LAYER);
        world.set(44, 41, 14, blocks::GLOWSTONE); // dx=3 → r=3 → derrite
        w.snow_pass(&mut world);
        assert_eq!(world.get(41, 41, 14), blocks::AIR, "glowstone a 3 derrite");
        // (D) Sin fuentes de luz → la nieve sobrevive.
        world.set(50, 40, 20, blocks::STONE);
        world.set(50, 41, 20, blocks::SNOW_LAYER);
        w.snow_pass(&mut world);
        assert_eq!(world.get(50, 41, 20), blocks::SNOW_LAYER);
    }

    #[test]
    fn fase16f_rayo_cerdo_a_zombie_pigman() {
        // wiki Thunderstorm: "If lightning strikes a pig, it morphs
        // into a zombie pigman".
        let mut w = WeatherState::new(11);
        let mut world = world_with(11);
        let mut mobs = MobManager::new(99);
        let mut player = player_at(200.0, 60.0, 200.0); // lejos del rayo
        world.set(50, 40, 10, blocks::STONE);
        let pig = spawn(&mut mobs, MobKind::Pig, 50.5, 41.0, 10.5);
        w.strike(&mut world, &mut mobs, &mut player, 50, 10);
        assert_eq!(mobs.mobs[pig].kind, MobKind::ZombiePigman);
        // El pig convertido es ZombiePigman → INMUNE al rayo
        // (trivia): conserva sus 10 HP (no recibe los 5 de daño).
        assert_eq!(mobs.mobs[pig].health, 10, "convertido → inmune");
        assert!(mobs.mobs[pig].health <= mob_stats(MobKind::ZombiePigman, 0).health);
        assert_eq!(player.health, 20, "jugador lejos → sin daño");
    }

    #[test]
    fn fase16f_rayo_creeper_cargado_y_segundo_rayo() {
        // wiki Thunderstorm: "supercharged ... much more powerful
        // explosion" + trivia: "the next lightning hit will cause
        // the Charged Creeper to die".
        let mut w = WeatherState::new(12);
        let mut world = world_with(12);
        let mut mobs = MobManager::new(99);
        let mut player = player_at(200.0, 60.0, 200.0);
        world.set(50, 40, 12, blocks::STONE);
        let cr = spawn(&mut mobs, MobKind::Creeper, 50.5, 41.0, 12.5);
        let cr_id = mobs.mobs[cr].id;
        w.strike(&mut world, &mut mobs, &mut player, 50, 12);
        assert!(mobs.mobs[cr].charged, "primer rayo → charged");
        let hp1 = mobs.mobs[cr].health;
        assert!(hp1 < 20, "el rayo también daña (5 HP)");
        w.strike(&mut world, &mut mobs, &mut player, 50, 12);
        assert_eq!(mobs.mobs[cr].health, 0, "segundo rayo → muere");
        // Fase 16F: el creeper muerto por el SEGUNDO rayo (health=0
        // puesto directamente por `do_strike`, SIN pasar por los
        // registros de veneno/fuego/caída) se RETIRA de la lista en el
        // siguiente tick de mobs (retiro general de health<=0). Sin el
        // fix quedaría con vida<=0 indefinitely y `mob effects <id>`
        // no daría ERR "no existe" (fallaba la sonda §35).
        let mut t = crate::time::TimeState::new();
        t.set_tick(6000);
        let mut drops = crate::drops::DropManager::new();
        mobs.tick(
            &mut world,
            &mut player,
            &t,
            &mut drops,
            &crate::weather::Fx::default(),
        );
        assert!(
            mobs.mobs.iter().all(|m| m.id != cr_id),
            "el creeper muerto por el 2º rayo se RETIRA tras el tick"
        );
    }

    #[test]
    fn fase16f_rayo_dano_radio_e_inmunes() {
        // wiki: "two and a half hearts of damage" (5 HP) a ≤ 3;
        // trivia: "Lightning does not cause damage to Zombie Pigmen
        // or Ghasts".
        let mut w = WeatherState::new(13);
        let mut world = world_with(13);
        let mut mobs = MobManager::new(99);
        let mut player = player_at(96.0, 60.0, 96.0);
        world.set(60, 40, 20, blocks::STONE);
        let cerca = spawn(&mut mobs, MobKind::Zombie, 60.5, 41.0, 20.5); // d≈0
        let lejos = spawn(&mut mobs, MobKind::Zombie, 70.5, 41.0, 20.5); // d>3
        let pigman = spawn(&mut mobs, MobKind::ZombiePigman, 61.0, 41.0, 20.0); // inmune
        let ghast = spawn(&mut mobs, MobKind::Ghast, 61.5, 42.0, 20.5); // inmune
        let hp_cerca = mobs.mobs[cerca].health;
        let hp_lejos = mobs.mobs[lejos].health;
        let hp_pigman = mobs.mobs[pigman].health;
        let hp_ghast = mobs.mobs[ghast].health;
        w.strike(&mut world, &mut mobs, &mut player, 60, 20);
        assert_eq!(mobs.mobs[cerca].health, hp_cerca - 5);
        assert_eq!(mobs.mobs[lejos].health, hp_lejos, "fuera de radio");
        assert_eq!(mobs.mobs[pigman].health, hp_pigman, "pigman inmune");
        assert_eq!(mobs.mobs[ghast].health, hp_ghast, "ghast inmune");
    }

    #[test]
    fn fase16f_rayo_dana_al_jugador_cerca() {
        let mut w = WeatherState::new(14);
        let mut world = world_with(14);
        let mut mobs = MobManager::new(99);
        let mut player = player_at(80.5, 41.0, 30.5);
        world.set(80, 40, 30, blocks::STONE);
        assert_eq!(player.health, 20);
        w.strike(&mut world, &mut mobs, &mut player, 80, 30);
        assert_eq!(player.health, 15, "5 HP (2.5 corazones)");
        // Creativo: invulnerable.
        let mut creative = player_at(80.5, 41.0, 30.5);
        creative.set_mode(GameMode::Creative);
        w.strike(&mut world, &mut mobs, &mut creative, 80, 30);
        assert_eq!(creative.health, 20);
    }

    #[test]
    fn fase16f_rayo_crea_fuego_sobre_el_tope() {
        // wiki Thunderstorm: "Lightning creates fire where it
        // strikes" (la lluvia lo apará después si está expuesto).
        let mut w = WeatherState::new(15);
        let mut world = world_with(15);
        let mut mobs = MobManager::new(99);
        let mut player = player_at(200.0, 60.0, 200.0);
        world.set(70, 40, 30, blocks::STONE);
        assert_eq!(world.get(70, 41, 30), blocks::AIR);
        w.strike(&mut world, &mut mobs, &mut player, 70, 30);
        assert_eq!(world.get(70, 41, 30), blocks::FIRE, "fuego donde cae");
        assert!(world.fires.contains_key(&(70, 41, 30)), "registrado en fires");
        assert_eq!(w.flash, FLASH_TICKS);
        assert_eq!(w.last_strike, Some((70, 41, 30)));
    }

    #[test]
    fn fase16f_rayo_activa_el_portal() {
        // wiki Thunderstorm: "If lightning manages to strike a
        // portal frame, it will activate the portal". En el clon el
        // marco es OBSIDIANA (portal::frame_ring_complete).
        let mut w = WeatherState::new(16);
        let mut world = world_with(16);
        let mut mobs = MobManager::new(99);
        let mut player = player_at(200.0, 60.0, 200.0);
        // Marco 4×5 (eje XY, z=50, anchor (80, 40)): 10 celdas
        // requeridas (sin esquinas) en OBSIDIANA; interior 2×3 AIR.
        let obs = blocks::OBSIDIAN;
        for du in 1..3 {
            world.set(80 + du, 40, 50, obs); // fila inferior
            world.set(80 + du, 44, 50, obs); // fila superior
        }
        for dy in 1..4 {
            world.set(80, 40 + dy, 50, obs); // columna izquierda
            world.set(83, 40 + dy, 50, obs); // columna derecha
        }
        // El rayo cae sobre la celda del marco más alta de la columna
        // x=81 (fila superior, dy=4).
        w.strike(&mut world, &mut mobs, &mut player, 81, 50);
        // Interior encendido: 6 celdas NETHER_PORTAL.
        for dy in 1..4 {
            for du in 1..3 {
                assert_eq!(
                    world.get(80 + du, 40 + dy, 50),
                    blocks::NETHER_PORTAL,
                    "interior (du={du}, dy={dy}) encendido"
                );
            }
        }
    }

    #[test]
    fn fase16f_rayo_desactiva_portal_activo() {
        // wiki: "Conversely, if it strikes an active portal, the
        // portal will be deactivated".
        let mut w = WeatherState::new(17);
        let mut world = world_with(17);
        let mut mobs = MobManager::new(99);
        let mut player = player_at(200.0, 60.0, 200.0);
        world.set(80, 40, 52, blocks::STONE); // pedestal
        world.set(80, 41, 52, blocks::NETHER_PORTAL); // portal activo encima
        w.strike(&mut world, &mut mobs, &mut player, 80, 52);
        assert_ne!(
            world.get(80, 41, 52),
            blocks::NETHER_PORTAL,
            "el rayo desactiva el portal"
        );
    }

    #[test]
    fn fase16f_franja_fria_y_fx_por_dim() {
        assert_eq!(COLD_BAND_Z, 32);
        // z=31 nieva, z=32 llueve (sin nieve).
        let mut w = WeatherState::new(18);
        let mut world = world_with(18);
        world.set(10, 40, 31, blocks::STONE);
        world.set(10, 40, 32, blocks::STONE);
        w.snow_pass(&mut world);
        assert_eq!(world.get(10, 41, 31), blocks::SNOW_LAYER);
        assert_eq!(world.get(10, 41, 32), blocks::AIR);
    }
}