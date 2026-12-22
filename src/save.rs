//! Persistencia del mundo: formato binario propio ("MCBS"), sin relación
//! con formatos de Mojang. Guarda chunks de voxels + estado del jugador +
//! opciones + inventario + drops, con suma de verificación (checksum) para
//! detectar corrupción.
//!
//! Layout (todo little-endian):
//!
//! ```text
//! [0..4]    magic b"MCBS"
//! [4..8]    versión de formato u32 (= FORMAT_VERSION)
//! [8..12]   semilla del mundo u32
//! [12..16]  nº de chunks u32
//! [...]     chunks_count × CHUNK_AREA bytes de voxels crudos
//! [...]     spawn (3×f32), posición del jugador (3×f32)
//! [...]     yaw (f32), pitch (f32)
//! [...]     health i32, fall_distance f32
//! [...]     on_ground u8, flying u8, dead u8
//! [...]     slot u32, sens_mult f32, fov_deg f32
//! [...]     modo de juego u8 (0=Survival, 1=Creative; v2)
//! [v3]      inventario: 36 × (ítem u16, cantidad u8)
//! [v3]      nº de drops u32 + drops × (pos 3×f32, ítem u16, cant u8, edad f32)
//! [v4]      inventario: 36 × (ítem u16, cantidad u8, durabilidad u16)
//! [v4]      nº de drops u32 + drops × (pos 3×f32, ítem u16, cant u8,
//!           durabilidad u16, edad f32)
//! [v5]      nº de hornos u32 + hornos × (pos 3×i32, 3 ranuras × (ítem u16,
//!           cant u8, dur u16), burn u32, burn_max u32, cook u32,
//!           cook_item u16)  — Fase 7 (wiki Furnace)
//! [v6]      hora del mundo u32 (tick 0..24000 del ciclo día/noche)
//!           — Fase 8 (wiki Daytime)
//! [v7]      comida: hambre u8 (0..20), saturación f32, agotamiento f32
//!           — Fase 9 (wiki Food/Hunger)
//! [v8]      jugador: aire u16 (0..300) + segundos ardiendo u8 (0..255)
//!           — Fase 11 (wiki Water/Fire)
//! [v9]      vagonetas: nº u32 + cada una (pos 3×f32, heading 3×f32,
//!           speed f32, celda 3×i32, tipo u8, combustible u32) — Fase
//!           12B (wiki Minecart). El jugador montado NO se persiste.
//! [v10]     cofres (Fase 12C; wiki Chest / Minecart with Chest):
//!           nº de cofres sueltos u32 + cada uno (pos 3×i32, 27 ranuras
//!           × (ítem u16, cant u8, dur u16)) + nº de conjuntos de
//!           ranuras de vagoneta u32 + cada conjunto (27 ranuras, en el
//!           orden de las vagonetas de la sección v9).
//! [v12]     NETHER (Fase 13C; wiki The Nether — "a second map"):
//!           INMEDIATAMENTE después de los chunks del Overworld se
//!           escriben los chunks del NETHER (n_chunks × CHUNK_AREA) +
//!           un byte `in_nether` (0 = el jugador está en el Overworld,
//!           1 = en el Nether). Además, cada registro de DROP y de
//!           VAGONETA lleva un byte extra de dimensión (0 = Overworld,
//!           1 = Nether) al final de sus campos.
//! [v13]     END (Fase 14A; wiki The End): tras los chunks del Nether
//!           se escriben los chunks del END (n_chunks × CHUNK_AREA;
//!           `None` en los legacy → se regenera determinista con
//!           `World::new_end`). El byte de dimensión pasa a ser `dim`
//!           u8 (0 = Overworld, 1 = Nether, 2 = End); los bytes de
//!           dimensión de drops/vagonetas admiten 0..=2.
//! [v14]     flags del End al final de la cola: `end_decor` u8 +
//!           `dragon_dead` u8 (Fase 14C).
//! [v15]     FASE 15A (wiki Experience/Enchanting): cada ranura del
//!           inventario, de los cofres y de los cofres de vagonetas
//!           pasa a 9 bytes (ítem u16, cant u8, dur u16, ENCH u32 —
//!           paquete de encantamientos); cada DROP añade ENCH u32 al
//!           final (26 bytes); y la cola añade la experiencia del
//!           jugador (xp u32) justo antes del checksum. Las ranuras de
//!           los hornos SIGEN en 5 bytes (un horno nunca contiene ítems
//!           encantados: no hay vía de encantar dentro de él).
//! [v23]     Mejora 2: bloque de dificultad (u8) + efectos extra (15 B)
//!           + bits altos de encantamientos (contador u32 + entradas
//!           de 10 B). En v23 era opcional (se omitía si todo estaba por
//!           defecto para conservar el cuerpo v22); en v24 se escribe
//!           SIEMPRE.
//! [v24]     Varios mundos con nombre: metadatos obligatorios al final de
//!           la cola, antes del checksum:
//!           magic `MRM1` (4 B) + len u16 + nombre UTF-8 +
//!           len u16 + versión del juego UTF-8 (`GAME_VERSION`).
//!           Los guardados <= v23 cargan con `world_name`/`game_version`
//!           a `None` (se muestran como «sin versión registrada»).
//! [v25]     Chunks dinámicos opcionales (generación automática fuera de
//!           192×192) tras los metadatos: por dimensión [Overworld,
//!           Nether, End], contador u32 + entradas (cx i32, cz i32,
//!           CHUNK_AREA bytes). Si no hay ninguno se omite por completo
//!           (cuerpo v24 idéntico). Los <= v24 cargan sin chunks extra.
//! [v26]     Altura del mundo 64 -> 128 capas (CHUNK_AREA = 16*16*128).
//!           Los guardados <= v25 traen chunks de 64 capas y se migran
//!           al cargar expandiendo cada columna con 64 capas de AIR
//!           encima (las posiciones y ediciones existentes no cambian).
//! [v27]     Altura del mundo 128 -> 256 capas (Y 0..255, CHUNK_AREA =
//!           16*16*256, la altura clásica de Minecraft 1.0). Los
//!           guardados v26 (128 capas) y <= v25 (64 capas) se migran al
//!           cargar expandiendo cada columna con AIR arriba; las
//!           posiciones y ediciones existentes no cambian.
//! [v28]     Trucos del modo 1 jugador: 1 byte (0/1) tras los metadatos
//!           v24 y antes de la extensión opcional de chunks dinámicos
//!           v25. Los guardados <= v27 migran con trucos desactivados.
//! [final]   checksum u32: suma envoltoria de todos los bytes anteriores
//! ```
//!
//! Compatibilidad: los guardados v2 (sin inventario ni drops) se cargan y
//! migran: el inventario se regenera con la hotbar clásica (9 bloques ×64).
//! Los v3 (sin durabilidad, Fase 6) también se aceptan: las herramientas
//! se cargan con su durabilidad máxima y los ítems normales con dur=0.
//! Los v4 (sin hornos, Fase 7) se aceptan con registro de hornos vacío.
//! Los v5 (sin reloj, Fase 8) se aceptan con el ciclo en el tick 0
//! (inicio del día). Los v6 (sin comida, Fase 9) se aceptan con hambre
//! llena (20/20) y la saturación inicial (5.0, wiki Food). Los v7 (sin
//! aire ni fuego, Fase 11) se aceptan con el aire lleno (300) y sin
//! arder. Los v8 (sin vagonetas, Fase 12B) se aceptan sin vagonetas.
//! Los v9 (sin cofres, Fase 12C) se aceptan sin cofres ni contenidos de
//! vagoneta con cofre. Los v10 (Fase 12C) se aceptan con la MISMA cola
//! que la v11: en la v11 (Fase 13A) el espacio de ítems NO-bloque se
//! desplazó +12 (FIRST_NON_BLOCK 100 -> 112, para dar al bloque FIRE el
//! ID 100 y reservar 101..111 para los bloques del Nether), así que los
//! ítems legacy con ID 100..152 se migran sumando +12 al cargar. El
//! fuego NO persiste: `World::from_chunks` apaga los voxels FIRE
//! guardados (su vida no se serializa).
//!
//! Fase 13C (v12, wiki The Nether): el NETHER es "a second map in a
//! player's Minecraft World" — sus chunks se guardan JUSTO después de
//! los del Overworld, junto al byte `in_nether` (en qué dimensión está
//! el jugador) y los bytes de dimensión de cada drop y vagoneta. Los
//! guardados v11 y anteriores NO tenían Nether: al cargarlos se genera
//! uno nuevo determinista con `World::new_nether` (las ediciones del
//! Nether se pierden; no existían antes de la v12). La semilla del
//! Nether es `World::nether_seed(semilla principal)` — determinista,
//! no hace falta serializarla.
//!
//! Fase 14A (v13, wiki The End): el END es "a third map" — sus chunks
//! se guardan tras los del Nether y el byte `in_nether` pasa a `dim`
//! (0/1/2). Los v12 migran con `dim = in_nether` y END regenerado.
//! Además el espacio de ítems se desplazó +16 (FIRST_NON_BLOCK 112 ->
//! 128: los bloques de la 14A ocupan 109..113 y queda el GAP 114..127
//! reservado): los ítems v11/v12 con ID 112..170 se migran +16 al
//! cargar; los v10 (100..152)encadenan +12 y +16.
//!
//! Fase 16E (v18, wiki Stairs_2011 / Slab_2011): las VARIANTES de
//! bloque (orientación de escalera 0..3 / mitad de losa 0..1) se
//! guardan al FINAL de la cola — nº de entradas u32 + cada una
//! (dim u8 + pos 3×i32 + variante u8 = 14 B). Los tres mundos
//! (Overworld/Nether/End) contribuyen entradas con su tag de dim.
//! Los guardados <= v17 migran SIN variantes (todo escalera/losa
//! colocada antes de la 16E no existe; el espacio de ítems se
//! desplazó +12 — FIRST_NON_BLOCK 128 -> 140 para los 12 bloques
//! nuevos 128..139: ítems 128..252 -> 140..264, encadenando los
//! peldaños v10/v12/v13).
//!
//! Fase 16F (v19, wiki Weather/Rain/Snow): el CLIMA se guarda al
//! FINAL de la cola (después de las variantes): kind u8 (0=clear,
//! 1=precip, 2=storm) + remain u32 + next u32 = 9 B. El RNG del
//! clima NO se persiste (los temporizadores sí): al cargar, el
//! estado vuelve con un RNG fresco de la semilla del mundo. Los
//! guardados <= v18 migran con clima despejado y temporizador
//! fresco; el espacio de ítems se desplazó +2 — FIRST_NON_BLOCK
//! 140 -> 142 para SNOW_LAYER (140) y SNOW_BLOCK (141): ítems
//! 140..264 -> 142..266 (encadenando los peldaños v10/v12/v13/
//! v18); la Snowball (267) se añade al FINAL.
//!
//! Fase 12 (redstone): NO se requirió cambio de formato — todo el estado
//! PERSISTENTE de redstone viaja en los voxels (nivel del cable en 36..=51,
//! antorchas/palancas/botones on-off en sus IDs, repetidores con
//! dirección/retardo/estado en 64..=95, puertas abiertas/cerradas en
//! 60..=63). El estado transitorio (botones a mitad de pulso, minerales
//! brillantes, cuentas atrás de repetidores, placas pisadas, historial de
//! fundición de antorchas) se reconstruye al cargar con
//! [`crate::redstone::scan_on_load`], que además asienta la red.

use std::fs::File;
use std::io::{Error, ErrorKind, Read, Write};
use std::path::Path;

use macroquad::math::Vec3;

use crate::difficulty::Difficulty;
use crate::drops::{DropManager, ItemDrop};
use crate::food::FoodState;
use crate::inventory::{Inventory, Slot, SLOTS};
use crate::player::{GameMode, Player};
use crate::world::{World, CHUNK_AREA, CHUNKS_X, CHUNKS_Z};

/// Ruta por defecto del archivo de guardado clásico (directorio del juego).
pub const SAVE_PATH: &str = "mundo.mcworld";
/// Directorio de los mundos con nombre (un `.mcworld` por mundo).
pub const SAVES_DIR: &str = "mundos";
/// Versión de la aplicación (Cargo.toml) que se graba en cada guardado
/// nuevo y se muestra en la lista de mundos.
pub const GAME_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Longitud máxima (en caracteres) del nombre de un mundo.
pub const MAX_WORLD_NAME_CHARS: usize = 32;
/// Versión del formato actual (v28: flag de trucos del modo 1 jugador tras
/// los metadatos v24; los guardados <= v27 migran con trucos desactivados;
/// v27: altura ampliada a 256 capas — los guardados v26 de 128 capas y
/// <= v25 de 64 capas se expanden al cargar; v26: altura 128; v25: chunks
/// dinámicos opcionales de la generación
/// automática más allá de 192×192, tras los metadatos v24;
/// v24: metadatos de mundo con nombre + versión del juego; el bloque v23
/// de dificultad/encantamientos se escribe siempre antes de los
/// metadatos. v23: mejora 2 — bloque
/// opcional de extensión al final de la cola con la dificultad y los
/// bits altos de encantamientos de armadura; si todo está en sus
/// valores por defecto el cuerpo es byte a byte el v22; antes v22:
/// máscara de logros al final de la cola, Fase 17D; v21: registro de
/// jukeboxes; v20: flag hardcore; v19: clima; v18: variantes de
/// bloques; v17: armadura equipada; v16: mesas de brewing + efectos de
/// poción; v15: paquete de encantamientos por ranura/drop + experiencia
/// del jugador, Fase 15A).
pub const FORMAT_VERSION: u32 = 28;
/// Magic del bloque de metadatos v24 (nombre del mundo + versión del juego).
const META_MAGIC: &[u8; 4] = b"MRM1";
/// Versiones legacy aceptadas al cargar (se migran a la actual).
const LEGACY_V2: u32 = 2;
const LEGACY_V3: u32 = 3;
const LEGACY_V4: u32 = 4;
const LEGACY_V5: u32 = 5;
const LEGACY_V6: u32 = 6;
const LEGACY_V7: u32 = 7;
const LEGACY_V8: u32 = 8;
const LEGACY_V9: u32 = 9;
const LEGACY_V10: u32 = 10;
const LEGACY_V11: u32 = 11;
const LEGACY_V12: u32 = 12;
const LEGACY_V13: u32 = 13;
const LEGACY_V14: u32 = 14;
/// v15 (Fase 15A): ranuras de 9 B con paquete de encantamientos +
/// experiencia. Aceptada como legacy (migración: sin mesas de brewing
/// ni efectos de poción).
const LEGACY_V15: u32 = 15;
/// v16 (Fase 15B): mesas de brewing + efectos de poción. Aceptada como
/// legacy (migración: sin armadura equipada).
const LEGACY_V16: u32 = 16;
/// v17 (Fase 16B): armadura equipada. Aceptada como legacy
/// (migración: sin variantes de bloques — los ítems 128..252 se
/// desplazan +12 al espacio v18, ROADMAP 16E §2).
const LEGACY_V17: u32 = 17;
/// v18 (Fase 16E): variantes de bloques. Aceptada como legacy
/// (migración: sin clima — los ítems 140..264 se desplazan +2 al
/// espacio v19, ROADMAP 16F §2).
const LEGACY_V18: u32 = 18;
/// v19 (Fase 16F): clima. Aceptada como legacy (migración: sin byte
/// hardcore — el mundo existente es survival normal, ROADMAP 17A §2).
const LEGACY_V19: u32 = 19;
/// v20 (Fase 17A): flag hardcore. Aceptada como legacy (migración:
/// sin registro de jukeboxes — el mundo existente no tenía jukeboxes,
/// ROADMAP 17B §7; los ítems 142..267 se desplazan +1 al espacio v21
/// porque el Jukebox ocupa el ID de bloque 142).
const LEGACY_V20: u32 = 20;
/// Versión EN QUE se introdujo el registro de jukeboxes (v21, Fase
/// 17B). Se mantiene como const nombrada para que el gate de lectura
/// NO dependa de `FORMAT_VERSION` (lección de la 16E/16F: al subir la
/// versión siguiente, el gate debe seguir apuntando a la versión de
/// introducción).
const LEGACY_V21: u32 = 21;
/// Versión EN QUE se introdujo la máscara de logros (v22, Fase 17D).
/// Mismo patrón que LEGACY_V21: gate de lectura estable aunque
/// `FORMAT_VERSION` siga subiendo en fases futuras.
const LEGACY_V22: u32 = 22;
/// Mejora 2 (v23): bloque opcional de dificultad/efectos extra/bits
/// altos de encantamientos. Aceptada como legacy (sin metadatos de
/// nombre/versión de juego).
const LEGACY_V23: u32 = 23;
/// Varios mundos con nombre (v24): metadatos de nombre + versión del
/// juego. Aceptada como legacy (sin chunks dinámicos v25).
const LEGACY_V24: u32 = 24;
/// Chunks dinámicos (v25): metadatos + extensión opcional. Aceptada como
/// legacy: sus chunks tienen 64 capas y se expanden a 256 al cargar.
const LEGACY_V25: u32 = 25;
/// Altura 128 (v26): chunks de 16×16×128. Aceptada como legacy: se
/// expanden a 256 capas al cargar.
const LEGACY_V26: u32 = 26;
/// Altura 256 sin flag de trucos (v27). Aceptada como legacy: se migra
/// con los trucos desactivados.
const LEGACY_V27: u32 = 27;
/// Versión de formato en que se introdujo el flag de trucos (v28).
const V28_CHEATS: u32 = 28;
/// Espacio de ítems legacy (pre-v11): FIRST_NON_BLOCK=100, 53 ítems
/// (100..=152). Al cargar un guardado <= v10 los IDs se desplazan +12.
const LEGACY_ITEM_BASE: u16 = 100;
const LEGACY_ITEM_COUNT: u16 = 53;
const ITEM_ID_SHIFT: u16 = 12;
/// Espacio de ítems v11/v12: FIRST_NON_BLOCK=112, 59 ítems (112..=170).
/// La Fase 14A elevó FIRST_NON_BLOCK a 128 (los bloques 109..113 y el
/// GAP reservado 114..127): al cargar un guardado <= v12 los IDs en ese
/// rango se desplazan +16 (los v10 encadenan +12 y +16).
const V12_ITEM_BASE: u16 = 112;
const V12_ITEM_COUNT: u16 = 59;
const V13_ITEM_SHIFT: u16 = 16;
/// Espacio de ítems v13..v17: FIRST_NON_BLOCK=128, 125 ítems
/// (128..=252). La Fase 16E elevó FIRST_NON_BLOCK a 140 (escaleras +
/// losas, bloques 128..139): al cargar un guardado <= v17 los IDs en
/// ese rango se desplazan +12 (los v10/v12 encadenan los tres
/// peldaños). ROADMAP 16E §2.
const V17_ITEM_BASE: u16 = 128;
const V17_ITEM_COUNT: u16 = 125;
const V18_ITEM_SHIFT: u16 = 12;
/// Espacio de ítems v18: FIRST_NON_BLOCK=140, 125 ítems (140..=264).
/// La Fase 16F elevó FIRST_NON_BLOCK a 142 (SNOW_LAYER 140 +
/// SNOW_BLOCK 141): al cargar un guardado <= v18 los IDs en ese
/// rango se desplazan +2 (los v10/v12/v17 encadenan los cuatro
/// peldaños). ROADMAP 16F §2.
const V18_ITEM_BASE: u16 = 140;
const V18_ITEM_COUNT: u16 = 125;
const V19_ITEM_SHIFT: u16 = 2;
/// Espacio de ítems v19/v20: FIRST_NON_BLOCK=142, 126 ítems
/// (142..=267). La Fase 17B añadió el bloque Jukebox (ID 142) y
/// elevó FIRST_NON_BLOCK a 143: al cargar un guardado <= v20 los IDs
/// en ese rango se desplazan +1 (los v10/v12/v17/v18 encadenan los
/// cinco peldaños). ROADMAP 17B §1/§7.
const V20_ITEM_BASE: u16 = 142;
const V20_ITEM_COUNT: u16 = 126;
const V21_ITEM_SHIFT: u16 = 1;
/// Migración de un ID de ítem legacy al espacio actual (v21+). Escalonada:
/// v10 (100..152) → +12 → espacio v11/v12 (112..164 ⊂ 112..170) → +16 →
/// espacio v13..v17 (128..180 ⊂ 128..252) → +12 → espacio v18
/// (140..192 ⊂ 140..264) → +2 → espacio v19/v20 (142..266 ⊂
/// 142..267) → +1 → actual (143..267 ⊂ 143..279). Un ítem ya actual
/// no se toca (los bloques nuevos 142..143 de un v21 son IDs de
/// BLOQUE, no pasan por aquí; el espacio de ítems v21 empieza en 143).
fn migrate_item_id(version: u32, item: u16) -> u16 {
    let mut item = item;
    if version <= LEGACY_V10
        && (LEGACY_ITEM_BASE..LEGACY_ITEM_BASE + LEGACY_ITEM_COUNT).contains(&item)
    {
        item += ITEM_ID_SHIFT;
    }
    if version <= LEGACY_V12
        && (V12_ITEM_BASE..V12_ITEM_BASE + V12_ITEM_COUNT).contains(&item)
    {
        item += V13_ITEM_SHIFT;
    }
    if version <= LEGACY_V17
        && (V17_ITEM_BASE..V17_ITEM_BASE + V17_ITEM_COUNT).contains(&item)
    {
        item += V18_ITEM_SHIFT;
    }
    if version <= LEGACY_V18
        && (V18_ITEM_BASE..V18_ITEM_BASE + V18_ITEM_COUNT).contains(&item)
    {
        item += V19_ITEM_SHIFT;
    }
    if version <= LEGACY_V20
        && (V20_ITEM_BASE..V20_ITEM_BASE + V20_ITEM_COUNT).contains(&item)
    {
        item += V21_ITEM_SHIFT;
    }
    item
}
/// Magic del formato ("Minecraft Básico SaVe").
const MAGIC: &[u8; 4] = b"MCBS";

/// Estado completo recovered de un archivo de guardado.
#[derive(Debug)]
pub struct LoadedGame {
    pub seed: u32,
    pub chunks: Vec<[u8; crate::world::CHUNK_AREA]>,
    pub spawn: Vec3,
    pub player_pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub health: i32,
    pub fall_distance: f32,
    pub on_ground: bool,
    pub flying: bool,
    pub dead: bool,
    pub slot: usize,
    pub sens_mult: f32,
    pub fov_deg: f32,
    pub mode: GameMode,
    /// Inventario (None en guardados legacy v2: el llamador regenera la
    /// hotbar clásica).
    pub inventory: Option<Inventory>,
    /// Drops del mundo (None en guardados legacy v2).
    pub drops: Option<Vec<ItemDrop>>,
    /// Hornos del mundo (Fase 7): posición -> estado. Vacío en los
    /// guardados legacy (v2-v4).
    pub furnaces: Vec<((i32, i32, i32), crate::furnace::FurnaceState)>,
    /// Hora del mundo en ticks 0..24000 (Fase 8; wiki Daytime). Los
    /// guardados legacy (v2-v5) migran con el ciclo en el tick 0.
    pub world_time: u32,
    /// Estado de comida (Fase 9; wiki Food/Hunger): hambre, saturación y
    /// agotamiento. Los guardados legacy (v2-v6) migran con hambre llena
    /// y la saturación inicial.
    pub food: FoodState,
    /// Aire bajo el agua en ticks 0..300 (Fase 11; wiki Water). Los
    /// guardados legacy (v2-v7) migran con el aire lleno.
    pub air: u16,
    /// Segundos ardiendo 0..255 (Fase 11; wiki Fire). Los guardados
    /// legacy (v2-v7) migran sin arder.
    pub burning: u8,
    /// Vagonetas del mundo (Fase 12B; wiki Minecart). Los guardados
    /// legacy (v2-v8) migran sin vagonetas.
    pub carts: Vec<crate::minecarts::SavedCart>,
    /// Cofres sueltos del mundo (Fase 12C; wiki Chest): posición -> 27
    /// ranuras. Los guardados legacy (v2-v9) migran sin cofres.
    pub chests: Vec<((i32, i32, i32), crate::chest::ChestSlots)>,
    /// Contenido de cofre de cada vagoneta, en el MISMO orden que
    /// `carts` (Fase 12C; wiki Minecart with Chest). Los guardados
    /// legacy (v2-v9) migran con todas las vagonetas vacías.
    pub cart_chest_slots: Vec<crate::chest::ChestSlots>,
    /// Chunks del NETHER (Fase 13C; wiki The Nether — "a second map").
    /// `None` en los guardados legacy (v11 y anteriores): el llamador
    /// genera uno nuevo determinista con `World::new_nether`.
    pub nether_chunks: Option<Vec<[u8; crate::world::CHUNK_AREA]>>,
    /// Chunks del END (Fase 14A; wiki The End). `None` en los guardados
    /// legacy (v12 y anteriores): el llamador genera uno nuevo
    /// determinista con `World::new_end`.
    pub end_chunks: Option<Vec<[u8; crate::world::CHUNK_AREA]>>,
    /// Dimensión del jugador al guardar (Fase 14A): 0 = Overworld,
    /// 1 = Nether, 2 = End ([`crate::world::Dim`]). Los legacy migran
    /// con 0 (Overworld); los v12 traían el byte `in_nether` (0/1).
    pub dim: u8,
    /// Fase 14C (wiki The End / Ender Dragon): ¿el decorado del End
    /// (pilares de obsidiana con remate de bedrock) ya fue generado?
    /// Los guardados <= v13 migran con 0 (la primera entrada al End
    /// genera los pilares).
    pub end_decor: u8,
    /// Fase 14C: ¿el Ender Dragon ya murió (santuario de bedrock +
    /// Dragon Egg + portal de salida construidos)? Los guardados
    /// <= v13 migran con 0 (el dragón vuelve a aparecer).
    pub dragon_dead: u8,
    /// Puntos de experiencia del jugador (Fase 15A; wiki Experience).
    /// Los guardados <= v14 migran con 0 puntos (la experiencia no se
    /// persistía entonces).
    pub xp: u32,
    /// Mesas de brewing del mundo (Fase 15B; wiki Brewing Stand):
    /// posición -> estado (reactivo + 3 botellas + progreso). Los
    /// guardados <= v15 migran sin mesas.
    pub brewing: Vec<((i32, i32, i32), crate::potions::BrewState)>,
    /// Efectos de poción del jugador (Fase 15B; wiki Potion): paquete
    /// de 20 bytes (4 efectos × nivel u8 + ticks u32). Los guardados
    /// <= v15 migran sin efectos.
    pub effects: [u8; 20],
    /// Mejora 2 (v23): efectos nuevos (Fire Resistance, Weakness,
    /// Slowness) = 15 B en la extensión (3 × nivel u8 + ticks u32).
    /// Los guardados <= v22 migran sin ellos.
    pub effects_extra: [u8; 15],
    /// Armadura equipada del jugador (Fase 16B; wiki Armor 2011):
    /// 4 ranuras (yelmo/pechera/pildoras/botas) de 9 B. Los guardados
    /// <= v16 migran con la armadura vacía.
    pub armor: [Slot; 4],
    /// Variantes de bloque del mundo (Fase 16E; wiki Stairs_2011 /
    /// Slab_2011): (dim, x, y, z, variante). Los guardados <= v17
    /// migran SIN variantes (el bloque no existía entonces).
    pub variants: Vec<(u8, i32, i32, i32, u8)>,
    /// Clima del Overworld (Fase 16F; wiki Weather): estado +
    /// temporizadores (kind/remain/next). Los guardados <= v18
    /// migran con `None` (el cargador crea un estado despejado con
    /// temporizador fresco — el RNG del clima no se persiste).
    pub weather: Option<crate::weather::WeatherState>,
    /// Modo hardcore del mundo (Fase 17A; wiki Hardcore): al morir,
    /// fin de juego SIN respawn. Los guardados <= v19 migran con
    /// `false` (survival normal).
    pub hardcore: bool,
    /// Jukeboxes del mundo con disco dentro (Fase 17B; wiki Jukebox):
    /// posición -> estado (disco + reproduciendo + segundos
    /// reproducidos). Los guardados <= v20 migran sin jukeboxes (el
    /// bloque no existía entonces).
    pub jukeboxes: Vec<((i32, i32, i32), crate::jukebox::JukeboxState)>,
    /// Máscara de logros consecuídos (Fase 17D; wiki Achievement):
    /// bit i = logro i del árbol Achievement_2011. Los guardados
    /// <= v21 migran con 0 (el sistema no existía entonces).
    pub achv_mask: u32,
    /// Dificultad del mundo (mejora 2; wiki Difficulty). Los guardados
    /// <= v22 migran con Normal (comportamiento previo del clon).
    pub difficulty: Difficulty,
    /// Bits altos de encantamientos (mejora 2; 7 encantamientos de
    /// armadura): entradas (loc, obj, slot, high u32) del bloque de
    /// extensión v23. `Slot.ench` es u64 y el cuerpo v22 guarda los 32
    /// bits bajos; aquí viajan los altos (sólo si son distintos de 0).
    #[allow(dead_code)]
    pub high_ench: Vec<(u8, u32, u8, u32)>,
    /// Versión de formato leída de la cabecera (para la lista de mundos).
    pub format_version: u32,
    /// Nombre del mundo (metadatos v24). `None` en guardados legacy.
    pub world_name: Option<String>,
    /// Versión del juego que creó/guardó el mundo (metadatos v24).
    /// `None` en guardados legacy (v23 y anteriores).
    pub game_version: Option<String>,
    /// Chunks dinámicos generados fuera de la región inicial 192×192,
    /// por dimensión (0=Overworld, 1=Nether, 2=End): pares
    /// `((cx, cz), voxels)`. Vacío en guardados <= v24.
    pub extra_chunks: [Vec<((i32, i32), [u8; CHUNK_AREA])>; 3],
    /// Trucos del modo 1 jugador (v28): permite comandos `/gamemode`,
    /// `/give`, `/tp`, etc. Los guardados <= v27 migran con `false`.
    pub cheats: bool,
}

/// Suma envoltoria de todos los bytes (checksum simple pero suficiente
/// para detectar corrupción accidental).
fn checksum(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0u32, |acc, &b| acc.wrapping_add(b as u32))
}

fn io_err(msg: &str) -> Error {
    Error::new(ErrorKind::InvalidData, msg.to_string())
}

/// Serializa un contenedor de ranuras (Fase 12C): desde v15 son 9 bytes
/// por ranura (ítem u16 + cantidad u8 + durabilidad u16 + paquete de
/// encantamientos u32, Fase 15A), mismo formato que las ranuras de
/// inventario. Los hornos NO usan esta función (sus ranuras siguen en
/// 5 bytes: un horno nunca contiene ítems encantados).
fn write_slots(buf: &mut Vec<u8>, slots: &[Slot]) {
    for s in slots {
        buf.extend_from_slice(&s.item.to_le_bytes());
        buf.push(s.count);
        buf.extend_from_slice(&s.dur.to_le_bytes());
        buf.extend_from_slice(&(s.ench as u32).to_le_bytes());
    }
}

/// Lee `n` ranuras del buffer en `off` (devuelve las ranuras y el nuevo
/// offset). Valida los ítems (cantidad > 0 requiere ítem válido). Los
/// IDs de ítem se migran con [`migrate_item_id`] (guardados legacy).
/// Desde v15 cada ranura trae además su paquete de encantamientos u32
/// (Fase 15A); los legacy cargan ranuras sin encantar.
fn read_slots(
    buf: &[u8],
    off: usize,
    n: usize,
    version: u32,
    what: &str,
) -> std::io::Result<(Vec<Slot>, usize)> {
    let mut off = off;
    let mut slots = Vec::with_capacity(n);
    for _ in 0..n {
        let item =
            migrate_item_id(version, u16::from_le_bytes(buf[off..off + 2].try_into().unwrap()));
        off += 2;
        let count = buf[off];
        off += 1;
        let dur = u16::from_le_bytes(buf[off..off + 2].try_into().unwrap());
        off += 2;
        // El paquete de encantamientos existe desde v15 (Fase 15A).
        let ench = if version >= LEGACY_V15 {
            let e = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as u64;
            off += 4;
            e
        } else {
            0
        };
        if count > 0 && !crate::items::valid(item) {
            return Err(io_err(&format!("ítem de {} inválido: {}", what, item)));
        }
        slots.push(Slot { item, count, dur, ench });
    }
    Ok((slots, off))
}

/// Guarda el mundo + jugador + opciones + inventario + drops + hornos +
/// hora del mundo + comida en `path`. Devuelve los bytes escritos.
/// Fase 13C (wiki The Nether): `nether` es el segundo mapa; Fase 14A
/// (wiki The End): `end` es el TERCER mapa y `dim` (0/1/2) indica en qué
/// dimensión está el jugador. **ORDEN CANÓNICO**: `world` debe ser el
/// Overworld, `nether` el Nether y `end` el End SIEMPRE (aunque el
/// jugador esté en otra dimensión: `Boot.world` es el mundo ACTIVO, así
/// que el llamador debe pasarlos en el orden correcto). La semilla del
/// archivo es la del Overworld (`world.seed()`).
/// Guarda el mundo con el nombre por defecto («Mundo») y la versión
/// actual del juego en los metadatos v24. Firma histórica conservada
/// para los tests y llamadas existentes.
pub fn save_world(
    path: &str,
    world: &World,
    nether: &World,
    end: &World,
    dim: u8,
    player: &Player,
    spawn: Vec3,
    slot: usize,
    sens_mult: f32,
    fov_deg: f32,
    inventory: &Inventory,
    drops: &DropManager,
    furnaces: &crate::furnace::FurnaceRegistry,
    world_time: u32,
    food: &FoodState,
    carts: &crate::minecarts::CartManager,
    chests: &crate::chest::ChestRegistry,
    end_decor: u8,
    dragon_dead: u8,
    brewing: &std::collections::BTreeMap<(i32, i32, i32), crate::potions::BrewState>,
    weather: &crate::weather::WeatherState,
    hardcore: bool,
    jukeboxes: &crate::jukebox::JukeboxRegistry,
    achv_mask: u32,
) -> std::io::Result<u64> {
    save_world_impl(
        path, world, nether, end, dim, player, spawn, slot, sens_mult, fov_deg,
        inventory, drops, furnaces, world_time, food, carts, chests, end_decor,
        dragon_dead, brewing, weather, hardcore, jukeboxes, achv_mask, false, "Mundo",
    )
}

/// Como [`save_world`] pero grabando `world_name` como nombre del mundo
/// en los metadatos v24 (junto con [`GAME_VERSION`]).
#[allow(clippy::too_many_arguments, dead_code)]
pub fn save_world_named(
    path: &str,
    world: &World,
    nether: &World,
    end: &World,
    dim: u8,
    player: &Player,
    spawn: Vec3,
    slot: usize,
    sens_mult: f32,
    fov_deg: f32,
    inventory: &Inventory,
    drops: &DropManager,
    furnaces: &crate::furnace::FurnaceRegistry,
    world_time: u32,
    food: &FoodState,
    carts: &crate::minecarts::CartManager,
    chests: &crate::chest::ChestRegistry,
    end_decor: u8,
    dragon_dead: u8,
    brewing: &std::collections::BTreeMap<(i32, i32, i32), crate::potions::BrewState>,
    weather: &crate::weather::WeatherState,
    hardcore: bool,
    jukeboxes: &crate::jukebox::JukeboxRegistry,
    achv_mask: u32,
    world_name: &str,
) -> std::io::Result<u64> {
    save_world_named_cheats(
        path, world, nether, end, dim, player, spawn, slot, sens_mult, fov_deg,
        inventory, drops, furnaces, world_time, food, carts, chests, end_decor,
        dragon_dead, brewing, weather, hardcore, jukeboxes, achv_mask, false,
        world_name,
    )
}

/// Como [`save_world_named`] pero guardando además el flag de trucos del
/// modo 1 jugador (formato v28). Lo usa el guardado del Boot en `main.rs`.
#[allow(clippy::too_many_arguments)]
pub fn save_world_named_cheats(
    path: &str,
    world: &World,
    nether: &World,
    end: &World,
    dim: u8,
    player: &Player,
    spawn: Vec3,
    slot: usize,
    sens_mult: f32,
    fov_deg: f32,
    inventory: &Inventory,
    drops: &DropManager,
    furnaces: &crate::furnace::FurnaceRegistry,
    world_time: u32,
    food: &FoodState,
    carts: &crate::minecarts::CartManager,
    chests: &crate::chest::ChestRegistry,
    end_decor: u8,
    dragon_dead: u8,
    brewing: &std::collections::BTreeMap<(i32, i32, i32), crate::potions::BrewState>,
    weather: &crate::weather::WeatherState,
    hardcore: bool,
    jukeboxes: &crate::jukebox::JukeboxRegistry,
    achv_mask: u32,
    cheats: bool,
    world_name: &str,
) -> std::io::Result<u64> {
    save_world_impl(
        path, world, nether, end, dim, player, spawn, slot, sens_mult, fov_deg,
        inventory, drops, furnaces, world_time, food, carts, chests, end_decor,
        dragon_dead, brewing, weather, hardcore, jukeboxes, achv_mask, cheats,
        world_name,
    )
}

fn save_world_impl(
    path: &str,
    world: &World,
    nether: &World,
    end: &World,
    dim: u8,
    player: &Player,
    spawn: Vec3,
    slot: usize,
    sens_mult: f32,
    fov_deg: f32,
    inventory: &Inventory,
    drops: &DropManager,
    furnaces: &crate::furnace::FurnaceRegistry,
    world_time: u32,
    food: &FoodState,
    carts: &crate::minecarts::CartManager,
    chests: &crate::chest::ChestRegistry,
    end_decor: u8,
    dragon_dead: u8,
    brewing: &std::collections::BTreeMap<(i32, i32, i32), crate::potions::BrewState>,
    weather: &crate::weather::WeatherState,
    hardcore: bool,
    jukeboxes: &crate::jukebox::JukeboxRegistry,
    achv_mask: u32,
    cheats: bool,
    world_name: &str,
) -> std::io::Result<u64> {
    let n_chunks = CHUNKS_X * CHUNKS_Z;
    let mut buf: Vec<u8> =
        Vec::with_capacity(16 + 3 * n_chunks * crate::world::CHUNK_AREA + 64);
    buf.extend_from_slice(MAGIC);
    buf.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    buf.extend_from_slice(&world.seed().to_le_bytes());
    buf.extend_from_slice(&(n_chunks as u32).to_le_bytes());
    // El cuerpo clásico guarda SIEMPRE los 144 chunks de la región
    // inicial; los chunks dinámicos (índices >= 144) van en la extensión
    // v25 tras los metadatos.
    let base_chunks = CHUNKS_X * CHUNKS_Z;
    for i in 0..base_chunks {
        buf.extend_from_slice(world.chunk_data(i));
    }
    // Fase 13C (v12): chunks del NETHER, JUSTO después de los del
    // Overworld (wiki The Nether — "a second map"). Fase 14A (v13):
    // tras ellos, los del END ("a third map") y el byte `dim` (0/1/2).
    for i in 0..base_chunks {
        buf.extend_from_slice(nether.chunk_data(i));
    }
    for i in 0..base_chunks {
        buf.extend_from_slice(end.chunk_data(i));
    }
    buf.push(dim);
    buf.extend_from_slice(&spawn.x.to_le_bytes());
    buf.extend_from_slice(&spawn.y.to_le_bytes());
    buf.extend_from_slice(&spawn.z.to_le_bytes());
    buf.extend_from_slice(&player.pos.x.to_le_bytes());
    buf.extend_from_slice(&player.pos.y.to_le_bytes());
    buf.extend_from_slice(&player.pos.z.to_le_bytes());
    buf.extend_from_slice(&player.yaw.to_le_bytes());
    buf.extend_from_slice(&player.pitch.to_le_bytes());
    buf.extend_from_slice(&player.health.to_le_bytes());
    buf.extend_from_slice(&player.fall_distance.to_le_bytes());
    buf.push(player.on_ground as u8);
    buf.push(player.flying as u8);
    buf.push(player.dead as u8);
    buf.extend_from_slice(&(slot as u32).to_le_bytes());
    buf.extend_from_slice(&sens_mult.to_le_bytes());
    buf.extend_from_slice(&fov_deg.to_le_bytes());
    buf.push(player.mode.to_u8());

    // Mejora 2 (v23): entradas de bits altos de encantamientos (loc,
    // obj, slot, high u32) que viajan en la extensión opcional final.
    let mut high_entries: Vec<(u8, u32, u8, u32)> = Vec::new();
    let push_high = |entries: &mut Vec<(u8, u32, u8, u32)>,
                     loc: u8,
                     obj: u32,
                     slot: u8,
                     ench: u64| {
        let high = (ench >> 32) as u32;
        if high != 0 {
            entries.push((loc, obj, slot, high));
        }
    };
    // Inventario (v15, Fase 15A): 36 ranuras × (ítem u16 + cantidad u8
    // + dur u16 + ench u32). La durabilidad (Fase 6; wiki Durability)
    // solo aplica a herramientas; el paquete de encantamientos (wiki
    // Enchanting) viaja en cada ranura. En v23 el cuerpo conserva los
    // 32 bits bajos (layout v22) y los altos van a la extensión.
    for (i, s) in inventory.slots.iter().enumerate() {
        buf.extend_from_slice(&s.item.to_le_bytes());
        buf.push(s.count);
        buf.extend_from_slice(&s.dur.to_le_bytes());
        buf.extend_from_slice(&(s.ench as u32).to_le_bytes());
        push_high(&mut high_entries, 0, 0, i as u8, s.ench);
    }
    // Drops (v15): cantidad + datos de cada drop (con durabilidad y
    // paquete de encantamientos). Fase 13C (v12): byte extra de
    // dimensión antes del ench; Fase 15A (v15): ench u32 al final.
    buf.extend_from_slice(&(drops.drops.len() as u32).to_le_bytes());
    for (i, d) in drops.drops.iter().enumerate() {
        buf.extend_from_slice(&d.pos.x.to_le_bytes());
        buf.extend_from_slice(&d.pos.y.to_le_bytes());
        buf.extend_from_slice(&d.pos.z.to_le_bytes());
        buf.extend_from_slice(&d.item.to_le_bytes());
        buf.push(d.count);
        buf.extend_from_slice(&d.dur.to_le_bytes());
        buf.extend_from_slice(&d.age.to_le_bytes());
        buf.push(d.dim as u8);
        buf.extend_from_slice(&(d.ench as u32).to_le_bytes());
        push_high(&mut high_entries, 2, i as u32, 0, d.ench);
    }
    // Hornos (v5, Fase 7): cantidad + estado de cada horno (posición,
    // ranuras, llama y progreso de fundición). BTreeMap -> orden
    // determinista por posición.
    buf.extend_from_slice(&(furnaces.len() as u32).to_le_bytes());
    for (pos, f) in furnaces.iter() {
        buf.extend_from_slice(&pos.0.to_le_bytes());
        buf.extend_from_slice(&pos.1.to_le_bytes());
        buf.extend_from_slice(&pos.2.to_le_bytes());
        for s in f.slots.iter() {
            buf.extend_from_slice(&s.item.to_le_bytes());
            buf.push(s.count);
            buf.extend_from_slice(&s.dur.to_le_bytes());
        }
        buf.extend_from_slice(&f.burn.to_le_bytes());
        buf.extend_from_slice(&f.burn_max.to_le_bytes());
        buf.extend_from_slice(&f.cook.to_le_bytes());
        buf.extend_from_slice(&f.cook_item.to_le_bytes());
    }
    // Hora del mundo (v6, Fase 8): tick del ciclo día/noche (0..24000).
    buf.extend_from_slice(&(world_time % crate::time::DAY_TICKS).to_le_bytes());
    // Comida (v7, Fase 9): hambre u8 (0..20) + saturación f32 +
    // agotamiento f32 (wiki Food/Hunger).
    buf.push(food.food.clamp(0, 255) as u8);
    buf.extend_from_slice(&food.saturation.to_le_bytes());
    buf.extend_from_slice(&food.exhaustion.to_le_bytes());
    // Aire y fuego (v8, Fase 11): aire bajo el agua en ticks (u16, wiki
    // Water) + segundos ardiendo (u8, wiki Fire).
    buf.extend_from_slice(&player.air.to_le_bytes());
    buf.push(player.burning.clamp(0.0, 255.0) as u8);
    // Vagonetas (v9, Fase 12B): cantidad + datos de cada una (posición,
    // heading, velocidad, celda de raíl, tipo y combustible del horno).
    // El jugador montado NO se persiste (la vagoneta queda en la vía).
    // Fase 13C (v12): byte extra de dimensión al final de cada registro.
    let saved = carts.to_saved();
    buf.extend_from_slice(&(saved.len() as u32).to_le_bytes());
    for c in saved {
        buf.extend_from_slice(&c.pos.x.to_le_bytes());
        buf.extend_from_slice(&c.pos.y.to_le_bytes());
        buf.extend_from_slice(&c.pos.z.to_le_bytes());
        buf.extend_from_slice(&c.heading.x.to_le_bytes());
        buf.extend_from_slice(&c.heading.y.to_le_bytes());
        buf.extend_from_slice(&c.heading.z.to_le_bytes());
        buf.extend_from_slice(&c.speed.to_le_bytes());
        buf.extend_from_slice(&c.cell.0.to_le_bytes());
        buf.extend_from_slice(&c.cell.1.to_le_bytes());
        buf.extend_from_slice(&c.cell.2.to_le_bytes());
        buf.push(c.kind.as_u8());
        buf.extend_from_slice(&c.fuel.to_le_bytes());
        buf.push(c.dim as u8);
    }
    // Cofres (v10, Fase 12C; wiki Chest / Minecart with Chest): cofres
    // sueltos (posición + 27 ranuras) y, en el orden de las vagonetas de
    // la sección v9, el contenido de cofre de cada una.
    buf.extend_from_slice(&(chests.len() as u32).to_le_bytes());
    for (ci, ((x, y, z), slots)) in chests.iter().enumerate() {
        buf.extend_from_slice(&x.to_le_bytes());
        buf.extend_from_slice(&y.to_le_bytes());
        buf.extend_from_slice(&z.to_le_bytes());
        write_slots(&mut buf, slots);
        for (si, slot) in slots.iter().enumerate() {
            push_high(&mut high_entries, 3, ci as u32, si as u8, slot.ench);
        }
    }
    let cart_sets = carts.chest_slot_sets();
    buf.extend_from_slice(&(cart_sets.len() as u32).to_le_bytes());
    for (ci, set) in cart_sets.iter().enumerate() {
        write_slots(&mut buf, set);
        for (si, slot) in set.iter().enumerate() {
            push_high(&mut high_entries, 4, ci as u32, si as u8, slot.ench);
        }
    }
    // Fase 14C (v14): flags del End al FINAL de la cola —`end_decor`
    // (pilares generados) y `dragon_dead` (santuario + huevo construidos).
    buf.push(end_decor);
    buf.push(dragon_dead);
    // Fase 15A (v15): experiencia del jugador (wiki Experience), justo
    // antes del checksum.
    buf.extend_from_slice(&player.xp.to_le_bytes());
    // Fase 15B (v16): mesas de brewing + efectos de poción al FINAL de
    // la cola. Contador + entradas (posición 3×i32 + reactivo 9 B +
    // 3 botellas 3×9 B + progreso u16 = 50 B por mesa) + paquete de
    // efectos (20 B).
    buf.extend_from_slice(&(brewing.len() as u32).to_le_bytes());
    for ((x, y, z), st) in brewing.iter() {
        buf.extend_from_slice(&x.to_le_bytes());
        buf.extend_from_slice(&y.to_le_bytes());
        buf.extend_from_slice(&z.to_le_bytes());
        write_slots(&mut buf, std::slice::from_ref(&st.ingredient));
        write_slots(&mut buf, &st.bottles);
        buf.extend_from_slice(&st.progress.to_le_bytes());
    }
    buf.extend_from_slice(&player.effects.pack());
    // Fase 16B (v17): armadura equipada (wiki Armor 2011) al FINAL de
    // la cola — 4 ranuras × 9 B (ítem u16 + cantidad u8 + dur u16 +
    // ench u32), mismo formato que las ranuras de inventario.
    for (i, s) in player.armor.iter().enumerate() {
        buf.extend_from_slice(&s.item.to_le_bytes());
        buf.push(s.count);
        buf.extend_from_slice(&s.dur.to_le_bytes());
        buf.extend_from_slice(&(s.ench as u32).to_le_bytes());
        push_high(&mut high_entries, 1, 0, i as u8, s.ench);
    }
    // Fase 16E (v18): variantes de bloque (orientación de escalera /
    // mitad de losa — `World.variants`, wiki Stairs_2011 / Slab_2011)
    // al FINAL de la cola: nº de entradas u32 + cada una (dim u8 +
    // pos 3×i32 + variante u8 = 14 B). Los TRES mundos contribuyen
    // con su tag de dimensión.
    let n_variants =
        world.variants.len() + nether.variants.len() + end.variants.len();
    buf.extend_from_slice(&(n_variants as u32).to_le_bytes());
    for w in [world, nether, end] {
        let d = w.dim.as_u8();
        for ((x, y, z), v) in w.variants.iter() {
            buf.push(d);
            buf.extend_from_slice(&x.to_le_bytes());
            buf.extend_from_slice(&y.to_le_bytes());
            buf.extend_from_slice(&z.to_le_bytes());
            buf.push(*v);
        }
    }
    // Fase 16F (v19): el CLIMA al FINAL de la cola (después de las
    // variantes): kind u8 (0=clear, 1=precip, 2=storm) + remain u32 +
    // next u32 = 9 B. El RNG del clima NO se persiste (los
    // temporizadores sí — ROADMAP 16F §4).
    buf.push(weather.kind.as_u8());
    buf.extend_from_slice(&weather.remain.to_le_bytes());
    buf.extend_from_slice(&weather.next.to_le_bytes());
    // Fase 17A (v20): el flag HARDCORE al FINAL de la cola (tras el
    // clima): 1 byte (0=survival, 1=hardcore — wiki Hardcore: variante
    // de Survival sin respawn). Los guardados <= v19 migran con 0.
    buf.push(hardcore as u8);
    // Fase 17B (v21): el registro de JUKEBOXES al FINAL de la cola
    // (tras el byte hardcore), formato compacto modelo brewing:
    // contador u32 + cada entrada (pos 3×i32 + disco u16 + playing u8
    // + elapsed f32 = 19 B). Los guardados <= v20 migran sin
    // jukeboxes (el bloque no existía entonces).
    buf.extend_from_slice(&(jukeboxes.len() as u32).to_le_bytes());
    for ((x, y, z), st) in jukeboxes.iter() {
        buf.extend_from_slice(&x.to_le_bytes());
        buf.extend_from_slice(&y.to_le_bytes());
        buf.extend_from_slice(&z.to_le_bytes());
        buf.extend_from_slice(&st.disc.to_le_bytes());
        buf.push(st.playing as u8);
        buf.extend_from_slice(&st.elapsed.to_le_bytes());
    }
    // Fase 17D (v22): la máscara de LOGROS al FINAL de la cola (tras
    // el registro de jukeboxes): u32 LE (bit i = logro i). Los
    // guardados <= v21 migran con 0 (el sistema no existía entonces).
    buf.extend_from_slice(&achv_mask.to_le_bytes());
    // Mejora 2 (v23) / v24: bloque de dificultad, efectos extra y bits
    // altos de encantamientos. En v23 era OPCIONAL (se omitía si todo
    // estaba en valores por defecto para conservar el cuerpo v22); en
    // v24 se escribe SIEMPRE para que el lector v24 sepa dónde empiezan
    // los metadatos del mundo. Formato:
    //   [difficulty u8][extra_effects 15 B][high_count u32]
    //   [entradas × 10 B: loc u8 + obj u32 + slot u8 + high u32]
    buf.push(player.difficulty.to_u8());
    buf.extend_from_slice(&player.effects.pack_extra());
    buf.extend_from_slice(&(high_entries.len() as u32).to_le_bytes());
    for (loc, obj, slot, high) in &high_entries {
        buf.push(*loc);
        buf.extend_from_slice(&obj.to_le_bytes());
        buf.push(*slot);
        buf.extend_from_slice(&high.to_le_bytes());
    }
    // v24 (varios mundos con nombre + versión del juego): metadatos
    // obligatorios al final de la cola, justo antes del checksum.
    //   magic "MRM1" (4 B)
    //   nombre: len u16 + UTF-8
    //   versión del juego: len u16 + UTF-8 (GAME_VERSION)
    let clean_name = sanitize_world_name(world_name);
    let ver = GAME_VERSION.as_bytes();
    buf.extend_from_slice(META_MAGIC);
    buf.extend_from_slice(&(clean_name.len() as u16).to_le_bytes());
    buf.extend_from_slice(clean_name.as_bytes());
    buf.extend_from_slice(&(ver.len() as u16).to_le_bytes());
    buf.extend_from_slice(ver);
    // v28: flag de trucos del modo 1 jugador (1 byte: 0/1).
    buf.push(cheats as u8);
    // v25: extensión OPCIONAL de chunks dinámicos (solo si alguno de los
    // tres mundos tiene chunks más allá de los 144 iniciales). Por cada
    // dimensión [Overworld, Nether, End]: contador u32 + entradas
    // (cx i32, cz i32, CHUNK_AREA bytes), ordenadas por (cx, cz). Si no
    // hay chunks dinámicos se omite por completo (cuerpo v24 idéntico).
    let has_extras = world.chunk_count() > base_chunks
        || nether.chunk_count() > base_chunks
        || end.chunk_count() > base_chunks;
    if has_extras {
        for w in [world, nether, end] {
            let mut extras: Vec<((i32, i32), &[u8; CHUNK_AREA])> = (base_chunks
                ..w.chunk_count())
                .map(|i| (w.chunk_coords(i), w.chunk_data(i)))
                .collect();
            extras.sort_by_key(|&(p, _)| p);
            buf.extend_from_slice(&(extras.len() as u32).to_le_bytes());
            for ((cx, cz), data) in extras {
                buf.extend_from_slice(&cx.to_le_bytes());
                buf.extend_from_slice(&cz.to_le_bytes());
                buf.extend_from_slice(data);
            }
        }
    }

    let sum = checksum(&buf);
    buf.extend_from_slice(&sum.to_le_bytes());

    // Escritura ATÓMICA: se escribe primero en `<path>.tmp` y solo se
    // sustituye el destino con `rename` cuando el archivo está completo
    // y sincronizado. Así un corte de luz/cierre durante el guardado
    // nunca deja `mundo.mcworld` truncado (el guardado anterior sigue
    // intacto). Antes de sustituir, si ya existía un guardado se
    // conserva una copia en `<path>.bak` (copia de seguridad rotativa).
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let tmp = format!("{}.tmp", path);
    let write_res = (|| -> std::io::Result<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(&buf)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if Path::new(path).exists() {
        let bak = format!("{}.bak", path);
        let _ = std::fs::copy(path, &bak);
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(buf.len() as u64)
}

/// ¿Existe un archivo de guardado en `path`?
pub fn save_exists(path: &str) -> bool {
    Path::new(path).exists()
}

/// Limpia y normaliza el nombre visible de un mundo: quita caracteres de
/// control, colapsa espacios, recorta a [`MAX_WORLD_NAME_CHARS`] y usa
/// «Mundo» si queda vacío. Conserva tildes y eñes (UTF-8).
pub fn sanitize_world_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| if c == '\u{00A0}' || c == '\t' || c == '\n' || c == '\r' { ' ' } else { c })
        .filter(|c| !c.is_control())
        .filter(|c| *c != '"' && *c != '\\')
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let truncated: String = collapsed.chars().take(MAX_WORLD_NAME_CHARS).collect();
    let trimmed = truncated.trim();
    if trimmed.is_empty() {
        "Mundo".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Convierte un nombre en un fragmento seguro para nombre de archivo
/// (minúsculas ASCII, dígitos y guiones; tildes transliteradas).
pub fn slugify_world_name(name: &str) -> String {
    let clean = sanitize_world_name(name);
    let mut out = String::new();
    let mut last_dash = false;
    for ch in clean.chars() {
        let lc = ch.to_lowercase().next().unwrap_or(ch);
        let mapped: Option<char> = match lc {
            c if c.is_ascii_alphanumeric() => Some(c),
            'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => Some('a'),
            'é' | 'è' | 'ë' | 'ê' => Some('e'),
            'í' | 'ì' | 'ï' | 'î' => Some('i'),
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'ø' => Some('o'),
            'ú' | 'ù' | 'ü' | 'û' => Some('u'),
            'ñ' => Some('n'),
            'ç' => Some('c'),
            ' ' | '-' | '_' | '.' | ',' | ':' | ';' | '/' | '\\' => Some('-'),
            _ => None,
        };
        if let Some(c) = mapped {
            if c == '-' {
                if !out.is_empty() && !last_dash {
                    out.push('-');
                    last_dash = true;
                }
            } else {
                out.push(c);
                last_dash = false;
            }
        }
    }
    let trimmed = out.trim_matches('-');
    let limited: String = trimmed.chars().take(28).collect();
    let limited = limited.trim_matches('-');
    if limited.is_empty() {
        "mundo".to_string()
    } else {
        limited.to_string()
    }
}

fn world_name_hash(name: &str) -> u16 {
    let mut h: u32 = 0x811c_9dc5;
    for b in sanitize_world_name(name).as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    let mixed = h ^ (h >> 16);
    (mixed & 0xffff) as u16
}

/// Ruta determinista de un mundo con nombre dentro de `dir`. El mismo
/// nombre produce siempre el mismo archivo (actualizar el mundo); dos
/// nombres con el mismo slug se diferencian por un hash del nombre.
pub fn named_save_path_in(dir: &str, name: &str) -> String {
    let clean = sanitize_world_name(name);
    let slug = slugify_world_name(&clean);
    let hash = world_name_hash(&clean);
    format!("{}/{}-{:04x}.mcworld", dir.trim_end_matches('/'), slug, hash)
}

/// Ruta determinista de un mundo con nombre en el directorio [`SAVES_DIR`].
pub fn named_save_path(name: &str) -> String {
    named_save_path_in(SAVES_DIR, name)
}

/// Siguiente nombre libre del estilo «Prefijo 1», «Prefijo 2»… que no
/// colisione con ningún archivo de `dir`.
pub fn next_world_name_in(dir: &str, prefix: &str) -> String {
    for i in 1..=9999u32 {
        let candidate = format!("{} {}", prefix, i);
        if !Path::new(&named_save_path_in(dir, &candidate)).exists() {
            return candidate;
        }
    }
    format!("{} {}", prefix, 9999)
}

/// Resumen ligero de un guardado para la lista de mundos. Si el archivo
/// está dañado, `error` contiene el motivo y `name` es el nombre de
/// archivo de respaldo.
#[derive(Clone, Debug)]
pub struct SaveInfo {
    pub path: String,
    pub name: String,
    /// Versión del juego grabada en los metadatos v24 (`None` en legacy).
    pub game_version: Option<String>,
    /// Versión de formato del guardado (0 si ni siquiera se pudo leer).
    pub format_version: u32,
    pub hardcore: bool,
    pub mode: GameMode,
    pub difficulty: Difficulty,
    /// Marca de modificación (segundos Unix) para ordenar la lista.
    pub modified: u64,
    /// Motivo legible si el guardado no se pudo inspeccionar.
    pub error: Option<String>,
}

impl SaveInfo {
    /// Etiqueta de versión del juego para la interfaz.
    pub fn version_label(&self) -> String {
        match &self.game_version {
            Some(v) => format!("v{}", v),
            None if self.format_version > 0 => {
                format!("sin versión registrada (formato v{})", self.format_version)
            }
            None => "versión desconocida".to_string(),
        }
    }

    /// Línea secundaria de la lista de mundos.
    pub fn details_label(&self) -> String {
        if let Some(err) = &self.error {
            return format!("Archivo dañado: {}", err);
        }
        let modo = if self.hardcore {
            "Hardcore".to_string()
        } else {
            self.mode.name().to_string()
        };
        format!(
            "Versión del juego: {}  ·  Formato v{}  ·  {} ({})",
            self.version_label(),
            self.format_version,
            modo,
            self.difficulty.label()
        )
    }
}

fn modified_secs(path: &Path) -> u64 {
    std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn fallback_world_name(path: &str) -> String {
    if path == SAVE_PATH {
        "Mundo principal".to_string()
    } else {
        Path::new(path)
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Mundo".to_string())
    }
}

/// Inspecciona un guardado (valida formato y extrae metadatos) para la
/// lista de mundos. Nunca falla: los archivos corruptos se devuelven con
/// `error = Some(...)` para mostrarlos en la interfaz.
pub fn inspect_save(path: &str) -> SaveInfo {
    let modified = modified_secs(Path::new(path));
    match load_world(path) {
        Ok(g) => SaveInfo {
            path: path.to_string(),
            name: g
                .world_name
                .clone()
                .unwrap_or_else(|| fallback_world_name(path)),
            game_version: g.game_version.clone(),
            format_version: g.format_version,
            hardcore: g.hardcore,
            mode: g.mode,
            difficulty: g.difficulty,
            modified,
            error: None,
        },
        Err(e) => SaveInfo {
            path: path.to_string(),
            name: fallback_world_name(path),
            game_version: None,
            format_version: 0,
            hardcore: false,
            mode: GameMode::Survival,
            difficulty: Difficulty::Normal,
            modified,
            error: Some(e.to_string()),
        },
    }
}

/// Lista los mundos guardados: el guardado clásico `legacy_path` (si
/// existe) y todos los `.mcworld` de `dir` (los `.bak`/`.tmp` se
/// ignoran). Ordena por fecha de modificación descendente y nombre.
pub fn list_saves_in(dir: &str, legacy_path: &str) -> Vec<SaveInfo> {
    let mut paths: Vec<String> = Vec::new();
    if !legacy_path.is_empty() && Path::new(legacy_path).is_file() {
        paths.push(legacy_path.to_string());
    }
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() {
                let is_world = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("mcworld"))
                    .unwrap_or(false);
                if is_world {
                    if let Some(s) = p.to_str() {
                        if s != legacy_path {
                            paths.push(s.to_string());
                        }
                    }
                }
            }
        }
    }
    let mut list: Vec<SaveInfo> = paths.iter().map(|p| inspect_save(p)).collect();
    list.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.path.cmp(&b.path))
    });
    list
}

/// Lista los mundos guardados en el directorio del juego.
pub fn list_saves() -> Vec<SaveInfo> {
    list_saves_in(SAVES_DIR, SAVE_PATH)
}

/// Carga y valida un archivo de guardado. Errores de `InvalidData` si el
/// magic, la versión, el tamaño o el checksum no cuadran.
/// Lee un chunk del buffer en el layout de `version`: v27/v28 traen 256 capas
/// (CHUNK_AREA), v26 trae 128 capas (V26_CHUNK_AREA) y <= v25 trae 64
/// capas (LEGACY_CHUNK_AREA). El layout es y-major en los tres casos, así
/// que las capas antiguas ocupan el prefijo y las superiores quedan AIR.
fn read_chunk_current(
    buf: &[u8],
    off: &mut usize,
    chunk_area: usize,
) -> [u8; crate::world::CHUNK_AREA] {
    let mut out = [0u8; crate::world::CHUNK_AREA];
    out[..chunk_area].copy_from_slice(&buf[*off..*off + chunk_area]);
    *off += chunk_area;
    out
}

pub fn load_world(path: &str) -> std::io::Result<LoadedGame> {
    let mut buf = Vec::new();
    File::open(path)?.read_to_end(&mut buf)?;

    // Un guardado truncado (p. ej. 0..15 bytes) debe devolver un error
    // legible, NUNCA entrar en pánico al indexar la cabecera.
    if buf.len() < 16 {
        return Err(io_err(&format!(
            "archivo de guardado truncado ({} bytes; cabecera mínima de 16)",
            buf.len()
        )));
    }
    if &buf[0..4] != MAGIC {
        return Err(io_err("magic inválido: no es un archivo de guardado válido"));
    }
    let version = u32::from_le_bytes(buf[4..8].try_into().unwrap());
    if version != FORMAT_VERSION
        && version != LEGACY_V2
        && version != LEGACY_V3
        && version != LEGACY_V4
        && version != LEGACY_V5
        && version != LEGACY_V6
        && version != LEGACY_V7
        && version != LEGACY_V8
        && version != LEGACY_V9
        && version != LEGACY_V10
        && version != LEGACY_V11
        && version != LEGACY_V12
        && version != LEGACY_V13
        && version != LEGACY_V14
        && version != LEGACY_V15
        && version != LEGACY_V16
        && version != LEGACY_V17
        && version != LEGACY_V18
        && version != LEGACY_V19
        && version != LEGACY_V20
        && version != LEGACY_V21
        && version != LEGACY_V22
        && version != LEGACY_V23
        && version != LEGACY_V24
        && version != LEGACY_V25
        && version != LEGACY_V26
        && version != LEGACY_V27
    {
        return Err(io_err(&format!(
            "versión de formato {} no soportada (actual: {}, legacy: 2..={})",
            version, FORMAT_VERSION, LEGACY_V27
        )));
    }
    let n_chunks = CHUNKS_X * CHUNKS_Z;
    // Tamaño mínimo: cabecera (16) + chunks + cola (12 spawn + 12 pos + 8
    // yaw/pitch + 4 health + 4 fall + 3 flags + 4 slot + 4 sens + 4 fov + 1
    // modo + 4 checksum) y, desde v3, inventario + contador de drops (4).
    // v4: ranuras de 5 bytes (con durabilidad); v3: 3 bytes.
    // v5: + contador de hornos (4). v6: + hora del mundo (4).
    // v7: + comida (hambre 1 + saturación 4 + agotamiento 4 = 9).
    // v8: + aire (2) + segundos ardiendo (1) = 3.
    // v9: + contador de vagonetas (4).
    // v10: + contador de cofres sueltos (4) + contador de conjuntos de
    // ranuras de vagoneta (4) — Fase 12C. v11: misma cola (solo cambia
    // la semántica de los IDs de ítems) — Fase 13A. v12: + byte
    // in_nether (1) — Fase 13C; los chunks del Nether y los bytes de
    // dimensión de drops/vagonetas son de tamaño variable (se cuentan
    // por su contador, como los drops desde v3).
    let tail_min = match version {
        // v24 (mundos con nombre/versión), v23 (mejora 2) y v22 (Fase 17D): misma cola fija v22
        // (máscara de logros incluida) antes de los bloques variables de
        // v23 (dificultad/encantamientos) y v24 (metadatos del mundo),
        // que se validan más abajo.
        FORMAT_VERSION | LEGACY_V27 | LEGACY_V26 | LEGACY_V25 | LEGACY_V24 | LEGACY_V23 | LEGACY_V22 => {
            60 + SLOTS * 9 + 4 + 4 + 4 + 9 + 3 + 4 + 4 + 4 + 1 + 2 + 4 + 4 + 20 + 4 * 9 + 4 + 9 + 4 + 4
        }
        // v21 (Fase 17B): el contador de jukeboxes (4 B) al FINAL de la
        // cola, además de la cola v20. Las entradas son de tamaño
        // variable (se cuentan por su contador, como las variantes).
        LEGACY_V21 => {
            60 + SLOTS * 9 + 4 + 4 + 4 + 9 + 3 + 4 + 4 + 4 + 1 + 2 + 4 + 4 + 20 + 4 * 9 + 4 + 9 + 4
        }
        // v20 (Fase 17A): el byte hardcore al FINAL de la cola, además
        // de la cola v19 (el clima).
        LEGACY_V20 => {
            60 + SLOTS * 9 + 4 + 4 + 4 + 9 + 3 + 4 + 4 + 4 + 1 + 2 + 4 + 4 + 20 + 4 * 9 + 4 + 9
        }
        // v19 (Fase 16F): el clima (kind u8 + remain u32 + next u32 =
        // 9 B) al FINAL de la cola, además de la cola v18.
        LEGACY_V19 => {
            60 + SLOTS * 9 + 4 + 4 + 4 + 9 + 3 + 4 + 4 + 4 + 1 + 2 + 4 + 4 + 20 + 4 * 9 + 4 + 9
        }
        // v18 (Fase 16E): el contador de variantes de bloque (4 B) al
        // FINAL de la cola, además de la cola v17. Las entradas son de
        // tamaño variable (se cuentan por su contador, como los
        // hornos/drops).
        LEGACY_V18 => {
            60 + SLOTS * 9 + 4 + 4 + 4 + 9 + 3 + 4 + 4 + 4 + 1 + 2 + 4 + 4 + 20 + 4 * 9 + 4
        }
        // v17 (Fase 16B): las 4 ranuras de armadura equipada (36 B) al
        // FINAL de la cola, además de la cola v16.
        LEGACY_V17 => {
            60 + SLOTS * 9 + 4 + 4 + 4 + 9 + 3 + 4 + 4 + 4 + 1 + 2 + 4 + 4 + 20 + 4 * 9
        }
        // v16 (Fase 15B): contador de mesas de brewing (4) + efectos de
        // poción (20) además de la cola v15. Las entradas de mesas son
        // de tamaño variable (se cuentan por su contador, como los
        // hornos/drops).
        LEGACY_V16 => {
            60 + SLOTS * 9 + 4 + 4 + 4 + 9 + 3 + 4 + 4 + 4 + 1 + 2 + 4 + 4 + 20
        }
        // v15 (Fase 15A): ranuras de inventario de 9 B (con paquete de
        // encantamientos) + 4 B de experiencia al final de la cola.
        LEGACY_V15 => 60 + SLOTS * 9 + 4 + 4 + 4 + 9 + 3 + 4 + 4 + 4 + 1 + 2 + 4,
        // v14 (Fase 14C): + 2 bytes del End (end_decor + dragon_dead).
        LEGACY_V14 => 60 + SLOTS * 5 + 4 + 4 + 4 + 9 + 3 + 4 + 4 + 4 + 1 + 2,
        LEGACY_V13 | LEGACY_V12 => 60 + SLOTS * 5 + 4 + 4 + 4 + 9 + 3 + 4 + 4 + 4 + 1,
        LEGACY_V11 | LEGACY_V10 => 60 + SLOTS * 5 + 4 + 4 + 4 + 9 + 3 + 4 + 4 + 4,
        LEGACY_V9 => 60 + SLOTS * 5 + 4 + 4 + 4 + 9 + 3 + 4,
        LEGACY_V8 => 60 + SLOTS * 5 + 4 + 4 + 4 + 9 + 3,
        LEGACY_V7 => 60 + SLOTS * 5 + 4 + 4 + 4 + 9,
        LEGACY_V6 => 60 + SLOTS * 5 + 4 + 4 + 4,
        LEGACY_V5 => 60 + SLOTS * 5 + 4 + 4,
        LEGACY_V4 => 60 + SLOTS * 5 + 4,
        LEGACY_V3 => 60 + SLOTS * 3 + 4,
        _ => 60,
    };
    let chunk_area = if version == LEGACY_V26 {
        crate::world::V26_CHUNK_AREA
    } else if version < LEGACY_V26 {
        crate::world::LEGACY_CHUNK_AREA
    } else {
        // v27 (256 capas), v28 (256 capas + trucos) y actual.
        crate::world::CHUNK_AREA
    };
    let mut min_len = 16 + n_chunks * chunk_area + tail_min;
    if version >= LEGACY_V12 {
        // Fase 13C (v12): los chunks del Nether ocupan lo mismo que los
        // del Overworld y van JUSTO después.
        min_len += n_chunks * chunk_area;
    }
    if version >= LEGACY_V13 {
        // Fase 14A (v13): los chunks del END ("a third map") van tras
        // los del Nether.
        min_len += n_chunks * chunk_area;
    }
    if buf.len() < min_len {
        return Err(io_err(&format!(
            "archivo demasiado pequeño ({} bytes, se esperaban >= {})",
            buf.len(),
            min_len
        )));
    }
    let seed = u32::from_le_bytes(buf[8..12].try_into().unwrap());
    let file_chunks = u32::from_le_bytes(buf[12..16].try_into().unwrap());
    if file_chunks as usize != n_chunks {
        return Err(io_err(&format!(
            "nº de chunks inválido ({}; se esperaban {})",
            file_chunks, n_chunks
        )));
    }

    // Checksum: suma de todo menos los últimos 4 bytes.
    let stored = u32::from_le_bytes(buf[buf.len() - 4..].try_into().unwrap());
    let calc = checksum(&buf[..buf.len() - 4]);
    if stored != calc {
        return Err(io_err(&format!(
            "checksum no coincide (guardado={}, calculado={}): archivo corrupto",
            stored, calc
        )));
    }

    let mut off = 16usize;
    let mut chunks: Vec<[u8; crate::world::CHUNK_AREA]> =
        Vec::with_capacity(n_chunks);
    for _ in 0..n_chunks {
        chunks.push(read_chunk_current(&buf, &mut off, chunk_area));
    }
    // Fase 13C/14A (v12/v13, wiki The Nether / The End — "a second
    // map" / "a third map"): los chunks del NETHER van JUSTO después
    // de los del Overworld; desde v13 les siguen los del END y el byte
    // `dim` (v12 traía el bool `in_nether`: 0/1). Los legacy (v11 y
    // anteriores) no los traían: None (el llamador regenera mundos
    // deterministas con World::new_nether / World::new_end) y el
    // jugador empieza en el Overworld.
    let mut nether_chunks: Option<Vec<[u8; crate::world::CHUNK_AREA]>> = None;
    let mut end_chunks: Option<Vec<[u8; crate::world::CHUNK_AREA]>> = None;
    let mut dim = crate::world::Dim::Overworld;
    if version >= LEGACY_V12 {
        let mut ne = Vec::with_capacity(n_chunks);
        for _ in 0..n_chunks {
            ne.push(read_chunk_current(&buf, &mut off, chunk_area));
        }
        nether_chunks = Some(ne);
        if version >= LEGACY_V13 {
            let mut en = Vec::with_capacity(n_chunks);
            for _ in 0..n_chunks {
                en.push(read_chunk_current(&buf, &mut off, chunk_area));
            }
            end_chunks = Some(en);
        }
        dim = crate::world::Dim::from_u8(buf[off]);
        off += 1;
    }
    let f32_at = |off: usize| f32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
    let spawn = macroquad::math::vec3(f32_at(off), f32_at(off + 4), f32_at(off + 8));
    off += 12;
    let player_pos = macroquad::math::vec3(f32_at(off), f32_at(off + 4), f32_at(off + 8));
    off += 12;
    let yaw = f32_at(off);
    let pitch = f32_at(off + 4);
    off += 8;
    let health = i32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
    off += 4;
    let fall_distance = f32_at(off);
    off += 4;
    let on_ground = buf[off] != 0;
    let flying = buf[off + 1] != 0;
    let dead = buf[off + 2] != 0;
    off += 3;
    let slot = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
    off += 4;
    let sens_mult = f32_at(off);
    off += 4;
    let fov_deg = f32_at(off);
    off += 4;
    let mode = GameMode::from_u8(buf[off]).ok_or_else(|| {
        io_err(&format!("modo de juego inválido en el guardado: {}", buf[off]))
    })?;
    off += 1;

    // Inventario y drops: v4..v8 (con durabilidad), v3 (sin durabilidad:
    // se asume durabilidad máxima en herramientas) o v2 legacy (nada).
    let (mut inventory, mut drops) = if version == LEGACY_V2 {
        (None, None)
    } else {
        let with_dur = version >= LEGACY_V4;
        let mut slots = [Slot::EMPTY; SLOTS];
        for s in slots.iter_mut() {
            let item = migrate_item_id(version, u16::from_le_bytes(buf[off..off + 2].try_into().unwrap()));
            off += 2;
            let count = buf[off];
            off += 1;
            if count > 0 && !crate::items::valid(item) {
                return Err(io_err(&format!(
                    "ítem de inventario inválido en el guardado: {}",
                    item
                )));
            }
            let dur = if with_dur {
                let d = u16::from_le_bytes(buf[off..off + 2].try_into().unwrap());
                off += 2;
                d
            } else {
                // v3 legacy: las herramientas (no existían entonces, pero
                // por si acaso) se cargan intactas; el resto, dur=0.
                crate::items::max_durability(item)
            };
            // Fase 15A (v15): paquete de encantamientos de la ranura.
            // Los legacy cargan ítems sin encantar.
            let ench = if version >= LEGACY_V15 {
                let e = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as u64;
                off += 4;
                e
            } else {
                0
            };
            *s = Slot { item, count, dur, ench };
        }
        let n_drops = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        let mut drops = Vec::with_capacity(n_drops.min(4096));
        for _ in 0..n_drops {
            let x = f32_at(off);
            let y = f32_at(off + 4);
            let z = f32_at(off + 8);
            off += 12;
            let item = migrate_item_id(
                version,
                u16::from_le_bytes(buf[off..off + 2].try_into().unwrap()),
            );
            off += 2;
            let count = buf[off];
            off += 1;
            let dur = if with_dur {
                let d = u16::from_le_bytes(buf[off..off + 2].try_into().unwrap());
                off += 2;
                d
            } else {
                crate::items::max_durability(item)
            };
            let age = f32_at(off);
            off += 4;
            // Fase 13C (v12): byte de dimensión del drop. Los legacy
            // (v11 y anteriores) migran con false (Overworld).
            let dim = if version >= LEGACY_V12 {
                // v12+: byte de dimensión (v12: 0/1; v13: 0/1/2).
                let d = crate::world::Dim::from_u8(buf[off]);
                off += 1;
                d
            } else {
                crate::world::Dim::Overworld
            };
            // Fase 15A (v15): paquete de encantamientos del drop (al
            // final del registro). Los legacy cargan ítems sin encantar.
            let ench = if version >= LEGACY_V15 {
                let e = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as u64;
                off += 4;
                e
            } else {
                0
            };
            if !crate::items::valid(item) {
                return Err(io_err(&format!("ítem de drop inválido: {}", item)));
            }
            drops.push(ItemDrop {
                pos: macroquad::math::vec3(x, y, z),
                vel: macroquad::math::vec3(0.0, 0.0, 0.0),
                item,
                count,
                dur,
                ench,
                age,
                dim,
                pickup_delay: 0.0,
                net_id: 0,
            });
        }
        (
            Some(Inventory {
                slots,
                cursor: Slot::EMPTY,
            }),
            Some(drops),
        )
    };

    // Hornos (v5..v11, Fase 7): posición -> estado. Los guardados legacy
    // (v2-v4) no los traían: registro vacío.
    let mut furnaces: Vec<((i32, i32, i32), crate::furnace::FurnaceState)> = Vec::new();
    if version >= LEGACY_V5
    {
        let n_furnaces = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        for _ in 0..n_furnaces.min(4096) {
            let x = i32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
            let y = i32::from_le_bytes(buf[off + 4..off + 8].try_into().unwrap());
            let z = i32::from_le_bytes(buf[off + 8..off + 12].try_into().unwrap());
            off += 12;
            if !(0..crate::world::WORLD_SIZE_X as i32).contains(&x)
                || !(0..crate::world::WORLD_HEIGHT as i32).contains(&y)
                || !(0..crate::world::WORLD_SIZE_Z as i32).contains(&z)
            {
                return Err(io_err(&format!(
                    "posición de horno fuera del mundo: ({}, {}, {})",
                    x, y, z
                )));
            }
            let mut fslots = [Slot::EMPTY; 3];
            for s in fslots.iter_mut() {
                let item =
                    migrate_item_id(version, u16::from_le_bytes(buf[off..off + 2].try_into().unwrap()));
                off += 2;
                let count = buf[off];
                off += 1;
                let dur = u16::from_le_bytes(buf[off..off + 2].try_into().unwrap());
                off += 2;
                if count > 0 && !crate::items::valid(item) {
                    return Err(io_err(&format!("ítem de horno inválido: {}", item)));
                }
                *s = Slot { item, count, dur, ench: 0 };
            }
            let burn = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
            off += 4;
            let burn_max = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
            off += 4;
            let cook = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
            off += 4;
            let cook_item =
                migrate_item_id(version, u16::from_le_bytes(buf[off..off + 2].try_into().unwrap()));
            off += 2;
            furnaces.push((
                (x, y, z),
                crate::furnace::FurnaceState {
                    slots: fslots,
                    burn,
                    burn_max,
                    cook,
                    cook_item,
                },
            ));
        }
    }

    // Hora del mundo (v6+, Fase 8): los guardados legacy (v2-v6) migran
    // con el ciclo en el tick 0 (inicio del día, wiki Daytime).
    let world_time = if version >= LEGACY_V6
    {
        let t = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
        off += 4;
        t % crate::time::DAY_TICKS
    } else {
        0
    };

    // Comida (v7+, Fase 9): los guardados legacy (v2-v6) migran con hambre
    // llena y la saturación inicial (wiki Food).
    let mut food = FoodState::new();
    if version >= LEGACY_V7
    {
        let f = buf[off] as i32;
        off += 1;
        let sat = f32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
        off += 4;
        let exh = f32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
        off += 4;
        food.set(f, Some(sat));
        food.exhaustion = exh.clamp(0.0, crate::food::EXH_PER_POINT);
    }

    // Aire y fuego (v8+, Fase 11): los guardados legacy (v2-v7) migran con
    // el aire lleno (300) y sin arder (wiki Water/Fire).
    let mut air = crate::player::MAX_AIR;
    let mut burning = 0u8;
    if version >= LEGACY_V8
    {
        air = u16::from_le_bytes(buf[off..off + 2].try_into().unwrap());
        off += 2;
        burning = buf[off];
        off += 1;
    }

    // Vagonetas (v9+, Fase 12B): los guardados legacy (v2-v8) no las
    // traían: lista vacía. El jugador montado no se persiste.
    let mut carts: Vec<crate::minecarts::SavedCart> = Vec::new();
    if version >= LEGACY_V9
    {
        let n_carts = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        for _ in 0..n_carts.min(4096) {
            let x = f32_at(off);
            let y = f32_at(off + 4);
            let z = f32_at(off + 8);
            off += 12;
            let hx = f32_at(off);
            let hy = f32_at(off + 4);
            let hz = f32_at(off + 8);
            off += 12;
            let speed = f32_at(off);
            off += 4;
            let cx = i32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
            let cy = i32::from_le_bytes(buf[off + 4..off + 8].try_into().unwrap());
            let cz = i32::from_le_bytes(buf[off + 8..off + 12].try_into().unwrap());
            off += 12;
            let kind = crate::minecarts::CartKind::from_u8(buf[off]);
            off += 1;
            let fuel = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
            off += 4;
            // Fase 13C/14A (v12+): byte de dimensión de la vagoneta
            // (v12: 0/1; v13: 0/1/2). Los legacy (v11 y anteriores)
            // migran con Overworld.
            let dim = if version >= LEGACY_V12 {
                let d = crate::world::Dim::from_u8(buf[off]);
                off += 1;
                d
            } else {
                crate::world::Dim::Overworld
            };
            carts.push(crate::minecarts::SavedCart {
                pos: macroquad::math::vec3(x, y, z),
                heading: macroquad::math::vec3(hx, hy, hz),
                speed,
                cell: (cx, cy, cz),
                kind,
                fuel,
                dim,
            });
        }
    }

    // Cofres (v10, Fase 12C; wiki Chest / Minecart with Chest): cofres
    // sueltos (posición + 27 ranuras) + contenido de cofre de cada
    // vagoneta (en el orden de `carts`). Los guardados legacy (v2-v9)
    // no los traían: registro vacío y vagonetas vacías. La v10 SÍ los
    // trae (se leen y migran como el resto de ítems).
    let mut chests: Vec<((i32, i32, i32), crate::chest::ChestSlots)> = Vec::new();
    let mut cart_chest_slots: Vec<crate::chest::ChestSlots> = Vec::new();
    if version >= LEGACY_V10 {
        let n_chests = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        for _ in 0..n_chests.min(4096) {
            let x = i32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
            let y = i32::from_le_bytes(buf[off + 4..off + 8].try_into().unwrap());
            let z = i32::from_le_bytes(buf[off + 8..off + 12].try_into().unwrap());
            off += 12;
            if !(0..crate::world::WORLD_SIZE_X as i32).contains(&x)
                || !(0..crate::world::WORLD_HEIGHT as i32).contains(&y)
                || !(0..crate::world::WORLD_SIZE_Z as i32).contains(&z)
            {
                return Err(io_err(&format!(
                    "posición de cofre fuera del mundo: ({}, {}, {})",
                    x, y, z
                )));
            }
            let (v, off2) =
                read_slots(&buf, off, crate::chest::CHEST_SLOTS, version, "cofre")?;
            off = off2;
            let slots: crate::chest::ChestSlots = v.try_into().unwrap();
            chests.push(((x, y, z), slots));
        }
        let n_cart_sets = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        for _ in 0..n_cart_sets.min(4096) {
            let (v, off2) = read_slots(
                &buf,
                off,
                crate::chest::CHEST_SLOTS,
                version,
                "vagoneta con cofre",
            )?;
            off = off2;
            let slots: crate::chest::ChestSlots = v.try_into().unwrap();
            cart_chest_slots.push(slots);
        }
    }

    // Fase 14C (v14): flags del End al FINAL de la cola. Los guardados
    // <= v13 migran con ambos a 0 (la primera entrada al End genera los
    // pilares y el dragón vuelve a aparecer — misma política que los
    // mobs, que no se persisten).
    let mut end_decor = 0u8;
    let mut dragon_dead = 0u8;
    if version >= LEGACY_V14 {
        end_decor = buf[off];
        off += 1;
        dragon_dead = buf[off];
        off += 1;
    }
    // Fase 15A (v15): experiencia del jugador al FINAL de la cola. Los
    // guardados <= v14 migran con 0 puntos.
    let mut xp = 0u32;
    if version >= LEGACY_V15 {
        xp = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
        off += 4;
    }
    // Fase 15B (v16): mesas de brewing + efectos de poción. Los
    // guardados <= v15 migran sin mesas (registro vacío) y sin efectos.
    let mut brewing: Vec<((i32, i32, i32), crate::potions::BrewState)> = Vec::new();
    let mut effects = [0u8; 20];
    if version >= LEGACY_V16 {
        let n_brewing =
            u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        for _ in 0..n_brewing.min(4096) {
            let x = i32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
            let y = i32::from_le_bytes(buf[off + 4..off + 8].try_into().unwrap());
            let z = i32::from_le_bytes(buf[off + 8..off + 12].try_into().unwrap());
            off += 12;
            if !(0..crate::world::WORLD_SIZE_X as i32).contains(&x)
                || !(0..crate::world::WORLD_HEIGHT as i32).contains(&y)
                || !(0..crate::world::WORLD_SIZE_Z as i32).contains(&z)
            {
                return Err(io_err(&format!(
                    "posición de mesa de brewing fuera del mundo: ({}, {}, {})",
                    x, y, z
                )));
            }
            // Reactivo (1 ranura) + 3 botellas: ranuras de 9 B del
            // formato actual (v16+), con validación de ítems.
            let (v, off2) = read_slots(&buf, off, 1, version, "reactivo de brewing")?;
            off = off2;
            let ingredient = v[0];
            let (v, off2) = read_slots(&buf, off, 3, version, "botella de brewing")?;
            off = off2;
            let bottles: [crate::inventory::Slot; 3] = v.try_into().unwrap();
            let progress =
                u16::from_le_bytes(buf[off..off + 2].try_into().unwrap());
            off += 2;
            brewing.push((
                (x, y, z),
                crate::potions::BrewState {
                    ingredient,
                    bottles,
                    progress,
                },
            ));
        }
        effects.copy_from_slice(&buf[off..off + 20]);
        off += 20;
    }
    // Fase 16B (v17): armadura equipada al FINAL de la cola (4 ranuras
    // de 9 B). Los guardados <= v16 migran con la armadura vacía.
    let mut armor = [Slot::EMPTY; 4];
    if version >= LEGACY_V17 {
        let (v, off2) = read_slots(&buf, off, 4, version, "ranura de armadura")?;
        off = off2;
        armor.copy_from_slice(&v);
    }
    // Fase 16E (v18): variantes de bloque al FINAL de la cola (nº u32
    // + entradas de 14 B: dim u8 + pos 3×i32 + variante u8). Los
    // guardados <= v17 migran sin variantes. OJO: el gate es
    // `LEGACY_V18` (la versión EN QUE SE INTRODUCIERON), NO
    // `FORMAT_VERSION` (que subió a 19 con el clima de la 16F).
    let mut variants: Vec<(u8, i32, i32, i32, u8)> = Vec::new();
    if version >= LEGACY_V18 {
        if off + 4 > buf.len() - 4 {
            return Err(io_err("cola truncada: contador de variantes"));
        }
        let n = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        if off + n * 14 > buf.len() - 4 {
            return Err(io_err("cola truncada: variantes de bloque"));
        }
        for _ in 0..n {
            let d = buf[off];
            let x = i32::from_le_bytes(buf[off + 1..off + 5].try_into().unwrap());
            let y = i32::from_le_bytes(buf[off + 5..off + 9].try_into().unwrap());
            let z = i32::from_le_bytes(buf[off + 9..off + 13].try_into().unwrap());
            let v = buf[off + 13];
            off += 14;
            variants.push((d, x, y, z, v));
        }
    }

    // Fase 16F (v19): el clima al FINAL de la cola — 9 B (kind u8 +
    // remain u32 + next u32). Los guardados <= v18 migran con None
    // (el cargador crea un estado despejado con temporizador fresco;
    // el RNG del clima no se persiste). OJO: el gate es `LEGACY_V19`
    // (la versión EN QUE SE INTRODUCIERON), NO `FORMAT_VERSION` (que
    // subió a 20 con el flag hardcore de la 17A) — misma lección que
    // el gate de variantes de la 16E.
    let mut weather: Option<crate::weather::WeatherState> = None;
    if version >= LEGACY_V19 {
        if off + 9 > buf.len() - 4 {
            return Err(io_err("cola truncada: clima"));
        }
        let kind = crate::weather::Kind::from_u8(buf[off]);
        let remain = u32::from_le_bytes(buf[off + 1..off + 5].try_into().unwrap());
        let next = u32::from_le_bytes(buf[off + 5..off + 9].try_into().unwrap());
        off += 9;
        let mut w = crate::weather::WeatherState::new(crate::world::WORLD_SEED);
        w.kind = kind;
        w.remain = remain;
        w.next = next;
        weather = Some(w);
    }
    // Fase 17A (v20): el flag hardcore al FINAL de la cola — 1 byte
    // (0/1). Los guardados <= v19 migran con false (survival normal).
    // OJO: el gate es `LEGACY_V20` (la versión EN QUE SE INTRODUCIÓ),
    // NO `FORMAT_VERSION` (que subió a 21 con el registro de
    // jukeboxes de la 17B) — misma lección que el gate de variantes de
    // la 16E.
    let mut hardcore = false;
    if version >= LEGACY_V20 {
        if off + 1 > buf.len() - 4 {
            return Err(io_err("cola truncada: hardcore"));
        }
        hardcore = buf[off] != 0;
        off += 1;
    }
    // Fase 17B (v21): el registro de jukeboxes al FINAL de la cola —
    // contador u32 + entradas de 19 B (pos 3×i32 + disco u16 +
    // playing u8 + elapsed f32). Los guardados <= v20 migran sin
    // jukeboxes (el bloque no existía entonces). OJO: el gate es
    // `LEGACY_V21` (la versión EN QUE SE INTRODUCIÓ), NO
    // `FORMAT_VERSION` — misma lección que el gate de variantes.
    let mut jukeboxes: Vec<((i32, i32, i32), crate::jukebox::JukeboxState)> = Vec::new();
    if version >= LEGACY_V21 {
        if off + 4 > buf.len() - 4 {
            return Err(io_err("cola truncada: contador de jukeboxes"));
        }
        let n = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        if off + n * 19 > buf.len() - 4 {
            return Err(io_err("cola truncada: jukeboxes"));
        }
        for _ in 0..n {
            let x = i32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
            let y = i32::from_le_bytes(buf[off + 4..off + 8].try_into().unwrap());
            let z = i32::from_le_bytes(buf[off + 8..off + 12].try_into().unwrap());
            let disc = u16::from_le_bytes(buf[off + 12..off + 14].try_into().unwrap());
            let playing = buf[off + 14] != 0;
            let elapsed = f32::from_le_bytes(buf[off + 15..off + 19].try_into().unwrap());
            off += 19;
            jukeboxes.push((
                (x, y, z),
                crate::jukebox::JukeboxState {
                    disc,
                    playing,
                    elapsed,
                },
            ));
        }
    }
    // Fase 17D (v22): la máscara de logros al FINAL de la cola — 4 B
    // (u32 LE). Los guardados <= v21 migran con 0 (el sistema de
    // logros no existía entonces). OJO: el gate es `LEGACY_V22` (la
    // versión EN QUE SE INTRODUCIÓ), NO `FORMAT_VERSION` — misma
    // lección que el gate de jukeboxes de la 17B.
    let mut achv_mask: u32 = 0;
    if version >= LEGACY_V22 {
        if off + 4 > buf.len() - 4 {
            return Err(io_err("cola truncada: logros"));
        }
        achv_mask = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
        off += 4;
    }

    let end = buf.len() - 4;
    // Mejora 2 (v23): dificultad + efectos extra + bits altos de
    // encantamientos. En un guardado v23 era un bloque OPCIONAL (si no
    // había bytes extra, todo quedaba por defecto). En v24 el bloque
    // está SIEMPRE presente (lo escribe save_world_impl) para poder
    // delimitar los metadatos v24 que van justo después. Los v22 y
    // anteriores no lo traen.
    let mut difficulty = Difficulty::Normal;
    let mut effects_extra = [0u8; 15];
    let mut high_ench: Vec<(u8, u32, u8, u32)> = Vec::new();
    if version >= LEGACY_V23 {
        let has_block = version >= LEGACY_V24 || version >= FORMAT_VERSION || off < end;
        if has_block {
            if off + 20 > end {
                return Err(io_err("cola truncada: extensión v23"));
            }
            difficulty = Difficulty::from_u8(buf[off]).ok_or_else(|| {
                io_err(&format!("dificultad inválida en el guardado: {}", buf[off]))
            })?;
            off += 1;
            effects_extra.copy_from_slice(&buf[off..off + 15]);
            off += 15;
            let n_high = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
            off += 4;
            if off + n_high * 10 > end {
                return Err(io_err("cola truncada: bits altos de encantamientos"));
            }
            for _ in 0..n_high {
                let loc = buf[off];
                let obj = u32::from_le_bytes(buf[off + 1..off + 5].try_into().unwrap());
                let slot = buf[off + 5];
                let high = u32::from_le_bytes(buf[off + 6..off + 10].try_into().unwrap());
                off += 10;
                high_ench.push((loc, obj, slot, high));
            }
        }
    }

    // v24: metadatos obligatorios del mundo con nombre + versión del
    // juego. Los guardados <= v23 migran con None (se muestran como
    // «sin versión registrada» en la lista de mundos).
    let mut world_name: Option<String> = None;
    let mut game_version: Option<String> = None;
    if version >= LEGACY_V24 {
        if off + 8 > end {
            return Err(io_err("cola truncada: metadatos del mundo v24"));
        }
        if &buf[off..off + 4] != META_MAGIC {
            return Err(io_err("metadatos del mundo v24 ausentes o corruptos"));
        }
        off += 4;
        let name_len = u16::from_le_bytes(buf[off..off + 2].try_into().unwrap()) as usize;
        off += 2;
        if off + name_len > end {
            return Err(io_err("cola truncada: nombre del mundo"));
        }
        let name = std::str::from_utf8(&buf[off..off + name_len])
            .map_err(|_| io_err("nombre del mundo no es UTF-8 válido"))?
            .to_string();
        off += name_len;
        if off + 2 > end {
            return Err(io_err("cola truncada: longitud de versión del juego"));
        }
        let ver_len = u16::from_le_bytes(buf[off..off + 2].try_into().unwrap()) as usize;
        off += 2;
        if off + ver_len > end {
            return Err(io_err("cola truncada: versión del juego"));
        }
        let ver = std::str::from_utf8(&buf[off..off + ver_len])
            .map_err(|_| io_err("versión del juego no es UTF-8 válido"))?
            .to_string();
        off += ver_len;
        if name_len == 0 || name_len > MAX_WORLD_NAME_CHARS * 4 {
            return Err(io_err("nombre del mundo inválido en metadatos v24"));
        }
        if ver_len == 0 || ver_len > 64 {
            return Err(io_err("versión del juego inválida en metadatos v24"));
        }
        world_name = Some(name);
        game_version = Some(ver);
    }

    // v28: flag de trucos del modo 1 jugador (1 byte) tras los metadatos
    // v24 y antes de la extensión opcional de chunks dinámicos. Los
    // guardados <= v27 migran con trucos desactivados.
    let mut cheats = false;
    if version >= V28_CHEATS {
        if off + 1 > end {
            return Err(io_err("cola truncada: flag de trucos"));
        }
        if buf[off] > 1 {
            return Err(io_err(&format!("flag de trucos inválido: {}", buf[off])));
        }
        cheats = buf[off] != 0;
        off += 1;
    }

    // v25: chunks dinámicos opcionales (tras los metadatos). Si no hay
    // bytes extra, el mundo no tiene chunks fuera de la región inicial.
    let mut extra_chunks: [Vec<((i32, i32), [u8; CHUNK_AREA])>; 3] =
        [Vec::new(), Vec::new(), Vec::new()];
    if version >= LEGACY_V25 && off < end {
        for (d, slot) in extra_chunks.iter_mut().enumerate() {
            if off + 4 > end {
                return Err(io_err(&format!(
                    "extensión de chunks dinámicos truncada: contador (dim {})",
                    d
                )));
            }
            let n = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
            off += 4;
            if n > 8192 {
                return Err(io_err(&format!(
                    "demasiados chunks dinámicos ({}; máx 8192)",
                    n
                )));
            }
            let mut seen = std::collections::HashSet::new();
            for _ in 0..n {
                if off + 8 + chunk_area > end {
                    return Err(io_err("extensión de chunks dinámicos truncada: chunk"));
                }
                let cx = i32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
                let cz = i32::from_le_bytes(buf[off + 4..off + 8].try_into().unwrap());
                off += 8;
                if (0..CHUNKS_X as i32).contains(&cx)
                    && (0..CHUNKS_Z as i32).contains(&cz)
                {
                    return Err(io_err(&format!(
                        "chunk dinámico con coords iniciales ({}, {})",
                        cx, cz
                    )));
                }
                if !seen.insert((cx, cz)) {
                    return Err(io_err(&format!(
                        "chunk dinámico duplicado ({}, {})",
                        cx, cz
                    )));
                }
                let data = read_chunk_current(&buf, &mut off, chunk_area);
                slot.push(((cx, cz), data));
            }
        }
    }

    // La cola debe terminar exactamente antes del checksum.
    if off != buf.len() - 4 {
        return Err(io_err(&format!(
            "cola de tamaño inconsistente (offset {} != {})",
            off,
            buf.len() - 4
        )));
    }

    // Mejora 2 (v23): aplicar los bits altos de encantamientos a las
    // ranuras correspondientes (loc 0=inventario, 1=armadura, 2=drop,
    // 3=cofre, 4=cofre de vagoneta).
    for &(loc, obj, slot, high) in &high_ench {
        let hi = (high as u64) << 32;
        let apply = |s: &mut Slot| s.ench |= hi;
        match loc {
            0 => {
                let inv = inventory.as_mut().ok_or_else(|| io_err("bits altos: inventario ausente"))?;
                let s = inv.slots.get_mut(slot as usize)
                    .ok_or_else(|| io_err("bits altos: ranura de inventario fuera de rango"))?;
                apply(s);
            }
            1 => {
                if slot as usize >= armor.len() {
                    return Err(io_err("bits altos: ranura de armadura fuera de rango"));
                }
                apply(&mut armor[slot as usize]);
            }
            2 => {
                let list = drops.as_mut().ok_or_else(|| io_err("bits altos: drops ausentes"))?;
                let d = list.get_mut(obj as usize)
                    .ok_or_else(|| io_err("bits altos: drop fuera de rango"))?;
                d.ench |= hi;
            }
            3 => {
                let c = chests.get_mut(obj as usize)
                    .ok_or_else(|| io_err("bits altos: cofre fuera de rango"))?;
                let s = c.1.get_mut(slot as usize)
                    .ok_or_else(|| io_err("bits altos: ranura de cofre fuera de rango"))?;
                apply(s);
            }
            4 => {
                let c = cart_chest_slots.get_mut(obj as usize)
                    .ok_or_else(|| io_err("bits altos: cofre de vagoneta fuera de rango"))?;
                let s = c.get_mut(slot as usize)
                    .ok_or_else(|| io_err("bits altos: ranura de vagoneta fuera de rango"))?;
                apply(s);
            }
            _ => return Err(io_err(&format!("bits altos: localización inválida {}", loc))),
        }
    }

    Ok(LoadedGame {
        seed,
        chunks,
        spawn,
        player_pos,
        yaw,
        pitch,
        health,
        fall_distance,
        on_ground,
        flying,
        dead,
        slot,
        sens_mult,
        fov_deg,
        mode,
        inventory,
        drops,
        furnaces,
        world_time,
        food,
        air,
        burning,
        carts,
        chests,
        cart_chest_slots,
        nether_chunks,
        end_chunks,
        dim: dim.as_u8(),
        end_decor,
        dragon_dead,
        xp,
        brewing,
        effects,
        armor,
        variants,
        weather,
        hardcore,
        jukeboxes,
        achv_mask,
        difficulty,
        effects_extra,
        high_ench,
        format_version: version,
        world_name,
        game_version,
        extra_chunks,
        cheats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks;
    use crate::drops::DropManager;
    use crate::inventory::Inventory;
    use crate::items;
    use crate::world::WORLD_SEED;
    use macroquad::math::vec3;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    /// Ruta temporal única por test (los tests corren en paralelo).
    fn tmp_path(tag: &str) -> String {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir()
            .join(format!("mcbs_test_{}_{}_{}.bin", tag, std::process::id(), n))
            .to_str()
            .unwrap()
            .to_string()
    }

    /// Convierte un guardado actual (v28, chunks de 256 capas + trucos)
    /// al layout legacy de `version`: v27/v26 usan 256/128 capas, <= v25
    /// usa 64 capas en las dimensiones que esa versión incluía, y las
    /// versiones < v28 no llevan flag de trucos. Recalcula versión +
    /// checksum. Los tests legacy construyen desde el formato actual y
    /// degradan; este paso final recorta las capas superiores de cada
    /// chunk y retira el byte de trucos.
    fn finalize_legacy_version(buf: &mut Vec<u8>, version: u32) {
        assert!(version < FORMAT_VERSION, "finalize sólo para versiones legacy");
        let dims = if version < LEGACY_V12 {
            1usize
        } else if version == LEGACY_V12 {
            2usize
        } else {
            3usize
        };
        let n = CHUNKS_X * CHUNKS_Z;
        let new_area = crate::world::CHUNK_AREA;
        let old_area = if version == LEGACY_V26 {
            crate::world::V26_CHUNK_AREA
        } else if version <= LEGACY_V25 {
            crate::world::LEGACY_CHUNK_AREA
        } else {
            crate::world::CHUNK_AREA
        };
        let mut out = Vec::with_capacity(buf.len() - dims * n * (new_area - old_area));
        out.extend_from_slice(&buf[..16]);
        let mut off = 16usize;
        for _ in 0..dims * n {
            let ch = &buf[off..off + new_area];
            out.extend_from_slice(&ch[..old_area]);
            off += new_area;
        }
        out.extend_from_slice(&buf[off..]);
        // El guardado actual v28 escribe el byte de trucos justo tras los
        // metadatos v24; las versiones anteriores no lo llevan.
        if version < V28_CHEATS {
            if let Some(meta_end) = metadata_end_in_buf(&out) {
                if meta_end < out.len() - 4 && out[meta_end] <= 1 {
                    out.remove(meta_end);
                }
            }
        }
        out[4..8].copy_from_slice(&version.to_le_bytes());
        let len = out.len();
        let sum = checksum(&out[..len - 4]);
        out[len - 4..].copy_from_slice(&sum.to_le_bytes());
        *buf = out;
    }

    /// Devuelve el offset inmediatamente posterior a los metadatos v24
    /// (`MRM1` + nombre + versión) dentro de un guardado actual.
    fn metadata_end_in_buf(buf: &[u8]) -> Option<usize> {
        let end = buf.len().checked_sub(4)?;
        let mut search = 0usize;
        let mut found = None;
        while search + 4 <= end {
            let rel = buf[search..end].windows(4).position(|w| w == META_MAGIC)?;
            let start = search + rel;
            let mut off = start + 4;
            if off + 2 <= end {
                let nlen = u16::from_le_bytes(buf[off..off + 2].try_into().unwrap()) as usize;
                off += 2;
                if off + nlen + 2 <= end {
                    off += nlen;
                    let vlen = u16::from_le_bytes(buf[off..off + 2].try_into().unwrap()) as usize;
                    off += 2;
                    if off + vlen <= end && nlen > 0 && nlen <= MAX_WORLD_NAME_CHARS * 4 && vlen > 0 && vlen <= 64 {
                        found = Some(off + vlen);
                        break;
                    }
                }
            }
            search = start + 4;
        }
        found
    }

    /// Mundo de prueba con la tabla de variantes VACÍA. Fase 19: el
    /// worldgen planta calabazas con orientación aleatoria (variantes
    /// persistidas), y los tests de formato legacy construyen sus
    /// archivos degradando un v22 con `strip_v18_extras`, cuya búsqueda
    /// del contador de variantes empieza en k=0 — asume variantes
    /// vacías (si no, los bytes finales de la última entrada calabaza
    /// confunden el heurístico). Los tests de formato sólo les
    /// interesa el resto del contenido; las variantes explícitas las
    /// fijan ellas mismas con `set_variant`.
    fn legacy_world() -> World {
        let mut w = World::new(WORLD_SEED);
        w.variants.clear();
        w
    }

    fn sample_player() -> Player {
        let mut p = Player::new(vec3(96.5, 23.0, 96.5));
        p.pos = vec3(5.5, 40.25, 6.75);
        p.yaw = 1.3;
        p.pitch = -0.4;
        p.health = 13;
        p.fall_distance = 2.5;
        p.flying = true;
        p.set_mode(GameMode::Creative);
        p
    }

    /// Inventario de muestra con ítems distinguishables (Fase 6: incluye
    /// una herramienta desgastada para comprobar la durabilidad).
    fn sample_inventory() -> Inventory {
        let mut inv = Inventory::new();
        inv.add(blocks::DIRT as u16, 33);
        inv.add(items::COAL, 7);
        inv.add(items::DIAMOND, 2);
        // Herramienta desgastada (Fase 6): la durabilidad se persiste.
        inv.add(items::IRON_PICKAXE, 1);
        inv.slots[3].dur = 123;
        // Una ranura del inventario principal (fuera de la hotbar).
        inv.slots[20] = Slot {
            item: blocks::SAND as u16,
            count: 12,
            dur: 0,
        ench: 0,
        };
        inv
    }

    /// Drops de muestra (Fase 6: incluye una herramienta soltada).
    fn sample_drops() -> DropManager {
        let mut dm = DropManager::new();
        dm.spawn(vec3(1.5, 22.25, 3.5), blocks::COBBLESTONE as u16, 5);
        dm.spawn(vec3(8.5, 30.0, 8.5), items::APPLE, 1);
        dm.spawn_with_dur(vec3(4.5, 25.0, 4.5), items::STONE_AXE, 1, 40);
        dm
    }

    /// Mapea un ID de ítem del espacio ACTUAL (v21: 143..279) al
    /// espacio LEGACY, en cuatro escalones: v21→v20/v19 (los 126
    /// primeros ítems no-bloque, 143..=268, existían en v19/v20 como
    /// 142..267; los 11 discos de música 269..279 NO existían),
    /// v20/v19→v18 (los 125 primeros, 142..=266, existieron en v18
    /// como 140..264; la Snowball 267 no existía: un guardado legacy
    /// genuino nunca la trae), v18/v13→v12/v11 (los 59 primeros ítems
    /// no-bloque, 128..=186, existieron en v11/v12 como 112..170; los
    /// 3 últimos —perla de Ender, polvo de Blaze y ojo de Ender, Fase
    /// 14A— no existían) y v12/v11→v10 (los 53 primeros, 112..=164,
    /// existieron pre-v11 como 100..152).
    fn legacy_id(item: u16, target: u32) -> u16 {
        let mut item = item;
        // Deshacer el shift +1 de la Fase 17B (el Jukebox ocupa el ID
        // de bloque 142; FIRST_NON_BLOCK 142 -> 143): ítems actuales
        // 143..268 -> espacio v19/v20 142..267. Los discos de música
        // (269..279) quedan fuera del rango (no existían en v20).
        // Gate: sólo si el destino es v20 o más antiguo.
        if target <= LEGACY_V20
            && (V20_ITEM_BASE + V21_ITEM_SHIFT
                ..V20_ITEM_BASE + V20_ITEM_COUNT + V21_ITEM_SHIFT)
                .contains(&item)
        {
            item -= V21_ITEM_SHIFT;
        }
        // Deshacer el shift +2 de la Fase 16F (FIRST_NON_BLOCK 140 ->
        // 142): espacio v19/v20 142..267 -> v18 140..264. La Snowball
        // (267) queda fuera del rango (no existía en v18). Gate: sólo
        // si el destino es anterior al espacio v19/v20.
        if target < LEGACY_V19
            && (V18_ITEM_BASE + V19_ITEM_SHIFT
                ..V18_ITEM_BASE + V18_ITEM_COUNT + V19_ITEM_SHIFT)
                .contains(&item)
        {
            item -= V19_ITEM_SHIFT;
        }
        // Deshacer el shift +12 de la Fase 16E (FIRST_NON_BLOCK 128 ->
        // 140): espacio v18 140..264 -> v13..v17 128..252. Gate: sólo
        // si el destino es anterior al espacio v18.
        if target < LEGACY_V18
            && (V18_ITEM_BASE..V18_ITEM_BASE + V18_ITEM_COUNT).contains(&item)
        {
            item -= V18_ITEM_SHIFT;
        }
        if target <= LEGACY_V12 {
            // Deshacer el shift +16 de la Fase 14A (espacio v11/v12
            // 112..170 -> espacio v13 128..186).
            if (V17_ITEM_BASE..V17_ITEM_BASE + V12_ITEM_COUNT).contains(&item) {
                item -= V13_ITEM_SHIFT;
            }
        }
        if target <= LEGACY_V10 {
            // Deshacer el shift +12 de la Fase 13A (espacio v10
            // 100..152 -> espacio v11/v12 112..164).
            if (V12_ITEM_BASE..V12_ITEM_BASE + LEGACY_ITEM_COUNT).contains(&item) {
                item -= ITEM_ID_SHIFT;
            }
        }
        item
    }

    /// Demote a IDs legacy TODAS las secciones de ítems de un archivo
    /// escrito por `save_world` (layout v15 actual: ranuras de 9 B con
    /// paquete de encantamientos, drops de 26 B): inventario, drops,
    /// ranuras de hornos + ítem en cocción, cofres y contenidos de cofre
    /// de vagonetas. Los tests legacy quirúrgicos construyen desde un
    /// guardado actual; sin esto la migración del cargador corrompería
    /// las muestras (IDs anacrónicos). Con `target = LEGACY_V10`
    /// demotea al espacio v10 (destinos v10 y anteriores); con
    /// `target = LEGACY_V12` solo al espacio v11/v12 (112..170); con
    /// `target = LEGACY_V13..V17` el espacio v13..v17 (128..252); con
    /// `target = LEGACY_V18` el espacio v18 (140..264); con
    /// `target = LEGACY_V19/V20` el espacio v19/v20 (142..267).
    fn demote_item_ids(buf: &mut Vec<u8>, target: u32) {
        let demote_at = |buf: &mut Vec<u8>, off: usize| {
            let item = u16::from_le_bytes(buf[off..off + 2].try_into().unwrap());
            buf[off..off + 2].copy_from_slice(&legacy_id(item, target).to_le_bytes());
        };
        // Cabecera: magic(4) + versión(4) + semilla(4) + n_chunks(4)
        // + chunks del Overworld + chunks del NETHER (v12, Fase 13C)
        // + chunks del END (v13, Fase 14A) + byte dim (1) + spawn(12)
        // + cola del jugador hasta el modo (44).
        let head = 16
            + 3 * (CHUNKS_X * CHUNKS_Z) * crate::world::CHUNK_AREA
            + 1
            + 12
            + 44;
        // Inventario: 36 ranuras × 9 en v15 (ítem en +0).
        for s in 0..SLOTS {
            demote_at(buf, head + s * 9);
        }
        let mut off = head + SLOTS * 9;
        // Drops (v15): contador + n × 26 (12 pos + 2 ítem + 1 cant +
        // 2 dur + 4 edad + 1 dim + 4 ench; ítem en +12).
        let n_drops = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        for i in 0..n_drops {
            demote_at(buf, off + i * 26 + 12);
        }
        off += n_drops * 26;
        // Hornos: contador + n × 41 (12 pos + 3×5 ranuras + 4 burn
        // + 4 burn_max + 4 cook + 2 cook_item; ítems de ranura en
        // +12/+17/+22, ítem en cocción en +39). Las ranuras de horno
        // SIGEN en 5 B (nunca contienen ítems encantados).
        let n_furn = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        for i in 0..n_furn {
            let base = off + i * 41;
            demote_at(buf, base + 12);
            demote_at(buf, base + 17);
            demote_at(buf, base + 22);
            demote_at(buf, base + 39);
        }
        off += n_furn * 41;
        // Hora(4) + comida(9) + aire(2) + ardiendo(1) = 16.
        off += 16;
        // Vagonetas: contador + n × 46 en v12 (45 de siempre + 1 byte
        // de dimensión).
        let n_carts = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        off += 4 + n_carts * 46;
        // Cofres: contador + n × (12 + 27×9) en v15.
        let chest_rec = 12 + crate::chest::CHEST_SLOTS * 9;
        let n_chests = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        for i in 0..n_chests {
            let base = off + i * chest_rec;
            for s in 0..crate::chest::CHEST_SLOTS {
                demote_at(buf, base + 12 + s * 9);
            }
        }
        off += n_chests * chest_rec;
        // Conjuntos de ranuras de vagoneta: contador + n × (27×9).
        let n_sets = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        for i in 0..n_sets {
            let base = off + i * crate::chest::CHEST_SLOTS * 9;
            for s in 0..crate::chest::CHEST_SLOTS {
                demote_at(buf, base + s * 9);
            }
        }
    }

    /// Fase 15A: reduce un archivo del layout v15 al layout v14 exacto —
    /// quita el u32 de experiencia de la cola (justo antes del
    /// checksum) y los 4 bytes del paquete de encantamientos de cada
    /// ranura de inventario, cofre y contenido de cofre de vagoneta, y
    /// de cada drop. Las ranuras de horno NO cambian (siguen en 5 B).
    /// Los cortes se drenan de MAYOR a MENOR offset. Llamar ANTES de
    /// `strip_v14/v13/v12_extras` (que asumen tamaños de registro
    /// v14/v12) y DESPUÉS de `demote_item_ids` (que necesita los
    /// offsets v15).
    fn strip_v15_extras(buf: &mut Vec<u8>) {
        let chunk_area = crate::world::CHUNK_AREA;
        let head = 16
            + 3 * (CHUNKS_X * CHUNKS_Z) * chunk_area
            + 1
            + 12
            + 44;
        let mut cuts: Vec<(usize, usize)> = Vec::new();
        // Cola: xp u32 justo antes del checksum (los últimos 8 bytes
        // son [xp(4)][checksum(4)]).
        let n = buf.len();
        cuts.push((n - 8, 4));
        // Inventario: 36 ranuras × 9 (ench en +5..+9).
        for s in 0..SLOTS {
            cuts.push((head + s * 9 + 5, 4));
        }
        // Drops: contador + n × 26 (ench en +22..+26).
        let mut off = head + SLOTS * 9;
        let n_drops = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        let drops_data = off + 4;
        for i in 0..n_drops {
            cuts.push((drops_data + i * 26 + 22, 4));
        }
        off += 4 + n_drops * 26;
        // Hornos: contador + n × 41 (ranuras de 5 B — sin cambios).
        let n_furn = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        off += 4 + n_furn * 41;
        // Hora(4) + comida(9) + aire(2) + ardiendo(1) = 16.
        off += 16;
        // Vagonetas: contador + n × 46.
        let n_carts = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        off += 4 + n_carts * 46;
        // Cofres: contador + n × (12 + 27×9) (ench en cada ranura).
        let chest_rec = 12 + crate::chest::CHEST_SLOTS * 9;
        let n_chests = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        for i in 0..n_chests {
            let base = off + i * chest_rec;
            for s in 0..crate::chest::CHEST_SLOTS {
                cuts.push((base + 12 + s * 9 + 5, 4));
            }
        }
        off += n_chests * chest_rec;
        // Conjuntos de ranuras de vagoneta: contador + n × (27×9).
        let n_sets = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        for i in 0..n_sets {
            let base = off + i * crate::chest::CHEST_SLOTS * 9;
            for s in 0..crate::chest::CHEST_SLOTS {
                cuts.push((base + s * 9 + 5, 4));
            }
        }
        // Drenar de MAYOR a MENOR offset para no invalidar los
        // pendientes (todos los cortes son disjuntos).
        cuts.sort_unstable_by(|a, b| b.0.cmp(&a.0));
        for (start, len) in cuts {
            buf.drain(start..start + len);
        }
    }

    /// Fase 16B: retira la cola v17 (las 4 ranuras de armadura
    /// equipada, 36 B) de un archivo en layout v17, dejándolo en
    /// layout v16. Llamar ANTES de `strip_v16_extras` en los tests
    /// legacy (que degradan desde el formato actual).
    fn strip_v17_extras(buf: &mut Vec<u8>) {
        let n = buf.len();
        // Cola v17: [...][armor 4×9 = 36][checksum(4)]
        buf.drain(n - 4 - 36..n - 4);
    }

    /// Fase 17B: retira de un archivo en layout v21 la sección del
    /// registro de jukeboxes (contador u32 + entradas de 19 B), JUSTO
    /// antes del checksum. Escanea el k consistente: el contador debe
    /// estar en n-8-k*19 y valer k (con el registro vacío — el caso
    /// típico de los tests legacy — acierta en k=0 al instante).
    /// Llamar ANTES de `strip_v20_extras` en los tests legacy (que
    /// degradan desde el formato actual).
    fn strip_v21_extras(buf: &mut Vec<u8>) {
        let n = buf.len();
        // Cola v21: [juke_count(4)][entradas(k×19)][checksum(4)]
        let max_k = (n - 8) / 19;
        let mut found = None;
        for k in 0..=max_k {
            let off = n - 8 - k * 19;
            let v = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
            if v as usize == k {
                found = Some((off, k));
                break;
            }
        }
        let (off, k) = found.expect("sección de jukeboxes v21 no encontrada");
        buf.drain(off..off + 4 + k * 19);
    }

    /// Localiza el inicio del bloque v24 de metadatos (magic `MRM1`)
    /// verificando que su longitud declarada termina justo antes del
    /// checksum. Devuelve el offset del magic.
    fn v24_meta_offset(buf: &[u8]) -> Option<usize> {
        let end = buf.len().checked_sub(4)?;
        let mut found = None;
        if end >= 8 {
            for i in (0..=end - 4).rev() {
                if &buf[i..i + 4] == META_MAGIC {
                    // Intentar interpretar los metadatos desde i.
                    let mut off = i + 4;
                    if off + 2 <= end {
                        let nlen = u16::from_le_bytes(buf[off..off + 2].try_into().unwrap()) as usize;
                        off += 2;
                        if off + nlen + 2 <= end {
                            off += nlen;
                            let vlen = u16::from_le_bytes(buf[off..off + 2].try_into().unwrap()) as usize;
                            off += 2;
                            let meta_end = off + vlen;
                            if meta_end == end
                                || (meta_end + 1 == end && buf[meta_end] <= 1)
                            {
                                found = Some(i);
                                break;
                            }
                        }
                    }
                }
            }
        }
        found
    }

    /// Localiza el inicio del bloque v23 que precede a los metadatos v24:
    /// [difficulty u8][extra 15 B][n_high u32][n_high × 10 B].
    fn v23_block_start(buf: &[u8]) -> Option<usize> {
        let meta_off = v24_meta_offset(buf)?;
        if meta_off < 20 {
            return None;
        }
        let max_high = (meta_off - 20) / 10;
        for n_high in (0..=max_high).rev() {
            let start = meta_off - 20 - n_high * 10;
            let diff = buf[start];
            let count = u32::from_le_bytes(buf[start + 16..start + 20].try_into().unwrap()) as usize;
            if diff <= 3 && count == n_high {
                return Some(start);
            }
        }
        None
    }

    /// Retira SOLO los metadatos v24 de un archivo actual, dejando el
    /// bloque v23 (útil para construir un v23 legacy con extensión).
    fn strip_v24_metadata(buf: &mut Vec<u8>) {
        let meta_off = v24_meta_offset(buf).expect("metadatos v24 no encontrados");
        let end = buf.len() - 4;
        buf.drain(meta_off..end);
    }

    /// Retira el bloque v23 y los metadatos v24 de un archivo actual,
    /// dejando la cola v22 exacta (con la máscara de logros al final).
    fn strip_v23_v24_extras(buf: &mut Vec<u8>) {
        let start = v23_block_start(buf).expect("bloque v23/v24 no encontrado");
        let end = buf.len() - 4;
        buf.drain(start..end);
    }

    /// Fase 17D: retira los extras v24 (metadatos + bloque v23) y la
    /// máscara de LOGROS (u32) de un archivo actual, dejando el layout
    /// v21 (con los jukeboxes al final). Llamar ANTES de
    /// `strip_v21_extras` en los tests legacy (degradan desde el formato
    /// actual).
    fn strip_v22_extras(buf: &mut Vec<u8>) {
        if v24_meta_offset(buf).is_some() {
            strip_v23_v24_extras(buf);
        }
        let n = buf.len();
        // Cola v22: [...][jukeboxes][achv_mask 4][checksum(4)]
        buf.drain(n - 4 - 4..n - 4);
    }

    /// Fase 17A: retira el byte HARDCORE de un archivo en layout v20 —
    /// el último byte antes del checksum. Llamar ANTES de
    /// `strip_v19_extras`.
    fn strip_v20_extras(buf: &mut Vec<u8>) {
        let n = buf.len();
        // Cola v20: [...][weather 9][hardcore 1][checksum(4)]
        buf.drain(n - 4 - 1..n - 4);
    }

    /// Fase 16F: retira de un archivo en layout v19 la sección del
    /// clima (kind u8 + remain u32 + next u32 = 9 B), JUSTO antes del
    /// checksum. Llamar ANTES de `strip_v18_extras` en los tests
    /// legacy (que degradan desde el formato actual).
    fn strip_v19_extras(buf: &mut Vec<u8>) {
        let n = buf.len();
        // Cola v19: [...][weather 9][checksum(4)]
        buf.drain(n - 4 - 9..n - 4);
    }

    /// Fase 16E: retira de un archivo en layout v18 la sección de
    /// variantes de bloque (contador u32 + entradas de 14 B), JUSTO
    /// antes del checksum. Escanea el k consistente: el contador debe
    /// estar en n-8-k*14 y valer k (con el registro vacío — el caso
    /// típico de los tests legacy — acierta en k=0 al instante).
    /// Llamar ANTES de `strip_v17_extras`.
    fn strip_v18_extras(buf: &mut Vec<u8>) {
        let n = buf.len();
        // Cola v18: [var_count(4)][entradas(k×14)][checksum(4)]
        let max_k = (n - 8) / 14;
        let mut found = None;
        for k in 0..=max_k {
            let off = n - 8 - k * 14;
            let v = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
            if v as usize == k {
                found = Some((off, k));
                break;
            }
        }
        let (off, k) = found.expect("sección de variantes v18 no encontrada");
        buf.drain(off..off + 4 + k * 14);
    }

    /// Fase 15B: reduce un archivo del layout v16 al layout v15 exacto
    /// — quita la cola de brewing (contador u32 + entradas de 50 B
    /// cada una) y el paquete de efectos (20 B), JUSTO antes del
    /// checksum. Con el registro vacío (el caso de los tests legacy)
    /// son 4 + 20 = 24 bytes. Llamar ANTES de `strip_v15_extras`.
    fn strip_v16_extras(buf: &mut Vec<u8>) {
        let n = buf.len();
        // Cola v16: [brew_count(4)][entradas(n×50)][effects(20)][checksum(4)]
        let count_off = n - 4 - 20 - 4;
        let count =
            u32::from_le_bytes(buf[count_off..count_off + 4].try_into().unwrap()) as usize;
        let len = 4 + count * 50 + 20;
        buf.drain(count_off..count_off + len);
    }

    /// Fase 13C: retira de un archivo en layout v12 TODOS los extras de
    /// la v12 — chunks del Nether + byte in_nether + bytes de dimensión
    /// de drops y vagonetas — dejando el layout exacto de la v11 (byte
    /// a byte). Los tests legacy construyen desde un guardado actual y
    /// degradan la versión; sin esto el cargador malinterpretaría el
    /// archivo (leería los chunks del Nether como cola del jugador,
    /// etc.). Llamar DESPUÉS de `demote_item_ids` (que necesita los
    /// offsets v13) y de `strip_v13_extras` (que retira los chunks del
    /// End; tras ello el archivo ya está en layout v12).
    fn strip_v13_extras(buf: &mut Vec<u8>) {
        // Los chunks del END van JUSTO tras los del Nether (y antes del
        // byte `dim`, que en v12 era `in_nether` — mismo tamaño). Tras
        // este corte el archivo está en layout v12 exacto.
        let chunk_area = crate::world::CHUNK_AREA;
        let start = 16 + 2 * (CHUNKS_X * CHUNKS_Z) * chunk_area;
        let len = CHUNKS_X * CHUNKS_Z * chunk_area;
        buf.drain(start..start + len);
    }

    fn strip_v12_extras(buf: &mut Vec<u8>) {
        let chunk_area = crate::world::CHUNK_AREA;
        let n_chunks = CHUNKS_X * CHUNKS_Z;
        // Cabecera v12 (idéntica a la de demote_item_ids).
        let head = 16
            + 2 * n_chunks * chunk_area
            + 1
            + 12
            + 44;
        // Drops: datos en head + SLOTS×5 + 4, registros de 22 B
        // (dim en +21).
        let mut off = head + SLOTS * 5;
        let n_drops = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        let drops_data = off + 4;
        off += 4 + n_drops * 22;
        // Hornos: contador + n × 41.
        let n_furn = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        off += 4 + n_furn * 41;
        // Hora (4) + comida (9) + aire (2) + ardiendo (1) = 16.
        off += 16;
        // Vagonetas: contador + n × 46 (dim en +45).
        let n_carts = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()) as usize;
        let carts_data = off + 4;
        // Cortes de MAYOR a MENOR offset: los drains posteriores no
        // invalidan los offsets pendientes.
        let mut cuts: Vec<(usize, usize)> = Vec::new();
        for i in (0..n_carts).rev() {
            cuts.push((carts_data + i * 46 + 45, 1));
        }
        for i in (0..n_drops).rev() {
            cuts.push((drops_data + i * 22 + 21, 1));
        }
        // Chunks del Nether + byte in_nether (JUSTO tras los del
        // Overworld).
        cuts.push((16 + n_chunks * chunk_area, n_chunks * chunk_area + 1));
        for (start, len) in cuts {
            buf.drain(start..start + len);
        }
    }

    /// Fase 14C: retira los 2 bytes de cola de la v14 (`end_decor` +
    /// `dragon_dead`, JUSTO antes del checksum). Los tests legacy se
    /// construyen desde un guardado actual y degradan la versión; sin
    /// esto el cargador leería esos bytes como parte de la cola y el
    /// chequeo `off == buf.len() - 4` fallaría. `strip_v13/v12_extras`
    /// drenan el MEDIO del buffer (no tocan la cola), así que esta
    /// llamada es independiente y puede ir junto a ellas.
    fn strip_v14_extras(buf: &mut Vec<u8>) {
        // Los últimos 6 bytes son [end_decor][dragon_dead][checksum(4)];
        // se drenan los 2 primeros (justo antes del checksum).
        let n = buf.len();
        buf.drain(n - 6..n - 4);
    }

    /// Fase 14C: los flags del End (`end_decor` + `dragon_dead`)
    /// persisten íntegros en un round-trip v14.
    #[test]
    fn roundtrip_v14_end_flags() {
        let path = tmp_path("v14flags");
        let world = legacy_world();
        let player = sample_player();
        let bytes = save_world(
            &path,
            &world,
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            1, // end_decor = true
            1, // dragon_dead = true
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        assert!(bytes > 0);
        let g = load_world(&path).unwrap();
        assert_eq!(g.end_decor, 1, "end_decor persiste");
        assert_eq!(g.dragon_dead, 1, "dragon_dead persiste");
    }

    /// Fase 15B (wiki Brewing Stand / Potion): las mesas de brewing
    /// (reactivo + botellas + progreso) y los efectos de poción del
    /// jugador persisten íntegros en un round-trip v16.
    #[test]
    fn roundtrip_v16_brewing_and_effects() {
        let path = tmp_path("v16brew");
        let world = legacy_world();
        let mut player = sample_player();
        player
            .effects
            .apply(crate::potions::Effect::Swiftness, 2, 1800);
        player.effects.apply(crate::potions::Effect::Poison, 1, 900);
        let mut brewing = std::collections::BTreeMap::new();
        let mut st = crate::potions::BrewState::new();
        st.ingredient = Slot {
            item: blocks::NETHER_WART as u16,
            count: 2,
            dur: 0,
            ench: 0,
        };
        st.bottles[0] = Slot {
            item: items::WATER_BOTTLE,
            count: 1,
            dur: 0,
            ench: 0,
        };
        st.bottles[1] = Slot {
            item: items::POTION_AWKWARD,
            count: 1,
            dur: 0,
            ench: 0,
        };
        st.progress = 123;
        brewing.insert((5, 30, 7), st);
        let bytes = save_world(
            &path,
            &world,
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &brewing,
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        assert!(bytes > 0);
        let g = load_world(&path).unwrap();
        // Mesas de brewing íntegras.
        assert_eq!(g.brewing.len(), 1, "una mesa persiste");
        let (pos, st2) = &g.brewing[0];
        assert_eq!(*pos, (5, 30, 7));
        assert_eq!(st2.ingredient.item, blocks::NETHER_WART as u16);
        assert_eq!(st2.ingredient.count, 2);
        assert_eq!(st2.bottles[0].item, items::WATER_BOTTLE);
        assert_eq!(st2.bottles[1].item, items::POTION_AWKWARD);
        assert!(st2.bottles[2].is_empty());
        assert_eq!(st2.progress, 123);
        // Efectos íntegros (pack/unpack simétrico).
        assert_eq!(g.effects, player.effects.pack());
        let eff = crate::potions::PotionEffects::unpack(g.effects);
        assert_eq!(eff.speed, Some((2, 1800)));
        assert_eq!(eff.poison, Some((1, 900)));
        assert!(eff.regen.is_none() && eff.strength.is_none());
    }

    /// Fase 16B (wiki Armor 2011): la armadura equipada (4 ranuras con
    /// durabilidad) persiste íntegra en un round-trip v17.
    #[test]
    fn roundtrip_v17_armor() {
        let path = tmp_path("v17armor");
        let world = legacy_world();
        let mut player = sample_player();
        // Yelmo de diamante nuevo + pechera de cuero desgastada.
        player.armor[0] = Slot::of(items::DIAMOND_HELMET, 1);
        player.armor[1] = Slot {
            item: items::LEATHER_TUNIC,
            count: 1,
            dur: 40,
            ench: 0,
        };
        let bytes = save_world(
            &path,
            &world,
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        assert!(bytes > 0);
        let g = load_world(&path).unwrap();
        assert_eq!(g.armor[0].item, items::DIAMOND_HELMET);
        assert_eq!(g.armor[0].count, 1);
        // Slot::of pone la durabilidad máxima (wiki Durability: 272).
        assert_eq!(g.armor[0].dur, 272);
        assert_eq!(g.armor[1].item, items::LEATHER_TUNIC);
        assert_eq!(g.armor[1].dur, 40, "la durabilidad desgastada persiste");
        assert!(g.armor[2].is_empty() && g.armor[3].is_empty());
        std::fs::remove_file(&path).ok();
    }

    /// Fase 16B: un guardado v16 (SIN armadura) migra a v17 con las 4
    /// ranuras de armadura vacías.
    #[test]
    fn migrate_v16_armor_empty() {
        let path = tmp_path("v16migrate");
        let world = legacy_world();
        let mut player = sample_player();
        // El jugador ACTUAL lleva armadura; al degradar a v16 se pierde.
        player.armor[0] = Slot::of(items::IRON_HELMET, 1);
        save_world(
            &path,
            &world,
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        // Degradar a v16: quitar la cola v17 y fijar la versión.
        let mut buf = std::fs::read(&path).unwrap();
        // Fase 17D: el formato actual es v22 — la cadena de
        // degradación empieza siempre quitando la ÚLTIMA sección
        // (la máscara de logros, 4 B antes del checksum).
        strip_v22_extras(&mut buf);
        strip_v21_extras(&mut buf);
        strip_v20_extras(&mut buf);
        strip_v19_extras(&mut buf);
        strip_v18_extras(&mut buf);
        strip_v17_extras(&mut buf);
        finalize_legacy_version(&mut buf, LEGACY_V16);
        std::fs::write(&path, &buf).unwrap();
        let g = load_world(&path).unwrap();
        for (i, s) in g.armor.iter().enumerate() {
            assert!(s.is_empty(), "v16 migra con la ranura {} vacía", i);
        }
        std::fs::remove_file(&path).ok();
    }

    /// Fase 16F (ROADMAP 16F §4): el CLIMA persiste en un round-trip
    /// v19 — kind + remain + next al FINAL de la cola (9 B). El RNG
    /// del clima NO se persiste (los temporizadores sí).
    #[test]
    fn roundtrip_v19_weather() {
        let path = tmp_path("v19weather");
        let world = legacy_world();
        let mut w = crate::weather::WeatherState::new(WORLD_SEED);
        w.kind = crate::weather::Kind::Storm;
        w.remain = 500;
        w.next = 0;
        let bytes = save_world(
            &path,
            &world,
            &world,
            &world,
            0,
            &sample_player(),
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
            &w,
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        assert!(bytes > 0);
        let g = load_world(&path).unwrap();
        let g_w = g.weather.expect("v19 persiste la sección de clima");
        assert_eq!(g_w.kind, crate::weather::Kind::Storm);
        assert_eq!(g_w.remain, 500);
        assert_eq!(g_w.next, 0);
        std::fs::remove_file(&path).ok();
    }

    /// Fase 16F: un guardado v18 (SIN sección de clima) carga con
    /// `weather = None` — el Boot crea entonces un estado despejado
    /// con temporizador fresco (ROADMAP 16F §4).
    #[test]
    fn migrate_v18_weather_none() {
        let path = tmp_path("v18weather");
        let world = legacy_world();
        save_world(
            &path,
            &world,
            &world,
            &world,
            0,
            &sample_player(),
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
            &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        // Degradar a v18: quitar la cola v20 (hardcore), la v19
        // (clima) y fijar versión.
        let mut buf = std::fs::read(&path).unwrap();
        // Fase 17D: el formato actual es v22 — la cadena de
        // degradación empieza siempre quitando la ÚLTIMA sección
        // (la máscara de logros, 4 B antes del checksum).
        strip_v22_extras(&mut buf);
        strip_v21_extras(&mut buf);
        strip_v20_extras(&mut buf);
        strip_v19_extras(&mut buf);
        finalize_legacy_version(&mut buf, LEGACY_V18);
        std::fs::write(&path, &buf).unwrap();
        let g = load_world(&path).unwrap();
        assert!(g.weather.is_none(), "v18 migra sin clima (None)");
        std::fs::remove_file(&path).ok();
    }

    /// Fase 16F: la CADENA legacy completa sigue viva — un archivo
    /// v17 (sin clima ni variantes) carga con `weather = None` y los
    /// ítems migran por los cuatro peldaños (+12 → +16 → +12 → +2).
    #[test]
    fn legacy_v17_chain_weather_none() {
        let path = tmp_path("v17chain");
        let world = legacy_world();
        save_world(
            &path,
            &world,
            &world,
            &world,
            0,
            &sample_player(),
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
            &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        let mut buf = std::fs::read(&path).unwrap();
        // IDs de ítem al espacio v17 (la migración los devuelve).
        demote_item_ids(&mut buf, LEGACY_V17);
        // Fase 17D: el formato actual es v22 — la cadena de
        // degradación empieza siempre quitando la ÚLTIMA sección
        // (la máscara de logros, 4 B antes del checksum).
        strip_v22_extras(&mut buf);
        strip_v21_extras(&mut buf);
        strip_v20_extras(&mut buf);
        strip_v19_extras(&mut buf);
        strip_v18_extras(&mut buf);
        finalize_legacy_version(&mut buf, LEGACY_V17);
        std::fs::write(&path, &buf).unwrap();
        let g = load_world(&path).unwrap();
        assert!(g.weather.is_none(), "v17 migra sin clima (None)");
        // Fase 17B: la cadena legacy completa llega hasta v21 con el
        // mundo como survival normal (hardcore = false) y sin
        // jukeboxes.
        assert!(!g.hardcore, "v17 migra sin byte hardcore (false)");
        std::fs::remove_file(&path).ok();
    }

    /// Fase 17B (wiki Hardcore / Jukebox): el flag hardcore persiste
    /// en un round-trip v21 — y sigue tras la sección de clima de la
    /// v19, ahora con el registro de jukeboxes ENTRE él y el checksum
    /// (cola v21: [weather 9][hardcore 1][juke_count 4][checksum 4]
    /// con registro vacío).
    #[test]
    fn roundtrip_v21_hardcore() {
        let path = tmp_path("v20hardcore");
        let world = legacy_world();
        // hardcore = TRUE.
        let bytes = save_world(
            &path,
            &world,
            &world,
            &world,
            0,
            &sample_player(),
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
            &crate::weather::WeatherState::new(WORLD_SEED),
            true,
            &crate::jukebox::JukeboxRegistry::new(),
            0, // achv_mask (Fase 17D)
        )
        .unwrap();
        assert!(bytes > 0);
        let g = load_world(&path).unwrap();
        assert!(g.hardcore, "v21 persiste hardcore=true");
        // El byte hardcore va tras el clima; DESPUÉS van el contador
        // de jukeboxes (4 B, vacío = 0), la máscara de logros v22 (4 B,
        // vacío = 0) y el checksum — posición verificada byte a byte
        // (posiciones ACTUALIZADAS a v22: la máscara se insertó tras
        // el registro de jukeboxes, Fase 17D).
        let buf = std::fs::read(&path).unwrap();
        let n = buf.len();
        let suffix = (n - 4) - v23_block_start(&buf).expect("bloque v23/v24");
        let hardcore_idx = n - 4 - suffix - 9;
        assert_eq!(buf[hardcore_idx], 1, "byte hardcore antes de jukeboxes/logros");
        assert_eq!(
            u32::from_le_bytes(buf[hardcore_idx + 1..hardcore_idx + 5].try_into().unwrap()),
            0,
            "contador de jukeboxes vacío"
        );
        assert_eq!(
            u32::from_le_bytes(buf[hardcore_idx + 5..hardcore_idx + 9].try_into().unwrap()),
            0,
            "máscara de logros vacía"
        );
        std::fs::remove_file(&path).ok();

        // hardcore = FALSE (mundo normal).
        let path2 = tmp_path("v20normal");
        save_world(
            &path2,
            &world,
            &world,
            &world,
            0,
            &sample_player(),
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
            &crate::weather::WeatherState::new(WORLD_SEED),
            false,
            &crate::jukebox::JukeboxRegistry::new(),
            0, // achv_mask (Fase 17D)
        )
        .unwrap();
        let g2 = load_world(&path2).unwrap();
        assert!(!g2.hardcore, "v21 persiste hardcore=false");
        std::fs::remove_file(&path2).ok();
    }

    /// Fase 17A: un guardado v19 (SIN byte hardcore) migra a v20 con
    /// `hardcore = false` — el mundo existente del usuario sigue
    /// siendo survival normal (ROADMAP 17A §2).
    #[test]
    fn migrate_v19_hardcore_false() {
        let path = tmp_path("v19hardcore");
        let world = legacy_world();
        save_world(
            &path,
            &world,
            &world,
            &world,
            0,
            &sample_player(),
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
            &crate::weather::WeatherState::new(WORLD_SEED),
            true, // se guardó hardcore, pero se degrada a v19
            &crate::jukebox::JukeboxRegistry::new(),
            0, // achv_mask (Fase 17D)
        )
        .unwrap();
        // Degradar a v19: quitar el byte hardcore y fijar versión.
        let mut buf = std::fs::read(&path).unwrap();
        // Fase 17D: el formato actual es v22 — la cadena de
        // degradación empieza siempre quitando la ÚLTIMA sección
        // (la máscara de logros, 4 B antes del checksum).
        strip_v22_extras(&mut buf);
        strip_v21_extras(&mut buf);
        strip_v20_extras(&mut buf);
        finalize_legacy_version(&mut buf, LEGACY_V19);
        std::fs::write(&path, &buf).unwrap();
        let g = load_world(&path).unwrap();
        assert!(!g.hardcore, "v19 migra sin byte hardcore (false)");
        // El clima de la v19 SIGUE persistiendo (gate LEGACY_V19).
        assert!(g.weather.is_some(), "v19 conserva su clima");
        std::fs::remove_file(&path).ok();
    }

    /// Fase 17B: el checksum de v21 CUBRE el byte hardcore y la
    /// sección de jukeboxes — corromper el byte hardcore sin
    /// recalcular el checksum hace fallar la carga.
    #[test]
    fn v21_checksum_covers_hardcore_byte() {
        let path = tmp_path("v20checksum");
        let world = legacy_world();
        save_world(
            &path,
            &world,
            &world,
            &world,
            0,
            &sample_player(),
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
            &crate::weather::WeatherState::new(WORLD_SEED),
            false,
            &crate::jukebox::JukeboxRegistry::new(),
            0, // achv_mask (Fase 17D)
        )
        .unwrap();
        let mut buf = std::fs::read(&path).unwrap();
        let n = buf.len();
        // El byte hardcore va antes de jukeboxes (4 B), máscara de
        // logros (4 B), bloque v23/v24 y checksum final. Se corrompe EL
        // hardcore y el checksum debe detectarlo.
        let suffix = (n - 4) - v23_block_start(&buf).expect("bloque v23/v24");
        buf[n - 4 - suffix - 9] ^= 0xFF; // corrompe el byte hardcore
        std::fs::write(&path, &buf).unwrap();
        assert!(
            load_world(&path).is_err(),
            "checksum v22 detecta el byte hardcore corrupto"
        );
        std::fs::remove_file(&path).ok();
    }

    /// Fase 17B (wiki Jukebox): el registro de jukeboxes (disco +
    /// playing + elapsed) persiste íntegro en un round-trip v21.
    #[test]
    fn roundtrip_v21_jukeboxes() {
        let path = tmp_path("v21juke");
        let world = legacy_world();
        let mut jukeboxes = crate::jukebox::JukeboxRegistry::new();
        // Una jukebox reproduciendo el disco 13 (120 s).
        jukeboxes.insert(
            (10, 20, 30),
            crate::jukebox::JukeboxState {
                disc: items::DISC_13,
                playing: true,
                elapsed: 42.5,
            },
        );
        // Otra parada con el disco cat dentro (one-shot terminado).
        jukeboxes.insert(
            (96, 23, 96),
            crate::jukebox::JukeboxState {
                disc: items::DISC_CAT,
                playing: false,
                elapsed: 0.0,
            },
        );
        save_world(
            &path,
            &world,
            &world,
            &world,
            0,
            &sample_player(),
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
            &crate::weather::WeatherState::new(WORLD_SEED),
            false,
            &jukeboxes,
            0, // achv_mask (Fase 17D)
        )
        .unwrap();
        let g = load_world(&path).unwrap();
        assert_eq!(g.jukeboxes.len(), 2, "v21 persiste el registro");
        let m: std::collections::BTreeMap<_, _> = g.jukeboxes.into_iter().collect();
        let st = &m[&(10, 20, 30)];
        assert_eq!(st.disc, items::DISC_13);
        assert!(st.playing, "playing persiste");
        assert_eq!(st.elapsed, 42.5, "elapsed persiste (f32)");
        let st2 = &m[&(96, 23, 96)];
        assert_eq!(st2.disc, items::DISC_CAT);
        assert!(!st2.playing, "parada persiste parada");
        std::fs::remove_file(&path).ok();
    }

    /// Fase 17D (wiki Achievement): la máscara de logros persiste
    /// ÍNTEGRA en un round-trip v22 (u32 al FINAL de la cola, tras el
    /// registro de jukeboxes — ROADMAP 17D §4). Bits de prueba: 0, 1,
    /// 8 y 26 (Taking Inventory, Getting Wood, Sniper Duel, The End.).
    #[test]
    fn roundtrip_v22_achv_mask() {
        let path = tmp_path("v22achv");
        let world = legacy_world();
        let mask: u32 = (1 << 0) | (1 << 1) | (1 << 8) | (1 << 26);
        save_world(
            &path,
            &world,
            &world,
            &world,
            0,
            &sample_player(),
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
            &crate::weather::WeatherState::new(WORLD_SEED),
            false,
            &crate::jukebox::JukeboxRegistry::new(),
            mask,
        )
        .unwrap();
        let g = load_world(&path).unwrap();
        assert_eq!(g.achv_mask, mask, "la máscara persiste íntegra");
        std::fs::remove_file(&path).ok();
    }

    /// Mejora 2 (v23): la dificultad y los bits altos de los 7
    /// encantamientos de armadura persisten en la extensión opcional
    /// (inventario, armadura equipada, drop, cofre y cofre de vagoneta),
    /// y un guardado v22 legacy carga con dificultad Normal.
    #[test]
    fn mejora2_roundtrip_difficulty_and_armor_enchant_high_bits() {
        use crate::enchant::{add, set, AQUA_AFFINITY, BLAST_PROTECTION,
            FEATHER_FALLING, FIRE_PROTECTION, PROTECTION, RESPIRATION};
        let path = tmp_path("v23m2");
        let world = legacy_world();
        let mut player = sample_player();
        player.difficulty = Difficulty::Hard;
        player.effects.apply(crate::potions::Effect::FireResistance, 1, 3600);
        player.effects.apply(crate::potions::Effect::Weakness, 1, 1800);
        player.effects.apply(crate::potions::Effect::Slowness, 1, 1800);
        let prot = set(0, PROTECTION, 4);
        player.armor[1] = Slot::enchanted(items::IRON_CHESTPLATE, 1, prot);
        let mut inv = sample_inventory();
        let helm = add(add(0, RESPIRATION, 3), AQUA_AFFINITY, 1);
        inv.slots[5] = Slot::enchanted(items::DIAMOND_HELMET, 1, helm);
        let mut dm = sample_drops();
        let fire = set(0, FIRE_PROTECTION, 4);
        dm.drops[1].ench = fire;
        let mut chests = crate::chest::ChestRegistry::new();
        let mut cslots = crate::chest::empty();
        let feather = set(0, FEATHER_FALLING, 4);
        cslots[0] = Slot::enchanted(items::DIAMOND_BOOTS, 1, feather);
        chests.insert((20, 30, 20), cslots);
        let mut carts = crate::minecarts::CartManager::new();
        let id = carts.spawn((30, 30, 30), crate::minecarts::CartKind::Chest);
        let ci = carts.find(id).unwrap();
        let blast = set(0, BLAST_PROTECTION, 4);
        carts.carts[ci].chest_slots[3] =
            Slot::enchanted(items::IRON_LEGGINGS, 1, blast);
        save_world(
            &path, &world, &world, &world, 0, &player,
            vec3(0.0, 0.0, 0.0), 0, 1.0, 70.0, &inv, &dm,
            &crate::furnace::FurnaceRegistry::new(), 0, &FoodState::new(),
            &carts, &chests, 0, 0,
            &std::collections::BTreeMap::new(),
            &crate::weather::WeatherState::new(WORLD_SEED), false,
            &crate::jukebox::JukeboxRegistry::new(), 0,
        ).unwrap();
        let g = load_world(&path).unwrap();
        assert_eq!(g.difficulty, Difficulty::Hard, "dificultad persiste");
        let mut eff2 = crate::potions::PotionEffects::unpack(g.effects);
        eff2.unpack_extra(g.effects_extra);
        assert_eq!(eff2.fire_resistance, Some((1, 3600)));
        assert_eq!(eff2.weakness, Some((1, 1800)));
        assert_eq!(eff2.slowness, Some((1, 1800)));
        assert_eq!(g.armor[1].ench, prot, "armadura equipada Protection IV");
        let inv2 = g.inventory.expect("inventario");
        assert_eq!(inv2.slots[5].ench, helm, "yelmo Respiration+Aqua");
        let drops2 = g.drops.expect("drops");
        assert_eq!(drops2[1].ench, fire, "drop Fire Protection IV");
        assert_eq!(g.chests[0].1[0].ench, feather, "cofre Feather Falling IV");
        assert_eq!(g.cart_chest_slots[0][3].ench, blast, "vagoneta Blast IV");
        // Extensión v23 presente: hay bytes entre achv_mask y checksum.
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()), FORMAT_VERSION);
        // Sin la extensión (v22 legacy) la carga da Normal y sin bits altos.
        std::fs::remove_file(&path).ok();

        let path2 = tmp_path("v22legacy_difficulty");
        let mut normal = sample_player();
        normal.difficulty = Difficulty::Normal;
        save_world(
            &path2, &world, &world, &world, 0, &normal,
            vec3(0.0, 0.0, 0.0), 0, 1.0, 70.0, &sample_inventory(),
            &DropManager::new(), &crate::furnace::FurnaceRegistry::new(),
            0, &FoodState::new(), &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(), 0, 0,
            &std::collections::BTreeMap::new(),
            &crate::weather::WeatherState::new(WORLD_SEED), false,
            &crate::jukebox::JukeboxRegistry::new(), 0,
        ).unwrap();
        let mut buf = std::fs::read(&path2).unwrap();
        strip_v23_v24_extras(&mut buf);
        finalize_legacy_version(&mut buf, LEGACY_V22);
        std::fs::write(&path2, &buf).unwrap();
        let g2 = load_world(&path2).unwrap();
        assert_eq!(g2.difficulty, Difficulty::Normal);
        std::fs::remove_file(&path2).ok();
    }

    /// Fase 17D (wiki Achievement): un guardado v21 (SIN logros — el
    /// sistema no existía entonces) migra a v22 con máscara 0; los
    /// jukeboxes sobreviven intactos (ROADMAP 17D §4). Sin
    /// `demote_item_ids`: la 17D NO añade ítems (v21 y v22 comparten
    /// espacio de IDs).
    #[test]
    fn migrate_v21_achv_zero() {
        let path = tmp_path("v21achv");
        let world = legacy_world();
        let mut jukeboxes = crate::jukebox::JukeboxRegistry::new();
        jukeboxes.insert(
            (10, 20, 30),
            crate::jukebox::JukeboxState {
                disc: items::DISC_13,
                playing: false,
                elapsed: 0.0,
            },
        );
        // Se guarda con una máscara NO cero que la degradación a v21
        // DEBE tirar a 0 (el archivo v21 no tiene esos bytes).
        save_world(
            &path,
            &world,
            &world,
            &world,
            0,
            &sample_player(),
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
            &crate::weather::WeatherState::new(WORLD_SEED),
            false,
            &jukeboxes,
            0xFFFF_FFFF,
        )
        .unwrap();
        // Degradar a v21: quitar la máscara (4 B antes del checksum)
        // y fijar la versión. El registro de jukeboxes SE QUEDA
        // (existía en v21).
        let mut buf = std::fs::read(&path).unwrap();
        strip_v22_extras(&mut buf);
        finalize_legacy_version(&mut buf, LEGACY_V21);
        std::fs::write(&path, &buf).unwrap();
        let g = load_world(&path).unwrap();
        assert_eq!(g.achv_mask, 0, "v21 migra SIN logros");
        assert_eq!(g.jukeboxes.len(), 1, "los jukeboxes sobreviven");
        std::fs::remove_file(&path).ok();
    }

    /// Fase 17B (wiki Jukebox): un guardado v20 (SIN registro de
    /// jukeboxes) migra a v21 con el registro VACÍO — el mundo
    /// existente no tenía jukeboxes (el bloque no existía entonces) —
    /// y los ítems 142..267 se desplazan +1 al espacio v21 (el
    /// Jukebox ocupa el ID de bloque 142). ROADMAP 17B §1/§7.
    #[test]
    fn migrate_v20_jukeboxes_empty() {
        let path = tmp_path("v20juke");
        let world = legacy_world();
        save_world(
            &path,
            &world,
            &world,
            &world,
            0,
            &sample_player(),
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
            &crate::weather::WeatherState::new(WORLD_SEED),
            true,
            &crate::jukebox::JukeboxRegistry::new(),
            0, // achv_mask (Fase 17D)
        )
        .unwrap();
        // Degradar a v20: quitar la sección de jukeboxes (la v21),
        // IDs de ítem al espacio v20 (142..267) y fijar versión. El
        // byte hardcore y el clima SE QUEDAN (existentes en v20).
        let mut buf = std::fs::read(&path).unwrap();
        demote_item_ids(&mut buf, LEGACY_V20);
        // Fase 17D: el formato actual es v22 — la cadena de
        // degradación empieza siempre quitando la ÚLTIMA sección
        // (la máscara de logros, 4 B antes del checksum).
        strip_v22_extras(&mut buf);
        strip_v21_extras(&mut buf);
        finalize_legacy_version(&mut buf, LEGACY_V20);
        std::fs::write(&path, &buf).unwrap();
        let g = load_world(&path).unwrap();
        assert!(g.jukeboxes.is_empty(), "v20 migra sin jukeboxes");
        // El hardcore de la muestra (true) sobrevive la migración.
        assert!(g.hardcore, "v20 conserva su byte hardcore");
        // Los ítems migran +1: el COAL de la muestra (143 actual →
        // 142 en el archivo v20) vuelve a 143 al cargar.
        let inv = g.inventory.expect("inventario presente");
        let coal = inv
            .slots
            .iter()
            .find(|s| s.item == items::COAL)
            .expect("COAL presente");
        assert_eq!(coal.item, items::COAL);
        assert_eq!(coal.count, 7, "el conteo del COAL no se toca");
        std::fs::remove_file(&path).ok();
    }

    /// Fase 15A (wiki Experience / Enchanting): la experiencia del
    /// jugador y los paquetes de encantamientos (inventario, drops,
    /// cofres y cofres de vagoneta) persisten íntegros en un round-trip
    /// v15.
    #[test]
    fn roundtrip_v15_xp_and_enchantments() {
        let path = tmp_path("v15ench");
        let world = legacy_world();
        let mut player = sample_player();
        player.xp = 1234;
        let mut inv = sample_inventory();
        // Pico de hierro con Eficiencia III + Irrompibilidad II.
        let pick_ench = crate::enchant::set(
            crate::enchant::set(0, crate::enchant::EFFICIENCY, 3),
            crate::enchant::UNBREAKING,
            2,
        );
        inv.slots[3].ench = pick_ench;
        let mut dm = sample_drops();
        // El drop STONE_AXE (índice 2) sale con Toque de Seda.
        let axe_ench = crate::enchant::set(0, crate::enchant::SILK_TOUCH, 1);
        dm.drops[2].ench = axe_ench;
        let mut chests = crate::chest::ChestRegistry::new();
        let mut cslots = crate::chest::empty();
        // Espada con Filo V + Robo III en un cofre.
        let sword_ench = crate::enchant::set(
            crate::enchant::set(0, crate::enchant::SHARPNESS, 5),
            crate::enchant::LOOTING,
            3,
        );
        cslots[0] = Slot { item: items::IRON_SWORD, count: 1, dur: 0, ench: sword_ench };
        chests.insert((20, 30, 20), cslots);
        // Vagoneta con cofre: pico de diamante con Fortuna II.
        let mut carts = crate::minecarts::CartManager::new();
        let id_chest = carts.spawn((30, 30, 30), crate::minecarts::CartKind::Chest);
        let ci = carts.find(id_chest).unwrap();
        let cart_ench = crate::enchant::set(0, crate::enchant::FORTUNE, 2);
        carts.carts[ci].chest_slots[3] =
            Slot { item: items::DIAMOND_PICKAXE, count: 1, dur: 0, ench: cart_ench };

        save_world(
            &path,
            &world,
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &inv,
            &dm,
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &carts,
            &chests,
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();

        let g = load_world(&path).unwrap();
        assert_eq!(g.xp, 1234, "la experiencia persiste");
        let inv2 = g.inventory.expect("v15 trae inventario");
        assert_eq!(inv2.slots[3].ench, pick_ench, "encantamiento del inventario");
        assert_eq!(inv2.slots[3].dur, 123, "la durabilidad sigue intacta");
        let drops2 = g.drops.expect("v15 trae drops");
        assert_eq!(drops2[2].ench, axe_ench, "encantamiento del drop");
        assert_eq!(drops2[0].ench, 0, "los drops sin encantar siguen a 0");
        assert_eq!(g.chests.len(), 1);
        assert_eq!(g.chests[0].1[0].ench, sword_ench, "encantamiento del cofre");
        assert_eq!(g.cart_chest_slots.len(), 1);
        assert_eq!(g.cart_chest_slots[0][3].ench, cart_ench, "encantamiento del cofre de vagoneta");
        std::fs::remove_file(&path).ok();
    }

    /// Fase 15A: un guardado v14 (SIN experiencia ni paquetes de
    /// encantamientos) migra a v15 con xp = 0 y todos los ítems sin
    /// encantar (la experiencia y los encantamientos no existían antes
    /// de la 15A).
    #[test]
    fn migrate_v14_xp_and_ench_default_zero() {
        let path = tmp_path("v14migrate");
        let world = legacy_world();
        let mut player = sample_player();
        player.xp = 999; // se pierde al degradar (el v14 no lo traía).
        let mut inv = sample_inventory();
        inv.slots[3].ench = crate::enchant::set(0, crate::enchant::EFFICIENCY, 3);
        let mut dm = sample_drops();
        dm.drops[2].ench = crate::enchant::set(0, crate::enchant::SILK_TOUCH, 1);
        save_world(
            &path,
            &world,
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &inv,
            &dm,
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        // Degradar a v14: demotea los IDs de ítem al espacio v13..v17
        // (se deshace el shift +12 de la 16E), quita los extras v15+ y
        // fija la versión.
        let mut buf = std::fs::read(&path).unwrap();
        demote_item_ids(&mut buf, LEGACY_V14);
        // Fase 17D: el formato actual es v22 — la cadena de
        // degradación empieza siempre quitando la ÚLTIMA sección
        // (la máscara de logros, 4 B antes del checksum).
        strip_v22_extras(&mut buf);
        strip_v21_extras(&mut buf);
        strip_v20_extras(&mut buf);
        strip_v19_extras(&mut buf);
        strip_v18_extras(&mut buf);
        strip_v17_extras(&mut buf);
        strip_v16_extras(&mut buf);
        strip_v15_extras(&mut buf);
        finalize_legacy_version(&mut buf, LEGACY_V14);
        std::fs::write(&path, &buf).unwrap();
        let g = load_world(&path).unwrap();
        assert_eq!(g.xp, 0, "v14 migra con xp = 0");
        let inv2 = g.inventory.expect("v14 trae inventario");
        assert_eq!(inv2.slots[3].ench, 0, "v14 migra sin encantamientos");
        assert_eq!(inv2.slots[3].item, items::IRON_PICKAXE, "el ítem se conserva");
        let drops2 = g.drops.expect("v14 trae drops");
        assert_eq!(drops2[2].ench, 0, "los drops v14 migran sin encantar");
        assert_eq!(drops2[2].item, items::STONE_AXE, "el drop se conserva");
        std::fs::remove_file(&path).ok();
    }

    /// Fase 14C: un guardado v13 (SIN los flags del End) migra a v14
    /// con ambos a 0 — la primera entrada al End genera los pilares y
    /// el dragón vuelve a aparecer (misma política que los mobs).
    #[test]
    fn migrate_v13_end_flags_default_zero() {
        let path = tmp_path("v13migrate");
        let world = legacy_world();
        let player = sample_player();
        save_world(
            &path,
            &world,
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            1,
            1,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        // Degradar a v13: quitar los extras v15/v14 y fijar la versión.
        let mut buf = std::fs::read(&path).unwrap();
        // Fase 17D: el formato actual es v22 — la cadena de
        // degradación empieza siempre quitando la ÚLTIMA sección
        // (la máscara de logros, 4 B antes del checksum).
        strip_v22_extras(&mut buf);
        strip_v21_extras(&mut buf);
        strip_v20_extras(&mut buf);
        strip_v19_extras(&mut buf);
        strip_v18_extras(&mut buf);
        strip_v17_extras(&mut buf);
        strip_v16_extras(&mut buf);
        strip_v15_extras(&mut buf);
        strip_v14_extras(&mut buf);
        finalize_legacy_version(&mut buf, LEGACY_V13);
        std::fs::write(&path, &buf).unwrap();
        let g = load_world(&path).unwrap();
        assert_eq!(g.end_decor, 0, "v13 migra end_decor=0");
        assert_eq!(g.dragon_dead, 0, "v13 migra dragon_dead=0");
    }

    #[test]
    fn roundtrip_preserves_world_player_inventory_and_drops() {
        let path = tmp_path("roundtrip");
        let world = legacy_world();
        let mut player = sample_player();
        // Fase 11: aire bajo el agua y fuego persistidos (v8).
        player.air = 240;
        player.burning = 5.0;
        let spawn = vec3(96.5, 23.0, 96.5);
        let inv = sample_inventory();
        let dm = sample_drops();
        // Editamos el mundo antes de guardar.
        let mut world = world;
        world.set(10, 30, 10, blocks::DIRT);
        world.set(11, 5, 11, blocks::BEDROCK);

        let bytes = save_world(
            &path,
            &world,
            // Fase 13C: el Nether (los tests de formato no dependen de su
            // contenido; se reutiliza el mundo del Overworld).
            &world,
            &world,
            0,
            &player,
            spawn,
            4,
            1.5,
            85.0,
            &inv,
            &dm,
            &crate::furnace::FurnaceRegistry::new(),
            777,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        assert!(bytes > 2_000_000, "el archivo debería medir ~2.3 MB");
        assert!(save_exists(&path));

        let g = load_world(&path).unwrap();
        assert_eq!(g.seed, WORLD_SEED);
        assert_eq!(g.spawn, spawn);
        assert_eq!(g.player_pos, player.pos);
        assert_eq!(g.yaw, player.yaw);
        assert_eq!(g.pitch, player.pitch);
        assert_eq!(g.health, 13);
        assert_eq!(g.fall_distance, 2.5);
        assert!(g.flying && !g.dead && !g.on_ground);
        assert_eq!(g.slot, 4);
        assert_eq!(g.sens_mult, 1.5);
        assert_eq!(g.fov_deg, 85.0);
        assert_eq!(g.mode, GameMode::Creative, "el modo se persiste");
        // Fase 8: la hora del mundo se persiste (v6).
        assert_eq!(g.world_time, 777);
        // Fase 9: un mundo guardado con comida nueva migra a los valores
        // por defecto del roundtrip (hambre llena).
        assert_eq!(g.food.food, crate::food::MAX_FOOD);
        // Fase 11: el aire y el fuego del jugador se persisten (v8).
        assert_eq!(g.air, 240, "el aire bajo el agua se persiste");
        assert_eq!(g.burning, 5, "los segundos ardiendo se persisten");

        // El inventario se persiste ítem a ítem (v4: con durabilidad).
        let inv2 = g.inventory.expect("v4 trae inventario");
        assert_eq!(inv2.slots, inv.slots, "las 36 ranuras se persisten");
        assert_eq!(inv2.count_of(blocks::DIRT as u16), 33);
        assert_eq!(inv2.count_of(items::COAL), 7);
        assert_eq!(inv2.count_of(items::DIAMOND), 2);
        assert_eq!(inv2.get(20), Slot { item: blocks::SAND as u16, count: 12, dur: 0, ench: 0 });
        // Fase 6: la durabilidad de la herramienta se persiste exacta.
        assert_eq!(inv2.get(3).item, items::IRON_PICKAXE);
        assert_eq!(inv2.get(3).dur, 123);

        // Los drops se persisten (con durabilidad de herramientas).
        let drops2 = g.drops.expect("v4 trae drops");
        assert_eq!(drops2.len(), 3);
        assert_eq!(drops2[0].item, blocks::COBBLESTONE as u16);
        assert_eq!(drops2[0].count, 5);
        assert_eq!(drops2[0].dur, 0);
        assert_eq!(drops2[1].item, items::APPLE);
        assert_eq!(drops2[2].item, items::STONE_AXE);
        assert_eq!(drops2[2].dur, 40, "la durabilidad del drop se persiste");

        // El mundo reconstruido conserva las ediciones.
        let w2 = World::from_chunks(g.seed, g.chunks);
        assert_eq!(w2.get(10, 30, 10), blocks::DIRT);
        assert_eq!(w2.get(11, 5, 11), blocks::BEDROCK);
        // Las alturas de superficie se recalcularon (el bloque en y=30 cuenta).
        assert!(w2.height_at(10, 10) >= 30);

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn legacy_v2_save_is_migrated_with_default_hotbar() {
        // Construimos un guardado v2 a mano: chunks a cero + cola de 60 bytes.
        let path = tmp_path("legacy_v2");
        let n_chunks = CHUNKS_X * CHUNKS_Z;
        let mut buf: Vec<u8> = Vec::new();
        buf.extend_from_slice(MAGIC);
        buf.extend_from_slice(&LEGACY_V2.to_le_bytes());
        buf.extend_from_slice(&WORLD_SEED.to_le_bytes());
        buf.extend_from_slice(&(n_chunks as u32).to_le_bytes());
        for _ in 0..n_chunks {
            buf.extend_from_slice(&[0u8; crate::world::LEGACY_CHUNK_AREA]);
        }
        // Cola v2: spawn+pos (24) + yaw/pitch (8) + health/fall (8) + flags
        // (3) + slot/sens/fov (12) + modo (1) = 56... más los 4 del checksum.
        buf.extend_from_slice(&96.5f32.to_le_bytes()); // spawn x
        buf.extend_from_slice(&23.0f32.to_le_bytes()); // spawn y
        buf.extend_from_slice(&96.5f32.to_le_bytes()); // spawn z
        buf.extend_from_slice(&5.5f32.to_le_bytes()); // pos x
        buf.extend_from_slice(&40.25f32.to_le_bytes()); // pos y
        buf.extend_from_slice(&6.75f32.to_le_bytes()); // pos z
        buf.extend_from_slice(&1.3f32.to_le_bytes()); // yaw
        buf.extend_from_slice(&(-0.4f32).to_le_bytes()); // pitch
        buf.extend_from_slice(&13i32.to_le_bytes()); // health
        buf.extend_from_slice(&2.5f32.to_le_bytes()); // fall_distance
        buf.push(1); // on_ground
        buf.push(0); // flying
        buf.push(0); // dead
        buf.extend_from_slice(&2u32.to_le_bytes()); // slot
        buf.extend_from_slice(&1.0f32.to_le_bytes()); // sens
        buf.extend_from_slice(&70.0f32.to_le_bytes()); // fov
        buf.push(0); // modo: Survival
        let sum = checksum(&buf);
        buf.extend_from_slice(&sum.to_le_bytes());
        std::fs::write(&path, &buf).unwrap();

        let g = load_world(&path).unwrap();
        assert_eq!(g.mode, GameMode::Survival);
        assert!(g.inventory.is_none(), "v2 legacy no trae inventario");
        assert!(g.drops.is_none());
        assert_eq!(g.health, 13);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn legacy_v3_save_is_migrated_with_full_durability() {
        // Guardado v3 a mano (sin durabilidad): cola = 56 + modo + 36×3
        // ranuras + contador de drops (4) + 1 drop de 19 bytes.
        let path = tmp_path("legacy_v3");
        let n_chunks = CHUNKS_X * CHUNKS_Z;
        let mut buf: Vec<u8> = Vec::new();
        buf.extend_from_slice(MAGIC);
        buf.extend_from_slice(&LEGACY_V3.to_le_bytes());
        buf.extend_from_slice(&WORLD_SEED.to_le_bytes());
        buf.extend_from_slice(&(n_chunks as u32).to_le_bytes());
        for _ in 0..n_chunks {
            buf.extend_from_slice(&[0u8; crate::world::LEGACY_CHUNK_AREA]);
        }
        // Cola v3: la misma base que v2 (56 bytes) + modo.
        buf.extend_from_slice(&96.5f32.to_le_bytes()); // spawn x
        buf.extend_from_slice(&23.0f32.to_le_bytes()); // spawn y
        buf.extend_from_slice(&96.5f32.to_le_bytes()); // spawn z
        buf.extend_from_slice(&5.5f32.to_le_bytes()); // pos x
        buf.extend_from_slice(&40.25f32.to_le_bytes()); // pos y
        buf.extend_from_slice(&6.75f32.to_le_bytes()); // pos z
        buf.extend_from_slice(&1.3f32.to_le_bytes()); // yaw
        buf.extend_from_slice(&(-0.4f32).to_le_bytes()); // pitch
        buf.extend_from_slice(&13i32.to_le_bytes()); // health
        buf.extend_from_slice(&2.5f32.to_le_bytes()); // fall_distance
        buf.push(1); // on_ground
        buf.push(0); // flying
        buf.push(0); // dead
        buf.extend_from_slice(&2u32.to_le_bytes()); // slot
        buf.extend_from_slice(&1.0f32.to_le_bytes()); // sens
        buf.extend_from_slice(&70.0f32.to_le_bytes()); // fov
        buf.push(0); // modo: Survival
        // Inventario v3: 36 ranuras de 3 bytes. Ranura 0 = Diamante ×3
        // (con el ID legacy pre-v11: la migración +12 lo devuelve al
        // espacio actual al cargar).
        for i in 0..36 {
            if i == 0 {
                buf.extend_from_slice(&legacy_id(items::DIAMOND as u16, LEGACY_V10).to_le_bytes());
                buf.push(3);
            } else {
                buf.extend_from_slice(&0u16.to_le_bytes());
                buf.push(0);
            }
        }
        // 1 drop: Adoquín ×2 (12 pos + 2 ítem + 1 cant + 4 edad = 19).
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&4.5f32.to_le_bytes());
        buf.extend_from_slice(&22.5f32.to_le_bytes());
        buf.extend_from_slice(&4.5f32.to_le_bytes());
        buf.extend_from_slice(&(blocks::COBBLESTONE as u16).to_le_bytes());
        buf.push(2);
        buf.extend_from_slice(&1.5f32.to_le_bytes()); // edad
        let sum = checksum(&buf);
        buf.extend_from_slice(&sum.to_le_bytes());
        std::fs::write(&path, &buf).unwrap();

        let g = load_world(&path).unwrap();
        let inv = g.inventory.expect("v3 migrado trae inventario");
        assert_eq!(inv.get(0).item, items::DIAMOND);
        assert_eq!(inv.get(0).count, 3);
        assert_eq!(inv.get(0).dur, 0, "ítem normal sin durabilidad");
        let drops = g.drops.expect("v3 migrado trae drops");
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].item, blocks::COBBLESTONE as u16);
        assert_eq!(drops[0].count, 2);
        assert_eq!(drops[0].dur, 0);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn invalid_item_in_save_is_rejected() {
        // Guardado v3 válido pero con un ítem de inventario inexistente.
        let path = tmp_path("bad_item");
        let inv = sample_inventory();
        let dm = DropManager::new();
        let player = sample_player();
        let world = legacy_world();
        save_world(
            &path,
            &world,
            // Fase 13C: el Nether (los tests de formato no dependen de su
            // contenido; se reutiliza el mundo del Overworld).
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &inv,
            &dm,
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        // Corrompemos: ponemos el ítem 9999 (hueco inválido) en la ranura 0.
        // Offset de la ranura 0: 16 + chunks del Overworld + chunks del
        // NETHER + chunks del END (v13) + byte dim + 56 (cola v2 hasta
        // el modo). Lo calculamos igual que el serializador: cola hasta
        // modo = 12+12+8+4+4+3+4+4+4+1.
        let mut buf = std::fs::read(&path).unwrap();
        let tail_to_mode = 12 + 12 + 8 + 4 + 4 + 3 + 4 + 4 + 4 + 1;
        let inv_off = 16
            + 3 * (CHUNKS_X * CHUNKS_Z) * crate::world::CHUNK_AREA
            + 1
            + tail_to_mode;
        buf[inv_off..inv_off + 2].copy_from_slice(&9999u16.to_le_bytes());
        // Recalculamos el checksum (sigue siendo un archivo "íntegro" salvo el ítem).
        let len = buf.len();
        let sum = checksum(&buf[..len - 4]);
        buf[len - 4..].copy_from_slice(&sum.to_le_bytes());
        std::fs::write(&path, &buf).unwrap();
        let err = load_world(&path).unwrap_err();
        assert!(err.to_string().contains("ítem"), "error: {}", err);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn bad_magic_is_rejected() {
        let path = tmp_path("magic");
        let world = legacy_world();
        let player = sample_player();
        save_world(
            &path,
            &world,
            // Fase 13C: el Nether (los tests de formato no dependen de su
            // contenido; se reutiliza el mundo del Overworld).
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &Inventory::new(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        // Corrompemos el magic.
        let mut buf = std::fs::read(&path).unwrap();
        buf[0] = b'X';
        std::fs::write(&path, &buf).unwrap();
        let err = load_world(&path).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn wrong_version_is_rejected() {
        let path = tmp_path("version");
        let world = legacy_world();
        let player = sample_player();
        save_world(
            &path,
            &world,
            // Fase 13C: el Nether (los tests de formato no dependen de su
            // contenido; se reutiliza el mundo del Overworld).
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &Inventory::new(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        let mut buf = std::fs::read(&path).unwrap();
        buf[4..8].copy_from_slice(&99u32.to_le_bytes());
        // El checksum ya no cuadra también; se comprueba el orden de
        // validación: versión antes que checksum.
        std::fs::write(&path, &buf).unwrap();
        let err = load_world(&path).unwrap_err();
        assert!(err.to_string().contains("versión"), "error: {}", err);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn truncated_file_is_rejected() {
        let path = tmp_path("truncated");
        let world = legacy_world();
        let player = sample_player();
        save_world(
            &path,
            &world,
            // Fase 13C: el Nether (los tests de formato no dependen de su
            // contenido; se reutiliza el mundo del Overworld).
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &Inventory::new(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        let buf = std::fs::read(&path).unwrap();
        std::fs::write(&path, &buf[..buf.len() - 100]).unwrap();
        let err = load_world(&path).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn corrupted_chunk_fails_checksum() {
        let path = tmp_path("checksum");
        let world = legacy_world();
        let player = sample_player();
        save_world(
            &path,
            &world,
            // Fase 13C: el Nether (los tests de formato no dependen de su
            // contenido; se reutiliza el mundo del Overworld).
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &Inventory::new(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        let mut buf = std::fs::read(&path).unwrap();
        // Volteamos un byte dentro de la zona de chunks (offset 16+).
        buf[20_000] ^= 0xFF;
        std::fs::write(&path, &buf).unwrap();
        let err = load_world(&path).unwrap_err();
        assert!(err.to_string().contains("checksum"), "error: {}", err);
        std::fs::remove_file(&path).ok();
    }

    /// Registro de hornos de muestra (Fase 7): un horno con ranuras y
    /// progreso, y otro con una herramienta desgastada en la salida.
    fn sample_furnaces() -> crate::furnace::FurnaceRegistry {
        let mut furnaces = crate::furnace::FurnaceRegistry::new();
        let mut f = crate::furnace::FurnaceState::new();
        f.slots[crate::furnace::SLOT_INPUT] =
            Slot { item: blocks::IRON_ORE as u16, count: 3, dur: 0, ench: 0 };
        f.slots[crate::furnace::SLOT_FUEL] = Slot { item: items::COAL, count: 2, dur: 0, ench: 0 };
        f.slots[crate::furnace::SLOT_OUTPUT] =
            Slot { item: items::IRON_INGOT, count: 1, dur: 0, ench: 0 };
        f.burn = 1234;
        f.burn_max = 1600;
        f.cook = 57;
        f.cook_item = blocks::IRON_ORE as u16;
        furnaces.insert((10, 30, 10), f);
        let mut f2 = crate::furnace::FurnaceState::new();
        f2.slots[crate::furnace::SLOT_OUTPUT] =
            Slot { item: items::STONE_PICKAXE, count: 1, dur: 42, ench: 0 };
        furnaces.insert((50, 20, 60), f2);
        furnaces
    }

    #[test]
    fn roundtrip_preserves_furnaces_time_and_food_v7() {
        let path = tmp_path("furnaces_v7");
        let world = legacy_world();
        let player = sample_player();
        let inv = sample_inventory();
        let dm = DropManager::new();
        let furnaces = sample_furnaces();
        // Fase 9: estado de comida distinguible.
        let mut food = FoodState::new();
        food.set(12, Some(3.5));
        food.exhaustion = 1.25;
        save_world(
            &path,
            &world,
            // Fase 13C: el Nether (los tests de formato no dependen de su
            // contenido; se reutiliza el mundo del Overworld).
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &inv,
            &dm,
            &furnaces,
            12345,
            &food,
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();

        let g = load_world(&path).unwrap();
        // Fase 8: la hora del mundo viaja en el guardado v6+.
        assert_eq!(g.world_time, 12345);
        // Fase 9: la comida viaja en el guardado v7.
        assert_eq!(g.food.food, 12);
        assert!((g.food.saturation - 3.5).abs() < 1e-6);
        assert!((g.food.exhaustion - 1.25).abs() < 1e-6);
        assert_eq!(g.furnaces.len(), 2, "los dos hornos se persisten");
        // BTreeMap -> orden determinista por posición.
        let (pos1, f1) = &g.furnaces[0];
        assert_eq!(*pos1, (10, 30, 10));
        assert_eq!(f1.slots, furnaces[&(10, 30, 10)].slots);
        assert_eq!(f1.burn, 1234);
        assert_eq!(f1.burn_max, 1600);
        assert_eq!(f1.cook, 57);
        assert_eq!(f1.cook_item, blocks::IRON_ORE as u16);
        let (pos2, f2) = &g.furnaces[1];
        assert_eq!(*pos2, (50, 20, 60));
        assert_eq!(
            f2.slots[crate::furnace::SLOT_OUTPUT].dur, 42,
            "la durabilidad de la herramienta se conserva"
        );
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn legacy_v4_loads_with_empty_furnaces() {
        // Construimos un v4 a partir de un v8 sin hornos: se eliminan el
        // contador de hornos, la hora del mundo, la cola de comida y la
        // cola de aire/fuego (20 bytes antes del checksum), se cambia la
        // versión y se recalcula el checksum. Debe cargar con inventario
        // (con durabilidad), sin hornos, con el ciclo en el tick 0, la
        // comida por defecto y el aire lleno sin arder (migración).
        let path = tmp_path("legacy_v4");
        let world = legacy_world();
        let player = sample_player();
        let inv = sample_inventory();
        let dm = DropManager::new();
        save_world(
            &path,
            &world,
            // Fase 13C: el Nether (los tests de formato no dependen de su
            // contenido; se reutiliza el mundo del Overworld).
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &inv,
            &dm,
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        let mut buf = std::fs::read(&path).unwrap();
        // IDs de ítem al espacio legacy (la migración +12 los devuelve).
        demote_item_ids(&mut buf, LEGACY_V10);
        // Fase 17D: el formato actual es v22 — la cadena de
        // degradación empieza siempre quitando la ÚLTIMA sección
        // (la máscara de logros, 4 B antes del checksum).
        strip_v22_extras(&mut buf);
        strip_v21_extras(&mut buf);
        strip_v20_extras(&mut buf);
        strip_v19_extras(&mut buf);
        strip_v18_extras(&mut buf);
        strip_v17_extras(&mut buf);
        strip_v16_extras(&mut buf);
        strip_v15_extras(&mut buf);
        strip_v13_extras(&mut buf);
        strip_v12_extras(&mut buf);
        strip_v14_extras(&mut buf);
        let len0 = buf.len();
        // Cola v10: aire (2) + ardiendo (1) + comida (9) + hora (4)
        // + contador de hornos (4) + contador de vagonetas (4)
        // + contador de cofres (4) + contador de conjuntos de ranuras
        // de vagoneta (4) = 32.
        buf.drain(len0 - 36..len0 - 4);
        finalize_legacy_version(&mut buf, 4);
        std::fs::write(&path, &buf).unwrap();

        let g = load_world(&path).unwrap();
        assert!(g.furnaces.is_empty(), "v4 migrado sin hornos");
        assert_eq!(g.world_time, 0, "v4 migrado con el ciclo al inicio del día");
        assert_eq!(g.food.food, crate::food::MAX_FOOD, "v4 migrado con hambre llena");
        assert_eq!(g.air, crate::player::MAX_AIR, "v4 migrado con el aire lleno");
        assert_eq!(g.burning, 0, "v4 migrado sin arder");
        assert!(g.chests.is_empty(), "v4 migrado sin cofres");
        assert!(g.cart_chest_slots.is_empty(), "v4 migrado sin contenidos de vagoneta");
        assert!(g.inventory.is_some());
        assert_eq!(g.inventory.unwrap().slots, inv.slots);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn legacy_v5_loads_with_time_zero() {
        // Construimos un v5 a partir de un v8: se eliminan la hora del
        // mundo, la cola de comida y la de aire/fuego (16 bytes antes del
        // checksum). Debe cargar los hornos y migrar la hora a 0 (inicio
        // del día, wiki Daytime), la comida y el aire a los valores por
        // defecto.
        let path = tmp_path("legacy_v5");
        let world = legacy_world();
        let player = sample_player();
        let furnaces = sample_furnaces();
        save_world(
            &path,
            &world,
            // Fase 13C: el Nether (los tests de formato no dependen de su
            // contenido; se reutiliza el mundo del Overworld).
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &furnaces,
            19000,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        let mut buf = std::fs::read(&path).unwrap();
        demote_item_ids(&mut buf, LEGACY_V10);
        // Fase 17D: el formato actual es v22 — la cadena de
        // degradación empieza siempre quitando la ÚLTIMA sección
        // (la máscara de logros, 4 B antes del checksum).
        strip_v22_extras(&mut buf);
        strip_v21_extras(&mut buf);
        strip_v20_extras(&mut buf);
        strip_v19_extras(&mut buf);
        strip_v18_extras(&mut buf);
        strip_v17_extras(&mut buf);
        strip_v16_extras(&mut buf);
        strip_v15_extras(&mut buf);
        strip_v13_extras(&mut buf);
        strip_v12_extras(&mut buf);
        strip_v14_extras(&mut buf);
        let len0 = buf.len();
        // Cola v10: aire (2) + ardiendo (1) + comida (9) + hora (4)
        // + contador de cofres (4) + contador de conjuntos de ranuras
        // de vagoneta (4) = 28 antes del checksum (se elimina hora +
        // comida + aire/fuego + vagonetas + cofres para obtener v5).
        buf.drain(len0 - 32..len0 - 4);
        finalize_legacy_version(&mut buf, 5);
        std::fs::write(&path, &buf).unwrap();

        let g = load_world(&path).unwrap();
        assert_eq!(g.world_time, 0, "v5 migrado al tick 0");
        assert_eq!(g.furnaces.len(), 2, "los hornos v5 se conservan");
        assert_eq!(g.food.food, crate::food::MAX_FOOD, "v5 migrado con hambre llena");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn legacy_v6_loads_with_default_food() {
        // Construimos un v6 a partir de un v8: se eliminan la cola de
        // comida y la de aire/fuego (12 bytes antes del checksum). Debe
        // conservar la hora y los hornos, y migrar la comida a hambre
        // llena + saturación inicial (wiki Food).
        let path = tmp_path("legacy_v6");
        let world = legacy_world();
        let player = sample_player();
        let furnaces = sample_furnaces();
        let mut food = FoodState::new();
        food.set(7, Some(2.0));
        save_world(
            &path,
            &world,
            // Fase 13C: el Nether (los tests de formato no dependen de su
            // contenido; se reutiliza el mundo del Overworld).
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &furnaces,
            6000,
            &food,
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        let mut buf = std::fs::read(&path).unwrap();
        demote_item_ids(&mut buf, LEGACY_V10);
        // Fase 17D: el formato actual es v22 — la cadena de
        // degradación empieza siempre quitando la ÚLTIMA sección
        // (la máscara de logros, 4 B antes del checksum).
        strip_v22_extras(&mut buf);
        strip_v21_extras(&mut buf);
        strip_v20_extras(&mut buf);
        strip_v19_extras(&mut buf);
        strip_v18_extras(&mut buf);
        strip_v17_extras(&mut buf);
        strip_v16_extras(&mut buf);
        strip_v15_extras(&mut buf);
        strip_v13_extras(&mut buf);
        strip_v12_extras(&mut buf);
        strip_v14_extras(&mut buf);
        let len0 = buf.len();
        // Cola v10: comida (hambre 1 + saturación 4 + agotamiento 4)
        // + aire (2) + ardiendo (1) + contador de vagonetas (4)
        // + contador de cofres (4) + contador de conjuntos de ranuras
        // de vagoneta (4) = 24 antes del checksum (se elimina comida +
        // aire/fuego + vagonetas + cofres para obtener v6).
        buf.drain(len0 - 28..len0 - 4);
        finalize_legacy_version(&mut buf, 6);
        std::fs::write(&path, &buf).unwrap();

        let g = load_world(&path).unwrap();
        assert_eq!(g.world_time, 6000, "la hora v6 se conserva");
        assert_eq!(g.furnaces.len(), 2, "los hornos v6 se conservan");
        assert_eq!(g.food.food, crate::food::MAX_FOOD, "v6 migrado con hambre llena");
        assert!((g.food.saturation - crate::food::START_SATURATION).abs() < 1e-6);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn legacy_v7_loads_with_full_air_and_no_fire() {
        // Construimos un v7 a partir de un v8: se elimina la cola de
        // aire/fuego (3 bytes antes del checksum). Debe conservar todo lo
        // demás (hornos, hora, comida, inventario) y migrar el aire a
        // lleno (300) y el fuego a 0 (wiki Water/Fire).
        let path = tmp_path("legacy_v7");
        let world = legacy_world();
        let mut player = sample_player();
        player.air = 123;
        player.burning = 7.0;
        let furnaces = sample_furnaces();
        save_world(
            &path,
            &world,
            // Fase 13C: el Nether (los tests de formato no dependen de su
            // contenido; se reutiliza el mundo del Overworld).
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &furnaces,
            4242,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        let mut buf = std::fs::read(&path).unwrap();
        demote_item_ids(&mut buf, LEGACY_V10);
        // Fase 17D: el formato actual es v22 — la cadena de
        // degradación empieza siempre quitando la ÚLTIMA sección
        // (la máscara de logros, 4 B antes del checksum).
        strip_v22_extras(&mut buf);
        strip_v21_extras(&mut buf);
        strip_v20_extras(&mut buf);
        strip_v19_extras(&mut buf);
        strip_v18_extras(&mut buf);
        strip_v17_extras(&mut buf);
        strip_v16_extras(&mut buf);
        strip_v15_extras(&mut buf);
        strip_v13_extras(&mut buf);
        strip_v12_extras(&mut buf);
        strip_v14_extras(&mut buf);
        let len0 = buf.len();
        // Cola v10: aire (2) + ardiendo (1) + contador de vagonetas (4)
        // + contador de cofres (4) + contador de conjuntos de ranuras
        // de vagoneta (4) = 15 antes del checksum (se elimina aire/fuego
        // + vagonetas + cofres para obtener v7).
        buf.drain(len0 - 19..len0 - 4);
        finalize_legacy_version(&mut buf, LEGACY_V7);
        std::fs::write(&path, &buf).unwrap();

        let g = load_world(&path).unwrap();
        assert_eq!(g.air, crate::player::MAX_AIR, "v7 migrado con el aire lleno");
        assert_eq!(g.burning, 0, "v7 migrado sin arder");
        assert_eq!(g.world_time, 4242, "la hora v7 se conserva");
        assert_eq!(g.furnaces.len(), 2, "los hornos v7 se conservan");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn furnace_out_of_bounds_is_rejected() {
        let path = tmp_path("furnace_oob");
        let world = legacy_world();
        let player = sample_player();
        let inv = sample_inventory();
        let dm = DropManager::new();
        let mut furnaces = crate::furnace::FurnaceRegistry::new();
        furnaces.insert((10, 30, 10), crate::furnace::FurnaceState::new());
        save_world(
            &path,
            &world,
            // Fase 13C: el Nether (los tests de formato no dependen de su
            // contenido; se reutiliza el mundo del Overworld).
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &inv,
            &dm,
            &furnaces,
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        // Corrompemos la posición x del horno: 999 (fuera del mundo 192).
        // Offset: 16 + chunks del Overworld + chunks del NETHER + chunks
        // del END (v13) + byte dim + cola hasta modo (56) + inventario
        // (36×9 en v15) + contador de drops (4) + contador de hornos (4).
        let tail_to_mode = 12 + 12 + 8 + 4 + 4 + 3 + 4 + 4 + 4 + 1;
        let f_off = 16
            + 3 * (CHUNKS_X * CHUNKS_Z) * crate::world::CHUNK_AREA
            + 1
            + tail_to_mode
            + SLOTS * 9
            + 4
            + 4;
        let mut buf = std::fs::read(&path).unwrap();
        buf[f_off..f_off + 4].copy_from_slice(&999i32.to_le_bytes());
        let len = buf.len();
        let sum = checksum(&buf[..len - 4]);
        buf[len - 4..].copy_from_slice(&sum.to_le_bytes());
        std::fs::write(&path, &buf).unwrap();
        let err = load_world(&path).unwrap_err();
        assert!(err.to_string().contains("fuera del mundo"), "error: {}", err);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn roundtrip_preserves_chests_and_cart_chest_slots_v10() {
        // Fase 12C (wiki Chest / Minecart with Chest): los cofres sueltos
        // y el contenido de cofre de las vagonetas sobreviven al
        // roundtrip v10 (incluida la durabilidad de las herramientas).
        let path = tmp_path("chests_v10");
        let world = legacy_world();
        let player = sample_player();
        let mut chests = crate::chest::ChestRegistry::new();
        let mut slots = crate::chest::empty();
        slots[0] = Slot { item: items::DIAMOND, count: 5, dur: 0, ench: 0 };
        slots[13] = Slot { item: items::COAL, count: 12, dur: 0, ench: 0 };
        slots[26] = Slot { item: items::IRON_PICKAXE, count: 1, dur: 77, ench: 0 };
        chests.insert((10, 30, 10), slots);
        // Vagoneta con cofre (con contenido) + vagoneta vacía: el orden
        // de los conjuntos sigue el de las vagonetas.
        let mut carts = crate::minecarts::CartManager::new();
        let id_chest = carts.spawn((20, 30, 20), crate::minecarts::CartKind::Chest);
        carts.spawn((21, 30, 20), crate::minecarts::CartKind::Empty);
        let ci = carts.find(id_chest).unwrap();
        carts.carts[ci].chest_slots[3] = Slot { item: items::GOLD_INGOT, count: 9, dur: 0, ench: 0 };
        carts.carts[ci].chest_slots[26] = Slot { item: items::MINECART, count: 1, dur: 0, ench: 0 };

        save_world(
            &path,
            &world,
            // Fase 13C: el Nether (los tests de formato no dependen de su
            // contenido; se reutiliza el mundo del Overworld).
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &carts,
            &chests,
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();

        let g = load_world(&path).unwrap();
        // Cofre suelto: posición + 27 ranuras íntegras.
        assert_eq!(g.chests.len(), 1);
        let (cpos, cs) = &g.chests[0];
        assert_eq!(*cpos, (10, 30, 10));
        assert_eq!(cs[0].item, items::DIAMOND);
        assert_eq!(cs[0].count, 5);
        assert_eq!(cs[13].item, items::COAL);
        assert_eq!(cs[13].count, 12);
        assert_eq!(cs[26].item, items::IRON_PICKAXE);
        assert_eq!(cs[26].dur, 77, "la durabilidad se conserva");
        assert!(crate::chest::is_empty(&cs[5..13]), "ranuras vacías");
        // Vagonetas + sus contenidos de cofre (en orden).
        assert_eq!(g.carts.len(), 2);
        assert_eq!(g.cart_chest_slots.len(), 2);
        assert_eq!(g.cart_chest_slots[0][3].item, items::GOLD_INGOT);
        assert_eq!(g.cart_chest_slots[0][3].count, 9);
        assert_eq!(g.cart_chest_slots[0][26].item, items::MINECART);
        assert!(crate::chest::is_empty(&g.cart_chest_slots[1]));
        // Reconstrucción del gestor (lo que hace load_save_into_boot).
        let mut mgr = crate::minecarts::CartManager::from_saved(g.carts);
        mgr.apply_chest_slot_sets(g.cart_chest_slots);
        let c0 = &mgr.carts[0];
        assert_eq!(c0.kind, crate::minecarts::CartKind::Chest);
        assert_eq!(c0.chest_slots[3].item, items::GOLD_INGOT);
        assert!(crate::chest::is_empty(&mgr.carts[1].chest_slots));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn legacy_v9_loads_without_chests() {
        // Construimos un v9 a partir de un v10: se eliminan los dos
        // contadores añadidos en la Fase 12C (cofre suelto + conjuntos
        // de ranuras de vagoneta: 8 bytes antes del checksum, con cofres
        // y vagonetas vacías de datos variables). Debe cargar con las
        // vagonetas v9 conservadas y los cofres vacíos (migración).
        let path = tmp_path("legacy_v9");
        let world = legacy_world();
        let player = sample_player();
        let mut carts = crate::minecarts::CartManager::new();
        carts.spawn((30, 30, 30), crate::minecarts::CartKind::Furnace);
        save_world(
            &path,
            &world,
            // Fase 13C: el Nether (los tests de formato no dependen de su
            // contenido; se reutiliza el mundo del Overworld).
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &carts,
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        let mut buf = std::fs::read(&path).unwrap();
        demote_item_ids(&mut buf, LEGACY_V10);
        // Fase 17D: el formato actual es v22 — la cadena de
        // degradación empieza siempre quitando la ÚLTIMA sección
        // (la máscara de logros, 4 B antes del checksum).
        strip_v22_extras(&mut buf);
        strip_v21_extras(&mut buf);
        strip_v20_extras(&mut buf);
        strip_v19_extras(&mut buf);
        strip_v18_extras(&mut buf);
        strip_v17_extras(&mut buf);
        strip_v16_extras(&mut buf);
        strip_v15_extras(&mut buf);
        strip_v13_extras(&mut buf);
        strip_v12_extras(&mut buf);
        strip_v14_extras(&mut buf);
        let len0 = buf.len();
        // Se completa la sección v10 que hay que retirar para simular
        // un v9 genuino: contador de cofres (4) + 0 cofres + contador de
        // conjuntos de ranuras (4) + UN conjunto por vagoneta (135 B
        // c/u: `chest_slot_sets` devuelve un conjunto por cada
        // vagoneta para conservar el orden). Aquí: 1 vagoneta.
        let n_carts = 1usize;
        let v10_section = 4 + 4 + crate::chest::CHEST_SLOTS * 5 * n_carts;
        buf.drain(len0 - 4 - v10_section..len0 - 4);
        finalize_legacy_version(&mut buf, LEGACY_V9);
        std::fs::write(&path, &buf).unwrap();

        let g = load_world(&path).unwrap();
        assert_eq!(g.carts.len(), 1, "la vagoneta v9 se conserva");
        assert_eq!(g.carts[0].kind, crate::minecarts::CartKind::Furnace);
        assert!(g.chests.is_empty(), "v9 migrado sin cofres");
        assert!(g.cart_chest_slots.is_empty(), "v9 migrado sin contenidos");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn legacy_v10_item_ids_migrate_plus_12() {
        // Fase 13A: la v11 desplazó el espacio de ítems NO-bloque +12
        // (FIRST_NON_BLOCK 100 -> 112; IDs 101..111 reservados para los
        // bloques del Nether). Un guardado v10 genuino trae los IDs en el
        // espacio legacy (100..152, los 53 ítems de la época): al cargar
        // se migran +12 en inventario, drops, hornos y cofres (la v10 SÍ
        // trae cofres). Se usan ítems de la época legacy (el sílex y el
        // FAS no existían antes de la v11).
        let path = tmp_path("legacy_v10");
        let world = legacy_world();
        let player = sample_player();
        let mut inv = Inventory::new();
        inv.add(items::COAL, 5);
        inv.add(items::DIAMOND, 3);
        inv.add(items::GOLD_INGOT, 2);
        let mut dm = DropManager::new();
        dm.spawn(vec3(2.5, 30.0, 2.5), items::MINECART, 1);
        let mut furnaces = crate::furnace::FurnaceRegistry::new();
        let mut f = crate::furnace::FurnaceState::new();
        f.slots[crate::furnace::SLOT_OUTPUT] =
            Slot { item: items::GOLD_INGOT, count: 1, dur: 0, ench: 0 };
        furnaces.insert((10, 30, 10), f);
        let mut chests = crate::chest::ChestRegistry::new();
        let mut cslots = crate::chest::empty();
        cslots[0] = Slot { item: items::DIAMOND, count: 4, dur: 0, ench: 0 };
        chests.insert((20, 30, 20), cslots);
        save_world(
            &path,
            &world,
            // Fase 13C: el Nether (los tests de formato no dependen de su
            // contenido; se reutiliza el mundo del Overworld).
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &inv,
            &dm,
            &furnaces,
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &chests,
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        let mut buf = std::fs::read(&path).unwrap();
        demote_item_ids(&mut buf, LEGACY_V10);
        // Fase 17D: el formato actual es v22 — la cadena de
        // degradación empieza siempre quitando la ÚLTIMA sección
        // (la máscara de logros, 4 B antes del checksum).
        strip_v22_extras(&mut buf);
        strip_v21_extras(&mut buf);
        strip_v20_extras(&mut buf);
        strip_v19_extras(&mut buf);
        strip_v18_extras(&mut buf);
        strip_v17_extras(&mut buf);
        strip_v16_extras(&mut buf);
        strip_v15_extras(&mut buf);
        strip_v13_extras(&mut buf);
        strip_v12_extras(&mut buf);
        strip_v14_extras(&mut buf);
        finalize_legacy_version(&mut buf, LEGACY_V10);
        std::fs::write(&path, &buf).unwrap();

        let g = load_world(&path).unwrap();
        // Inventario: IDs legacy migrados +12 (¡y NO +24!).
        let inv2 = g.inventory.expect("v10 trae inventario");
        assert_eq!(inv2.count_of(items::COAL), 5, "COAL 100 -> 112");
        assert_eq!(inv2.count_of(items::DIAMOND), 3, "DIAMOND 101 -> 113");
        assert_eq!(inv2.count_of(items::GOLD_INGOT), 2, "GOLD 151 -> 163");
        // Drops también migran.
        let drops = g.drops.expect("v10 trae drops");
        assert_eq!(drops[0].item, items::MINECART, "MINECART 149 -> 161");
        assert_eq!(drops[0].count, 1);
        // Hornos: las ranuras migran.
        assert_eq!(g.furnaces.len(), 1);
        assert_eq!(
            g.furnaces[0].1.slots[crate::furnace::SLOT_OUTPUT].item,
            items::GOLD_INGOT
        );
        // Cofres: la v10 los trae y sus ítems migran.
        assert_eq!(g.chests.len(), 1);
        assert_eq!(g.chests[0].1[0].item, items::DIAMOND);
        assert_eq!(g.chests[0].1[0].count, 4);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn roundtrip_v12_preserves_nether_and_dimension() {
        // Fase 13C (wiki The Nether — "a second map"): los chunks del
        // Nether, la dimensión del jugador y los bytes de dimensión de
        // drops/vagonetas viajan en la v12.
        let path = tmp_path("nether_roundtrip");
        let world = legacy_world();
        let mut nether = World::new_nether(World::nether_seed(WORLD_SEED));
        nether.set(10, 30, 10, blocks::GLOWSTONE);
        nether.set(11, 5, 11, blocks::SOUL_SAND);
        let player = sample_player();
        let mut dm = DropManager::new();
        dm.spawn(vec3(1.5, 22.25, 3.5), blocks::NETHERRACK as u16, 3);
        dm.drops[0].dim = crate::world::Dim::Nether;
        let mut carts = crate::minecarts::CartManager::new();
        let id = carts.spawn((30, 30, 30), crate::minecarts::CartKind::Furnace);
        let ci = carts.find(id).unwrap();
        carts.carts[ci].dim = crate::world::Dim::Nether;
        save_world(
            &path,
            &world,
            &nether,
            &world,
            1,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &Inventory::new(),
            &dm,
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &carts,
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        let g = load_world(&path).unwrap();
        assert_eq!(g.dim, 1, "la dimensión del jugador se persiste");
        let ne = g.nether_chunks.expect("la v13 trae los chunks del Nether");
        assert_eq!(ne.len(), CHUNKS_X * CHUNKS_Z);
        // Reconstrucción (lo que hace load_save_into_boot): semilla
        // derivada + dimensión.
        let w2 = World::from_chunks_dim(
            World::nether_seed(g.seed),
            ne,
            crate::world::Dim::Nether,
        );
        assert_eq!(w2.dim, crate::world::Dim::Nether);
        assert_eq!(w2.get(10, 30, 10), blocks::GLOWSTONE);
        assert_eq!(w2.get(11, 5, 11), blocks::SOUL_SAND);
        // Drops y vagonetas conservan su dimensión.
        let drops = g.drops.expect("la v13 trae drops");
        assert_eq!(drops.len(), 1);
        assert_eq!(
            drops[0].dim,
            crate::world::Dim::Nether,
            "el drop del Nether lo es"
        );
        assert_eq!(g.carts.len(), 1);
        assert_eq!(
            g.carts[0].dim,
            crate::world::Dim::Nether,
            "la vagoneta del Nether lo es"
        );
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn legacy_v11_loads_without_nether_chunks() {
        // Fase 13C: un guardado v11 genuino (sin chunks del Nether, sin
        // bytes de dimensión; los IDs ya están en el espacio ACTUAL —
        // la v11 fue la que trajo el desplazamiento +12) carga con
        // nether_chunks = None y el jugador en el Overworld; el
        // llamador regenera el Nether determinista.
        let path = tmp_path("legacy_v11");
        let world = legacy_world();
        let mut inv = Inventory::new();
        inv.add(items::COAL, 5);
        let mut dm = DropManager::new();
        dm.spawn(vec3(1.5, 22.25, 3.5), items::APPLE, 1);
        save_world(
            &path,
            &world,
            &world,
            &world,
            0,
            &sample_player(),
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &inv,
            &dm,
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        let mut buf = std::fs::read(&path).unwrap();
        // La v13 desplazó los ítems +16 respecto al espacio v11/v12:
        // se demueven al espacio v11 (solo el primer escalón) y se
        // retiran los extras de la v13 (chunks del End) y de la v12
        // (Nether + bytes de dimensión).
        demote_item_ids(&mut buf, LEGACY_V12);
        // Fase 17D: el formato actual es v22 — la cadena de
        // degradación empieza siempre quitando la ÚLTIMA sección
        // (la máscara de logros, 4 B antes del checksum).
        strip_v22_extras(&mut buf);
        strip_v21_extras(&mut buf);
        strip_v20_extras(&mut buf);
        strip_v19_extras(&mut buf);
        strip_v18_extras(&mut buf);
        strip_v17_extras(&mut buf);
        strip_v16_extras(&mut buf);
        strip_v15_extras(&mut buf);
        strip_v13_extras(&mut buf);
        strip_v12_extras(&mut buf);
        strip_v14_extras(&mut buf);
        finalize_legacy_version(&mut buf, LEGACY_V11);
        std::fs::write(&path, &buf).unwrap();
        let g = load_world(&path).unwrap();
        assert!(g.nether_chunks.is_none(), "v11 no trae Nether");
        assert_eq!(g.dim, 0, "v11 empieza en el Overworld");
        let inv2 = g.inventory.expect("v11 trae inventario");
        assert_eq!(inv2.count_of(items::COAL), 5, "ID v11 = actual, sin migrar");
        let drops = g.drops.expect("v11 trae drops");
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].dim, crate::world::Dim::Overworld, "drop v11 = Overworld");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn fire_voxels_do_not_persist() {
        // Fase 13A: el fuego NO persiste entre guardado/carga — su vida
        // no se serializa y `World::from_chunks` apaga los voxels FIRE
        // guardados (simplificación documentada en fire.rs).
        let path = tmp_path("fire_sweep");
        let mut world = legacy_world();
        world.set(10, 30, 10, blocks::FIRE);
        world.set(11, 30, 10, blocks::FIRE);
        assert_eq!(world.fires.len(), 2);
        save_world(
            &path,
            &world,
            // Fase 13C: el Nether (los tests de formato no dependen de su
            // contenido; se reutiliza el mundo del Overworld).
            &world,
            &world,
            0,
            &sample_player(),
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &Inventory::new(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        let g = load_world(&path).unwrap();
        let w2 = World::from_chunks(g.seed, g.chunks);
        assert_ne!(w2.get(10, 30, 10), blocks::FIRE, "el fuego guardado se apaga");
        assert_ne!(w2.get(11, 30, 10), blocks::FIRE);
        assert!(w2.fires.is_empty(), "el registro de fuego nace vacío");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn portal_voxels_do_persist() {
        // Fase 13B: el portal del Nether SÍ persiste entre guardado y
        // carga — son voxels normales de los chunks (a diferencia del
        // fuego, que no tiene registro serializado). El formato NO
        // necesita cambio de versión: el id 101 cabe en u8 y las
        // versiones anteriores nunca lo contenían.
        let path = tmp_path("portal_persist");
        let mut world = legacy_world();
        // Marco 4×5 completo (plano XY, z=30, anchor (10, 30)) con
        // interior AIR y anillo de obsidiana.
        for y in 30..35 {
            for z in 29..32 {
                for x in 10..14 {
                    world.set(x, y, z, blocks::AIR);
                }
            }
        }
        let fb = (0u8, 10, 30, 30);
        // Solo el anillo (14 obsidiana con esquinas); interior AIR.
        for du in 0..4 {
            for dy in [0, 4] {
                let (x, y, z) = crate::portal::fb_cell(fb, du, dy);
                world.set(x, y, z, blocks::OBSIDIAN);
            }
        }
        for dy in 1..4 {
            for du in [0, 3] {
                let (x, y, z) = crate::portal::fb_cell(fb, du, dy);
                world.set(x, y, z, blocks::OBSIDIAN);
            }
        }
        assert!(crate::portal::try_ignite(&mut world, 10, 31, 30));
        for y in 31..34 {
            for x in 11..13 {
                assert_eq!(world.get(x, y, 30), blocks::NETHER_PORTAL);
            }
        }
        save_world(
            &path,
            &world,
            // Fase 13C: el Nether (los tests de formato no dependen de su
            // contenido; se reutiliza el mundo del Overworld).
            &world,
            &world,
            0,
            &sample_player(),
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &Inventory::new(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        let g = load_world(&path).unwrap();
        let w2 = World::from_chunks(g.seed, g.chunks);
        for y in 31..34 {
            for x in 11..13 {
                assert_eq!(
                    w2.get(x, y, 30),
                    blocks::NETHER_PORTAL,
                    "el portal ({}, {}, 30) no persistió",
                    x,
                    y
                );
            }
        }
        // El anillo también persiste.
        assert_eq!(w2.get(10, 31, 30), blocks::OBSIDIAN);
        assert_eq!(w2.get(13, 34, 30), blocks::OBSIDIAN);
        std::fs::remove_file(&path).ok();
    }

    // ---- Fase 16E: variantes de bloque en el guardado (v18) ----

    /// Roundtrip v18: las variantes de los TRES mundos persisten con su
    /// tag de dimensión (ROADMAP 16E §2).
    #[test]
    fn fase16e_variants_roundtrip() {
        let path = tmp_path("v18variants");
        let mut world = legacy_world();
        let mut nether = World::new_nether(World::nether_seed(WORLD_SEED));
        let end = World::new_end(WORLD_SEED);
        // Overworld: escalera mirando +Z y losa simple mitad superior.
        world.set(50, 40, 60, blocks::WOOD_STAIRS);
        world.set_variant(50, 40, 60, 2);
        world.set(51, 40, 60, blocks::STONE_SLAB);
        world.set_variant(51, 40, 60, 1);
        // Nether: losa de adoquín mitad inferior.
        nether.set(10, 30, 10, blocks::COBBLE_SLAB);
        nether.set_variant(10, 30, 10, 0);
        // El End NO tiene variantes (losa doble colocada: cubo).
        let mut end2 = end;
        end2.set(20, 40, 20, blocks::STONE_DOUBLE_SLAB);
        let player = sample_player();
        save_world(
            &path,
            &world,
            &nether,
            &end2,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        let g = load_world(&path).unwrap();
        assert_eq!(g.variants.len(), 3, "2 overworld + 1 nether");
        assert!(g.variants.contains(&(0, 50, 40, 60, 2)));
        assert!(g.variants.contains(&(0, 51, 40, 60, 1)));
        assert!(g.variants.contains(&(1, 10, 30, 10, 0)));
        // Orden determinista: primero el Overworld, después el Nether.
        assert_eq!(g.variants[0], (0, 50, 40, 60, 2));
        assert_eq!(g.variants[2], (1, 10, 30, 10, 0));
        std::fs::remove_file(&path).ok();
    }

    /// Un guardado v17 (SIN variantes) migra a v18 con la tabla vacía.
    #[test]
    fn migrate_v17_variants_empty() {
        let path = tmp_path("v17migrate");
        let mut world = legacy_world();
        // El mundo ACTUAL lleva variantes; al degradar a v17 se pierden.
        world.set(50, 40, 60, blocks::WOOD_STAIRS);
        world.set_variant(50, 40, 60, 2);
        let player = sample_player();
        save_world(
            &path,
            &world,
            &world,
            &world,
            0,
            &player,
            vec3(0.0, 0.0, 0.0),
            0,
            1.0,
            70.0,
            &sample_inventory(),
            &DropManager::new(),
            &crate::furnace::FurnaceRegistry::new(),
            0,
            &FoodState::new(),
            &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(),
            0,
            0,
            &std::collections::BTreeMap::new(),
        
        &crate::weather::WeatherState::new(WORLD_SEED),
        false,
        &crate::jukebox::JukeboxRegistry::new(),
        0, // achv_mask (Fase 17D)
        )
        .unwrap();
        let mut buf = std::fs::read(&path).unwrap();
        // Fase 17D: el formato actual es v22 — la cadena de
        // degradación empieza siempre quitando la ÚLTIMA sección
        // (la máscara de logros, 4 B antes del checksum).
        strip_v22_extras(&mut buf);
        strip_v21_extras(&mut buf);
        strip_v20_extras(&mut buf);
        strip_v19_extras(&mut buf);
        strip_v18_extras(&mut buf);
        finalize_legacy_version(&mut buf, LEGACY_V17);
        std::fs::write(&path, &buf).unwrap();
        let g = load_world(&path).unwrap();
        assert!(g.variants.is_empty(), "v17 migra sin variantes");
        std::fs::remove_file(&path).ok();
    }

    /// Corrección A2: un `mundo.mcworld` de 0..15 bytes (guardado
    /// truncado) devuelve `InvalidData` con mensaje legible en lugar de
    /// entrar en pánico al indexar la cabecera (`&buf[0..4]`).
    #[test]
    fn tiny_or_truncated_header_is_rejected_without_panic() {
        let path = tmp_path("tiny_header");
        for len in [0usize, 1, 2, 4, 8, 15] {
            // Contenido arbitrario: da igual el magic, la longitud manda.
            let bytes: Vec<u8> = (0..len).map(|i| b"MCBS-0123456789"[i % 17]).collect();
            std::fs::write(&path, &bytes).unwrap();
            let err = load_world(&path).expect_err("cabecera corta debe fallar");
            assert_eq!(err.kind(), ErrorKind::InvalidData, "len={}", len);
            assert!(
                err.to_string().contains("truncado"),
                "len={} error: {}",
                len,
                err
            );
        }
        // 16 bytes con magic correcto pero versión inexistente: tampoco
        // debe entrar en pánico (falla por versión).
        let mut head = b"MCBS".to_vec();
        head.extend_from_slice(&12345u32.to_le_bytes());
        head.extend_from_slice(&[0u8; 8]);
        std::fs::write(&path, &head).unwrap();
        let err = load_world(&path).expect_err("versión desconocida");
        assert_eq!(err.kind(), ErrorKind::InvalidData);
        std::fs::remove_file(&path).ok();
    }

    /// Corrección A2: `save_world` escribe de forma atómica (sin dejar
    /// `.tmp`) y conserva el guardado anterior en `<path>.bak` al
    /// sobrescribir.
    #[test]
    fn save_world_is_atomic_and_keeps_previous_as_bak() {
        let path = tmp_path("atomic");
        let bak = format!("{}.bak", path);
        let tmp = format!("{}.tmp", path);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&bak);
        // Guardado previo simbólico (cualquier contenido).
        std::fs::write(&path, b"GUARDADO-ANTERIOR").unwrap();
        let world = legacy_world();
        let player = sample_player();
        let do_save = |achv_mask: u32| {
            save_world(
                &path,
                &world,
                &world,
                &world,
                0,
                &player,
                vec3(0.0, 0.0, 0.0),
                0,
                1.0,
                70.0,
                &Inventory::new(),
                &DropManager::new(),
                &crate::furnace::FurnaceRegistry::new(),
                0,
                &FoodState::new(),
                &crate::minecarts::CartManager::new(),
                &crate::chest::ChestRegistry::new(),
                0,
                0,
                &std::collections::BTreeMap::new(),
                &crate::weather::WeatherState::new(WORLD_SEED),
                false,
                &crate::jukebox::JukeboxRegistry::new(),
                achv_mask,
            )
            .unwrap()
        };
        do_save(0);
        // El destino es un guardado válido, no queda .tmp y el contenido
        // anterior está en .bak.
        assert!(load_world(&path).is_ok(), "destino válido tras guardar");
        assert!(!Path::new(&tmp).exists(), "no debe quedar .tmp");
        let bak_bytes = std::fs::read(&bak).expect(".bak creado al sobrescribir");
        assert_eq!(bak_bytes, b"GUARDADO-ANTERIOR", ".bak conserva lo anterior");
        // Segundo guardado: .bak pasa a ser el guardado válido anterior
        // (el primero) y el destino refleja el nuevo estado.
        do_save(1);
        let g = load_world(&path).unwrap();
        assert_eq!(g.achv_mask, 1, "el destino tiene el estado nuevo");
        let g_bak = load_world(&bak).expect("el .bak es el guardado anterior válido");
        assert_eq!(g_bak.achv_mask, 0, ".bak conserva el estado anterior");
        assert!(!Path::new(&tmp).exists());
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&bak);
    }

    /// Varios mundos con nombre (v24): guarda nombre + versión del juego
    /// en los metadatos y los recupera junto con la dificultad.
    #[test]
    fn v24_named_world_metadata_roundtrip() {
        let path = tmp_path("v24named");
        let world = legacy_world();
        let mut player = sample_player();
        player.difficulty = Difficulty::Hard;
        let name = "Mi casa";
        save_world_named(
            &path, &world, &world, &world, 0, &player,
            vec3(0.0, 0.0, 0.0), 0, 1.0, 70.0, &sample_inventory(),
            &DropManager::new(), &crate::furnace::FurnaceRegistry::new(),
            0, &FoodState::new(), &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(), 0, 0,
            &std::collections::BTreeMap::new(),
            &crate::weather::WeatherState::new(WORLD_SEED), false,
            &crate::jukebox::JukeboxRegistry::new(), 0,
            name,
        ).unwrap();
        let g = load_world(&path).unwrap();
        assert_eq!(g.format_version, FORMAT_VERSION);
        assert_eq!(g.world_name.as_deref(), Some(name));
        assert_eq!(g.game_version.as_deref(), Some(GAME_VERSION));
        assert_eq!(g.difficulty, Difficulty::Hard);
        let info = inspect_save(&path);
        assert_eq!(info.name, name);
        assert_eq!(info.game_version.as_deref(), Some(GAME_VERSION));
        assert_eq!(info.format_version, FORMAT_VERSION);
        assert!(info.error.is_none());
        assert!(info.details_label().contains(&format!("v{}", GAME_VERSION)));
        assert!(info.details_label().contains(&format!("Formato v{}", FORMAT_VERSION)));
        std::fs::remove_file(&path).ok();
    }

    /// Compatibilidad v23: un guardado de la mejora 2 (con bloque de
    /// dificultad y sin metadatos v24) carga con nombre/versión `None`
    /// pero conserva su dificultad.
    #[test]
    fn v23_legacy_loads_without_version_metadata() {
        let path = tmp_path("v23legacy");
        let world = legacy_world();
        let mut player = sample_player();
        player.difficulty = Difficulty::Easy;
        save_world_named(
            &path, &world, &world, &world, 0, &player,
            vec3(0.0, 0.0, 0.0), 0, 1.0, 70.0, &sample_inventory(),
            &DropManager::new(), &crate::furnace::FurnaceRegistry::new(),
            0, &FoodState::new(), &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(), 0, 0,
            &std::collections::BTreeMap::new(),
            &crate::weather::WeatherState::new(WORLD_SEED), false,
            &crate::jukebox::JukeboxRegistry::new(), 0,
            "Legacy",
        ).unwrap();
        let mut buf = std::fs::read(&path).unwrap();
        strip_v24_metadata(&mut buf);
        finalize_legacy_version(&mut buf, LEGACY_V23);
        std::fs::write(&path, &buf).unwrap();
        let g = load_world(&path).unwrap();
        assert_eq!(g.format_version, LEGACY_V23);
        assert_eq!(g.world_name, None);
        assert_eq!(g.game_version, None);
        assert_eq!(g.difficulty, Difficulty::Easy);
        let info = inspect_save(&path);
        assert!(info.game_version.is_none());
        assert!(info.version_label().contains("sin versión registrada"));
        assert!(info.details_label().contains("Formato v23"));
        std::fs::remove_file(&path).ok();
    }

    /// Compatibilidad v23 sin extensión (como el guardado del usuario de
    /// la versión anterior): carga con dificultad Normal y sin metadatos.
    #[test]
    fn v23_legacy_without_extension_defaults() {
        let path = tmp_path("v23noext");
        let world = legacy_world();
        save_world(
            &path, &world, &world, &world, 0, &sample_player(),
            vec3(0.0, 0.0, 0.0), 0, 1.0, 70.0, &sample_inventory(),
            &DropManager::new(), &crate::furnace::FurnaceRegistry::new(),
            0, &FoodState::new(), &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(), 0, 0,
            &std::collections::BTreeMap::new(),
            &crate::weather::WeatherState::new(WORLD_SEED), false,
            &crate::jukebox::JukeboxRegistry::new(), 0,
        ).unwrap();
        let mut buf = std::fs::read(&path).unwrap();
        strip_v23_v24_extras(&mut buf);
        finalize_legacy_version(&mut buf, LEGACY_V23);
        std::fs::write(&path, &buf).unwrap();
        let g = load_world(&path).unwrap();
        assert_eq!(g.format_version, LEGACY_V23);
        assert_eq!(g.world_name, None);
        assert_eq!(g.game_version, None);
        assert_eq!(g.difficulty, Difficulty::Normal);
        assert!(g.high_ench.is_empty());
        std::fs::remove_file(&path).ok();
    }

    /// Nombres de mundo: limpieza, límite de 32 caracteres, transliteración
    /// para archivos y rutas seguras sin traversal.
    #[test]
    fn world_name_sanitize_and_named_paths() {
        assert_eq!(sanitize_world_name("  Mi   casa\tde   campo  "), "Mi casa de campo");
        assert_eq!(sanitize_world_name("   "), "Mundo");
        assert_eq!(sanitize_world_name("a\"b\\c"), "abc");
        assert_eq!(sanitize_world_name(&"x".repeat(60)).chars().count(), MAX_WORLD_NAME_CHARS);
        assert_eq!(slugify_world_name("Café del Niño"), "cafe-del-nino");
        assert_eq!(slugify_world_name("ÁRBOL ÑANDÚ"), "arbol-nandu");
        assert_eq!(slugify_world_name("../../etc/passwd"), "etc-passwd");
        assert_eq!(slugify_world_name("***"), "mundo");
        let p1 = named_save_path("Mi casa");
        let p2 = named_save_path("Mi casa");
        assert_eq!(p1, p2, "misma ruta para el mismo nombre");
        assert!(p1.starts_with(&format!("{}/", SAVES_DIR)));
        assert!(p1.ends_with(".mcworld"));
        assert!(!p1.contains(".."), "sin traversal");
        let cafe1 = named_save_path("Café");
        let cafe2 = named_save_path("Cafe");
        assert_ne!(cafe1, cafe2, "nombres con el mismo slug no colisionan");
        assert_eq!(cafe1, named_save_path("  Café "), "normaliza espacios");
    }

    /// Lista de mundos: incluye el guardado clásico y los mundos con
    /// nombre, con la versión del juego de cada uno; los corruptos se
    /// muestran con error y los .bak/.tmp se ignoran.
    #[test]
    fn list_saves_includes_versions_and_ignores_backups() {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "mcbs_saves_{}_{}",
            std::process::id(),
            n
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir_s = dir.to_str().unwrap().to_string();
        let legacy = dir.join("mundo.mcworld").to_str().unwrap().to_string();
        let world = legacy_world();
        let save_with = |path: &str, name: &str| {
            save_world_named(
                path, &world, &world, &world, 0, &sample_player(),
                vec3(0.0, 0.0, 0.0), 0, 1.0, 70.0, &sample_inventory(),
                &DropManager::new(), &crate::furnace::FurnaceRegistry::new(),
                0, &FoodState::new(), &crate::minecarts::CartManager::new(),
                &crate::chest::ChestRegistry::new(), 0, 0,
                &std::collections::BTreeMap::new(),
                &crate::weather::WeatherState::new(WORLD_SEED), false,
                &crate::jukebox::JukeboxRegistry::new(), 0,
                name,
            ).unwrap();
        };
        save_with(&legacy, "Principal");
        let p_casa = named_save_path_in(&dir_s, "Casa");
        let p_playa = named_save_path_in(&dir_s, "Playa");
        save_with(&p_casa, "Casa");
        save_with(&p_playa, "Playa");
        // Una copia .bak y un .tmp no deben aparecer en la lista.
        std::fs::copy(&p_casa, format!("{}.bak", p_casa)).unwrap();
        std::fs::write(format!("{}.tmp", p_casa), b"tmp").unwrap();
        // Archivo con nombre .mcworld pero corrupto: aparece con error.
        let p_bad = dir.join("roto.mcworld").to_str().unwrap().to_string();
        std::fs::write(&p_bad, b"no es un guardado").unwrap();

        let list = list_saves_in(&dir_s, &legacy);
        assert_eq!(list.len(), 4, "clásico + Casa + Playa + roto");
        let casa = list.iter().find(|x| x.name == "Casa").expect("Casa listada");
        assert_eq!(casa.path, p_casa);
        assert_eq!(casa.game_version.as_deref(), Some(GAME_VERSION));
        assert_eq!(casa.format_version, FORMAT_VERSION);
        assert!(casa.error.is_none());
        let playa = list.iter().find(|x| x.name == "Playa").expect("Playa listada");
        assert_eq!(playa.game_version.as_deref(), Some(GAME_VERSION));
        let roto = list.iter().find(|x| x.path == p_bad).expect("roto listado");
        assert!(roto.error.is_some());
        assert!(roto.details_label().starts_with("Archivo dañado"));
        let principal = list.iter().find(|x| x.path == legacy).expect("clásico listado");
        assert_eq!(principal.game_version.as_deref(), Some(GAME_VERSION));

        // Siguiente nombre por defecto libre.
        assert_eq!(next_world_name_in(&dir_s, "Mundo"), "Mundo 1");
        save_with(&named_save_path_in(&dir_s, "Mundo 1"), "Mundo 1");
        assert_eq!(next_world_name_in(&dir_s, "Mundo"), "Mundo 2");

        let _ = std::fs::remove_dir_all(&dir);
    }


    /// v25: los chunks dinámicos generados fuera de 192×192 persisten en
    /// una extensión opcional por dimensión y se restauran íntegros.
    #[test]
    fn v25_extra_chunks_roundtrip() {
        let path = tmp_path("v25extras");
        let mut world = legacy_world();
        let i1 = world.generate_chunk_at(CHUNKS_X as i32, 6).unwrap();
        let i2 = world.generate_chunk_at(-1, 6).unwrap();
        let gx = CHUNKS_X as i32 * crate::world::CHUNK_SIZE as i32;
        let gz = 6 * crate::world::CHUNK_SIZE as i32;
        let h = world.height_at_i32(gx + 4, gz + 4);
        world.set(gx + 4, h + 1, gz + 4, blocks::TORCH);
        let hneg = world.height_at_i32(-1, 96);
        world.set(-1, hneg + 1, 96, blocks::STONE);
        let chunk1 = *world.chunk_data(i1);
        let chunk2 = *world.chunk_data(i2);
        let vacio = legacy_world();
        save_world_named(
            &path, &world, &vacio, &vacio, 0, &sample_player(),
            vec3(0.0, 0.0, 0.0), 0, 1.0, 70.0, &sample_inventory(),
            &DropManager::new(), &crate::furnace::FurnaceRegistry::new(),
            0, &FoodState::new(), &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(), 0, 0,
            &std::collections::BTreeMap::new(),
            &crate::weather::WeatherState::new(WORLD_SEED), false,
            &crate::jukebox::JukeboxRegistry::new(), 0,
            "Con Extras",
        ).unwrap();
        let g = load_world(&path).unwrap();
        assert_eq!(g.format_version, FORMAT_VERSION);
        let extras = &g.extra_chunks[0];
        assert_eq!(extras.len(), 2, "dos chunks dinámicos guardados");
        let c1 = extras.iter().find(|(p, _)| *p == (CHUNKS_X as i32, 6)).expect("chunk este");
        let c2 = extras.iter().find(|(p, _)| *p == (-1, 6)).expect("chunk oeste");
        assert_eq!(c1.1, chunk1);
        assert_eq!(c2.1, chunk2);
        assert!(g.extra_chunks[1].is_empty() && g.extra_chunks[2].is_empty());

        // Reconstrucción completa: voxels, alturas, luz y ediciones.
        let w2 = World::from_chunks_dim_extended(
            WORLD_SEED,
            g.chunks.clone(),
            g.extra_chunks[0].clone(),
            crate::world::Dim::Overworld,
        );
        assert_eq!(w2.chunk_count(), world.chunk_count());
        assert_eq!(w2.get(gx + 4, h + 1, gz + 4), blocks::TORCH);
        assert_eq!(w2.get(-1, hneg + 1, 96), blocks::STONE);
        assert_eq!(w2.height_at_i32(gx + 4, gz + 4), h);
        assert!(w2.block_light_at(gx + 4, h + 1, gz + 4) >= 14);
        std::fs::remove_file(&path).ok();
    }

    /// v24 (varios mundos con nombre, sin chunks dinámicos) sigue cargando.
    #[test]
    fn legacy_v24_loads_without_extra_chunks() {
        let path = tmp_path("v24legacy");
        let world = legacy_world();
        save_world(
            &path, &world, &world, &world, 0, &sample_player(),
            vec3(0.0, 0.0, 0.0), 0, 1.0, 70.0, &sample_inventory(),
            &DropManager::new(), &crate::furnace::FurnaceRegistry::new(),
            0, &FoodState::new(), &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(), 0, 0,
            &std::collections::BTreeMap::new(),
            &crate::weather::WeatherState::new(WORLD_SEED), false,
            &crate::jukebox::JukeboxRegistry::new(), 0,
        ).unwrap();
        let mut buf = std::fs::read(&path).unwrap();
        finalize_legacy_version(&mut buf, LEGACY_V24);
        std::fs::write(&path, &buf).unwrap();
        let g = load_world(&path).unwrap();
        assert_eq!(g.format_version, LEGACY_V24);
        assert!(g.extra_chunks.iter().all(|e| e.is_empty()));
        assert_eq!(g.world_name.as_deref(), Some("Mundo"));
        assert_eq!(g.game_version.as_deref(), Some(GAME_VERSION));
        std::fs::remove_file(&path).ok();
    }

    /// 22-dic-2026: la altura del mundo sube de 128 a 256 capas (como
    /// Minecraft 1.0). Los guardados v26 (128) y v25 (64) cargan
    /// expandiendo cada chunk con AIR arriba y conservan sus ediciones; un
    /// guardado nuevo persiste ediciones por encima de y=127.
    #[test]
    fn v27_altura_256_y_migracion_v26_v25() {
        assert_eq!(crate::world::WORLD_HEIGHT, 256);
        assert_eq!(crate::save::FORMAT_VERSION, 28);
        let path = tmp_path("v27height");
        let mut world = legacy_world();
        world.set(10, 40, 10, blocks::STONE);
        world.set(11, 100, 10, blocks::LAPIS_BLOCK);
        world.set(12, 200, 10, blocks::BRICKS);
        save_world(
            &path, &world, &world, &world, 0, &sample_player(),
            vec3(0.0, 0.0, 0.0), 0, 1.0, 70.0, &sample_inventory(),
            &DropManager::new(), &crate::furnace::FurnaceRegistry::new(),
            0, &FoodState::new(), &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(), 0, 0,
            &std::collections::BTreeMap::new(),
            &crate::weather::WeatherState::new(WORLD_SEED), false,
            &crate::jukebox::JukeboxRegistry::new(), 0,
        ).unwrap();
        let g = load_world(&path).unwrap();
        assert_eq!(g.format_version, FORMAT_VERSION);
        let w2 = World::from_chunks(g.seed, g.chunks);
        assert_eq!(w2.get(10, 40, 10), blocks::STONE);
        assert_eq!(w2.get(11, 100, 10), blocks::LAPIS_BLOCK, "edición y=100 persiste en v28");
        assert_eq!(w2.get(12, 200, 10), blocks::BRICKS, "edición y=200 persiste en v28");

        let v27_buf = std::fs::read(&path).unwrap();
        // Simular el guardado v27 (256 capas sin trucos) y luego v26 (128).
        let mut buf = v27_buf.clone();
        finalize_legacy_version(&mut buf, LEGACY_V27);
        std::fs::write(&path, &buf).unwrap();
        let g27 = load_world(&path).unwrap();
        assert_eq!(g27.format_version, LEGACY_V27);
        assert!(!g27.cheats, "v27 migra sin trucos");
        assert_eq!(g27.chunks[0].len(), crate::world::CHUNK_AREA);
        let w27 = World::from_chunks(g27.seed, g27.chunks);
        assert_eq!(w27.get(11, 100, 10), blocks::LAPIS_BLOCK, "capa 100 de v27 se conserva");
        assert_eq!(w27.get(12, 200, 10), blocks::BRICKS, "capa 200 de v27 se conserva");

        // Simular el guardado v26 (128 capas) a partir del actual.
        let mut buf = v27_buf.clone();
        finalize_legacy_version(&mut buf, LEGACY_V26);
        std::fs::write(&path, &buf).unwrap();
        let g26 = load_world(&path).unwrap();
        assert_eq!(g26.format_version, LEGACY_V26);
        assert_eq!(g26.chunks[0].len(), crate::world::CHUNK_AREA);
        let mut w26 = World::from_chunks(g26.seed, g26.chunks);
        assert_eq!(w26.get(10, 40, 10), blocks::STONE, "edición v26 se conserva");
        assert_eq!(w26.get(11, 100, 10), blocks::LAPIS_BLOCK, "capa 100 de v26 se conserva");
        assert_eq!(w26.get(12, 200, 10), blocks::AIR, "capa 200 no existía en v26");
        w26.set(12, 200, 10, blocks::BRICKS);
        assert_eq!(w26.get(12, 200, 10), blocks::BRICKS, "capa 200 disponible tras migrar v26");

        // Simular el guardado v25 previo (64 capas) a partir del actual.
        let mut buf = v27_buf;
        finalize_legacy_version(&mut buf, LEGACY_V25);
        std::fs::write(&path, &buf).unwrap();
        let g25 = load_world(&path).unwrap();
        assert_eq!(g25.format_version, LEGACY_V25);
        assert_eq!(g25.chunks[0].len(), crate::world::CHUNK_AREA);
        let mut w25 = World::from_chunks(g25.seed, g25.chunks);
        assert_eq!(w25.get(10, 40, 10), blocks::STONE, "edición legacy se conserva");
        assert_eq!(w25.get(11, 100, 10), blocks::AIR, "capa 100 no existía en v25");
        w25.set(11, 100, 10, blocks::LAPIS_BLOCK);
        assert_eq!(w25.get(11, 100, 10), blocks::LAPIS_BLOCK, "y=100 disponible tras migrar");
        w25.set(12, 200, 10, blocks::BRICKS);
        assert_eq!(w25.get(12, 200, 10), blocks::BRICKS, "y=200 disponible tras migrar");
        std::fs::remove_file(&path).ok();
    }

    /// v28: el flag de trucos del modo 1 jugador persiste en el guardado
    /// (1 byte tras los metadatos v24); un guardado v27 migra con trucos
    /// desactivados.
    #[test]
    fn v28_trucos_roundtrip_y_migracion_v27() {
        let path = tmp_path("v28cheats");
        let world = legacy_world();
        save_world_named_cheats(
            &path, &world, &world, &world, 0, &sample_player(),
            vec3(0.0, 0.0, 0.0), 0, 1.0, 70.0, &sample_inventory(),
            &DropManager::new(), &crate::furnace::FurnaceRegistry::new(),
            0, &FoodState::new(), &crate::minecarts::CartManager::new(),
            &crate::chest::ChestRegistry::new(), 0, 0,
            &std::collections::BTreeMap::new(),
            &crate::weather::WeatherState::new(WORLD_SEED), false,
            &crate::jukebox::JukeboxRegistry::new(), 0,
            true, "Con Trucos",
        ).unwrap();
        let g = load_world(&path).unwrap();
        assert_eq!(g.format_version, FORMAT_VERSION);
        assert!(g.cheats, "v28 conserva trucos=true");
        assert_eq!(g.world_name.as_deref(), Some("Con Trucos"));
        // El mundo v28 guarda el byte de trucos tras los metadatos.
        let buf = std::fs::read(&path).unwrap();
        let meta_end = metadata_end_in_buf(&buf).expect("metadatos v24");
        assert_eq!(buf[meta_end], 1, "byte de trucos = 1");

        // Degradar a v27: retira el byte de trucos; al cargar migra a false.
        let mut buf27 = buf;
        finalize_legacy_version(&mut buf27, LEGACY_V27);
        std::fs::write(&path, &buf27).unwrap();
        let g27 = load_world(&path).unwrap();
        assert_eq!(g27.format_version, LEGACY_V27);
        assert!(!g27.cheats, "v27 migra con trucos desactivados");
        std::fs::remove_file(&path).ok();
    }

}
