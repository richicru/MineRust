//! Mundo de voxels: almacenamiento por chunks (144 iniciales en 192×192×256
//! + chunks dinámicos generados automáticamente al acercarse al borde del
//! Overworld), generación de terreno determinista (colinas, playas de
//! arena, estratos, minerales y robles) y acceso/edición de bloques con
//! marcado de chunks "sucios" para remallado.

use crate::biome::{self, Biome};
use crate::blocks::*;
use crate::light::LightData;
use crate::noise::*;
use std::collections::{BTreeSet, HashMap};

/// Tamaño horizontal de un chunk (X y Z).
pub const CHUNK_SIZE: usize = 16;
/// Altura del mundo en bloques (Y).
///
/// 22-dic-2026: ampliada de 128 a **256 capas** (Y 0..255, la altura
/// clásica de Minecraft 1.0). Los guardados v26 (128 capas) y <= v25
/// (64 capas) se expanden a 256 al cargar, y los <= v27 migran al
/// formato v28 (`save.rs`).
pub const WORLD_HEIGHT: usize = 256;
/// Altura de los guardados v26 (128 capas).
pub const V26_WORLD_HEIGHT: usize = 128;
/// Altura de los guardados legacy (<= v25) y del formato de mapa previo.
pub const LEGACY_WORLD_HEIGHT: usize = 64;
/// Número de chunks en X.
pub const CHUNKS_X: usize = 12;
/// Número de chunks en Z.
pub const CHUNKS_Z: usize = 12;
/// Mundo de CHUNKS_X*CHUNK_SIZE × CHUNKS_Z*CHUNK_SIZE bloques.
pub const WORLD_SIZE_X: usize = CHUNKS_X * CHUNK_SIZE; // 192
pub const WORLD_SIZE_Z: usize = CHUNKS_Z * CHUNK_SIZE; // 192

/// Nº de voxels por chunk: 16*16*256.
pub const CHUNK_AREA: usize = CHUNK_SIZE * CHUNK_SIZE * WORLD_HEIGHT;
/// Nº de voxels por chunk en los guardados v26 (16*16*128).
pub const V26_CHUNK_AREA: usize = CHUNK_SIZE * CHUNK_SIZE * V26_WORLD_HEIGHT;
/// Nº de voxels por chunk en los guardados legacy (16*16*64).
pub const LEGACY_CHUNK_AREA: usize = CHUNK_SIZE * CHUNK_SIZE * LEGACY_WORLD_HEIGHT;

/// Semilla del mundo (fija para reproducibilidad; cámbiala para otro mundo).
pub const WORLD_SEED: u32 = 1337;

/// Fase 13C (wiki The Nether): el Nether es "a second map in a player's
/// Minecraft World" — un segundo mundo voxel con SU propia generación,
/// derivada de la semilla principal con este XOR (determinista: las
/// partes del Nether generadas son idénticas entre ejecuciones; solo las
/// ediciones del jugador se guardan, save.rs v12).
pub const NETHER_SEED_XOR: u32 = 0xDEAD;

/// Nivel del OCÉANO DE LAVA del Nether (wiki The Nether: "Lava forms an
/// ocean lower in the Nether"; "Under the Lava ocean, there is a layer
/// of Netherrack and Bedrock on the very bottom"). Se conserva el nivel
/// clásico y=15 de este clon; las celdas de AIRE con y <= este nivel se
/// rellenan con lava fuente en la generación.
pub const NETHER_LAVA_LEVEL: i32 = 15;

/// Nivel base del terreno (Y medio).
const BASE_HEIGHT: f32 = 24.0;
/// Amplitude de las colinas.
const HILL_AMP: f32 = 14.0;
/// Nivel del mar (Fase 11; wiki Water: "water is common at ocean level
/// also known as sea level"). Bajo este nivel el terreno se inunda con
/// AGUA FUENTE (estable: wiki Fluid — "Still Water never updates"); el
/// terreno con altura <= SEA_LEVEL+1 es playa de arena.
pub const SEA_LEVEL: i32 = 18;

/// Fase 23 (wiki TNT): entidad de TNT encendida. Posición = centro del
/// cubo; `fuse` = ticks restantes (80 ticks = 4 s en 1.0). Transitoria:
/// no se persiste.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrimedTnt {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    pub fuse: u32,
}

/// Fase 23 (wiki Falling sand/gravel): bloque cayendo una celda por
/// tick. Transitorio (no se persiste).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FallingBlock {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub block: u8,
}

/// Fase 14A (wiki The End / The Nether): las TRES dimensiones del
/// juego. El Overworld es el mapa principal; el Nether "a second map"
/// (Fase 13C) y el End "a third map" (Fase 14A; wiki The End). La
/// dimensión del jugador vive en `Boot.dim` (main.rs) y se persiste en
/// el byte `dim` del guardado (save.rs v13: 0 = Overworld, 1 = Nether,
/// 2 = End).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Dim {
    #[default]
    Overworld,
    Nether,
    End,
}

impl Dim {
    /// Las tres dimensiones en orden canónico (índice = [`Dim::as_u8`]).
    pub const ALL: [Dim; 3] = [Dim::Overworld, Dim::Nether, Dim::End];

    /// Desde el byte del guardado / de los registros de drops y
    /// vagonetas. Cualquier valor fuera de 1/2 cuenta como Overworld
    /// (defensivo: un archivo corrupto no debe panic).
    pub fn from_u8(v: u8) -> Dim {
        match v {
            1 => Dim::Nether,
            2 => Dim::End,
            _ => Dim::Overworld,
        }
    }

    /// Al byte del guardado (0 = Overworld, 1 = Nether, 2 = End).
    pub fn as_u8(self) -> u8 {
        match self {
            Dim::Overworld => 0,
            Dim::Nether => 1,
            Dim::End => 2,
        }
    }

    /// Índice en arreglos indexados por dimensión (`Boot.parks`).
    #[inline]
    pub fn index(self) -> usize {
        self.as_u8() as usize
    }

    /// Nombre canónico (lo usan el STATE de la IA y los logs).
    pub fn name(self) -> &'static str {
        match self {
            Dim::Overworld => "overworld",
            Dim::Nether => "nether",
            Dim::End => "end",
        }
    }
}

/// Fase 14A (wiki The End): la PLATAFORMA DE LLEGADA del End — un
/// cuadrado 5×5 de obsidiana en el centro del mundo. El wiki 2011 pone
/// el portal de llegada en (0, 72, 0) de un mundo de 128+ capas; en este
/// clon la isla elipsoide de End Stone se centra en y=36 (superficie
/// y=44 en el centro) y la plataforma vive en [`END_PLATFORM_Y`]. El
/// jugador llega con los pies en y=46.
pub const END_PLATFORM_Y: i32 = 45;

/// Posición de aparición del jugador en el End (pies sobre la
/// plataforma de obsidiana, centro del mundo).
pub fn end_arrival_pos() -> macroquad::math::Vec3 {
    let c = (WORLD_SIZE_X / 2) as f32;
    macroquad::math::vec3(c + 0.5, (END_PLATFORM_Y + 1) as f32, c + 0.5)
}

/// Luz (cielo geométrica + bloque) de un chunk dinámico fuera de la
/// región inicial de 192×192. Se recalcula con un BFS local de 3×3 chunks
/// alrededor del chunk (margen suficiente: la luz viaja como máximo 15
/// bloques en horizontal).
#[derive(Clone)]
struct ExtraLight {
    sky: Box<[u8; CHUNK_AREA]>,
    block: Box<[u8; CHUNK_AREA]>,
}

/// Posiciones de los 144 chunks de la región inicial (orden canónico
/// `cx + cz*CHUNKS_X`, el mismo de los guardados legacy).
fn base_chunk_positions() -> Vec<(i32, i32)> {
    let mut v = Vec::with_capacity(CHUNKS_X * CHUNKS_Z);
    for cz in 0..CHUNKS_Z as i32 {
        for cx in 0..CHUNKS_X as i32 {
            v.push((cx, cz));
        }
    }
    v
}

fn chunk_lookup_from_positions(pos: &[(i32, i32)]) -> HashMap<(i32, i32), usize> {
    pos.iter().enumerate().map(|(i, &p)| (p, i)).collect()
}

pub struct World {
    /// Voxels por chunk. Los primeros CHUNKS_X*CHUNKS_Z (144) son la
    /// región inicial 192×192×256 (256 capas; los guardados v25/v26 de
    /// 64/128 capas se expanden al cargar); los chunks dinámicos generados
    /// al acercarse al borde se añaden al final.
    chunks: Vec<[u8; CHUNK_AREA]>,
    /// Coordenadas (cx, cz) de cada chunk en `chunks` (mismo índice).
    chunk_pos: Vec<(i32, i32)>,
    /// Búsqueda (cx, cz) -> índice para chunks fuera de la región inicial.
    chunk_lookup: HashMap<(i32, i32), usize>,
    /// Altura de superficie por columna de la región inicial
    /// (índice = x + z*WORLD_SIZE_X).
    heights: Vec<i32>,
    /// Alturas de las columnas de chunks dinámicos fuera de la región
    /// inicial.
    heights_extra: HashMap<(i32, i32), i32>,
    /// Luz de los chunks dinámicos (los iniciales siguen en `light`).
    extra_light: HashMap<(i32, i32), ExtraLight>,
    /// Un flag por chunk indicando si hay que reconstruir su malla.
    dirty: Vec<bool>,
    seed: u32,
    /// Motor de luz (Fase 8; wiki Light): luz de cielo geométrica + luz de
    /// bloque. Se recalcula completo al generar/cargar y por región local
    /// en cada edición de bloque.
    pub light: LightData,
    /// Reloj de la simulación de fluidos (Fase 11): ticks de juego a 20/s.
    pub fluid_tick: u32,
    /// Celdas fluidas pendientes de recálculo -> tick en el que quedan
    /// listas (Fase 11; wiki Fluid: "The state of a fluid block only
    /// updates at certain times: on creation, if one of the 6 neighbouring
    /// blocks' state changes, if its own level changes"). BTreeMap para un
    /// orden determinista (por coordenadas).
    pub fluid_pending: std::collections::BTreeMap<(i32, i32, i32), u32>,
    /// Estado transitorio de la redstone (Fase 12): componentes
    /// colocados, temporizadores de botones/minerales/cuentas de
    /// repetidores, placas pisadas e historial de fundición de antorchas.
    pub rs: crate::redstone::RedstoneState,
    /// Raíles destruidos por agua en el último tick de fluidos (Fase
    /// 12B; wiki Rail: el agua los retira Y suelta el raíl como
    /// recurso). main.rs los drena y suelta los drops; la lista se vacía
    /// en cada tick.
    pub fluid_rail_drops: Vec<(i32, i32, i32)>,
    /// Fuego activo (Fase 13A; wiki Fire): posición -> vida restante en
    /// segundos. El voxel FIRE es la fuente de presencia; este registro
    /// lleva la vida de cada fuego (se sincroniza en `set`: colocar FIRE
    /// lo registra con vida determinista por posición, retirarlo lo
    /// borra). NO persiste entre guardado/carga (el fuego se apaga al
    /// cargar — simplificación documentada en fire.rs).
    pub fires: std::collections::BTreeMap<(i32, i32, i32), f32>,
    /// Guarda de reentrancia del barrido de portales (Fase 13B): mientras
    /// es `true`, el hook de `set` NO re-dispara la desactivación del
    /// clúster (el propio barrido reescribe celdas de portal a AIR).
    pub portal_sweep: bool,
    /// Guarda de reentrancia del colapso de cactus (Fase 22A): mientras
    /// es `true`, el hook de `set` NO re-dispara la validación
    /// silenciosa de cactus (el propio colapso reescribe celdas de
    /// CACTUS a AIR). Mismo precedente que [`World::portal_sweep`].
    pub cactus_collapsing: bool,
    /// Cactus colapsados por una COLOCACIÓN (Fase 22A; wiki
    /// Cactus_2011: «no horizontally adjacent solid blocks»):
    /// `do_place` los registra AQUÍ antes de `world.set`
    /// (read-before-write — el hook silencioso de `set` los quitaría
    /// SIN drops); el bucle principal drena la lista y suelta los
    /// ítems. Se reinicia en cada colocación.
    pub cactus_pending_drops: Vec<(i32, i32, i32)>,
    /// Fase 24: guarda de reentrancia del colapso por pérdida de soporte
    /// (mismo patrón que `cactus_collapsing`).
    pub support_collapsing: bool,
    /// Fase 13C/14A (wiki The Nether / The End): ¿qué dimensión es este
    /// mundo? La generación ([`World::new_nether`], [`World::new_end`]),
    /// el guardado (save.rs v13) y los ticks lo consultan; el bucle
    /// principal mantiene `Boot.dim` para la dimensión ACTIVA del
    /// jugador (los tres mundos coexisten en `Boot.parks`).
    pub dim: Dim,
    /// Fase 14A (wiki Stronghold): centros `[x, y, z]` de la sala del
    /// portal de cada stronghold del Overworld. DERIVADOS de la semilla
    /// (deterministas): NO se persisten — al cargar el mundo se
    /// recalculan con [`stronghold_layout`] (mismo trato que
    /// `fortresses`). La generación los construye con
    /// [`World::build_strongholds`]; el comando IA `stronghold` y la
    /// brújula del ojo de Ender (Fase 14B) los consultan con
    /// [`World::nearest_stronghold`].
    pub strongholds: Vec<[i32; 3]>,
    /// Mejora 5: centros (x,z) de las aldeas y entradas (x,z) de las
    /// minas abandonadas del Overworld. DERIVADOS de la semilla (no se
    /// persisten; al cargar se recalculan como los strongholds).
    pub villages: Vec<(i32, i32)>,
    pub mineshafts: Vec<(i32, i32)>,
    /// Fase 13D (wiki Nether Fortress): cajas delimitadoras de las
    /// fortalezas generadas, `[x0, y0, z0, x1, y1, z1]` (inclusivas,
    /// con margen). DERIVADAS de la semilla (deterministas): NO se
    /// persisten — al cargar el mundo se recalculan con
    /// [`fortress_layout`]. Las usa el spawn de Blaze (solo en
    /// fortalezas; wiki Blaze: "can only spawn in Nether
    /// fortresses").
    pub fortresses: Vec<[i32; 6]>,
    /// Etapas de crecimiento del Moco del Nether (Fase 13D; wiki
    /// Nether Wart): posición -> etapa 0..3 (la final da 2–4 de
    /// cosecha). NO persiste entre guardado/carga (al recargar vuelve
    /// a etapa 0 — mismo trato que la vida del fuego, documentado).
    pub warts: std::collections::BTreeMap<(i32, i32, i32), u8>,
    /// Temporizador de spawn de los generadores de mobs (Fase 13D;
    /// wiki Monster Spawner): posición -> ticks restantes hasta el
    /// próximo intento (200 + rand(0..599) tras cada intento). NO
    /// persiste (al recargar los temporizadores se reinician).
    pub spawners: std::collections::BTreeMap<(i32, i32, i32), u32>,
    /// Reloj de crecimiento de los warts (ticks de `tick_warts`):
    /// alimenta el dado determinista de avance de etapa.
    pub wart_tick: u64,
    /// Celdas de caña de azúcar registradas (Fase 15A; wiki Sugar
    /// Cane): TODA celda de caña del mundo (las columnas se derivan
    /// caminando arriba/abajo desde cada celda en `tick_cane`). NO
    /// persiste — [`World::scan_registries`] la re-registra al cargar
    /// (mismo trato que `warts`, documentado).
    pub canes: std::collections::BTreeSet<(i32, i32, i32)>,
    /// Reloj de crecimiento de la caña (ticks de `tick_cane`):
    /// alimenta el dado determinista (prob 1/6400 por tick y columna,
    /// wiki Sugar Cane; las 16 fases visuales se colapsan en un único
    /// timer — decisión ROADMAP 15A).
    pub cane_tick: u64,
    /// Celdas de tallos de melón registradas (Fase 16C; wiki
    /// Melon_Seeds_2011 rev 196960): posición -> etapa 0=joven /
    /// 1=maduro (las 8 fases visuales se colapsan — mismo trato que
    /// las 16 fases de la caña, ROADMAP 15A/16C §5). NO persiste —
    /// [`World::scan_registries`] lo re-registra en etapa 0 al cargar
    /// (precedente warts).
    pub stems: std::collections::BTreeMap<(i32, i32, i32), u8>,
    /// Reloj de crecimiento de los tallos (ticks de `tick_stem`):
    /// alimenta los dados deterministas (joven→maduro p=1/200;
    /// maduro→melón p=1/24000 — ROADMAP 16C §5).
    pub stem_tick: u64,
    /// Celdas de setas registradas (Fase 16C; wiki Mushroom_2011
    /// rev 207675): TODA celda de seta del mundo — el escaneo de
    /// "pop" por luz > 12 las usa (mismo trato que `canes`, ROADMAP
    /// 16C §4). NO persiste — [`World::scan_registries`] la
    /// re-registra al cargar.
    pub mushrooms: std::collections::BTreeSet<(i32, i32, i32)>,
    /// Fase 16E (wiki Stairs_2011 / Slab_2011; ROADMAP 16E §3):
    /// variante de bloque por posición — ORIENTACIÓN de escaleras
    /// (0=+X, 1=−X, 2=+Z, 3=−Z, convención del repetidor: la
    /// dirección hacia la que mira el escalón) y MITAD de losas
    /// simples (0=inferior, 1=superior). Las losas dobles NO tienen
    /// variante. Se mantiene sola en [`World::set`]: colocar un
    /// bloque que no es escalera/losa-simple BORRA la entrada; el
    /// código de colocación ([`crate::do_place`]) fija la variante
    /// explícitamente después. SÍ persiste (guardado v18: sección
    /// con tag de dimensión).
    pub variants: std::collections::BTreeMap<(i32, i32, i32), u8>,
    /// Celdas de cultivo de trigo registradas (Fase 18A; wiki
    /// Wheat_2011 / Wheat_Seeds_2011): TODA celda de cultivo del
    /// mundo. La etapa de crecimiento viaja en el ID del bloque
    /// (WHEAT_CROP_0..7) y SÍ persiste vía voxels (precedente: el
    /// nivel del cable de redstone, save.rs:128); el registro existe
    /// para que el reloj de 20 Hz ([`World::tick_crops`]) las
    /// recorra. NO persiste como registro —
    /// [`World::scan_registries`] lo re-registra al cargar (mismo
    /// trato que `canes`, documentado).
    pub crops: std::collections::BTreeSet<(i32, i32, i32)>,
    /// Celdas de tierra de cultivo registradas (Fase 18A; wiki
    /// Farmland_2011): FARMLAND_DRY / FARMLAND_WET. La hidratación
    /// viaja en el ID del bloque (SÍ persiste vía voxels); el
    /// registro alimenta hidratación/decaimiento del reloj de 20 Hz.
    /// NO persiste como registro — lo re-registra
    /// [`World::scan_registries`].
    pub farmlands: std::collections::BTreeSet<(i32, i32, i32)>,
    /// Temporizadores runtime por celda de farmland (Fase 18A;
    /// ROADMAP 18A §3.4/§3.5): posición -> (tipo, ticks). Tipo 0 =
    /// DRY SIN cultivo (decae a DIRT a los 12000 ticks — «dehydrated
    /// and nothing planted on it for too long», wiki Farmland); tipo
    /// 1 = WET sin agua ni lluvia (se seca a DRY a los 12000 ticks —
    /// «a few minutes», VALOR RELLENO documentado). NO persiste — al
    /// recargar los temporizadores se reinician (inocuo, documentado:
    /// el estado WET/DRY sí viaja en el ID del bloque).
    pub farm_timers: std::collections::BTreeMap<(i32, i32, i32), (u8, u32)>,
    /// Pasos acumulados de pisoteo sobre farmland (Fase 18A; ROADMAP
    /// 18A §3.6): posición -> (pasos, umbral 1..10 aleatorio vía
    /// `wart_roll`). Al alcanzar el umbral la farmland revierte a
    /// DIRT. Runtime — NO persiste (al recargar se reinician).
    pub farm_steps: std::collections::BTreeMap<(i32, i32, i32), (u8, u8)>,
    /// Reloj de cultivo/farmland (ticks de `tick_crops`): alimenta
    /// los dados deterministas de crecimiento (cada 100 ticks).
    pub crop_tick: u64,
    /// Multijugador (cliente): cuando está activo, cada cambio de bloque
    /// de `World::set` se encola en `net_outbox` para enviarlo al servidor.
    pub net_client_mode: bool,
    /// Evita encolar cambios que vienen del propio servidor (aplicación de
    /// edits remotos / carga inicial) para no entrar en eco.
    pub net_suppress: bool,
    /// Cambios de bloque locales pendientes de enviar al servidor:
    /// (x, y, z, bloque_nuevo, bloque_anterior, variante_anterior).
    pub net_outbox: Vec<(i32, i32, i32, u8, u8, u8)>,
    /// Edits remotos recibidos antes de generar su chunk dinámico; se
    /// aplican automáticamente al crear el chunk.
    pending_overrides: HashMap<(i32, i32), Vec<((i32, i32, i32), u8)>>,
    /// Fase 23: TNT encendida (entidad transitoria, no se persiste).
    pub primed_tnt: Vec<PrimedTnt>,
    /// Fase 23: celdas que deben comprobar si caen (arena/grava). Se
    /// llena en `set` y la procesa `tick_falling`.
    fall_checks: BTreeSet<(i32, i32, i32)>,
    /// Fase 23: bloques arena/grava cayendo (transitorio).
    pub falling_blocks: Vec<FallingBlock>,
}

// ------------------------------------------------------------------
// Fase 13D — Fortaleza del Nether (wiki Nether Fortress)
// ------------------------------------------------------------------

/// Clase de habitación (wiki Nether Fortress § Structure: "Lava
/// well rooms", "Rooms with Nether Brick Stairs in the center and
/// Soul Sand at sides of the stairway with Nether Wart growing on
/// it", "Rooms with Blaze spawners", "Rooms with four exits").
/// Las ESCALERAS se OMITEN: la worldgen de la fortaleza se congeló en
/// 13D, cuando el motor aún no tenía escaleras (la 16E las añadió —
/// wiki Stairs_2011: las Nether Brick Stairs existen en 1.9pr3+ —,
/// pero la generación de fortalezas NO las usa: simplificación
/// documentada en ROADMAP 16E §1; el jardín de warts ocupa su papel).
const ROOM_LAVA_WELL: u8 = 0;
const ROOM_WART_GARDEN: u8 = 1;
const ROOM_BLAZE_SPAWNER: u8 = 2;
const ROOM_FOUR_EXITS: u8 = 3;

/// Plan determinista de la fortaleza de una celda 48×48.
/// `main`/`branches`: (coordenada inicial del eje, y0 del SUELO,
/// coordenada inicial del otro eje, ¿eje X?, longitud). `rooms`:
/// (x, y0, z, clase). `bbox`: caja total inclusiva
/// `[x0, y0, z0, x1, y1, z1]` con margen.
#[derive(Clone, Debug)]
struct Plan {
    main: (i32, i32, i32, bool, i32),
    branches: Vec<(i32, i32, i32, bool, i32)>,
    rooms: Vec<(i32, i32, i32, u8)>,
    bbox: [i32; 6],
}

/// Hash determinista de variación (etapa de warts, temporizador
/// de generadores). Misma entrada -> misma salida SIEMPRE.
pub(crate) fn wart_roll(seed: u32, x: i32, y: i32, z: i32, salt: u32) -> f32 {
    hash3_f(
        x.wrapping_add(salt as i32),
        y,
        z.wrapping_add((salt >> 1) as i32),
        seed ^ 0x71a17,
    )
}

/// Fase 14C (wiki The End: "float around above a number obsidian
/// pillars, each of which has the Ender Crystal on top of them"):
/// disposición DETERMINISTA de los 8 pilares de obsidiana del End.
/// Devuelve `(x, z, altura)` de hasta 8 pilares. Radio 8–18 de
/// (96,96); se evita la plataforma de llegada, los picos de
/// obsidiana (misma fórmula que [`World::generate_end`]) y otros
/// pilares (separación ≥ 3). La altura 12–18 es una aproximación
/// documentada (la wiki no da cifras). 100% reproducible de la
/// semilla: no depende del mundo, solo de `seed`.
pub fn end_pillar_layout(seed: u32) -> Vec<(i32, i32, i32)> {
    let cx = (WORLD_SIZE_X / 2) as i32; // 96
    let cz = (WORLD_SIZE_Z / 2) as i32; // 96
    // Posiciones de los 6 picos de obsidiana (misma fórmula que
    // generate_end) para no solapar pilares con ellos.
    let mut spikes: Vec<(i32, i32)> = Vec::new();
    for i in 0..6i32 {
        let a = wart_roll(seed, i, 0, 100, 201) * std::f32::consts::TAU;
        let r = 7.0 + wart_roll(seed, i, 1, 101, 202) * 13.0;
        let sx = cx + (a.cos() * r).round() as i32;
        let sz = cz + (a.sin() * r).round() as i32;
        if (sx - cx).abs() <= 4 && (sz - cz).abs() <= 4 {
            continue; // los picos ya evitan la plataforma.
        }
        spikes.push((sx, sz));
    }
    let mut out: Vec<(i32, i32, i32)> = Vec::new();
    for i in 0..8i32 {
        // Hasta 12 intentos deterministas para cumplir las separaciones.
        for attempt in 0..12i32 {
            let a = wart_roll(seed, i, attempt, 301, 401) * std::f32::consts::TAU;
            let r = 8.0 + wart_roll(seed, i, attempt, 302, 402) * 10.0; // 8..18
            let px = cx + (a.cos() * r).round() as i32;
            let pz = cz + (a.sin() * r).round() as i32;
            // Zona de la plataforma (5×5 + margen) libre.
            if (px - cx).abs() <= 3 && (pz - cz).abs() <= 3 {
                continue;
            }
            // Sepación ≥ 3 de los picos de obsidiana.
            if spikes.iter().any(|&(sx, sz)| (px - sx).abs() <= 2 && (pz - sz).abs() <= 2) {
                continue;
            }
            // Sepación ≥ 3 de otros pilares ya colocados.
            if out.iter().any(|&(ox, oz, _)| (px - ox).abs() <= 2 && (pz - oz).abs() <= 2) {
                continue;
            }
            let h = 12 + (wart_roll(seed, i, attempt, 303, 403) * 7.0) as i32; // 12..18
            out.push((px, pz, h));
            break;
        }
    }
    out
}

/// Plan de la fortaleza de la celda (cx, cz) (celdas de 48×48),
/// o None si la celda no la hospeda. 100% determinista: misma
/// semilla -> misma fortaleza. NO se persiste: al cargar el mundo
/// se regenera ([`fortress_layout`] + [`World::build_fortresses`]).
fn fortress_plan(seed: u32, cx: i32, cz: i32) -> Option<Plan> {
    const CELL: i32 = 48;
    // ~35% de las celdas hospedan una fortaleza (peso calibrado —
    // la wiki 2011 no da densidad; simplificación documentada).
    if hash2_f(cx * 31 + 7, cz * 17 + 3, seed ^ 0x5eed0) >= 0.35 {
        return None;
    }
    // Ancla dentro de la celda. El margen (16) y las longitudes están
    // calibrados para que TODO el complejo (corredores + habitaciones
    // ±3) quepa dentro de la celda 48×48: dos fortalezas contiguas
    // NUNCA se solapan (si se solaparan, la habitación construida
    // después pisaría la anterior).
    let ax = cx * CELL + 16 + (hash2_f(cx, cz, seed ^ 0xa1) * 8.0) as i32;
    let az = cz * CELL + 16 + (hash2_f(cx, cz, seed ^ 0xa2) * 8.0) as i32;
    // Suelo de la fortaleza: banda cuevable, por encima del
    // océano de lava (y=15) y por debajo del techo cuevable.
    let y0 = 22 + (hash2_f(cx, cz, seed ^ 0xb2) * 12.0) as i32; // 22..33
    let along_x = hash2_f(cx, cz, seed ^ 0xc3) < 0.5;
    // Eje principal + dos ramas perpendiculares: la fortaleza es
    // "a large complex" de puentes y corredores (wiki).
    let len = 12 + (hash2_f(cx, cz, seed ^ 0xd4) * 7.0) as i32; // 12..18
    let main = (ax, y0, az, along_x, len);
    let mut branches = Vec::new();
    for i in 0..2 {
        // Ramas desde los puntos 1/3 y 2/3 del eje principal.
        let t = (len as f32 * (0.33 + i as f32 * 0.33)) as i32;
        let (bx, bz) = if along_x { (ax + t, az) } else { (ax, az + t) };
        let blen = 6 + (hash2_f(cx * 7 + i as i32, cz * 13 + 5, seed ^ 0xe5) * 7.0) as i32;
        branches.push((bx, y0, bz, !along_x, blen));
    }
    // Habitaciones en los EXTREMOS del eje principal y de cada
    // rama (4 en total). La del extremo lejano del eje principal
    // es SIEMPRE la del generador de Blaze ("They often contain
    // Blaze spawners", wiki); el resto sale del hash.
    let mut rooms = Vec::new();
    let room_at = |s: i32, alt: i32, along: bool| -> (i32, i32) {
        if along { (s, alt) } else { (alt, s) }
    };
    let (mx0, mz0) = if along_x { (ax, az) } else { (az, ax) };
    let e0 = room_at(mx0 - 4, mz0, along_x);
    let e1 = room_at(mx0 + len + 3, mz0, along_x);
    rooms.push((e0.0, y0, e0.1, 0));
    rooms.push((e1.0, y0, e1.1, ROOM_BLAZE_SPAWNER));
    for (i, b) in branches.iter().enumerate() {
        let (bx, by, bz, b_along_x, blen) = *b;
        let _ = by;
        let s_end = if b_along_x { bx + blen + 3 } else { bz + blen + 3 };
        let alt = if b_along_x { bz } else { bx };
        let (rx, rz) = room_at(s_end, alt, b_along_x);
        let cls = (hash2_f(cx * 11 + i as i32, cz * 19 + 7, seed ^ 0xf6) * 4.0) as u8;
        rooms.push((rx, y0, rz, cls.min(3)));
    }
    // Caja total inclusiva (corredores ±2 perpendiculares,
    // habitaciones ±3, techo y0+4) + margen 1, recortada al mundo.
    let mut bbox = [i32::MAX, i32::MAX, i32::MAX, i32::MIN, i32::MIN, i32::MIN];
    let mut grow = |x0: i32, z0: i32, x1: i32, z1: i32| {
        bbox[0] = bbox[0].min(x0);
        bbox[2] = bbox[2].min(z0);
        bbox[3] = bbox[3].max(x1);
        bbox[5] = bbox[5].max(z1);
    };
    for (s, _y, alt, along, l) in [main].into_iter().chain(branches.iter().copied()) {
        if along {
            grow(s - 2, alt - 2, s + l + 1, alt + 2);
        } else {
            grow(alt - 2, s - 2, alt + 2, s + l + 1);
        }
    }
    for (rx, _, rz, _) in rooms.iter() {
        grow(rx - 3, rz - 3, rx + 3, rz + 3);
    }
    bbox[1] = y0;
    bbox[4] = y0 + 4;
    bbox[0] = (bbox[0] - 1).max(0);
    bbox[1] = bbox[1].max(0);
    bbox[2] = (bbox[2] - 1).max(0);
    bbox[3] = (bbox[3] + 1).min(WORLD_SIZE_X as i32 - 1);
    bbox[4] = bbox[4].min(WORLD_HEIGHT as i32 - 1);
    bbox[5] = (bbox[5] + 1).min(WORLD_SIZE_Z as i32 - 1);
    Some(Plan {
        main,
        branches,
        rooms,
        bbox,
    })
}

/// Cajas delimitadoras de TODAS las fortalezas del mundo (una vez
/// en [`World::new_nether`]; deterministas — no se persisten).
fn fortress_layout(seed: u32) -> Vec<[i32; 6]> {
    let cells = (WORLD_SIZE_X as i32) / 48;
    let mut out = Vec::new();
    for cz in 0..cells {
        for cx in 0..cells {
            if let Some(plan) = fortress_plan(seed, cx, cz) {
                out.push(plan.bbox);
            }
        }
    }
    out
}

// ------------------------------------------------------------------
// Fase 14A — Stronghold (wiki Stronghold)
// ------------------------------------------------------------------

/// Y del suelo de la sala del portal (y de los corredores) de cada
/// stronghold. La superficie del Overworld oscila en
/// 10..38 (BASE_HEIGHT ± HILL_AMP); y=8 deja la sala (techo en 17)
/// casi siempre bajo tierra. En océanos/valles profundos puede quedar
/// expuesta o inundada — igual que en el original (simplificación
/// documentada en ROADMAP).
const STRONGHOLD_FLOOR_Y: i32 = 8;

/// Plan determinista de los strongholds: centros `[x, y, z]` de la
/// sala del portal. Wiki Stronghold (rev 2011-11-19): "spawn in
/// unlimited amount" (la versión previa los ponía 3 a 120° en un
/// anillo de 640–1152 bloques del origen — no cabe en un mundo
/// 192×192): este clon pone **DOS** strongholds en un anillo
/// determinista alrededor del centro del mundo (96, 96), en lados
/// OPUESTOS (θ y θ+180°) para que nunca se solapen (distancia ≥
/// r0+r1 ≥ 100 > apertura máxima 2×32 de sala+corredores).
/// DETERMINISTA de la semilla: NO se persiste — al cargar se
/// recalculan (mismo trato que [`fortress_layout`]).
fn stronghold_layout(seed: u32) -> Vec<[i32; 3]> {
    let h = seed.wrapping_mul(2654435761) ^ 0x5EED114A;
    let cx0 = (WORLD_SIZE_X / 2) as f32;
    let cz0 = (WORLD_SIZE_Z / 2) as f32;
    let a0 = (h % 360) as f32;
    let mut out = Vec::new();
    for i in 0..2u32 {
        let angle = (a0 + i as f32 * 180.0).to_radians();
        let radius = 50.0 + ((h >> (7 + i * 5)) % 20) as f32;
        let x = (cx0 + angle.cos() * radius).round() as i32;
        let z = (cz0 + angle.sin() * radius).round() as i32;
        // Clamp: sala (radio 8) + corredor (≤ 24) + margen.
        let x = x.clamp(40, WORLD_SIZE_X as i32 - 41);
        let z = z.clamp(40, WORLD_SIZE_Z as i32 - 41);
        out.push([x, STRONGHOLD_FLOOR_Y, z]);
    }
    out
}

/// Mejora 5: selecciona un sitio determinista evitando el spawn, los
/// strongholds y otros sitios ya elegidos.
fn pick_world_site(
    seed: u32,
    candidates: &[(i32, i32)],
    strongholds: &[[i32; 3]],
    avoid: &[(i32, i32)],
) -> (i32, i32) {
    let n = candidates.len();
    let _ = seed;
    for k in 0..n {
        let (x, z) = candidates[k];
        if x < 12 || z < 12 || x > WORLD_SIZE_X as i32 - 12 || z > WORLD_SIZE_Z as i32 - 12 {
            continue;
        }
        if biome::near_spawn(x, z) {
            continue;
        }
        let sx = x - (WORLD_SIZE_X / 2) as i32;
        let sz = z - (WORLD_SIZE_Z / 2) as i32;
        if sx * sx + sz * sz < 44 * 44 {
            continue;
        }
        if strongholds
            .iter()
            .any(|c| (x - c[0]).abs() <= 24 && (z - c[2]).abs() <= 24)
        {
            continue;
        }
        if avoid
            .iter()
            .any(|&(ax, az)| (x - ax).abs() <= 28 && (z - az).abs() <= 28)
        {
            continue;
        }
        return (x, z);
    }
    candidates[0]
}

/// Mejora 5: sitios de aldeas (Overworld, deterministas).
pub fn village_sites(seed: u32) -> Vec<(i32, i32)> {
    const CANDIDATES: [(i32, i32); 4] = [
        (176, 40),
        (176, 96),
        (24, 176),
        (40, 176),
    ];
    let sh = stronghold_layout(seed);
    vec![pick_world_site(seed, &CANDIDATES, &sh, &[])]
}

/// Mejora 5: sitios de minas abandonadas (Overworld, deterministas).
pub fn mineshaft_sites(seed: u32) -> Vec<(i32, i32)> {
    const CANDIDATES: [(i32, i32); 4] = [
        (160, 144),
        (24, 112),
        (160, 112),
        (48, 176),
    ];
    let sh = stronghold_layout(seed);
    let villages = village_sites(seed);
    vec![pick_world_site(seed, &CANDIDATES, &sh, &villages)]
}

/// Mejora 5: ¿la celda (x,y,z) es parte de una cueva del Overworld?
/// Función pura y determinista (sin acceso al mundo): dos túneles
/// serpenteantes (intersección de dos campos de ruido 3D) + cámaras
/// dispersas. Se conserva una costra de 4 bloques bajo la superficie y
/// la zona segura del spawn; el generador solo sustituye STONE/GRAVEL.
pub fn cave_carve(seed: u32, x: i32, y: i32, z: i32, surface_h: i32) -> bool {
    if surface_h <= 7 || y < 3 || y > surface_h - 4 {
        return false;
    }
    if biome::near_spawn(x, z) {
        return false;
    }
    let xf = x as f32;
    let yf = y as f32;
    let zf = z as f32;
    let n1 = value_noise_3d(
        xf * 0.055,
        yf * 0.085,
        zf * 0.055,
        seed ^ 0xCAFE_0001,
    );
    let n2 = value_noise_3d(
        xf * 0.055 + 13.0,
        yf * 0.085 - 7.0,
        zf * 0.055 + 5.0,
        seed ^ 0xCAFE_0002,
    );
    let tunnel = (n1 - 0.5).abs() < 0.052 && (n2 - 0.5).abs() < 0.052;
    if tunnel {
        return true;
    }
    let cavern = value_noise_3d(
        xf * 0.031,
        yf * 0.055,
        zf * 0.031,
        seed ^ 0xCAFE_0003,
    );
    cavern > 0.75
}

#[inline]
fn chunk_local_get(ch: &[u8; CHUNK_AREA], lx: i32, y: i32, lz: i32) -> u8 {
    if lx < 0 || lz < 0 || lx >= CHUNK_SIZE as i32 || y < 0 || y >= WORLD_HEIGHT as i32 {
        return AIR;
    }
    ch[lx as usize + CHUNK_SIZE * lz as usize + CHUNK_SIZE * CHUNK_SIZE * y as usize]
}

#[inline]
fn chunk_local_set(ch: &mut [u8; CHUNK_AREA], lx: i32, y: i32, lz: i32, block: u8) {
    if lx < 0 || lz < 0 || lx >= CHUNK_SIZE as i32 || y < 0 || y >= WORLD_HEIGHT as i32 {
        return;
    }
    ch[lx as usize + CHUNK_SIZE * lz as usize + CHUNK_SIZE * CHUNK_SIZE * y as usize] = block;
}

/// Propagación BFS de luz dentro de una ventana local de W×W×WORLD_HEIGHT celdas
/// (mismas reglas que `light::propagate`: opacos bloquean, agua -3,
/// cielo hacia abajo sin atenuar, resto -1). Se usa para los chunks
/// dinámicos con margen de 1 chunk alrededor.
fn propagate_extra_light<F: Fn(i32, i32, i32) -> u8>(
    plane: &mut [u8],
    queue: &mut Vec<usize>,
    is_sky: bool,
    w: usize,
    block: &F,
) {
    const W: usize = 48;
    debug_assert_eq!(w, W);
    let plane_yz = W * W;
    const DIRS: [(i32, i32, i32); 6] = [
        (1, 0, 0),
        (-1, 0, 0),
        (0, 1, 0),
        (0, -1, 0),
        (0, 0, 1),
        (0, 0, -1),
    ];
    let mut head = 0usize;
    while head < queue.len() {
        let i = queue[head];
        head += 1;
        let v = plane[i];
        if v == 0 {
            continue;
        }
        let y = i / plane_yz;
        let rem = i % plane_yz;
        let rz = rem / W;
        let rx = rem % W;
        for &(dx, dy, dz) in &DIRS {
            let nx = rx as i32 + dx;
            let ny = y as i32 + dy;
            let nz = rz as i32 + dz;
            if nx < 0
                || nz < 0
                || nx >= W as i32
                || nz >= W as i32
                || ny < 0
                || ny >= WORLD_HEIGHT as i32
            {
                continue;
            }
            let dest = block(nx, ny, nz);
            if is_opaque(dest) {
                continue;
            }
            let drop = if is_water(dest) {
                3
            } else if is_sky && dy < 0 {
                0
            } else {
                1
            };
            let cand = v.saturating_sub(drop);
            if cand == 0 {
                continue;
            }
            let j = nx as usize + nz as usize * W + ny as usize * plane_yz;
            if plane[j] < cand {
                plane[j] = cand;
                queue.push(j);
            }
        }
    }
}

impl World {
    /// Crea y genera un mundo nuevo con la semilla dada.
    pub fn new(seed: u32) -> World {
        let mut world = World {
            chunks: vec![[AIR; CHUNK_AREA]; CHUNKS_X * CHUNKS_Z],
            chunk_pos: base_chunk_positions(),
            chunk_lookup: chunk_lookup_from_positions(&base_chunk_positions()),
            heights: vec![0; WORLD_SIZE_X * WORLD_SIZE_Z],
            heights_extra: HashMap::new(),
            extra_light: HashMap::new(),
            dirty: vec![true; CHUNKS_X * CHUNKS_Z],
            seed,
            light: LightData::new(),
            fluid_tick: 0,
            fluid_pending: std::collections::BTreeMap::new(),
            rs: crate::redstone::RedstoneState::new(),
            fluid_rail_drops: Vec::new(),
            fires: std::collections::BTreeMap::new(),
            portal_sweep: false,
            cactus_collapsing: false,
            cactus_pending_drops: Vec::new(),
            support_collapsing: false,
            dim: Dim::Overworld,
            // Fase 14A (wiki Stronghold): los strongholds se DISTRIBUYEN
            // de la semilla antes de construir (build_strongholds los
            // excava en el terreno; en el Overworld cargado el layout se
            // recalcula pero NO se reconstruye: los voxels ya están
            // persistidos).
            strongholds: stronghold_layout(seed),
            villages: village_sites(seed),
            mineshafts: mineshaft_sites(seed),
            // Fase 13D: las fortalezas solo existen en el Nether.
            fortresses: Vec::new(),
            warts: std::collections::BTreeMap::new(),
            spawners: std::collections::BTreeMap::new(),
            wart_tick: 0,
            canes: std::collections::BTreeSet::new(),
            cane_tick: 0,
            stems: std::collections::BTreeMap::new(),
            stem_tick: 0,
            mushrooms: std::collections::BTreeSet::new(),
            variants: std::collections::BTreeMap::new(),
            crops: std::collections::BTreeSet::new(),
            farmlands: std::collections::BTreeSet::new(),
            farm_timers: std::collections::BTreeMap::new(),
            farm_steps: std::collections::BTreeMap::new(),
            crop_tick: 0,
            net_client_mode: false,
            net_suppress: false,
            net_outbox: Vec::new(),
            pending_overrides: HashMap::new(),
            primed_tnt: Vec::new(),
            fall_checks: BTreeSet::new(),
            falling_blocks: Vec::new(),
        };
        world.generate_terrain();
        world.plant_trees();
        // Fase 16C (ROADMAP 16C §3): setas bajo las copas (wiki
        // Mushroom_2011: "under low-light conditions such as those
        // found under trees") + parches de melón (DESVIACIÓN
        // documentada: en 1.0 el melón es solo de granja — cofres de
        // Abandoned Mine Shaft — y el clon no tiene minas). Antes del
        // relight: la luz de bloque de las setas marrones (1) y los
        // parches se recalculan en `relight_full`.
        world.plant_mushrooms_and_melons();
        // Fase 18A (ROADMAP 18A §3.9; wiki Grass_Block_2011: la hierva
        // alta «drops seeds when destroyed»): hierva alta en la
        // superficie. Antes del relight (escribe con `set_raw`).
        world.plant_tall_grass();
        // Fase 19 (ROADMAP 19 §3.6; wiki Flower_2011/Pumpkin_2011):
        // flores en racimos y calabazas dispersas en la superficie.
        // Antes del relight (escribe con `set_raw`).
        world.plant_flowers_and_pumpkins();
        // Fase 22A (ROADMAP 22A §3.2; wiki Cactus_2011): cactus sobre
        // la arena de las regiones sandy. Antes del relight (escribe
        // con `set_raw`).
        world.plant_cacti();
        // Mejora 5: capa de nieve en el bioma nevado (después de las
        // plantas para no tapar hierba alta/flores; solo sobre hierba
        // descubierta).
        world.plant_snow_layers();
        // Mejora 5: aldeas y minas abandonadas (estructuras deterministas
        // excavadas antes del relight; no pisan el spawn).
        world.build_villages();
        world.build_mineshafts();
        // Fase 14A: los strongholds se excavan en el terreno YA generado
        // (antes del relight: las antorchas y la lava de la sala del
        // portal contribuyen a la luz).
        world.build_strongholds();
        // Fase 23 (wiki Mushroom biome / Huge_Mushroom): hongos gigantes
        // naturales en las islas de micelio (antes del relight).
        world.plant_giant_mushrooms();
        // La luz solo se recalcula UNA VEZ al terminar la generación (los
        // árboles escriben con `set_raw`, sin recálculos parciales).
        world.relight_full();
        world
    }

    /// Fase 13C (wiki The Nether): crea y genera el MUNDO DEL NETHER con
    /// la semilla derivada (`WORLD_SEED ^ [`NETHER_SEED_XOR`]`). Es "a
    /// second map": misma forma (192×192×256) pero generación propia —
    /// netherrack cuevable, océano de lava, bedrock abajo y arriba,
    /// racimos de glowstone y parches de grava/arena de almas. NO tiene
    /// árboles ni hierba ("There is no natural way to place Grass or
    /// Water in the Nether").
    pub fn new_nether(seed: u32) -> World {
        let mut world = World {
            chunks: vec![[AIR; CHUNK_AREA]; CHUNKS_X * CHUNKS_Z],
            chunk_pos: base_chunk_positions(),
            chunk_lookup: chunk_lookup_from_positions(&base_chunk_positions()),
            heights: vec![0; WORLD_SIZE_X * WORLD_SIZE_Z],
            heights_extra: HashMap::new(),
            extra_light: HashMap::new(),
            dirty: vec![true; CHUNKS_X * CHUNKS_Z],
            seed,
            light: LightData::new(),
            fluid_tick: 0,
            fluid_pending: std::collections::BTreeMap::new(),
            rs: crate::redstone::RedstoneState::new(),
            fluid_rail_drops: Vec::new(),
            fires: std::collections::BTreeMap::new(),
            portal_sweep: false,
            cactus_collapsing: false,
            cactus_pending_drops: Vec::new(),
            support_collapsing: false,
            dim: Dim::Nether,
            // Fase 14A: los strongholds solo existen en el Overworld.
            strongholds: Vec::new(),
            villages: Vec::new(),
            mineshafts: Vec::new(),
            // Fase 13D (wiki Nether Fortress): las fortalezas se
            // DISTRIBUYEN de la semilla antes de generar (el pase 5 las
            // construye y llena los registros de warts/spawners).
            fortresses: fortress_layout(seed),
            warts: std::collections::BTreeMap::new(),
            spawners: std::collections::BTreeMap::new(),
            wart_tick: 0,
            canes: std::collections::BTreeSet::new(),
            cane_tick: 0,
            stems: std::collections::BTreeMap::new(),
            stem_tick: 0,
            mushrooms: std::collections::BTreeSet::new(),
            variants: std::collections::BTreeMap::new(),
            crops: std::collections::BTreeSet::new(),
            farmlands: std::collections::BTreeSet::new(),
            farm_timers: std::collections::BTreeMap::new(),
            farm_steps: std::collections::BTreeMap::new(),
            crop_tick: 0,
            net_client_mode: false,
            net_suppress: false,
            net_outbox: Vec::new(),
            pending_overrides: HashMap::new(),
            primed_tnt: Vec::new(),
            fall_checks: BTreeSet::new(),
            falling_blocks: Vec::new(),
        };
        world.generate_nether_terrain();
        world.recompute_heights();
        // Fase 16C (ROADMAP 16C §3): setas sobre el netherrack expuesto
        // (wiki Mushroom_2011: "more readily available in … the Nether
        // due to its low light conditions"). El techo de bedrock las
        // mantiene oscuras (luz < 13 ✓).
        world.plant_nether_mushrooms();
        // Igual que el Overworld: la luz se recalcula UNA VEZ al terminar
        // la generación. El techo de bedrock bloquea la luz de cielo ->
        // el Nether es "dimly lit" (wiki The Nether) salvo las fuentes
        // de bloque (lava 15, glowstone 15, fuego 15, portal 11).
        world.relight_full();
        world
    }

    /// Fase 14A (wiki The End): crea y genera el MUNDO DEL END con la
    /// semilla principal. Es "a third map": vacío (void) salvo la isla
    /// central de End Stone ("floating islands" del wiki, adaptada a
    /// UNA isla elipsoide determinista), picos de obsidiana sobre la
    /// isla y la plataforma de llegada 5×5 de obsidiana en el centro
    /// del mundo ([`END_PLATFORM_Y`], adaptación del (0, 72, 0) del
    /// wiki). NO tiene spawn natural de mobs
    /// (el Enderman llega en la Fase 14B; simplificación documentada).
    pub fn new_end(seed: u32) -> World {
        let mut world = World {
            chunks: vec![[AIR; CHUNK_AREA]; CHUNKS_X * CHUNKS_Z],
            chunk_pos: base_chunk_positions(),
            chunk_lookup: chunk_lookup_from_positions(&base_chunk_positions()),
            heights: vec![0; WORLD_SIZE_X * WORLD_SIZE_Z],
            heights_extra: HashMap::new(),
            extra_light: HashMap::new(),
            dirty: vec![true; CHUNKS_X * CHUNKS_Z],
            seed,
            light: LightData::new(),
            fluid_tick: 0,
            fluid_pending: std::collections::BTreeMap::new(),
            rs: crate::redstone::RedstoneState::new(),
            fluid_rail_drops: Vec::new(),
            fires: std::collections::BTreeMap::new(),
            portal_sweep: false,
            cactus_collapsing: false,
            cactus_pending_drops: Vec::new(),
            support_collapsing: false,
            dim: Dim::End,
            strongholds: Vec::new(),
            villages: Vec::new(),
            mineshafts: Vec::new(),
            fortresses: Vec::new(),
            warts: std::collections::BTreeMap::new(),
            spawners: std::collections::BTreeMap::new(),
            wart_tick: 0,
            canes: std::collections::BTreeSet::new(),
            cane_tick: 0,
            stems: std::collections::BTreeMap::new(),
            stem_tick: 0,
            mushrooms: std::collections::BTreeSet::new(),
            variants: std::collections::BTreeMap::new(),
            crops: std::collections::BTreeSet::new(),
            farmlands: std::collections::BTreeSet::new(),
            farm_timers: std::collections::BTreeMap::new(),
            farm_steps: std::collections::BTreeMap::new(),
            crop_tick: 0,
            net_client_mode: false,
            net_suppress: false,
            net_outbox: Vec::new(),
            pending_overrides: HashMap::new(),
            primed_tnt: Vec::new(),
            fall_checks: BTreeSet::new(),
            falling_blocks: Vec::new(),
        };
        world.generate_end(seed);
        world.recompute_heights();
        // El End es "starless" y de luz constante tenebrosa: el plano
        // de cielo se propaga igual (el void no lo bloquea), pero
        // main.rs fuerza una `internal_sky` CONSTANTE en el End (sin
        // ciclo día/noche) para que la isla se vea "dimly lit".
        world.relight_full();
        world
    }

    /// Generación del End (Fase 14A): isla elipsoide de End Stone +
    /// picos de obsidiana + plataforma de llegada. Todo determinista
    /// de la semilla.
    fn generate_end(&mut self, seed: u32) {
        let cx = (WORLD_SIZE_X / 2) as i32; // 96
        let cz = (WORLD_SIZE_Z / 2) as i32; // 96
        let cy = 36; // centro de la elipsoide.
        // Isla: (dx²+dz²)·ry² + dy²·rxz² ≤ rxz²·ry², con rxz=22, ry=8
        // (aritmética entera: sin deriva de punto flotante). Superficie
        // en el centro: y = 44 (la plataforma vive en 45).
        for y in 26..=46i32 {
            let dy = y - cy;
            for z in (cz - 24)..=(cz + 24) {
                let dz = z - cz;
                for x in (cx - 24)..=(cx + 24) {
                    let dx = x - cx;
                    if (dx * dx + dz * dz) * 64 + dy * dy * 484 <= 30976 {
                        self.set_raw(x, y, z, crate::blocks::END_STONE);
                    }
                }
            }
        }
        // Picos de obsidiana deterministas sobre la isla (6 candidatos;
        // se descarta alguno si cae en la zona de la plataforma o fuera
        // de la isla). Wiki The End: la isla lleva "obsidian spikes"...
        // (generación 1.0: puntas de obsidiana sobre la End Stone).
        for i in 0..6i32 {
            let a = wart_roll(seed, i, 0, 100, 201) * std::f32::consts::TAU;
            let r = 7.0 + wart_roll(seed, i, 1, 101, 202) * 13.0;
            let sx = cx + (a.cos() * r).round() as i32;
            let sz = cz + (a.sin() * r).round() as i32;
            // Zona de la plataforma (5×5 + margen) libre de picos.
            if (sx - cx).abs() <= 4 && (sz - cz).abs() <= 4 {
                continue;
            }
            // Superficie de la columna (techo de End Stone).
            let mut sy = -1i32;
            for y in (26..=46).rev() {
                if crate::blocks::is_end_stone(self.get(sx, y, sz)) {
                    sy = y;
                    break;
                }
            }
            if sy < 0 {
                continue; // fuera de la isla.
            }
            let h = 2 + (wart_roll(seed, i, 2, 102, 203) * 3.0) as i32; // 2..4.
            for k in 1..=h {
                self.set_raw(sx, sy + k, sz, crate::blocks::OBSIDIAN);
            }
        }
        // Plataforma de llegada: 5×5 de obsidiana en el centro.
        for dz in -2..=2i32 {
            for dx in -2..=2 {
                self.set_raw(cx + dx, END_PLATFORM_Y, cz + dz, crate::blocks::OBSIDIAN);
            }
        }
    }

    /// Altura de la superficie de la isla del End (techo de End Stone)
    /// en la columna (x, z), o −1 si la columna está fuera de la isla.
    /// Rango de escaneo 26..=46 (la elipsoide de la isla vive ahí).
    /// Pub (Fase 14C): el spawn del Ender Dragon se coloca sobre la
    /// superficie de la isla (main.rs `ensure_end_content`).
    pub fn end_surface_y(&self, x: i32, z: i32) -> i32 {
        for y in (26..=46).rev() {
            if crate::blocks::is_end_stone(self.get(x, y, z)) {
                return y;
            }
        }
        -1
    }

    /// Fase 14C: generación PEREZOSA del decorado del End — los 8
    /// pilares de obsidiana con remate de bedrock (wiki The End:
    /// "obsidian pillars ... Ender Crystal on top"). Se llama en la
    /// PRIMERA entrada al End (flag `end_decor` del guardado v14); las
    /// partidas anteriores a 14C reciben la batalla en su primera
    /// visita. Determinista de la semilla ([`end_pillar_layout`]).
    ///
    /// Cada pilar: columna de obsidiana `sy+1 .. sy+h` sobre la
    /// superficie + remate de BEDROCK en `sy+h+1`. La celda del
    /// cristal (`sy+h+2`) queda AIR: un cristal VIVO se representa con
    /// esa celda NO-bedrock (ver [`MobManager`]); al morir el cristal
    /// se convierte en BEDROCK. La obsidiana es INmune a la
    /// destrucción del dragón (Fase 14C), así que los pilares
    /// persisten.
    pub fn generate_end_decor(&mut self, seed: u32) {
        for (px, pz, h) in end_pillar_layout(seed) {
            let sy = self.end_surface_y(px, pz);
            if sy < 0 {
                continue; // fuera de la isla.
            }
            // Garantizar que el remate + la celda del cristal caben.
            let h = h.min(WORLD_HEIGHT as i32 - 3 - sy);
            if h < 1 {
                continue;
            }
            for k in 1..=h {
                self.set_raw(px, sy + k, pz, crate::blocks::OBSIDIAN);
            }
            self.set_raw(px, sy + h + 1, pz, crate::blocks::BEDROCK);
        }
    }

    /// Fase 14C: celdas del cristal de cada pilar, `(x, y, z)` de la
    /// celda SOBRE el remate de bedrock (donde flota el cristal). Se
    /// usa al entrar al End para (re)constituir los cristales: una
    /// celda NO-bedrock ⟺ cristal vivo. Requiere que el decorado ya
    /// esté generado ([`World::generate_end_decor`]).
    pub fn end_pillar_crystal_cells(&self, seed: u32) -> Vec<(i32, i32, i32)> {
        let mut out = Vec::new();
        for (px, pz, h) in end_pillar_layout(seed) {
            let sy = self.end_surface_y(px, pz);
            if sy < 0 {
                continue;
            }
            let h = h.min(WORLD_HEIGHT as i32 - 3 - sy);
            if h < 1 {
                continue;
            }
            // remate en sy+h+1; celda del cristal en sy+h+2.
            out.push((px, sy + h + 2, pz));
        }
        out
    }

    /// Semilla del mundo del Nether a partir de la principal.
    #[inline]
    pub fn nether_seed(main_seed: u32) -> u32 {
        main_seed ^ NETHER_SEED_XOR
    }

    #[inline]
    fn chunk_index(cx: usize, cz: usize) -> usize {
        cz * CHUNKS_X + cx
    }

    /// Índice del chunk en `chunks` para coords de chunk (pueden ser
    /// negativas o estar fuera de la región inicial). None si no existe.
    #[inline]
    pub fn chunk_index_at_coord(&self, cx: i32, cz: i32) -> Option<usize> {
        if cx >= 0 && cz >= 0 && (cx as usize) < CHUNKS_X && (cz as usize) < CHUNKS_Z {
            Some(Self::chunk_index(cx as usize, cz as usize))
        } else {
            self.chunk_lookup.get(&(cx, cz)).copied()
        }
    }

    #[inline]
    pub fn has_chunk_at(&self, cx: i32, cz: i32) -> bool {
        self.chunk_index_at_coord(cx, cz).is_some()
    }

    #[inline]
    fn chunk_coord_of(x: i32, z: i32) -> (i32, i32) {
        (
            x.div_euclid(CHUNK_SIZE as i32),
            z.div_euclid(CHUNK_SIZE as i32),
        )
    }

    #[inline]
    fn local_xz(x: i32, z: i32) -> (usize, usize) {
        (
            x.rem_euclid(CHUNK_SIZE as i32) as usize,
            z.rem_euclid(CHUNK_SIZE as i32) as usize,
        )
    }

    /// Índice dentro del array de un chunk para coords locales.
    #[inline]
    fn local_index(lx: usize, ly: usize, lz: usize) -> usize {
        lx + CHUNK_SIZE * lz + CHUNK_SIZE * CHUNK_SIZE * ly
    }

    /// Devuelve el bloque en coords globales. Fuera del mundo inicial se
    /// consultan los chunks dinámicos generados; chunk no cargado o y fuera
    /// de rango -> AIR. Coordenadas negativas funcionan (chunks -X/-Z).
    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        if y < 0 || y >= WORLD_HEIGHT as i32 {
            return AIR;
        }
        let (cx, cz) = Self::chunk_coord_of(x, z);
        let Some(ci) = self.chunk_index_at_coord(cx, cz) else {
            return AIR;
        };
        let (lx, lz) = Self::local_xz(x, z);
        self.chunks[ci][Self::local_index(lx, y as usize, lz)]
    }

    /// ¿Bloque sólido para colisiones? y<0 es sólido (suelo infinito);
    /// un chunk aún no generado se trata como muro invisible para no caer
    /// al vacío mientras llega la generación automática; un chunk generado
    /// (incluidos X/Z negativos) consulta sus voxels reales.
    #[inline]
    pub fn solid_at(&self, x: i32, y: i32, z: i32) -> bool {
        if y < 0 {
            return true;
        }
        if y >= WORLD_HEIGHT as i32 {
            return false;
        }
        let (cx, cz) = Self::chunk_coord_of(x, z);
        if self.chunk_index_at_coord(cx, cz).is_none() {
            return true;
        }
        is_solid(self.get(x, y, z))
    }

    /// Coloca un bloque (ignora writes fuera del mundo), marca el chunk (y
    /// vecinos si toca un borde) para remallado y recálcula la luz de la
    /// región local (Fase 8; wiki Light).
    pub fn set(&mut self, x: i32, y: i32, z: i32, block: u8) {
        if y < 0 || y >= WORLD_HEIGHT as i32 {
            return;
        }
        let (cx, cz) = Self::chunk_coord_of(x, z);
        let Some(ci) = self.chunk_index_at_coord(cx, cz) else {
            return;
        };
        let (lx, lz) = Self::local_xz(x, z);
        let yu = y as usize;
        let old = self.chunks[ci][Self::local_index(lx, yu, lz)];
        let old_variant = self.variants.get(&(x, y, z)).copied().unwrap_or(0);
        self.chunks[ci][Self::local_index(lx, yu, lz)] = block;
        // Fase 13A (fuego): sincronizar el registro `fires` con el voxel.
        // FIRE→FIRE conserva la vida restante (no la reinicia); cualquier
        // otra transición registra (vida determinista por posición) o
        // borra la entrada.
        if old != block {
            // Fase 23: arena/grava dependen del soporte (se comprueban
            // en `tick_falling`; incluye la celda cambiada y la de
            // encima, que puede haber perdido el apoyo).
            self.fall_checks.insert((x, y + 1, z));
            self.fall_checks.insert((x, y, z));
            if self.net_client_mode && !self.net_suppress && self.net_outbox.len() < 8192 {
                self.net_outbox.push((x, y, z, block, old, old_variant));
            }
            let pos = (x, y, z);
            if old == crate::blocks::FIRE {
                self.fires.remove(&pos);
            }
            if block == crate::blocks::FIRE {
                self.fires
                    .entry(pos)
                    .or_insert_with(|| crate::fire::initial_life(pos.0, pos.1, pos.2));
            }
            // Fase 13D (wiki Nether Wart / Monster Spawner): sincronizar
            // los registros paralelos con el voxel. Un Moco colocado
            // nace en etapa 0 (el crecimiento vive solo en el registro);
            // cualquier otra transición lo borra. El generador se
            // coloca solo por generación/comandos de IA: su temporizador
            // nace con un valor determinista por posición (200 +
            // hash×599, wiki Monster Spawner: "wait 200 + x ticks
            // between spawns where x is a random number selected
            // between 0 and 599").
            if block == crate::blocks::NETHER_WART {
                self.warts.entry(pos).or_insert(0);
            } else {
                self.warts.remove(&pos);
            }
            if block == crate::blocks::MONSTER_SPAWNER {
                let seed = self.seed;
                self.spawners.entry(pos).or_insert_with(|| {
                    200 + (wart_roll(seed, pos.0, pos.1, pos.2, 0) * 600.0) as u32
                });
            } else {
                self.spawners.remove(&pos);
            }
            // Fase 15A (wiki Sugar Cane): sincronizar el registro de
            // caña. Colocar caña registra la celda; reemplazar/borrar
            // una celda de caña desregistra ESA celda y todas las de
            // su columna por encima (romper la base/la mitad suelta
            // los segmentos superiores — los drops los gestiona
            // `do_break` en main.rs; el registro solo alimenta el
            // crecimiento de `tick_cane`).
            if block == crate::blocks::SUGAR_CANE {
                self.canes.insert(pos);
            } else if old == crate::blocks::SUGAR_CANE {
                let (cx, cy, cz) = pos;
                // Solo la MISMA columna (misma x Y mismo z): las
                // columnas vecinas comparten el eje x pero no deben
                // desregistrarse.
                let doomed: Vec<(i32, i32, i32)> = self
                    .canes
                    .range((cx, i32::MIN, i32::MIN)..(cx + 1, i32::MIN, i32::MIN))
                    .copied()
                    .filter(|&(_, by, bz)| bz == cz && by >= cy)
                    .collect();
                for p in doomed {
                    self.canes.remove(&p);
                }
            }
            // Fase 16C (wiki Melon_Seeds_2011 / Mushroom_2011):
            // sincronizar los registros de tallos y setas. Colocar un
            // tallo lo registra en etapa JOVEN (el crecimiento vive en
            // el registro); cualquier otra transición lo borra. Las
            // setas se registran al colocarse (worldgen o jugador) y se
            // desregistran al romperse/popcear — el "pop" por luz lo
            // gestiona `pop_bright_mushrooms` (main.rs las rompe y
            // suelta su ítem).
            if block == crate::blocks::MELON_STEM || block == crate::blocks::PUMPKIN_STEM {
                self.stems.entry(pos).or_insert(0);
            } else {
                self.stems.remove(&pos);
            }
            if block == crate::blocks::MUSHROOM_BROWN || block == crate::blocks::MUSHROOM_RED {
                self.mushrooms.insert(pos);
            } else {
                self.mushrooms.remove(&pos);
            }
            // Fase 18A (wiki Wheat_2011 / Farmland_2011; ROADMAP 18A
            // §3): sincronizar los registros de cultivo y farmland.
            // Colocar un cultivo lo registra (la etapa viaja en el ID);
            // colocar farmland la registra y arranca sus temporizadores
            // desde cero (perezosos en `tick_crops`); cualquier otra
            // transición los desregistra y limpia los temporizadores
            // runtime (secado/decaimiento y pasos de pisoteo).
            if crate::blocks::is_wheat_crop(block) {
                self.crops.insert(pos);
            } else {
                self.crops.remove(&pos);
            }
            if crate::blocks::is_farmland(block) {
                self.farmlands.insert(pos);
                self.farm_timers.remove(&pos);
            } else {
                self.farmlands.remove(&pos);
                self.farm_timers.remove(&pos);
                self.farm_steps.remove(&pos);
            }
            // Fase 16E (wiki Stairs_2011 / Slab_2011; ROADMAP 16E §3):
            // sincronizar la tabla de variantes. Un bloque que NO es
            // escalera/losa-simple borra la entrada de su posición
            // (romper, reemplazar por otro bloque, worldgen...). Las
            // escaleras/losas-simple CONSERVAN la entrada: el código de
            // colocación (`do_place`) fija la variante explícitamente
            // justo después de `set`.
            if !crate::blocks::needs_variant(block) {
                self.variants.remove(&pos);
            }
            // Fase 13B (wiki Nether Portal): si una celda de portal se
            // sobrescribe con otro bloque (fluido que entra, comando,
            // cubo), el clúster conectado COMPLETO se desactiva — wiki:
            // "They will also be deactivated if water or lava flows
            // through the frame". La guarda `portal_sweep` evita que el
            // propio barrido (que reescribe celdas de portal a AIR)
            // recursorice.
            if old == crate::blocks::NETHER_PORTAL && !self.portal_sweep {
                crate::portal::sweep_around(self, pos.0, pos.1, pos.2);
            }
        }
        self.mark_dirty_around(ci, lx, lz, cx, cz);
        // Fase 8: recálculo local de la luz alrededor de la edición. Los
        // chunks iniciales usan el motor LightData; los dinámicos (y los
        // vecinos dinámicos junto al borde de la región inicial) usan el
        // relight local por chunk.
        let in_initial = x >= 0
            && z >= 0
            && x < WORLD_SIZE_X as i32
            && z < WORLD_SIZE_Z as i32;
        if in_initial {
            LightData::recompute_region(&mut self.light, &self.chunks, x, y, z);
        }
        self.relight_extra_around(x, z);
        // Fase 11 (wiki Fluid): el estado de un fluido se actualiza cuando
        // cambia un bloque vecino (o el propio). Programar la celda editada
        // y sus 6 vecinas si son fluidos.
        crate::fluids::schedule_around(self, x, y, z);
        // Fase 12 (redstone): hook de actualización. Se salta mientras la
        // red se reescribe (guarda de reentrancia `rs.updating`).
        if !self.rs.updating {
            crate::redstone::on_block_changed(self, (x, y, z), old, block);
        }
        // Fase 22A (wiki Cactus_2011: «...with no horizontally adjacent
        // solid blocks» + «harvested easily by mining the block
        // underneath»): validación SILENCIOSA de cactus — cualquier
        // cactus que quede inválido alrededor de la celda cambiada
        // colapsa SIN drops. Los paths explícitos recogen sus drops
        // ANTES (do_break de forma inmediata; do_place vía
        // `cactus_pending_drops`) — patrón read-before-write (21B). La
        // guarda `cactus_collapsing` evita la reentrancia de la propia
        // eliminación (precedente portal_sweep).
        if old != block && !self.cactus_collapsing {
            self.cactus_silent_collapse(x, y, z);
        }
        // Fase 24: tras cualquier cambio válido, las plantas/componentes
        // que dependían de la celda pierden el soporte y se rompen.
        if old != block && !self.support_collapsing {
            self.collapse_unsupported_around(x, y, z);
        }
    }

    /// Fase 24: ¿el bloque `id` en (x,y,z) tiene soporte válido? `ignore`
    /// permite simular que una celda (la que se va a romper) ya es AIR
    /// para recolectar los dependientes ANTES de escribir (drops).
    fn support_valid_ignoring(
        &self,
        x: i32,
        y: i32,
        z: i32,
        id: u8,
        ignore: Option<(i32, i32, i32)>,
    ) -> bool {
        let get = |gx: i32, gy: i32, gz: i32| {
            if ignore == Some((gx, gy, gz)) {
                crate::blocks::AIR
            } else {
                self.get(gx, gy, gz)
            }
        };
        let below = get(x, y - 1, z);
        let solid_below = crate::blocks::is_solid(below);
        match id {
            crate::blocks::ROSE | crate::blocks::DANDELION | crate::blocks::TALL_GRASS => {
                matches!(
                    below,
                    crate::blocks::GRASS_BLOCK | crate::blocks::DIRT
                )
            }
            crate::blocks::MUSHROOM_BROWN | crate::blocks::MUSHROOM_RED => solid_below,
            crate::blocks::SNOW_LAYER => solid_below,
            crate::blocks::SUGAR_CANE => {
                below == crate::blocks::SUGAR_CANE
                    || matches!(
                        below,
                        crate::blocks::GRASS_BLOCK | crate::blocks::DIRT | crate::blocks::SAND
                    )
            }
            crate::blocks::MELON_STEM | crate::blocks::PUMPKIN_STEM => {
                below == crate::blocks::GRASS_BLOCK || below == crate::blocks::DIRT
            }
            crate::blocks::NETHER_WART => below == crate::blocks::SOUL_SAND,
            crate::blocks::CAKE => solid_below,
            crate::blocks::LADDER => {
                let v = self.variant_at(x, y, z);
                let c = crate::blocks::ladder_support_cell(x, y, z, v);
                crate::blocks::ladder_support_ok(get(c.0, c.1, c.2))
            }
            crate::blocks::TORCH
            | crate::blocks::REDSTONE_TORCH_OFF
            | crate::blocks::REDSTONE_TORCH_ON => {
                solid_below
                    || [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .any(|&(dx, dz)| crate::blocks::is_solid(get(x + dx, y, z + dz)))
            }
            crate::blocks::LEVER_OFF | crate::blocks::LEVER_ON => [
                (1i32, 0i32, 0i32),
                (-1, 0, 0),
                (0, 1, 0),
                (0, -1, 0),
                (0, 0, 1),
                (0, 0, -1),
            ]
            .iter()
            .any(|&(dx, dy, dz)| crate::blocks::is_solid(get(x + dx, y + dy, z + dz))),
            crate::blocks::STONE_BUTTON_UP | crate::blocks::STONE_BUTTON_DOWN => {
                [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .any(|&(dx, dz)| crate::blocks::is_solid(get(x + dx, y, z + dz)))
            }
            id if crate::blocks::is_wheat_crop(id) => crate::blocks::is_farmland(below),
            id if crate::blocks::is_repeater(id)
                || id == crate::blocks::WOOD_PLATE
                || id == crate::blocks::STONE_PLATE
                || crate::blocks::is_rail(id) =>
            {
                solid_below
            }
            id if crate::blocks::is_wire(id) => solid_below && below != crate::blocks::GLASS,
            id if crate::blocks::is_door_bottom(id) => solid_below,
            id if crate::blocks::is_door_top(id) => {
                crate::blocks::is_door_bottom(self.get(x, y - 1, z))
            }
            crate::blocks::TRAPDOOR => {
                let v = self.variant_at(x, y, z);
                let c = crate::blocks::trapdoor_support_cell(x, y, z, v);
                crate::blocks::is_solid(get(c.0, c.1, c.2))
            }
            _ => true,
        }
    }

    /// Fase 24: validación de soporte usada por `do_break` para saber qué
    /// bloques dependientes se romperán al convertir `removed` en AIR.
    pub fn support_valid_if_removed(
        &self,
        x: i32,
        y: i32,
        z: i32,
        id: u8,
        removed: (i32, i32, i32),
    ) -> bool {
        self.support_valid_ignoring(x, y, z, id, Some(removed))
    }

    /// Fase 24: colapso silencioso de dependientes sin soporte alrededor
    /// de (cx,cy,cz) tras un cambio de bloque. Los drops del jugador los
    /// recoge `do_break` ANTES de escribir (patrón cactus/caña); aquí solo
    /// se garantiza que el mundo no deje bloques flotando inválidos.
    fn collapse_unsupported_around(&mut self, cx: i32, cy: i32, cz: i32) {
        let mut queue: std::collections::VecDeque<(i32, i32, i32)> =
            std::collections::VecDeque::new();
        for &(dx, dy, dz) in &[
            (1i32, 0i32, 0i32),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ] {
            queue.push_back((cx + dx, cy + dy, cz + dz));
        }
        let mut steps = 0usize;
        self.support_collapsing = true;
        while let Some((x, y, z)) = queue.pop_front() {
            steps += 1;
            if steps > 1024 || y < 0 || y >= WORLD_HEIGHT as i32 {
                continue;
            }
            let id = self.get(x, y, z);
            if id == crate::blocks::AIR || !crate::blocks::support_dependent(id) {
                continue;
            }
            if self.support_valid_ignoring(x, y, z, id, None) {
                continue;
            }
            let mut removed = Vec::new();
            if id == crate::blocks::SUGAR_CANE {
                let mut yy = y;
                while self.get(x, yy, z) == crate::blocks::SUGAR_CANE {
                    removed.push((x, yy, z));
                    yy += 1;
                }
            } else if crate::blocks::is_door_bottom(id) {
                removed.push((x, y, z));
                if crate::blocks::is_door_top(self.get(x, y + 1, z)) {
                    removed.push((x, y + 1, z));
                }
            } else if crate::blocks::is_door_top(id) {
                removed.push((x, y, z));
            } else {
                removed.push((x, y, z));
            }
            for &(rx, ry, rz) in &removed {
                if self.get(rx, ry, rz) != crate::blocks::AIR {
                    self.set(rx, ry, rz, crate::blocks::AIR);
                }
                for &(dx, dy, dz) in &[
                    (1i32, 0i32, 0i32),
                    (-1, 0, 0),
                    (0, 1, 0),
                    (0, -1, 0),
                    (0, 0, 1),
                    (0, 0, -1),
                ] {
                    queue.push_back((rx + dx, ry + dy, rz + dz));
                }
            }
        }
        self.support_collapsing = false;
    }

    /// Fase 22A (ROADMAP 22A §3.2; wiki Cactus_2011: «found naturally
    /// on Sand ... that is not in standing water with no horizontally
    /// adjacent solid blocks»): ¿el cactus de (x,y,z) cumple las
    /// reglas de colocación? Debajo debe haber SAND o CACTUS (la
    /// columna) y las 4 vecindades horizontales NO deben ser sólidas
    /// (AIR/agua valen; un CACTUS vecino es sólido → inválido). La
    /// usan el worldgen, `do_place` y el hook silencioso de `set`.
    pub fn cactus_valid(&self, x: i32, y: i32, z: i32) -> bool {
        let below = self.get(x, y - 1, z);
        if below != SAND && below != CACTUS {
            return false;
        }
        for &(dx, dz) in &[(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
            if def(self.get(x + dx, y, z + dz)).solid {
                return false;
            }
        }
        true
    }

    /// Fase 22A: colapso SILENCIOSO de los cactus que quedan inválidos
    /// alrededor de (cx,cy,cz) tras un `set` (SIN drops — los paths
    /// explícitos los recogen antes). Candidatos: la propia celda
    /// cambiada, sus 4 horizontales y la de encima (soporte
    /// sustituido). Cascada: la columna de encima de un cactus
    /// condenado pierde el soporte y se condena con él. La eliminación
    /// pasa por `set` con la guarda `cactus_collapsing` activa (luz,
    /// fluidos y redstone sí se actualizan; el hook no se
    /// re-dispara).
    fn cactus_silent_collapse(&mut self, cx: i32, cy: i32, cz: i32) {
        let queue: Vec<(i32, i32, i32)> = vec![
            (cx, cy, cz),
            (cx + 1, cy, cz),
            (cx - 1, cy, cz),
            (cx, cy, cz + 1),
            (cx, cy, cz - 1),
            (cx, cy + 1, cz),
        ];
        let mut doomed: Vec<(i32, i32, i32)> = Vec::new();
        let mut i = 0;
        while i < queue.len() {
            let c = queue[i];
            i += 1;
            if self.get(c.0, c.1, c.2) != CACTUS || doomed.contains(&c) {
                continue;
            }
            if !self.cactus_valid(c.0, c.1, c.2) {
                doomed.push(c);
                // Cascada: la columna de encima pierde el soporte.
                let mut yy = c.1 + 1;
                while self.get(c.0, yy, c.2) == CACTUS {
                    let up = (c.0, yy, c.2);
                    if !doomed.contains(&up) {
                        doomed.push(up);
                    }
                    yy += 1;
                }
            }
        }
        if doomed.is_empty() {
            return;
        }
        self.cactus_collapsing = true;
        for &(x, y, z) in &doomed {
            self.set(x, y, z, AIR);
        }
        self.cactus_collapsing = false;
    }

    /// Fase 16E (ROADMAP 16E §3): fija la variante (orientación de
    /// escalera / mitad de losa) de una celda. El llamador (do_place)
    /// la invoca JUSTO después de `set` con el bloque ya colocado.
    pub fn set_variant(&mut self, x: i32, y: i32, z: i32, variant: u8) {
        self.variants.insert((x, y, z), variant);
    }

    /// Fase 16E (ROADMAP 16E §3): variante de una celda (defecto 0 =
    /// orientación +X / mitad inferior). Solo tiene sentido en celdas
    /// con escalera/losa-simple.
    #[inline]
    pub fn variant_at(&self, x: i32, y: i32, z: i32) -> u8 {
        self.variants.get(&(x, y, z)).copied().unwrap_or(0)
    }

    /// Escribe un bloque SIN recalcular la luz (solo para la generación del
    /// mundo, que termina con [`World::relight_full`]). Marca el chunk como
    /// sucio para el remallado.
    pub fn set_raw(&mut self, x: i32, y: i32, z: i32, block: u8) {
        if y < 0 || y >= WORLD_HEIGHT as i32 {
            return;
        }
        let (cx, cz) = Self::chunk_coord_of(x, z);
        let Some(ci) = self.chunk_index_at_coord(cx, cz) else {
            return;
        };
        let (lx, lz) = Self::local_xz(x, z);
        self.chunks[ci][Self::local_index(lx, y as usize, lz)] = block;
        self.dirty[ci] = true;
    }

    /// Marca sucio el chunk editado y los vecinos si toca un borde.
    /// Marca el chunk de `pos` (y los vecinos si toca un borde) para
    /// remallado SIN cambiar el bloque. Lo usa la Fase 12B cuando el
    /// estado transitorio cambia el ASPECTO del mallado (raíles
    /// propulsados encendidos: acero dorado en vez de plateado).
    pub fn mark_dirty(&mut self, x: i32, y: i32, z: i32) {
        if y < 0 || y >= WORLD_HEIGHT as i32 {
            return;
        }
        let (cx, cz) = Self::chunk_coord_of(x, z);
        let Some(ci) = self.chunk_index_at_coord(cx, cz) else {
            return;
        };
        let (lx, lz) = Self::local_xz(x, z);
        self.mark_dirty_around(ci, lx, lz, cx, cz);
    }

    fn mark_chunk_dirty_coord(&mut self, cx: i32, cz: i32) {
        if let Some(ci) = self.chunk_index_at_coord(cx, cz) {
            if ci < self.dirty.len() {
                self.dirty[ci] = true;
            }
        }
    }

    fn mark_dirty_around(&mut self, ci: usize, lx: usize, lz: usize, cx: i32, cz: i32) {
        if ci < self.dirty.len() {
            self.dirty[ci] = true;
        }
        // Si el bloque está en el borde del chunk, los vecinos también
        // cambian (sean iniciales o dinámicos).
        if lx == 0 {
            self.mark_chunk_dirty_coord(cx - 1, cz);
        }
        if lx == CHUNK_SIZE - 1 {
            self.mark_chunk_dirty_coord(cx + 1, cz);
        }
        if lz == 0 {
            self.mark_chunk_dirty_coord(cx, cz - 1);
        }
        if lz == CHUNK_SIZE - 1 {
            self.mark_chunk_dirty_coord(cx, cz + 1);
        }
    }

    /// Recalcula TODA la luz del mundo (Fase 8). Solo al generar o cargar
    /// (coste de ~cientos de ms; las ediciones usan regiones locales).
    pub fn relight_full(&mut self) {
        LightData::full_recompute(&mut self.light, &self.chunks);
    }

    /// Luz FINAL (0..15) de una celda para una luz de cielo interna dada
    /// (Fase 8; wiki Light): `max(interna, luz de bloque)`. Funciona en la
    /// región inicial (LightData) y en chunks dinámicos.
    #[inline]
    pub fn light_at(&self, x: i32, y: i32, z: i32, internal_sky: u8) -> u8 {
        if x >= 0
            && z >= 0
            && x < WORLD_SIZE_X as i32
            && z < WORLD_SIZE_Z as i32
        {
            return self.light.final_light(x, y, z, internal_sky);
        }
        let sky = self.sky_light_at(x, y, z);
        let internal = internal_sky.saturating_sub(15 - sky);
        internal.max(self.block_light_at(x, y, z))
    }

    /// Luz de cielo geométrica (independiente de la hora) en una celda.
    #[inline]
    pub fn sky_light_at(&self, x: i32, y: i32, z: i32) -> u8 {
        if y >= WORLD_HEIGHT as i32 {
            return 15;
        }
        if y < 0 {
            return 0;
        }
        if x >= 0
            && z >= 0
            && x < WORLD_SIZE_X as i32
            && z < WORLD_SIZE_Z as i32
        {
            return self.light.sky_at(x, y, z);
        }
        let (cx, cz) = Self::chunk_coord_of(x, z);
        if let Some(l) = self.extra_light.get(&(cx, cz)) {
            let (lx, lz) = Self::local_xz(x, z);
            l.sky[Self::local_index(lx, y as usize, lz)]
        } else {
            15
        }
    }

    /// Luz de bloque (antorchas) en una celda.
    #[inline]
    pub fn block_light_at(&self, x: i32, y: i32, z: i32) -> u8 {
        if y < 0 || y >= WORLD_HEIGHT as i32 {
            return 0;
        }
        if x >= 0
            && z >= 0
            && x < WORLD_SIZE_X as i32
            && z < WORLD_SIZE_Z as i32
        {
            return self.light.block_at_light(x, y, z);
        }
        let (cx, cz) = Self::chunk_coord_of(x, z);
        if let Some(l) = self.extra_light.get(&(cx, cz)) {
            let (lx, lz) = Self::local_xz(x, z);
            l.block[Self::local_index(lx, y as usize, lz)]
        } else {
            0
        }
    }

    // ------------------------------------------------------------------
    // Chunks dinámicos (generación automática más allá de 192×192)
    // ------------------------------------------------------------------

    #[inline]
    fn es_chunk_extra(cx: i32, cz: i32) -> bool {
        cx < 0
            || cz < 0
            || cx >= CHUNKS_X as i32
            || cz >= CHUNKS_Z as i32
    }

    /// Recalcula la luz de un chunk dinámico con un BFS local sobre una
    /// ventana de 3×3 chunks (48×48×WORLD_HEIGHT). El margen de 16 bloques es
    /// suficiente porque la luz viaja como máximo 15 bloques en horizontal;
    /// el cielo se siembra desde el techo del mundo en toda la ventana.
    fn calc_extra_chunk_light(&self, cx: i32, cz: i32) -> ExtraLight {
        const W: usize = 48;
        const PLANE: usize = W * W;
        const VOL: usize = PLANE * WORLD_HEIGHT;
        let ox = (cx - 1) * CHUNK_SIZE as i32;
        let oz = (cz - 1) * CHUNK_SIZE as i32;
        let mut sky = vec![0u8; VOL];
        let mut blk = vec![0u8; VOL];

        // 1) Luz de cielo: barrido superior hacia abajo (se detiene en
        // opaco/agua, igual que LightData::full_recompute).
        let mut sq: Vec<usize> = Vec::with_capacity(VOL / 2);
        for rz in 0..W {
            for rx in 0..W {
                let gx = ox + rx as i32;
                let gz = oz + rz as i32;
                let mut y = WORLD_HEIGHT as i32 - 1;
                while y >= 0 {
                    let b = self.get(gx, y, gz);
                    if is_opaque(b) || is_water(b) {
                        break;
                    }
                    let i = rx + rz * W + y as usize * PLANE;
                    sky[i] = 15;
                    sq.push(i);
                    y -= 1;
                }
            }
        }
        let read = |rx: i32, y: i32, rz: i32| -> u8 {
            if rx < 0
                || rz < 0
                || rx >= W as i32
                || rz >= W as i32
                || y < 0
                || y >= WORLD_HEIGHT as i32
            {
                return AIR;
            }
            self.get(ox + rx, y, oz + rz)
        };
        propagate_extra_light(&mut sky, &mut sq, true, W, &read);

        // 2) Luz de bloque: emisores de toda la ventana + BFS.
        let mut bq: Vec<usize> = Vec::with_capacity(1024);
        for rz in 0..W {
            for rx in 0..W {
                let gx = ox + rx as i32;
                let gz = oz + rz as i32;
                for y in 0..WORLD_HEIGHT as i32 {
                    let e = crate::blocks::light_emission(self.get(gx, y, gz));
                    if e > 0 {
                        let i = rx + rz * W + y as usize * PLANE;
                        blk[i] = e;
                        bq.push(i);
                    }
                }
            }
        }
        propagate_extra_light(&mut blk, &mut bq, false, W, &read);

        let mut out = ExtraLight {
            sky: Box::new([0u8; CHUNK_AREA]),
            block: Box::new([0u8; CHUNK_AREA]),
        };
        for ly in 0..WORLD_HEIGHT {
            for lz in 0..CHUNK_SIZE {
                for lx in 0..CHUNK_SIZE {
                    let rx = 16 + lx;
                    let rz = 16 + lz;
                    let ri = rx + rz * W + ly * PLANE;
                    let li = Self::local_index(lx, ly, lz);
                    out.sky[li] = sky[ri];
                    out.block[li] = blk[ri];
                }
            }
        }
        out
    }

    fn recompute_extra_light(&mut self, cx: i32, cz: i32) {
        if !Self::es_chunk_extra(cx, cz)
            || !self.chunk_lookup.contains_key(&(cx, cz))
        {
            return;
        }
        let light = self.calc_extra_chunk_light(cx, cz);
        self.extra_light.insert((cx, cz), light);
    }

    /// Tras editar (x,z), recalcula la luz de los chunks dinámicos cuya
    /// caja está a distancia Manhattan horizontal <= 15 de la celda editada
    /// (el resto de chunks no puede recibir luz de este cambio). En el
    /// centro de la región inicial no hay chunks dinámicos: coste cero.
    fn relight_extra_around(&mut self, x: i32, z: i32) {
        if self.extra_light.is_empty() && self.chunk_lookup.is_empty() {
            return;
        }
        let (cx, cz) = Self::chunk_coord_of(x, z);
        let mut todo: Vec<(i32, i32)> = Vec::new();
        for dcx in -1..=1i32 {
            for dcz in -1..=1i32 {
                let (ecx, ecz) = (cx + dcx, cz + dcz);
                if !Self::es_chunk_extra(ecx, ecz)
                    || !self.chunk_lookup.contains_key(&(ecx, ecz))
                {
                    continue;
                }
                let x0 = ecx * CHUNK_SIZE as i32;
                let x1 = x0 + CHUNK_SIZE as i32 - 1;
                let z0 = ecz * CHUNK_SIZE as i32;
                let z1 = z0 + CHUNK_SIZE as i32 - 1;
                let dx = if x < x0 {
                    x0 - x
                } else if x > x1 {
                    x - x1
                } else {
                    0
                };
                let dz = if z < z0 {
                    z0 - z
                } else if z > z1 {
                    z - z1
                } else {
                    0
                };
                if dx + dz <= 15 {
                    todo.push((ecx, ecz));
                }
            }
        }
        for (ecx, ecz) in todo {
            self.recompute_extra_light(ecx, ecz);
        }
    }

    fn build_extra_chunk(
        &self,
        cx: i32,
        cz: i32,
    ) -> (
        [u8; CHUNK_AREA],
        Vec<((i32, i32), i32)>,
        Vec<((i32, i32, i32), u8)>,
    ) {
        let seed = self.seed;
        let bx = cx * CHUNK_SIZE as i32;
        let bz = cz * CHUNK_SIZE as i32;
        let mut ch = [AIR; CHUNK_AREA];
        let mut lh = [[0i32; CHUNK_SIZE]; CHUNK_SIZE];

        // 1) Terreno base por columna (misma receta que generate_terrain).
        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let x = bx + lx as i32;
                let z = bz + lz as i32;
                let h = self.terrain_height(x, z);
                lh[lz][lx] = h;
                let underwater = h < SEA_LEVEL;
                let biome = self.biome_at(x, z);
                let sandy = self.is_sandy(x, z) || h <= SEA_LEVEL + 1;
                let clay = (underwater || h <= SEA_LEVEL + 1)
                    && value_noise_2d(x as f32 * 0.11, z as f32 * 0.11, seed ^ 0xc1a7)
                        > 0.72;
                for y in 0..WORLD_HEIGHT as i32 {
                    let block = if y == 0 {
                        BEDROCK
                    } else if y <= 2 && hash2_f(x, z, seed ^ 0xbed) < 0.5 {
                        BEDROCK
                    } else if underwater && y > h && y <= SEA_LEVEL {
                        if y == SEA_LEVEL && biome == Biome::Snowy {
                            ICE
                        } else {
                            water_id(0)
                        }
                    } else if y > h {
                        AIR
                    } else if y == h {
                        if biome == Biome::Mountains {
                            STONE
                        } else if biome == Biome::Mushroom {
                            MYCELIUM
                        } else if clay {
                            CLAY
                        } else if sandy {
                            SAND
                        } else {
                            GRASS_BLOCK
                        }
                    } else if y >= h - 3 {
                        if biome == Biome::Mountains {
                            STONE
                        } else if biome == Biome::Mushroom {
                            DIRT
                        } else if clay {
                            CLAY
                        } else if sandy {
                            SAND
                        } else {
                            DIRT
                        }
                    } else {
                        let b = self.stone_or_ore(x, y, z);
                        if b == STONE && y >= 3 && y <= 10 && self.lava_pocket(x, y, z) {
                            lava_id(0)
                        } else {
                            b
                        }
                    };
                    if block != AIR {
                        ch[Self::local_index(lx, y as usize, lz)] = block;
                    }
                }
            }
        }

        // 2) Cuevas: tallan piedra, grava y menas (no lava/agua/bedrock).
        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let x = bx + lx as i32;
                let z = bz + lz as i32;
                let h = lh[lz][lx];
                if h <= 7 {
                    continue;
                }
                for y in 3..=(h - 4) {
                    if cave_carve(seed, x, y, z, h) {
                        let li = Self::local_index(lx, y as usize, lz);
                        let b = ch[li];
                        if b == STONE || b == GRAVEL || crate::blocks::is_ore(b) {
                            ch[li] = AIR;
                        }
                    }
                }
            }
        }

        // 3) Vegetación determinista (mismas fórmulas hash que el mundo
        // inicial, confinada al chunk; los árboles se plantan con margen 2
        // para que la copa quepa entera y no queden medios árboles).
        for lz in 2..(CHUNK_SIZE as i32 - 2) {
            for lx in 2..(CHUNK_SIZE as i32 - 2) {
                let x = bx + lx;
                let z = bz + lz;
                let density = self.biome_at(x, z).tree_density();
                if density > 0.0 && hash2_f(x, z, seed ^ 0x7ee5) < density {
                    let h = lh[lz as usize][lx as usize];
                    if h > 4
                        && h + 8 < WORLD_HEIGHT as i32
                        && chunk_local_get(&ch, lx, h, lz) == GRASS_BLOCK
                    {
                        let trunk_h = 4 + (hash2(x, z, seed ^ 0x710e) % 3) as i32;
                        let top = h + trunk_h;
                        for y in (top - 2)..=(top + 1) {
                            let r: i32 = if y >= top { 1 } else { 2 };
                            for dx in -r..=r {
                                for dz in -r..=r {
                                    if r == 2 && dx.abs() == 2 && dz.abs() == 2
                                        && hash3(x + dx, y, z + dz, seed ^ 0xea7) % 2 == 0
                                    {
                                        continue;
                                    }
                                    let tx = lx + dx;
                                    let tz = lz + dz;
                                    if chunk_local_get(&ch, tx, y, tz) == AIR {
                                        chunk_local_set(&mut ch, tx, y, tz, OAK_LEAVES);
                                    }
                                }
                            }
                        }
                        for y in (h + 1)..=top {
                            chunk_local_set(&mut ch, lx, y, lz, OAK_LOG);
                        }
                    }
                }
            }
        }
        let mut variants: Vec<((i32, i32, i32), u8)> = Vec::new();
        for lz in 0..CHUNK_SIZE as i32 {
            for lx in 0..CHUNK_SIZE as i32 {
                let x = bx + lx;
                let z = bz + lz;
                let h = lh[lz as usize][lx as usize];
                if h <= 4 || h + 3 >= WORLD_HEIGHT as i32 {
                    continue;
                }
                let biome = self.biome_at(x, z);
                let surface = chunk_local_get(&ch, lx, h, lz);
                let above = chunk_local_get(&ch, lx, h + 1, lz);
                // Setas bajo copas (solo sobre hierba / biomas con hierba).
                if biome.grassy() && surface == GRASS_BLOCK && above == AIR {
                    let shaded = (h + 2..=(h + 9))
                        .any(|y| chunk_local_get(&ch, lx, y, lz) == OAK_LEAVES);
                    if shaded {
                        let shroom_p = if biome == Biome::Swamp { 0.35 } else { 0.08 };
                        if hash2_f(x, z, seed ^ 0x16c3) < shroom_p {
                            let brown = hash3(x, z, 0, seed ^ 0x16c4) % 10 < 7;
                            let id = if brown { MUSHROOM_BROWN } else { MUSHROOM_RED };
                            chunk_local_set(&mut ch, lx, h + 1, lz, id);
                        }
                    } else if hash2_f(x, z, seed ^ 0x18a1) < 0.15 {
                        chunk_local_set(&mut ch, lx, h + 1, lz, TALL_GRASS);
                    } else if hash2_f(x, z, seed ^ 0x19a1) < 0.04 {
                        let id = if hash3(x, h + 1, z, seed ^ 0x19a2) % 2 == 0 {
                            ROSE
                        } else {
                            DANDELION
                        };
                        chunk_local_set(&mut ch, lx, h + 1, lz, id);
                    } else if hash3(x, h + 1, z, seed ^ 0x19a3) % 250 == 0 {
                        chunk_local_set(&mut ch, lx, h + 1, lz, PUMPKIN);
                        let v = (hash3(x, h + 1, z, seed ^ 0x19a4) % 4) as u8;
                        variants.push(((x, h + 1, z), v));
                    }
                    // Parche de melón 2×2 (si cabe en el chunk y está libre).
                    let melon_p = if biome == Biome::Swamp { 1.0 / 120.0 } else { 1.0 / 250.0 };
                    if lx + 1 < CHUNK_SIZE as i32
                        && lz + 1 < CHUNK_SIZE as i32
                        && hash2_f(x, z, seed ^ 0x16c5) < melon_p
                    {
                        let ok = (0..2i32).all(|dx| {
                            (0..2i32).all(|dz| {
                                chunk_local_get(&ch, lx + dx, h, lz + dz) == GRASS_BLOCK
                                    && chunk_local_get(&ch, lx + dx, h + 1, lz + dz) == AIR
                            })
                        });
                        if ok {
                            for dx in 0..2i32 {
                                for dz in 0..2i32 {
                                    chunk_local_set(&mut ch, lx + dx, h + 1, lz + dz, MELON);
                                }
                            }
                        }
                    }
                }
                // Cactus sobre arena con aire en las 4 vecindades.
                if surface == SAND && above == AIR
                    && hash2_f(x, z, seed ^ 0x22a1) < 1.0 / 12.0
                {
                    let max_h = 1 + (hash3(x, h + 1, z, seed ^ 0x22a2) % 3) as i32;
                    for dy in 1..=max_h {
                        let y = h + dy;
                        let clear = chunk_local_get(&ch, lx + 1, y, lz) == AIR
                            && chunk_local_get(&ch, lx - 1, y, lz) == AIR
                            && chunk_local_get(&ch, lx, y, lz + 1) == AIR
                            && chunk_local_get(&ch, lx, y, lz - 1) == AIR;
                        if !clear {
                            break;
                        }
                        chunk_local_set(&mut ch, lx, y, lz, CACTUS);
                    }
                }
                // Capa de nieve en bioma nevado (después de las plantas).
                if biome == Biome::Snowy
                    && surface == GRASS_BLOCK
                    && chunk_local_get(&ch, lx, h + 1, lz) == AIR
                {
                    chunk_local_set(&mut ch, lx, h + 1, lz, SNOW_LAYER);
                }
            }
        }

        // Fase 23 (wiki Mushroom biome / Huge_Mushroom): hongo gigante
        // determinista en el chunk dinámico (misma rejilla que
        // `plant_giant_mushrooms`: raíz local en (8,8), radio máx. 3, así
        // que nunca cruza el borde del chunk). La condición usa las
        // MISMAS coordenadas globales y hashes que el mundo inicial.
        {
            let lx = 8usize;
            let lz = 8usize;
            let gx = bx + lx as i32;
            let gz = bz + lz as i32;
            let h = lh[lz][lx];
            if self.biome_at(gx, gz) == Biome::Mushroom
                && h > 4
                && h + 8 < WORLD_HEIGHT as i32
                && chunk_local_get(&ch, lx as i32, h, lz as i32) == MYCELIUM
                && (hash2(gx, gz, seed ^ 0x3303) % 100) as f32 / 100.0 <= 0.55
            {
                let brown = hash3(gx, h + 1, gz, seed ^ 0x3304) % 2 == 0;
                let cap = if brown { MUSHROOM_BROWN_CAP } else { MUSHROOM_RED_CAP };
                if brown {
                    for dy in 1..=4 {
                        chunk_local_set(&mut ch, lx as i32, h + 1 + dy, lz as i32, MUSHROOM_STALK);
                    }
                    for dx in -3i32..=3 {
                        for dz in -3i32..=3 {
                            if dx.abs() == 3 && dz.abs() == 3 {
                                continue;
                            }
                            let tx = lx as i32 + dx;
                            let tz = lz as i32 + dz;
                            if chunk_local_get(&ch, tx, h + 6, tz) == AIR {
                                chunk_local_set(&mut ch, tx, h + 6, tz, cap);
                            }
                        }
                    }
                } else {
                    for dy in 1..=2 {
                        chunk_local_set(&mut ch, lx as i32, h + 1 + dy, lz as i32, MUSHROOM_STALK);
                    }
                    for dx in -2..=2 {
                        for dz in -2..=2 {
                            let tx = lx as i32 + dx;
                            let tz = lz as i32 + dz;
                            if chunk_local_get(&ch, tx, h + 4, tz) == AIR {
                                chunk_local_set(&mut ch, tx, h + 4, tz, cap);
                            }
                        }
                    }
                    for dx in -1..=1 {
                        for dz in -1..=1 {
                            let tx = lx as i32 + dx;
                            let tz = lz as i32 + dz;
                            if chunk_local_get(&ch, tx, h + 5, tz) == AIR {
                                chunk_local_set(&mut ch, tx, h + 5, tz, cap);
                            }
                        }
                    }
                    for &(dx, dz) in &[(0i32, 0i32), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let tx = lx as i32 + dx;
                        let tz = lz as i32 + dz;
                        if chunk_local_get(&ch, tx, h + 6, tz) == AIR {
                            chunk_local_set(&mut ch, tx, h + 6, tz, cap);
                        }
                    }
                }
            }
        }
        let heights = {
            let mut hv = Vec::with_capacity(CHUNK_SIZE * CHUNK_SIZE);
            for lz in 0..CHUNK_SIZE {
                for lx in 0..CHUNK_SIZE {
                    hv.push(((bx + lx as i32, bz + lz as i32), lh[lz][lx]));
                }
            }
            hv
        };
        (ch, heights, variants)
    }

    /// Fase 23 (wiki TNT): enciende un bloque de TNT (ya retirado del
    /// mundo por el llamador) añadiendo una entidad primed con su mecha.
    pub fn prime_tnt(&mut self, x: f32, y: f32, z: f32, fuse: u32) {
        self.primed_tnt.push(PrimedTnt {
            x,
            y,
            z,
            vx: 0.02,
            vy: 0.2,
            vz: 0.0,
            fuse,
        });
    }

    /// Fase 23 (wiki Falling sand/gravel): avanza un tick a 20 Hz los
    /// bloques de arena/grava pendientes. Si el soporte de una celda
    /// deja de ser sólido, la arena/grava se convierte en entidad que
    /// cae una celda por tick y al aterrizar vuelve a colocarse.
    pub fn tick_falling(&mut self) {
        let checks = std::mem::take(&mut self.fall_checks);
        for (x, y, z) in checks {
            if y <= 0 || y >= WORLD_HEIGHT as i32 {
                continue;
            }
            let id = self.get(x, y, z);
            if id != SAND && id != GRAVEL {
                continue;
            }
            let below = self.get(x, y - 1, z);
            if is_solid(below) {
                continue;
            }
            // La celda de abajo es aire/fluido/planta: empieza a caer.
            self.set(x, y, z, AIR);
            self.falling_blocks.push(FallingBlock { x, y, z, block: id });
        }
        if self.falling_blocks.is_empty() {
            return;
        }
        let old = std::mem::take(&mut self.falling_blocks);
        let mut still = Vec::new();
        for mut fb in old {
            let ny = fb.y - 1;
            let landed = ny <= 0 || is_solid(self.get(fb.x, ny, fb.z));
            if landed {
                let cur = self.get(fb.x, fb.y, fb.z);
                if cur == AIR || is_fluid(cur) || !is_solid(cur) {
                    self.set(fb.x, fb.y, fb.z, fb.block);
                }
            } else {
                fb.y = ny;
                still.push(fb);
            }
        }
        self.falling_blocks = still;
    }

    /// Aplica un lote de edits recibidos del servidor (unión a partida):
    /// escritura cruda de todos, un solo relight completo y remallado.
    pub fn apply_network_batch(&mut self, edits: &[(i32, i32, i32, u8)]) {
        let mut extra_light_dirty: std::collections::BTreeSet<(i32, i32)> =
            std::collections::BTreeSet::new();
        for &(x, y, z, block) in edits {
            if y < 0 || y >= WORLD_HEIGHT as i32 {
                continue;
            }
            let (cx, cz) = Self::chunk_coord_of(x, z);
            if self.chunk_index_at_coord(cx, cz).is_some() {
                self.set_raw(x, y, z, block);
                if Self::es_chunk_extra(cx, cz) {
                    extra_light_dirty.insert((cx, cz));
                }
            } else {
                self.pending_overrides
                    .entry((cx, cz))
                    .or_default()
                    .push(((x, y, z), block));
            }
        }
        self.recompute_heights();
        self.relight_full();
        for (cx, cz) in extra_light_dirty {
            let l = self.calc_extra_chunk_light(cx, cz);
            self.extra_light.insert((cx, cz), l);
        }
        self.mark_all_dirty();
    }

    /// Aplica cambios de capa de nieve generados por el clima (solo
    /// transiciones AIR ↔ SNOW_LAYER) sin recalcular luz ni encolarlos
    /// para la red:
    /// - `SNOW_LAYER` es transparente (`opaque=false`), así que añadirla o
    ///   quitarla no modifica la luz de cielo ni la de bloque (el coste de
    ///   `set()` era un relight local de radio 16 por cada celda: miles de
    ///   columnas al empezar a llover/bloquear el hilo).
    /// - El clima se simula localmente en cada cliente (límite documentado
    ///   del multijugador); no debe inundar `net_outbox` con miles de
    ///   ediciones que el servidor rechazaría por alcance.
    /// Marca sucios los chunks afectados (y vecinos en bordes) para que el
    /// remallado pinte la nieve cuando el chunk esté activo.
    pub fn apply_snow_layer_edits(&mut self, edits: &[(i32, i32, i32, u8)]) {
        use crate::blocks::{AIR, SNOW_LAYER};
        for &(x, y, z, block) in edits {
            if y < 0 || y >= WORLD_HEIGHT as i32 || (block != AIR && block != SNOW_LAYER) {
                continue;
            }
            let (cx, cz) = Self::chunk_coord_of(x, z);
            let Some(ci) = self.chunk_index_at_coord(cx, cz) else {
                continue;
            };
            let (lx, lz) = Self::local_xz(x, z);
            let idx = Self::local_index(lx, y as usize, lz);
            let old = self.chunks[ci][idx];
            if old == block
                || !((old == AIR && block == SNOW_LAYER)
                    || (old == SNOW_LAYER && block == AIR))
            {
                continue;
            }
            self.chunks[ci][idx] = block;
            self.variants.remove(&(x, y, z));
            self.mark_dirty_around(ci, lx, lz, cx, cz);
        }
    }

    /// Aplica un cambio de bloque remoto (broadcast del servidor) sin
    /// reenviarlo de vuelta (suprime `net_outbox`). Si el chunk todavía no
    /// existe (edit lejano en un chunk dinámico) queda pendiente hasta que
    /// el generador cree ese chunk.
    pub fn apply_network_block(&mut self, x: i32, y: i32, z: i32, block: u8) {
        if y < 0 || y >= WORLD_HEIGHT as i32 {
            return;
        }
        let (cx, cz) = Self::chunk_coord_of(x, z);
        if self.chunk_index_at_coord(cx, cz).is_none() {
            self.pending_overrides
                .entry((cx, cz))
                .or_default()
                .push(((x, y, z), block));
            return;
        }
        if self.get(x, y, z) == block {
            return;
        }
        self.net_suppress = true;
        self.set(x, y, z, block);
        self.net_suppress = false;
    }

    /// Vacía la cola de cambios locales pendientes de enviar al servidor.
    pub fn drain_net_outbox(&mut self) -> Vec<(i32, i32, i32, u8, u8, u8)> {
        std::mem::take(&mut self.net_outbox)
    }

    /// Genera (si no existe) el chunk (cx, cz) del Overworld, con terreno,
    /// cuevas, minerales, vegetación, altura y luz propias. Los chunks de
    /// la región inicial 0..CHUNKS_X/0..CHUNKS_Z ya existen siempre.
    pub fn generate_chunk_at(&mut self, cx: i32, cz: i32) -> Option<usize> {
        if let Some(i) = self.chunk_index_at_coord(cx, cz) {
            return Some(i);
        }
        if self.dim != Dim::Overworld {
            return None;
        }
        let (chunk, heights, variants) = self.build_extra_chunk(cx, cz);
        let idx = self.chunks.len();
        self.chunks.push(chunk);
        self.dirty.push(true);
        self.chunk_pos.push((cx, cz));
        self.chunk_lookup.insert((cx, cz), idx);
        for ((x, z), h) in heights {
            self.heights_extra.insert((x, z), h);
        }
        for (p, v) in variants {
            self.variants.insert(p, v);
        }
        // Edits remotos pendientes en este chunk (p. ej. una construcción
        // del servidor en una zona aún no visitada por este cliente).
        if let Some(list) = self.pending_overrides.remove(&(cx, cz)) {
            let bx = cx * CHUNK_SIZE as i32;
            let bz = cz * CHUNK_SIZE as i32;
            let mut cols: Vec<(i32, i32)> = Vec::new();
            for ((x, y, z), block) in list {
                if y >= 0 && y < WORLD_HEIGHT as i32 {
                    let (lx, lz) = Self::local_xz(x - bx, z - bz);
                    self.chunks[idx][Self::local_index(lx, y as usize, lz)] = block;
                    let (gx, gz) = (bx + lx as i32, bz + lz as i32);
                    if !cols.contains(&(gx, gz)) {
                        cols.push((gx, gz));
                    }
                }
            }
            for (gx, gz) in cols {
                let (lx, lz) = Self::local_xz(gx - bx, gz - bz);
                let mut h = 0i32;
                for y in (0..WORLD_HEIGHT).rev() {
                    if is_solid(self.chunks[idx][Self::local_index(lx, y, lz)]) {
                        h = y as i32;
                        break;
                    }
                }
                self.heights_extra.insert((gx, gz), h);
            }
        }
        // Los vecinos ya existentes deben remallarse en el borde común.
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            self.mark_chunk_dirty_coord(cx + dx, cz + dz);
        }
        let light = self.calc_extra_chunk_light(cx, cz);
        self.extra_light.insert((cx, cz), light);
        Some(idx)
    }

    /// Generación automática: cuando el jugador se acerca al borde de la
    /// región inicial (o ya está fuera), genera chunks del Overworld a su
    /// alrededor dentro de `view_radius`. Garantiza primero el anillo
    /// inmediato (`immediate_radius`, para no caer en vacío tras un
    /// teletransporte) y luego añade hasta `budget` chunks más por llamada
    /// (los más cercanos primero, orden estable). Devuelve los índices
    /// nuevos.
    pub fn ensure_chunks_near(
        &mut self,
        x: f32,
        z: f32,
        view_radius: i32,
        immediate_radius: i32,
        budget: usize,
    ) -> Vec<usize> {
        const TRIGGER_MARGIN: i32 = 3;
        if self.dim != Dim::Overworld {
            return Vec::new();
        }
        let pcx = (x.floor() as i32).div_euclid(CHUNK_SIZE as i32);
        let pcz = (z.floor() as i32).div_euclid(CHUNK_SIZE as i32);
        let fuera = Self::es_chunk_extra(pcx, pcz);
        let cerca_borde = pcx < TRIGGER_MARGIN
            || pcz < TRIGGER_MARGIN
            || pcx >= CHUNKS_X as i32 - TRIGGER_MARGIN
            || pcz >= CHUNKS_Z as i32 - TRIGGER_MARGIN;
        let ya_dinamico = self.chunks.len() > CHUNKS_X * CHUNKS_Z;
        if !(fuera || cerca_borde || ya_dinamico) {
            return Vec::new();
        }
        let view_radius = view_radius.clamp(1, 16);
        let immediate_radius = immediate_radius.clamp(0, view_radius);
        let mut candidates: Vec<(i32, i32, i32)> = Vec::new();
        for dcx in -view_radius..=view_radius {
            for dcz in -view_radius..=view_radius {
                if dcx * dcx + dcz * dcz > view_radius * view_radius {
                    continue;
                }
                let (cx, cz) = (pcx + dcx, pcz + dcz);
                if Self::es_chunk_extra(cx, cz) && !self.chunk_lookup.contains_key(&(cx, cz)) {
                    candidates.push((dcx * dcx + dcz * dcz, cx, cz));
                }
            }
        }
        if candidates.is_empty() {
            return Vec::new();
        }
        // Primero los más cercanos al jugador (orden estable por cx, cz).
        candidates.sort_by_key(|&(d, cx, cz)| (d, cx, cz));
        let mut hechos: Vec<(i32, i32)> = Vec::new();
        let mut budget_left = budget.max(1);
        // 1) Anillo inmediato obligatorio (prioridad máxima a no caer).
        for &(d, cx, cz) in candidates.iter() {
            let dr = (cx - pcx).abs().max((cz - pcz).abs());
            if dr <= immediate_radius {
                if self.generate_chunk_at(cx, cz).is_some() {
                    hechos.push((cx, cz));
                }
            }
            let _ = d;
        }
        // 2) Resto del presupuesto, en orden de cercanía.
        for &(_d, cx, cz) in candidates.iter() {
            if budget_left == 0 {
                break;
            }
            if hechos.contains(&(cx, cz)) {
                continue;
            }
            if self.generate_chunk_at(cx, cz).is_some() {
                hechos.push((cx, cz));
                budget_left -= 1;
            }
        }
        hechos
            .into_iter()
            .filter_map(|(cx, cz)| self.chunk_lookup.get(&(cx, cz)).copied())
            .collect()
    }

    /// Semilla con la que se generó el terreno.
    #[inline]
    pub fn seed(&self) -> u32 {
        self.seed
    }

    /// Referencia inmutable a los voxels de un chunk (para guardado).
    #[inline]
    pub fn chunk_data(&self, i: usize) -> &[u8; CHUNK_AREA] {
        &self.chunks[i]
    }

    /// Construye un mundo a partir de datos de chunk guardados (sin generar
    /// terreno): recalcula las alturas de superficie y marca todos los
    /// chunks como sucios para que se remallen al dibujar. `chunks` contiene
    /// los 144 chunks de la región inicial; `extras` son los chunks
    /// dinámicos persistidos (coords + voxels) en orden canónico.
    pub fn from_chunks_extended(
        seed: u32,
        mut chunks: Vec<[u8; CHUNK_AREA]>,
        extras: Vec<((i32, i32), [u8; CHUNK_AREA])>,
        dim: Dim,
    ) -> World {
        if chunks.len() < CHUNKS_X * CHUNKS_Z {
            chunks.resize(CHUNKS_X * CHUNKS_Z, [AIR; CHUNK_AREA]);
        }
        // Fase 13A (wiki Fire): el fuego NO persiste entre guardado y
        // carga (su vida vive en `World.fires`, que no se serializa).
        // Se apagan los voxels FIRE guardados sustituyéndolos por aire
        // ANTES de construir el mundo (barrido barato de datos crudos).
        for chunk in chunks.iter_mut() {
            for b in chunk.iter_mut() {
                if *b == crate::blocks::FIRE {
                    *b = crate::blocks::AIR;
                }
            }
        }
        let mut extras_clean: Vec<((i32, i32), [u8; CHUNK_AREA])> = Vec::new();
        for (pos, mut data) in extras {
            if !Self::es_chunk_extra(pos.0, pos.1)
                || chunks.len() + extras_clean.len() >= 144 + 8192
            {
                continue;
            }
            for b in data.iter_mut() {
                if *b == crate::blocks::FIRE {
                    *b = crate::blocks::AIR;
                }
            }
            extras_clean.push((pos, data));
        }
        let mut chunk_pos = base_chunk_positions();
        for ((cx, cz), _) in &extras_clean {
            chunk_pos.push((*cx, *cz));
        }
        let chunk_lookup = chunk_lookup_from_positions(&chunk_pos);
        let total = chunk_pos.len();
        for (_, data) in extras_clean.iter() {
            chunks.push(*data);
        }
        let mut world = World {
            chunks,
            chunk_pos,
            chunk_lookup,
            heights: vec![0; WORLD_SIZE_X * WORLD_SIZE_Z],
            heights_extra: HashMap::new(),
            extra_light: HashMap::new(),
            dirty: vec![true; total],
            seed,
            light: LightData::new(),
            fluid_tick: 0,
            fluid_pending: std::collections::BTreeMap::new(),
            rs: crate::redstone::RedstoneState::new(),
            fluid_rail_drops: Vec::new(),
            fires: std::collections::BTreeMap::new(),
            portal_sweep: false,
            cactus_collapsing: false,
            cactus_pending_drops: Vec::new(),
            support_collapsing: false,
            dim,
            // Fase 14A: los strongholds solo existen en el Overworld
            // (los pone `from_chunks_dim` con `stronghold_layout`); los
            // registros de warts/generadores se RE-ESCANEAN de los
            // voxels cargados (etapa/temporizador se reinician: no
            // persisten, mismo trato que la vida del fuego).
            strongholds: Vec::new(),
            villages: Vec::new(),
            mineshafts: Vec::new(),
            fortresses: Vec::new(),
            warts: std::collections::BTreeMap::new(),
            spawners: std::collections::BTreeMap::new(),
            wart_tick: 0,
            canes: std::collections::BTreeSet::new(),
            cane_tick: 0,
            stems: std::collections::BTreeMap::new(),
            stem_tick: 0,
            mushrooms: std::collections::BTreeSet::new(),
            variants: std::collections::BTreeMap::new(),
            crops: std::collections::BTreeSet::new(),
            farmlands: std::collections::BTreeSet::new(),
            farm_timers: std::collections::BTreeMap::new(),
            farm_steps: std::collections::BTreeMap::new(),
            crop_tick: 0,
            net_client_mode: false,
            net_suppress: false,
            net_outbox: Vec::new(),
            pending_overrides: HashMap::new(),
            primed_tnt: Vec::new(),
            fall_checks: BTreeSet::new(),
            falling_blocks: Vec::new(),
        };
        world.recompute_heights();
        // Alturas de columnas de los chunks dinámicos cargados.
        let extra_pos: Vec<(i32, i32)> = world
            .chunk_pos
            .iter()
            .skip(CHUNKS_X * CHUNKS_Z)
            .copied()
            .collect();
        for (cx, cz) in &extra_pos {
            let bx = *cx * CHUNK_SIZE as i32;
            let bz = *cz * CHUNK_SIZE as i32;
            for lz in 0..CHUNK_SIZE {
                for lx in 0..CHUNK_SIZE {
                    let x = bx + lx as i32;
                    let z = bz + lz as i32;
                    let mut h = 0i32;
                    for y in (0..WORLD_HEIGHT as i32).rev() {
                        if is_solid(world.get(x, y, z)) {
                            h = y;
                            break;
                        }
                    }
                    world.heights_extra.insert((x, z), h);
                }
            }
        }
        // Fase 8: la luz se recalcula completa al cargar el mundo.
        world.relight_full();
        for (cx, cz) in &extra_pos {
            let l = world.calc_extra_chunk_light(*cx, *cz);
            world.extra_light.insert((*cx, *cz), l);
        }
        // Fase 11: los fluidos EN FLUJO guardados siguen fluyendo al
        // cargar (se programan); las fuentes generadas/guardadas son
        // estables y no se programan.
        world.schedule_all_flowing();
        // Fase 12: reconstruir el estado transitorio de la redstone
        // (componentes colocados, botones sueltos, mineral no brillante)
        // y asentar la red.
        crate::redstone::scan_on_load(&mut world);
        // Fase 13D: re-escanear warts y generadores de los voxels.
        world.scan_registries();
        world
    }

    /// Construye un mundo del Overworld a partir de los 144 chunks
    /// iniciales (sin chunks dinámicos). API histórica de tests/carga.
    pub fn from_chunks(seed: u32, chunks: Vec<[u8; CHUNK_AREA]>) -> World {
        Self::from_chunks_extended(seed, chunks, Vec::new(), Dim::Overworld)
    }

    /// Fase 13D: re-registra los warts (etapa 0) y los generadores de
    /// mobs (temporizador determinista inicial) a partir de los voxels
    /// cargados. Los registros en sí NO persisten (etapas/temporizadores
    /// se reinician al cargar — mismo trato que `fires`, documentado),
    /// pero los voxel SÍ: sin este escaneo dejarían de crecer/spawnear.
    fn scan_registries(&mut self) {
        for z in 0..WORLD_SIZE_Z as i32 {
            for x in 0..WORLD_SIZE_X as i32 {
                for y in 0..WORLD_HEIGHT as i32 {
                    let id = self.get(x, y, z);
                    if id == crate::blocks::NETHER_WART {
                        self.warts.entry((x, y, z)).or_insert(0);
                    } else if id == crate::blocks::MONSTER_SPAWNER {
                        let seed = self.seed;
                        self.spawners.entry((x, y, z)).or_insert_with(|| {
                            200 + (wart_roll(seed, x, y, z, 0) * 600.0) as u32
                        });
                    } else if id == crate::blocks::SUGAR_CANE {
                        // Fase 15A: la caña guardada vuelve a registrar
                        // su celda para que siga creciendo al cargar.
                        self.canes.insert((x, y, z));
                    } else if id == crate::blocks::MELON_STEM
                        || id == crate::blocks::PUMPKIN_STEM
                    {
                        // Fase 16C: los tallos guardados vuelven a etapa
                        // JOVEN (mismo trato que warts: etapas no
                        // persisten). En la práctica los tallos maduran
                        // en ~10 s, así que recargarlos jóvenes solo
                        // retrasa un poco la próxima cosecha. Fase 19:
                        // el tallo de calabaza recibe el mismo trato.
                        self.stems.entry((x, y, z)).or_insert(0);
                    } else if id == crate::blocks::MUSHROOM_BROWN
                        || id == crate::blocks::MUSHROOM_RED
                    {
                        // Fase 16C: las setas guardadas vuelven al
                        // registro de "pop" SOLO si están realmente a
                        // oscuras (luz final ≤ 12 con el cielo interno
                        // de mediodía — el peor caso del ciclo
                        // día/noche). Las setas de worldgen bajo copas
                        // reciben 13-14 por el derrama horizontal de la
                        // luz de cielo y NO se registran (estables;
                        // desviación documentada, ROADMAP 16C §3/§4).
                        // Las setas del jugador en lugares oscuros sí
                        // se registran y pops si se ilumina (wiki
                        // Mushroom_2011).
                        if self.get(x, y - 1, z) != MYCELIUM
                            && self.light_at(x, y, z, 15) <= 12
                        {
                            self.mushrooms.insert((x, y, z));
                        }
                    } else if crate::blocks::is_wheat_crop(id) {
                        // Fase 18A: los cultivos guardados vuelven al
                        // registro del reloj de 20 Hz — la etapa ya
                        // viaja en el ID del bloque (voxels crudos,
                        // SÍ persiste; solo el registro es runtime).
                        self.crops.insert((x, y, z));
                    } else if crate::blocks::is_farmland(id) {
                        // Fase 18A: la farmland guardada vuelve al
                        // registro (hidratación/decaimiento). Los
                        // temporizadores runtime se reinician al cargar
                        // (documentado, inocuo — ROADMAP 18A §3.4).
                        self.farmlands.insert((x, y, z));
                    }
                }
            }
        }
    }

    /// Fase 13C/14A: igual que [`World::from_chunks`] pero indicando a
    /// qué dimensión pertenecen los datos (save.rs v13 guarda los
    /// chunks de las TRES dimensiones). Los legacy no traían End (v12 y
    /// anteriores) ni Nether (v11 y anteriores): el cargador genera uno
    /// nuevo determinista con [`World::new_nether`] / [`World::new_end`].
    pub fn from_chunks_dim(seed: u32, chunks: Vec<[u8; CHUNK_AREA]>, dim: Dim) -> World {
        Self::from_chunks_dim_extended(seed, chunks, Vec::new(), dim)
    }

    /// Como [`World::from_chunks_dim`] aceptando además los chunks
    /// dinámicos persistidos de esa dimensión.
    pub fn from_chunks_dim_extended(
        seed: u32,
        chunks: Vec<[u8; CHUNK_AREA]>,
        extras: Vec<((i32, i32), [u8; CHUNK_AREA])>,
        dim: Dim,
    ) -> World {
        let mut world = Self::from_chunks_extended(seed, chunks, extras, dim);
        // Fase 13D/14A: las cajas de las fortalezas y los centros de los
        // strongholds se RECALCULAN de la semilla (deterministas; no
        // persisten).
        match dim {
            Dim::Nether => world.fortresses = fortress_layout(seed),
            Dim::Overworld => {
                world.strongholds = stronghold_layout(seed);
                world.villages = village_sites(seed);
                world.mineshafts = mineshaft_sites(seed);
            }
            Dim::End => {}
        }
        world
    }

    /// Fase 11 (flujos): programa todas las celdas fluidas en flujo
    /// (nivel >= 1) del mundo para que sigan simulando. Solo al cargar
    /// una partida: recorrer 192×192×WORLD_HEIGHT voxels una vez (~ms).
    pub fn schedule_all_flowing(&mut self) {
        for z in 0..WORLD_SIZE_Z as i32 {
            for x in 0..WORLD_SIZE_X as i32 {
                for y in 0..WORLD_HEIGHT as i32 {
                    let id = self.get(x, y, z);
                    if is_fluid(id) && fluid_level(id) >= 1 {
                        crate::fluids::schedule(self, x, y, z);
                    }
                }
            }
        }
    }

    /// Fase 11 (flujos): avanza un tick de juego de la simulación de
    /// fluidos y procesa las celdas pendientes que ya están listas
    /// (delega en [`crate::fluids::tick`]).
    pub fn tick_fluids(&mut self) {
        crate::fluids::tick(self);
    }

    /// Recalcula `heights`: el Y del bloque sólido más alto de cada columna.
    fn recompute_heights(&mut self) {
        for z in 0..WORLD_SIZE_Z {
            for x in 0..WORLD_SIZE_X {
                let mut h = 0i32;
                for y in (0..WORLD_HEIGHT).rev() {
                    if is_solid(self.get(x as i32, y as i32, z as i32)) {
                        h = y as i32;
                        break;
                    }
                }
                self.heights[x + z * WORLD_SIZE_X] = h;
            }
        }
    }

    /// Indica si el chunk `i` está sucio.
    #[inline]
    pub fn is_dirty(&self, i: usize) -> bool {
        self.dirty.get(i).copied().unwrap_or(false)
    }

    /// Limpia el flag de sucio del chunk `i`.
    pub fn clear_dirty(&mut self, i: usize) {
        if i < self.dirty.len() {
            self.dirty[i] = false;
        }
    }

    /// Nº total de chunks.
    #[inline]
    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    /// Coordenadas de chunk (cx, cz) a partir del índice lineal (pueden
    /// ser negativas o >= CHUNKS en chunks dinámicos).
    #[inline]
    pub fn chunk_coords(&self, i: usize) -> (i32, i32) {
        self.chunk_pos
            .get(i)
            .copied()
            .unwrap_or((0, 0))
    }

    /// Lista completa de coordenadas de chunk en el orden de índices.
    #[inline]
    pub fn chunk_positions(&self) -> &[(i32, i32)] {
        &self.chunk_pos
    }

    /// Altura de superficie (Y del bloque sólido más alto) en la columna
    /// (x,z). Acepta coords i32 (incluidas negativas) para los chunks
    /// dinámicos; `height_at` (usize) se conserva para la API histórica.
    #[inline]
    pub fn height_at_i32(&self, x: i32, z: i32) -> i32 {
        if x >= 0 && z >= 0 && (x as usize) < WORLD_SIZE_X && (z as usize) < WORLD_SIZE_Z {
            self.heights[x as usize + z as usize * WORLD_SIZE_X]
        } else {
            self.heights_extra
                .get(&(x, z))
                .copied()
                .unwrap_or_else(|| self.terrain_height(x, z))
        }
    }

    /// Altura de superficie (Y del bloque sólido más alto) en la columna (x,z).
    #[inline]
    pub fn height_at(&self, x: usize, z: usize) -> i32 {
        if x < WORLD_SIZE_X && z < WORLD_SIZE_Z {
            self.heights[x + z * WORLD_SIZE_X]
        } else if x <= i32::MAX as usize && z <= i32::MAX as usize {
            self.heights_extra.get(&(x as i32, z as i32)).copied().unwrap_or(0)
        } else {
            0
        }
    }

    /// Altura de terreno para una columna global usando fBm.
    fn terrain_height(&self, x: i32, z: i32) -> i32 {
        let nx = x as f32 * 0.02;
        let nz = z as f32 * 0.02;
        let n = fbm_2d(nx, nz, self.seed, 4, 0.5); // [0,1)
        let hills = (n - 0.5) * 2.0; // [-1,1)
        let h = BASE_HEIGHT + hills * HILL_AMP;
        let hi = h as i32;
        hi.clamp(4, WORLD_HEIGHT as i32 - 8)
    }

    /// Mejora 5: bioma determinista de la columna (x,z).
    #[inline]
    pub fn biome_at(&self, x: i32, z: i32) -> Biome {
        biome::biome_at(self.seed, x, z)
    }

    /// ¿Esta columna es de arena (desierto o playa/parche antiguo)?
    fn is_sandy(&self, x: i32, z: i32) -> bool {
        match self.biome_at(x, z) {
            Biome::Desert => true,
            Biome::Snowy | Biome::Mountains | Biome::Mushroom => false,
            _ => {
                let n = fbm_2d(x as f32 * 0.015, z as f32 * 0.015, self.seed ^ 0x5eed, 2, 0.5);
                n > 0.63
            }
        }
    }

    /// ¿Bolsa de magma en (x,y,z)? (Fase 11; wiki Lava: "Molten rock
    /// primarily occurs as magma in large pools deep underground, on
    /// levels 1 through 10"). Ruido 3D de baja frecuencia: las bolsas son
    /// blobys y raras, selladas bajo la superficie (el mundo no tiene cuevas).
    fn lava_pocket(&self, x: i32, y: i32, z: i32) -> bool {
        let n = value_noise_3d(
            x as f32 * 0.09,
            y as f32 * 0.13,
            z as f32 * 0.09,
            self.seed ^ 0x1A0E,
        );
        n > 0.80
    }

    /// Rellena un bloque de piedra con la probabilidad de ser un mineral o
    /// grava en vetas (ruido de valor 3D de baja frecuencia).
    fn stone_or_ore(&self, x: i32, y: i32, z: i32) -> u8 {
        let r = hash3_f(x, y, z, self.seed ^ 0x0be);
        if y <= 16 && r < 0.012 {
            DIAMOND_ORE
        } else if y <= 16 && r < 0.022 {
            // Fase 12 (wiki Redstone Ore): "Below row 14, it can be found
            // in 1.025% of stone" — veta del ~1% en las 16 capas
            // profundas (entre el diamante y el hierro).
            REDSTONE_ORE
        } else if y <= 40 && r < 0.022 {
            IRON_ORE
        } else if y <= 31 && r < 0.030 {
            // Fase 12B (wiki Gold Ore): "It only appears in the bottom 32
            // layers of the map" (un mundo de 256 en 1.0; la franja
            // profunda de este clon son las capas ≤ 31) y
            // es más raro que el hierro: 0.8% adicional (toma del resto
            // del carbón profundo).
            GOLD_ORE
        } else if r < 0.035 {
            COAL_ORE
        } else if y <= 24 && r < 0.0482 {
            // Fase 15A (wiki Lapis Lazuli Ore 2011: veta profunda). Se
            // comprueba DESPUÉS del carbón (r >= 0.035) para no alterar
            // las vetas existentes (decisión ROADMAP 15A): ~1.3% de la
            // piedra bajo la capa 24.
            LAPIS_ORE
        } else {
            // Vetas de grava: donde el ruido 3D supera el umbral.
            let g = value_noise_3d(
                x as f32 * 0.08,
                y as f32 * 0.08,
                z as f32 * 0.08,
                self.seed ^ 0x9a7,
            );
            if g > 0.84 && y > 3 {
                GRAVEL
            } else {
                STONE
            }
        }
    }

    fn generate_terrain(&mut self) {
        for z in 0..WORLD_SIZE_Z as i32 {
            for x in 0..WORLD_SIZE_X as i32 {
                let h = self.terrain_height(x, z);
                self.heights[x as usize + z as usize * WORLD_SIZE_X] = h;
                // Fase 11 (wiki Water): bajo el nivel del mar el terreno se
                // inunda (océanos) y la franja costera es playa de arena.
                let underwater = h < SEA_LEVEL;
                let b = self.biome_at(x, z);
                let sandy = self.is_sandy(x, z) || h <= SEA_LEVEL + 1;
                // Fase 23: parches de arcilla en fondos/Orillas de agua
                // (wiki Clay: "near water bodies" / "ocean floor").
                let clay = (underwater || h <= SEA_LEVEL + 1)
                    && value_noise_2d(x as f32 * 0.11, z as f32 * 0.11, self.seed ^ 0xc1a7)
                        > 0.72;

                for y in 0..WORLD_HEIGHT as i32 {
                    let block = if y == 0 {
                        BEDROCK
                    } else if y <= 2 && hash2_f(x, z, self.seed ^ 0xbed) < 0.5 {
                        BEDROCK
                    } else if underwater && y > h && y <= SEA_LEVEL {
                        // Fase 23 (wiki Ice): en biomas nevados la
                        // superficie del agua se hiela.
                        if y == SEA_LEVEL && b == Biome::Snowy {
                            ICE
                        } else {
                            // Agua del océano: FUENTE (nivel 0). Las fuentes son
                            // estables y nunca se actualizan solas (wiki Fluid:
                            // "Still Water never updates"), así que los océanos
                            // generados no necesitan programar nada.
                            water_id(0)
                        }
                    } else if y > h {
                        AIR
                    } else if y == h {
                        // capa superior (mejora 5: los biomas cambian la
                        // capa superficial; el relieve y el spawn clásico
                        // se conservan).
                        if b == Biome::Mountains {
                            STONE
                        } else if b == Biome::Mushroom {
                            MYCELIUM
                        } else if clay {
                            CLAY
                        } else if sandy {
                            SAND
                        } else {
                            GRASS_BLOCK
                        }
                    } else if y >= h - 3 {
                        // debajo de la superficie
                        if b == Biome::Mountains {
                            STONE
                        } else if b == Biome::Mushroom {
                            DIRT
                        } else if clay {
                            CLAY
                        } else if sandy {
                            SAND
                        } else {
                            DIRT
                        }
                    } else {
                        let b = self.stone_or_ore(x, y, z);
                        // Fase 11 (wiki Lava): magma subterráneo en los
                        // niveles 1..=10 (solo donde habría piedra).
                        if b == STONE && y >= 3 && y <= 10 && self.lava_pocket(x, y, z) {
                            lava_id(0)
                        } else {
                            b
                        }
                    };

                    if block != AIR {
                        let cx = (x as usize) / CHUNK_SIZE;
                        let cz = (z as usize) / CHUNK_SIZE;
                        let lx = x as usize % CHUNK_SIZE;
                        let lz = z as usize % CHUNK_SIZE;
                        let ci = Self::chunk_index(cx, cz);
                        self.chunks[ci][Self::local_index(lx, y as usize, lz)] = block;
                    }
                }
            }
        }
        // Mejora 5: cuevas subterráneas (tras llenar el terreno;
        // sustituyen piedra, grava y MENAS por aire y respetan la
        // costra superficial, lava, agua y bedrock).
        self.carve_caves();
    }

    /// Mejora 5: talla las cuevas del Overworld (función pura
    /// [`cave_carve`]). Dentro del volumen de la cueva se llevan por
    /// delante piedra, grava y TODAS las menas (antes las menas quedaban
    /// flotando en los huecos). No toca lava, agua, bedrock ni la costra
    /// superficial.
    fn carve_caves(&mut self) {
        let seed = self.seed;
        for z in 0..WORLD_SIZE_Z as i32 {
            for x in 0..WORLD_SIZE_X as i32 {
                let h = self.heights[x as usize + z as usize * WORLD_SIZE_X];
                if h <= 7 {
                    continue;
                }
                for y in 3..=(h - 4) {
                    if !cave_carve(seed, x, y, z, h) {
                        continue;
                    }
                    let b = self.get(x, y, z);
                    if b == STONE || b == GRAVEL || crate::blocks::is_ore(b) {
                        self.set_raw(x, y, z, AIR);
                    }
                }
            }
        }
    }

    /// Fase 13C: generación del terreno del NETHER (wiki The Nether §
    /// Terrain and Characteristics + § Generation):
    /// - "Under the Lava ocean, there is a layer of Netherrack and
    ///   Bedrock on the very bottom. Similarly, the very top of the
    ///   Nether is Bedrock." -> bedrock en y=0 (parcial y=1..2, igual
    ///   patrón que el Overworld) y en el techo y=WORLD_HEIGHT-1
    ///   (parcial en la capa anterior).
    /// - "The Nether's terrain is largely composed of Netherrack, which
    ///   is arranged into large, smooth outcroppings and niches; it is
    ///   basically a huge cave." -> ruido 3D de baja frecuencia con
    ///   sesgo vertical: masa densa abajo (lecho del océano de lava) y
    ///   cerca del techo, banda cuevable en medio.
    /// - "Lava forms an ocean lower in the Nether" -> las celdas de aire
    ///   con y <= [`NETHER_LAVA_LEVEL`] se rellenan con lava FUENTE.
    /// - "There are patches of Gravel and Soul Sand" (la arena de almas,
    ///   "usually near large bodies of lava in deposits similar to
    ///   gravel deposits") -> parches de ruido bajos.
    /// - "clusters of Glowstone ... It generates on the undersides of
    ///   Netherrack, commonly near lava" -> glowstone en netherrack
    ///   expuesta al aire.
    /// - "Small tunnels form in the Netherrack, which contain no ores or
    ///   hidden Caverns" -> NO se generan minerales.
    /// - "There is no natural way to place Grass or Water in the Nether"
    ///   -> sin hierba, sin agua, sin árboles.
    fn generate_nether_terrain(&mut self) {
        let s = self.seed;
        let top = WORLD_HEIGHT as i32 - 1;
        // Pase 1: lecho de bedrock + masa de netherrack cuevable.
        for z in 0..WORLD_SIZE_Z as i32 {
            for x in 0..WORLD_SIZE_X as i32 {
                for y in 0..WORLD_HEIGHT as i32 {
                    let block = if y == 0 {
                        BEDROCK
                    } else if y <= 2 && hash2_f(x, z, s ^ 0xbed) < 0.5 {
                        BEDROCK
                    } else if y == top {
                        BEDROCK // "the very top of the Nether is Bedrock"
                    } else if y == top - 1 && hash2_f(x, z, s ^ 0xc0de) < 0.6 {
                        BEDROCK
                    } else {
                        let n = value_noise_3d(
                            x as f32 * 0.048,
                            y as f32 * 0.06,
                            z as f32 * 0.048,
                            s ^ 0xcafe,
                        );
                        // Sesgo vertical: más netherrack cerca del suelo
                        // (lecho del océano) y del techo.
                        let bias = if y <= 14 {
                            0.10
                        } else if y >= 56 {
                            0.08
                        } else {
                            0.0
                        };
                        if n + bias > 0.55 {
                            NETHERRACK
                        } else {
                            AIR
                        }
                    };
                    if block != AIR {
                        let cx = (x as usize) / CHUNK_SIZE;
                        let cz = (z as usize) / CHUNK_SIZE;
                        let lx = x as usize % CHUNK_SIZE;
                        let lz = z as usize % CHUNK_SIZE;
                        let ci = Self::chunk_index(cx, cz);
                        self.chunks[ci][Self::local_index(lx, y as usize, lz)] = block;
                    }
                }
            }
        }
        // Pase 2: el océano de lava — todo aire por debajo del nivel.
        for z in 0..WORLD_SIZE_Z as i32 {
            for x in 0..WORLD_SIZE_X as i32 {
                for y in 1..=NETHER_LAVA_LEVEL {
                    if self.get(x, y, z) == AIR {
                        self.set_raw(x, y, z, lava_id(0));
                    }
                }
            }
        }
        // Pase 3: parches de grava y arena de almas (sustituyen
        // netherrack; la arena de almas vive más baja, "near large
        // bodies of lava").
        for z in 0..WORLD_SIZE_Z as i32 {
            for x in 0..WORLD_SIZE_X as i32 {
                for y in 1..top {
                    if self.get(x, y, z) != NETHERRACK {
                        continue;
                    }
                    let g = value_noise_3d(
                        x as f32 * 0.08,
                        y as f32 * 0.08,
                        z as f32 * 0.08,
                        s ^ 0x9a7,
                    );
                    if g > 0.84 && y <= 34 {
                        self.set_raw(x, y, z, GRAVEL);
                        continue;
                    }
                    let ss = value_noise_3d(
                        x as f32 * 0.07,
                        y as f32 * 0.07,
                        z as f32 * 0.07,
                        s ^ 0x5001,
                    );
                    if ss > 0.845 && y <= 26 {
                        self.set_raw(x, y, z, SOUL_SAND);
                    }
                }
            }
        }
        // Pase 4: racimos de glowstone en netherrack EXPUESTA al aire
        // ("undersides of Netherrack, commonly near lava"; los
        // "clusters ... either very high, or at almost ground level"
        // salen de la propia cueva). Necesita vecindad -> segundo pase.
        for z in 0..WORLD_SIZE_Z as i32 {
            for x in 0..WORLD_SIZE_X as i32 {
                for y in 1..top {
                    if self.get(x, y, z) != NETHERRACK {
                        continue;
                    }
                    let exposed = self.get(x, y - 1, z) == AIR
                        || self.get(x - 1, y, z) == AIR
                        || self.get(x + 1, y, z) == AIR
                        || self.get(x, y, z - 1) == AIR
                        || self.get(x, y, z + 1) == AIR;
                    if !exposed {
                        continue;
                    }
                    let gl = value_noise_3d(
                        x as f32 * 0.13,
                        y as f32 * 0.13,
                        z as f32 * 0.13,
                        s ^ 0x9e05,
                    );
                    if gl > 0.76 {
                        self.set_raw(x, y, z, GLOWSTONE);
                    }
                }
            }
        }
        // Pase 4b (Fase 13D): parches de fuego NATURAL sobre
        // netherrack expuesta al aire ("patches of Gravel and Soul
        // Sand, as well as clusters of Glowstone, patches of
        // Mushrooms and natural Fires", wiki The Nether — los
        // hongos no existen en este motor). El fuego sobre
        // netherrack ARDE PARA SIEMPRE (wiki Fire: "The only block
        // that burns forever is netherrack"), así que la vida
        // registrada es la determinista estándar. set_raw + registro
        // manual (patrón de warts/spawners): la luz se recalcula una
        // vez al final.
        for z in 1..WORLD_SIZE_Z as i32 - 1 {
            for x in 1..WORLD_SIZE_X as i32 - 1 {
                for y in 1..top - 2 {
                    if self.get(x, y, z) != NETHERRACK || self.get(x, y + 1, z) != AIR {
                        continue;
                    }
                    let f = value_noise_3d(
                        x as f32 * 0.09,
                        y as f32 * 0.09,
                        z as f32 * 0.09,
                        s ^ 0xfe1e,
                    );
                    if f > 0.86 {
                        self.set_raw(x, y + 1, z, FIRE);
                        self.fires
                            .insert((x, y + 1, z), crate::fire::initial_life(x, y + 1, z));
                    }
                }
            }
        }
        // Pase 5 (Fase 13D, wiki Nether Fortress): construye las
        // fortalezas planificadas por [`fortress_plan`] (corredores de
        // 3 bloques de paso, habitaciones, pilares) y llena los
        // registros `warts`/`spawners`.
        self.build_fortresses();
    }

    /// Pase 5 (Fase 13D): construye TODAS las fortalezas de la semilla.
    /// Recalcula el plan de cada celda 48×48 (determinista, coincide
    /// con [`fortress_layout`]) y levanta corredores, habitaciones y
    /// pilares. Los registros `warts`/`spawners` se llenan a mano
    /// porque [`set_raw`] no sincroniza (igual que el resto de la
    /// generación).
    fn build_fortresses(&mut self) {
        let seed = self.seed;
        let cells = (WORLD_SIZE_X as i32) / 48;
        for cz in 0..cells {
            for cx in 0..cells {
                let Some(plan) = fortress_plan(seed, cx, cz) else {
                    continue;
                };
                // (1) Vacar interiores + ventanas de TODOS los
                // corredores PRIMERO: así las paredes de una rama que
                // atraviesan el corredor principal quedan como
                // abertura natural (wiki: los corredores se
                // conectan).
                for seg in [plan.main].into_iter().chain(plan.branches.iter().copied()) {
                    self.carve_segment(seg);
                }
                // (2) Estructura (suelos, techos, paredes, ventanas
                // con verja, pilares de apoyo).
                for seg in [plan.main].into_iter().chain(plan.branches.iter().copied()) {
                    self.build_segment(seg);
                }
                // (3) Habitaciones + sus registros.
                for (rx, ry, rz, cls) in plan.rooms.iter().copied() {
                    self.build_room(rx, ry, rz, cls, &plan);
                }
            }
        }
        // Coherencia voxel/registro (red de seguridad): el plan confine
        // cada complejidad a su celda, pero si dos habitaciones llegaran
        // a pisarse, la última construcción ganaría el voxel. Se purgan
        // las entradas cuyo voxel ya no es el bloque correspondiente.
        // (Dos fases: `get` necesita &self y `remove` &mut self.warts.)
        let warts: Vec<(i32, i32, i32)> = self.warts.keys().copied().collect();
        let spawners: Vec<(i32, i32, i32)> = self.spawners.keys().copied().collect();
        for pos in warts {
            if self.get(pos.0, pos.1, pos.2) != NETHER_WART {
                self.warts.remove(&pos);
            }
        }
        for pos in spawners {
            if self.get(pos.0, pos.1, pos.2) != MONSTER_SPAWNER {
                self.spawners.remove(&pos);
            }
        }
    }

    /// Celda de un segmento en el parámetro `t` y la offset
    /// perpendicular `o` (-2..=2). `along`: ¿el eje corre en X?
    #[inline]
    fn seg_cell(s0: i32, alt0: i32, along: bool, t: i32, o: i32) -> (i32, i32) {
        if along { (s0 + t, alt0 + o) } else { (alt0 + o, s0 + t) }
    }

    /// Vacar el interior (3 de ancho × 3 de alto) y las ventanas 1×3
    /// de un corredor. Wiki Nether Fortress: "3-blocks wide walking
    /// space" + "1x3 windows".
    fn carve_segment(&mut self, seg: (i32, i32, i32, bool, i32)) {
        let (s0, y0, alt0, along, len) = seg;
        for t in 0..len {
            let win = t % 5 == 2; // ventana cada 5 bloques.
            for o in -2..=2 {
                let (x, z) = Self::seg_cell(s0, alt0, along, t, o);
                // Interior (3 de ancho): vacar.
                if (-1..=1).contains(&o) {
                    for y in (y0 + 1)..=(y0 + 3) {
                        self.set_raw(x, y, z, AIR);
                    }
                } else if win {
                    // Ventana 1×3 en la pared.
                    for y in (y0 + 1)..=(y0 + 3) {
                        self.set_raw(x, y, z, AIR);
                    }
                }
            }
        }
    }

    /// Estructura de un corredor: suelo y techo de Nether Brick (5 de
    /// ancho), paredes con ventanas y una verja en el centro de cada
    /// ventana ("1x3 windows with Nether Brick Fences as the
    /// windowpanes", wiki) y pilares de apoyo bajo el puente
    /// ("bridges with supporting pillars outside").
    fn build_segment(&mut self, seg: (i32, i32, i32, bool, i32)) {
        let (s0, y0, alt0, along, len) = seg;
        for t in 0..len {
            let win = t % 5 == 2;
            for o in -2..=2 {
                let (x, z) = Self::seg_cell(s0, alt0, along, t, o);
                // Suelo + techo (siempre Nether Brick).
                self.set_raw(x, y0, z, NETHER_BRICK);
                self.set_raw(x, y0 + 4, z, NETHER_BRICK);
                // Paredes (solo offsets ±2): salvo celdas ya vaciadas
                // (interior de otro corredor -> abertura natural).
                if o != -2 && o != 2 {
                    continue;
                }
                for y in (y0 + 1)..=(y0 + 3) {
                    if self.get(x, y, z) != AIR {
                        self.set_raw(x, y, z, NETHER_BRICK);
                    }
                }
                // Verja central de la ventana (el hueco ya está
                // vaciado; la verja es el "windowpane").
                if win {
                    self.set_raw(x, y0 + 2, z, NETHER_BRICK_FENCE);
                }
            }
            // Pilar de apoyo bajo el puente cada 6 bloques: si bajo
           // el suelo hay aire, columna de verjas hasta el terreno.
            if t % 6 == 3 {
                let (x, z) = Self::seg_cell(s0, alt0, along, t, 0);
                if self.get(x, y0 - 1, z) == AIR {
                    let mut y = y0 - 1;
                    let mut depth = 0;
                    while y > 1 && depth < 16 && self.get(x, y, z) == AIR {
                        self.set_raw(x, y, z, NETHER_BRICK_FENCE);
                        y -= 1;
                        depth += 1;
                    }
                }
            }
        }
    }

    /// Habitación de fortaleza de 7×7 (wiki Nether Fortress §
    /// Structure): suelo y techo de Nether Brick, paredes con
    /// apertura de 3 de ancho hacia el corredor que la conecta (con
    /// "gate-like" verjas en los jambas — "The fences also form
    /// gate-like structures at the entrances of some rooms and
    /// corridors") y el rasgo de su clase.
    fn build_room(&mut self, rx: i32, ry: i32, rz: i32, cls: u8, plan: &Plan) {
        let seed = self.seed;
        // (1) Suelo + techo 7×7.
        for dx in -3i32..=3 {
            for dz in -3i32..=3 {
                self.set_raw(rx + dx, ry, rz + dz, NETHER_BRICK);
                self.set_raw(rx + dx, ry + 4, rz + dz, NETHER_BRICK);
            }
        }
        // (2) Paredes (anillo exterior) + interior vaciado 5×5×3.
        for dx in -3i32..=3 {
            for dz in -3i32..=3 {
                let ring = dx.abs() == 3 || dz.abs() == 3;
                if ring {
                    for y in (ry + 1)..=(ry + 3) {
                        if self.get(rx + dx, y, rz + dz) != AIR {
                            self.set_raw(rx + dx, y, rz + dz, NETHER_BRICK);
                        }
                    }
                } else {
                    for y in (ry + 1)..=(ry + 3) {
                        self.set_raw(rx + dx, y, rz + dz, AIR);
                    }
                }
            }
        }
        // (3) Aperturas: la clase FOUR_EXITS abre los 4 lados; el
        // resto abre el lado que mira al corredor (la celda a 4
        // bloques del centro es el interior del corredor).
        let sides = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        for &(sx, sz) in sides.iter() {
            let open = cls == ROOM_FOUR_EXITS
                || self.get(rx + sx * 4, ry + 1, rz + sz * 4) == AIR;
            if !open {
                continue;
            }
            // Hueco de 3 de ancho en el centro del lado.
            for t in -1..=1 {
                let (wx, wz) = if sx != 0 {
                    (rx + sx * 3, rz + t)
                } else {
                    (rx + t, rz + sz * 3)
                };
                for y in (ry + 1)..=(ry + 3) {
                    self.set_raw(wx, y, wz, AIR);
                }
            }
            // Verjas de "gate-like structure" en los jambes: las dos
            // celdas de pared contiguas al hueco, apiladas (la verja
            // NO es sólida en este motor, así que el paso queda
            // libre; simplificación documentada).
            for &t in [-2, 2].iter() {
                let (jx, jz) = if sx != 0 {
                    (rx + sx * 3, rz + t)
                } else {
                    (rx + t, rz + sz * 3)
                };
                self.set_raw(jx, ry + 1, jz, NETHER_BRICK_FENCE);
                self.set_raw(jx, ry + 2, jz, NETHER_BRICK_FENCE);
            }
        }
        // (4) Rasgo de la clase.
        match cls {
            ROOM_LAVA_WELL => {
                // "Lava well rooms": pozo de lava 3×3 a nivel del
                // suelo (FUENTE nivel 0 — estable, mismo trato que el
                // océano de lava del Nether).
                for dx in -1..=1 {
                    for dz in -1..=1 {
                        self.set_raw(rx + dx, ry, rz + dz, lava_id(0));
                    }
                }
            }
            ROOM_WART_GARDEN => {
                // "Soul Sand at sides ... with Nether Wart growing on
                // it" (las ESCALERAS centrales se omiten — el motor no
                // tiene escaleras; simplificación documentada). Las
                // hileras laterales de arena de almas con warts en
                // etapa 0 (crecen con [`World::tick_warts`]).
                for dz in [-2, 2] {
                    for dx in -2..=2 {
                        let (x, z) = (rx + dx, rz + dz);
                        self.set_raw(x, ry, z, SOUL_SAND);
                        if wart_roll(seed, x, ry + 1, z, 1) > 0.35 {
                            self.set_raw(x, ry + 1, z, NETHER_WART);
                            self.warts.insert((x, ry + 1, z), 0);
                        }
                    }
                }
            }
            ROOM_BLAZE_SPAWNER => {
                // "Rooms with Blaze spawners ... The rooms have
                // Nether Brick Fences": generador en el centro con
                // verjas en las diagonales.
                self.set_raw(rx, ry + 1, rz, MONSTER_SPAWNER);
                self.spawners.insert(
                    (rx, ry + 1, rz),
                    200 + (wart_roll(seed, rx, ry + 1, rz, 2) * 600.0) as u32,
                );
                for dx in [-1, 1] {
                    for dz in [-1, 1] {
                        self.set_raw(rx + dx, ry + 1, rz + dz, NETHER_BRICK_FENCE);
                    }
                }
            }
            _ => {}
        }
        let _ = plan;
    }

    /// ¿La celda (x, y, z) cae dentro del volumen de alguna
    /// fortaleza? (Fase 13D; wiki Blaze: los Blaze "can only spawn in
    /// Nether fortresses"). Las cajas del registro [`fortresses`]
    /// incluyen margen.
    pub fn in_fortress(&self, x: i32, y: i32, z: i32) -> bool {
        self.fortresses.iter().any(|b| {
            x >= b[0] && x <= b[3] && y >= b[1] && y <= b[4] && z >= b[2] && z <= b[5]
        })
    }

    /// Crecimiento del Moco del Nether (Fase 13D; wiki Nether Wart):
    /// "will grow through three distinct stages" (etapas 0, 1 y 2 —
    /// las dos primeras dan 1 de cosecha, la final 2–4) y
    /// "only grow whilst you are in the Nether". Sin bonemeal
    /// ("does not react to bonemeal"). La velocidad por tick es
    /// calibrada (~1/150 por etapa; la wiki 2011 no da cifra —
    /// simplificación documentada). Determinista vía [`wart_roll`]
    /// con el contador [`World::wart_tick`].
    pub fn tick_warts(&mut self) {
        if self.dim != Dim::Nether || self.warts.is_empty() {
            return;
        }
        self.wart_tick = self.wart_tick.wrapping_add(1);
        let seed = self.seed;
        let salt = self.wart_tick as u32;
        let mut grown: Vec<((i32, i32, i32), u8)> = Vec::new();
        for (&pos, &stage) in self.warts.iter() {
            if stage >= 2 {
                continue; // etapa final ya alcanzada.
            }
            if wart_roll(seed, pos.0, pos.1, pos.2, salt) < 1.0 / 150.0 {
                grown.push((pos, stage + 1));
            }
        }
        for (pos, stage) in grown {
            self.warts.insert(pos, stage);
        }
    }

    /// Crecimiento de la caña de azúcar (Fase 15A; wiki Sugar Cane):
    /// "grows to a maximum height of three blocks" y crece con una
    /// probabilidad aleatoria por tick (wiki: temporizador aleatorio
    /// ≈ 1/6400 por tick y columna; las 16 fases visuales se colapsan
    /// en un único timer — decisión documentada en ROADMAP 15A). Solo
    /// crece si hay AIRE encima del segmento superior. Determinista
    /// vía [`wart_roll`] con el contador [`World::cane_tick`].
    pub fn tick_cane(&mut self) {
        if self.canes.is_empty() {
            return;
        }
        self.cane_tick = self.cane_tick.wrapping_add(1);
        // Bases únicas de cada columna (caminar hacia abajo desde
        // cada celda registrada; `get` fuera del mundo = AIR).
        let mut bases: Vec<(i32, i32, i32)> = Vec::new();
        for &p in &self.canes {
            let mut b = p;
            while self.get(b.0, b.1 - 1, b.2) == crate::blocks::SUGAR_CANE {
                b = (b.0, b.1 - 1, b.2);
            }
            if !bases.contains(&b) {
                bases.push(b);
            }
        }
        let mut grown: Vec<(i32, i32, i32)> = Vec::new();
        for base in bases {
            // Altura de la columna (caminar hacia arriba desde la base).
            let mut top = base;
            let mut h = 1i32;
            while self.get(top.0, top.1 + 1, top.2) == crate::blocks::SUGAR_CANE {
                top = (top.0, top.1 + 1, top.2);
                h += 1;
            }
            if h >= 3 {
                continue; // altura máxima (wiki).
            }
            if self.get(top.0, top.1 + 1, top.2) != AIR {
                continue; // no hay aire encima.
            }
            let salt = self.cane_tick as u32;
            if wart_roll(self.seed, base.0, base.1, base.2, salt) < 1.0 / 6400.0 {
                grown.push((top.0, top.1 + 1, top.2));
            }
        }
        for p in grown {
            self.set(p.0, p.1, p.2, crate::blocks::SUGAR_CANE);
        }
    }

    // --- Fase 16C (ROADMAP 16C): hongos, melón y tallos -------------

    /// Fase 16C (wiki Mushroom_2011 rev 207675 + ROADMAP 16C §3):
    /// worldgen del Overworld — setas bajo las copas de los árboles +
    /// parches de melón (DESVIACIÓN documentada: en 1.0 el melón es
    /// solo de granja — cofres de Abandoned Mine Shaft — y el clon no
    /// tiene minas; los parches dan la fuente inicial de semillas).
    /// Determinista (mismo patrón que `plant_trees`).
    fn plant_mushrooms_and_melons(&mut self) {
        let mut z = 0i32;
        while z < WORLD_SIZE_Z as i32 {
            let mut x = 0i32;
            while x < WORLD_SIZE_X as i32 {
                let h = self.height_at(x as usize, z as usize);
                if h <= 4 || (h + 10) >= WORLD_HEIGHT as i32 {
                    x += 1;
                    continue;
                }
                if self.get(x, h, z) == GRASS_BLOCK && self.get(x, h + 1, z) == AIR {
                    let b = self.biome_at(x, z);
                    if !b.grassy() {
                        x += 1;
                        continue;
                    }
                    // (a) Setas bajo la sombra de las hojas (wiki:
                    // "under low-light conditions such as those found
                    // under trees"). Las hojas del clon son OPACAS →
                    // la celda queda oscura (luz < 13 ✓).
                    let shaded = (h + 2..=(h + 9)).any(|y| self.get(x, y, z) == OAK_LEAVES);
                    let shroom_p = if b == Biome::Swamp { 0.35 } else { 0.08 };
                    if shaded && hash2_f(x, z, self.seed ^ 0x16c3) < shroom_p {
                        // Marrón 70% / rojo 30% ("Red mushrooms are
                        // generally rarer than their brown counterparts").
                        let brown = hash3(x, z, 0, self.seed ^ 0x16c4) % 10 < 7;
                        let id = if brown { MUSHROOM_BROWN } else { MUSHROOM_RED };
                        self.set_raw(x, h + 1, z, id);
                        // OJO: las setas de worldgen NO se registran en
                        // `mushrooms` — el motor de luz del clon
                        // derrama luz de cielo HORIZONTAL bajo las
                        // copas (las hojas no atenúan en horizontal:
                        // -1/celda), así que la celda de la seta recibe
                        // 13-14 de mediodía y pops inmediatos la
                        // registrarían (desviación documentada,
                        // ROADMAP 16C §3/§4). Las setas del jugador sí
                        // se registran (`World::set`) y pops según la
                        // wiki.
                    }
                    // (b) Parches de melón 2×2 (~1/250 por columna),
                    // lejos del spawn (96,96) para no taparlo.
                    let melon_p = if b == Biome::Swamp { 1.0 / 120.0 } else { 1.0 / 250.0 };
                    if (x + 1) < WORLD_SIZE_X as i32
                        && (z + 1) < WORLD_SIZE_Z as i32
                        && ((x - 96).abs() > 3 || (z - 96).abs() > 3)
                        && hash2_f(x, z, self.seed ^ 0x16c5) < melon_p
                    {
                        let ok = (0..2i32).all(|dx| {
                            (0..2i32).all(|dz| {
                                self.get(x + dx, h, z + dz) == GRASS_BLOCK
                                    && self.get(x + dx, h + 1, z + dz) == AIR
                            })
                        });
                        if ok {
                            for dx in 0..2i32 {
                                for dz in 0..2i32 {
                                    self.set_raw(x + dx, h + 1, z + dz, MELON);
                                }
                            }
                        }
                    }
                }
                x += 1;
            }
            z += 1;
        }
    }

    /// Fase 18A (ROADMAP 18A §3.9; wiki Grass_Block_2011: «the tall
    /// grass that drops seeds when destroyed» + Wheat_2011: «Seeds ...
    /// can be obtained by destroying Tall Grass»): worldgen del
    /// Overworld — TALL_GRASS en celdas de superficie GRASS_BLOCK con
    /// AIR encima y cielo abierto, ~15% de las celdas elegibles
    /// (VALOR RELLENO documentado: la wiki 2011 no da densidad).
    /// Determinista (mismo patrón que `plant_mushrooms_and_melons`:
    /// `hash2_f` + `set_raw`, antes del relight). NO se genera en
    /// cuevas (la celda tiene que ser la SUPERFICIE de `height_at`)
    /// ni bajo copas (criterio de sombra idéntico al de las setas:
    /// hojas en h+2..=h+9 = «cielo cerrado»).
    fn plant_tall_grass(&mut self) {
        let mut z = 0i32;
        while z < WORLD_SIZE_Z as i32 {
            let mut x = 0i32;
            while x < WORLD_SIZE_X as i32 {
                let h = self.height_at(x as usize, z as usize);
                if h <= 4 || (h + 1) >= WORLD_HEIGHT as i32 {
                    x += 1;
                    continue;
                }
                if self.biome_at(x, z).grassy()
                    && self.get(x, h, z) == GRASS_BLOCK
                    && self.get(x, h + 1, z) == AIR
                {
                    let shaded = (h + 2..=(h + 9)).any(|y| self.get(x, y, z) == OAK_LEAVES);
                    if !shaded && hash2_f(x, z, self.seed ^ 0x18a1) < 0.15 {
                        self.set_raw(x, h + 1, z, TALL_GRASS);
                    }
                }
                x += 1;
            }
            z += 1;
        }
    }

    /// Fase 19 (ROADMAP 19 §3.6; wiki Flower_2011: las flores «appear
    /// to spawn randomly in clusters on grass tiles» y desde
    /// B1.9pre4 «naturally spread»; wiki Pumpkin_2011: «an uncommon
    /// block that appears on grass in a similar manner to mushrooms
    /// but does not spread... found alone or in groups»). Flores y
    /// calabazas en la superficie del overworld. Antes del relight
    /// (escribe con `set_raw`). VALORES RELLENO documentados:
    /// flores p=0.04/celda (la hierva alta usa 0.15 — «clusters»),
    /// calabaza 1/250 («uncommon»); los biombres de la wiki («forest
    /// and plain... rarely sandy/snow») quedan fuera — el clon no
    /// tiene biombres → probabilidad uniforme. Las flores evitan la
    /// sombra de copas (si no, pop-out inmediato §3.2); las
    /// calabazas NO requieren luz (bloque sólido, sin regla de
    /// pop-out) y llevan orientación aleatoria 0-3 (la cara tallada
    /// «faces the player» al colocarla; el worldgen elige al azar).
    fn plant_flowers_and_pumpkins(&mut self) {
        let mut z = 0i32;
        while z < WORLD_SIZE_Z as i32 {
            let mut x = 0i32;
            while x < WORLD_SIZE_X as i32 {
                let h = self.height_at(x as usize, z as usize);
                if h <= 4 || (h + 1) >= WORLD_HEIGHT as i32 {
                    x += 1;
                    continue;
                }
                if self.biome_at(x, z).grassy()
                    && self.get(x, h, z) == GRASS_BLOCK
                    && self.get(x, h + 1, z) == AIR
                {
                    let shaded = (h + 2..=(h + 9)).any(|y| self.get(x, y, z) == OAK_LEAVES);
                    if !shaded && hash2_f(x, z, self.seed ^ 0x19a1) < 0.04 {
                        // Flor: rosa / diente de León 50-50.
                        let id = if hash3(x, h + 1, z, self.seed ^ 0x19a2) % 2 == 0 {
                            ROSE
                        } else {
                            DANDELION
                        };
                        self.set_raw(x, h + 1, z, id);
                    } else if hash3(x, h + 1, z, self.seed ^ 0x19a3) % 250 == 0 {
                        // Calabaza: orientación aleatoria 0-3.
                        self.set_raw(x, h + 1, z, PUMPKIN);
                        let v = (hash3(x, h + 1, z, self.seed ^ 0x19a4) % 4) as u8;
                        self.variants.insert((x, h + 1, z), v);
                    }
                }
                x += 1;
            }
            z += 1;
        }
    }

    /// Fase 22A (ROADMAP 22A §3.2; wiki Cactus_2011: «a block that is
    /// found naturally on Sand», «they generate naturally ... on
    /// sand, with air on all four sides»). Columnas de CACTUS sobre la
    /// superficie SAND de las regiones `sandy` (desierto + playas — el
    /// flag `sandy` de generate_terrain ya las combina). VALORES
    /// RELLENO documentados: densidad p=1/12 por columna (la wiki no
    /// da cifra) y altura 1-3 (la wiki da máx natural 6 — el clon
    /// simplifica). Condición de las 4 vecindades horizontales AIR en
    /// CADA nivel de la columna: si un nivel falla, la columna se
    /// trunca en ese nivel; si falla la base, no hay cactus. SIN
    /// crecimiento natural (el clon no tiene random ticks — ROADMAP
    /// 22A §3.2). Escrito con `set_raw` ANTES del relight (mismo
    /// patrón que flores/calabazas).
    fn plant_cacti(&mut self) {
        let mut z = 0i32;
        while z < WORLD_SIZE_Z as i32 {
            let mut x = 0i32;
            while x < WORLD_SIZE_X as i32 {
                let h = self.height_at(x as usize, z as usize);
                if h <= 4 || (h + 3) >= WORLD_HEIGHT as i32 {
                    x += 1;
                    continue;
                }
                if self.get(x, h, z) == SAND && self.get(x, h + 1, z) == AIR {
                    if hash2_f(x, z, self.seed ^ 0x22a1) < 1.0 / 12.0 {
                        // Altura 1-3 (VALOR RELLENO).
                        let max_h = 1 + (hash3(x, h + 1, z, self.seed ^ 0x22a2) % 3) as i32;
                        for dy in 1..=max_h {
                            let y = h + dy;
                            // Las 4 vecindades horizontales AIR en este
                            // nivel (fuera de los ejes get() da AIR —
                            // los bordes del mundo cuentan como libres).
                            let clear = self.get(x + 1, y, z) == AIR
                                && self.get(x - 1, y, z) == AIR
                                && self.get(x, y, z + 1) == AIR
                                && self.get(x, y, z - 1) == AIR;
                            if !clear {
                                break; // trunca la columna.
                            }
                            self.set_raw(x, y, z, CACTUS);
                        }
                    }
                }
                x += 1;
            }
            z += 1;
        }
    }

    /// Mejora 5: escritura de estructura (bounds + variantes limpias).
    fn build_put(&mut self, x: i32, y: i32, z: i32, id: u8) {
        if x < 0 || z < 0 || x >= WORLD_SIZE_X as i32 || z >= WORLD_SIZE_Z as i32 {
            return;
        }
        if y < 0 || y >= WORLD_HEIGHT as i32 {
            return;
        }
        if id != AIR {
            self.variants.remove(&(x, y, z));
        }
        self.set_raw(x, y, z, id);
    }

    /// Mejora 5: vacía un volumen (para despejar aldeas/minas) limpiando
    /// también variantes de bloque (calabazas/escaleras) para no dejar
    /// entradas fantasma en `World.variants`.
    fn build_clear(&mut self, x0: i32, x1: i32, z0: i32, z1: i32, y0: i32, y1: i32) {
        let y0 = y0.max(0);
        let y1 = y1.min(WORLD_HEIGHT as i32 - 1);
        for z in z0..=z1 {
            for x in x0..=x1 {
                if x < 0 || z < 0 || x >= WORLD_SIZE_X as i32 || z >= WORLD_SIZE_Z as i32 {
                    continue;
                }
                for y in y0..=y1 {
                    if self.get(x, y, z) != AIR {
                        self.set_raw(x, y, z, AIR);
                    }
                    self.variants.remove(&(x, y, z));
                }
            }
        }
    }

    /// Mejora 5: casa de aldea 5×5 (muros de tablones, esquinas de tronco,
    /// ventanas de panel de vidrio, puerta de madera, techo de tablones y
    /// antorcha interior). `door_side`: 0=-Z, 1=+Z, 2=-X, 3=+X.
    fn build_village_house(
        &mut self,
        x0: i32,
        z0: i32,
        base_y: i32,
        door_side: u8,
    ) {
        // Suelo + interior despejado + techo.
        for dz in 0..5 {
            for dx in 0..5 {
                let x = x0 + dx;
                let z = z0 + dz;
                self.build_put(x, base_y, z, OAK_PLANKS);
                for y in (base_y + 1)..=(base_y + 3) {
                    self.build_put(x, y, z, AIR);
                }
                self.build_put(x, base_y + 4, z, OAK_PLANKS);
            }
        }
        // Muros perimetrales.
        for dz in 0..5 {
            for dx in 0..5 {
                let edge = dx == 0 || dx == 4 || dz == 0 || dz == 4;
                if !edge {
                    continue;
                }
                let x = x0 + dx;
                let z = z0 + dz;
                let corner = (dx == 0 || dx == 4) && (dz == 0 || dz == 4);
                for y in (base_y + 1)..=(base_y + 3) {
                    let id = if corner {
                        OAK_LOG
                    } else {
                        OAK_PLANKS
                    };
                    self.build_put(x, y, z, id);
                }
            }
        }
        // Ventanas (centro de cada lado, altura base+2) y puerta.
        let mid = 2;
        let door_pos = match door_side {
            0 => (x0 + mid, z0),
            1 => (x0 + mid, z0 + 4),
            2 => (x0, z0 + mid),
            _ => (x0 + 4, z0 + mid),
        };
        for (wx, wz) in [
            (x0 + mid, z0),
            (x0 + mid, z0 + 4),
            (x0, z0 + mid),
            (x0 + 4, z0 + mid),
        ] {
            if (wx, wz) == door_pos {
                continue;
            }
            self.build_put(wx, base_y + 2, wz, GLASS_PANE);
        }
        self.build_put(door_pos.0, base_y + 1, door_pos.1, WOOD_DOOR_CLOSED_BOTTOM);
        self.build_put(door_pos.0, base_y + 2, door_pos.1, WOOD_DOOR_CLOSED_TOP);
        // Antorcha interior (centro del suelo).
        self.build_put(x0 + 2, base_y + 1, z0 + 2, TORCH);
    }

    /// Mejora 5: construye las aldeas deterministas (casas, plaza con pozo,
    /// caminos de grava, granja de trigo y farolas). Se ejecuta antes del
    /// relight y después de las plantas, limpiando la vegetación del área.
    fn build_villages(&mut self) {
        let sites = self.villages.clone();
        for (vx, vz) in sites {
            if vx < 14 || vz < 14 || vx > WORLD_SIZE_X as i32 - 14
                || vz > WORLD_SIZE_Z as i32 - 14
            {
                continue;
            }
            // Plataforma llana a la altura máxima del área (sin cortar
            // colinas): altura del bloque de suelo.
            let mut base_y = SEA_LEVEL + 2;
            for dz in -12..=12 {
                for dx in -12..=12 {
                    let x = vx + dx;
                    let z = vz + dz;
                    if x >= 0 && z >= 0 && x < WORLD_SIZE_X as i32 && z < WORLD_SIZE_Z as i32 {
                        base_y = base_y.max(self.height_at(x as usize, z as usize));
                    }
                }
            }
            let base_y = base_y.min(WORLD_HEIGHT as i32 - 12);
            // Despejar todo lo que sobresalga de la plataforma (árboles,
            // cactus, flores, agua de superficie) con margen de 1.
            self.build_clear(
                vx - 13,
                vx + 13,
                vz - 13,
                vz + 13,
                base_y + 1,
                (base_y + 14).min(WORLD_HEIGHT as i32 - 1),
            );
            // Rellenar huecos bajo la plataforma y poner la capa superior:
            // caminos de grava en cruz, plaza de adoquín y hierba alrededor.
            for dz in -12..=12 {
                for dx in -12..=12 {
                    let x = vx + dx;
                    let z = vz + dz;
                    if x < 0 || z < 0 || x >= WORLD_SIZE_X as i32 || z >= WORLD_SIZE_Z as i32 {
                        continue;
                    }
                    let old_h = self.height_at(x as usize, z as usize);
                    if old_h < base_y {
                        for y in (old_h + 1)..base_y {
                            self.build_put(x, y, z, DIRT);
                        }
                    }
                    let id = if dx.abs() <= 1 || dz.abs() <= 1 {
                        GRAVEL
                    } else if dx.abs() <= 2 && dz.abs() <= 2 {
                        COBBLESTONE
                    } else {
                        GRASS_BLOCK
                    };
                    self.build_put(x, base_y, z, id);
                }
            }
            // Plaza central 5×5 de adoquín con pozo de agua 3×3.
            for dz in -2..=2 {
                for dx in -2..=2 {
                    self.build_put(vx + dx, base_y, vz + dz, COBBLESTONE);
                }
            }
            self.build_put(vx, base_y, vz, water_id(0));
            for &(dx, dz) in &[(-1, -1), (1, -1), (-1, 1), (1, 1)] {
                for y in (base_y + 1)..=(base_y + 3) {
                    self.build_put(vx + dx, y, vz + dz, OAK_PLANKS);
                }
                self.build_put(vx + dx, base_y + 4, vz + dz, OAK_PLANKS);
            }
            self.build_put(vx - 1, base_y + 4, vz, OAK_PLANKS);
            self.build_put(vx + 1, base_y + 4, vz, OAK_PLANKS);
            self.build_put(vx, base_y + 4, vz - 1, OAK_PLANKS);
            self.build_put(vx, base_y + 4, vz + 1, OAK_PLANKS);
            // Cuatro casas alrededor de la plaza (puertas hacia el centro).
            self.build_village_house(vx - 10, vz - 10, base_y, 3);
            self.build_village_house(vx + 5, vz - 10, base_y, 2);
            self.build_village_house(vx - 10, vz + 4, base_y, 3);
            self.build_village_house(vx + 5, vz + 4, base_y, 2);
            // Granja de trigo 4×5 al sur-oeste (surcos de farmland + agua).
            for dz in 6..=10 {
                for dx in -4..=-1 {
                    let x = vx + dx;
                    let z = vz + dz;
                    let water = dx == -3 && dz % 2 == 0;
                    if water {
                        self.build_put(x, base_y, z, water_id(0));
                    } else {
                        self.build_put(x, base_y, z, FARMLAND_DRY);
                        self.build_put(x, base_y + 1, z, WHEAT_CROP_7);
                    }
                }
            }
            // Farolas (valla + antorcha) en las esquinas de la plaza.
            for &(dx, dz) in &[(-4, -4), (4, -4), (-4, 4), (4, 4)] {
                self.build_put(vx + dx, base_y + 1, vz + dz, FENCE);
                self.build_put(vx + dx, base_y + 2, vz + dz, FENCE);
                self.build_put(vx + dx, base_y + 3, vz + dz, TORCH);
            }
        }
    }

    /// Mejora 5: construye una mina abandonada determinista: entrada con
    /// castillete de madera, escalera subterránea descendente, corredor
    /// principal con raíles y rama perpendicular; soportes de tablones y
    /// antorchas. Cavada en la piedra (respeta bedrock/agua/lava/arenas).
    fn build_mineshafts(&mut self) {
        let sites = self.mineshafts.clone();
        for (mx, mz) in sites {
            if mx < 20 || mz < 20 || mx > WORLD_SIZE_X as i32 - 20
                || mz > WORLD_SIZE_Z as i32 - 20
            {
                continue;
            }
            // Altura de la boca: máximo del área de 7×7 (al menos nivel
            // del mar + 1) y con techo suficiente para el castillete.
            let mut base_y = SEA_LEVEL + 1;
            for dz in -3..=3 {
                for dx in -3..=3 {
                    let x = mx + dx;
                    let z = mz + dz;
                    if x >= 0 && z >= 0 && x < WORLD_SIZE_X as i32 && z < WORLD_SIZE_Z as i32 {
                        base_y = base_y.max(self.height_at(x as usize, z as usize));
                    }
                }
            }
            let base_y = base_y.min(WORLD_HEIGHT as i32 - 12);
            self.build_clear(
                mx - 4,
                mx + 4,
                mz - 4,
                mz + 4,
                base_y + 1,
                (base_y + 10).min(WORLD_HEIGHT as i32 - 1),
            );
            // Plataforma de entrada de adoquín 5×5 + castillete de madera.
            for dz in -2..=2 {
                for dx in -2..=2 {
                    let x = mx + dx;
                    let z = mz + dz;
                    if dx.abs() == 2 && dz.abs() == 2 {
                        for y in (base_y + 1)..=(base_y + 3) {
                            self.build_put(x, y, z, FENCE);
                        }
                        self.build_put(x, base_y + 4, z, OAK_PLANKS);
                    } else {
                        self.build_put(x, base_y, z, COBBLESTONE);
                    }
                }
            }
            for dz in -2i32..=2 {
                for dx in -2i32..=2 {
                    if dx.abs() <= 1 && dz.abs() <= 1 {
                        self.build_put(mx + dx, base_y, mz + dz, OAK_PLANKS);
                    }
                    if dx.abs() <= 1 && dz.abs() <= 1 {
                        self.build_put(mx + dx, base_y + 4, mz + dz, OAK_PLANKS);
                    }
                }
            }
            self.build_put(mx - 2, base_y + 1, mz, TORCH);
            self.build_put(mx + 2, base_y + 1, mz, TORCH);
            // Escalera descendente hacia -X (un bloque por columna) hasta
            // y=12.
            let steps = (base_y - 12).max(0);
            let mut end_x = mx;
            for i in 0..=steps {
                let x = mx - i;
                if x < 12 {
                    break;
                }
                let fy = (base_y - i).max(12);
                end_x = x;
                for dz in -1..=1 {
                    let z = mz + dz;
                    for y in (fy + 1)..=(fy + 4).min(WORLD_HEIGHT as i32 - 1) {
                        self.build_put(x, y, z, AIR);
                    }
                    self.build_put(x, fy, z, COBBLESTONE);
                }
                if i % 4 == 0 {
                    for dz in [-2, 2] {
                        for y in (fy + 1)..=(fy + 4) {
                            self.build_put(x, y, mz + dz, OAK_PLANKS);
                        }
                    }
                    for dz in -2..=2 {
                        self.build_put(x, fy + 4, mz + dz, OAK_PLANKS);
                    }
                }
                if i % 5 == 0 {
                    self.build_put(x, fy + 2, mz + 1, TORCH);
                }
            }
            let floor_y = 12i32;
            // Corredor principal -X con raíles en el centro.
            let main_x0 = (end_x - 14).max(12);
            let main_x1 = end_x;
            for x in main_x0..=main_x1 {
                for dz in -1..=1 {
                    let z = mz + dz;
                    for y in (floor_y + 1)..=(floor_y + 3) {
                        self.build_put(x, y, z, AIR);
                    }
                    self.build_put(x, floor_y, z, COBBLESTONE);
                }
                self.build_put(x, floor_y + 1, mz, RAIL);
                if (x - main_x0) % 4 == 0 {
                    for dz in [-2, 2] {
                        for y in (floor_y + 1)..=(floor_y + 4) {
                            self.build_put(x, y, mz + dz, OAK_PLANKS);
                        }
                    }
                    for dz in -2..=2 {
                        self.build_put(x, floor_y + 4, mz + dz, OAK_PLANKS);
                    }
                }
                if (x - main_x0) % 6 == 2 {
                    self.build_put(x, floor_y + 2, mz - 1, TORCH);
                }
            }
            // Rama perpendicular en Z (en el punto medio del corredor).
            let mid_x = (main_x0 + main_x1) / 2;
            let z0 = (mz - 10).max(12);
            let z1 = (mz + 10).min(WORLD_SIZE_Z as i32 - 13);
            for z in z0..=z1 {
                for dx in -1..=1 {
                    let x = mid_x + dx;
                    for y in (floor_y + 1)..=(floor_y + 3) {
                        self.build_put(x, y, z, AIR);
                    }
                    self.build_put(x, floor_y, z, COBBLESTONE);
                }
                self.build_put(mid_x, floor_y + 1, z, RAIL);
                if (z - z0) % 4 == 0 {
                    for dx in [-2, 2] {
                        for y in (floor_y + 1)..=(floor_y + 4) {
                            self.build_put(mid_x + dx, y, z, OAK_PLANKS);
                        }
                    }
                    for dx in -2..=2 {
                        self.build_put(mid_x + dx, floor_y + 4, z, OAK_PLANKS);
                    }
                }
                if (z - z0) % 6 == 3 {
                    self.build_put(mid_x + 1, floor_y + 2, z, TORCH);
                }
            }
            // Un cofre decorativo en el extremo de la rama.
            self.build_put(mid_x, floor_y + 1, z1, CHEST);
        }
    }

    /// Mejora 5: capa de nieve (SNOW_LAYER) sobre la hierba descubierta de
    /// las columnas del bioma nevado (no tapa árboles ni plantas; la nieve
    /// no es sólida y no altera `height_at`).
    fn plant_snow_layers(&mut self) {
        for z in 0..WORLD_SIZE_Z as i32 {
            for x in 0..WORLD_SIZE_X as i32 {
                if self.biome_at(x, z) != Biome::Snowy {
                    continue;
                }
                let h = self.heights[x as usize + z as usize * WORLD_SIZE_X];
                if h > 4
                    && (h + 1) < WORLD_HEIGHT as i32
                    && self.get(x, h, z) == GRASS_BLOCK
                    && self.get(x, h + 1, z) == AIR
                {
                    self.set_raw(x, h + 1, z, SNOW_LAYER);
                }
            }
        }
    }

    /// Fase 23 (wiki Mushroom biome_2011 / Huge_Mushroom): islas de
    /// micelio con hongos gigantes naturales. Rejilla determinista de
    /// 16×16 celdas; probabilidad ~0.55 por celda elegible, sin invadir
    /// el spawn seguro. Escribe con `set_raw` antes del relight.
    fn plant_giant_mushrooms(&mut self) {
        let seed = self.seed;
        for gz in (8..WORLD_SIZE_Z as i32 - 8).step_by(16) {
            for gx in (8..WORLD_SIZE_X as i32 - 8).step_by(16) {
                if self.biome_at(gx, gz) != Biome::Mushroom {
                    continue;
                }
                if (hash2(gx as i32, gz as i32, seed ^ 0x3303) % 100) as f32 / 100.0 > 0.55 {
                    continue;
                }
                let h = self.height_at(gx as usize, gz as usize);
                if h <= 4 || h + 8 >= WORLD_HEIGHT as i32 {
                    continue;
                }
                if self.get(gx, h, gz) != MYCELIUM {
                    continue;
                }
                let brown = hash3(gx, h + 1, gz, seed ^ 0x3304) % 2 == 0;
                self.write_giant_mushroom_raw(gx, h + 1, gz, brown);
            }
        }
    }

    /// Fase 23: escribe un hongo gigante con `set_raw` (worldgen) usando
    /// las mismas formas que [`World::grow_huge_mushroom`].
    fn write_giant_mushroom_raw(&mut self, x: i32, y: i32, z: i32, brown: bool) {
        let cap = if brown { MUSHROOM_BROWN_CAP } else { MUSHROOM_RED_CAP };
        let put = |s: &mut World, px: i32, py: i32, pz: i32, id: u8| {
            if px < 0
                || pz < 0
                || px >= WORLD_SIZE_X as i32
                || pz >= WORLD_SIZE_Z as i32
                || py <= 0
                || py >= WORLD_HEIGHT as i32
            {
                return;
            }
            if s.get(px, py, pz) == AIR || id == MUSHROOM_STALK {
                s.set_raw(px, py, pz, id);
            }
        };
        if brown {
            for dy in 1..=4 {
                put(self, x, y + dy, z, MUSHROOM_STALK);
            }
            for dx in -3i32..=3 {
                for dz in -3i32..=3 {
                    if dx.abs() == 3 && dz.abs() == 3 {
                        continue;
                    }
                    put(self, x + dx, y + 5, z + dz, cap);
                }
            }
        } else {
            for dy in 1..=2 {
                put(self, x, y + dy, z, MUSHROOM_STALK);
            }
            for dx in -2..=2 {
                for dz in -2..=2 {
                    put(self, x + dx, y + 3, z + dz, cap);
                }
            }
            for dx in -1..=1 {
                for dz in -1..=1 {
                    put(self, x + dx, y + 4, z + dz, cap);
                }
            }
            for &(dx, dz) in &[(0i32, 0i32), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                put(self, x + dx, y + 5, z + dz, cap);
            }
        }
    }

    /// Fase 16C (ROADMAP 16C §3): worldgen del Nether — setas sobre el
    /// netherrack expuesto (AIR encima), ~1/150 por celda (marrón 70% /
    /// rojo 30%). El techo de bedrock las mantiene oscuras (luz < 13 ✓).
    fn plant_nether_mushrooms(&mut self) {
        let mut z = 0i32;
        while z < WORLD_SIZE_Z as i32 {
            let mut x = 0i32;
            while x < WORLD_SIZE_X as i32 {
                for y in 1..(WORLD_HEIGHT as i32 - 1) {
                    if self.get(x, y, z) == NETHERRACK && self.get(x, y + 1, z) == AIR {
                        if hash3(x, y, z, self.seed ^ 0x16c6) % 150 == 0 {
                            let brown = hash3(x, y, z, self.seed ^ 0x16c7) % 10 < 7;
                            let id = if brown { MUSHROOM_BROWN } else { MUSHROOM_RED };
                            self.set_raw(x, y + 1, z, id);
                            // Sin registro de "pop" (mismo criterio que
                            // el Overworld — ROADMAP 16C §3): las setas
                            // pegadas a lava/glowstone tendrían luz
                            // > 12 y poppearían de inmediato. El filtro
                            // de `scan_registries` (luz de mediodía
                            // ≤ 12) las mantiene estables al cargar.
                        }
                    }
                }
                x += 1;
            }
            z += 1;
        }
    }

    /// Fase 16C (wiki Mushroom_2011: "planted on the ground in light
    /// levels below 13" + ROADMAP 16C §4): ¿puede plantarse una seta en
    /// `pos` (la celda de AIR donde iría)? Sustrato (debajo): tierra /
    /// hierba / netherrack (aproximación documentada — la wiki 2011
    /// dice "on the ground" / "planted on dirt"; el clon no tiene
    /// mycelium ni podzol). Luz: final < 13 con el cielo interno
    /// actual (día-noche).
    pub fn mushroom_site_ok(&self, pos: (i32, i32, i32), internal_sky: u8) -> bool {
        let below = self.get(pos.0, pos.1 - 1, pos.2);
        // Fase 23 (wiki Mycelium/Mushroom): sobre micelio las setas
        // crecen con cualquier nivel de luz.
        if below == MYCELIUM {
            return true;
        }
        if below != DIRT && below != GRASS_BLOCK && below != NETHERRACK {
            return false;
        }
        self.light_at(pos.0, pos.1, pos.2, internal_sky) < 13
    }

    /// Fase 16C: ¿hay agua a ≤4 (Chebyshev, dy ±1) de `pos`?
    /// Aproximación documentada de la wiki Melon_Seeds_2011 ("water
    /// within 4 blocks accelerates") — duplica la probabilidad de
    /// crecimiento (ROADMAP 16C §5).
    fn water_near(&self, pos: (i32, i32, i32)) -> bool {
        for dy in -1..=1 {
            for dx in -4..=4 {
                for dz in -4..=4 {
                    if is_water(self.get(pos.0 + dx, pos.1 + dy, pos.2 + dz)) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Fase 16C (wiki Melon_Seeds_2011 + ROADMAP 16C §5): crecimiento
    /// de los tallos de melón (mismo patrón de acumulador que
    /// `tick_cane`, determinista vía `wart_roll`). Joven→maduro con
    /// p=1/200 por tick (~10 s esperados — velocidad documentada; la
    /// wiki 2011 solo dice "take a longer time to grow than other
    /// crops"). Tallo maduro: p=1/24000 por tick (~20 min esperados,
    /// DENTRO del rango wiki 10-30 min) genera un MELON en una celda
    /// de SUELO adyacente (y−1, la reemplaza — el melón vanilla ocupa
    /// la celda de la tierra de cultivo; el clon no la tiene →
    /// hierba/tierra, desviación documentada). Solo si NO hay ya un
    /// melón adyacente ("the stem will not grow any more melons until
    /// the melon is removed").
    /// Fase 19 (ROADMAP 19 §3.4): el tallo de calabaza es el ESPEJO
    /// exacto — mismas tasas, misma regla de «un solo fruto hasta
    /// recogerlo», pero genera PUMPKIN (wiki Pumpkin_2011: «pumpkins
    /// will randomly spawn in vacant farmland next to the stem»).
    pub fn tick_stem(&mut self) {
        if self.stems.is_empty() {
            return;
        }
        self.stem_tick = self.stem_tick.wrapping_add(1);
        let seed = self.seed;
        let salt = self.stem_tick as u32;
        const DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        let mut grown: Vec<((i32, i32, i32), u8)> = Vec::new();
        let mut fruits: Vec<((i32, i32, i32), u8)> = Vec::new();
        for (&pos, &stage) in self.stems.iter() {
            let mult = if self.water_near(pos) { 2 } else { 1 };
            if stage == 0 {
                if wart_roll(seed, pos.0, pos.1, pos.2, salt) < mult as f32 / 200.0 {
                    grown.push((pos, 1));
                }
                continue;
            }
            // Fase 19: el fruto lo decide el tipo de tallo.
            let fruit = if self.get(pos.0, pos.1, pos.2) == PUMPKIN_STEM {
                PUMPKIN
            } else {
                MELON
            };
            // Maduro: intenta generar el fruto.
            if wart_roll(seed, pos.0, pos.1, pos.2, salt.wrapping_add(7))
                >= mult as f32 / 24000.0
            {
                continue;
            }
            // "the stem will not grow any more melons until the melon
            // is removed": nada si ya hay un fruto del mismo tipo en
            // el suelo adyacente.
            if DIRS.iter().any(|&(dx, dz)| {
                self.get(pos.0 + dx, pos.1 - 1, pos.2 + dz) == fruit
            }) {
                continue;
            }
            // Candidatos: celdas de suelo (GRASS/DIRT) adyacentes.
            let mut cands: Vec<(i32, i32, i32)> = Vec::new();
            for &(dx, dz) in &DIRS {
                let c = (pos.0 + dx, pos.1 - 1, pos.2 + dz);
                let b = self.get(c.0, c.1, c.2);
                if b == GRASS_BLOCK || b == DIRT {
                    cands.push(c);
                }
            }
            if cands.is_empty() {
                continue;
            }
            let idx =
                (wart_roll(seed, pos.0, pos.1, pos.2, salt.wrapping_add(13)) * cands.len() as f32)
                    as usize;
            fruits.push((cands[idx.min(cands.len() - 1)], fruit));
        }
        for (pos, stage) in grown {
            self.stems.insert(pos, stage);
        }
        for (m, fruit) in fruits {
            self.set(m.0, m.1, m.2, fruit);
        }
    }

    /// Fase 18A (ROADMAP 18A §3.4): ticks SIN agua ni lluvia hasta que
    /// la farmland WET se seca a DRY («a few minutes», wiki Farmland —
    /// VALOR RELLENO documentado: la wiki solo es cualitativa).
    pub(crate) const FARM_DRY_TICKS: u32 = 12_000;
    /// Fase 18A (ROADMAP 18A §3.5): ticks SIN cultivo hasta que la
    /// farmland DRY decae a DIRT («dehydrated and nothing planted on it
    /// for too long», wiki Farmland — VALOR RELLENO documentado).
    pub(crate) const FARM_DECAY_TICKS: u32 = 12_000;

    /// Fase 18A (wiki Wheat_2011 / Wheat_Seeds_2011 / Farmland_2011 +
    /// ROADMAP 18A §3.3-§3.5): reloj de cultivo y farmland (20 ticks
    /// de juego por segundo; el llamador acumula milisegundos con el
    /// patrón de `tick_cane`/`tick_stem`). Cada tick:
    /// - **Hidratación** (dinámica): farmland WET si hay agua
    ///   (Chebyshev ≤4 horizontal, mismo nivel o +1, ignorando
    ///   bloques intermedios) o lluvia con cielo abierto encima; si
    ///   cesan ambas, DRY tras [`FARM_DRY_TICKS`].
    /// - **Decaimiento**: DRY sin cultivo durante [`FARM_DECAY_TICKS`]
    ///   → DIRT; un bloque sólido encima → DIRT inmediato.
    /// - **Crecimiento**: cada 100 ticks, cada celda de cultivo con
    ///   luz ≥ 9 encima tira un dado determinista (`wart_roll`):
    ///   hidratada p=1/34 (esperanza ≈ 3400 ticks/etapa — «a little
    ///   over a single day/night cycle», wiki Farmland), seca p=1/100
    ///   (VALOR RELLENO: la wiki solo da el cualitativo «grow
    ///   faster»). La etapa se escribe con `set` (ID 146+etapa).
    ///
    /// `raining`: llueve en el Overworld; `internal_sky`: luz de cielo
    /// EFECTIVA (la puerta de luz ≥ 9 del cultivo la usa — de noche es
    /// 0: solo la luz artificial hace crecer).
    pub fn tick_crops(&mut self, raining: bool, internal_sky: u8) {
        if self.crops.is_empty() && self.farmlands.is_empty() {
            return;
        }
        self.crop_tick = self.crop_tick.wrapping_add(1);

        // --- Hidratación / secado / decaimiento de la farmland ---
        let farmlist: Vec<(i32, i32, i32)> = self.farmlands.iter().copied().collect();
        let mut revert: Vec<((i32, i32, i32), u8)> = Vec::new();
        for &pos in &farmlist {
            let b = self.get(pos.0, pos.1, pos.2);
            if !is_farmland(b) {
                // Entrada rancia (no debería ocurrir: el hook de `set`
                // mantiene el registro sincronizado).
                self.farm_timers.remove(&pos);
                continue;
            }
            let above = self.get(pos.0, pos.1 + 1, pos.2);
            if is_solid(above) {
                // Wiki Farmland_2011: un bloque sólido encima revierte
                // la farmland a tierra.
                revert.push((pos, DIRT));
                continue;
            }
            // Hidratación dinámica (ROADMAP 18A §3.4): agua en
            // Chebyshev ≤4 (mismo nivel o +1, ignorando intermedios)
            // o lluvia con cielo abierto encima.
            let hydrated = self.water_chebyshev(pos)
                || (raining && self.sky_exposed(pos.0, pos.1 + 1, pos.2));
            if b == FARMLAND_WET {
                if hydrated {
                    // El agua/la lluvia siguen: el temporizador de
                    // secado se reinicia.
                    self.farm_timers.remove(&pos);
                    continue;
                }
                let e = self.farm_timers.entry(pos).or_insert((1, 0));
                if e.0 != 1 {
                    *e = (1, 0);
                }
                e.1 += 1;
                if e.1 >= Self::FARM_DRY_TICKS {
                    revert.push((pos, FARMLAND_DRY));
                }
            } else {
                // FARMLAND_DRY
                if hydrated {
                    // Llegó agua o lluvia: pasa a WET («replicate the
                    // appearance of wet soil», wiki Farmland_2011).
                    revert.push((pos, FARMLAND_WET));
                    continue;
                }
                // Con cultivo encima NO decae.
                if is_wheat_crop(above) {
                    self.farm_timers.remove(&pos);
                    continue;
                }
                let e = self.farm_timers.entry(pos).or_insert((0, 0));
                if e.0 != 0 {
                    *e = (0, 0);
                }
                e.1 += 1;
                if e.1 >= Self::FARM_DECAY_TICKS {
                    revert.push((pos, DIRT));
                }
            }
        }
        for (pos, id) in revert {
            // `set` desregistra la farmland (DIRT) y limpia sus
            // temporizadores runtime (hook de `World::set`, Fase 18A).
            self.set(pos.0, pos.1, pos.2, id);
        }

        // --- Crecimiento: dado determinista cada 100 ticks ---
        if self.crop_tick % 100 != 0 {
            return;
        }
        let seed = self.seed;
        let salt = self.crop_tick as u32;
        let droplist: Vec<(i32, i32, i32)> = self.crops.iter().copied().collect();
        let mut grown: Vec<((i32, i32, i32), u8)> = Vec::new();
        for &pos in &droplist {
            let stage = match wheat_crop_stage(self.get(pos.0, pos.1, pos.2)) {
                Some(s) => s,
                None => continue, // celda rancia (hook de `set` lo evita).
            };
            if stage >= 7 {
                continue; // Maduro: la cosecha es del jugador.
            }
            // Wiki Wheat_Seeds_2011: el cultivo necesita luz ≥ 9 para
            // crecer (la luz de cielo efectiva cae de noche).
            if self.light_at(pos.0, pos.1, pos.2, internal_sky) < 9 {
                continue;
            }
            // Hidratación vía la farmland de debajo (WET se recalcula
            // cada tick con agua/lluvia — ROADMAP 18A §3.4).
            let below = self.get(pos.0, pos.1 - 1, pos.2);
            let p = if below == FARMLAND_WET {
                1.0 / 34.0
            } else {
                1.0 / 100.0
            };
            if wart_roll(seed, pos.0, pos.1, pos.2, salt) < p {
                grown.push((pos, stage + 1));
            }
        }
        for (pos, stage) in grown {
            // `set` mantiene el registro sincronizado (el hook
            // re-inserta la celda: el bloque nuevo sigue siendo
            // cultivo — solo cambia la etapa del ID).
            self.set(pos.0, pos.1, pos.2, WHEAT_CROP_0 + stage);
        }
    }

    /// Fase 18A (wiki Farmland_2011: el agua «within 4 blocks» hidrata
    /// la tierra; ROADMAP 18A §3.4): ¿hay agua (fuente o fluida) en
    /// Chebyshev ≤4 en horizontal desde `pos`, al mismo nivel o +1,
    /// ignorando los bloques intermedios?
    fn water_chebyshev(&self, pos: (i32, i32, i32)) -> bool {
        for dx in -4..=4i32 {
            for dz in -4..=4i32 {
                for dy in 0..=1i32 {
                    if is_water(self.get(pos.0 + dx, pos.1 + dy, pos.2 + dz)) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Fase 18A (ROADMAP 18A §3.4): aproximación de «cielo abierto» —
    /// luz final ≥ 13 con luz de cielo de MEDIODÍA (15). Mismo
    /// criterio que el chequeo de «pop» de setas de `scan_registries`
    /// (documentado: una antorcha también pasa — inocuo para la
    /// hidratación por lluvia).
    fn sky_exposed(&self, x: i32, y: i32, z: i32) -> bool {
        self.light_at(x, y, z, 15) >= 13
    }

    /// Fase 18A (wiki Wheat_2011: «They only drop wheat if the crop
    /// was fully grown» + pisoteo de Farmland_2011; ROADMAP 18A §3.6):
    /// pisoteo sobre la celda de los pies (`feet`). Si hay cultivo: se
    /// DESTRUYE y se devuelve su etapa — 7 (maduro): el llamador suelta
    /// 1 WHEAT (SIN semillas — wiki); inmaduro: nada. Si la celda de
    /// soporte (debajo de los pies) es farmland, acumula pasos
    /// (umbral 1..10 aleatorio vía `wart_roll` con `frame` de sal) y al
    /// alcanzarlo revierte a DIRT. El clon NO tiene sneaking (decisión
    /// congelada): el pisoteo no se puede evitar (desviación
    /// documentada). Devuelve `(etapa_de_cultivo, farmland_revertida)`.
    pub fn trample(&mut self, feet: (i32, i32, i32), frame: u32) -> (Option<u8>, bool) {
        let mut crop_stage = None;
        if let Some(stage) = wheat_crop_stage(self.get(feet.0, feet.1, feet.2)) {
            crop_stage = Some(stage);
            self.set(feet.0, feet.1, feet.2, AIR);
        }
        let mut reverted = false;
        let sup = (feet.0, feet.1 - 1, feet.2);
        if is_farmland(self.get(sup.0, sup.1, sup.2)) {
            let seed = self.seed;
            let e = self
                .farm_steps
                .entry(sup)
                .or_insert_with(|| {
                    let thr = 1 + (wart_roll(seed, sup.0, sup.1, sup.2, frame) * 10.0) as u8;
                    (0, thr.clamp(1, 10))
                });
            e.0 = e.0.wrapping_add(1);
            if e.0 >= e.1 {
                reverted = true;
                self.set(sup.0, sup.1, sup.2, DIRT);
            }
        }
        (crop_stage, reverted)
    }

    /// Fase 16C (wiki Mushroom_2011: "will pop out of the ground if the
    /// light level goes above 12, water flows over them, or when pushed
    /// by a piston" + ROADMAP 16C §4): escanea las setas registradas y
    /// devuelve (quitándolas del registro) las que superan la luz 12 —
    /// el llamador (main.rs) las rompe y suelta su ítem. Cubre
    /// antorchas/fuego/cielo día-noche. Agua que fluye / pistones:
    /// documentados (ROADMAP 16C §4/§11).
    pub fn pop_bright_mushrooms(&mut self, internal_sky: u8) -> Vec<(i32, i32, i32)> {
        if self.mushrooms.is_empty() {
            return Vec::new();
        }
        let bright: Vec<(i32, i32, i32)> = self
            .mushrooms
            .iter()
            .copied()
            .filter(|&p| {
                self.get(p.0, p.1 - 1, p.2) != MYCELIUM
                    && self.light_at(p.0, p.1, p.2, internal_sky) > 12
            })
            .collect();
        for &p in bright.iter() {
            self.mushrooms.remove(&p);
        }
        bright
    }

    /// Fase 16C (wiki Huge_Mushroom_2011 rev 207867 + ROADMAP 16C §6):
    /// crece un hongo grande desde `pos` (la celda de la seta; la
    /// estructura empieza en pos+1 y la seta se consume).
    /// - **Marrón:** stalk 1×1 ×4 (y+1..y+4) + copa en y+5: 7×7 SIN las
    ///   4 esquinas (45 bloques — wiki actual; encaja en la habitación
    ///   9×9×8 de la wiki 2011).
    /// - **Roja:** stalk 1×1 ×2 (y+1..y+2) + cúpula escalonada: y+3: 5×5
    ///   (25), y+4: 3×3 (9), y+5: cruz (5) — aproximación documentada
    ///   (la wiki 2011 NO da dimensiones de copa; encaja en 7×7×6).
    /// Todas las celdas objetivo deben ser AIR (simplificación
    /// documentada vs hojas/reemplazables de la wiki actual) y dentro
    /// del tope de altura ("will not grow above the height limit").
    /// Devuelve las celdas colocadas (para la colisión con el jugador y
    /// el relight) o None si no hay espacio.
    pub fn grow_huge_mushroom(
        &mut self,
        pos: (i32, i32, i32),
        brown: bool,
    ) -> Option<Vec<((i32, i32, i32), u8)>> {
        let cap = if brown {
            MUSHROOM_BROWN_CAP
        } else {
            MUSHROOM_RED_CAP
        };
        let (x, y, z) = pos;
        let mut cells: Vec<((i32, i32, i32), u8)> = Vec::new();
        if brown {
            for dy in 1..=4 {
                cells.push(((x, y + dy, z), MUSHROOM_STALK));
            }
            for dx in -3i32..=3 {
                for dz in -3i32..=3 {
                    if dx.abs() == 3 && dz.abs() == 3 {
                        continue; // esquinas fuera (wiki actual: 45 bloques).
                    }
                    cells.push(((x + dx, y + 5, z + dz), cap));
                }
            }
        } else {
            for dy in 1..=2 {
                cells.push(((x, y + dy, z), MUSHROOM_STALK));
            }
            for dx in -2..=2 {
                for dz in -2..=2 {
                    cells.push(((x + dx, y + 3, z + dz), cap));
                }
            }
            for dx in -1..=1 {
                for dz in -1..=1 {
                    cells.push(((x + dx, y + 4, z + dz), cap));
                }
            }
            for &(dx, dz) in &[(0i32, 0i32), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                cells.push(((x + dx, y + 5, z + dz), cap));
            }
        }
        // Tope de altura + espacio libre (todo AIR; fuera del mundo
        // cuenta como ocupado).
        for &(p, _) in cells.iter() {
            if p.1 < 0 || p.1 >= WORLD_HEIGHT as i32 {
                return None;
            }
            if p.0 < 0 || p.0 >= WORLD_SIZE_X as i32 || p.2 < 0 || p.2 >= WORLD_SIZE_Z as i32 {
                return None;
            }
            if self.get(p.0, p.1, p.2) != AIR {
                return None;
            }
        }
        // La seta se consume y se coloca la estructura.
        self.set(x, y, z, AIR);
        for (p, id) in cells.iter() {
            self.set(p.0, p.1, p.2, *id);
        }
        Some(cells)
    }

    /// Fase 13C: marca TODOS los chunks como sucios. Se usa al cambiar de
    /// dimensión: las mallas guardadas en `Boot` corresponden a los
    /// chunks del otro mundo y deben reconstruirse enteras.
    pub fn mark_all_dirty(&mut self) {
        for d in self.dirty.iter_mut() {
            *d = true;
        }
    }

    /// Fase 14A (wiki Stronghold): construye los strongholds del
    /// Overworld según el layout [`World::strongholds`]. Solo lo llama
    /// [`World::new`] (generación); al cargar una partida guardada el
    /// layout se recalcula pero NO se reconstruye (los voxels ya están
    /// persistidos — las ediciones del jugador se conservan).
    pub fn build_strongholds(&mut self) {
        let centers = self.strongholds.clone();
        for &[cx, cy, cz] in &centers {
            self.build_stronghold(cx, cy, cz);
        }
    }

    /// Un stronghold: sala del portal de Stone Brick con el anillo de
    /// 12 End Portal Frames sobre una poza de lava, 2–4 corredores y
    /// antorchas. Wiki Technical blocks § End Portal Frame: el anillo
    /// es una "12 block ring shape within a room over a pool of lava".
    /// La escalera con generador de Silverfish se OMITE (este motor no
    /// tiene Silverfish — simplificación documentada en ROADMAP).
    ///
    /// Layout (todo relativo al centro `[cx, cy, cz]`, suelo en y=cy):
    /// - Sala: interior 15×15×8 (cy+1..cy+8), shell de Stone Brick
    ///   (suelo cy, techo cy+9, paredes ±8).
    /// - Poza de lava: anillo 9×9 (max(|dx|,|dz|)=4) a nivel del suelo
    ///   (FUENTE nivel 0: estable — wiki Fluid); la plataforma 7×7
    ///   central queda en Stone Brick.
    /// - Anillo: 12 END_PORTAL_FRAME en el perímetro 4×4 a y=cy+1
    ///   sobre la plataforma; el interior 2×2 queda AIR hasta la
    ///   activación (main.rs lo rellena con END_PORTAL al insertar el
    ///   ojo de Ender 12/12).
    /// - Corredores: sección 5×5 (suelo cy, interior 3×3 cy+1..cy+3,
    ///   techo cy+4), 12–24 de largo, con abertura 3×3 en la pared y
    ///   antorchas cada 6 bloques.
    fn stronghold_brick_at(&self, x: i32, y: i32, z: i32) -> u8 {
        // Fase 23 (wiki Stronghold_2011): los strongholds mezclan
        // Stone Brick, Mossy Stone Brick y Cracked Stone Brick.
        let r = hash3_f(x, y, z, self.seed ^ 0x5710);
        if r < 0.16 {
            MOSSY_STONE_BRICK
        } else if r < 0.28 {
            CRACKED_STONE_BRICK
        } else {
            STONE_BRICK
        }
    }

    fn build_stronghold(&mut self, cx: i32, cy: i32, cz: i32) {
        let seed = self.seed;
        // (1) Corredores: 2–4 direcciones deterministas (wiki
        //     Stronghold § Structure: las salas se conectan por
        //     corredores; mínimo 2 para que el stronghold sea
        //     alcanzable).
        let mut dirs: Vec<i32> = Vec::new();
        for d in 0..4i32 {
            if wart_roll(seed, cx, cz, 0, 500 + d as u32) < 0.62 {
                dirs.push(d);
            }
        }
        for d in [0, 2, 1, 3] {
            if dirs.len() >= 2 {
                break;
            }
            if !dirs.contains(&d) {
                dirs.push(d);
            }
        }
        // (2) Sala del portal: shell + interior.
        for y in cy..=(cy + 9) {
            for dz in -8..=8i32 {
                for dx in -8i32..=8 {
                    let wall = dx.abs() == 8 || dz.abs() == 8;
                    let slab = y == cy || y == cy + 9;
                    let id = if wall || slab {
                        self.stronghold_brick_at(cx + dx, y, cz + dz)
                    } else {
                        AIR
                    };
                    self.set_raw(cx + dx, y, cz + dz, id);
                }
            }
        }
        // (3) Corredores (estructura + aberturas + antorchas).
        for &d in &dirs {
            let len = 12 + (wart_roll(seed, cx, cz, 0, 600 + d as u32) * 13.0) as i32;
            let (ux, uz) = match d {
                0 => (1i32, 0i32),
                1 => (-1, 0),
                2 => (0, 1),
                _ => (0, -1),
            };
            for t in 1..=len {
                let mx = cx + ux * (8 + t);
                let mz = cz + uz * (8 + t);
                for o in -2..=2i32 {
                    let px = if ux == 0 { mx + o } else { mx };
                    let pz = if uz == 0 { mz + o } else { mz };
                    for y in cy..=(cy + 4) {
                        let id = if y == cy || y == cy + 4 || o.abs() == 2 {
                            self.stronghold_brick_at(px, y, pz)
                        } else {
                            AIR
                        };
                        self.set_raw(px, y, pz, id);
                    }
                }
            }
            // Abertura 3×3 en la pared de la sala.
            for o in -1..=1i32 {
                let wx = cx + ux * 8 + (if ux == 0 { o } else { 0 });
                let wz = cz + uz * 8 + (if uz == 0 { o } else { 0 });
                for y in (cy + 1)..=(cy + 3) {
                    self.set_raw(wx, y, wz, AIR);
                }
            }
            // Antorchas en el suelo del corredor cada 6 bloques
            // (wiki Stronghold: "Torches" iluminan la estructura).
            let mut t = 3;
            while t < len {
                let tx = cx + ux * (8 + t);
                let tz = cz + uz * (8 + t);
                self.set_raw(tx, cy + 1, tz, crate::blocks::TORCH);
                t += 6;
            }
        }
        // (4) Poza de lava alrededor de la plataforma (anillo 9×9 a
        //     nivel del suelo). Fuentes nivel 0: estables.
        for dz in -4..=4i32 {
            for dx in -4i32..=4 {
                if dx.abs().max(dz.abs()) == 4 {
                    self.set_raw(cx + dx, cy, cz + dz, crate::blocks::lava_id(0));
                }
            }
        }
        // (5) Anillo de 12 End Portal Frames (perímetro 4×4) a y=cy+1;
        //     interior 2×2 en AIR (la activación lo cambia a
        //     END_PORTAL).
        for dz in -2..=1i32 {
            for dx in -2i32..=1 {
                let edge = dx == -2 || dx == 1 || dz == -2 || dz == 1;
                let id = if edge {
                    crate::blocks::END_PORTAL_FRAME
                } else {
                    AIR
                };
                self.set_raw(cx + dx, cy + 1, cz + dz, id);
            }
        }
        // (6) Antorchas en las esquinas de la sala (sobre el suelo,
        //     fuera de la poza).
        for &(tx, tz) in &[(-6i32, -6i32), (5, -6), (-6, 5), (5, 5)] {
            self.set_raw(cx + tx, cy + 1, cz + tz, crate::blocks::TORCH);
        }
    }

    /// Fase 14A: garantiza que los strongholds EXISTAN en voxels. El
    /// Overworld generado por [`World::new`] los excava en la
    /// generación; pero los mundos guardados ANTES de la 14A (v12 y
    /// anteriores) no los tienen en sus voxels (el layout se recalcula
    /// de la semilla, pero las salas nunca se excavaron). Detección:
    /// la esquina del anillo (END_PORTAL_FRAME — irrompible, hardness
    /// -1) debe estar en (cx-2, cy+1, cz-2); si no, el stronghold se
    /// excava (y se re-calcula la luz). Lo llama el cargador
    /// (main.rs); devuelve cuántos strongholds excavó.
    pub fn ensure_strongholds(&mut self) -> usize {
        let centers = self.strongholds.clone();
        let mut carved = 0;
        for &[cx, cy, cz] in &centers {
            if self.get(cx - 2, cy + 1, cz - 2) != crate::blocks::END_PORTAL_FRAME {
                self.build_stronghold(cx, cy, cz);
                carved += 1;
            }
        }
        if carved > 0 {
            // La excavación usa `set_raw` (sin luz por celda): un
            // recálculo completo deja la sala del portal iluminada.
            self.relight_full();
        }
        carved
    }

    /// Fase 14A: el centro de la sala del portal del stronghold MÁS
    /// CERCANO a (x, z) (distancia euclídea en el plano XZ). `None` si
    /// el layout está vacío (mundos del Nether/End). Lo usa el comando
    /// IA `stronghold` y (Fase 14B) el ojo de Ender lanzado.
    pub fn nearest_stronghold(&self, x: i32, z: i32) -> Option<[i32; 3]> {
        self.strongholds
            .iter()
            .copied()
            .min_by_key(|s| {
                let dx = (s[0] - x) as i64;
                let dz = (s[2] - z) as i64;
                dx * dx + dz * dz
            })
    }

    /// Planta robles sobre la hierba de forma determinista.
    fn plant_trees(&mut self) {
        let mut z = 3usize;
        while z + 3 < WORLD_SIZE_Z {
            let mut x = 3usize;
            while x + 3 < WORLD_SIZE_X {
                let density = self.biome_at(x as i32, z as i32).tree_density();
                if density > 0.0
                    && hash2_f(x as i32, z as i32, self.seed ^ 0x7ee5) < density
                {
                    let h = self.height_at(x, z);
                    // sólo sobre hierba y con sitio
                    if h > 4
                        && (h + 8) < WORLD_HEIGHT as i32
                        && self.get(x as i32, h, z as i32) == GRASS_BLOCK
                    {
                        self.plant_one_tree(x as i32, z as i32, h);
                    }
                }
                x += 1;
            }
            z += 1;
        }
    }

    fn plant_one_tree(&mut self, x: i32, z: i32, ground: i32) {
        // altura del tronco 4..6
        let trunk_h = 4 + (hash2(x, z, self.seed ^ 0x710e) % 3) as i32;
        let top = ground + trunk_h;

        // copa: hojas en un blob alrededor de la parte superior
        for y in (top - 2)..=(top + 1) {
            let r: i32 = if y >= top { 1 } else { 2 };
            for dx in -r..=r {
                for dz in -r..=r {
                    // esquinas aleatorias de la capa ancha para forma redondeada
                    if r == 2 && dx.abs() == 2 && dz.abs() == 2 {
                        if hash3(x + dx, y, z + dz, self.seed ^ 0xea7) % 2 == 0 {
                            continue;
                        }
                    }
                    let lx = x + dx;
                    let lz = z + dz;
                    if lx < 0 || lz < 0 || lx >= WORLD_SIZE_X as i32 || lz >= WORLD_SIZE_Z as i32
                    {
                        continue;
                    }
                    if self.get(lx, y, lz) == AIR {
                        // set_raw: la generación termina con relight_full
                        // (evita recálculos locales por cada hoja/tronco).
                        self.set_raw(lx, y, lz, OAK_LEAVES);
                    }
                }
            }
        }
        // tronco (sobrescribe hojas)
        for y in (ground + 1)..=top {
            self.set_raw(x, y, z, OAK_LOG);
        }
    }

    /// Deja despejada un área 3x3 sobre la superficie en (x,z) (spawn).
    pub fn clear_spawn_area(&mut self, x: i32, z: i32) {
        let h = self.height_at(x.max(0) as usize, z.max(0) as usize);
        for dx in -1..=1 {
            for dz in -1..=1 {
                let lx = x + dx;
                let lz = z + dz;
                for y in (h + 1)..(h + 4) {
                    self.set(lx, y, lz, AIR);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_generates_within_bounds() {
        let w = World::new(WORLD_SEED);
        // La base debe ser bedrock.
        assert_eq!(w.get(0, 0, 0), BEDROCK);
        assert_eq!(w.get(100, 0, 100), BEDROCK);
        // Encima del mundo debe ser aire.
        assert_eq!(w.get(50, WORLD_HEIGHT as i32 - 1, 50), AIR);
    }

    #[test]
    fn terrain_has_surface_blocks() {
        let w = World::new(WORLD_SEED);
        // En la altura de superficie debe haber un bloque sólido (no aire).
        let mut found_solid = false;
        for x in 0..40 {
            for z in 0..40 {
                let h = w.height_at(x, z) as i32;
                if w.get(x as i32, h, z as i32) != AIR {
                    found_solid = true;
                }
                // justo encima debe ser aire (salvo árboles)
            }
        }
        assert!(found_solid);
    }

    #[test]
    fn get_set_roundtrip() {
        let mut w = World::new(WORLD_SEED);
        let (x, y, z) = (37, 40, 53);
        w.set(x, y, z, GLASS);
        assert_eq!(w.get(x, y, z), GLASS);
        w.set(x, y, z, AIR);
        assert_eq!(w.get(x, y, z), AIR);
    }

    #[test]
    fn out_of_bounds_is_air_and_solid() {
        let w = World::new(WORLD_SEED);
        assert_eq!(w.get(-1, 10, -1), AIR);
        assert_eq!(w.get(WORLD_SIZE_X as i32, 10, 0), AIR);
        assert_eq!(w.get(0, -1, 0), AIR);
        // Pero para colisiones, fuera es sólido.
        assert!(w.solid_at(-1, 10, 0));
        assert!(w.solid_at(0, -1, 0));
    }

    #[test]
    fn set_marks_dirty() {
        let mut w = World::new(WORLD_SEED);
        // limpiar todos los dirty
        for i in 0..w.chunk_count() {
            w.clear_dirty(i);
        }
        assert!(!w.is_dirty(0));
        // editar un bloque interior del chunk 0 no debe marcar vecinos
        w.set(1, 5, 1, STONE);
        assert!(w.is_dirty(0));
    }

    #[test]
    fn trees_planted() {
        let w = World::new(WORLD_SEED);
        let mut logs = 0;
        for x in 0..WORLD_SIZE_X as i32 {
            for z in 0..WORLD_SIZE_Z as i32 {
                for y in 0..WORLD_HEIGHT as i32 {
                    if w.get(x, y, z) == OAK_LOG {
                        logs += 1;
                    }
                }
            }
        }
        assert!(logs > 0, "se esperaban árboles generados");
    }

    #[test]
    fn oceans_and_lava_pockets_generated() {
        // Fase 11 (wiki Water/Lava): el mundo generado tiene océanos (fuentes
        // de agua bajo el nivel del mar) y bolsas de magma selladas en los
        // niveles 1..=10 ("Molten rock primarily occurs as magma in large
        // pools deep underground, on levels 1 through 10").
        let w = World::new(WORLD_SEED);
        let mut water = 0;
        let mut lava = 0;
        for x in 0..WORLD_SIZE_X as i32 {
            for z in 0..WORLD_SIZE_Z as i32 {
                for y in 1..=SEA_LEVEL {
                    if w.get(x, y, z) == water_id(0) {
                        water += 1;
                    }
                }
                for y in 1..=10 {
                    if w.get(x, y, z) == lava_id(0) {
                        lava += 1;
                    }
                }
            }
        }
        assert!(water > 0, "se esperaban océanos generados");
        assert!(lava > 0, "se esperaban bolsas de magma subterráneas");
    }

    // --- Fase 13C: generación del Nether (wiki The Nether) ---

    #[test]
    fn nether_generation_is_deterministic_and_distinct() {
        // "A second map": misma forma, generación propia y determinista
        // (semilla derivada WORLD_SEED ^ NETHER_SEED_XOR).
        let a = World::new_nether(World::nether_seed(WORLD_SEED));
        let b = World::new_nether(World::nether_seed(WORLD_SEED));
        for i in 0..a.chunk_count() {
            assert_eq!(a.chunk_data(i), b.chunk_data(i), "chunk {} difiere", i);
        }
        assert!(a.dim == Dim::Nether && b.dim == Dim::Nether);
        // Distinto del Overworld con la misma semilla principal.
        let ow = World::new(WORLD_SEED);
        assert_ne!(
            a.chunk_data(0),
            ow.chunk_data(0),
            "el Nether no es el Overworld"
        );
    }

    #[test]
    fn nether_has_bedrock_floor_and_ceiling() {
        // Wiki The Nether: bedrock en el fondo Y en el techo ("the very
        // bottom ... and the very top").
        let w = World::new_nether(World::nether_seed(WORLD_SEED));
        let top = WORLD_HEIGHT as i32 - 1;
        for x in 0..WORLD_SIZE_X as i32 {
            for z in 0..WORLD_SIZE_Z as i32 {
                assert_eq!(w.get(x, 0, z), BEDROCK, "suelo en ({},{})", x, z);
                assert_eq!(w.get(x, top, z), BEDROCK, "techo en ({},{})", x, z);
            }
        }
    }

    #[test]
    fn nether_lava_sea_fills_low_caves() {
        // Wiki The Nether: "lava ocean" abajo — todo aire por debajo del
        // nivel se rellena con lava fuente (nivel <= NETHER_LAVA_LEVEL).
        let w = World::new_nether(World::nether_seed(WORLD_SEED));
        let mut lava_sources = 0usize;
        for x in 0..WORLD_SIZE_X as i32 {
            for z in 0..WORLD_SIZE_Z as i32 {
                for y in 1..=NETHER_LAVA_LEVEL {
                    let b = w.get(x, y, z);
                    assert_ne!(b, AIR, "aire bajo el nivel de lava en ({},{},{})", x, y, z);
                    if b == lava_id(0) {
                        lava_sources += 1;
                    }
                }
            }
        }
        assert!(lava_sources > 1000, "se esperaba un océano de lava");
    }

    #[test]
    fn nether_composition_matches_wiki() {
        // Wiki The Nether: masa de NETHERRACK cuevable, parches de
        // GRAVEL y SOUL SAND, racimos de GLOWSTONE, "patches of
        // ... natural Fires" (Fase 13D) y FORTALEZAS de Nether Brick
        // (Fase 13D); y NO hay forma natural de poner hierba, agua,
        // árboles ni menas ("Normal World Mobs ... will not spawn"; la
        // generación no trae hierba, árboles ni mineral de cuarzo —
        // wiki Halloween Update).
        let w = World::new_nether(World::nether_seed(WORLD_SEED));
        let mut netherrack = 0usize;
        let mut gravel = 0usize;
        let mut soul_sand = 0usize;
        let mut glowstone = 0usize;
        let mut fire = 0usize;
        let mut nether_brick = 0usize;
        for x in 0..WORLD_SIZE_X as i32 {
            for z in 0..WORLD_SIZE_Z as i32 {
                for y in 0..WORLD_HEIGHT as i32 {
                    let b = w.get(x, y, z);
                    match b {
                        NETHERRACK => netherrack += 1,
                        GRAVEL => gravel += 1,
                        SOUL_SAND => soul_sand += 1,
                        GLOWSTONE => glowstone += 1,
                        // Fase 13D: fuego natural + fortalezas.
                        FIRE => fire += 1,
                        NETHER_BRICK | NETHER_BRICK_FENCE => nether_brick += 1,
                        NETHER_WART | MONSTER_SPAWNER => nether_brick += 1,
                        AIR | BEDROCK => {}
                        // Fase 16C (wiki Mushroom_2011: las setas son
                        // "more readily available in ... the Nether
                        // due to its low light conditions"): el
                        // worldgen del Nether siembra setas sobre el
                        // netherrack expuesto (~1/150).
                        MUSHROOM_BROWN | MUSHROOM_RED => {}
                        _ => {
                            // Lava (29..=32) permitida; TODO lo demás
                            // (hierba, tierra, madera, menas, agua...)
                            // no debe existir en el Nether.
                            assert!(
                                is_lava(b),
                                "bloque prohibido {} en ({},{},{})",
                                b,
                                x,
                                y,
                                z
                            );
                        }
                    }
                }
            }
        }
        assert!(netherrack > 500_000, "masa de netherrack: {}", netherrack);
        assert!(gravel > 0, "parches de grava (wiki The Nether)");
        assert!(soul_sand > 0, "parches de arena de almas (wiki The Nether)");
        assert!(glowstone > 0, "racimos de glowstone (wiki The Nether)");
        // Fase 13D: fuego natural (wiki The Nether: "natural Fires")
        // y al menos una fortaleza con su Nether Brick.
        assert!(fire > 0, "fuego natural (wiki The Nether)");
        assert!(nether_brick > 0, "fortalezas de Nether Brick");
        assert!(!w.fortresses.is_empty(), "registro de fortalezas");
        assert!(!w.spawners.is_empty(), "generadores de la fortaleza");
    }

    #[test]
    fn fortalezas_deterministas_y_registro() {
        // Las fortalezas derivan de la semilla (NO se persisten): dos
        // mundos con la misma semilla tienen el mismo plano, y
        // in_fortress reconoce el volumen de cada una.
        let seed = World::nether_seed(WORLD_SEED);
        let w1 = World::new_nether(seed);
        let w2 = World::new_nether(seed);
        assert_eq!(w1.fortresses, w2.fortresses, "plan determinista");
        assert!(!w1.fortresses.is_empty(), "la semilla del juego genera fortalezas");
        for b in w1.fortresses.iter() {
            let cx = (b[0] + b[3]) / 2;
            let cy = (b[1] + b[4]) / 2;
            let cz = (b[2] + b[5]) / 2;
            assert!(w1.in_fortress(cx, cy, cz), "el centro cuenta");
        }
        assert!(!w1.in_fortress(-10, -10, -10), "fuera del mundo: fuera");
        // Los voxel de la fortaleza SON deterministas (mismo punto).
        let b = w1.fortresses[0];
        let (cx, cz) = ((b[0] + b[3]) / 2, (b[2] + b[5]) / 2);
        for y in b[1]..=b[4] {
            assert_eq!(w1.get(cx, y, cz), w2.get(cx, y, cz));
        }
    }

    #[test]
    fn wart_y_spawner_sincronizan_registros() {
        // world.set sincroniza los registros paralelos: NETHER_WART ->
        // etapa 0; MONSTER_SPAWNER -> temporizador 200+rand(0..599)
        // (wiki Monster Spawner); cualquier otra transición los borra.
        let mut w = World::new(WORLD_SEED);
        w.clear_spawn_area(96, 96);
        let gy = w.height_at(96, 96);
        w.set(96, gy + 1, 96, NETHER_WART);
        assert_eq!(w.warts.get(&(96, gy + 1, 96)), Some(&0), "etapa inicial");
        w.set(96, gy + 2, 96, MONSTER_SPAWNER);
        let t = w.spawners.get(&(96, gy + 2, 96)).copied().expect("registro");
        assert!((200..800).contains(&t), "temporizador 200+0..599: {}", t);
        // Romperlos los borra del registro.
        w.set(96, gy + 1, 96, AIR);
        w.set(96, gy + 2, 96, AIR);
        assert!(!w.warts.contains_key(&(96, gy + 1, 96)));
        assert!(!w.spawners.contains_key(&(96, gy + 2, 96)));
    }

    #[test]
    fn wart_crece_solamente_en_el_nether() {
        // Wiki Nether Wart: "will grow through three distinct stages"
        // y "only grow whilst you are in the Nether".
        // (1) Overworld: NO crece.
        let mut ow = World::new(WORLD_SEED);
        ow.clear_spawn_area(96, 96);
        let gy = ow.height_at(96, 96);
        ow.set(96, gy + 1, 96, NETHER_WART);
        for _ in 0..2000 {
            ow.tick_warts();
        }
        assert_eq!(ow.warts.get(&(96, gy + 1, 96)), Some(&0), "en el Overworld no crece");
        // (2) Nether: crece hasta la etapa final (2) y se queda.
        let mut ne = World::new_nether(World::nether_seed(WORLD_SEED));
        // Un wart suelto sobre netherrack (el registro manda, no el
        // soporte: el soporte se exige al COLOCAR, ver do_place).
        let pos = (100, 30, 100);
        ne.set_raw(pos.0, pos.1 - 1, pos.2, NETHERRACK);
        ne.set_raw(pos.0, pos.1, pos.2, NETHER_WART);
        ne.warts.insert(pos, 0);
        for _ in 0..30_000 {
            ne.tick_warts();
        }
        let stage = ne.warts.get(&pos).copied().expect("sigue registrado");
        assert!(stage >= 1, "crece en el Nether (etapa {})", stage);
        assert!(stage <= 2, "tope de 3 etapas (wiki)");
        // La etapa final no progresa más.
        ne.warts.insert(pos, 2);
        for _ in 0..5000 {
            ne.tick_warts();
        }
        assert_eq!(ne.warts.get(&pos), Some(&2), "etapa final estable");
    }

    #[test]
    fn fortaleza_tiene_jardin_de_warts_y_generador() {
        // Wiki Nether Fortress: habitaciones con "Soul Sand at sides
        // ... with Nether Wart growing on it" y "Rooms with Blaze
        // spawners". Los warts naturales nacen sobre arena de almas y
        // los generadores viven dentro del volumen de la fortaleza.
        let w = World::new_nether(World::nether_seed(WORLD_SEED));
        assert!(!w.warts.is_empty(), "jardín de warts generado");
        for &(x, y, z) in w.warts.keys() {
            assert_eq!(
                w.get(x, y - 1, z),
                SOUL_SAND,
                "wart sobre arena de almas en ({},{},{})",
                x,
                y,
                z
            );
        }
        assert!(!w.spawners.is_empty(), "generador de blaze generado");
        for &(x, y, z) in w.spawners.keys() {
            assert_eq!(w.get(x, y, z), MONSTER_SPAWNER, "voxel coherente");
            assert!(w.in_fortress(x, y, z), "dentro de la fortaleza");
        }
    }

    // ------------------------------------------------------------------
    // Fase 14A — Dim / Stronghold / End (wiki The End, Stronghold,
    // Technical blocks § End Portal Frame).
    // ------------------------------------------------------------------

    #[test]
    fn dim_enum_roundtrip() {
        for d in Dim::ALL {
            assert_eq!(Dim::from_u8(d.as_u8()), d);
            assert_eq!(Dim::ALL[d.index()], d);
        }
        // Valores defensivos: fuera de rango cuenta como Overworld.
        assert_eq!(Dim::from_u8(3), Dim::Overworld);
        assert_eq!(Dim::from_u8(255), Dim::Overworld);
        assert_eq!(Dim::Overworld.name(), "overworld");
        assert_eq!(Dim::Nether.name(), "nether");
        assert_eq!(Dim::End.name(), "end");
    }

    #[test]
    fn stronghold_layout_is_deterministic_and_spread() {
        let a = stronghold_layout(WORLD_SEED);
        let b = stronghold_layout(WORLD_SEED);
        assert_eq!(a, b, "el layout es determinista");
        assert_eq!(a.len(), 2, "DOS strongholds (adaptación del wiki)");
        for &[x, y, z] in &a {
            assert_eq!(y, STRONGHOLD_FLOOR_Y);
            assert!((40..=151).contains(&x) && (40..=151).contains(&z), "dentro del mundo con margen");
        }
        // Lados opuestos del centro: distancia >= 100 (nunca se
        // solapan: apertura máxima 2×32 por stronghold).
        let dx = (a[0][0] - a[1][0]) as i64;
        let dz = (a[0][2] - a[1][2]) as i64;
        assert!((dx * dx + dz * dz) >= 100 * 100, "strongholds separados");
        // Semilla distinta -> layout distinto (con alta probabilidad).
        let c = stronghold_layout(WORLD_SEED + 1);
        assert_ne!(a, c, "la semilla mueve los strongholds");
    }

    #[test]
    fn stronghold_portal_room_has_frame_ring_over_lava() {
        // Wiki Technical blocks § End Portal Frame: "12 block ring
        // shape within a room over a pool of lava".
        let w = World::new(WORLD_SEED);
        assert_eq!(w.strongholds.len(), 2);
        for &[cx, cy, cz] in &w.strongholds {
            // Anillo: 12 END_PORTAL_FRAME en el perímetro 4×4 (y=cy+1).
            let mut frames = 0;
            for dz in -2..=1i32 {
                for dx in -2..=1 {
                    let edge = dx == -2 || dx == 1 || dz == -2 || dz == 1;
                    let id = w.get(cx + dx, cy + 1, cz + dz);
                    if edge {
                        assert_eq!(id, END_PORTAL_FRAME, "marco en ({},{})", cx + dx, cz + dz);
                        frames += 1;
                    } else {
                        assert_eq!(id, AIR, "interior 2x2 vacío antes de activar");
                    }
                }
            }
            assert_eq!(frames, 12, "12 marcos");
            // Poza de lava: anillo 9×9 (fuentes nivel 0, estables).
            for dz in -4..=4i32 {
                for dx in -4..=4 {
                    let id = w.get(cx + dx, cy, cz + dz);
                    if dx.abs().max(dz.abs()) == 4 {
                        assert_eq!(id, crate::blocks::lava_id(0), "lava fuente en el anillo");
                    } else {
                        assert!(crate::blocks::is_stone_brick(id), "plataforma de Stone Brick");
                    }
                }
            }
            // Shell de la sala: paredes y techos de la familia Stone
            // Brick (Fase 23: mezcla Stone Brick / Mossy / Cracked).
            assert!(crate::blocks::is_stone_brick(w.get(cx + 8, cy + 4, cz)), "pared este");
            assert!(crate::blocks::is_stone_brick(w.get(cx - 8, cy + 4, cz)), "pared oeste");
            assert!(crate::blocks::is_stone_brick(w.get(cx, cy + 9, cz)), "techo");
            assert!(crate::blocks::is_stone_brick(w.get(cx, cy, cz)), "suelo bajo el interior del anillo");
            assert!(crate::blocks::is_stone_brick(w.get(cx + 6, cy, cz + 6)), "suelo de la sala");
            // Interior de la sala respirable.
            assert_eq!(w.get(cx + 6, cy + 4, cz + 6), AIR, "interior");
            // Antorchas en las esquinas (luz > 0 junto a ellas).
            assert_eq!(w.get(cx - 6, cy + 1, cz - 6), crate::blocks::TORCH);
        }
    }

    #[test]
    fn stronghold_corridors_connect_to_the_room() {
        // Los corredores salen de las paredes con abertura 3×3 y
        // estructura de Stone Brick (wiki Stronghold § Structure).
        let w = World::new(WORLD_SEED);
        let mut corridors = 0;
        for &[cx, cy, cz] in &w.strongholds {
            for d in 0..4i32 {
                let (ux, uz) = match d {
                    0 => (1i32, 0i32),
                    1 => (-1, 0),
                    2 => (0, 1),
                    _ => (0, -1),
                };
                // ¿Hay corredor? La estructura a t=1 existe si la
                // dirección se eligió: comprobamos el suelo a 9+1 de
                // la pared... (t=1 -> cx+ux*9).
                let floor = w.get(cx + ux * 9, cy, cz + uz * 9);
                if !crate::blocks::is_stone_brick(floor) {
                    continue;
                }
                corridors += 1;
                // Interior del corredor (3×3) aire + techo/paredes.
                assert_eq!(w.get(cx + ux * 12, cy + 2, cz + uz * 12), AIR, "interior");
                assert!(crate::blocks::is_stone_brick(w.get(cx + ux * 12, cy + 4, cz + uz * 12)), "techo");
                // Abertura en la pared.
                assert_eq!(w.get(cx + ux * 8, cy + 2, cz + uz * 8), AIR, "abertura");
            }
        }
        assert!(corridors >= 4, "al menos 2 corredores por stronghold ({})", corridors);
    }

    #[test]
    fn nearest_stronghold_picks_the_closer_one() {
        let w = World::new(WORLD_SEED);
        let [a, b] = [w.strongholds[0], w.strongholds[1]];
        let near_a = w.nearest_stronghold(a[0], a[2]).unwrap();
        assert_eq!(near_a, a);
        let mid_x = (a[0] + b[0]) / 2;
        let mid_z = (a[2] + b[2]) / 2;
        let near = w.nearest_stronghold(mid_x, mid_z).unwrap();
        assert!(near == a || near == b, "siempre hay uno nearby");
    }

    #[test]
    fn end_generation_is_deterministic_with_island_and_platform() {
        // Wiki The End: el End es "a third map" — void + isla de End
        // Stone + plataforma de llegada de obsidiana.
        let a = World::new_end(WORLD_SEED);
        let b = World::new_end(WORLD_SEED);
        for i in 0..a.chunk_count() {
            assert_eq!(a.chunk_data(i), b.chunk_data(i), "chunk {} difiere", i);
        }
        assert!(a.dim == Dim::End);
        let c = (WORLD_SIZE_X / 2) as i32;
        // Isla: End Stone en el centro (superficie y=44).
        assert_eq!(a.get(c, 44, c), END_STONE, "isla de End Stone");
        assert_eq!(a.get(c, 36, c), END_STONE, "núcleo de la isla");
        // Void: aire lejos de la isla y bajo ella.
        assert_eq!(a.get(4, 30, 4), AIR, "void");
        assert_eq!(a.get(c, 10, c), AIR, "bajo la isla");
        // Plataforma de llegada 5×5 de obsidiana en END_PLATFORM_Y.
        for dz in -2..=2i32 {
            for dx in -2..=2 {
                assert_eq!(
                    a.get(c + dx, END_PLATFORM_Y, c + dz),
                    OBSIDIAN,
                    "plataforma en ({},{})",
                    c + dx,
                    c + dz
                );
            }
        }
        // La aparición cae SOBRE la plataforma (pies en y+1).
        let p = end_arrival_pos();
        assert_eq!(
            a.get(p.x.floor() as i32, (p.y - 1.0) as i32, p.z.floor() as i32),
            OBSIDIAN,
            "suelo de llegada"
        );
        // Picos de obsidiana: al menos uno sobre la isla.
        let mut spikes = 0;
        for y in 45..WORLD_HEIGHT as i32 {
            for z in (c - 22)..=(c + 22) {
                for x in (c - 22)..=(c + 22) {
                    if a.get(x, y, z) == OBSIDIAN && !(x - c).abs() <= 2 && !(z - c).abs() <= 2 {
                        spikes += 1;
                    }
                }
            }
        }
        assert!(spikes > 0, "picos de obsidiana generados");
    }

    #[test]
    fn from_chunks_dim_recomputes_layouts() {
        // Al cargar: el layout de strongholds/fortalezas se recalcula
        // de la semilla (no se persiste).
        let ow = World::from_chunks_dim(WORLD_SEED, vec![[AIR; CHUNK_AREA]; CHUNKS_X * CHUNKS_Z], Dim::Overworld);
        assert_eq!(ow.dim, Dim::Overworld);
        assert_eq!(ow.strongholds, stronghold_layout(WORLD_SEED));
        let ne = World::from_chunks_dim(
            World::nether_seed(WORLD_SEED),
            vec![[AIR; CHUNK_AREA]; CHUNKS_X * CHUNKS_Z],
            Dim::Nether,
        );
        assert_eq!(ne.fortresses.len(), World::new_nether(World::nether_seed(WORLD_SEED)).fortresses.len());
        let en = World::from_chunks_dim(WORLD_SEED, vec![[AIR; CHUNK_AREA]; CHUNKS_X * CHUNKS_Z], Dim::End);
        assert!(en.strongholds.is_empty() && en.fortresses.is_empty());
    }

    // -------------------------------------------------------------------------
    // Fase 14C — pilares del End (wiki The End: "obsidian pillars ...
    // Ender Crystal on top of them").
    // -------------------------------------------------------------------------

    #[test]
    fn end_pillar_layout_determinista_y_separado() {
        // Misma semilla → misma disposición; 1..=8 pilares; separación
        // ≥ 3 entre pilares y de la plataforma de llegada; radio 8–18.
        let a = end_pillar_layout(WORLD_SEED);
        let b = end_pillar_layout(WORLD_SEED);
        assert_eq!(a, b, "determinista");
        assert!(!a.is_empty() && a.len() <= 8, "entre 1 y 8 pilares: {}", a.len());
        println!("[end] pilares de la semilla {}: {}", WORLD_SEED, a.len());
        let cx = (WORLD_SIZE_X / 2) as i32;
        let cz = (WORLD_SIZE_Z / 2) as i32;
        for &(px, pz, h) in &a {
            assert!((12..=18).contains(&h), "altura 12..18: {}", h);
            assert!(
                !((px - cx).abs() <= 3 && (pz - cz).abs() <= 3),
                "fuera de la plataforma de llegada"
            );
            let r = (((px - cx) * (px - cx) + (pz - cz) * (pz - cz)) as f32).sqrt();
            assert!(r >= 5.0 && r <= 20.0, "radio 8..18 (margen): {:.1}", r);
            for &(ox, oz, _) in &a {
                if (px, pz) != (ox, oz) {
                    assert!(
                        (px - ox).abs() >= 3 || (pz - oz).abs() >= 3,
                        "separación >= 3 entre pilares"
                    );
                }
            }
        }
    }

    #[test]
    fn generate_end_decor_pone_obsidiana_y_remate() {
        // Cada pilar generable: columna de obsidiana sobre la
        // superficie + remate de bedrock; la celda del cristal queda
        // AIR (un cristal vivo se representa con ella NO-bedrock).
        let mut w = World::new_end(WORLD_SEED);
        w.generate_end_decor(w.seed());
        let cells = w.end_pillar_crystal_cells(w.seed());
        assert!(!cells.is_empty());
        for (px, pz, h) in end_pillar_layout(w.seed()) {
            let sy = w.end_surface_y(px, pz);
            if sy < 0 {
                continue; // fuera de la isla: ni pilar ni celda.
            }
            let h = h.min(WORLD_HEIGHT as i32 - 3 - sy);
            if h < 1 {
                continue;
            }
            assert_eq!(w.get(px, sy + 1, pz), crate::blocks::OBSIDIAN, "base del pilar");
            assert_eq!(w.get(px, sy + h, pz), crate::blocks::OBSIDIAN, "tope del pilar");
            assert_eq!(w.get(px, sy + h + 1, pz), crate::blocks::BEDROCK, "remate");
            assert_eq!(w.get(px, sy + h + 2, pz), crate::blocks::AIR, "celda del cristal");
        }
        // Todas las celdas de cristal existen y están sobre bedrock.
        for (cx, cy, cz) in &cells {
            assert_eq!(w.get(*cx, *cy - 1, *cz), crate::blocks::BEDROCK);
        }
    }

    #[test]
    fn end_decor_es_perezoso_e_idempotente() {
        // La generación solo ocurre si se llama (flag `end_decor` del
        // guardado): sin llamarla, NO hay pilares.
        let w = World::new_end(WORLD_SEED);
        let cells = w.end_pillar_crystal_cells(w.seed());
        for (cx, cy, cz) in &cells {
            // Sin decorado: bajo la celda del cristal no hay remate.
            assert_ne!(w.get(*cx, *cy - 1, *cz), crate::blocks::BEDROCK);
        }
    }

    // -------------------------------------------------------------------------
    // Fase 15A — caña de azúcar (wiki Sugar Cane): registro, crecimiento
    // determinista, altura máxima 3 y desregistro al romper.
    // -------------------------------------------------------------------------

    #[test]
    fn cane_crecimiento_determinista() {
        let mut w = World::new(WORLD_SEED);
        // Columna sobre un pedestal de DIRT en el aire (y=30, por encima
        // de la superficie ~23): el crecimiento solo exige AIRE encima —
        // la regla de soporte/agua (wiki Sugar Cane) se aplica al
        // COLOCAR (main.rs), no al tick de crecimiento.
        let (bx, bz) = (100i32, 100i32);
        w.set(bx, 30, bz, crate::blocks::DIRT);
        w.set(bx, 31, bz, crate::blocks::SUGAR_CANE);
        assert!(w.canes.contains(&(bx, 31, bz)), "colocar caña la registra");

        // El temporizador es determinista (wiki: ≈1/6400 por tick): se
        // busca el PRIMER salt en que `wart_roll` pasa el umbral y se
        // ajusta `cane_tick` para que el siguiente tick use ese salt.
        let first_pass = |x: i32, y: i32, z: i32, from: u32| -> u32 {
            let mut s = from;
            while wart_roll(WORLD_SEED, x, y, z, s) >= 1.0 / 6400.0 {
                s += 1;
            }
            s
        };

        // h=1 → h=2.
        let s1 = first_pass(bx, 31, bz, 1);
        w.cane_tick = (s1 - 1) as u64;
        w.tick_cane();
        assert_eq!(w.get(bx, 32, bz), crate::blocks::SUGAR_CANE, "crece a h=2");

        // h=2 → h=3 (la base de la columna sigue siendo (bx,31,bz)).
        let s2 = first_pass(bx, 31, bz, s1 + 1);
        w.cane_tick = (s2 - 1) as u64;
        w.tick_cane();
        assert_eq!(w.get(bx, 33, bz), crate::blocks::SUGAR_CANE, "crece a h=3");

        // Altura máxima (wiki: "grows to a maximum height of three
        // blocks"): con h=3 NUNCA sale h=4 (la comprobación h>=3 ocurre
        // ANTES del tirada — determinista).
        w.cane_tick = 0;
        for _ in 0..200 {
            w.tick_cane();
        }
        assert_eq!(w.get(bx, 34, bz), crate::blocks::AIR, "altura máxima 3");

        // Sin AIRE encima no crece (aunque la tirada fuera favorable).
        w.set(bx, 30, bz + 2, crate::blocks::DIRT);
        w.set(bx, 31, bz + 2, crate::blocks::SUGAR_CANE);
        w.set(bx, 32, bz + 2, crate::blocks::DIRT); // tapa la columna.
        let s3 = first_pass(bx, 31, bz + 2, 1);
        w.cane_tick = (s3 - 1) as u64;
        w.tick_cane();
        // La celda encima del tramo superior (y=32) SIGUE siendo el
        // bloque que la tapa: el crecimiento la hubiera pisado con
        // SUGAR_CANE solo si hubiera aire.
        assert_eq!(
            w.get(bx, 32, bz + 2),
            crate::blocks::DIRT,
            "sin aire encima no crece"
        );

        // Romper el tramo INFERIOR de caña desregistra TODA su columna
        // (los tramos superiores quedan flotando sin tickearse) pero
        // NO toca la columna vecina (misma x, otro z).
        w.set(bx, 31, bz, crate::blocks::AIR);
        assert!(!w.canes.contains(&(bx, 31, bz)));
        assert!(!w.canes.contains(&(bx, 32, bz)));
        assert!(!w.canes.contains(&(bx, 33, bz)));
        assert!(w.canes.contains(&(bx, 31, bz + 2)), "columna vecina intacta");

        // Al cargar (from_chunks → scan_registries) la caña VIVA del
        // mundo vuelve a registrarse para seguir creciendo.
        let chunks: Vec<[u8; CHUNK_AREA]> =
            (0..w.chunk_count()).map(|i| *w.chunk_data(i)).collect();
        let w2 = World::from_chunks(WORLD_SEED, chunks);
        assert!(
            w2.canes.contains(&(bx, 31, bz + 2)),
            "la caña guardada se re-registra al cargar"
        );
    }

    // -------------------------------------------------------------------------
    // Fase 16C — melones + hongos (wiki Melon_2011, Melon_Seeds_2011
    // rev 196960, Mushroom_2011 rev 207675, Huge_Mushroom_2011 rev
    // 207867): worldgen, crecimiento determinista de tallos, "pop" de
    // setas por luz, sitio de plantación y formas del hongo grande.
    // -------------------------------------------------------------------------

    #[test]
    fn fase16c_worldgen_mushrooms_y_melones() {
        // Overworld (ROADMAP 16C §3): setas bajo las copas (wiki
        // Mushroom_2011: "under low-light conditions such as those
        // found under trees") + parches de melón (DESVIACIÓN
        // documentada: en 1.0 el melón es solo de granja y el clon no
        // tiene minas).
        let w = World::new(WORLD_SEED);
        let mut mushrooms = 0usize;
        let mut melons = 0usize;
        for z in 0..WORLD_SIZE_Z as i32 {
            for x in 0..WORLD_SIZE_X as i32 {
                for y in 0..WORLD_HEIGHT as i32 {
                    let b = w.get(x, y, z);
                    if b == crate::blocks::MUSHROOM_BROWN || b == crate::blocks::MUSHROOM_RED {
                        mushrooms += 1;
                        // Sustrato de worldgen: hierba debajo.
                        assert_eq!(
                            w.get(x, y - 1, z),
                            crate::blocks::GRASS_BLOCK,
                            "seta de worldgen en ({},{},{})",
                            x,
                            y,
                            z
                        );
                        // Las setas de worldgen NO se registran para
                        // el "pop" (la luz derrama bajo las copas y
                        // poppearían de inmediato — ROADMAP 16C §3).
                        assert!(!w.mushrooms.contains(&(x, y, z)));
                    } else if b == crate::blocks::MELON {
                        melons += 1;
                    }
                }
            }
        }
        assert!(mushrooms > 0, "el worldgen siembra setas");
        assert!(melons > 0, "el worldgen siembra parches de melón");
        // Mundo nuevo: registro de "pop" vacío (sin entradas fantasma).
        assert_eq!(w.mushrooms.len(), 0);

        // Nether: setas sobre netherrack expuesto (wiki Mushroom_2011:
        // "more readily available in ... the Nether due to its low
        // light conditions").
        let wn = World::new_nether(World::nether_seed(WORLD_SEED));
        let mut nether_mushrooms = 0usize;
        for z in 0..WORLD_SIZE_Z as i32 {
            for x in 0..WORLD_SIZE_X as i32 {
                for y in 0..WORLD_HEIGHT as i32 {
                    let b = wn.get(x, y, z);
                    if b == crate::blocks::MUSHROOM_BROWN || b == crate::blocks::MUSHROOM_RED {
                        nether_mushrooms += 1;
                        assert_eq!(wn.get(x, y - 1, z), crate::blocks::NETHERRACK);
                        // Sin registro (mismo criterio; algunas
                        // quedarían junto a lava/glowstone con luz > 12).
                        assert!(!wn.mushrooms.contains(&(x, y, z)));
                    }
                }
            }
        }
        assert!(nether_mushrooms > 0, "el Nether siembra setas");
    }

    #[test]
    fn fase16c_tallo_pop_sitio_y_hongos_grandes() {
        let mut w = World::new(WORLD_SEED);
        // Pedestales elevados (y=45, por encima del terreno ~35): sin
        // agua cerca (mult=1 en los dados) y sin interferencias.

        // (a) Tallo de melón: joven→maduro y maduro→melon, con las
        //     tiradas deterministas de `wart_roll` (mismo patrón que
        //     el test de caña). `tick_stem` incrementa `stem_tick`
        //     ANTES de tirar: la iteración k usa salt=k (joven) y
        //     salt=k+7 (maduro).
        let (bx, bz) = (105i32, 105i32);
        for dx in -1..=1 {
            for dz in -1..=1 {
                w.set(bx + dx, 45, bz + dz, crate::blocks::DIRT);
            }
        }
        w.set(bx, 46, bz, crate::blocks::MELON_STEM);
        // `World::set` lo registra en etapa JOVEN.
        assert_eq!(w.stems.get(&(bx, 46, bz)), Some(&0));
        let roll = |salt: u32| wart_roll(WORLD_SEED, bx, 46, bz, salt);
        // Joven → maduro: PRIMER salt ≥ 1 que pasa 1/200.
        let mut s1 = 1u32;
        while roll(s1) >= 1.0 / 200.0 {
            s1 += 1;
        }
        w.stem_tick = 0;
        for _ in 0..s1 {
            w.tick_stem();
        }
        assert_eq!(w.stems.get(&(bx, 46, bz)), Some(&1), "madura en el salt {s1}");
        // Maduro → melón: PRIMER salt ≥ 8 que pasa 1/24000 (la tirada
        // usa salt+7; ~24000 iteraciones esperadas — el rango wiki
        // 10-30 min lo cubre).
        let mut s2 = 8u32;
        while roll(s2) >= 1.0 / 24000.0 {
            s2 += 1;
        }
        w.stem_tick = 0;
        let mut melons_ady = 0usize;
        for _ in 0..(s2 - 7) {
            w.tick_stem();
            melons_ady = [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .filter(|&&(dx, dz)| w.get(bx + dx, 45, bz + dz) == crate::blocks::MELON)
                .count();
        }
        assert_eq!(melons_ady, 1, "el tallo maduro generó UN melón");
        // "the stem will not grow any more melons until the melon is
        // removed": con el melón puesto, más ticks NO generan otro.
        w.stem_tick = 0;
        for _ in 0..2000 {
            w.tick_stem();
        }
        assert_eq!(
            [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .filter(|&&(dx, dz)| w.get(bx + dx, 45, bz + dz) == crate::blocks::MELON)
                .count(),
            1,
            "sin un melón adyacente no crece otro"
        );
        // Romper el melón deja la celda AIR (el revertido
        // farmland→dirt de la wiki exige trazabilidad "crecido en
        // granja" — sin metadata, desviación documentada).
        w.set(bx + 1, 45, bz, crate::blocks::AIR);

        // (b) "Pop" de setas por luz (wiki Mushroom_2011: "will pop
        //     out of the ground if the light level goes above 12").
        let (mx, mz) = (144i32, 144i32);
        w.set(mx, 45, mz, crate::blocks::DIRT);
        w.set(mx, 46, mz, crate::blocks::MUSHROOM_BROWN);
        assert!(w.mushrooms.contains(&(mx, 46, mz)));
        // De noche (cielo interno 0): luz final 0 → NO hace pop.
        assert!(w.pop_bright_mushrooms(0).is_empty());
        assert!(w.mushrooms.contains(&(mx, 46, mz)));
        // De día (cielo interno 15, sky geométrica 15): luz 15 > 12 →
        // POP (sale del registro; el llamador la rompe y suelta).
        let popped = w.pop_bright_mushrooms(15);
        assert!(popped.contains(&(mx, 46, mz)));
        assert!(!w.mushrooms.contains(&(mx, 46, mz)));
        // El pop lo rompe el LLAMADOR (el voxel sigue): se vacía y se
        // re-registra para el siguiente caso.
        w.set(mx, 46, mz, crate::blocks::AIR);
        w.set(mx, 46, mz, crate::blocks::MUSHROOM_BROWN);
        assert!(w.mushrooms.contains(&(mx, 46, mz)));
        // Con una fuente de bloque (glowstone 15) hace pop TAMBIÉN de
        // noche (antorcha/fuego — misma mecánica).
        w.set(mx + 1, 46, mz, crate::blocks::GLOWSTONE);
        assert!(w.pop_bright_mushrooms(0).contains(&(mx, 46, mz)));
        w.set(mx + 1, 46, mz, crate::blocks::AIR);
        // CABINA cerrada (techo + paredes: la luz de cielo derrama
        // también en HORIZONTAL bajo un techo suelto): con cielo
        // interno 15 la luz final es 0 → NO hace pop (así sobreviven
        // las setas oscuras del jugador).
        w.set(mx, 46, mz, crate::blocks::MUSHROOM_RED);
        for y in 47..=52 {
            w.set(mx, y, mz, crate::blocks::STONE);
        }
        for &(wx, wz) in &[
            (mx + 1, mz),
            (mx - 1, mz),
            (mx, mz + 1),
            (mx, mz - 1),
        ] {
            w.set(wx, 46, wz, crate::blocks::STONE);
        }
        assert!(w.pop_bright_mushrooms(15).is_empty());
        // Con una antorcha dentro de la celda vecina... la luz de
        // bloque atraviesa la pared? NO (opaca) → sigue sin pop; pero
        // abriendo la pared sí: la seta pops con la luz del día.
        w.set(mx + 1, 46, mz, crate::blocks::AIR);
        assert!(w.pop_bright_mushrooms(15).contains(&(mx, 46, mz)));
        // El registro se sincroniza al romper (world.set(AIR)).
        w.set(mx, 46, mz, crate::blocks::AIR);
        assert!(!w.mushrooms.contains(&(mx, 46, mz)));

        // (c) Sitio de plantación (wiki Mushroom_2011: "planted on the
        //     ground in light levels below 13").
        let (sx, sz) = (150i32, 150i32);
        let h = w.height_at(sx as usize, sz as usize);
        // Celdas explícitas (la columna pudo tener un árbol): sustrato
        // GRASS en h, celda de la seta en h+1 con cielo abierto.
        w.set(sx, h, sz, crate::blocks::GRASS_BLOCK);
        w.set(sx, h + 1, sz, crate::blocks::AIR);
        let pos = (sx, h + 1, sz);
        // Superficie de hierba, cielo abierto: de noche (0) SÍ, de día
        // (15) NO.
        assert!(w.mushroom_site_ok(pos, 0));
        assert!(!w.mushroom_site_ok(pos, 15));
        // Cabina cerrada (techo + paredes: el derrama HORIZONTAL de la
        // luz de cielo alcanzaría una celda abierta al mismo nivel):
        // sky 0 → con cielo interno 15 la luz final es 0 → SÍ se
        // puede plantar.
        w.set(sx, h + 2, sz, crate::blocks::STONE);
        for &(wx, wz) in &[
            (sx + 1, sz),
            (sx - 1, sz),
            (sx, sz + 1),
            (sx, sz - 1),
        ] {
            w.set(wx, h + 1, wz, crate::blocks::STONE);
        }
        assert!(w.mushroom_site_ok(pos, 15));
        // Sustrato inválido (piedra debajo): NO.
        w.set(sx, h, sz, crate::blocks::STONE);
        assert!(!w.mushroom_site_ok(pos, 0));
        // Netherrack como sustrato (aproximación documentada).
        w.set(sx, h, sz, crate::blocks::NETHERRACK);
        assert!(w.mushroom_site_ok(pos, 0));

        // (d) Formas del hongo grande (wiki Huge_Mushroom_2011 rev
        //     207867 + ROADMAP 16C §6).
        //     MARRÓN: stalk 1×1 ×4 + copa 7×7 SIN esquinas (45) = 49.
        let (gx, gz) = (120i32, 120i32);
        w.set(gx, 45, gz, crate::blocks::DIRT);
        w.set(gx, 46, gz, crate::blocks::MUSHROOM_BROWN);
        let cells = w.grow_huge_mushroom((gx, 46, gz), true).unwrap();
        assert_eq!(cells.len(), 49, "marrón: 4 stalk + 45 copa");
        assert_eq!(w.get(gx, 46, gz), crate::blocks::AIR, "la seta se consume");
        for dy in 1..=4 {
            assert_eq!(w.get(gx, 46 + dy, gz), crate::blocks::MUSHROOM_STALK);
        }
        let mut cap = 0usize;
        for dx in -3i32..=3 {
            for dz in -3i32..=3 {
                let corner = dx.abs() == 3 && dz.abs() == 3;
                let b = w.get(gx + dx, 51, gz + dz);
                if corner {
                    assert_eq!(b, crate::blocks::AIR, "esquina fuera");
                } else if b == crate::blocks::MUSHROOM_BROWN_CAP {
                    cap += 1;
                }
            }
        }
        assert_eq!(cap, 45, "copa 7×7 sin las 4 esquinas");
        // ROJA: stalk ×2 + cúpula 25+9+5 = 41.
        let (rx, rz) = (132i32, 120i32);
        w.set(rx, 45, rz, crate::blocks::DIRT);
        w.set(rx, 46, rz, crate::blocks::MUSHROOM_RED);
        let cells_r = w.grow_huge_mushroom((rx, 46, rz), false).unwrap();
        assert_eq!(cells_r.len(), 41, "roja: 2 stalk + 39 cúpula");
        assert_eq!(w.get(rx, 46, rz), crate::blocks::AIR);
        assert_eq!(w.get(rx, 47, rz), crate::blocks::MUSHROOM_STALK);
        assert_eq!(w.get(rx, 48, rz), crate::blocks::MUSHROOM_STALK);
        assert_eq!(
            w.get(rx, 49, rz),
            crate::blocks::MUSHROOM_RED_CAP,
            "centro de la cúpula 5×5"
        );
        // 5×5 en y=49:
        let mut c5 = 0usize;
        for dx in -2..=2 {
            for dz in -2..=2 {
                if w.get(rx + dx, 49, rz + dz) == crate::blocks::MUSHROOM_RED_CAP {
                    c5 += 1;
                }
            }
        }
        assert_eq!(c5, 25);
        // Cruz en y=51 (centro + NSEW = 5):
        let cross = [
            (rx, 51, rz),
            (rx + 1, 51, rz),
            (rx - 1, 51, rz),
            (rx, 51, rz + 1),
            (rx, 51, rz - 1),
        ];
        assert!(cross
            .iter()
            .all(|&(x, y, z)| w.get(x, y, z) == crate::blocks::MUSHROOM_RED_CAP));
        // Sin espacio (todas las celdas AIR): NO crece.
        w.set(gx + 5, 48, gz, crate::blocks::STONE);
        w.set(gx + 5, 47, gz, crate::blocks::MUSHROOM_BROWN);
        assert!(w.grow_huge_mushroom((gx + 5, 47, gz), true).is_none());
        // Tope de altura: y+5 ≥ WORLD_HEIGHT → NO crece.
        let near_top = WORLD_HEIGHT as i32 - 5;
        w.set(160, near_top, 160, crate::blocks::MUSHROOM_BROWN);
        assert!(w.grow_huge_mushroom((160, near_top, 160), true).is_none());
    }

    // ---- Fase 16E: variantes de bloque (ROADMAP 16E §3) ----

    #[test]
    fn fase16e_variants_lifecycle() {
        let mut w = World::new(WORLD_SEED);
        let (x, y, z) = (100, 40, 100);
        // Defecto: sin entrada → 0 (orientación +X / mitad inferior).
        assert_eq!(w.variant_at(x, y, z), 0);
        // set() de una ESCALERA: no necesita variante → nada que
        // borrar; set_variant la fija explícitamente (patrón do_place).
        w.set(x, y, z, crate::blocks::WOOD_STAIRS);
        w.set_variant(x, y, z, 2);
        assert_eq!(w.variant_at(x, y, z), 2);
        // Sustituir por otro bloque NO-variante borra la entrada.
        w.set(x, y, z, crate::blocks::AIR);
        assert_eq!(w.variant_at(x, y, z), 0);
        assert!(!w.variants.contains_key(&(x, y, z)));
        // Una LOSA SIMPLE conserva la entrada al re-colocarse la
        // misma losa (do_place fija la nueva variante después).
        w.set(x, y, z, crate::blocks::STONE_SLAB);
        w.set_variant(x, y, z, 1);
        assert_eq!(w.variant_at(x, y, z), 1);
        w.set(x, y, z, crate::blocks::WOOD_SLAB); // misma familia
        w.set_variant(x, y, z, 0);
        assert_eq!(w.variant_at(x, y, z), 0);
        // Una LOSA DOBLE no necesita variante: cualquier transición
        // que la coloque/rompa deja la celda sin entrada.
        w.set(x, y, z, crate::blocks::STONE_DOUBLE_SLAB);
        w.set_variant(x, y, z, 1); // (defensivo: do_place nunca lo llama)
        w.set(x, y, z, crate::blocks::AIR);
        assert!(!w.variants.contains_key(&(x, y, z)));
        // Escalera → losa doble: la entrada vieja se borra al pisar
        // el bloque nuevo (no-variante).
        w.set(x, y, z, crate::blocks::COBBLE_STAIRS);
        w.set_variant(x, y, z, 3);
        w.set(x, y, z, crate::blocks::COBBLE_DOUBLE_SLAB);
        assert!(!w.variants.contains_key(&(x, y, z)));
    }

    // ---- Fase 18A: agricultura (ROADMAP 18A §3) ----

    /// Hooks de `World::set`: cultivo y farmland se registran al
    /// colocarse y se desregistran al romperse/reemplazarse; los
    /// temporizadores runtime (secado/decaimiento/pasos) se limpian.
    #[test]
    fn fase18a_registros_cultivo_farmland() {
        let mut w = World::new(WORLD_SEED);
        let (x, y, z) = (100, 40, 100);
        // Farmland DRY → registro.
        w.set(x, y, z, crate::blocks::FARMLAND_DRY);
        assert!(w.farmlands.contains(&(x, y, z)));
        assert!(!w.crops.contains(&(x, y, z)));
        // Cultivo etapa 0 encima → registro de cultivo (la etapa
        // viaja en el ID del bloque).
        w.set(x, y + 1, z, crate::blocks::WHEAT_CROP_0);
        assert!(w.crops.contains(&(x, y + 1, z)));
        // Crecer de etapa NO desregistra (el hook re-inserta).
        w.set(x, y + 1, z, crate::blocks::WHEAT_CROP_7);
        assert!(w.crops.contains(&(x, y + 1, z)));
        assert_eq!(
            crate::blocks::wheat_crop_stage(w.get(x, y + 1, z)),
            Some(7)
        );
        // Romper el cultivo → desregistro; la farmland SOBREVIVE.
        w.set(x, y + 1, z, crate::blocks::AIR);
        assert!(!w.crops.contains(&(x, y + 1, z)));
        assert!(w.farmlands.contains(&(x, y, z)));
        // Temporizadores runtime: se acumulan a mano y se limpian al
        // desregistrarse la farmland.
        w.farm_timers.insert((x, y, z), (0, 5));
        w.farm_steps.insert((x, y, z), (1, 3));
        w.set(x, y, z, crate::blocks::DIRT);
        assert!(!w.farmlands.contains(&(x, y, z)));
        assert!(!w.farm_timers.contains_key(&(x, y, z)));
        assert!(!w.farm_steps.contains_key(&(x, y, z)));
    }

    /// Geometría de hidratación (ROADMAP 18A §3.4): agua en
    /// Chebyshev ≤4 horizontal, mismo nivel o +1, IGNORANDO bloques
    /// intermedios. Lejos / por debajo / en diagonal correcta.
    #[test]
    fn fase18a_hidratacion_geometria() {
        let mut w = World::new(WORLD_SEED);
        // (a) MISMO NIVEL a distancia 4 (esquina del cuadrado).
        let (fx, fy, fz) = (100, 40, 100);
        w.set(fx, fy, fz, crate::blocks::FARMLAND_DRY);
        w.set(fx + 4, fy, fz, crate::blocks::WATER_BASE);
        // (b) NIVEL +1 (agua una capa ARRIBA de la farmland).
        let (bx, bz) = (110, 110);
        w.set(bx, 40, bz, crate::blocks::FARMLAND_DRY);
        w.set(bx + 2, 41, bz + 2, crate::blocks::WATER_BASE);
        // (c) NIVEL −1 (agua DEBAJO) → NO hidrata.
        let (cx, cz) = (120, 100);
        w.set(cx, 40, cz, crate::blocks::FARMLAND_DRY);
        w.set(cx + 2, 39, cz, crate::blocks::WATER_BASE);
        // (d) Distancia Chebyshev 5 → NO hidrata.
        let (dx2, dz2) = (130, 110);
        w.set(dx2, 40, dz2, crate::blocks::FARMLAND_DRY);
        w.set(dx2 + 5, 40, dz2, crate::blocks::WATER_BASE);
        // (e) Bloque INTERMEDIO (tierra entre el agua y la
        // farmland) → se ignora (wiki: «within 4 blocks», sin
        // línea de visión — decisión congelada).
        let (ex, ez) = (140, 100);
        w.set(ex, 40, ez, crate::blocks::FARMLAND_DRY);
        w.set(ex + 2, 40, ez, crate::blocks::DIRT);
        w.set(ex + 4, 40, ez, crate::blocks::WATER_BASE);
        w.tick_crops(false, 15);
        assert_eq!(w.get(fx, fy, fz), crate::blocks::FARMLAND_WET, "(a) Chebyshev 4");
        assert_eq!(w.get(bx, 40, bz), crate::blocks::FARMLAND_WET, "(b) nivel +1");
        assert_eq!(w.get(cx, 40, cz), crate::blocks::FARMLAND_DRY, "(c) nivel −1 NO");
        assert_eq!(w.get(dx2, 40, dz2), crate::blocks::FARMLAND_DRY, "(d) lejos NO");
        assert_eq!(w.get(ex, 40, ez), crate::blocks::FARMLAND_WET, "(e) intermedio ignorado");
        // La lluvia con cielo abierto hidrata SIN agua (celda a
        // mediodía: luz final ≥ 13).
        let (rx, rz) = (150, 110);
        w.set(rx, 40, rz, crate::blocks::FARMLAND_DRY);
        w.tick_crops(true, 15);
        assert_eq!(w.get(rx, 40, rz), crate::blocks::FARMLAND_WET, "lluvia + cielo");
    }

    /// Secado (ROADMAP 18A §3.4): la farmland WET sin agua ni lluvia
    /// pasa a DRY tras FARM_DRY_TICKS (12000); si el agua vuelve el
    /// temporizador se reinicia.
    #[test]
    fn fase18a_secado_12000_ticks() {
        let mut w = World::new(WORLD_SEED);
        let (x, y, z) = (100, 40, 100);
        w.set(x, y, z, crate::blocks::FARMLAND_DRY);
        w.set(x + 2, y, z, crate::blocks::WATER_BASE);
        w.tick_crops(false, 15);
        assert_eq!(w.get(x, y, z), crate::blocks::FARMLAND_WET);
        // El agua desaparece → empieza el conteo de secado.
        w.set(x + 2, y, z, crate::blocks::AIR);
        for i in 1..crate::World::FARM_DRY_TICKS {
            w.tick_crops(false, 15);
            if i == crate::World::FARM_DRY_TICKS - 1 {
                assert_eq!(w.get(x, y, z), crate::blocks::FARMLAND_WET, "aún WET antes del tope");
            }
        }
        w.tick_crops(false, 15); // tick 12000
        assert_eq!(w.get(x, y, z), crate::blocks::FARMLAND_DRY, "seca a DRY a los 12000");
        // Reinicio del temporizador: volver a mojar cancela el conteo.
        w.set(x + 2, y, z, crate::blocks::WATER_BASE);
        w.tick_crops(false, 15);
        assert_eq!(w.get(x, y, z), crate::blocks::FARMLAND_WET);
        w.set(x + 2, y, z, crate::blocks::AIR);
        for _ in 0..(crate::World::FARM_DRY_TICKS - 100) {
            w.tick_crops(false, 15);
        }
        assert_eq!(w.get(x, y, z), crate::blocks::FARMLAND_WET, "el agua que volvió reinició el temporizador");
    }

    /// Decaimiento (ROADMAP 18A §3.5): farmland DRY SIN cultivo 12000
    /// ticks → DIRT; CON cultivo no decae; bloque sólido encima →
    /// DIRT inmediato.
    #[test]
    fn fase18a_decaimiento_farmland() {
        let mut w = World::new(WORLD_SEED);
        // (a) DRY vacía → decae a los 12000.
        let (x, y, z) = (100, 40, 100);
        w.set(x, y, z, crate::blocks::FARMLAND_DRY);
        for _ in 0..(crate::World::FARM_DECAY_TICKS - 1) {
            w.tick_crops(false, 15);
        }
        assert_eq!(w.get(x, y, z), crate::blocks::FARMLAND_DRY, "aún DRY antes del tope");
        w.tick_crops(false, 15);
        assert_eq!(w.get(x, y, z), crate::blocks::DIRT, "decae a DIRT a los 12000");
        // (b) DRY CON cultivo → NO decae.
        let (cx, cz) = (110, 110);
        w.set(cx, 40, cz, crate::blocks::FARMLAND_DRY);
        w.set(cx, 41, cz, crate::blocks::WHEAT_CROP_0);
        for _ in 0..(crate::World::FARM_DECAY_TICKS + 1000) {
            w.tick_crops(false, 15);
        }
        assert!(
            crate::blocks::is_farmland(w.get(cx, 40, cz)),
            "con cultivo no decae"
        );
        // (c) Bloque sólido encima → DIRT inmediato.
        let (sx, sz) = (120, 110);
        w.set(sx, 40, sz, crate::blocks::FARMLAND_DRY);
        w.set(sx, 41, sz, crate::blocks::STONE);
        w.tick_crops(false, 15);
        assert_eq!(w.get(sx, 40, sz), crate::blocks::DIRT, "sólido encima → DIRT");
    }

    /// Crecimiento determinista (ROADMAP 18A §3.3): dado cada 100
    /// ticks con luz ≥ 9 — hidratada p=1/34 alcanza la etapa 7; seca
    /// p=1/100 (más lenta, VALOR RELLENO); dos mundos idénticos con
    /// la misma semilla crecen IGUAL; con luz < 9 NO crece.
    #[test]
    fn fase18a_crecimiento_determinista() {
        // Mundo A: cultivo HIDRATADO (agua junto a la farmland).
        let mut a = World::new(WORLD_SEED);
        let (x, y, z) = (100, 40, 100);
        a.set(x, y, z, crate::blocks::FARMLAND_DRY);
        a.set(x + 2, y, z, crate::blocks::WATER_BASE);
        a.tick_crops(false, 15); // hidrata → WET
        assert_eq!(a.get(x, y, z), crate::blocks::FARMLAND_WET);
        a.set(x, y + 1, z, crate::blocks::WHEAT_CROP_0);
        // Mundo B idéntico (misma semilla y celdas).
        let mut b = World::new(WORLD_SEED);
        b.set(x, y, z, crate::blocks::FARMLAND_DRY);
        b.set(x + 2, y, z, crate::blocks::WATER_BASE);
        b.tick_crops(false, 15);
        b.set(x, y + 1, z, crate::blocks::WHEAT_CROP_0);
        // Cultivo SECO (sin agua) en una celda aparte de cada mundo.
        let (dx, dz) = (110, 110);
        a.set(dx, 40, dz, crate::blocks::FARMLAND_DRY);
        a.set(dx, 41, dz, crate::blocks::WHEAT_CROP_0);
        b.set(dx, 40, dz, crate::blocks::FARMLAND_DRY);
        b.set(dx, 41, dz, crate::blocks::WHEAT_CROP_0);
        // Cultivo a oscuras (luz de cielo 0, sin antorchas) → no crece.
        let (nx, nz) = (120, 110);
        a.set(nx, 40, nz, crate::blocks::FARMLAND_DRY);
        a.set(nx, 41, nz, crate::blocks::WHEAT_CROP_0);
        // 240000 ticks (2400 dados): hidratado (p=1/34, esperanza
        // 3400 ticks/etapa × 7 ≈ 23800) Y seco (p=1/100, esperanza
        // ~70000 ticks para 7 etapas) maduran — los dados son
        // deterministas por semilla.
        let mut hydrated_at = None;
        let mut dry_at = None;
        for i in 1..=240_000u32 {
            a.tick_crops(false, 15);
            b.tick_crops(false, 15);
            if hydrated_at.is_none()
                && crate::blocks::wheat_crop_stage(a.get(x, y + 1, z)) == Some(7)
            {
                hydrated_at = Some(i);
            }
            if dry_at.is_none() && crate::blocks::wheat_crop_stage(a.get(dx, 41, dz)) == Some(7) {
                dry_at = Some(i);
            }
            // Determinismo: los dos mundos siempre igual.
            assert_eq!(
                a.get(x, y + 1, z),
                b.get(x, y + 1, z),
                "determinismo hidratado en el tick {}",
                i
            );
            assert_eq!(
                a.get(dx, 41, dz),
                b.get(dx, 41, dz),
                "determinismo seco en el tick {}",
                i
            );
        }
        assert!(hydrated_at.is_some(), "el hidratado madura a etapa 7");
        assert!(dry_at.is_some(), "el seco también madura (más lento)");
        // A oscuras (internal_sky = 0): luz 0 < 9 → etapa 0 intacta.
        // (OJO: el bucle anterior usó internal_sky=15; ahora se
        // comprueba la puerta de luz con un mundo aparte.)
        let mut c = World::new(WORLD_SEED);
        c.set(nx, 40, nz, crate::blocks::FARMLAND_DRY);
        c.set(nx, 41, nz, crate::blocks::WHEAT_CROP_0);
        for _ in 0..5_000 {
            c.tick_crops(false, 0);
        }
        assert_eq!(
            crate::blocks::wheat_crop_stage(c.get(nx, 41, nz)),
            Some(0),
            "luz < 9 no crece"
        );
    }

    /// Pisoteo (ROADMAP 18A §3.6; wiki Wheat_2011: «They only drop
    /// wheat if the crop was fully grown»): el cultivo maduro se
    /// destruye y el llamador suelta 1 WHEAT (etapa 7); el inmaduro
    /// se destruye SIN trigo; la farmland de soporte acumula pasos
    /// (umbral 1..10) y revierte a DIRT.
    #[test]
    fn fase18a_pisoteo() {
        let mut w = World::new(WORLD_SEED);
        // (a) Cultivo MADURO sobre farmland: se destruye (etapa 7 →
        //     el llamador suelta WHEAT) y la farmland acumula pasos
        //     hasta revertir.
        let (x, y, z) = (100, 40, 100);
        w.set(x, y, z, crate::blocks::FARMLAND_DRY);
        w.set(x, y + 1, z, crate::blocks::WHEAT_CROP_7);
        let (stage, _) = w.trample((x, y + 1, z), 0);
        assert_eq!(stage, Some(7), "etapa madura devuelta al llamador");
        assert_eq!(w.get(x, y + 1, z), crate::blocks::AIR, "cultivo destruido");
        // Umbral determinista (wart_roll con frame=0): 1..=10.
        let thr = (1 + (crate::world::wart_roll(w.seed, x, y, z, 0) * 10.0) as u8).clamp(1, 10);
        // Segundos pisotones sobre la farmland desnuda: revierte a lo
        // más a los 10 pasos (umbral máximo).
        let mut reverted = false;
        for _ in 0..10 {
            let (_, rev) = w.trample((x, y + 1, z), 0);
            if rev {
                reverted = true;
                break;
            }
        }
        assert!(reverted, "la farmland revierte en ≤10 pasos (umbral {})", thr);
        assert_eq!(w.get(x, y, z), crate::blocks::DIRT, "farmland → DIRT");
        assert!(!w.farm_steps.contains_key(&(x, y, z)), "pasos limpiados");
        // (b) Cultivo INMADURO: se destruye, etapa < 7 (el llamador
        //     NO suelta trigo — wiki).
        let (cx, cz) = (110, 100);
        w.set(cx, 40, cz, crate::blocks::FARMLAND_DRY);
        w.set(cx, 41, cz, crate::blocks::WHEAT_CROP_3);
        let (stage, _) = w.trample((cx, 41, cz), 7);
        assert_eq!(stage, Some(3));
        assert_eq!(w.get(cx, 41, cz), crate::blocks::AIR);
        // (c) Cultivo sin farmland debajo (piedra): se destruye y la
        //     piedra NO se ve afectada.
        let (sx, sz) = (120, 100);
        w.set(sx, 40, sz, crate::blocks::STONE);
        w.set(sx, 41, sz, crate::blocks::WHEAT_CROP_0);
        let (stage, rev) = w.trample((sx, 41, sz), 0);
        assert_eq!(stage, Some(0));
        assert!(!rev);
        assert_eq!(w.get(sx, 40, sz), crate::blocks::STONE);
        // (d) Farmland desnuda (sin cultivo): solo pasos.
        let (fx, fz) = (130, 100);
        w.set(fx, 40, fz, crate::blocks::FARMLAND_WET);
        let (stage, rev) = w.trample((fx, 41, fz), 0);
        assert_eq!(stage, None, "sin cultivo no hay etapa");
        if rev {
            // Umbral 1: el primer pisotón ya revierte.
            assert_eq!(w.get(fx, 40, fz), crate::blocks::DIRT);
            assert!(!w.farm_steps.contains_key(&(fx, 40, fz)));
        } else {
            assert_eq!(w.get(fx, 40, fz), crate::blocks::FARMLAND_WET);
            assert!(w.farm_steps.contains_key(&(fx, 40, fz)));
        }
    }

    /// Worldgen de hierva alta (ROADMAP 18A §3.9): TALL_GRASS en la
    /// superficie (GRASS debajo), determinista entre mundos con la
    /// misma semilla y AUSENTE en el Nether.
    #[test]
    fn fase18a_worldgen_tall_grass() {
        let count_tall = |w: &World| -> usize {
            let mut n = 0usize;
            for z in 0..crate::world::WORLD_SIZE_Z as i32 {
                for x in 0..crate::world::WORLD_SIZE_X as i32 {
                    for y in 0..crate::world::WORLD_HEIGHT as i32 {
                        if w.get(x, y, z) == crate::blocks::TALL_GRASS {
                            n += 1;
                        }
                    }
                }
            }
            n
        };
        let w1 = World::new(WORLD_SEED);
        let w2 = World::new(WORLD_SEED);
        let n1 = count_tall(&w1);
        let n2 = count_tall(&w2);
        assert_eq!(n1, n2, "determinismo del worldgen");
        // ~15% de las celdas elegibles: deben existir miles.
        assert!(n1 > 1000, "hierva alta worldgen ({} celdas)", n1);
        // Muestra: debajo de cada TALL_GRASS hay GRASS_BLOCK (la
        // superficie) — se comprueban las 5 primeras celdas.
        let mut checked = 0usize;
        'outer: for z in 0..crate::world::WORLD_SIZE_Z as i32 {
            for x in 0..crate::world::WORLD_SIZE_X as i32 {
                for y in 1..crate::world::WORLD_HEIGHT as i32 {
                    if w1.get(x, y, z) == crate::blocks::TALL_GRASS {
                        assert_eq!(
                            w1.get(x, y - 1, z),
                            crate::blocks::GRASS_BLOCK,
                            "hierva alta solo sobre superficie de hierba"
                        );
                        checked += 1;
                        if checked >= 5 {
                            break 'outer;
                        }
                    }
                }
            }
        }
        // El Nether NO tiene hierva alta (worldgen solo Overworld).
        let ne = World::new_nether(World::nether_seed(WORLD_SEED));
        assert_eq!(count_tall(&ne), 0, "sin hierva alta en el Nether");
    }

    /// Fase 19 (ROADMAP 19 §3.6; wiki Flower_2011: las flores «appear
    /// to spawn randomly in clusters on grass tiles» + Pumpkin_2011:
    /// «an uncommon block that appears on grass ... found alone or in
    /// groups»): flores y calabazas en la superficie del Overworld.
    #[test]
    fn fase19_worldgen_flores_calabazas() {
        let count = |w: &World, id: u8| -> usize {
            let mut n = 0usize;
            for z in 0..WORLD_SIZE_Z as i32 {
                for x in 0..WORLD_SIZE_X as i32 {
                    for y in 0..WORLD_HEIGHT as i32 {
                        if w.get(x, y, z) == id {
                            n += 1;
                        }
                    }
                }
            }
            n
        };
        let w1 = World::new(WORLD_SEED);
        let w2 = World::new(WORLD_SEED);
        // Determinismo del worldgen (mismo seed → mismo reparto).
        for id in [ROSE, DANDELION, PUMPKIN] {
            assert_eq!(count(&w1, id), count(&w2, id), "determinismo {id}");
        }
        // Población: flores ~4% de las celdas elegibles (~miles) y
        // calabaza ~1/250 («uncommon» — decenas/cientos).
        let roses = count(&w1, ROSE);
        let dands = count(&w1, DANDELION);
        let pumpkins = count(&w1, PUMPKIN);
        assert!(roses > 100, "rosas worldgen ({roses})");
        assert!(dands > 100, "dientes de león worldgen ({dands})");
        assert!(pumpkins > 10, "calabazas worldgen ({pumpkins})");
        // Muestra de sustrato: debajo de cada flor/calabaza hay
        // GRASS_BLOCK (superficie) — las 5 primeras de cada tipo.
        let mut checked = [0usize; 3];
        'outer: for z in 0..WORLD_SIZE_Z as i32 {
            for x in 0..WORLD_SIZE_X as i32 {
                for y in 1..WORLD_HEIGHT as i32 {
                    let b = w1.get(x, y, z);
                    let k = if b == ROSE {
                        0
                    } else if b == DANDELION {
                        1
                    } else if b == PUMPKIN {
                        2
                    } else {
                        continue;
                    };
                    assert_eq!(
                        w1.get(x, y - 1, z),
                        GRASS_BLOCK,
                        "{b} solo sobre superficie de hierba"
                    );
                    checked[k] += 1;
                    if checked.iter().all(|&c| c >= 5) {
                        break 'outer;
                    }
                }
            }
        }
        assert!(checked.iter().all(|&c| c >= 5), "muestra completa");
        // Las calabazas de worldgen llevan orientación aleatoria
        // registrada (variante 0..=3 — la cara tallada mira a un
        // lado u otro; el jugador la reorienta al recolocarla).
        let mut pumpkin_variants = 0usize;
        for ((vx, vy, vz), v) in w1.variants.iter() {
            if w1.get(*vx, *vy, *vz) == PUMPKIN {
                assert!(*v < 4, "variante de calabaza en rango");
                pumpkin_variants += 1;
            }
        }
        assert_eq!(
            pumpkin_variants, pumpkins,
            "cada calabaza worldgen tiene variante"
        );
        // El Nether NO tiene flores ni calabazas (worldgen solo
        // Overworld — sin biombres el clon las siembra uniformes).
        let ne = World::new_nether(World::nether_seed(WORLD_SEED));
        assert_eq!(count(&ne, ROSE), 0);
        assert_eq!(count(&ne, DANDELION), 0);
        assert_eq!(count(&ne, PUMPKIN), 0);
    }

    /// Fase 22A (ROADMAP 22A §3.2; wiki Cactus_2011: «found naturally
    /// on Sand» + «air on all four sides»): columnas de cactus sobre
    /// la superficie SAND de las regiones sandy del Overworld.
    #[test]
    fn fase22a_worldgen_cactus() {
        let count = |w: &World, id: u8| -> usize {
            let mut n = 0usize;
            for z in 0..WORLD_SIZE_Z as i32 {
                for x in 0..WORLD_SIZE_X as i32 {
                    for y in 0..WORLD_HEIGHT as i32 {
                        if w.get(x, y, z) == id {
                            n += 1;
                        }
                    }
                }
            }
            n
        };
        let w1 = World::new(WORLD_SEED);
        let w2 = World::new(WORLD_SEED);
        // Determinismo del worldgen (mismo seed → mismas columnas).
        assert_eq!(
            count(&w1, CACTUS),
            count(&w2, CACTUS),
            "determinismo del cactus worldgen"
        );
        let n = count(&w1, CACTUS);
        assert!(n > 0, "cactus en el worldgen ({n} celdas)");
        // Muestra (5 primeras celdas de cactus): la base de la
        // columna descansa sobre SAND y las 4 vecindades horizontales
        // de CADA nivel son AIR (condición de colocación del
        // worldgen — dos columnas de cactus nunca son vecinas al
        // mismo nivel).
        let mut checked = 0usize;
        'outer: for z in 0..WORLD_SIZE_Z as i32 {
            for x in 0..WORLD_SIZE_X as i32 {
                for y in 1..WORLD_HEIGHT as i32 {
                    if w1.get(x, y, z) != CACTUS {
                        continue;
                    }
                    // Solo la BASE de cada columna (abajo no hay cactus).
                    if w1.get(x, y - 1, z) == CACTUS {
                        continue;
                    }
                    assert_eq!(
                        w1.get(x, y - 1, z),
                        SAND,
                        "cactus solo sobre arena (base en y={y})"
                    );
                    for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        // Toda la columna de ese nivel.
                        let mut yy = y;
                        while w1.get(x, yy, z) == CACTUS {
                            assert_eq!(
                                w1.get(x + dx, yy, z + dz),
                                AIR,
                                "vecino horizontal AIR en ({},{},{})",
                                x + dx,
                                yy,
                                z + dz
                            );
                            yy += 1;
                        }
                    }
                    checked += 1;
                    if checked >= 5 {
                        break 'outer;
                    }
                }
            }
        }
        assert!(checked >= 1, "muestra de columnas completada");
        // El Nether y el End NO tienen cactus (worldgen solo
        // Overworld).
        let ne = World::new_nether(World::nether_seed(WORLD_SEED));
        assert_eq!(count(&ne, CACTUS), 0);
        let end = World::new_end(WORLD_SEED);
        assert_eq!(count(&end, CACTUS), 0);
    }

    /// Fase 19 (ROADMAP 19 §3.4): el tallo de calabaza es el ESPEJO
    /// exacto del de melón (16C §5) — registro al colocar, crecimiento
    /// joven→maduro p=1/200 por tick y fruto (PUMPKIN, no MELON) con
    /// p=1/24000 en suelo adyacente, con la regla «un solo fruto hasta
    /// recogerlo». Mismas tiradas deterministas de `wart_roll`.
    #[test]
    fn fase19_tallo_calabaza_espejo_melon() {
        let mut w = World::new(WORLD_SEED);
        // Pedestal elevado (y=45, por encima del terreno ~23): sin
        // agua cerca (mult=1) e interferencias de worldgen impossibles.
        let (bx, bz) = (110i32, 110i32);
        for dx in -1..=1 {
            for dz in -1..=1 {
                w.set(bx + dx, 45, bz + dz, DIRT);
            }
        }
        w.set(bx, 46, bz, PUMPKIN_STEM);
        // `World::set` lo registra en etapa JOVEN (mismo registro que
        // el tallo de melón).
        assert_eq!(w.stems.get(&(bx, 46, bz)), Some(&0));
        let roll = |salt: u32| wart_roll(WORLD_SEED, bx, 46, bz, salt);
        // Joven → maduro: PRIMER salt ≥ 1 que pasa 1/200.
        let mut s1 = 1u32;
        while roll(s1) >= 1.0 / 200.0 {
            s1 += 1;
        }
        w.stem_tick = 0;
        for _ in 0..s1 {
            w.tick_stem();
        }
        assert_eq!(w.stems.get(&(bx, 46, bz)), Some(&1), "madura en el salt {s1}");
        // Maduro → CALABAZA (no melón): PRIMER salt ≥ 8 que pasa
        // 1/24000 (la tirada usa salt+7).
        let mut s2 = 8u32;
        while roll(s2) >= 1.0 / 24000.0 {
            s2 += 1;
        }
        w.stem_tick = 0;
        let mut pumpkins_ady = 0usize;
        for _ in 0..(s2 - 7) {
            w.tick_stem();
            pumpkins_ady = [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .filter(|&&(dx, dz)| w.get(bx + dx, 45, bz + dz) == PUMPKIN)
                .count();
        }
        assert_eq!(pumpkins_ady, 1, "el tallo maduro generó UNA calabaza");
        // La calabaza generada lleva variante (0..=3) — el fruto del
        // tallo se coloca con `set`, que conserva la variante previa
        // (la celda estaba vacía → variante 0 por defecto al leer).
        // «no crece más hasta recogerla»: con la calabaza puesta, más
        // ticks NO generan otra.
        w.stem_tick = 0;
        for _ in 0..2000 {
            w.tick_stem();
        }
        assert_eq!(
            [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .filter(|&&(dx, dz)| w.get(bx + dx, 45, bz + dz) == PUMPKIN)
                .count(),
            1,
            "sin una calabaza adyacente no crece otra"
        );
        // Regression: el tallo de MELÓN sigue generando MELON (la
        // rama por tipo de bloque no rompió el espejo). Tiradas
        // deterministas de `wart_roll` (mismo patrón que 16C).
        let (mx, mz) = (115i32, 115i32);
        for dx in -1..=1 {
            for dz in -1..=1 {
                w.set(mx + dx, 45, mz + dz, DIRT);
            }
        }
        w.set(mx, 46, mz, MELON_STEM);
        assert_eq!(w.stems.get(&(mx, 46, mz)), Some(&0));
        w.stems.insert((mx, 46, mz), 1); // maduro directamente
        let mroll = |salt: u32| wart_roll(WORLD_SEED, mx, 46, mz, salt);
        let mut ms = 8u32;
        while mroll(ms) >= 1.0 / 24000.0 {
            ms += 1;
        }
        w.stem_tick = 0;
        for _ in 0..(ms - 7) {
            w.tick_stem();
        }
        let melons_ady = [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .filter(|&&(dx, dz)| w.get(mx + dx, 45, mz + dz) == MELON)
            .count();
        assert_eq!(melons_ady, 1, "el tallo de melón sigue dando melones");
    }
    // -- Mejora 5: biomas, cuevas, aldeas y minas ---------------------

    #[test]
    fn mejora5_biomas_cuevas_aldeas_y_minas() {
        let w = World::new(WORLD_SEED);
        // Spawn intacto: llanura, hierba y altura clásica.
        assert_eq!(w.biome_at(96, 96), Biome::Plains);
        assert_eq!(w.height_at(96, 96), 22, "altura de spawn conservada");
        assert_eq!(w.get(96, 22, 96), GRASS_BLOCK);
        // La zona protegida del spawn no tiene cuevas.
        for y in 3..=18 {
            assert!(!cave_carve(WORLD_SEED, 96, y, 96, 22));
        }
        // Cuevas: celdas de aire subterráneas que cumplen `cave_carve`.
        let mut cave_cells = 0usize;
        for z in 0..WORLD_SIZE_Z as i32 {
            for x in 0..WORLD_SIZE_X as i32 {
                let h = w.height_at(x as usize, z as usize);
                if h <= 7 {
                    continue;
                }
                for y in 3..=(h - 4) {
                    if w.get(x, y, z) == AIR && cave_carve(WORLD_SEED, x, y, z, h) {
                        cave_cells += 1;
                    }
                }
            }
        }
        assert!(cave_cells > 200, "cuevas subterráneas: {}", cave_cells);
        // Las cuevas no dejan MENAS flotando dentro de los huecos: toda
        // celda tallada por `cave_carve` es aire (o lava de bolsa, que no
        // se toca), nunca una mena; y el mundo conserva menas fuera de
        // las cuevas.
        let mut cave_ores = 0usize;
        let mut total_ores = 0usize;
        for z in 0..WORLD_SIZE_Z as i32 {
            for x in 0..WORLD_SIZE_X as i32 {
                let h = w.height_at(x as usize, z as usize);
                if h <= 7 {
                    continue;
                }
                for y in 3..=(h - 4) {
                    let b = w.get(x, y, z);
                    if crate::blocks::is_ore(b) {
                        total_ores += 1;
                        if cave_carve(WORLD_SEED, x, y, z, h) {
                            cave_ores += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(
            cave_ores, 0,
            "quedan {} menas flotando dentro de cuevas",
            cave_ores
        );
        assert!(total_ores > 500, "el mundo debe conservar sus menas: {}", total_ores);
        // Biomas: muestras de superficie/tipos.
        let mut snow_layers = 0usize;
        let mut desert_top = 0usize;
        let mut mountain_stone = 0usize;
        let mut snowy = 0usize;
        let mut desert = 0usize;
        let mut mountains = 0usize;
        let avoid = |x: i32, z: i32| {
            w.villages
                .iter()
                .chain(w.mineshafts.iter())
                .any(|&(sx, sz)| (x - sx).abs() <= 14 && (z - sz).abs() <= 14)
        };
        for z in 0..WORLD_SIZE_Z as i32 {
            for x in 0..WORLD_SIZE_X as i32 {
                if avoid(x, z) {
                    continue;
                }
                let b = w.biome_at(x, z);
                let h = w.height_at(x as usize, z as usize);
                if b == Biome::Snowy && w.get(x, h, z) == GRASS_BLOCK {
                    snowy += 1;
                    if w.get(x, h + 1, z) == SNOW_LAYER {
                        snow_layers += 1;
                    }
                } else if b == Biome::Desert {
                    desert += 1;
                    if w.get(x, h, z) == SAND {
                        desert_top += 1;
                    }
                } else if b == Biome::Mountains {
                    mountains += 1;
                    if w.get(x, h, z) == STONE {
                        mountain_stone += 1;
                    }
                }
            }
        }
        assert!(snowy > 50 && snow_layers > 40, "nieve {} / {}", snow_layers, snowy);
        assert!(desert > 50 && desert_top * 10 >= desert * 9, "desierto {}/{}", desert_top, desert);
        assert!(mountains > 10 && mountain_stone + 10 >= mountains, "montaña {}/{}", mountain_stone, mountains);

        // Aldeas: una determinista con casas, puertas, granja y pozo.
        assert_eq!(w.villages.len(), 1);
        let (vx, vz) = w.villages[0];
        assert!(!biome::near_spawn(vx, vz));
        let mut planks = 0usize;
        let mut doors = 0usize;
        let mut glass = 0usize;
        let mut fences = 0usize;
        let mut wheat = 0usize;
        let mut water = 0usize;
        for z in (vz - 13)..=(vz + 13) {
            for x in (vx - 13)..=(vx + 13) {
                for y in 0..WORLD_HEIGHT as i32 {
                    match w.get(x, y, z) {
                        OAK_PLANKS => planks += 1,
                        WOOD_DOOR_CLOSED_BOTTOM => doors += 1,
                        GLASS_PANE => glass += 1,
                        FENCE => fences += 1,
                        WHEAT_CROP_7 => wheat += 1,
                        b if b == water_id(0) => water += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(planks >= 200, "tablones de aldea: {}", planks);
        assert!(doors == 4, "puertas de aldea: {}", doors);
        assert!(glass >= 12, "ventanas de aldea: {}", glass);
        assert!(fences >= 8, "vallas/farolas de aldea: {}", fences);
        assert!(wheat >= 15, "trigo de aldea: {}", wheat);
        assert!(water >= 4, "agua de aldea: {}", water);

        // Minas: una determinista con raíles, soportes, antorchas y cofre.
        assert_eq!(w.mineshafts.len(), 1);
        let (mx, mz) = w.mineshafts[0];
        assert!(!biome::near_spawn(mx, mz));
        let mut rails = 0usize;
        let mut m_planks = 0usize;
        let mut chests = 0usize;
        let mut torches = 0usize;
        for z in (mz - 12).max(0)..=(mz + 12).min(WORLD_SIZE_Z as i32 - 1) {
            for x in (mx - 34).max(0)..=(mx + 4).min(WORLD_SIZE_X as i32 - 1) {
                for y in 8..WORLD_HEIGHT as i32 {
                    match w.get(x, y, z) {
                        RAIL => rails += 1,
                        OAK_PLANKS => m_planks += 1,
                        CHEST => chests += 1,
                        TORCH => torches += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(rails >= 15, "raíles de mina: {}", rails);
        assert!(m_planks >= 30, "soportes de mina: {}", m_planks);
        assert!(torches >= 4, "antorchas de mina: {}", torches);
        assert!(chests >= 1, "cofre de mina: {}", chests);

        // Determinismo y recálculo de metadatos al cargar chunks.
        let w2 = World::new(WORLD_SEED);
        assert_eq!(w2.villages, w.villages);
        assert_eq!(w2.mineshafts, w.mineshafts);
        let chunks: Vec<[u8; CHUNK_AREA]> = (0..w.chunk_count())
            .map(|i| *w.chunk_data(i))
            .collect();
        let w3 = World::from_chunks_dim(WORLD_SEED, chunks, Dim::Overworld);
        assert_eq!(w3.villages, w.villages);
        assert_eq!(w3.mineshafts, w.mineshafts);
        assert_eq!(w3.biome_at(20, 20), w.biome_at(20, 20));
    }



    /// Generación automática de chunks al acercarse al borde de la región
    /// inicial (192×192): no genera nada en el centro; al acercarse al
    /// borde crea chunks con terreno, cuevas, menas, altura y luz; funciona
    /// también con coordenadas negativas (oeste/norte) y es determinista.
    #[test]
    fn generacion_automatica_de_chunks_mas_alla_del_borde() {
        let mut w = World::new(WORLD_SEED);
        assert_eq!(w.chunk_count(), CHUNKS_X * CHUNKS_Z);
        // En el centro (spawn) no se genera nada: el mundo inicial sigue
        // siendo exactamente 12×12 chunks.
        let nada = w.ensure_chunks_near(96.5, 96.5, 9, 2, 1);
        assert!(nada.is_empty(), "no debe generar chunks en el centro");
        assert_eq!(w.chunk_count(), CHUNKS_X * CHUNKS_Z);

        // Cerca del borde este (x≈192, chunk 11): el anillo inmediato se
        // genera de golpe para no dejar vacío bajo el jugador.
        let nuevos = w.ensure_chunks_near(191.5, 96.5, 2, 2, 1);
        assert!(!nuevos.is_empty(), "debe generar chunks junto al borde");
        assert!(w.chunk_count() > CHUNKS_X * CHUNKS_Z);
        assert!(w.has_chunk_at(CHUNKS_X as i32, 6), "chunk (12,6) generado");
        let idx = w.chunk_index_at_coord(CHUNKS_X as i32, 6).unwrap();
        // El chunk tiene terreno real (bedrock abajo, no todo aire) y su
        // altura de superficie es coherente.
        assert_eq!(w.chunk_data(idx)[0], BEDROCK);
        let gx = CHUNKS_X as i32 * CHUNK_SIZE as i32;
        let gz = 6 * CHUNK_SIZE as i32;
        let h = w.height_at_i32(gx + 8, gz + 8);
        assert!(h > 4 && h < WORLD_HEIGHT as i32, "altura dinámica: {}", h);
        assert_ne!(w.get(gx + 8, h, gz + 8), AIR);
        // Luz propia calculada (cielo abierto arriba; sin bloque por defecto).
        assert_eq!(w.sky_light_at(gx + 8, WORLD_HEIGHT as i32 - 1, gz + 8), 15);
        assert!(w.sky_light_at(gx + 8, h, gz + 8) <= w.sky_light_at(gx + 8, h + 1, gz + 8));
        // Editar un bloque en el chunk dinámico actualiza su luz local.
        let ty = (h + 1).min(WORLD_HEIGHT as i32 - 1);
        // Buscar una celda de aire en la columna para poner una antorcha.
        let mut ty_air = None;
        for y in (h + 1)..(WORLD_HEIGHT as i32) {
            if w.get(gx + 8, y, gz + 8) == AIR {
                ty_air = Some(y);
                break;
            }
        }
        let ty = ty_air.unwrap_or(ty);
        w.set(gx + 8, ty, gz + 8, TORCH);
        assert_eq!(w.get(gx + 8, ty, gz + 8), TORCH);
        assert_eq!(w.block_light_at(gx + 8, ty, gz + 8), 14, "antorcha dinámica ilumina");
        w.set(gx + 8, ty, gz + 8, AIR);
        assert_eq!(w.block_light_at(gx + 8, ty, gz + 8), 0, "al quitarla, luz 0");

        // Borde oeste con coordenadas NEGATIVAS (chunk -1): también genera.
        let neg = w.ensure_chunks_near(-0.5, 96.5, 2, 1, 4);
        assert!(!neg.is_empty(), "genera chunks en X negativa");
        assert!(w.has_chunk_at(-1, 6), "chunk (-1,6) generado");
        let iz = w.chunk_index_at_coord(-1, 6).unwrap();
        assert_eq!(w.chunk_data(iz)[0], BEDROCK);
        let hn = w.height_at_i32(-1, 96);
        assert!(hn > 4 && w.get(-1, hn, 96) != AIR, "columna negativa con terreno");
        assert_eq!(w.height_at_i32(-1, 96), w.height_at_i32(-1, 96));

        // Determinismo: el mismo chunk generado por separado es idéntico.
        let mut w2 = World::new(WORLD_SEED);
        let i2 = w2.generate_chunk_at(CHUNKS_X as i32, 6).unwrap();
        let idx1 = w.chunk_index_at_coord(CHUNKS_X as i32, 6).unwrap();
        assert_eq!(w.chunk_data(idx1), w2.chunk_data(i2), "chunk dinámico determinista");

        // Los chunks dinámicos también tienen cuevas sin menas flotando:
        // ninguna mena en celda tallada por cave_carve dentro del chunk.
        let mut cave_ores = 0usize;
        for lz in 0..CHUNK_SIZE as i32 {
            for lx in 0..CHUNK_SIZE as i32 {
                let x = gx + lx;
                let z = gz + lz;
                let h = w.height_at_i32(x, z);
                if h <= 7 {
                    continue;
                }
                for y in 3..=(h - 4) {
                    if w.get(x, y, z) != AIR
                        && crate::blocks::is_ore(w.get(x, y, z))
                        && cave_carve(WORLD_SEED, x, y, z, h)
                    {
                        cave_ores += 1;
                    }
                }
            }
        }
        assert_eq!(cave_ores, 0, "menas flotando en cuevas dinámicas: {}", cave_ores);
    }


    #[test]
    fn fase23_worldgen_clasico_hielo_arcilla_micelio_y_stronghold() {
        let w = World::new(WORLD_SEED);
        let mut mycelium = 0usize;
        let mut ice = 0usize;
        let mut clay = 0usize;
        let mut giant_caps = 0usize;
        let mut mushroom_biome = 0usize;
        for z in 0..WORLD_SIZE_Z as i32 {
            for x in 0..WORLD_SIZE_X as i32 {
                if w.biome_at(x, z) == Biome::Mushroom {
                    mushroom_biome += 1;
                }
                for y in 0..WORLD_HEIGHT as i32 {
                    match w.get(x, y, z) {
                        MYCELIUM => mycelium += 1,
                        ICE => ice += 1,
                        CLAY => clay += 1,
                        MUSHROOM_BROWN_CAP | MUSHROOM_RED_CAP => giant_caps += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(mushroom_biome > 20, "bioma de hongos presente: {}", mushroom_biome);
        assert!(mycelium > 20, "micelio en superficie: {}", mycelium);
        assert!(giant_caps > 20, "hongos gigantes naturales: {}", giant_caps);
        assert!(ice > 0, "hielo en agua de bioma nevado: {}", ice);
        assert!(clay > 0, "arcilla cerca del agua: {}", clay);
        // El spawn sigue siendo llanura y el hielo solo en agua nevada.
        assert_eq!(w.biome_at(96, 96), Biome::Plains);
        for &[cx, cy, cz] in &w.strongholds {
            let mut mossy = 0usize;
            let mut cracked = 0usize;
            for dx in -8..=8i32 {
                for dz in -8..=8i32 {
                    for y in cy..=(cy + 9) {
                        match w.get(cx + dx, y, cz + dz) {
                            MOSSY_STONE_BRICK => mossy += 1,
                            CRACKED_STONE_BRICK => cracked += 1,
                            _ => {}
                        }
                    }
                }
            }
            assert!(mossy > 0 && cracked > 0, "stronghold con musgo ({}) y agrietado ({})", mossy, cracked);
        }
        // Hongos sobre micelio en el bioma (worldgen): hay bloques de
        // micelio y una isla de hongos gigantes.
        let mut saw_shroom_cap = false;
        for z in 0..WORLD_SIZE_Z as i32 {
            for x in 0..WORLD_SIZE_X as i32 {
                if w.biome_at(x, z) == Biome::Mushroom && w.get(x, w.height_at(x as usize, z as usize), z) == MYCELIUM {
                    saw_shroom_cap = true;
                    break;
                }
            }
            if saw_shroom_cap { break; }
        }
        assert!(saw_shroom_cap, "superficie de micelio en bioma Mushroom");
    }

    #[test]
    fn prediccion_terreno_del_servidor_coincide_con_el_mundo() {
        for seed in [1337u32, 42] {
            let w = World::new(seed);
            for &(x, z) in &[
                (0, 0),
                (5, 7),
                (40, 80),
                (96, 96),
                (150, 20),
                (191, 191),
            ] {
                assert_eq!(
                    w.height_at_i32(x, z),
                    crate::net::predict_terrain_surface_y(seed, x, z),
                    "altura ({},{}) semilla {}",
                    x,
                    z,
                    seed
                );
            }
            // Coordenadas dinámicas (fuera del mundo base).
            assert_eq!(
                w.height_at_i32(-40, 250),
                crate::net::predict_terrain_surface_y(seed, -40, 250)
            );
        }
    }

    #[test]
    fn fase23_caida_de_arena_y_grava() {
        let mut w = World::new(WORLD_SEED);
        let (x, z) = (100i32, 100i32);
        // Columna limpia con suelo de piedra en y=30.
        for y in 30..WORLD_HEIGHT as i32 {
            w.set_raw(x, y, z, AIR);
        }
        w.set_raw(x, 30, z, STONE);
        w.set_raw(x + 2, 30, z, STONE);
        // Arena sobre un soporte temporal; al quitarlo empieza a caer.
        w.set(x, 34, z, STONE);
        w.set(x, 35, z, SAND);
        assert_eq!(w.get(x, 35, z), SAND);
        w.set(x, 34, z, AIR);
        // La celda entra en la cola de comprobación al cambiar el soporte.
        assert!(w.fall_checks.contains(&(x, 35, z)));
        w.tick_falling();
        assert_eq!(w.get(x, 35, z), AIR, "la arena deja el hueco al caer");
        assert_eq!(w.falling_blocks.len(), 1, "entidad de arena cayendo");
        for _ in 0..20 {
            w.tick_falling();
        }
        assert_eq!(w.get(x, 31, z), SAND, "la arena aterriza sobre la piedra");
        assert!(w.falling_blocks.is_empty(), "sin entidades residuales");
        // Grava en otra columna: mismo comportamiento.
        w.set(x + 2, 34, z, GRAVEL);
        w.tick_falling();
        assert_eq!(w.get(x + 2, 34, z), AIR);
        for _ in 0..20 {
            w.tick_falling();
        }
        assert_eq!(w.get(x + 2, 31, z), GRAVEL);
    }

}
