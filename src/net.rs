//! Multijugador de MineRust (protocolo TCP binario v7).
//!
//! - **Servidor dedicado headless** (`minerust-servidor`): sin ventana ni
//!   OpenGL. Mantiene la semilla, ediciones por dimensión con variante,
//!   perfiles/inventarios por cuenta, cuentas con token/contraseña, roles,
//!   whitelist/bans/mute, clima/tiempo y configuración `server.properties`.
//! - **Cliente multijugador**: handshake cifrado (X25519 + ChaCha20-Poly1305),
//!   identidad de dispositivo con token o contraseña, chat con comandos,
//!   sincronización de tiempo/clima/perfil, ping/estado, lista de servidores,
//!   descubrimiento LAN y códigos de invitación `minerust://`.
//!
//! Protocolo: frames `[len u16 LE][cuerpo]`. En el handshake el cuerpo es
//! `[tipo u8][payload]` en claro (C_STATUS, C_HELLO/S_KEY); tras derivar las
//! claves, cada cuerpo es `ciphertext+tag(16)` de ChaCha20-Poly1305 cuyo
//! plaintext es `[tipo u8][payload]` y el nonce es el contador por dirección.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::crypto;

pub const DEFAULT_PORT: u16 = 25565;
pub const PROTOCOL_VERSION: u16 = 7;
/// Versión de esta build (Cargo.toml). Cliente y servidor deben coincidir
/// exactamente; el handshake la intercambia y la rechaza si difiere.
pub const GAME_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MAX_PLAYERS: usize = 16;
pub const MAX_NAME_LEN: usize = 16;
pub const MAX_MOTD_LEN: usize = 64;
pub const MAX_CHAT_LEN: usize = 200;
pub const MAX_PASSWORD_LEN: usize = 64;
/// Último ID de bloque válido del juego (BLOCK_COUNT = 197 -> 0..=196).
pub const MAX_BLOCK_ID: u8 = 196;
/// Altura del mundo (coincide con `crate::world::WORLD_HEIGHT`; net.rs es
/// biblioteca compartida con el servidor y no importa el módulo de mundo).
pub const NET_WORLD_HEIGHT: i32 = 256;
/// Periodo del tick del servidor y de los snapshots (20 Hz).
pub const TICK_MS: u64 = 50;
/// Periodo con el que el cliente envía su estado (20 Hz).
pub const STATE_MS: u32 = 50;
/// Timeout de inactividad de un jugador conectado (amplio: ventana minimizada).
pub const CLIENT_TIMEOUT_S: u64 = 300;
/// Timeout de la fase de handshake/login de un socket sin autenticar.
pub const HANDSHAKE_TIMEOUT_S: u64 = 15;
/// Intervalo del keepalive del cliente si el bucle no envía estados.
pub const CLIENT_KEEPALIVE_MS: u64 = 500;
/// Radio (bloques) de protección del spawn (16 => 33×33).
pub const DEFAULT_SPAWN_PROTECTION: u8 = 16;
pub const EDITS_PER_BATCH: usize = 512;

/// Bits de `PlayerNetState.flags`.
pub const FLAG_SNEAKING: u8 = 1;
pub const FLAG_FLYING: u8 = 2;
pub const FLAG_CREATIVE: u8 = 4;
pub const FLAG_ON_GROUND: u8 = 8;
pub const FLAG_SPRINTING: u8 = 16;

const MAX_FRAME: usize = 65_535;
const MAX_READ_BUF: usize = 256 * 1024;
const MAX_WRITE_BUF: usize = 1024 * 1024;
const PASSWORD_ITERATIONS: u32 = 8_000;
const LAN_ADDR: &str = "224.0.2.60:4445";

// Tipos de mensaje (handshake en claro).
const C_HELLO: u8 = 1;
const C_STATUS: u8 = 7;
const S_KEY: u8 = 19;
const S_STATUS: u8 = 20;

// Tipos de mensaje (cifrados tras el handshake).
const C_STATE: u8 = 2;
const C_BLOCK: u8 = 3;
const C_CHAT: u8 = 4;
const C_DISCONNECT: u8 = 5;
const C_INVENTORY: u8 = 6;
const C_AUTH: u8 = 8;
const C_TELEPORT: u8 = 9;
const C_PLAYER: u8 = 10;
const C_SLEEP: u8 = 11;
const C_CONTAINER: u8 = 12;
const C_CONTAINER_REMOVE: u8 = 13;
const C_DROP_SPAWN: u8 = 14;
const C_DROP_PICK: u8 = 15;
const C_MOB_SNAPSHOT: u8 = 16;
const C_MOB_ACTION: u8 = 17;
const C_PLAYER_ATTACK: u8 = 18;

const S_WELCOME: u8 = 10;
const S_JOIN: u8 = 11;
const S_LEAVE: u8 = 12;
const S_EDITS: u8 = 13;
const S_READY: u8 = 14;
const S_SNAPSHOT: u8 = 15;
const S_BLOCK: u8 = 16;
const S_CHAT: u8 = 17;
const S_ERROR: u8 = 18;
const S_WORLD: u8 = 21;
const S_CORRECT: u8 = 22;
const S_CONTAINER: u8 = 23;
const S_CONTAINER_REMOVE: u8 = 24;
const S_DROP_SPAWN: u8 = 25;
const S_DROP_REMOVE: u8 = 26;
const S_MOB_SNAPSHOT: u8 = 27;
const S_HOST: u8 = 28;
const S_MOB_ACTION: u8 = 29;
const S_PLAYER_HIT: u8 = 30;
const S_BLOCK_ACK: u8 = 31;
const S_BLOCK_REJECT: u8 = 32;

pub const MAX_NET_ITEM_ID: u16 = 1024;
pub const CHEST_SLOTS_NET: usize = 27;

const SAVE_MAGIC: &[u8; 4] = b"MRSV";
const SAVE_VERSION: u8 = 4;
const LEGACY_SAVE_VERSION_V1: u8 = 1;
const LEGACY_SAVE_VERSION_V2: u8 = 2;
const LEGACY_SAVE_VERSION_V3: u8 = 3;
const MAX_LEVEL_EDITS: u32 = 8_000_000;

// ---------------------------------------------------------------------------
// Tipos públicos de estado
// ---------------------------------------------------------------------------

/// ¿La versión del servidor coincide exactamente con la del cliente?
pub fn versions_compatible(client: &str, server: &str) -> bool {
    let c = client.trim();
    let s = server.trim();
    !c.is_empty() && c == s
}

/// Mensaje legible y accionable para un desajuste de versión.
pub fn version_mismatch_message(client: &str, server: &str) -> String {
    format!(
        "ERROR DE VERSIÓN: cliente MineRust v{} y servidor MineRust v{} no coinciden. Instala la misma versión en ambos lados para conectar.",
        client.trim(),
        server.trim()
    )
}

/// Cambio de bloque replicado por el servidor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockEdit {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub block: u8,
    pub variant: u8,
    pub dim: u8,
}

impl BlockEdit {
    pub fn new(x: i32, y: i32, z: i32, block: u8) -> Self {
        BlockEdit { x, y, z, block, variant: 0, dim: 0 }
    }
}

/// Ataque cuerpo a cuerpo de un cliente a otro jugador (PvP). El
/// servidor valida PvP activo, objetivo conectado, misma dimensión y
/// alcance antes de reenviarlo como [`NetPlayerHit`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetPlayerAttack {
    pub target: u32,
    pub damage: u16,
    /// Nivel de Knockback del arma (0..=3).
    pub knockback: u8,
    /// Nivel de Fire Aspect del arma (0..=2).
    pub fire_aspect: u8,
}

/// Golpe PvP autorizado por el servidor y aplicado a la víctima.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetPlayerHit {
    pub attacker: u32,
    pub target: u32,
    pub damage: u16,
    /// Dirección horizontal normalizada del retroceso.
    pub kx: f32,
    pub kz: f32,
    pub knockback: u8,
    pub fire_aspect: u8,
}

pub const MAX_PLAYER_HIT_DAMAGE: u16 = 100;

impl NetPlayerAttack {
    pub fn sanitized(self) -> Self {
        NetPlayerAttack {
            target: self.target,
            damage: self.damage.min(MAX_PLAYER_HIT_DAMAGE),
            knockback: self.knockback.min(3),
            fire_aspect: self.fire_aspect.min(2),
        }
    }
}

impl NetPlayerHit {
    pub fn sanitized(self) -> Self {
        let axis = |v: f32| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
        NetPlayerHit {
            attacker: self.attacker,
            target: self.target,
            damage: self.damage.min(MAX_PLAYER_HIT_DAMAGE),
            kx: axis(self.kx),
            kz: axis(self.kz),
            knockback: self.knockback.min(3),
            fire_aspect: self.fire_aspect.min(2),
        }
    }
}

/// Número de ranuras del inventario (9 de hotbar + 27 principales).
pub const INVENTORY_SLOTS: usize = 36;
/// Piezas de armadura equipada (yelmo, pechera, pantalones, botas).
pub const ARMOR_SLOTS: usize = 4;

/// Ranura de inventario en el protocolo/guardado del servidor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetSlot {
    pub item: u16,
    pub count: u8,
    pub dur: u16,
    pub ench: u64,
}

impl Default for NetSlot {
    fn default() -> Self {
        NetSlot::EMPTY
    }
}

impl NetSlot {
    pub const EMPTY: NetSlot = NetSlot { item: 0, count: 0, dur: 0, ench: 0 };
    pub fn is_empty(&self) -> bool {
        self.item == 0 || self.count == 0
    }
    fn sanitized(self) -> Self {
        if self.item == 0 || self.count == 0 {
            NetSlot::EMPTY
        } else {
            NetSlot { count: self.count.min(64), ..self }
        }
    }
}

/// Inventario multijugador: 36 ranuras, cursor y armadura equipada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetInventory {
    pub slots: [NetSlot; INVENTORY_SLOTS],
    pub cursor: NetSlot,
    pub armor: [NetSlot; ARMOR_SLOTS],
}

impl Default for NetInventory {
    fn default() -> Self {
        NetInventory::empty()
    }
}

impl NetInventory {
    pub fn empty() -> Self {
        NetInventory {
            slots: [NetSlot::EMPTY; INVENTORY_SLOTS],
            cursor: NetSlot::EMPTY,
            armor: [NetSlot::EMPTY; ARMOR_SLOTS],
        }
    }
    pub fn is_empty(&self) -> bool {
        self.cursor.is_empty()
            && self.slots.iter().all(|s| s.is_empty())
            && self.armor.iter().all(|s| s.is_empty())
    }
    /// Normaliza ranuras vacías/inconsistentes (item 0/count 0 → EMPTY,
    /// count razonable ≤ 64).
    pub fn sanitized(&self) -> Self {
        let clean = |s: NetSlot| s.sanitized();
        let mut out = NetInventory::empty();
        out.cursor = clean(self.cursor);
        for (i, s) in self.slots.iter().enumerate() {
            out.slots[i] = clean(*s);
        }
        for (i, s) in self.armor.iter().enumerate() {
            out.armor[i] = clean(*s);
        }
        out
    }
}

/// Kit inicial del servidor (primer ingreso de una cuenta nueva). Herramientas
/// de madera con durabilidad 59 (fiel a `items::max_durability`), pan, antorchas
/// y bloques para empezar.
pub fn starter_kit_inventory() -> NetInventory {
    let mut inv = NetInventory::empty();
    let mut put = |slot: usize, item: u16, count: u8, dur: u16| {
        inv.slots[slot] = NetSlot { item, count, dur, ench: 0 };
    };
    put(0, 148, 1, 59); // Wooden Pickaxe
    put(1, 149, 1, 59); // Wooden Axe
    put(2, 150, 1, 59); // Wooden Shovel
    put(3, 151, 1, 59); // Wooden Sword
    put(4, 164, 8, 0); // Bread
    put(5, 16, 16, 0); // Torch (bloque)
    put(6, 5, 32, 0); // Wood Planks
    put(7, 4, 16, 0); // Cobblestone
    inv
}

/// Estado de un jugador enviado a 20 Hz.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerNetState {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub flags: u8,
    pub dim: u8,
}

impl Default for PlayerNetState {
    fn default() -> Self {
        PlayerNetState {
            x: 96.5,
            y: 0.0,
            z: 96.5,
            yaw: 0.0,
            pitch: 0.0,
            flags: 0,
            dim: 0,
        }
    }
}

impl PlayerNetState {
    pub fn is_sprinting(&self) -> bool {
        self.flags & FLAG_SPRINTING != 0
    }
    pub fn is_sneaking(&self) -> bool {
        self.flags & FLAG_SNEAKING != 0
    }
    pub fn sanitized(self) -> Self {
        let fix = |v: f32| {
            if v.is_finite() {
                v.clamp(-1_000_000.0, 1_000_000.0)
            } else {
                0.0
            }
        };
        PlayerNetState {
            x: fix(self.x),
            y: fix(self.y).clamp(-1024.0, 1024.0),
            z: fix(self.z),
            yaw: if self.yaw.is_finite() { self.yaw } else { 0.0 },
            pitch: if self.pitch.is_finite() {
                self.pitch.clamp(-1.6, 1.6)
            } else {
                0.0
            },
            flags: self.flags,
            dim: self.dim.min(2),
        }
    }
}

/// Perfil persistente del jugador en el servidor (MRSV v3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetPlayerProfile {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub health: i32,
    pub hunger: i32,
    pub saturation: f32,
    pub exhaustion: f32,
    pub xp: u32,
    pub mode: u8,
    pub dim: u8,
    pub spawn: [f32; 3],
    pub achievements: u32,
    pub dead: bool,
}

impl Default for NetPlayerProfile {
    fn default() -> Self {
        NetPlayerProfile {
            x: 96.5,
            y: 0.0,
            z: 96.5,
            health: 20,
            hunger: 20,
            saturation: 5.0,
            exhaustion: 0.0,
            xp: 0,
            mode: 0,
            dim: 0,
            spawn: [96.5, 0.0, 96.5],
            achievements: 0,
            dead: false,
        }
    }
}

impl NetPlayerProfile {
    pub fn sanitized(mut self) -> Self {
        let fix = |v: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { 0.0 };
        self.x = fix(self.x, -1_000_000.0, 1_000_000.0);
        self.y = fix(self.y, -1024.0, 1024.0);
        self.z = fix(self.z, -1_000_000.0, 1_000_000.0);
        self.health = self.health.clamp(0, 20);
        self.hunger = self.hunger.clamp(0, 20);
        self.saturation = fix(self.saturation, 0.0, self.hunger as f32);
        self.exhaustion = fix(self.exhaustion, 0.0, 4.0);
        self.xp = self.xp.min(100_000_000);
        self.mode = self.mode.min(1);
        self.dim = self.dim.min(2);
        self.spawn[0] = fix(self.spawn[0], -1_000_000.0, 1_000_000.0);
        self.spawn[1] = fix(self.spawn[1], -1024.0, 1024.0);
        self.spawn[2] = fix(self.spawn[2], -1_000_000.0, 1_000_000.0);
        self
    }
}

/// Estado de mundo compartido (tiempo, clima, dificultad, PvP y protección).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ServerWorldState {
    pub time: u32,
    /// 0 = despejado, 1 = precipitación, 2 = tormenta.
    pub weather_kind: u8,
    /// 0 = pacífico, 1 = fácil, 2 = normal, 3 = difícil.
    pub difficulty: u8,
    pub pvp: bool,
    pub spawn_protection: u8,
}

impl Default for ServerWorldState {
    fn default() -> Self {
        ServerWorldState {
            time: 0,
            weather_kind: 0,
            difficulty: 2,
            pvp: true,
            spawn_protection: DEFAULT_SPAWN_PROTECTION,
        }
    }
}

/// Contenedor persistente y compartido del servidor (cofre, horno, mesa de
/// brewing o jukebox). Las posiciones usan las mismas claves que los
/// registros del cliente (limitación histórica: sin dimensión).
#[derive(Clone, Debug, PartialEq)]
pub enum NetContainer {
    Chest {
        x: i32,
        y: i32,
        z: i32,
        slots: [NetSlot; CHEST_SLOTS_NET],
    },
    Furnace {
        x: i32,
        y: i32,
        z: i32,
        slots: [NetSlot; 3],
        burn: u32,
        burn_max: u32,
        cook: u32,
        cook_item: u16,
    },
    Brewing {
        x: i32,
        y: i32,
        z: i32,
        ingredient: NetSlot,
        bottles: [NetSlot; 3],
        progress: u16,
    },
    Jukebox {
        x: i32,
        y: i32,
        z: i32,
        disc: u16,
        playing: bool,
        elapsed: f32,
    },
}

impl NetContainer {
    pub fn pos(&self) -> (i32, i32, i32) {
        match self {
            NetContainer::Chest { x, y, z, .. }
            | NetContainer::Furnace { x, y, z, .. }
            | NetContainer::Brewing { x, y, z, .. }
            | NetContainer::Jukebox { x, y, z, .. } => (*x, *y, *z),
        }
    }
    pub fn kind_name(&self) -> &'static str {
        match self {
            NetContainer::Chest { .. } => "chest",
            NetContainer::Furnace { .. } => "furnace",
            NetContainer::Brewing { .. } => "brewing",
            NetContainer::Jukebox { .. } => "jukebox",
        }
    }
    /// Bloque del juego que debe existir en esa posición (ID de `blocks.rs`).
    pub fn expected_block(&self) -> u8 {
        match self {
            NetContainer::Chest { .. } => 17,
            NetContainer::Furnace { .. } => 18,
            NetContainer::Brewing { .. } => 120,
            NetContainer::Jukebox { .. } => 142,
        }
    }
    pub fn sanitized(&self) -> Self {
        let clean = |v: NetSlot| v.sanitized();
        match self {
            NetContainer::Chest { x, y, z, slots } => {
                let mut ns = [NetSlot::EMPTY; CHEST_SLOTS_NET];
                for (i, sl) in slots.iter().enumerate() {
                    ns[i] = clean(*sl);
                }
                NetContainer::Chest { x: *x, y: *y, z: *z, slots: ns }
            }
            NetContainer::Furnace {
                x,
                y,
                z,
                slots,
                burn,
                burn_max,
                cook,
                cook_item,
            } => {
                let mut ns = [NetSlot::EMPTY; 3];
                for (i, sl) in slots.iter().enumerate() {
                    ns[i] = clean(*sl);
                }
                let bm = (*burn_max).min(100_000);
                NetContainer::Furnace {
                    x: *x,
                    y: *y,
                    z: *z,
                    slots: ns,
                    burn: (*burn).min(bm),
                    burn_max: bm,
                    cook: (*cook).min(200),
                    cook_item: *cook_item,
                }
            }
            NetContainer::Brewing {
                x,
                y,
                z,
                ingredient,
                bottles,
                progress,
            } => {
                let mut nb = [NetSlot::EMPTY; 3];
                for (i, sl) in bottles.iter().enumerate() {
                    nb[i] = clean(*sl);
                }
                NetContainer::Brewing {
                    x: *x,
                    y: *y,
                    z: *z,
                    ingredient: clean(*ingredient),
                    bottles: nb,
                    progress: (*progress).min(400),
                }
            }
            NetContainer::Jukebox { x, y, z, disc, playing, elapsed } => {
                NetContainer::Jukebox {
                    x: *x,
                    y: *y,
                    z: *z,
                    disc: *disc,
                    playing: *playing,
                    elapsed: if elapsed.is_finite() { elapsed.clamp(0.0, 10_000.0) } else { 0.0 },
                }
            }
        }
    }
    pub fn valid(&self) -> bool {
        let slots_ok = |slots: &[NetSlot]| {
            slots.iter().all(|s| {
                s.item <= MAX_NET_ITEM_ID && (s.is_empty() || (s.count > 0 && s.count <= 64))
            })
        };
        match self {
            NetContainer::Chest { slots, .. } => slots_ok(slots),
            NetContainer::Furnace { slots, .. } => slots_ok(slots),
            NetContainer::Brewing { ingredient, bottles, .. } => {
                ingredient.item <= MAX_NET_ITEM_ID && slots_ok(bottles)
            }
            NetContainer::Jukebox { disc, .. } => *disc <= MAX_NET_ITEM_ID,
        }
    }
}

/// Objeto tirado en el suelo, propiedad del servidor. El servidor valida
/// altas/recogidas y lo persiste; los clientes simulan su caída localmente.
#[derive(Clone, Debug, PartialEq)]
pub struct NetDrop {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub dim: u8,
    pub item: u16,
    pub count: u8,
    pub dur: u16,
    pub ench: u64,
    pub age: f32,
    pub pickup_delay: f32,
}

impl NetDrop {
    pub fn sanitized(&self) -> Self {
        let fix = |v: f32| if v.is_finite() { v.clamp(-1_000_000.0, 1_000_000.0) } else { 0.0 };
        NetDrop {
            id: self.id,
            x: fix(self.x),
            y: fix(self.y).clamp(-1024.0, 1024.0),
            z: fix(self.z),
            dim: self.dim.min(2),
            item: self.item,
            count: self.count.min(64),
            dur: self.dur,
            ench: self.ench,
            age: if self.age.is_finite() { self.age.clamp(0.0, 100_000.0) } else { 0.0 },
            pickup_delay: if self.pickup_delay.is_finite() {
                self.pickup_delay.clamp(0.0, 3600.0)
            } else {
                0.0
            },
        }
    }
    pub fn valid(&self) -> bool {
        self.item != 0
            && self.item <= MAX_NET_ITEM_ID
            && self.count > 0
            && self.count <= 64
    }
}

/// Recetas mínimas replicadas para la simulación de contenedores en el
/// servidor (sin enlazar los módulos de juego en la librería headless).
/// `tests::recetas_net_coinciden_con_el_juego` (en main.rs) verifica la
/// equivalencia con `furnace::smelt_result`, `furnace::fuel_ticks`,
/// `potions::brew_output` y `jukebox::disc_duration` para todos los IDs.
pub fn net_smelt_result(item: u16) -> Option<u16> {
    match item {
        13 => Some(147),   // Iron Ore -> Iron Ingot
        8 => Some(10),     // Sand -> Glass
        4 => Some(1),      // Cobblestone -> Stone
        165 => Some(166),  // Raw Porkchop -> Cooked Porkchop
        167 => Some(168),  // Raw Beef -> Steak
        169 => Some(170),  // Raw Chicken -> Cooked Chicken
        34 => Some(184),   // Redstone Ore -> Redstone
        96 => Some(194),   // Gold Ore -> Gold Ingot
        289 => Some(290),  // Raw Fish -> Cooked Fish
        303 => Some(306),  // Cactus (item) -> Cactus Green
        351 => Some(352),  // Clay Ball -> Brick
        _ => None,
    }
}

pub fn net_fuel_ticks(item: u16) -> u32 {
    match item {
        143 => 1600,  // Coal
        183 => 20000, // Lava Bucket
        5 => 300,     // Oak Planks (block)
        301 => 300,   // Trapdoor (item)
        297 => 300,   // Fence (item)
        116 => 300,   // Bookshelf (block)
        142 => 100,   // Jukebox (block)
        146 => 100,   // Stick
        _ => 0,
    }
}

const NET_BREW_RECIPES: &[(u16, u16, u16)] = &[
    (210,107,212),(210,184,213),(210,198,214),(210,211,213),(210,203,213),
    (210,261,213),(212,261,259),(212,208,215),(212,211,218),(212,199,221),
    (212,203,224),(215,184,216),(218,184,219),(221,184,222),(224,184,225),
    (215,198,217),(218,198,220),(221,198,223),(224,198,226),(212,173,227),
    (213,173,228),(214,173,229),(215,173,230),(216,173,231),(217,173,232),
    (218,173,233),(219,173,234),(220,173,235),(221,173,236),(222,173,237),
    (223,173,238),(224,173,239),(225,173,240),(226,173,241),(259,173,260),
    (210,334,213),(210,333,337),(212,334,335),(215,333,339),(216,333,340),
    (259,333,341),(218,333,341),(341,198,342),(335,184,336),(337,184,338),
    (339,184,340),(335,173,343),(336,173,344),(337,173,345),(338,173,346),
    (339,173,347),(340,173,348),(341,173,349),(342,173,350),
];

pub fn net_brew_output(input: u16, reagent: u16) -> Option<u16> {
    NET_BREW_RECIPES
        .iter()
        .find(|&&(i, r, _)| i == input && r == reagent)
        .map(|&(_, _, o)| o)
}

pub fn net_disc_duration(disc: u16) -> f32 {
    match disc {
        269 => 120.0, // 13
        270 => 240.0, // cat
        _ => 180.0,
    }
}

fn net_max_stack(item: u16) -> u8 {
    // Solo se usa para la salida del horno (todos sus resultados apilan 64).
    let _ = item;
    64
}

fn furnace_can_smelt(slots: &[NetSlot; 3]) -> bool {
    let inp = slots[0];
    if inp.is_empty() {
        return false;
    }
    let Some(out) = net_smelt_result(inp.item) else { return false };
    let o = slots[2];
    o.is_empty() || (o.item == out && o.count < net_max_stack(out))
}

fn tick_net_furnace(c: &mut NetContainer) -> bool {
    let NetContainer::Furnace { slots, burn, burn_max, cook, cook_item, .. } = c else {
        return false;
    };
    let before = (*slots, *burn, *burn_max, *cook, *cook_item);
    let input = slots[0];
    if input.item != *cook_item {
        *cook = 0;
        *cook_item = input.item;
    }
    let had_flame = *burn > 0;
    if had_flame {
        *burn -= 1;
    }
    let mut started_fuel = false;
    if *burn == 0 && furnace_can_smelt(slots) {
        let fuel = slots[1];
        let t = net_fuel_ticks(fuel.item);
        if t > 0 {
            slots[1].count = slots[1].count.saturating_sub(1);
            if slots[1].count == 0 {
                slots[1] = NetSlot::EMPTY;
            }
            *burn = t.saturating_sub(1);
            *burn_max = t;
            started_fuel = true;
        }
    }
    if (had_flame || started_fuel) && furnace_can_smelt(slots) {
        *cook += 1;
        if *cook >= 200 {
            *cook = 0;
            slots[0].count = slots[0].count.saturating_sub(1);
            if slots[0].count == 0 {
                slots[0] = NetSlot::EMPTY;
            }
            if let Some(out) = net_smelt_result(input.item) {
                if slots[2].is_empty() {
                    slots[2] = NetSlot { item: out, count: 1, dur: 0, ench: 0 };
                } else {
                    slots[2].count = slots[2].count.saturating_add(1);
                }
            }
        }
    }
    if *burn == 0 && furnace_can_smelt(slots) && *cook > 0 {
        *cook = 0;
    }
    let after = (*slots, *burn, *burn_max, *cook, *cook_item);
    before != after
}

fn tick_net_brewing(c: &mut NetContainer) -> bool {
    let NetContainer::Brewing { ingredient, bottles, progress, .. } = c else {
        return false;
    };
    let before = (*ingredient, *bottles, *progress);
    let valid = |b: &NetSlot| {
        !ingredient.is_empty() && !b.is_empty() && net_brew_output(b.item, ingredient.item).is_some()
    };
    if !bottles.iter().any(valid) {
        *progress = 0;
        return before != (*ingredient, *bottles, *progress);
    }
    *progress += 1;
    if *progress < 400 {
        return before != (*ingredient, *bottles, *progress);
    }
    for b in bottles.iter_mut() {
        if let Some(out) = net_brew_output(b.item, ingredient.item) {
            b.item = out;
            b.dur = 0;
            b.ench = 0;
        }
    }
    ingredient.count = ingredient.count.saturating_sub(1);
    if ingredient.count == 0 {
        *ingredient = NetSlot::EMPTY;
    }
    *progress = 0;
    before != (*ingredient, *bottles, *progress)
}

fn tick_net_jukebox(c: &mut NetContainer) -> bool {
    let NetContainer::Jukebox { disc, playing, elapsed, .. } = c else {
        return false;
    };
    if !*playing {
        return false;
    }
    *elapsed += 1.0 / 20.0;
    if *elapsed >= net_disc_duration(*disc) {
        *playing = false;
        *elapsed = 0.0;
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Player = 0,
    Mod = 1,
    Admin = 2,
    Owner = 3,
}

impl Role {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Role::Mod,
            2 => Role::Admin,
            3 => Role::Owner,
            _ => Role::Player,
        }
    }
    pub fn to_u8(self) -> u8 {
        self as u8
    }
    pub fn name(self) -> &'static str {
        match self {
            Role::Player => "jugador",
            Role::Mod => "mod",
            Role::Admin => "admin",
            Role::Owner => "propietario",
        }
    }
    pub fn at_least(self, min: Role) -> bool {
        self.to_u8() >= min.to_u8()
    }
}

#[derive(Clone, Debug)]
pub struct RemotePlayer {
    pub id: u32,
    pub name: String,
    pub color: [u8; 3],
    pub state: PlayerNetState,
    /// Velocidad horizontal estimada a partir de los snapshots (bloques/s).
    pub speed: f32,
    /// Fase de la animación de brazos/piernas (radianes).
    pub walk_phase: f32,
}

impl RemotePlayer {
    pub fn new(id: u32, name: String, color: [u8; 3], state: PlayerNetState) -> Self {
        RemotePlayer { id, name, color, state, speed: 0.0, walk_phase: 0.0 }
    }

    pub fn update_from_snapshot(&mut self, st: PlayerNetState) {
        if st.dim != self.state.dim {
            self.speed = 0.0;
        } else {
            let dx = st.x - self.state.x;
            let dz = st.z - self.state.z;
            let dist = (dx * dx + dz * dz).sqrt();
            if !dist.is_finite() || dist > 5.0 {
                self.speed = 0.0;
            } else if dist < 0.001 {
                self.speed *= 0.55;
                if self.speed < 0.08 {
                    self.speed = 0.0;
                }
            } else {
                let inst = (dist / (TICK_MS as f32 / 1000.0)).min(24.0);
                self.speed = self.speed * 0.45 + inst * 0.55;
            }
        }
        self.state = st;
    }
}

pub fn swing_amplitude(speed: f32, sprinting: bool) -> f32 {
    if !speed.is_finite() || speed < 0.15 {
        return 0.0;
    }
    if sprinting {
        (0.35 + speed * 0.095).min(0.95)
    } else {
        (0.28 + speed * 0.075).min(0.55)
    }
}

pub fn advance_walk_cycle(r: &mut RemotePlayer, dt: f32) {
    let amp = swing_amplitude(r.speed, r.state.is_sprinting());
    if amp <= 0.0 || !dt.is_finite() || dt <= 0.0 {
        return;
    }
    let freq = if r.state.is_sprinting() {
        13.5
    } else {
        6.0 + r.speed.clamp(0.0, 12.0)
    };
    r.walk_phase = (r.walk_phase + dt * freq).rem_euclid(std::f32::consts::TAU);
}

/// Datos que el servidor envía al entrar a jugar.
#[derive(Clone, Debug)]
pub struct WelcomeInfo {
    /// Versión del servidor (debe coincidir con la del cliente).
    pub server_version: String,
    /// Protocolo aceptado por el servidor.
    pub protocol: u16,
    pub player_id: u32,
    pub account_id: String,
    pub seed: u32,
    pub world_time: u32,
    pub max_players: u8,
    pub motd: String,
    pub name: String,
    pub inventory: NetInventory,
    pub role: Role,
    /// Token nuevo a guardar (vacío = conservar el existente).
    pub token: String,
    pub profile_initialized: bool,
    pub profile: NetPlayerProfile,
    pub world: ServerWorldState,
    pub new_account: bool,
    /// Este cliente es el anfitrión autoritativo de la simulación de mobs.
    pub is_host: bool,
}

#[derive(Debug)]
pub enum NetEvent {
    Joined {
        info: WelcomeInfo,
        edits: Vec<BlockEdit>,
    },
    Block(BlockEdit),
    BlockAck(BlockEdit),
    BlockReject(BlockEdit),
    PlayerHit(NetPlayerHit),
    World(ServerWorldState),
    Corrected(PlayerNetState),
    Container(NetContainer),
    ContainerRemoved((i32, i32, i32)),
    DropSpawn(NetDrop),
    DropRemoved(u32),
    MobSnapshot(Vec<u8>),
    MobAction(Vec<u8>),
    Host(bool),
    Disconnected(String),
    Error(String),
}

/// Estado visible de un servidor para la lista/ping.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerStatus {
    pub protocol: u16,
    pub version: String,
    pub motd: String,
    pub players: u16,
    pub max_players: u8,
    pub world_time: u32,
    pub difficulty: u8,
    pub whitelist: bool,
    pub latency_ms: u16,
}

/// Servidor guardado en los datos locales del cliente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedServer {
    pub address: String,
    pub name: String,
    pub motd: String,
    pub players: u16,
    pub max_players: u8,
    pub last_played: u64,
}

/// Datos locales del cliente (`.minerust_client.dat`): servidores vistos,
/// huellas de identidad de servidores (TOFU) y tokens de dispositivo.
#[derive(Clone, Debug, Default)]
pub struct ClientData {
    pub servers: Vec<SavedServer>,
    pub fingerprints: HashMap<String, [u8; 32]>,
    pub tokens: HashMap<(String, String), String>,
}

impl ClientData {
    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return ClientData::default();
        };
        let mut d = ClientData::default();
        for line in text.lines() {
            let mut it = line.split_whitespace();
            match it.next() {
                Some("server") => {
                    let (Some(addr), Some(motd), Some(pl), Some(mx), Some(last)) =
                        (it.next(), it.next(), it.next(), it.next(), it.next())
                    else {
                        continue;
                    };
                    let (Some(addr), Some(motd)) = (
                        crypto::hex_decode(addr),
                        crypto::hex_decode(motd),
                    ) else {
                        continue;
                    };
                    let (Ok(addr), Ok(motd)) = (
                        String::from_utf8(addr),
                        String::from_utf8(motd),
                    ) else {
                        continue;
                    };
                    let entry = SavedServer {
                        address: addr,
                        name: String::new(),
                        motd,
                        players: pl.parse().unwrap_or(0),
                        max_players: mx.parse().unwrap_or(0),
                        last_played: last.parse().unwrap_or(0),
                    };
                    if let Some(existing) = d.servers.iter_mut().find(|s| s.address == entry.address) {
                        *existing = entry;
                    } else {
                        d.servers.push(entry);
                    }
                }
                Some("name") => {
                    let (Some(addr), Some(nm)) = (it.next(), it.next()) else { continue };
                    let (Some(addr), Some(nm)) = (crypto::hex_decode(addr), crypto::hex_decode(nm)) else { continue };
                    let (Ok(addr), Ok(nm)) = (String::from_utf8(addr), String::from_utf8(nm)) else { continue };
                    if let Some(s) = d.servers.iter_mut().find(|s| s.address == addr) {
                        s.name = nm;
                    }
                }
                Some("fingerprint") => {
                    let (Some(addr), Some(pk)) = (it.next(), it.next()) else { continue };
                    let (Some(addr), Some(pk)) = (crypto::hex_decode(addr), crypto::hex_decode(pk)) else { continue };
                    let (Ok(addr), Ok(pk)) = (String::from_utf8(addr), pk.try_into()) else { continue };
                    let pk: [u8; 32] = pk;
                    d.fingerprints.insert(addr, pk);
                }
                Some("token") => {
                    let (Some(addr), Some(name), Some(tok)) = (it.next(), it.next(), it.next()) else { continue };
                    let (Some(addr), Some(name)) = (crypto::hex_decode(addr), crypto::hex_decode(name)) else { continue };
                    let (Ok(addr), Ok(name)) = (String::from_utf8(addr), String::from_utf8(name)) else { continue };
                    if crypto::hex_decode(tok).map(|v| v.len() == 32).unwrap_or(false) {
                        d.tokens.insert((addr, name), tok.to_string());
                    }
                }
                _ => {}
            }
        }
        d
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        let mut out = String::from("MINERUST_CLIENT_DATA_V1\n");
        for s in &self.servers {
            out.push_str(&format!(
                "server {} {} {} {} {}\n",
                crypto::hex_encode(s.address.as_bytes()),
                crypto::hex_encode(s.motd.as_bytes()),
                s.players,
                s.max_players,
                s.last_played
            ));
            if !s.name.is_empty() {
                out.push_str(&format!(
                    "name {} {}\n",
                    crypto::hex_encode(s.address.as_bytes()),
                    crypto::hex_encode(s.name.as_bytes())
                ));
            }
        }
        for (addr, pk) in &self.fingerprints {
            out.push_str(&format!(
                "fingerprint {} {}\n",
                crypto::hex_encode(addr.as_bytes()),
                crypto::hex_encode(pk)
            ));
        }
        for ((addr, name), tok) in &self.tokens {
            out.push_str(&format!(
                "token {} {} {}\n",
                crypto::hex_encode(addr.as_bytes()),
                crypto::hex_encode(name.as_bytes()),
                tok
            ));
        }
        let tmp = path.with_extension("dat.tmp");
        std::fs::write(&tmp, out).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            e.to_string()
        })
    }

    pub fn record_server(&mut self, address: &str, name: &str, motd: &str, players: u16, max_players: u8) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let entry = SavedServer {
            address: address.to_string(),
            name: name.to_string(),
            motd: motd.chars().take(MAX_MOTD_LEN).collect(),
            players,
            max_players,
            last_played: now,
        };
        self.servers.retain(|s| s.address != address);
        self.servers.insert(0, entry);
        self.servers.truncate(12);
    }

    pub fn fingerprint_for(&self, address: &str) -> Option<[u8; 32]> {
        self.fingerprints.get(address).copied()
    }
    pub fn set_fingerprint(&mut self, address: &str, pk: [u8; 32]) {
        self.fingerprints.insert(address.to_string(), pk);
    }
    pub fn token_for(&self, address: &str, name: &str) -> Option<String> {
        self.tokens.get(&(address.to_string(), name.to_string())).cloned()
    }
    pub fn set_token(&mut self, address: &str, name: &str, token: &str) {
        self.tokens.insert((address.to_string(), name.to_string()), token.to_string());
    }
}

pub fn default_client_data_path() -> PathBuf {
    if let Ok(p) = std::env::var("MINERUST_CLIENT_DATA") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    PathBuf::from(".minerust_client.dat")
}

// ---------------------------------------------------------------------------
// Configuración del servidor (`server.properties`)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct ServerSettings {
    pub bind: String,
    pub port: u16,
    pub seed: Option<u32>,
    pub max_players: usize,
    pub save_path: Option<String>,
    pub motd: String,
    pub whitelist: bool,
    pub enforce_whitelist: bool,
    pub spawn_protection: u8,
    pub pvp: bool,
    pub difficulty: u8,
    pub gamemode: u8,
    pub backup_count: u8,
    pub lan_announce: bool,
    /// Límite del watchdog para un tick del servidor en ms (0 = desactivado).
    pub max_tick_time_ms: u32,
}

impl Default for ServerSettings {
    fn default() -> Self {
        ServerSettings {
            bind: "0.0.0.0".to_string(),
            port: DEFAULT_PORT,
            seed: None,
            max_players: MAX_PLAYERS,
            save_path: Some("servidor.mcworld".to_string()),
            motd: "MineRust servidor básico".to_string(),
            whitelist: false,
            enforce_whitelist: true,
            spawn_protection: DEFAULT_SPAWN_PROTECTION,
            pvp: true,
            difficulty: 2,
            gamemode: 0,
            backup_count: 3,
            lan_announce: false,
            max_tick_time_ms: 60_000,
        }
    }
}

impl ServerSettings {
    pub fn from_properties(text: &str) -> Self {
        let mut s = ServerSettings::default();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let k = k.trim();
            let v = v.trim();
            let b = |v: &str| matches!(v.to_ascii_lowercase().as_str(), "true" | "yes" | "on" | "1");
            match k {
                "server-ip" => s.bind = if v.is_empty() { "0.0.0.0".into() } else { v.into() },
                "server-port" => {
                    if let Ok(p) = v.parse::<u16>() {
                        if p > 0 {
                            s.port = p;
                        }
                    }
                }
                "max-players" => {
                    if let Ok(n) = v.parse::<usize>() {
                        s.max_players = n.clamp(1, MAX_PLAYERS);
                    }
                }
                "motd" => s.motd = v.chars().take(MAX_MOTD_LEN).collect(),
                "level-name" => {
                    if !v.is_empty() {
                        s.save_path = Some(v.to_string());
                    }
                }
                "level-seed" => {
                    if !v.is_empty() {
                        s.seed = v.parse::<u32>().ok();
                    }
                }
                "white-list" => s.whitelist = b(v),
                "enforce-whitelist" => s.enforce_whitelist = b(v),
                "spawn-protection" => {
                    if let Ok(n) = v.parse::<u16>() {
                        s.spawn_protection = n.min(128) as u8;
                    }
                }
                "pvp" => s.pvp = b(v),
                "difficulty" => {
                    if let Some(d) = parse_difficulty(v) {
                        s.difficulty = d;
                    }
                }
                "gamemode" => s.gamemode = if matches!(v.to_ascii_lowercase().as_str(), "creative" | "1" | "c") { 1 } else { 0 },
                "backup-count" => {
                    if let Ok(n) = v.parse::<u8>() {
                        s.backup_count = n.min(10);
                    }
                }
                "lan-announce" => s.lan_announce = b(v),
                "max-tick-time" => {
                    if let Ok(n) = v.parse::<i64>() {
                        s.max_tick_time_ms = if n <= 0 {
                            0
                        } else {
                            n.min(3_600_000) as u32
                        };
                    }
                }
                _ => {}
            }
        }
        s
    }

    pub fn to_properties(&self) -> String {
        let diff = match self.difficulty {
            0 => "peaceful",
            1 => "easy",
            3 => "hard",
            _ => "normal",
        };
        let gm = if self.gamemode == 1 { "creative" } else { "survival" };
        format!(
            "# MineRust server.properties\n\
             server-ip={}\n\
             server-port={}\n\
             max-players={}\n\
             motd={}\n\
             level-name={}\n\
             level-seed={}\n\
             white-list={}\n\
             enforce-whitelist={}\n\
             spawn-protection={}\n\
             pvp={}\n\
             difficulty={}\n\
             gamemode={}\n\
             backup-count={}\n\
             lan-announce={}\n\
             max-tick-time={}\n",
            self.bind,
            self.port,
            self.max_players,
            self.motd,
            self.save_path.as_deref().unwrap_or(""),
            self.seed.map(|s| s.to_string()).unwrap_or_default(),
            self.whitelist,
            self.enforce_whitelist,
            self.spawn_protection,
            self.pvp,
            diff,
            gm,
            self.backup_count,
            self.lan_announce,
            self.max_tick_time_ms
        )
    }

    pub fn load_file(path: &Path) -> Result<Option<Self>, String> {
        match std::fs::read_to_string(path) {
            Ok(t) => Ok(Some(Self::from_properties(&t))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("no se pudo leer '{}': {}", path.display(), e)),
        }
    }
}

fn parse_difficulty(v: &str) -> Option<u8> {
    match v.trim().to_ascii_lowercase().as_str() {
        "peaceful" | "pacifico" | "pacífico" | "p" | "0" => Some(0),
        "easy" | "facil" | "fácil" | "e" | "1" => Some(1),
        "normal" | "n" | "2" => Some(2),
        "hard" | "dificil" | "difícil" | "d" | "3" => Some(3),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Utilidades de nombre/dirección/invitación/LAN
// ---------------------------------------------------------------------------

pub fn player_color(id: u32) -> [u8; 3] {
    let mut h = id.wrapping_mul(0x9E37_79B1) ^ 0xA53C_9E17;
    h ^= h >> 15;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    let r = 90 + (h & 0xFF) as u8 % 130;
    let g = 90 + ((h >> 8) & 0xFF) as u8 % 130;
    let b = 90 + ((h >> 16) & 0xFF) as u8 % 130;
    [r, g, b]
}

pub fn default_player_name() -> String {
    let raw = std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "Jugador".to_string());
    sanitize_name(&raw)
}

pub fn sanitize_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(MAX_NAME_LEN)
        .collect();
    if cleaned.is_empty() {
        "Jugador".to_string()
    } else {
        cleaned
    }
}

pub fn normalize_address(raw: &str) -> Result<String, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("dirección vacía".to_string());
    }
    if s.contains(':') {
        if s.starts_with('[') && s.ends_with(']') {
            return Ok(format!("{}:{}", s, DEFAULT_PORT));
        }
        Ok(s.to_string())
    } else {
        Ok(format!("{}:{}", s, DEFAULT_PORT))
    }
}

/// Enlace de invitación compacto (`minerust://IP:puerto`).
pub fn format_invite(address: &str) -> String {
    format!("minerust://{}", address.trim())
}

/// Extrae la dirección de un enlace `minerust://` (o devuelve `None` si no
/// tiene ese esquema).
pub fn parse_invite(raw: &str) -> Option<String> {
    let s = raw.trim();
    for prefix in ["minerust://", "minerust:"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            let rest = rest.trim().trim_end_matches('/').trim();
            if !rest.is_empty() {
                return Some(rest.to_string());
            }
        }
    }
    None
}

/// Mejor IP LAN local del equipo para mostrar la invitación (conectando un UDP
/// socket sin enviar paquetes). `None` si no hay red.
pub fn local_lan_ip() -> Option<Ipv4Addr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    match sock.local_addr().ok()?.ip() {
        IpAddr::V4(v4) if !v4.is_loopback() => Some(v4),
        _ => None,
    }
}

/// Anuncio LAN (multicast 224.0.2.60:4445) parseable por clientes.
pub fn format_lan_announce(port: u16, motd: &str, players: u16, max_players: u8) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"MINERUST_LAN_V1\n");
    out.extend_from_slice(format!("{}\n{}\n{}\n{}\n", port, motd, players, max_players).as_bytes());
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanServer {
    pub address: String,
    pub motd: String,
    pub players: u16,
    pub max_players: u8,
}

pub fn parse_lan_announce(data: &[u8], from: Ipv4Addr) -> Option<LanServer> {
    let text = std::str::from_utf8(data).ok()?;
    let mut lines = text.lines();
    if lines.next()? != "MINERUST_LAN_V1" {
        return None;
    }
    let port: u16 = lines.next()?.trim().parse().ok()?;
    if port == 0 {
        return None;
    }
    let motd = lines.next()?.to_string();
    let players: u16 = lines.next()?.trim().parse().ok()?;
    let max_players: u8 = lines.next()?.trim().parse().ok()?;
    Some(LanServer {
        address: format!("{}:{}", from, port),
        motd: motd.chars().take(MAX_MOTD_LEN).collect(),
        players,
        max_players,
    })
}

struct LanInner {
    servers: HashMap<String, LanServer>,
}

/// Escucha anuncios LAN multicast en segundo plano.
pub struct LanScanner {
    inner: Arc<Mutex<LanInner>>,
    stop: Arc<AtomicBool>,
}

impl LanScanner {
    pub fn start() -> Self {
        let inner = Arc::new(Mutex::new(LanInner { servers: HashMap::new() }));
        let stop = Arc::new(AtomicBool::new(false));
        let inner_bg = inner.clone();
        let stop_bg = stop.clone();
        thread::spawn(move || {
            let Ok(sock) = UdpSocket::bind("0.0.0.0:4445") else {
                return;
            };
            let _ = sock.join_multicast_v4(&Ipv4Addr::new(224, 0, 2, 60), &Ipv4Addr::UNSPECIFIED);
            let _ = sock.set_read_timeout(Some(Duration::from_millis(200)));
            let mut buf = [0u8; 512];
            while !stop_bg.load(Ordering::Relaxed) {
                match sock.recv_from(&mut buf) {
                    Ok((n, src)) => {
                        if let IpAddr::V4(v4) = src.ip() {
                            if let Some(s) = parse_lan_announce(&buf[..n], v4) {
                                if let Ok(mut g) = inner_bg.lock() {
                                    g.servers.insert(s.address.clone(), s);
                                }
                            }
                        }
                    }
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            || e.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(_) => {
                        if stop_bg.load(Ordering::Relaxed) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(250));
                    }
                }
            }
        });
        LanScanner { inner, stop }
    }

    pub fn servers(&self) -> Vec<LanServer> {
        let mut v: Vec<LanServer> = self
            .inner
            .lock()
            .map(|g| g.servers.values().cloned().collect())
            .unwrap_or_default();
        v.sort_by(|a, b| a.address.cmp(&b.address));
        v
    }
}

impl Drop for LanScanner {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

// ---------------------------------------------------------------------------
// Codificación binaria
// ---------------------------------------------------------------------------

fn push_str(buf: &mut Vec<u8>, s: &str) {
    let mut bytes = Vec::with_capacity(s.len().min(255));
    for c in s.chars() {
        let l = c.len_utf8();
        if bytes.len() + l > 255 {
            break;
        }
        let mut tmp = [0u8; 4];
        bytes.extend_from_slice(c.encode_utf8(&mut tmp).as_bytes());
    }
    buf.push(bytes.len() as u8);
    buf.extend_from_slice(&bytes);
}

struct Cursor<'a> {
    b: &'a [u8],
    o: usize,
}

impl<'a> Cursor<'a> {
    fn new(b: &'a [u8]) -> Self {
        Cursor { b, o: 0 }
    }
    fn u8(&mut self) -> Option<u8> {
        let v = *self.b.get(self.o)?;
        self.o += 1;
        Some(v)
    }
    fn u16(&mut self) -> Option<u16> {
        let v = u16::from_le_bytes(self.b.get(self.o..self.o + 2)?.try_into().ok()?);
        self.o += 2;
        Some(v)
    }
    fn u32(&mut self) -> Option<u32> {
        let v = u32::from_le_bytes(self.b.get(self.o..self.o + 4)?.try_into().ok()?);
        self.o += 4;
        Some(v)
    }
    fn i32(&mut self) -> Option<i32> {
        Some(self.u32()? as i32)
    }
    fn u64(&mut self) -> Option<u64> {
        let v = u64::from_le_bytes(self.b.get(self.o..self.o + 8)?.try_into().ok()?);
        self.o += 8;
        Some(v)
    }
    fn f32(&mut self) -> Option<f32> {
        Some(f32::from_bits(self.u32()?))
    }
    fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.o..self.o + n)?;
        self.o += n;
        Some(s)
    }
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        let mut out = [0u8; N];
        out.copy_from_slice(self.bytes(N)?);
        Some(out)
    }
    fn string(&mut self) -> Option<String> {
        let n = self.u8()? as usize;
        let s = std::str::from_utf8(self.bytes(n)?).ok()?.to_string();
        Some(s)
    }
    fn varint(&mut self) -> Option<u32> {
        let mut out = 0u32;
        let mut shift = 0u32;
        loop {
            let b = self.u8()?;
            out |= ((b & 0x7f) as u32).checked_shl(shift)?;
            if b & 0x80 == 0 {
                return Some(out);
            }
            shift += 7;
            if shift > 28 {
                return None;
            }
        }
    }
    fn done(&self) -> bool {
        self.o == self.b.len()
    }
}

fn push_varint(buf: &mut Vec<u8>, mut v: u32) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        buf.push(b);
        if v == 0 {
            break;
        }
    }
}

fn zigzag(v: i32) -> u32 {
    ((v << 1) ^ (v >> 31)) as u32
}
fn unzigzag(v: u32) -> i32 {
    ((v >> 1) as i32) ^ -((v & 1) as i32)
}

fn frame(msg_type: u8, payload: &[u8]) -> Vec<u8> {
    let len = 1 + payload.len();
    let mut out = Vec::with_capacity(2 + len);
    out.extend_from_slice(&(len as u16).to_le_bytes());
    out.push(msg_type);
    out.extend_from_slice(payload);
    out
}

fn push_edit(buf: &mut Vec<u8>, e: &BlockEdit) {
    buf.extend_from_slice(&e.x.to_le_bytes());
    buf.push(e.y.clamp(0, 255) as u8);
    buf.extend_from_slice(&e.z.to_le_bytes());
    buf.push(e.dim.min(2));
    buf.push(e.block);
    buf.push(e.variant);
}

fn parse_edit(cur: &mut Cursor) -> Option<BlockEdit> {
    let x = cur.i32()?;
    let y = cur.u8()? as i32;
    let z = cur.i32()?;
    let dim = cur.u8()?.min(2);
    let block = cur.u8()?;
    let variant = cur.u8()?;
    Some(BlockEdit { x, y, z, block, variant, dim })
}

fn encode_edits(edits: &[BlockEdit]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(2 + edits.len() * 6);
    buf.extend_from_slice(&(edits.len().min(u16::MAX as usize) as u16).to_le_bytes());
    let mut prev = BlockEdit { x: 0, y: 0, z: 0, block: 0, variant: 0, dim: 0 };
    for e in edits.iter().take(u16::MAX as usize) {
        push_varint(&mut buf, zigzag(e.x - prev.x));
        push_varint(&mut buf, zigzag(e.y - prev.y));
        push_varint(&mut buf, zigzag(e.z - prev.z));
        push_varint(&mut buf, (e.dim - prev.dim) as u32);
        buf.push(e.block);
        buf.push(e.variant);
        prev = *e;
    }
    buf
}

fn decode_edits(cur: &mut Cursor) -> Option<Vec<BlockEdit>> {
    let n = cur.u16()? as usize;
    let mut out = Vec::with_capacity(n.min(2048));
    let mut prev = BlockEdit { x: 0, y: 0, z: 0, block: 0, variant: 0, dim: 0 };
    for _ in 0..n {
        let x = prev.x.checked_add(unzigzag(cur.varint()?))?;
        let y = prev.y.checked_add(unzigzag(cur.varint()?))?;
        let z = prev.z.checked_add(unzigzag(cur.varint()?))?;
        let dim = prev.dim.checked_add(cur.varint()? as u8)?;
        if dim > 2 {
            return None;
        }
        let block = cur.u8()?;
        let variant = cur.u8()?;
        let e = BlockEdit { x, y, z, block, variant, dim };
        out.push(e);
        prev = e;
    }
    Some(out)
}

fn push_state(buf: &mut Vec<u8>, s: &PlayerNetState) {
    buf.extend_from_slice(&s.x.to_le_bytes());
    buf.extend_from_slice(&s.y.to_le_bytes());
    buf.extend_from_slice(&s.z.to_le_bytes());
    buf.extend_from_slice(&s.yaw.to_le_bytes());
    buf.extend_from_slice(&s.pitch.to_le_bytes());
    buf.push(s.flags);
    buf.push(s.dim);
}

fn read_state(cur: &mut Cursor) -> Option<PlayerNetState> {
    let x = cur.f32()?;
    let y = cur.f32()?;
    let z = cur.f32()?;
    let yaw = cur.f32()?;
    let pitch = cur.f32()?;
    let flags = cur.u8()?;
    let dim = cur.u8()?;
    Some(PlayerNetState { x, y, z, yaw, pitch, flags, dim }.sanitized())
}

fn push_profile(buf: &mut Vec<u8>, p: &NetPlayerProfile) {
    buf.extend_from_slice(&p.x.to_le_bytes());
    buf.extend_from_slice(&p.y.to_le_bytes());
    buf.extend_from_slice(&p.z.to_le_bytes());
    buf.extend_from_slice(&p.health.to_le_bytes());
    buf.extend_from_slice(&p.hunger.to_le_bytes());
    buf.extend_from_slice(&p.saturation.to_le_bytes());
    buf.extend_from_slice(&p.exhaustion.to_le_bytes());
    buf.extend_from_slice(&p.xp.to_le_bytes());
    buf.push(p.mode);
    buf.push(p.dim);
    buf.extend_from_slice(&p.spawn[0].to_le_bytes());
    buf.extend_from_slice(&p.spawn[1].to_le_bytes());
    buf.extend_from_slice(&p.spawn[2].to_le_bytes());
    buf.extend_from_slice(&p.achievements.to_le_bytes());
    buf.push(p.dead as u8);
}

fn read_profile(cur: &mut Cursor) -> Option<NetPlayerProfile> {
    let x = cur.f32()?;
    let y = cur.f32()?;
    let z = cur.f32()?;
    let health = cur.i32()?;
    let hunger = cur.i32()?;
    let saturation = cur.f32()?;
    let exhaustion = cur.f32()?;
    let xp = cur.u32()?;
    let mode = cur.u8()?;
    let dim = cur.u8()?;
    let sx = cur.f32()?;
    let sy = cur.f32()?;
    let sz = cur.f32()?;
    let achievements = cur.u32()?;
    let dead = cur.u8()? != 0;
    Some(
        NetPlayerProfile {
            x,
            y,
            z,
            health,
            hunger,
            saturation,
            exhaustion,
            xp,
            mode,
            dim,
            spawn: [sx, sy, sz],
            achievements,
            dead,
        }
        .sanitized(),
    )
}

fn push_world_state(buf: &mut Vec<u8>, w: &ServerWorldState) {
    buf.extend_from_slice(&w.time.to_le_bytes());
    buf.push(w.weather_kind.min(2));
    buf.push(w.difficulty.min(3));
    buf.push(w.pvp as u8);
    buf.push(w.spawn_protection);
}

fn read_world_state(cur: &mut Cursor) -> Option<ServerWorldState> {
    let time = cur.u32()?;
    let weather_kind = cur.u8()?.min(2);
    let difficulty = cur.u8()?.min(3);
    let pvp = cur.u8()? != 0;
    let spawn_protection = cur.u8()?;
    Some(ServerWorldState { time, weather_kind, difficulty, pvp, spawn_protection })
}

fn push_net_slot(buf: &mut Vec<u8>, s: NetSlot) {
    buf.extend_from_slice(&s.item.to_le_bytes());
    buf.push(s.count);
    buf.extend_from_slice(&s.dur.to_le_bytes());
    buf.extend_from_slice(&s.ench.to_le_bytes());
}

fn read_net_slot(cur: &mut Cursor) -> Option<NetSlot> {
    let item = cur.u16()?;
    let count = cur.u8()?;
    let dur = cur.u16()?;
    let ench = cur.u64()?;
    Some(NetSlot { item, count, dur, ench }.sanitized())
}

fn push_net_inventory(buf: &mut Vec<u8>, inv: &NetInventory) {
    let inv = inv.sanitized();
    for s in inv.slots.iter().copied() {
        push_net_slot(buf, s);
    }
    push_net_slot(buf, inv.cursor);
    for s in inv.armor.iter().copied() {
        push_net_slot(buf, s);
    }
}

fn read_net_inventory(cur: &mut Cursor) -> Option<NetInventory> {
    let mut inv = NetInventory::empty();
    for slot in inv.slots.iter_mut() {
        *slot = read_net_slot(cur)?;
    }
    inv.cursor = read_net_slot(cur)?;
    for slot in inv.armor.iter_mut() {
        *slot = read_net_slot(cur)?;
    }
    Some(inv.sanitized())
}

fn push_container(buf: &mut Vec<u8>, c: &NetContainer) {
    let c = c.sanitized();
    let kind = match &c {
        NetContainer::Chest { .. } => 0u8,
        NetContainer::Furnace { .. } => 1,
        NetContainer::Brewing { .. } => 2,
        NetContainer::Jukebox { .. } => 3,
    };
    buf.push(kind);
    let (x, y, z) = c.pos();
    buf.extend_from_slice(&x.to_le_bytes());
    buf.extend_from_slice(&y.to_le_bytes());
    buf.extend_from_slice(&z.to_le_bytes());
    match c {
        NetContainer::Chest { slots, .. } => {
            for sl in slots {
                push_net_slot(buf, sl);
            }
        }
        NetContainer::Furnace { slots, burn, burn_max, cook, cook_item, .. } => {
            for sl in slots {
                push_net_slot(buf, sl);
            }
            buf.extend_from_slice(&burn.to_le_bytes());
            buf.extend_from_slice(&burn_max.to_le_bytes());
            buf.extend_from_slice(&cook.to_le_bytes());
            buf.extend_from_slice(&cook_item.to_le_bytes());
        }
        NetContainer::Brewing { ingredient, bottles, progress, .. } => {
            push_net_slot(buf, ingredient);
            for sl in bottles {
                push_net_slot(buf, sl);
            }
            buf.extend_from_slice(&progress.to_le_bytes());
        }
        NetContainer::Jukebox { disc, playing, elapsed, .. } => {
            buf.extend_from_slice(&disc.to_le_bytes());
            buf.push(playing as u8);
            buf.extend_from_slice(&elapsed.to_le_bytes());
        }
    }
}

fn read_container(cur: &mut Cursor) -> Option<NetContainer> {
    let kind = cur.u8()?;
    let x = cur.i32()?;
    let y = cur.i32()?;
    let z = cur.i32()?;
    let out = match kind {
        0 => {
            let mut slots = [NetSlot::EMPTY; CHEST_SLOTS_NET];
            for sl in slots.iter_mut() {
                *sl = read_net_slot(cur)?;
            }
            NetContainer::Chest { x, y, z, slots }
        }
        1 => {
            let mut slots = [NetSlot::EMPTY; 3];
            for sl in slots.iter_mut() {
                *sl = read_net_slot(cur)?;
            }
            let burn = cur.u32()?;
            let burn_max = cur.u32()?;
            let cook = cur.u32()?;
            let cook_item = cur.u16()?;
            NetContainer::Furnace { x, y, z, slots, burn, burn_max, cook, cook_item }
        }
        2 => {
            let ingredient = read_net_slot(cur)?;
            let mut bottles = [NetSlot::EMPTY; 3];
            for sl in bottles.iter_mut() {
                *sl = read_net_slot(cur)?;
            }
            let progress = cur.u16()?;
            NetContainer::Brewing { x, y, z, ingredient, bottles, progress }
        }
        3 => {
            let disc = cur.u16()?;
            let playing = cur.u8()? != 0;
            let elapsed = cur.f32()?;
            NetContainer::Jukebox { x, y, z, disc, playing, elapsed }
        }
        _ => return None,
    };
    Some(out.sanitized())
}

fn push_drop_body(buf: &mut Vec<u8>, d: &NetDrop) {
    let d = d.sanitized();
    buf.extend_from_slice(&d.x.to_le_bytes());
    buf.extend_from_slice(&d.y.to_le_bytes());
    buf.extend_from_slice(&d.z.to_le_bytes());
    buf.push(d.dim);
    buf.extend_from_slice(&d.item.to_le_bytes());
    buf.push(d.count);
    buf.extend_from_slice(&d.dur.to_le_bytes());
    buf.extend_from_slice(&d.ench.to_le_bytes());
    buf.extend_from_slice(&d.age.to_le_bytes());
    buf.extend_from_slice(&d.pickup_delay.to_le_bytes());
}

fn read_drop_body(cur: &mut Cursor) -> Option<NetDrop> {
    let x = cur.f32()?;
    let y = cur.f32()?;
    let z = cur.f32()?;
    let dim = cur.u8()?;
    let item = cur.u16()?;
    let count = cur.u8()?;
    let dur = cur.u16()?;
    let ench = cur.u64()?;
    let age = cur.f32()?;
    let pickup_delay = cur.f32()?;
    Some(NetDrop { id: 0, x, y, z, dim, item, count, dur, ench, age, pickup_delay }.sanitized())
}

fn push_net_drop(buf: &mut Vec<u8>, d: &NetDrop) {
    buf.extend_from_slice(&d.id.to_le_bytes());
    push_drop_body(buf, d);
}

fn read_net_drop(cur: &mut Cursor) -> Option<NetDrop> {
    let id = cur.u32()?;
    let mut d = read_drop_body(cur)?;
    d.id = id;
    Some(d)
}

// ---------------------------------------------------------------------------
// Instantáneas de entidades (anfitrión autoritativo -> invitados)
// ---------------------------------------------------------------------------

pub const MOB_KIND_COUNT: u8 = 17;
pub const MAX_NET_MOBS: usize = 256;
pub const MAX_NET_XP_ORBS: usize = 256;
pub const MAX_NET_PROJECTILES: usize = 128;
pub const NET_MOB_FLAG_BABY: u8 = 1 << 0;
pub const NET_MOB_FLAG_ON_GROUND: u8 = 1 << 1;
pub const NET_MOB_FLAG_BURNING: u8 = 1 << 2;
pub const NET_MOB_FLAG_SHEARED: u8 = 1 << 3;
pub const NET_MOB_FLAG_SADDLED: u8 = 1 << 4;
pub const NET_MOB_FLAG_CHARGED: u8 = 1 << 5;

fn net_fix(v: f32, lo: f32, hi: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        0.0
    }
}

/// Estado mínimo de un mob replicado para render e interacción en invitados.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetMobState {
    pub id: u32,
    pub kind: u8,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub px: f32,
    pub py: f32,
    pub pz: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    pub yaw: f32,
    pub prev_yaw: f32,
    pub hurt_anim: u16,
    pub hurt_dx: f32,
    pub hurt_dz: f32,
    pub health: i32,
    pub age: u32,
    pub fuse: i16,
    pub color: u8,
    pub size: u8,
    pub love: u16,
    pub flags: u8,
}

impl NetMobState {
    pub fn sanitized(&self) -> Self {
        NetMobState {
            id: self.id,
            kind: self.kind.min(MOB_KIND_COUNT - 1),
            x: net_fix(self.x, -1_000_000.0, 1_000_000.0),
            y: net_fix(self.y, -1024.0, 1024.0),
            z: net_fix(self.z, -1_000_000.0, 1_000_000.0),
            px: net_fix(self.px, -1_000_000.0, 1_000_000.0),
            py: net_fix(self.py, -1024.0, 1024.0),
            pz: net_fix(self.pz, -1_000_000.0, 1_000_000.0),
            vx: net_fix(self.vx, -1000.0, 1000.0),
            vy: net_fix(self.vy, -1000.0, 1000.0),
            vz: net_fix(self.vz, -1000.0, 1000.0),
            yaw: net_fix(self.yaw, -1000.0, 1000.0),
            prev_yaw: net_fix(self.prev_yaw, -1000.0, 1000.0),
            hurt_anim: self.hurt_anim.min(1000),
            hurt_dx: net_fix(self.hurt_dx, -1.0, 1.0),
            hurt_dz: net_fix(self.hurt_dz, -1.0, 1.0),
            health: self.health.clamp(-1, 20_000),
            age: self.age.min(10_000_000),
            fuse: self.fuse.clamp(-1, 1000),
            color: self.color & 15,
            size: self.size.min(3),
            love: self.love.min(20_000),
            flags: self.flags,
        }
    }
    pub fn valid(&self) -> bool {
        self.id != 0 && self.kind < MOB_KIND_COUNT
    }
}

/// Orbe de experiencia replicado (id estable asignado por el anfitrión).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetXpOrbState {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub value: u32,
    pub dim: u8,
}

impl NetXpOrbState {
    pub fn sanitized(&self) -> Self {
        NetXpOrbState {
            id: self.id,
            x: net_fix(self.x, -1_000_000.0, 1_000_000.0),
            y: net_fix(self.y, -1024.0, 1024.0),
            z: net_fix(self.z, -1_000_000.0, 1_000_000.0),
            value: self.value.min(1_000_000),
            dim: self.dim.min(2),
        }
    }
    pub fn valid(&self) -> bool {
        self.id != 0 && self.value > 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetPoint3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl NetPoint3 {
    pub fn sanitized(&self) -> Self {
        NetPoint3 {
            x: net_fix(self.x, -1_000_000.0, 1_000_000.0),
            y: net_fix(self.y, -1024.0, 1024.0),
            z: net_fix(self.z, -1_000_000.0, 1_000_000.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetFireballState {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub kind: u8,
    pub deflected: bool,
}

impl NetFireballState {
    pub fn sanitized(&self) -> Self {
        NetFireballState {
            x: net_fix(self.x, -1_000_000.0, 1_000_000.0),
            y: net_fix(self.y, -1024.0, 1024.0),
            z: net_fix(self.z, -1_000_000.0, 1_000_000.0),
            kind: self.kind.min(1),
            deflected: self.deflected,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetSplashState {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub item: u16,
}

impl NetSplashState {
    pub fn sanitized(&self) -> Self {
        NetSplashState {
            x: net_fix(self.x, -1_000_000.0, 1_000_000.0),
            y: net_fix(self.y, -1024.0, 1024.0),
            z: net_fix(self.z, -1_000_000.0, 1_000_000.0),
            item: self.item.min(MAX_NET_ITEM_ID),
        }
    }
}

/// Conjunto completo de entidades de la dimensión activa del anfitrión.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetMobSnapshot {
    pub dim: u8,
    pub ticks: u64,
    pub mobs: Vec<NetMobState>,
    pub xp: Vec<NetXpOrbState>,
    pub arrows: Vec<NetPoint3>,
    pub fireballs: Vec<NetFireballState>,
    pub pearls: Vec<NetPoint3>,
    pub eyes: Vec<NetPoint3>,
    pub splashes: Vec<NetSplashState>,
    pub snowballs: Vec<NetPoint3>,
}

impl NetMobSnapshot {
    pub fn sanitized(&self) -> Self {
        let mut mobs: Vec<NetMobState> = self
            .mobs
            .iter()
            .map(|m| m.sanitized())
            .filter(|m| m.valid())
            .take(MAX_NET_MOBS)
            .collect();
        // IDs únicos (el último visto gana).
        let mut seen = std::collections::HashSet::new();
        mobs.retain(|m| seen.insert(m.id));
        let xp: Vec<NetXpOrbState> = self
            .xp
            .iter()
            .map(|o| o.sanitized())
            .filter(|o| o.valid())
            .take(MAX_NET_XP_ORBS)
            .collect();
        let pts = |v: &Vec<NetPoint3>| -> Vec<NetPoint3> {
            v.iter().map(|p| p.sanitized()).take(MAX_NET_PROJECTILES).collect()
        };
        let fbs: Vec<NetFireballState> = self
            .fireballs
            .iter()
            .map(|f| f.sanitized())
            .take(MAX_NET_PROJECTILES)
            .collect();
        let spl: Vec<NetSplashState> = self
            .splashes
            .iter()
            .map(|f| f.sanitized())
            .take(MAX_NET_PROJECTILES)
            .collect();
        NetMobSnapshot {
            dim: self.dim.min(2),
            ticks: self.ticks,
            mobs,
            xp,
            arrows: pts(&self.arrows),
            fireballs: fbs,
            pearls: pts(&self.pearls),
            eyes: pts(&self.eyes),
            splashes: spl,
            snowballs: pts(&self.snowballs),
        }
    }
    pub fn valid(&self) -> bool {
        self.dim <= 2
            && self.mobs.len() <= MAX_NET_MOBS
            && self.xp.len() <= MAX_NET_XP_ORBS
            && self.arrows.len() <= MAX_NET_PROJECTILES
            && self.fireballs.len() <= MAX_NET_PROJECTILES
            && self.pearls.len() <= MAX_NET_PROJECTILES
            && self.eyes.len() <= MAX_NET_PROJECTILES
            && self.splashes.len() <= MAX_NET_PROJECTILES
            && self.snowballs.len() <= MAX_NET_PROJECTILES
            && self.mobs.iter().all(|m| m.valid())
            && self.xp.iter().all(|o| o.valid())
    }
}

pub const MOB_ACTION_ATTACK: u8 = 1;
pub const MOB_ACTION_DEFLECT_FIREBALL: u8 = 2;
pub const MOB_ACTION_FEED: u8 = 3;
pub const MOB_ACTION_SHEAR: u8 = 4;
pub const MOB_ACTION_PAINT: u8 = 5;
pub const MOB_ACTION_SADDLE: u8 = 6;
pub const MOB_ACTION_PEARL: u8 = 7;
pub const MOB_ACTION_EYE: u8 = 8;
pub const MOB_ACTION_SPLASH: u8 = 9;
pub const MOB_ACTION_SNOWBALL: u8 = 10;
pub const MOB_ACTION_ARROW: u8 = 11;
pub const MOB_ACTION_XP_PICKUP: u8 = 12;
pub const MOB_ACTION_XP_SPAWN: u8 = 13;

/// Intención de un invitado que el anfitrión autoritativo aplica sobre su
/// simulación de mobs y entidades.
#[derive(Clone, Debug, PartialEq)]
pub enum NetMobAction {
    Attack {
        id: u32,
        damage: u16,
        kb: [f32; 3],
        looting: u8,
        fire_aspect: u8,
    },
    DeflectFireball(u16),
    Feed(u32),
    Shear(u32),
    Paint { id: u32, item: u16 },
    Saddle(u32),
    Pearl { from: [f32; 3], dir: [f32; 3] },
    Eye { from: [f32; 3], dir: [f32; 3] },
    Splash { from: [f32; 3], dir: [f32; 3], item: u16 },
    Snowball { from: [f32; 3], dir: [f32; 3] },
    Arrow { from: [f32; 3], dir: [f32; 3], ratio: f32 },
    XpPickup { id: u32, x: f32, y: f32, z: f32 },
    /// Orbes soltados al morir un invitado (el anfitrión los crea con ids).
    XpSpawn { x: f32, y: f32, z: f32, total: u32, dim: u8 },
}

fn push_f32_3(buf: &mut Vec<u8>, v: [f32; 3]) {
    for c in v {
        buf.extend_from_slice(&net_fix(c, -1_000_000.0, 1_000_000.0).to_le_bytes());
    }
}

fn read_f32_3(cur: &mut Cursor) -> Option<[f32; 3]> {
    Some([
        net_fix(cur.f32()?, -1_000_000.0, 1_000_000.0),
        net_fix(cur.f32()?, -1_000_000.0, 1_000_000.0),
        net_fix(cur.f32()?, -1_000_000.0, 1_000_000.0),
    ])
}

pub fn encode_mob_action(a: &NetMobAction) -> Vec<u8> {
    let mut b = Vec::with_capacity(32);
    match a {
        NetMobAction::Attack { id, damage, kb, looting, fire_aspect } => {
            b.push(MOB_ACTION_ATTACK);
            b.extend_from_slice(&id.to_le_bytes());
            b.extend_from_slice(&(*damage).min(1000).to_le_bytes());
            push_f32_3(&mut b, *kb);
            b.push((*looting).min(3));
            b.push((*fire_aspect).min(2));
        }
        NetMobAction::DeflectFireball(i) => {
            b.push(MOB_ACTION_DEFLECT_FIREBALL);
            b.extend_from_slice(&i.to_le_bytes());
        }
        NetMobAction::Feed(id) => {
            b.push(MOB_ACTION_FEED);
            b.extend_from_slice(&id.to_le_bytes());
        }
        NetMobAction::Shear(id) => {
            b.push(MOB_ACTION_SHEAR);
            b.extend_from_slice(&id.to_le_bytes());
        }
        NetMobAction::Paint { id, item } => {
            b.push(MOB_ACTION_PAINT);
            b.extend_from_slice(&id.to_le_bytes());
            b.extend_from_slice(&(*item).min(MAX_NET_ITEM_ID).to_le_bytes());
        }
        NetMobAction::Saddle(id) => {
            b.push(MOB_ACTION_SADDLE);
            b.extend_from_slice(&id.to_le_bytes());
        }
        NetMobAction::Pearl { from, dir } => {
            b.push(MOB_ACTION_PEARL);
            push_f32_3(&mut b, *from);
            push_f32_3(&mut b, *dir);
        }
        NetMobAction::Eye { from, dir } => {
            b.push(MOB_ACTION_EYE);
            push_f32_3(&mut b, *from);
            push_f32_3(&mut b, *dir);
        }
        NetMobAction::Splash { from, dir, item } => {
            b.push(MOB_ACTION_SPLASH);
            push_f32_3(&mut b, *from);
            push_f32_3(&mut b, *dir);
            b.extend_from_slice(&(*item).min(MAX_NET_ITEM_ID).to_le_bytes());
        }
        NetMobAction::Snowball { from, dir } => {
            b.push(MOB_ACTION_SNOWBALL);
            push_f32_3(&mut b, *from);
            push_f32_3(&mut b, *dir);
        }
        NetMobAction::Arrow { from, dir, ratio } => {
            b.push(MOB_ACTION_ARROW);
            push_f32_3(&mut b, *from);
            push_f32_3(&mut b, *dir);
            b.extend_from_slice(&net_fix(*ratio, 0.0, 1.0).to_le_bytes());
        }
        NetMobAction::XpPickup { id, x, y, z } => {
            b.push(MOB_ACTION_XP_PICKUP);
            b.extend_from_slice(&id.to_le_bytes());
            b.extend_from_slice(&net_fix(*x, -1_000_000.0, 1_000_000.0).to_le_bytes());
            b.extend_from_slice(&net_fix(*y, -1024.0, 1024.0).to_le_bytes());
            b.extend_from_slice(&net_fix(*z, -1_000_000.0, 1_000_000.0).to_le_bytes());
        }
        NetMobAction::XpSpawn { x, y, z, total, dim } => {
            b.push(MOB_ACTION_XP_SPAWN);
            b.extend_from_slice(&net_fix(*x, -1_000_000.0, 1_000_000.0).to_le_bytes());
            b.extend_from_slice(&net_fix(*y, -1024.0, 1024.0).to_le_bytes());
            b.extend_from_slice(&net_fix(*z, -1_000_000.0, 1_000_000.0).to_le_bytes());
            b.extend_from_slice(&(*total).min(1_000_000).to_le_bytes());
            b.push((*dim).min(2));
        }
    }
    b
}

pub fn decode_mob_action(data: &[u8]) -> Option<NetMobAction> {
    if data.is_empty() || data.len() > 128 {
        return None;
    }
    let mut cur = Cursor::new(data);
    let tag = cur.u8()?;
    let out = match tag {
        MOB_ACTION_ATTACK => {
            let id = cur.u32()?;
            let damage = cur.u16()?;
            let kb = read_f32_3(&mut cur)?;
            let looting = cur.u8()?.min(3);
            let fire_aspect = cur.u8()?.min(2);
            NetMobAction::Attack { id, damage, kb, looting, fire_aspect }
        }
        MOB_ACTION_DEFLECT_FIREBALL => NetMobAction::DeflectFireball(cur.u16()?),
        MOB_ACTION_FEED => NetMobAction::Feed(cur.u32()?),
        MOB_ACTION_SHEAR => NetMobAction::Shear(cur.u32()?),
        MOB_ACTION_PAINT => NetMobAction::Paint { id: cur.u32()?, item: cur.u16()?.min(MAX_NET_ITEM_ID) },
        MOB_ACTION_SADDLE => NetMobAction::Saddle(cur.u32()?),
        MOB_ACTION_PEARL => NetMobAction::Pearl { from: read_f32_3(&mut cur)?, dir: read_f32_3(&mut cur)? },
        MOB_ACTION_EYE => NetMobAction::Eye { from: read_f32_3(&mut cur)?, dir: read_f32_3(&mut cur)? },
        MOB_ACTION_SPLASH => NetMobAction::Splash {
            from: read_f32_3(&mut cur)?,
            dir: read_f32_3(&mut cur)?,
            item: cur.u16()?.min(MAX_NET_ITEM_ID),
        },
        MOB_ACTION_SNOWBALL => NetMobAction::Snowball { from: read_f32_3(&mut cur)?, dir: read_f32_3(&mut cur)? },
        MOB_ACTION_ARROW => NetMobAction::Arrow {
            from: read_f32_3(&mut cur)?,
            dir: read_f32_3(&mut cur)?,
            ratio: net_fix(cur.f32()?, 0.0, 1.0),
        },
        MOB_ACTION_XP_PICKUP => NetMobAction::XpPickup {
            id: cur.u32()?,
            x: net_fix(cur.f32()?, -1_000_000.0, 1_000_000.0),
            y: net_fix(cur.f32()?, -1024.0, 1024.0),
            z: net_fix(cur.f32()?, -1_000_000.0, 1_000_000.0),
        },
        MOB_ACTION_XP_SPAWN => NetMobAction::XpSpawn {
            x: net_fix(cur.f32()?, -1_000_000.0, 1_000_000.0),
            y: net_fix(cur.f32()?, -1024.0, 1024.0),
            z: net_fix(cur.f32()?, -1_000_000.0, 1_000_000.0),
            total: cur.u32()?.min(1_000_000),
            dim: cur.u8()?.min(2),
        },
        _ => return None,
    };
    if !cur.done() {
        return None;
    }
    Some(out)
}

pub fn encode_player_attack(a: &NetPlayerAttack) -> Vec<u8> {
    let a = a.sanitized();
    let mut b = Vec::with_capacity(8);
    b.extend_from_slice(&a.target.to_le_bytes());
    b.extend_from_slice(&a.damage.to_le_bytes());
    b.push(a.knockback);
    b.push(a.fire_aspect);
    b
}

pub fn decode_player_attack(data: &[u8]) -> Option<NetPlayerAttack> {
    if data.len() != 8 {
        return None;
    }
    let mut cur = Cursor::new(data);
    let a = NetPlayerAttack {
        target: cur.u32()?,
        damage: cur.u16()?,
        knockback: cur.u8()?,
        fire_aspect: cur.u8()?,
    };
    if !cur.done() {
        return None;
    }
    Some(a.sanitized())
}

pub fn encode_player_hit(h: &NetPlayerHit) -> Vec<u8> {
    let h = h.sanitized();
    let mut b = Vec::with_capacity(20);
    b.extend_from_slice(&h.attacker.to_le_bytes());
    b.extend_from_slice(&h.target.to_le_bytes());
    b.extend_from_slice(&h.damage.to_le_bytes());
    b.extend_from_slice(&h.kx.to_le_bytes());
    b.extend_from_slice(&h.kz.to_le_bytes());
    b.push(h.knockback);
    b.push(h.fire_aspect);
    b
}

pub fn decode_player_hit(data: &[u8]) -> Option<NetPlayerHit> {
    if data.len() != 20 {
        return None;
    }
    let mut cur = Cursor::new(data);
    let h = NetPlayerHit {
        attacker: cur.u32()?,
        target: cur.u32()?,
        damage: cur.u16()?,
        kx: cur.f32()?,
        kz: cur.f32()?,
        knockback: cur.u8()?,
        fire_aspect: cur.u8()?,
    };
    if !cur.done() {
        return None;
    }
    Some(h.sanitized())
}

fn push_net_mob(buf: &mut Vec<u8>, m: &NetMobState) {
    let m = m.sanitized();
    buf.extend_from_slice(&m.id.to_le_bytes());
    buf.push(m.kind);
    for v in [m.x, m.y, m.z, m.px, m.py, m.pz, m.vx, m.vy, m.vz, m.yaw, m.prev_yaw] {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    buf.extend_from_slice(&m.hurt_anim.to_le_bytes());
    buf.extend_from_slice(&m.hurt_dx.to_le_bytes());
    buf.extend_from_slice(&m.hurt_dz.to_le_bytes());
    buf.extend_from_slice(&m.health.to_le_bytes());
    buf.extend_from_slice(&m.age.to_le_bytes());
    buf.extend_from_slice(&m.fuse.to_le_bytes());
    buf.push(m.color);
    buf.push(m.size);
    buf.extend_from_slice(&m.love.to_le_bytes());
    buf.push(m.flags);
}

fn read_net_mob(cur: &mut Cursor) -> Option<NetMobState> {
    let id = cur.u32()?;
    let kind = cur.u8()?;
    let x = cur.f32()?;
    let y = cur.f32()?;
    let z = cur.f32()?;
    let px = cur.f32()?;
    let py = cur.f32()?;
    let pz = cur.f32()?;
    let vx = cur.f32()?;
    let vy = cur.f32()?;
    let vz = cur.f32()?;
    let yaw = cur.f32()?;
    let prev_yaw = cur.f32()?;
    let hurt_anim = cur.u16()?;
    let hurt_dx = cur.f32()?;
    let hurt_dz = cur.f32()?;
    let health = cur.i32()?;
    let age = cur.u32()?;
    let fuse = cur.u16()? as i16;
    let color = cur.u8()?;
    let size = cur.u8()?;
    let love = cur.u16()?;
    let flags = cur.u8()?;
    let m = NetMobState {
        id, kind, x, y, z, px, py, pz, vx, vy, vz, yaw, prev_yaw,
        hurt_anim, hurt_dx, hurt_dz, health, age, fuse, color, size, love, flags,
    }
    .sanitized();
    if m.valid() { Some(m) } else { None }
}

pub fn encode_mob_snapshot(snap: &NetMobSnapshot) -> Vec<u8> {
    let snap = snap.sanitized();
    let mut b = Vec::with_capacity(64 + snap.mobs.len() * 80);
    b.push(1u8);
    b.push(snap.dim);
    b.extend_from_slice(&snap.ticks.to_le_bytes());
    b.extend_from_slice(&(snap.mobs.len() as u16).to_le_bytes());
    for m in &snap.mobs {
        push_net_mob(&mut b, m);
    }
    b.extend_from_slice(&(snap.xp.len() as u16).to_le_bytes());
    for o in &snap.xp {
        let o = o.sanitized();
        b.extend_from_slice(&o.id.to_le_bytes());
        for v in [o.x, o.y, o.z] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&o.value.to_le_bytes());
        b.push(o.dim);
    }
    let push_pts = |b: &mut Vec<u8>, pts: &[NetPoint3]| {
        b.push(pts.len() as u8);
        for p in pts {
            let p = p.sanitized();
            for v in [p.x, p.y, p.z] {
                b.extend_from_slice(&v.to_le_bytes());
            }
        }
    };
    push_pts(&mut b, &snap.arrows);
    b.push(snap.fireballs.len() as u8);
    for f in &snap.fireballs {
        let f = f.sanitized();
        for v in [f.x, f.y, f.z] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.push(f.kind);
        b.push(f.deflected as u8);
    }
    push_pts(&mut b, &snap.pearls);
    push_pts(&mut b, &snap.eyes);
    b.push(snap.splashes.len() as u8);
    for f in &snap.splashes {
        let f = f.sanitized();
        for v in [f.x, f.y, f.z] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&f.item.to_le_bytes());
    }
    push_pts(&mut b, &snap.snowballs);
    b
}

pub fn decode_mob_snapshot(data: &[u8]) -> Option<NetMobSnapshot> {
    if data.len() < 12 || data.len() > 60_000 || data[0] != 1 {
        return None;
    }
    let mut cur = Cursor::new(data);
    let _ver = cur.u8()?;
    let dim = cur.u8()?;
    let ticks = cur.u64()?;
    let n_mobs = cur.u16()? as usize;
    if n_mobs > MAX_NET_MOBS {
        return None;
    }
    let mut mobs = Vec::with_capacity(n_mobs);
    for _ in 0..n_mobs {
        mobs.push(read_net_mob(&mut cur)?);
    }
    let n_xp = cur.u16()? as usize;
    if n_xp > MAX_NET_XP_ORBS {
        return None;
    }
    let mut xp = Vec::with_capacity(n_xp);
    for _ in 0..n_xp {
        let id = cur.u32()?;
        let x = cur.f32()?;
        let y = cur.f32()?;
        let z = cur.f32()?;
        let value = cur.u32()?;
        let odim = cur.u8()?;
        let o = NetXpOrbState { id, x, y, z, value, dim: odim }.sanitized();
        if !o.valid() {
            return None;
        }
        xp.push(o);
    }
    let read_pts = |cur: &mut Cursor| -> Option<Vec<NetPoint3>> {
        let n = cur.u8()? as usize;
        if n > MAX_NET_PROJECTILES {
            return None;
        }
        let mut v = Vec::with_capacity(n);
        for _ in 0..n {
            let p = NetPoint3 { x: cur.f32()?, y: cur.f32()?, z: cur.f32()? }.sanitized();
            v.push(p);
        }
        Some(v)
    };
    let arrows = read_pts(&mut cur)?;
    let n_fb = cur.u8()? as usize;
    if n_fb > MAX_NET_PROJECTILES {
        return None;
    }
    let mut fireballs = Vec::with_capacity(n_fb);
    for _ in 0..n_fb {
        let f = NetFireballState {
            x: cur.f32()?,
            y: cur.f32()?,
            z: cur.f32()?,
            kind: cur.u8()?,
            deflected: cur.u8()? != 0,
        }
        .sanitized();
        fireballs.push(f);
    }
    let pearls = read_pts(&mut cur)?;
    let eyes = read_pts(&mut cur)?;
    let n_spl = cur.u8()? as usize;
    if n_spl > MAX_NET_PROJECTILES {
        return None;
    }
    let mut splashes = Vec::with_capacity(n_spl);
    for _ in 0..n_spl {
        let f = NetSplashState {
            x: cur.f32()?,
            y: cur.f32()?,
            z: cur.f32()?,
            item: cur.u16()?,
        }
        .sanitized();
        splashes.push(f);
    }
    let snowballs = read_pts(&mut cur)?;
    if !cur.done() {
        return None;
    }
    let snap = NetMobSnapshot {
        dim,
        ticks,
        mobs,
        xp,
        arrows,
        fireballs,
        pearls,
        eyes,
        splashes,
        snowballs,
    };
    if snap.valid() { Some(snap) } else { None }
}

// ---------------------------------------------------------------------------
// Canal seguro (X25519 + HKDF-SHA256 + ChaCha20-Poly1305)
// ---------------------------------------------------------------------------

fn make_nonce(ctr: u64) -> [u8; 12] {
    let mut n = [0u8; 12];
    n[4..12].copy_from_slice(&ctr.to_le_bytes());
    n
}

fn derive_session_keys(
    shared: &[u8; 32],
    nonce: &[u8; 16],
    client_pub: &[u8; 32],
    server_pub: &[u8; 32],
) -> ([u8; 32], [u8; 32]) {
    let mut salt = Vec::with_capacity(16 + 32 + 32);
    salt.extend_from_slice(nonce);
    salt.extend_from_slice(client_pub);
    salt.extend_from_slice(server_pub);
    let mut c2s = [0u8; 32];
    let mut s2c = [0u8; 32];
    crypto::hkdf_sha256(shared, &salt, b"MineRust-v3 c2s", &mut c2s);
    crypto::hkdf_sha256(shared, &salt, b"MineRust-v3 s2c", &mut s2c);
    (c2s, s2c)
}

fn encrypt_wire_frame(
    key: &[u8; 32],
    ctr: &mut u64,
    msg_type: u8,
    payload: &[u8],
) -> Vec<u8> {
    let mut pt = Vec::with_capacity(1 + payload.len());
    pt.push(msg_type);
    pt.extend_from_slice(payload);
    let nonce = make_nonce(*ctr);
    *ctr = ctr.wrapping_add(1);
    let ct = crypto::aead_encrypt(key, &nonce, &pt);
    let mut out = Vec::with_capacity(2 + ct.len());
    out.extend_from_slice(&(ct.len() as u16).to_le_bytes());
    out.extend_from_slice(&ct);
    out
}

fn decrypt_wire_payload(
    key: &[u8; 32],
    ctr: &mut u64,
    raw: &[u8],
) -> Option<Vec<u8>> {
    if raw.len() < 17 || raw.len() > MAX_FRAME {
        return None;
    }
    let nonce = make_nonce(*ctr);
    let pt = crypto::aead_decrypt(key, &nonce, raw)?;
    *ctr = ctr.wrapping_add(1);
    Some(pt)
}

// ---------------------------------------------------------------------------
// Ping/estado y caché de pings
// ---------------------------------------------------------------------------

pub fn ping_server(address: &str, timeout_ms: u64) -> Result<ServerStatus, String> {
    let addr = normalize_address(address)?;
    let addrs: Vec<SocketAddr> = addr
        .to_socket_addrs()
        .map_err(|e| format!("dirección inválida '{}': {}", address, e))?
        .collect();
    if addrs.is_empty() {
        return Err(format!("no se resolvió '{}'", address));
    }
    let timeout = Duration::from_millis(timeout_ms.max(50));
    let t0 = Instant::now();
    let mut stream = None;
    let mut last_err = String::new();
    for a in addrs {
        match TcpStream::connect_timeout(&a, timeout) {
            Ok(s) => {
                stream = Some(s);
                break;
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    let Some(mut stream) = stream else {
        return Err(format!("no se pudo conectar a '{}': {}", address, last_err));
    };
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let mut req = Vec::new();
    req.extend_from_slice(&PROTOCOL_VERSION.to_le_bytes());
    stream
        .write_all(&frame(C_STATUS, &req))
        .map_err(|e| format!("error de red: {}", e))?;
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    let payload = loop {
        if buf.len() >= 2 {
            let len = u16::from_le_bytes([buf[0], buf[1]]) as usize;
            if len == 0 || len > MAX_FRAME {
                return Err("respuesta de estado inválida".into());
            }
            if buf.len() >= 2 + len {
                let p = buf[2..2 + len].to_vec();
                buf.drain(..2 + len);
                break p;
            }
        }
        match stream.read(&mut tmp) {
            Ok(0) => return Err("el servidor cerró la conexión".into()),
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
            Err(e) => return Err(format!("error de red: {}", e)),
        }
        if t0.elapsed() > timeout + Duration::from_millis(50) {
            return Err("tiempo de espera agotado".into());
        }
    };
    let Some(&ty) = payload.first() else {
        return Err("respuesta de estado vacía".into());
    };
    let mut cur = Cursor::new(&payload[1..]);
    if ty == S_ERROR {
        let msg = cur.string().unwrap_or_else(|| "error del servidor".into());
        return Err(msg);
    }
    if ty != S_STATUS {
        return Err("el servidor no respondió al ping de estado".into());
    }
    let protocol = cur.u16().ok_or("estado inválido")?;
    let version = cur.string().ok_or("estado inválido")?;
    let motd = cur.string().ok_or("estado inválido")?;
    let players = cur.u16().ok_or("estado inválido")?;
    let max_players = cur.u8().ok_or("estado inválido")?;
    let world_time = cur.u32().ok_or("estado inválido")?;
    let difficulty = cur.u8().ok_or("estado inválido")?;
    let whitelist = cur.u8().ok_or("estado inválido")? != 0;
    Ok(ServerStatus {
        protocol,
        version,
        motd,
        players,
        max_players,
        world_time,
        difficulty,
        whitelist,
        latency_ms: t0.elapsed().as_millis().min(u16::MAX as u128) as u16,
    })
}

#[derive(Default)]
struct PingInner {
    results: HashMap<String, Result<ServerStatus, String>>,
    inflight: HashSet<String>,
}

/// Caché no bloqueante de pings: `refresh()` lanza hilos y `get()` lee el
/// último resultado sin bloquear el render.
#[derive(Clone, Default)]
pub struct PingCache {
    inner: Arc<Mutex<PingInner>>,
}

impl PingCache {
    pub fn new() -> Self {
        PingCache::default()
    }

    pub fn refresh(&self, addresses: &[String]) {
        let Ok(mut g) = self.inner.lock() else { return };
        for addr in addresses {
            if addr.trim().is_empty() || g.inflight.contains(addr) {
                continue;
            }
            g.inflight.insert(addr.clone());
            let inner = self.inner.clone();
            let a = addr.clone();
            thread::spawn(move || {
                let res = ping_server(&a, 700);
                if let Ok(mut g) = inner.lock() {
                    g.inflight.remove(&a);
                    g.results.insert(a, res);
                }
            });
        }
    }

    pub fn get(&self, address: &str) -> Option<Result<ServerStatus, String>> {
        self.inner.lock().ok()?.results.get(address).cloned()
    }

    pub fn is_loading(&self, address: &str) -> bool {
        self.inner
            .lock()
            .map(|g| g.inflight.contains(address))
            .unwrap_or(false)
    }
}

// ---------------------------------------------------------------------------
// Guardado del servidor (MRSV v3, retrocompatible v1/v2) y backups
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct StoredEdit {
    block: u8,
    variant: u8,
}

#[derive(Clone, Debug)]
struct Account {
    id: [u8; 16],
    role: Role,
    token_hash: Option<[u8; 32]>,
    password_salt: Option<[u8; 16]>,
    password_hash: Option<[u8; 32]>,
}

impl Account {
    fn new(role: Role) -> Self {
        let id = crypto::random_array::<16>();
        Account { id, role, token_hash: None, password_salt: None, password_hash: None }
    }
}

struct ServerSave {
    seed: u32,
    world_time: u32,
    total_ticks: u64,
    difficulty: u8,
    pvp: bool,
    edits: HashMap<(u8, i32, i32, i32), StoredEdit>,
    inventories: HashMap<String, NetInventory>,
    profiles: HashMap<String, NetPlayerProfile>,
    accounts: HashMap<String, Account>,
    whitelist: HashSet<String>,
    bans: HashMap<String, String>,
    muted: HashSet<String>,
    server_secret: [u8; 32],
    containers: HashMap<(i32, i32, i32), NetContainer>,
    drops: HashMap<u32, NetDrop>,
    version: u8,
}

fn load_server_save(path: &Path) -> Result<Option<ServerSave>, String> {
    let data = match std::fs::read(path) {
        Ok(d) => d,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("no se pudo leer '{}': {}", path.display(), e)),
    };
    if data.len() < 17 || &data[0..4] != SAVE_MAGIC {
        return Err(format!("guardado de servidor inválido: '{}'", path.display()));
    }
    let ver = data[4];
    if !(ver == LEGACY_SAVE_VERSION_V1
        || ver == LEGACY_SAVE_VERSION_V2
        || ver == LEGACY_SAVE_VERSION_V3
        || ver == SAVE_VERSION)
    {
        return Err(format!("versión de guardado de servidor no soportada: {}", ver));
    }
    let mut cur = Cursor::new(&data[5..]);
    let seed = cur.u32().ok_or("guardado de servidor truncado")?;
    let world_time = cur.u32().ok_or("guardado de servidor truncado")?;
    let n = cur.u32().ok_or("guardado de servidor truncado")?;
    if n > MAX_LEVEL_EDITS {
        return Err("guardado de servidor con demasiadas ediciones".to_string());
    }
    let mut edits = HashMap::with_capacity(n.min(65536) as usize);
    for _ in 0..n {
        let x = cur.i32().ok_or("guardado de servidor truncado (edits)")?;
        let y = cur.u8().ok_or("guardado de servidor truncado (edits)")? as i32;
        let z = cur.i32().ok_or("guardado de servidor truncado (edits)")?;
        let (dim, block, variant) = if ver >= LEGACY_SAVE_VERSION_V3 {
            let dim = cur.u8().ok_or("guardado de servidor truncado (edits)")?;
            let block = cur.u8().ok_or("guardado de servidor truncado (edits)")?;
            let variant = cur.u8().ok_or("guardado de servidor truncado (edits)")?;
            (dim.min(2), block, variant)
        } else {
            let block = cur.u8().ok_or("guardado de servidor truncado (edits)")?;
            (0u8, block, 0u8)
        };
        if y < NET_WORLD_HEIGHT && block <= MAX_BLOCK_ID {
            edits.insert((dim, x, y, z), StoredEdit { block, variant: variant.min(15) });
        }
    }
    let mut inventories = HashMap::new();
    if ver >= LEGACY_SAVE_VERSION_V2 {
        let n_inv = cur.u32().ok_or("guardado de servidor truncado (inventarios)")?;
        if n_inv as usize > 4096 {
            return Err("guardado de servidor con demasiados inventarios".to_string());
        }
        for _ in 0..n_inv {
            let raw_name = cur.string().ok_or("guardado de servidor corrupto (nombre)")?;
            let inv = read_net_inventory(&mut cur)
                .ok_or("guardado de servidor corrupto (inventario)")?;
            let name = sanitize_name(&raw_name);
            if !inv.is_empty() {
                inventories.insert(name, inv);
            }
        }
    }
    let mut profiles = HashMap::new();
    let mut accounts = HashMap::new();
    let mut whitelist = HashSet::new();
    let mut bans = HashMap::new();
    let mut muted = HashSet::new();
    let mut total_ticks = 0u64;
    let mut difficulty = 2u8;
    let mut pvp = true;
    let mut server_secret = crypto::random_array::<32>();
    let mut containers = HashMap::new();
    let mut drops = HashMap::new();
    if ver >= LEGACY_SAVE_VERSION_V3 {
        let n_prof = cur.u32().ok_or("guardado v3 truncado (perfiles)")?;
        if n_prof as usize > 4096 {
            return Err("guardado con demasiados perfiles".into());
        }
        for _ in 0..n_prof {
            let raw_name = cur.string().ok_or("perfil corrupto")?;
            let prof = read_profile(&mut cur).ok_or("perfil corrupto")?;
            profiles.insert(sanitize_name(&raw_name), prof);
        }
        let n_acc = cur.u32().ok_or("guardado v3 truncado (cuentas)")?;
        if n_acc as usize > 4096 {
            return Err("guardado con demasiadas cuentas".into());
        }
        for _ in 0..n_acc {
            let raw_name = cur.string().ok_or("cuenta corrupta")?;
            let id = cur.array::<16>().ok_or("cuenta corrupta (id)")?;
            let role = Role::from_u8(cur.u8().ok_or("cuenta corrupta (rol)")?);
            let flags = cur.u8().ok_or("cuenta corrupta (flags)")?;
            let token_hash = if flags & 1 != 0 {
                Some(cur.array::<32>().ok_or("cuenta corrupta (token)")?)
            } else {
                None
            };
            let (password_salt, password_hash) = if flags & 2 != 0 {
                (
                    Some(cur.array::<16>().ok_or("cuenta corrupta (sal)")?),
                    Some(cur.array::<32>().ok_or("cuenta corrupta (hash)")?),
                )
            } else {
                (None, None)
            };
            accounts.insert(
                sanitize_name(&raw_name),
                Account { id, role, token_hash, password_salt, password_hash },
            );
        }
        let n_wl = cur.u32().ok_or("guardado v3 truncado (whitelist)")?;
        if n_wl as usize > 4096 {
            return Err("whitelist demasiado grande".into());
        }
        for _ in 0..n_wl {
            let raw = cur.string().ok_or("whitelist corrupta")?;
            whitelist.insert(sanitize_name(&raw));
        }
        let n_bans = cur.u32().ok_or("guardado v3 truncado (bans)")?;
        if n_bans as usize > 4096 {
            return Err("bans demasiado grande".into());
        }
        for _ in 0..n_bans {
            let raw = cur.string().ok_or("ban corrupto")?;
            let reason = cur.string().unwrap_or_default();
            bans.insert(sanitize_name(&raw), reason);
        }
        let n_muted = cur.u32().ok_or("guardado v3 truncado (muted)")?;
        if n_muted as usize > 4096 {
            return Err("muted demasiado grande".into());
        }
        for _ in 0..n_muted {
            let raw = cur.string().ok_or("mute corrupto")?;
            muted.insert(sanitize_name(&raw));
        }
        total_ticks = cur.u64().ok_or("guardado v3 truncado (ticks)")?;
        difficulty = cur.u8().ok_or("guardado v3 truncado (difficulty)")?.min(3);
        pvp = cur.u8().ok_or("guardado v3 truncado (pvp)")? != 0;
        server_secret = cur.array::<32>().ok_or("guardado v3 truncado (clave)")?;
        if ver >= SAVE_VERSION {
            let n_cont = cur.u32().ok_or("guardado v4 truncado (contenedores)")?;
            if n_cont as usize > 65_536 {
                return Err("guardado con demasiados contenedores".into());
            }
            for _ in 0..n_cont {
                let c = read_container(&mut cur).ok_or("contenedor corrupto")?;
                if !c.valid() {
                    return Err("guardado v4 con contenedor inválido".into());
                }
                containers.insert(c.pos(), c);
            }
            let n_drops = cur.u32().ok_or("guardado v4 truncado (drops)")?;
            if n_drops as usize > 65_536 {
                return Err("guardado con demasiados drops".into());
            }
            for _ in 0..n_drops {
                let d = read_net_drop(&mut cur).ok_or("drop corrupto")?;
                if d.valid() {
                    drops.insert(d.id, d);
                }
            }
        }
    }
    if !cur.done() {
        return Err("guardado de servidor con bytes sobrantes".to_string());
    }
    Ok(Some(ServerSave {
        seed,
        world_time: world_time % 24000,
        total_ticks,
        difficulty,
        pvp,
        edits,
        inventories,
        profiles,
        accounts,
        whitelist,
        bans,
        muted,
        server_secret,
        containers,
        drops,
        version: ver,
    }))
}

fn rotate_backups(path: &Path, count: u8) {
    if count == 0 || !path.exists() {
        return;
    }
    let base = path.display().to_string();
    let bak = format!("{}.bak", base);
    if count > 1 {
        let last = format!("{}.bak.{}", base, count - 1);
        if Path::new(&last).exists() {
            let _ = std::fs::remove_file(&last);
        }
        for i in (1..count - 1).rev() {
            let from = format!("{}.bak.{}", base, i);
            let to = format!("{}.bak.{}", base, i + 1);
            if Path::new(&from).exists() {
                let _ = std::fs::rename(&from, &to);
            }
        }
        if Path::new(&bak).exists() {
            let _ = std::fs::rename(&bak, format!("{}.bak.1", base));
        }
    }
    let _ = std::fs::copy(path, &bak);
}

#[allow(clippy::too_many_arguments)]
fn save_server_world(
    path: &Path,
    seed: u32,
    world_time: u32,
    total_ticks: u64,
    difficulty: u8,
    pvp: bool,
    edits: &HashMap<(u8, i32, i32, i32), StoredEdit>,
    inventories: &HashMap<String, NetInventory>,
    profiles: &HashMap<String, NetPlayerProfile>,
    accounts: &HashMap<String, Account>,
    whitelist: &HashSet<String>,
    bans: &HashMap<String, String>,
    muted: &HashSet<String>,
    server_secret: &[u8; 32],
    containers: &HashMap<(i32, i32, i32), NetContainer>,
    drops: &HashMap<u32, NetDrop>,
    backup_count: u8,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let mut keys: Vec<&(u8, i32, i32, i32)> = edits.keys().collect();
    keys.sort_unstable();
    let mut inv_names: Vec<&String> = inventories
        .iter()
        .filter(|(_, inv)| !inv.is_empty())
        .map(|(k, _)| k)
        .collect();
    inv_names.sort();
    let mut profile_names: Vec<&String> = profiles.keys().collect();
    profile_names.sort();
    let mut account_names: Vec<&String> = accounts.keys().collect();
    account_names.sort();
    let mut wl_names: Vec<&String> = whitelist.iter().collect();
    wl_names.sort();
    let mut ban_names: Vec<&String> = bans.keys().collect();
    ban_names.sort();
    let mut muted_names: Vec<&String> = muted.iter().collect();
    muted_names.sort();
    let mut cont_keys: Vec<&(i32, i32, i32)> = containers.keys().collect();
    cont_keys.sort();
    let mut drop_ids: Vec<&u32> = drops.keys().collect();
    drop_ids.sort();
    let mut buf = Vec::new();
    buf.extend_from_slice(SAVE_MAGIC);
    buf.push(SAVE_VERSION);
    buf.extend_from_slice(&seed.to_le_bytes());
    buf.extend_from_slice(&(world_time % 24000).to_le_bytes());
    buf.extend_from_slice(&(keys.len() as u32).to_le_bytes());
    for &&(dim, x, y, z) in &keys {
        let se = edits[&(dim, x, y, z)];
        buf.extend_from_slice(&x.to_le_bytes());
        buf.push(y.clamp(0, 255) as u8);
        buf.extend_from_slice(&z.to_le_bytes());
        buf.push(dim.min(2));
        buf.push(se.block);
        buf.push(se.variant);
    }
    buf.extend_from_slice(&(inv_names.len() as u32).to_le_bytes());
    for name in &inv_names {
        push_str(&mut buf, name);
        push_net_inventory(&mut buf, &inventories[*name]);
    }
    buf.extend_from_slice(&(profile_names.len() as u32).to_le_bytes());
    for name in &profile_names {
        push_str(&mut buf, name);
        push_profile(&mut buf, &profiles[*name]);
    }
    buf.extend_from_slice(&(account_names.len() as u32).to_le_bytes());
    for name in &account_names {
        let a = &accounts[*name];
        push_str(&mut buf, name);
        buf.extend_from_slice(&a.id);
        buf.push(a.role.to_u8());
        let mut flags = 0u8;
        if a.token_hash.is_some() {
            flags |= 1;
        }
        if a.password_hash.is_some() {
            flags |= 2;
        }
        buf.push(flags);
        if let Some(h) = a.token_hash {
            buf.extend_from_slice(&h);
        }
        if let (Some(s), Some(h)) = (a.password_salt, a.password_hash) {
            buf.extend_from_slice(&s);
            buf.extend_from_slice(&h);
        }
    }
    buf.extend_from_slice(&(wl_names.len() as u32).to_le_bytes());
    for name in &wl_names {
        push_str(&mut buf, name);
    }
    buf.extend_from_slice(&(ban_names.len() as u32).to_le_bytes());
    for name in &ban_names {
        push_str(&mut buf, name);
        push_str(&mut buf, &bans[*name]);
    }
    buf.extend_from_slice(&(muted_names.len() as u32).to_le_bytes());
    for name in &muted_names {
        push_str(&mut buf, name);
    }
    buf.extend_from_slice(&total_ticks.to_le_bytes());
    buf.push(difficulty.min(3));
    buf.push(pvp as u8);
    buf.extend_from_slice(server_secret);
    buf.extend_from_slice(&(cont_keys.len() as u32).to_le_bytes());
    for k in &cont_keys {
        push_container(&mut buf, &containers[*k]);
    }
    buf.extend_from_slice(&(drop_ids.len() as u32).to_le_bytes());
    for id in &drop_ids {
        push_net_drop(&mut buf, &drops[*id]);
    }

    let tmp = PathBuf::from(format!("{}.tmp", path.display()));
    {
        let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        f.write_all(&buf).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
    rotate_backups(path, backup_count);
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

// ---------------------------------------------------------------------------
// Servidor TCP no bloqueante
// ---------------------------------------------------------------------------

struct ClientConn {
    stream: TcpStream,
    peer: String,
    read_buf: Vec<u8>,
    write_buf: Vec<u8>,
    secure: bool,
    recv_key: [u8; 32],
    send_key: [u8; 32],
    recv_ctr: u64,
    send_ctr: u64,
    pending_name: String,
    id: u32,
    account_id: [u8; 16],
    name: String,
    role: Role,
    color: [u8; 3],
    state: PlayerNetState,
    joined: bool,
    ready: bool,
    closing: bool,
    closing_at: Option<Instant>,
    accepted_at: Instant,
    last_heard: Instant,
    pending_edits: Vec<BlockEdit>,
    pending_edit_idx: usize,
    first_state: bool,
    edit_window_start: Instant,
    edits_in_window: u16,
    drop_window_start: Instant,
    drops_in_window: u16,
    last_protect_msg: Instant,
}

impl ClientConn {
    fn new(stream: TcpStream, peer: String) -> Self {
        ClientConn {
            stream,
            peer,
            read_buf: Vec::new(),
            write_buf: Vec::new(),
            secure: false,
            recv_key: [0; 32],
            send_key: [0; 32],
            recv_ctr: 0,
            send_ctr: 0,
            pending_name: String::new(),
            id: 0,
            account_id: [0; 16],
            name: String::new(),
            role: Role::Player,
            color: [200, 200, 200],
            state: PlayerNetState::default(),
            joined: false,
            ready: false,
            closing: false,
            closing_at: None,
            accepted_at: Instant::now(),
            last_heard: Instant::now(),
            pending_edits: Vec::new(),
            pending_edit_idx: 0,
            first_state: true,
            edit_window_start: Instant::now(),
            edits_in_window: 0,
            drop_window_start: Instant::now(),
            drops_in_window: 0,
            last_protect_msg: Instant::now() - Duration::from_secs(10),
        }
    }

    fn queue_frame(&mut self, msg_type: u8, payload: &[u8]) {
        let wire = if self.secure {
            encrypt_wire_frame(&self.send_key, &mut self.send_ctr, msg_type, payload)
        } else {
            frame(msg_type, payload)
        };
        self.write_buf.extend_from_slice(&wire);
        if self.ready && self.write_buf.len() > MAX_WRITE_BUF {
            self.closing = true;
            self.closing_at = Some(Instant::now());
            self.write_buf.clear();
        }
    }

    fn queue_error_close(&mut self, msg: &str) {
        let mut p = Vec::new();
        push_str(&mut p, msg);
        self.queue_frame(S_ERROR, &p);
        self.closing = true;
        self.closing_at = Some(Instant::now());
    }
}

/// Constantes de la caja del jugador para validar alcance PvP en el
/// servidor (coinciden con `player.rs`: 0.6×1.8 y ojos a 1.62).
const PVP_HALF_WIDTH: f32 = 0.3;
const PVP_HEIGHT: f32 = 1.8;
const PVP_EYE_HEIGHT: f32 = 1.62;
/// Tolerancia de alcance en el servidor: el cliente usa REACH=5.0 y los
/// estados viajan a 20 Hz; se admite un margen para la latencia.
const PVP_MAX_REACH: f32 = 6.0;

fn player_attack_in_reach(attacker: PlayerNetState, target: PlayerNetState) -> bool {
    if attacker.dim != target.dim {
        return false;
    }
    let eye_x = attacker.x;
    let eye_y = attacker.y + PVP_EYE_HEIGHT;
    let eye_z = attacker.z;
    let axis_gap = |v: f32, lo: f32, hi: f32| -> f32 {
        if v < lo {
            lo - v
        } else if v > hi {
            v - hi
        } else {
            0.0
        }
    };
    let dx = axis_gap(eye_x, target.x - PVP_HALF_WIDTH, target.x + PVP_HALF_WIDTH);
    let dy = axis_gap(eye_y, target.y, target.y + PVP_HEIGHT);
    let dz = axis_gap(eye_z, target.z - PVP_HALF_WIDTH, target.z + PVP_HALF_WIDTH);
    let d2 = dx * dx + dy * dy + dz * dz;
    d2.is_finite() && d2 <= PVP_MAX_REACH * PVP_MAX_REACH
}

/// Altura/media del terreno del Overworld (deben coincidir con
/// `world.rs`: BASE_HEIGHT, HILL_AMP y la fórmula de `terrain_height`).
const TERRAIN_BASE_HEIGHT: f32 = 24.0;
const TERRAIN_HILL_AMP: f32 = 14.0;
/// Nivel del mar del Overworld (coincide con `world::SEA_LEVEL`).
const TERRAIN_SEA_LEVEL: i32 = 18;

/// Hash entero estable 2D (copia de `noise::hash2` para que el servidor
/// headless pueda predecir la altura del terreno sin cargar el mundo).
#[inline]
fn terrain_hash2(x: i32, z: i32, seed: u32) -> u32 {
    let mut h = seed
        ^ (x as u32).wrapping_mul(0x9e37_79b1)
        ^ (z as u32).wrapping_mul(0x85eb_ca6b);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2545_f491);
    h ^= h >> 13;
    h = h.wrapping_mul(0x9e37_79b1);
    h ^ (h >> 16)
}

#[inline]
fn terrain_hash2_f(x: i32, z: i32, seed: u32) -> f32 {
    (terrain_hash2(x, z, seed) >> 8) as f32 / ((1u32 << 24) as f32)
}

fn terrain_value_noise_2d(x: f32, z: f32, seed: u32) -> f32 {
    let x0 = x.floor() as i32;
    let z0 = z.floor() as i32;
    let fx = x - x0 as f32;
    let fz = z - z0 as f32;
    let v00 = terrain_hash2_f(x0, z0, seed);
    let v10 = terrain_hash2_f(x0 + 1, z0, seed);
    let v01 = terrain_hash2_f(x0, z0 + 1, seed);
    let v11 = terrain_hash2_f(x0 + 1, z0 + 1, seed);
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sz = fz * fz * (3.0 - 2.0 * fz);
    let top = v00 + (v10 - v00) * sx;
    let bottom = v01 + (v11 - v01) * sx;
    top + (bottom - top) * sz
}

fn terrain_fbm_2d(x: f32, z: f32, seed: u32, octaves: usize, persistence: f32) -> f32 {
    let mut total = 0.0f32;
    let mut amplitude = 1.0f32;
    let mut frequency = 1.0f32;
    let mut max_amplitude = 0.0f32;
    for i in 0..octaves {
        total += terrain_value_noise_2d(
            x * frequency,
            z * frequency,
            seed.wrapping_add(i as u32),
        ) * amplitude;
        max_amplitude += amplitude;
        amplitude *= persistence;
        frequency *= 2.0;
    }
    if max_amplitude > 0.0 {
        total / max_amplitude
    } else {
        0.0
    }
}

/// Y del bloque de superficie del terreno generado (sin contar árboles,
/// plantas ni construcciones) en `(x,z)`. Coincide con
/// `World::terrain_height`.
pub fn predict_terrain_surface_y(seed: u32, x: i32, z: i32) -> i32 {
    let nx = x as f32 * 0.02;
    let nz = z as f32 * 0.02;
    let n = terrain_fbm_2d(nx, nz, seed, 4, 0.5);
    let hills = (n - 0.5) * 2.0;
    let h = TERRAIN_BASE_HEIGHT + hills * TERRAIN_HILL_AMP;
    (h as i32).clamp(4, NET_WORLD_HEIGHT - 8)
}

/// Altura de base automática para una estructura de altura `sy` sobre un
/// terreno cuya mediana de superficie es `median`: evita quedar bajo el agua.
fn auto_base_y(median: i32, sy: i32) -> i32 {
    (median + 1)
        .max(TERRAIN_SEA_LEVEL + 1)
        .clamp(1, (NET_WORLD_HEIGHT - sy).max(1))
}

const STRUCT_MAGIC: &[u8; 4] = b"MCFS";
const MAX_STRUCTURE_CELLS: usize = 500_000;
const MAX_STRUCTURE_EDITS: usize = 250_000;
const BLOCK_BROADCASTS_PER_TICK: usize = 1024;

struct ServerStructure {
    name: String,
    sx: usize,
    sy: usize,
    sz: usize,
    blocks: Vec<u8>,
}

impl ServerStructure {
    #[inline]
    fn get(&self, x: usize, y: usize, z: usize) -> u8 {
        self.blocks[x + self.sx * (z + self.sz * y)]
    }
}

fn read_u32_le(data: &[u8], off: usize) -> Option<u32> {
    data.get(off..off + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Lee una estructura `.mcstruct` (MCFS v1 RLE) para colocarla en vivo.
fn load_mcstruct(path: &Path) -> Result<ServerStructure, String> {
    let data = std::fs::read(path)
        .map_err(|e| format!("no se pudo leer '{}': {}", path.display(), e))?;
    if data.len() < 24 || &data[0..4] != STRUCT_MAGIC {
        return Err(format!("'{}' no es una estructura .mcstruct válida", path.display()));
    }
    let ver = u16::from_le_bytes([data[4], data[5]]);
    if ver != 1 {
        return Err(format!("versión de .mcstruct no soportada: {}", ver));
    }
    let sx = read_u32_le(&data, 6).ok_or("estructura truncada")? as usize;
    let sy = read_u32_le(&data, 10).ok_or("estructura truncada")? as usize;
    let sz = read_u32_le(&data, 14).ok_or("estructura truncada")? as usize;
    if sx == 0 || sy == 0 || sz == 0 || sx > 1024 || sy > 1024 || sz > 1024 {
        return Err("dimensiones de estructura inválidas".into());
    }
    let mut off = 18usize;
    let nlen = u16::from_le_bytes([*data.get(off).ok_or("estructura truncada")?, *data.get(off + 1).ok_or("estructura truncada")?]) as usize;
    off += 2;
    if off + nlen + 4 > data.len() {
        return Err("estructura truncada (nombre/total)".into());
    }
    let name = String::from_utf8_lossy(&data[off..off + nlen]).to_string();
    off += nlen;
    let total = read_u32_le(&data, off).ok_or("estructura truncada")? as usize;
    off += 4;
    let expected = sx
        .checked_mul(sy)
        .and_then(|v| v.checked_mul(sz))
        .ok_or("dimensiones de estructura desbordadas")?;
    if total != expected || total > MAX_STRUCTURE_CELLS {
        return Err(format!(
            "estructura demasiado grande o inconsistente ({} celdas; máx {})",
            total, MAX_STRUCTURE_CELLS
        ));
    }
    let mut blocks = Vec::with_capacity(total);
    while blocks.len() < total {
        if off + 5 > data.len() {
            return Err("estructura truncada (RLE)".into());
        }
        let run = read_u32_le(&data, off).ok_or("estructura truncada (RLE)")? as usize;
        let block = data[off + 4];
        off += 5;
        if run == 0 || blocks.len() + run > total {
            return Err("RLE de estructura inválido".into());
        }
        if block > MAX_BLOCK_ID {
            return Err(format!("bloque inválido en estructura: {}", block));
        }
        blocks.extend(std::iter::repeat(block).take(run));
    }
    Ok(ServerStructure { name, sx, sy, sz, blocks })
}

#[derive(Clone, Copy, Debug)]
struct PlaceRequest {
    raw: bool,
    include_air: bool,
    clear: bool,
    foundation: bool,
    foundation_block: u8,
    depth: i32,
    /// Posición explícita: (x,z) o (x,y,z). `None` = auto sobre el terreno.
    pos: Option<(i32, i32, i32)>,
    pos_xz: Option<(i32, i32)>,
}

fn parse_place_block(raw: &str) -> Option<u8> {
    if let Ok(v) = raw.parse::<i32>() {
        return if (0..=MAX_BLOCK_ID as i32).contains(&v) {
            Some(v as u8)
        } else {
            None
        };
    }
    let key: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let id = match key.as_str() {
        "stone" | "piedra" => 1,
        "grassblock" | "grass" | "hierba" => 2,
        "dirt" | "tierra" => 3,
        "cobblestone" | "adoquin" | "adoquines" => 4,
        "oakplanks" | "planks" | "tablones" => 5,
        "oaklog" | "log" => 6,
        "sand" | "arena" => 8,
        "gravel" | "grava" => 9,
        "glass" | "vidrio" => 10,
        "stonebricks" | "stonebrick" | "ladrillopiedra" => 109,
        "mossystonebricks" | "mossystonebrick" => 193,
        "sandstone" | "arenisca" => 182,
        "clay" | "arcilla" => 185,
        "bricks" | "brick" | "ladrillos" => 186,
        "obsidian" | "obsidiana" => 33,
        "endstone" => 110,
        "wool" | "whitewool" => 20,
        "blackwool" => 181,
        "redwool" => 180,
        "bluewool" => 177,
        "lightgraywool" => 174,
        "yellowwool" => 170,
        "snowblock" | "nieve" => 141,
        "ice" | "hielo" => 190,
        _ => return None,
    };
    Some(id)
}

/// Parsea los argumentos de `place` (comunes a consola y chat `/place`).
fn parse_place_args(rest: &str) -> Result<(String, PlaceRequest), String> {
    let toks: Vec<&str> = rest.split_whitespace().collect();
    if toks.is_empty() {
        return Err("Uso: place <archivo.mcstruct> <x> <z> [--y N] | <x> <y> <z> [opciones]".into());
    }
    let file = toks[0].to_string();
    let mut raw = false;
    let mut include_air = false;
    let mut clear = true;
    let mut foundation = true;
    let mut foundation_block = 109u8; // Stone Brick
    let mut depth = 32i32;
    let mut y_opt: Option<i32> = None;
    let mut nums: Vec<i32> = Vec::new();
    let mut i = 1usize;
    while i < toks.len() {
        let t = toks[i];
        match t {
            "--raw" => raw = true,
            "--air" => include_air = true,
            "--no-clear" => clear = false,
            "--no-foundation" => foundation = false,
            "--clear" => clear = true,
            "--foundation" => foundation = true,
            "--foundation-block" => {
                i += 1;
                let v = toks.get(i).ok_or("falta valor para --foundation-block")?;
                foundation_block = parse_place_block(v)
                    .ok_or_else(|| format!("bloque de cimentación desconocido: '{}'", v))?;
            }
            "--foundation-block=" => return Err("falta valor para --foundation-block".into()),
            "--depth" => {
                i += 1;
                let v = toks.get(i).ok_or("falta valor para --depth")?;
                depth = v.parse::<i32>().map_err(|_| "profundidad inválida")?.clamp(0, 128);
            }
            "--y" => {
                i += 1;
                let v = toks.get(i).ok_or("falta valor para --y")?;
                y_opt = Some(v.parse::<i32>().map_err(|_| "y inválida")?);
            }
            _ if t.starts_with("--foundation-block=") => {
                let v = &t["--foundation-block=".len()..];
                foundation_block = parse_place_block(v)
                    .ok_or_else(|| format!("bloque de cimentación desconocido: '{}'", v))?;
            }
            _ if t.starts_with("--depth=") => {
                depth = t["--depth=".len()..]
                    .parse::<i32>()
                    .map_err(|_| "profundidad inválida")?
                    .clamp(0, 128);
            }
            _ if t.starts_with("--y=") => {
                y_opt = Some(
                    t["--y=".len()..]
                        .parse::<i32>()
                        .map_err(|_| "y inválida")?,
                );
            }
            _ if t.starts_with("--") => return Err(format!("opción desconocida: {}", t)),
            _ => {
                let n = t
                    .parse::<i32>()
                    .map_err(|_| format!("coordenada inválida: '{}'", t))?;
                nums.push(n);
            }
        }
        i += 1;
    }
    let (pos, pos_xz) = match (nums.as_slice(), y_opt) {
        ([x, y, z], None) => (Some((*x, *y, *z)), None),
        ([x, z], Some(y)) => (Some((*x, y, *z)), None),
        ([_x, _y, _z], Some(_)) => {
            return Err("indica y como tercer número o con --y, no ambos".into());
        }
        ([x, z], None) => (None, Some((*x, *z))),
        _ => return Err("coordenadas inválidas: usa <x> <z> o <x> <y> <z>".into()),
    };
    Ok((
        file,
        PlaceRequest {
            raw,
            include_air,
            clear: if raw { false } else { clear },
            foundation: if raw { false } else { foundation },
            foundation_block,
            depth,
            pos,
            pos_xz,
        },
    ))
}

struct ServerState {
    listener: TcpListener,
    seed: u32,
    world_time: u32,
    total_ticks: u64,
    edits: HashMap<(u8, i32, i32, i32), StoredEdit>,
    inventories: HashMap<String, NetInventory>,
    profiles: HashMap<String, NetPlayerProfile>,
    accounts: HashMap<String, Account>,
    whitelist: HashSet<String>,
    bans: HashMap<String, String>,
    muted: HashSet<String>,
    server_secret: [u8; 32],
    server_pub: [u8; 32],
    clients: Vec<ClientConn>,
    next_id: u32,
    max_players: usize,
    save_path: Option<PathBuf>,
    dirty_save: bool,
    time_dirty: bool,
    last_save: Instant,
    motd: String,
    tick: u32,
    settings: ServerSettings,
    weather_kind: u8,
    weather_override: Option<u8>,
    shutdown: Arc<AtomicBool>,
    console_rx: Receiver<String>,
    lan_players: Arc<AtomicU16>,
    last_tick_ms: u16,
    last_tick_warn: Option<Instant>,
    /// Equipos de sesión: nombre de jugador -> nombre de equipo (chat /t).
    teams: HashMap<String, String>,
    /// Contenedores compartidos (cofres, hornos, brewing, jukeboxes).
    containers: HashMap<(i32, i32, i32), NetContainer>,
    /// Drops compartidos (objetos en el suelo).
    drops: HashMap<u32, NetDrop>,
    next_drop_id: u32,
    /// Última instantánea de mobs enviada por el anfitrión autoritativo.
    mob_snapshot: Option<Vec<u8>>,
    /// Sesión del anfitrión autoritativo actual (propietario conectado).
    host_id: Option<u32>,
    /// Cola de ediciones de `place` pendientes de difundir a los clientes
    /// (se envían por lotes en los ticks para no desbordar los buffers).
    pending_block_broadcasts: VecDeque<BlockEdit>,
}

fn weather_kind_at(seed: u32, total_ticks: u64) -> u8 {
    if total_ticks < 12_000 {
        return 0;
    }
    let slot = total_ticks / 12_000;
    let mut h = (seed as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ slot.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    match h % 10 {
        0..=5 => 0,
        6..=8 => 1,
        _ => 2,
    }
}

fn chat_payload(id: u32, text: &str) -> Vec<u8> {
    let mut p = Vec::with_capacity(5 + text.len());
    p.extend_from_slice(&id.to_le_bytes());
    push_str(&mut p, text);
    p
}

fn welcome_payload(info: &WelcomeInfo) -> Vec<u8> {
    let mut wp = Vec::new();
    wp.extend_from_slice(&PROTOCOL_VERSION.to_le_bytes());
    push_str(&mut wp, &info.server_version);
    wp.extend_from_slice(&info.player_id.to_le_bytes());
    push_str(&mut wp, &info.account_id);
    wp.extend_from_slice(&info.seed.to_le_bytes());
    wp.extend_from_slice(&info.world_time.to_le_bytes());
    wp.push(info.max_players);
    push_str(&mut wp, &info.motd);
    push_str(&mut wp, &info.name);
    push_net_inventory(&mut wp, &info.inventory);
    wp.push(info.role.to_u8());
    push_str(&mut wp, &info.token);
    wp.push(info.profile_initialized as u8);
    push_profile(&mut wp, &info.profile);
    push_world_state(&mut wp, &info.world);
    wp.push(info.new_account as u8);
    wp.push(info.is_host as u8);
    wp
}

fn join_payload(id: u32, color: [u8; 3], name: &str) -> Vec<u8> {
    let mut jp = Vec::new();
    jp.extend_from_slice(&id.to_le_bytes());
    jp.extend_from_slice(&color);
    push_str(&mut jp, name);
    jp
}

fn world_payload(ws: &ServerWorldState) -> Vec<u8> {
    let mut p = Vec::new();
    push_world_state(&mut p, ws);
    p
}

fn container_payload(c: &NetContainer) -> Vec<u8> {
    let mut p = Vec::new();
    push_container(&mut p, c);
    p
}

fn drop_payload(d: &NetDrop) -> Vec<u8> {
    let mut p = Vec::new();
    push_net_drop(&mut p, d);
    p
}

fn pos_payload(pos: (i32, i32, i32)) -> Vec<u8> {
    let mut p = Vec::with_capacity(12);
    p.extend_from_slice(&pos.0.to_le_bytes());
    p.extend_from_slice(&pos.1.to_le_bytes());
    p.extend_from_slice(&pos.2.to_le_bytes());
    p
}

fn token_hash(token_hex: &str) -> Option<[u8; 32]> {
    let raw = crypto::hex_decode(token_hex)?;
    if raw.len() != 32 {
        return None;
    }
    Some(crypto::sha256(&raw))
}

fn password_hash(password: &str, salt: &[u8; 16]) -> [u8; 32] {
    let mut out = [0u8; 32];
    crypto::pbkdf2_hmac_sha256(password.as_bytes(), salt, PASSWORD_ITERATIONS, &mut out);
    out
}

impl ServerState {
    fn new(
        listener: TcpListener,
        settings: ServerSettings,
        seed_opt: Option<u32>,
        max_players: usize,
        save_path: Option<PathBuf>,
        motd: &str,
        shutdown: Arc<AtomicBool>,
        console_rx: Receiver<String>,
        lan_players: Arc<AtomicU16>,
    ) -> Result<Self, String> {
        let mut seed = seed_opt.unwrap_or(1337);
        let mut world_time = 0u32;
        let mut total_ticks = 0u64;
        let mut difficulty = settings.difficulty;
        let mut pvp = settings.pvp;
        let mut edits = HashMap::new();
        let mut inventories = HashMap::new();
        let mut profiles = HashMap::new();
        let mut accounts = HashMap::new();
        let mut whitelist = HashSet::new();
        let mut bans = HashMap::new();
        let mut muted = HashSet::new();
        let mut server_secret = crypto::random_array::<32>();
        let mut containers = HashMap::new();
        let mut drops = HashMap::new();
        let mut dirty_save = false;
        if let Some(path) = &save_path {
            let loaded = match load_server_save(path) {
                Ok(Some(save)) => Ok(Some(save)),
                Ok(None) => {
                    // Mundo nuevo: se guarda pronto para persistir la identidad.
                    dirty_save = true;
                    Ok(None)
                }
                Err(main_err) => {
                    let bak = PathBuf::from(format!("{}.bak", path.display()));
                    match load_server_save(&bak) {
                        Ok(Some(save)) => {
                            println!(
                                "[servidor] guardado principal inválido ({}); usando copia '{}'",
                                main_err,
                                bak.display()
                            );
                            dirty_save = true;
                            Ok(Some(save))
                        }
                        _ => Err(main_err),
                    }
                }
            }?;
            if let Some(save) = loaded {
                seed = save.seed;
                world_time = save.world_time;
                total_ticks = save.total_ticks;
                difficulty = save.difficulty;
                pvp = save.pvp;
                edits = save.edits;
                inventories = save.inventories;
                profiles = save.profiles;
                accounts = save.accounts;
                whitelist = save.whitelist;
                bans = save.bans;
                muted = save.muted;
                server_secret = save.server_secret;
                containers = save.containers;
                drops = save.drops;
                if save.version < SAVE_VERSION {
                    dirty_save = true;
                }
                if let Some(s) = seed_opt {
                    let _ = s;
                }
            }
        }
        let server_pub = crypto::x25519_base(&server_secret);
        let next_drop_id = drops.keys().max().copied().unwrap_or(0).saturating_add(1).max(1);
        let weather_kind = weather_kind_at(seed, total_ticks);
        let mut settings = settings;
        settings.difficulty = difficulty.min(3);
        settings.pvp = pvp;
        Ok(ServerState {
            listener,
            seed,
            world_time,
            total_ticks,
            edits,
            inventories,
            profiles,
            accounts,
            whitelist,
            bans,
            muted,
            server_secret,
            server_pub,
            clients: Vec::new(),
            next_id: 1,
            max_players: max_players.clamp(1, MAX_PLAYERS),
            save_path,
            dirty_save,
            time_dirty: false,
            last_save: Instant::now(),
            motd: motd.chars().take(MAX_MOTD_LEN).collect(),
            tick: 0,
            settings,
            weather_kind,
            weather_override: None,
            shutdown,
            console_rx,
            lan_players,
            last_tick_ms: 0,
            last_tick_warn: None,
            teams: HashMap::new(),
            containers,
            drops,
            next_drop_id,
            mob_snapshot: None,
            host_id: None,
            pending_block_broadcasts: VecDeque::new(),
        })
    }

    fn joined_count(&self) -> usize {
        self.clients.iter().filter(|c| c.joined && !c.closing).count()
    }

    fn ready_count(&self) -> usize {
        self.clients.iter().filter(|c| c.joined && c.ready && !c.closing).count()
    }

    fn world_state(&self) -> ServerWorldState {
        ServerWorldState {
            time: self.world_time,
            weather_kind: self.weather_kind,
            difficulty: self.settings.difficulty.min(3),
            pvp: self.settings.pvp,
            spawn_protection: self.settings.spawn_protection,
        }
    }

    fn accept_clients(&mut self) {
        loop {
            match self.listener.accept() {
                Ok((stream, addr)) => {
                    if self.clients.len() >= self.max_players + 32 {
                        let _ = stream.set_nonblocking(true);
                        let mut c = ClientConn::new(stream, addr.to_string());
                        c.queue_error_close("servidor lleno");
                        self.clients.push(c);
                        continue;
                    }
                    let _ = stream.set_nonblocking(true);
                    let _ = stream.set_nodelay(true);
                    self.clients.push(ClientConn::new(stream, addr.to_string()));
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
    }

    fn queue_to_ready(&mut self, msg_type: u8, payload: &[u8]) {
        for c in self.clients.iter_mut() {
            if c.joined && c.ready && !c.closing {
                c.queue_frame(msg_type, payload);
            }
        }
    }

    fn queue_to_all_ready_except(&mut self, except_id: u32, msg_type: u8, payload: &[u8]) {
        for c in self.clients.iter_mut() {
            if c.joined && c.ready && !c.closing && c.id != except_id {
                c.queue_frame(msg_type, payload);
            }
        }
    }

    fn reject_client(&mut self, ci: usize, msg: &str) {
        if ci < self.clients.len() {
            self.clients[ci].queue_error_close(msg);
        }
    }

    fn read_clients(&mut self) {
        let mut i = 0usize;
        while i < self.clients.len() {
            if self.clients[i].closing {
                i += 1;
                continue;
            }
            let mut io_close = false;
            {
                let c = &mut self.clients[i];
                let mut tmp = [0u8; 4096];
                loop {
                    match c.stream.read(&mut tmp) {
                        Ok(0) => {
                            io_close = true;
                            break;
                        }
                        Ok(n) => {
                            c.read_buf.extend_from_slice(&tmp[..n]);
                            if c.read_buf.len() > MAX_READ_BUF {
                                io_close = true;
                                break;
                            }
                            if n < tmp.len() {
                                break;
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => {
                            io_close = true;
                            break;
                        }
                    }
                }
            }
            if io_close {
                self.clients[i].closing = true;
                self.clients[i].closing_at = Some(Instant::now());
                self.clients[i].write_buf.clear();
                i += 1;
                continue;
            }
            // Procesa frames de a uno (C_HELLO puede activar el cifrado
            // para el siguiente frame ya presente en el buffer).
            loop {
                enum FrameStep {
                    NeedMore,
                    Bad,
                    Payload(Vec<u8>),
                }
                let step = {
                    let c = &mut self.clients[i];
                    if c.read_buf.len() < 2 {
                        FrameStep::NeedMore
                    } else {
                        let len = u16::from_le_bytes([c.read_buf[0], c.read_buf[1]]) as usize;
                        if len == 0 || len > MAX_FRAME {
                            FrameStep::Bad
                        } else if c.read_buf.len() < 2 + len {
                            FrameStep::NeedMore
                        } else {
                            let raw = c.read_buf[2..2 + len].to_vec();
                            c.read_buf.drain(..2 + len);
                            if c.secure {
                                match decrypt_wire_payload(&c.recv_key, &mut c.recv_ctr, &raw) {
                                    Some(pt) => FrameStep::Payload(pt),
                                    None => FrameStep::Bad,
                                }
                            } else {
                                FrameStep::Payload(raw)
                            }
                        }
                    }
                };
                match step {
                    FrameStep::NeedMore => break,
                    FrameStep::Bad => {
                        self.clients[i].closing = true;
                        self.clients[i].closing_at = Some(Instant::now());
                        self.clients[i].write_buf.clear();
                        break;
                    }
                    FrameStep::Payload(payload) => {
                        self.handle_client_frame(i, &payload);
                        if self.clients[i].closing {
                            break;
                        }
                    }
                }
            }
            i += 1;
        }
    }

    fn handle_client_frame(&mut self, ci: usize, payload: &[u8]) {
        let Some(&msg_type) = payload.first() else { return };
        let mut cur = Cursor::new(&payload[1..]);
        self.clients[ci].last_heard = Instant::now();
        if !self.clients[ci].joined {
            if !self.clients[ci].secure {
                match msg_type {
                    C_STATUS => {
                        let _req_proto = cur.u16();
                        let mut p = Vec::new();
                        p.extend_from_slice(&PROTOCOL_VERSION.to_le_bytes());
                        push_str(&mut p, env!("CARGO_PKG_VERSION"));
                        push_str(&mut p, &self.motd);
                        p.extend_from_slice(&(self.ready_count().min(u16::MAX as usize) as u16).to_le_bytes());
                        p.push(self.max_players.min(255) as u8);
                        p.extend_from_slice(&self.world_time.to_le_bytes());
                        p.push(self.settings.difficulty.min(3));
                        p.push(self.settings.whitelist as u8);
                        let c = &mut self.clients[ci];
                        c.queue_frame(S_STATUS, &p);
                        c.closing = true;
                        c.closing_at = Some(Instant::now());
                    }
                    C_HELLO => {
                        let Some(proto) = cur.u16() else {
                            self.reject_client(ci, "saludo inválido");
                            return;
                        };
                        let Some(client_version) = cur.string() else {
                            self.reject_client(ci, "saludo inválido (versión del cliente)");
                            return;
                        };
                        if proto != PROTOCOL_VERSION {
                            self.reject_client(
                                ci,
                                &format!(
                                    "protocolo incompatible: servidor MineRust v{} (protocolo v{}), cliente MineRust v{} (protocolo v{})",
                                    GAME_VERSION, PROTOCOL_VERSION, client_version, proto
                                ),
                            );
                            return;
                        }
                        if !versions_compatible(&client_version, GAME_VERSION) {
                            self.reject_client(
                                ci,
                                &version_mismatch_message(&client_version, GAME_VERSION),
                            );
                            return;
                        }
                        let Some(client_pub) = cur.array::<32>() else {
                            self.reject_client(ci, "saludo inválido (clave)");
                            return;
                        };
                        let Some(raw_name) = cur.string() else {
                            self.reject_client(ci, "saludo inválido (nombre)");
                            return;
                        };
                        if !cur.done() {
                            self.reject_client(ci, "saludo inválido");
                            return;
                        }
                        if self.joined_count() >= self.max_players {
                            self.reject_client(ci, "servidor lleno");
                            return;
                        }
                        let name = sanitize_name(&raw_name);
                        let Some(shared) = crypto::x25519(&self.server_secret, &client_pub) else {
                            self.reject_client(ci, "intercambio de claves inválido");
                            return;
                        };
                        let nonce = crypto::random_array::<16>();
                        let (c2s, s2c) = derive_session_keys(
                            &shared,
                            &nonce,
                            &client_pub,
                            &self.server_pub,
                        );
                        let mut kp = Vec::new();
                        kp.extend_from_slice(&PROTOCOL_VERSION.to_le_bytes());
                        push_str(&mut kp, GAME_VERSION);
                        kp.extend_from_slice(&self.server_pub);
                        kp.extend_from_slice(&nonce);
                        let c = &mut self.clients[ci];
                        // S_KEY va en claro (aún no hay claves activas en el cliente).
                        c.queue_frame(S_KEY, &kp);
                        c.secure = true;
                        c.recv_key = c2s;
                        c.send_key = s2c;
                        c.recv_ctr = 0;
                        c.send_ctr = 0;
                        c.pending_name = name;
                    }
                    _ => self.reject_client(ci, "se esperaba C_HELLO o C_STATUS"),
                }
                return;
            }
            if msg_type == C_AUTH {
                let Some(mode) = cur.u8() else {
                    self.reject_client(ci, "autenticación inválida");
                    return;
                };
                let Some(secret) = cur.string() else {
                    self.reject_client(ci, "autenticación inválida");
                    return;
                };
                if !cur.done() {
                    self.reject_client(ci, "autenticación inválida");
                    return;
                }
                self.authenticate(ci, mode, &secret);
            } else if msg_type == C_DISCONNECT {
                self.clients[ci].closing = true;
                self.clients[ci].closing_at = Some(Instant::now());
            } else {
                self.reject_client(ci, "se esperaba autenticación");
            }
            return;
        }
        if !self.clients[ci].ready {
            if msg_type == C_DISCONNECT {
                self.clients[ci].closing = true;
                self.clients[ci].closing_at = Some(Instant::now());
            }
            return;
        }
        match msg_type {
            C_STATE => {
                let Some(st) = read_state(&mut cur) else { return };
                if !cur.done() {
                    return;
                }
                let c = &mut self.clients[ci];
                let prev = c.state;
                let mut ok = true;
                if !c.first_state && st.dim == prev.dim {
                    let dx = st.x - prev.x;
                    let dz = st.z - prev.z;
                    let dy = st.y - prev.y;
                    let horiz = (dx * dx + dz * dz).sqrt();
                    if !horiz.is_finite() || horiz > 24.0 || dy.abs() > 64.0 {
                        ok = false;
                    }
                }
                if ok {
                    c.first_state = false;
                    c.state = st;
                } else {
                    let mut p = Vec::new();
                    push_state(&mut p, &prev);
                    c.queue_frame(S_CORRECT, &p);
                }
            }
            C_BLOCK => {
                let Some(mut e) = parse_edit(&mut cur) else { return };
                if !cur.done() {
                    return;
                }
                if e.y < 0 || e.y >= NET_WORLD_HEIGHT || e.block > MAX_BLOCK_ID || e.variant > 15 || e.dim > 2 {
                    self.send_edit_result_to(ci, S_BLOCK_REJECT, &e);
                    return;
                }
                let (st, role) = {
                    let c = &self.clients[ci];
                    (c.state, c.role)
                };
                if e.dim != st.dim {
                    self.send_edit_result_to(ci, S_BLOCK_REJECT, &e);
                    return;
                }
                let dx = (e.x as f32 + 0.5) - st.x;
                let dy = (e.y as f32 + 0.5) - st.y;
                let dz = (e.z as f32 + 0.5) - st.z;
                if (dx * dx + dy * dy + dz * dz).sqrt() > 12.0 {
                    self.send_system_to(ci, "Edición rechazada: fuera de alcance.");
                    self.send_edit_result_to(ci, S_BLOCK_REJECT, &e);
                    return;
                }
                let radius = self.settings.spawn_protection as i32;
                if e.dim == 0
                    && radius > 0
                    && !role.at_least(Role::Mod)
                    && (e.x - 96).abs() <= radius
                    && (e.z - 96).abs() <= radius
                {
                    if self.clients[ci].last_protect_msg.elapsed() > Duration::from_secs(2) {
                        self.clients[ci].last_protect_msg = Instant::now();
                        self.send_system_to(
                            ci,
                            "El spawn está protegido (33x33): pide a un admin que construya aquí.",
                        );
                    }
                    self.send_edit_result_to(ci, S_BLOCK_REJECT, &e);
                    return;
                }
                let rate_limited = {
                    let c = &mut self.clients[ci];
                    if c.edit_window_start.elapsed() >= Duration::from_secs(1) {
                        c.edit_window_start = Instant::now();
                        c.edits_in_window = 0;
                    }
                    c.edits_in_window = c.edits_in_window.saturating_add(1);
                    c.edits_in_window > 250
                };
                if rate_limited {
                    self.send_edit_result_to(ci, S_BLOCK_REJECT, &e);
                    return;
                }
                let key = (e.dim, e.x, e.y, e.z);
                let se = StoredEdit { block: e.block, variant: e.variant };
                if self.edits.get(&key).copied() == Some(se) {
                    self.send_edit_result_to(ci, S_BLOCK_ACK, &e);
                    return;
                }
                self.edits.insert(key, se);
                self.dirty_save = true;
                self.clients[ci].last_heard = Instant::now();
                if let Some(c) = self.containers.get(&(e.x, e.y, e.z)) {
                    if c.expected_block() != e.block {
                        self.remove_container_at((e.x, e.y, e.z));
                    }
                }
                let mut p = Vec::new();
                e.variant = e.variant.min(15);
                push_edit(&mut p, &e);
                let id = self.clients[ci].id;
                self.queue_to_all_ready_except(id, S_BLOCK, &p);
                self.send_edit_result_to(ci, S_BLOCK_ACK, &e);
            }
            C_PLAYER_ATTACK => {
                let Some(req) = decode_player_attack(&payload[1..]) else {
                    return;
                };
                if !self.settings.pvp {
                    return;
                }
                let Some(att) = self.clients.get(ci) else { return };
                if !att.joined || !att.ready || att.closing {
                    return;
                }
                let attacker_id = att.id;
                let attacker = att.state;
                if req.target == attacker_id || req.target == 0 {
                    return;
                }
                let Some(ti) = self.clients.iter().position(|c| {
                    c.id == req.target && c.joined && c.ready && !c.closing
                }) else {
                    return;
                };
                let target = self.clients[ti].state;
                if target.dim != attacker.dim || target.flags & FLAG_CREATIVE != 0 {
                    return;
                }
                if !player_attack_in_reach(attacker, target) {
                    return;
                }
                let dx = target.x - attacker.x;
                let dz = target.z - attacker.z;
                let len = (dx * dx + dz * dz).sqrt();
                let (kx, kz) = if len.is_finite() && len > 1e-4 {
                    (dx / len, dz / len)
                } else {
                    (attacker.yaw.sin(), -attacker.yaw.cos())
                };
                let hit = NetPlayerHit {
                    attacker: attacker_id,
                    target: req.target,
                    damage: req.damage,
                    kx,
                    kz,
                    knockback: req.knockback,
                    fire_aspect: req.fire_aspect,
                }
                .sanitized();
                let p = encode_player_hit(&hit);
                self.queue_to_ready(S_PLAYER_HIT, &p);
            }
            C_CHAT => {
                let Some(raw) = cur.string() else { return };
                if !cur.done() {
                    return;
                }
                let text: String = raw
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(MAX_CHAT_LEN)
                    .collect();
                let text = text.trim().to_string();
                if text.is_empty() {
                    return;
                }
                let name = self.clients[ci].name.clone();
                if self.muted.contains(&name) {
                    self.send_system_to(ci, "Estás silenciado; no puedes usar el chat.");
                    return;
                }
                if text.starts_with('/') {
                    self.handle_chat_command(ci, &text);
                } else {
                    let id = self.clients[ci].id;
                    println!("[chat] {}: {}", name, text);
                    let p = chat_payload(id, &text);
                    self.queue_to_ready(S_CHAT, &p);
                }
            }
            C_INVENTORY => {
                let Some(inv) = read_net_inventory(&mut cur) else { return };
                if !cur.done() {
                    return;
                }
                let name = self.clients[ci].name.clone();
                let inv = inv.sanitized();
                if inv.is_empty() {
                    if self.inventories.remove(&name).is_some() {
                        self.dirty_save = true;
                    }
                } else if self.inventories.get(&name) != Some(&inv) {
                    self.inventories.insert(name, inv);
                    self.dirty_save = true;
                }
            }
            C_TELEPORT => {
                let (Some(x), Some(y), Some(z), Some(dim)) =
                    (cur.f32(), cur.f32(), cur.f32(), cur.u8())
                else {
                    return;
                };
                if !cur.done() || dim > 2 {
                    return;
                }
                let mut st = self.clients[ci].state;
                if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                    return;
                }
                st.x = x.clamp(-1_000_000.0, 1_000_000.0);
                st.y = y.clamp(-1024.0, 1024.0);
                st.z = z.clamp(-1_000_000.0, 1_000_000.0);
                st.dim = dim;
                let c = &mut self.clients[ci];
                c.state = st;
                c.first_state = false;
            }
            C_PLAYER => {
                let Some(mut prof) = read_profile(&mut cur) else { return };
                if !cur.done() {
                    return;
                }
                let c = &self.clients[ci];
                prof.x = c.state.x;
                prof.y = c.state.y;
                prof.z = c.state.z;
                prof.dim = c.state.dim;
                let prof = prof.sanitized();
                let name = c.name.clone();
                if self.profiles.get(&name).copied() != Some(prof) {
                    self.profiles.insert(name, prof);
                    self.dirty_save = true;
                }
            }
            C_SLEEP => {
                if !cur.done() {
                    return;
                }
                if self.world_time != 0 {
                    self.world_time = 0;
                    self.time_dirty = true;
                    let name = self.clients[ci].name.clone();
                    println!("[servidor] {} durmió: amanece (tick 0)", name);
                    let msg = format!("{} durmió; amanece en el mundo.", name);
                    let p = chat_payload(0, &msg);
                    self.queue_to_ready(S_CHAT, &p);
                    let wp = world_payload(&self.world_state());
                    self.queue_to_ready(S_WORLD, &wp);
                }
            }
            C_CONTAINER => {
                let Some(c) = read_container(&mut cur) else { return };
                if !cur.done() {
                    return;
                }
                let c = c.sanitized();
                if !c.valid() || c.pos().1 < 0 || c.pos().1 >= NET_WORLD_HEIGHT {
                    return;
                }
                let pos = c.pos();
                // Un invitado no puede inventar contenedores en terreno
                // arbitrario: un contenedor NUEVO debe corresponder a una
                // edición de bloque conocida del tipo esperado (el
                // anfitrión sí puede registrarlos, p.ej. cofres naturales).
                if !self.containers.contains_key(&pos) {
                    let sender_is_host = self
                        .clients
                        .get(ci)
                        .map(|cl| self.host_id == Some(cl.id))
                        .unwrap_or(false);
                    let has_expected_edit = self.edits.iter().any(|(&(_, x, y, z), se)| {
                        (x, y, z) == pos && se.block == c.expected_block()
                    });
                    if !sender_is_host && !has_expected_edit {
                        return;
                    }
                }
                if let Some(c)=self.check_container_block(pos, &c) {
                    if self.containers.get(&pos) != Some(&c) {
                        self.containers.insert(pos, c.clone());
                        self.dirty_save = true;
                        let p = container_payload(&c);
                        self.queue_to_ready(S_CONTAINER, &p);
                    }
                }
            }
            C_CONTAINER_REMOVE => {
                let (Some(x), Some(y), Some(z)) = (cur.i32(), cur.i32(), cur.i32()) else {
                    return;
                };
                if !cur.done() {
                    return;
                }
                self.remove_container_at((x, y, z));
            }
            C_DROP_SPAWN => {
                let Some(mut d) = read_drop_body(&mut cur) else { return };
                if !cur.done() || !d.valid() {
                    return;
                }
                let st = self.clients[ci].state;
                if d.dim != st.dim {
                    return;
                }
                let dx = d.x - st.x;
                let dy = d.y - st.y;
                let dz = d.z - st.z;
                if !dx.is_finite()
                    || !dy.is_finite()
                    || !dz.is_finite()
                    || dx.abs() > 64.0
                    || dy.abs() > 64.0
                    || dz.abs() > 64.0
                {
                    return;
                }
                {
                    let c = &mut self.clients[ci];
                    if c.drop_window_start.elapsed() >= Duration::from_secs(1) {
                        c.drop_window_start = Instant::now();
                        c.drops_in_window = 0;
                    }
                    c.drops_in_window = c.drops_in_window.saturating_add(1);
                    if c.drops_in_window > 256 {
                        return;
                    }
                }
                let id = self.next_drop_id;
                self.next_drop_id = self.next_drop_id.wrapping_add(1).max(1);
                d.id = id;
                d.pickup_delay = d.pickup_delay.min(5.0);
                self.drops.insert(id, d.clone());
                self.dirty_save = true;
                let p = drop_payload(&d);
                self.queue_to_ready(S_DROP_SPAWN, &p);
            }
            C_DROP_PICK => {
                let (Some(id), Some(remaining)) = (cur.u32(), cur.u8()) else {
                    return;
                };
                if !cur.done() {
                    return;
                }
                let Some(d) = self.drops.get(&id).cloned() else { return };
                let st = self.clients[ci].state;
                let dx = d.x - st.x;
                let dz = d.z - st.z;
                if d.dim != st.dim
                    || d.pickup_delay > 0.0
                    || !dx.is_finite()
                    || !dz.is_finite()
                    || (dx * dx + dz * dz).sqrt() > 4.0
                {
                    return;
                }
                if remaining > 0 && remaining < d.count {
                    if let Some(cur_d) = self.drops.get_mut(&id) {
                        cur_d.count = remaining;
                        let updated = cur_d.clone();
                        self.dirty_save = true;
                        let p = drop_payload(&updated);
                        self.queue_to_ready(S_DROP_SPAWN, &p);
                    }
                } else {
                    self.drops.remove(&id);
                    self.dirty_save = true;
                    let mut p = Vec::with_capacity(4);
                    p.extend_from_slice(&id.to_le_bytes());
                    self.queue_to_ready(S_DROP_REMOVE, &p);
                }
            }
            C_MOB_SNAPSHOT => {
                let Some(id) = self.clients.get(ci).map(|c| c.id) else { return };
                if self.host_id != Some(id) {
                    return;
                }
                let data = payload[1..].to_vec();
                if data.is_empty() || data.len() > 60_000 || decode_mob_snapshot(&data).is_none() {
                    return;
                }
                self.mob_snapshot = Some(data.clone());
                self.queue_to_all_ready_except(id, S_MOB_SNAPSHOT, &data);
            }
            C_MOB_ACTION => {
                let Some(id) = self.clients.get(ci).map(|c| c.id) else { return };
                if Some(id) == self.host_id {
                    return;
                }
                let data = payload[1..].to_vec();
                if data.is_empty() || data.len() > 128 || decode_mob_action(&data).is_none() {
                    return;
                }
                if let Some(host_id) = self.host_id {
                    for c in self.clients.iter_mut() {
                        if c.id == host_id && c.joined && c.ready && !c.closing {
                            c.queue_frame(S_MOB_ACTION, &data);
                            break;
                        }
                    }
                }
            }
            C_DISCONNECT => {
                self.clients[ci].closing = true;
                self.clients[ci].closing_at = Some(Instant::now());
            }
            _ => {}
        }
    }

    fn send_edit_result_to(&mut self, ci: usize, msg_type: u8, e: &BlockEdit) {
        let Some(c) = self.clients.get_mut(ci) else { return };
        let mut p = Vec::with_capacity(12);
        push_edit(&mut p, e);
        c.queue_frame(msg_type, &p);
    }

    fn send_system_to(&mut self, ci: usize, text: &str) {
        if let Some(c) = self.clients.get_mut(ci) {
            let p = chat_payload(0, text);
            c.queue_frame(S_CHAT, &p);
        }
    }

    fn finish_join(&mut self, ci: usize) {
        if ci >= self.clients.len() {
            return;
        }
        if !self.clients[ci].joined || self.clients[ci].ready || self.clients[ci].closing {
            return;
        }
        let container_payloads: Vec<Vec<u8>> = {
            let mut keys: Vec<&(i32, i32, i32)> = self.containers.keys().collect();
            keys.sort();
            keys.into_iter().map(|k| container_payload(&self.containers[k])).collect()
        };
        let drop_payloads: Vec<Vec<u8>> = {
            let mut ids: Vec<&u32> = self.drops.keys().collect();
            ids.sort();
            ids.into_iter().map(|id| drop_payload(&self.drops[id])).collect()
        };
        let mob_snap = self.mob_snapshot.clone();
        {
            let c = &mut self.clients[ci];
            c.pending_edits.clear();
            c.pending_edits.shrink_to_fit();
            c.pending_edit_idx = 0;
            c.queue_frame(S_READY, &[]);
            c.ready = true;
            let rules = format!(
                "Bienvenido/a, {}. Normas: respeto, sin grief ni robos; spawn 33x33 protegido. Objetivo: madera, herramientas y refugio. T: chat; /help: comandos.",
                c.name
            );
            let p = chat_payload(0, &rules);
            c.queue_frame(S_CHAT, &p);
            let host_me = self.host_id == Some(c.id);
            c.queue_frame(S_HOST, &[host_me as u8]);
            for p in &container_payloads {
                c.queue_frame(S_CONTAINER, p);
            }
            for p in &drop_payloads {
                c.queue_frame(S_DROP_SPAWN, p);
            }
            if let Some(bytes) = mob_snap {
                if bytes.len() <= 60_000 {
                    c.queue_frame(S_MOB_SNAPSHOT, &bytes);
                }
            }
        }
        self.lan_players.store(self.joined_count().min(u16::MAX as usize) as u16, Ordering::Relaxed);
    }

    fn authenticate(&mut self, ci: usize, mode: u8, secret: &str) {
        let name = self.clients[ci].pending_name.clone();
        if self
            .clients
            .iter()
            .enumerate()
            .any(|(j, c)| j != ci && c.joined && !c.closing && c.name == name)
        {
            self.reject_client(ci, "ya hay un jugador conectado con ese nombre");
            return;
        }
        if let Some(reason) = self.bans.get(&name) {
            self.reject_client(ci, &format!("estás expulsado: {}", reason));
            return;
        }
        let existing = self.accounts.get(&name).cloned();
        let mut token_return = String::new();
        let mut new_account = false;
        let account_raw_id: [u8; 16];
        let role;
        match existing {
            Some(acc) => {
                if secret.len() > MAX_PASSWORD_LEN && mode == 1 {
                    self.reject_client(ci, "contraseña demasiado larga");
                    return;
                }
                let ok = match mode {
                    0 => match token_hash(secret) {
                        Some(h) => acc
                            .token_hash
                            .map(|stored| crypto::constant_time_eq(&h, &stored))
                            .unwrap_or(false),
                        None => false,
                    },
                    1 => match (acc.password_salt, acc.password_hash) {
                        (Some(salt), Some(stored)) => {
                            let h = password_hash(secret, &salt);
                            crypto::constant_time_eq(&h, &stored)
                        }
                        _ => false,
                    },
                    2 => false,
                    _ => false,
                };
                if !ok {
                    let msg = match mode {
                        0 => "token de dispositivo no válido; usa la contraseña o pide al admin /reset <nombre>".to_string(),
                        1 => {
                            if acc.password_hash.is_none() {
                                format!("la cuenta '{}' no tiene contraseña; usa la misma instalación o pide al admin /reset {}", name, name)
                            } else {
                                "contraseña incorrecta".to_string()
                            }
                        }
                        2 => format!(
                            "el nombre '{}' ya está registrado; escribe su contraseña o usa la misma instalación (o pide al admin /reset {})",
                            name, name
                        ),
                        _ => "método de autenticación desconocido".to_string(),
                    };
                    self.reject_client(ci, &msg);
                    return;
                }
                role = acc.role;
                account_raw_id = acc.id;
                if self.settings.whitelist
                    && self.settings.enforce_whitelist
                    && !self.whitelist.contains(&name)
                    && !role.at_least(Role::Admin)
                {
                    self.reject_client(ci, "no estás en la lista blanca del servidor");
                    return;
                }
                if mode == 1 {
                    let tok = crypto::hex_encode(&crypto::random_array::<32>());
                    if let Some(h) = token_hash(&tok) {
                        if let Some(a) = self.accounts.get_mut(&name) {
                            a.token_hash = Some(h);
                        }
                    }
                    token_return = tok;
                    self.dirty_save = true;
                }
            }
            None => {
                if self.settings.whitelist
                    && self.settings.enforce_whitelist
                    && !self.whitelist.contains(&name)
                {
                    self.reject_client(ci, "no estás en la lista blanca del servidor");
                    return;
                }
                if mode == 1 && secret.len() > MAX_PASSWORD_LEN {
                    self.reject_client(ci, "contraseña demasiado larga");
                    return;
                }
                let is_first_owner = !self.accounts.values().any(|a| a.role == Role::Owner);
                role = if is_first_owner { Role::Owner } else { Role::Player };
                let mut acc = Account::new(role);
                let token = crypto::hex_encode(&crypto::random_array::<32>());
                acc.token_hash = token_hash(&token);
                if mode == 1 {
                    let salt = crypto::random_array::<16>();
                    let hash = password_hash(secret, &salt);
                    acc.password_salt = Some(salt);
                    acc.password_hash = Some(hash);
                }
                account_raw_id = acc.id;
                self.accounts.insert(name.clone(), acc);
                token_return = token;
                new_account = true;
                self.dirty_save = true;
                if !self.inventories.contains_key(&name) {
                    self.inventories.insert(name.clone(), starter_kit_inventory());
                }
                println!(
                    "[servidor] nueva cuenta '{}' (rol={}, id={})",
                    name,
                    role.name(),
                    crypto::hex_encode(&account_raw_id)
                );
            }
        }
        let profile_opt = self.profiles.get(&name).copied();
        let profile_initialized = profile_opt.is_some();
        let profile = profile_opt.unwrap_or_default();
        let inventory = self
            .inventories
            .get(&name)
            .cloned()
            .unwrap_or_else(NetInventory::empty)
            .sanitized();
        let session_id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let color = player_color(session_id);
        // El primer propietario que entra es el anfitrión autoritativo de
        // la simulación de mobs (si ya hay uno, este no).
        let live_host = self
            .host_id
            .map(|h| self.clients.iter().any(|c| c.joined && !c.closing && c.id == h))
            .unwrap_or(false);
        let is_host = if !live_host {
            // El primer jugador listo es el anfitrión autoritativo aunque su
            // cuenta sea de rol jugador: el mundo nunca queda sin simulación.
            self.host_id = Some(session_id);
            true
        } else {
            false
        };
        let mut st = PlayerNetState::default();
        if profile_initialized {
            st.x = profile.x;
            st.y = profile.y;
            st.z = profile.z;
            st.dim = profile.dim;
        }
        let world = self.world_state();
        let info = WelcomeInfo {
            server_version: GAME_VERSION.to_string(),
            protocol: PROTOCOL_VERSION,
            player_id: session_id,
            account_id: crypto::hex_encode(&account_raw_id),
            seed: self.seed,
            world_time: self.world_time,
            max_players: self.max_players.min(255) as u8,
            motd: self.motd.clone(),
            name: name.clone(),
            inventory,
            role,
            token: token_return,
            profile_initialized,
            profile,
            world,
            new_account,
            is_host,
        };
        let others: Vec<(u32, String, [u8; 3])> = self
            .clients
            .iter()
            .enumerate()
            .filter(|(j, c)| *j != ci && c.joined && c.ready && !c.closing)
            .map(|(_, c)| (c.id, c.name.clone(), c.color))
            .collect();
        let mut pending: Vec<BlockEdit> = self
            .edits
            .iter()
            .map(|(&(dim, x, y, z), &se)| BlockEdit {
                x,
                y,
                z,
                block: se.block,
                variant: se.variant,
                dim,
            })
            .collect();
        pending.sort_by_key(|e| (e.dim, e.x, e.y, e.z));
        let pending_len = pending.len();
        {
            let c = &mut self.clients[ci];
            c.joined = true;
            c.ready = false;
            c.id = session_id;
            c.account_id = account_raw_id;
            c.name = name.clone();
            c.role = role;
            c.color = color;
            c.state = st;
            c.first_state = !profile_initialized;
            c.pending_name.clear();
            c.pending_edits = pending;
            c.pending_edit_idx = 0;
            c.queue_frame(S_WELCOME, &welcome_payload(&info));
            for (oid, oname, ocolor) in &others {
                c.queue_frame(S_JOIN, &join_payload(*oid, *ocolor, oname));
            }
            c.queue_frame(S_WORLD, &world_payload(&world));
        }
        let self_join = join_payload(session_id, color, &name);
        for c in self.clients.iter_mut() {
            if c.joined && c.ready && !c.closing && c.id != session_id {
                c.queue_frame(S_JOIN, &self_join);
            }
        }
        println!(
            "[servidor] {} conectó desde {} (rol={}, cuenta={}, {} ediciones por enviar)",
            name,
            self.clients[ci].peer,
            role.name(),
            crypto::hex_encode(&account_raw_id),
            pending_len
        );
        if self.clients[ci].pending_edits.is_empty() {
            self.finish_join(ci);
        }
        self.lan_players.store(self.joined_count().min(u16::MAX as usize) as u16, Ordering::Relaxed);
    }

    fn pump_joining_clients(&mut self) {
        for i in 0..self.clients.len() {
            let done = {
                let c = &mut self.clients[i];
                if !c.joined || c.ready || c.closing {
                    continue;
                }
                let mut budget = 4usize;
                while c.write_buf.len() < 64 * 1024
                    && budget > 0
                    && c.pending_edit_idx < c.pending_edits.len()
                {
                    let end = (c.pending_edit_idx + EDITS_PER_BATCH).min(c.pending_edits.len());
                    let payload = encode_edits(&c.pending_edits[c.pending_edit_idx..end]);
                    c.queue_frame(S_EDITS, &payload);
                    c.pending_edit_idx = end;
                    budget -= 1;
                }
                c.pending_edit_idx >= c.pending_edits.len()
            };
            if done {
                self.finish_join(i);
            }
        }
    }

    fn find_client_index(&self, name: &str) -> Option<usize> {
        self.clients.iter().position(|c| {
            c.joined
                && !c.closing
                && c.name.eq_ignore_ascii_case(name)
        })
    }

    fn kick_by_name(&mut self, name: &str, reason: &str) -> Result<String, String> {
        let idx = self
            .find_client_index(name)
            .ok_or_else(|| format!("'{}' no está conectado", name))?;
        let msg = if reason.trim().is_empty() {
            "Has sido expulsado del servidor.".to_string()
        } else {
            format!("Has sido expulsado: {}", reason.trim())
        };
        self.clients[idx].queue_error_close(&msg);
        let who = self.clients[idx].name.clone();
        println!("[servidor] expulsado {} ({})", who, reason);
        Ok(format!("'{}' expulsado", who))
    }

    fn ban_by_name(&mut self, name: &str, reason: &str) -> Result<String, String> {
        let n = sanitize_name(name);
        let why = if reason.trim().is_empty() {
            "baneado por el administrador".to_string()
        } else {
            reason.trim().chars().take(160).collect()
        };
        self.bans.insert(n.clone(), why.clone());
        self.dirty_save = true;
        let _ = self.kick_by_name(&n, &format!("baneado: {}", why));
        println!("[servidor] baneado {} ({})", n, why);
        Ok(format!("'{}' baneado ({})", n, why))
    }

    fn pardon_by_name(&mut self, name: &str) -> Result<String, String> {
        let n = sanitize_name(name);
        if self.bans.remove(&n).is_some() {
            self.dirty_save = true;
            Ok(format!("'{}' perdonado; ya puede entrar", n))
        } else {
            Err(format!("'{}' no estaba baneado", n))
        }
    }

    fn set_role_by_name(&mut self, name: &str, role: Role) -> Result<String, String> {
        let n = sanitize_name(name);
        let Some(acc) = self.accounts.get_mut(&n) else {
            return Err(format!("la cuenta '{}' no existe (debe conectarse al menos una vez)", n));
        };
        acc.role = role;
        self.dirty_save = true;
        if let Some(i) = self.find_client_index(&n) {
            self.clients[i].role = role;
        }
        println!("[servidor] rol de '{}' -> {}", n, role.name());
        Ok(format!("'{}' ahora es {}", n, role.name()))
    }

    fn mute_by_name(&mut self, name: &str, mute: bool) -> Result<String, String> {
        let n = sanitize_name(name);
        if mute {
            self.muted.insert(n.clone());
        } else {
            self.muted.remove(&n);
        }
        self.dirty_save = true;
        println!("[servidor] {} {}", if mute { "silenciado" } else { "desilenciado" }, n);
        Ok(format!("'{}' {}", n, if mute { "silenciado" } else { "puede hablar de nuevo" }))
    }

    fn execute_whitelist_action(&mut self, arg: &str) -> Result<String, String> {
        let arg = arg.trim();
        if arg.is_empty() {
            let mut names: Vec<&String> = self.whitelist.iter().collect();
            names.sort();
            return Ok(format!(
                "whitelist={} enforce={} jugadores=[{}]",
                self.settings.whitelist,
                self.settings.enforce_whitelist,
                names.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
            ));
        }
        let mut it = arg.split_whitespace();
        let sub = it.next().unwrap_or("").to_ascii_lowercase();
        match sub.as_str() {
            "on" => {
                self.settings.whitelist = true;
                Ok("lista blanca ACTIVADA".into())
            }
            "off" => {
                self.settings.whitelist = false;
                Ok("lista blanca DESACTIVADA".into())
            }
            "add" => {
                let n = sanitize_name(&it.collect::<Vec<_>>().join(" "));
                self.whitelist.insert(n.clone());
                self.dirty_save = true;
                Ok(format!("'{}' añadido a la lista blanca", n))
            }
            "remove" | "del" => {
                let n = sanitize_name(&it.collect::<Vec<_>>().join(" "));
                if self.whitelist.remove(&n) {
                    self.dirty_save = true;
                    Ok(format!("'{}' quitado de la lista blanca", n))
                } else {
                    Err(format!("'{}' no estaba en la lista blanca", n))
                }
            }
            "list" => {
                let mut names: Vec<&String> = self.whitelist.iter().collect();
                names.sort();
                Ok(format!(
                    "lista blanca ({}): {}",
                    names.len(),
                    names.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
                ))
            }
            _ => Err("uso: whitelist [on|off|add <nombre>|remove <nombre>|list]".into()),
        }
    }

    fn save_now(&mut self, force: bool) -> Result<(), String> {
        let Some(path) = self.save_path.clone() else {
            self.dirty_save = false;
            self.time_dirty = false;
            return Ok(());
        };
        if !force && !self.dirty_save && !self.time_dirty {
            return Ok(());
        }
        save_server_world(
            &path,
            self.seed,
            self.world_time,
            self.total_ticks,
            self.settings.difficulty,
            self.settings.pvp,
            &self.edits,
            &self.inventories,
            &self.profiles,
            &self.accounts,
            &self.whitelist,
            &self.bans,
            &self.muted,
            &self.server_secret,
            &self.containers,
            &self.drops,
            self.settings.backup_count,
        )?;
        self.dirty_save = false;
        self.time_dirty = false;
        self.last_save = Instant::now();
        Ok(())
    }

    fn backup_now(&mut self) -> Result<String, String> {
        let Some(path) = self.save_path.clone() else {
            return Err("servidor sin guardado (--no-save)".into());
        };
        self.save_now(true)?;
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let dst = PathBuf::from(format!("{}.snapshot-{}", path.display(), secs));
        std::fs::copy(&path, &dst).map_err(|e| e.to_string())?;
        println!("[servidor] copia de seguridad creada: '{}'", dst.display());
        Ok(format!("Copia de seguridad: '{}'", dst.display()))
    }

    fn restore_from(&mut self, src: &str) -> Result<String, String> {
        let Some(path) = self.save_path.clone() else {
            return Err("servidor sin guardado (--no-save)".into());
        };
        let src = src.trim();
        let from = if src.is_empty() || src.eq_ignore_ascii_case("latest") || src.eq_ignore_ascii_case("bak") {
            PathBuf::from(format!("{}.bak", path.display()))
        } else {
            PathBuf::from(src)
        };
        let save = load_server_save(&from)
            .map_err(|e| format!("no se pudo cargar '{}': {}", from.display(), e))?
            .ok_or_else(|| format!("no existe '{}'", from.display()))?;
        std::fs::copy(&from, &path).map_err(|e| e.to_string())?;
        self.seed = save.seed;
        self.world_time = save.world_time;
        self.total_ticks = save.total_ticks;
        self.edits = save.edits;
        self.pending_block_broadcasts.clear();
        self.inventories = save.inventories;
        self.profiles = save.profiles;
        self.accounts = save.accounts;
        self.whitelist = save.whitelist;
        self.bans = save.bans;
        self.muted = save.muted;
        self.containers = save.containers;
        self.drops = save.drops;
        self.next_drop_id = self
            .drops
            .keys()
            .max()
            .copied()
            .unwrap_or(0)
            .saturating_add(1)
            .max(1);
        self.mob_snapshot = None;
        self.settings.difficulty = save.difficulty.min(3);
        self.settings.pvp = save.pvp;
        // La clave del servidor actual se conserva para no romper la
        // confianza (TOFU) de los clientes conectados.
        self.dirty_save = false;
        self.time_dirty = false;
        self.weather_kind = weather_kind_at(self.seed, self.total_ticks);
        for i in 0..self.clients.len() {
            if self.clients[i].joined && !self.clients[i].closing {
                self.clients[i].queue_error_close("Servidor restaurado desde una copia; reconecta.");
            }
        }
        println!("[servidor] estado restaurado desde '{}'", from.display());
        Ok(format!("Estado restaurado desde '{}'", from.display()))
    }

    fn handle_chat_command(&mut self, ci: usize, text: &str) {
        let (name, role, id) = {
            let c = &self.clients[ci];
            (c.name.clone(), c.role, c.id)
        };
        let body = text.trim_start_matches('/').trim();
        let (cmd_raw, rest) = match body.split_once(char::is_whitespace) {
            Some((a, b)) => (a, b.trim()),
            None => (body, ""),
        };
        let cmd = cmd_raw.to_ascii_lowercase();
        let need = |min: Role| role.at_least(min);
        let reply = |s: &mut Self, msg: String| s.send_system_to(ci, &msg);
        match cmd.as_str() {
            "help" => {
                let msg = "Comandos: /help, /list, /seed, /motd, /me <texto>, /msg <jugador> <texto>, /team <create|join|leave|list>, /t <mensaje>, /time [get|set <tick>|add <n>], /weather <clear|rain|storm>, /tp <jugador> <x> <y> <z>, /place <archivo.mcstruct> <x> <z>, /kick <jugador> [motivo], /mute, /unmute, /ban, /pardon, /op <nombre> [rol], /deop, /whitelist, /save, /backup, /restore [copia], /stop.";
                reply(self, msg.into());
            }
            "list" => {
                let mut parts = Vec::new();
                for c in self.clients.iter().filter(|c| c.joined && c.ready && !c.closing) {
                    parts.push(format!("{} [{}]", c.name, c.role.name()));
                }
                reply(self, format!("Jugadores ({}): {}", parts.len(), parts.join(", ")));
            }
            "seed" => reply(self, format!("Semilla del mundo: {}", self.seed)),
            "motd" => reply(self, format!("MOTD: {}", self.motd)),
            "me" => {
                if rest.is_empty() {
                    reply(self, "Uso: /me <acción>".into());
                } else {
                    let text = format!("* {} {}", name, rest.chars().take(MAX_CHAT_LEN).collect::<String>());
                    println!("[chat] {}", text);
                    let p = chat_payload(0, &text);
                    self.queue_to_ready(S_CHAT, &p);
                }
            }
            "msg" | "tell" | "w" | "whisper" => {
                let mut it = rest.splitn(2, char::is_whitespace);
                let target = it.next().unwrap_or("");
                let msg = it.next().unwrap_or("").trim();
                if target.is_empty() || msg.is_empty() {
                    reply(self, "Uso: /msg <jugador> <texto>".into());
                } else if let Some(ti) = self.find_client_index(target) {
                    let target_name = self.clients[ti].name.clone();
                                        let msg: String = msg.chars().filter(|c| !c.is_control()).take(MAX_CHAT_LEN).collect();
                    let to_target = chat_payload(id, &format!("[privado] {}", msg));
                    self.clients[ti].queue_frame(S_CHAT, &to_target);
                    let to_sender = chat_payload(0, &format!("[privado -> {}] {}", target_name, msg));
                    self.clients[ci].queue_frame(S_CHAT, &to_sender);
                    println!("[chat] {} → {}: {}", name, target_name, msg);
                } else {
                    reply(self, format!("Jugador '{}' no conectado.", target));
                }
            }
            "team" => {
                let mut it = rest.splitn(2, char::is_whitespace);
                let sub = it.next().unwrap_or("").to_ascii_lowercase();
                let arg = it.next().unwrap_or("").trim();
                match sub.as_str() {
                    "create" | "join" => {
                        let team = sanitize_name(arg).chars().take(MAX_NAME_LEN).collect::<String>();
                        if arg.trim().is_empty() || team == "Jugador" && arg.trim().is_empty() {
                            reply(self, "Uso: /team create <nombre del equipo>".into());
                        } else {
                            self.teams.insert(name.clone(), team.clone());
                            reply(self, format!("Estás en el equipo '{}'. Usa /t <mensaje> para hablar solo con tu equipo.", team));
                        }
                    }
                    "leave" => {
                        if self.teams.remove(&name).is_some() {
                            reply(self, "Has dejado tu equipo.".into());
                        } else {
                            reply(self, "No estabas en ningún equipo.".into());
                        }
                    }
                    "list" | "" => {
                        if let Some(team) = self.teams.get(&name).cloned() {
                            let mut members: Vec<String> = self
                                .clients
                                .iter()
                                .filter(|c| c.joined && !c.closing && self.teams.get(&c.name) == Some(&team))
                                .map(|c| c.name.clone())
                                .collect();
                            members.sort();
                            reply(self, format!("Equipo '{}': {}", team, if members.is_empty() { name.clone() } else { members.join(", ") }));
                        } else {
                            reply(self, "No estás en ningún equipo. Usa /team create <nombre> o /team join <nombre>.".into());
                        }
                    }
                    _ => reply(self, "Uso: /team <create|join|leave|list> [nombre]".into()),
                }
            }
            "t" | "teammsg" => {
                let Some(team) = self.teams.get(&name).cloned() else {
                    reply(self, "No estás en un equipo. Usa /team create <nombre>.".into());
                    return;
                };
                let msg: String = rest.chars().filter(|c| !c.is_control()).take(MAX_CHAT_LEN).collect();
                if msg.trim().is_empty() {
                    reply(self, "Uso: /t <mensaje>".into());
                    return;
                }
                println!("[chat] (equipo {}) {}: {}", team, name, msg);
                let p = chat_payload(0, &format!("[Equipo {}] {}: {}", team, name, msg));
                for c in self.clients.iter_mut() {
                    if c.joined && c.ready && !c.closing
                        && self.teams.get(&c.name) == Some(&team)
                    {
                        c.queue_frame(S_CHAT, &p);
                    }
                }
            }
            "time" => {
                if rest.is_empty() || rest.eq_ignore_ascii_case("get") {
                    reply(self, format!("Hora del mundo: tick {} ({}).", self.world_time, if (12542..23460).contains(&self.world_time) { "noche" } else { "día" }));
                } else {
                    if !need(Role::Mod) {
                        reply(self, "Sin permiso: /time set requiere rol mod o superior.".into());
                        return;
                    }
                    let mut it = rest.split_whitespace();
                    let sub = it.next().unwrap_or("").to_ascii_lowercase();
                    let ok = match sub.as_str() {
                        "set" => it.next().and_then(|v| match v.to_ascii_lowercase().as_str() {
                            "day" | "dia" | "día" | "mañana" | "morning" => Some(0u32),
                            "noon" | "mediodia" | "mediodía" => Some(6000),
                            "night" | "noche" => Some(13000),
                            "midnight" | "medianoche" => Some(18000),
                            _ => v.parse::<u32>().ok(),
                        }).map(|v| { self.world_time = v % 24000; }),
                        "add" => it.next().and_then(|v| v.parse::<u32>().ok()).map(|v| { self.world_time = (self.world_time + v) % 24000; }),
                        _ => None,
                    };
                    if ok.is_some() {
                        self.time_dirty = true;
                        let wp = world_payload(&self.world_state());
                        self.queue_to_ready(S_WORLD, &wp);
                        reply(self, format!("Hora fijada en tick {}.", self.world_time));
                    } else {
                        reply(self, "Uso: /time [get|set <tick|day|noon|night|midnight>|add <ticks>]".into());
                    }
                }
            }
            "weather" => {
                if !need(Role::Mod) {
                    reply(self, "Sin permiso: /weather requiere rol mod o superior.".into());
                    return;
                }
                let kind = match rest.to_ascii_lowercase().as_str() {
                    "clear" | "despejado" | "sol" | "sun" => Some(0u8),
                    "rain" | "precip" | "lluvia" => Some(1u8),
                    "storm" | "thunder" | "tormenta" => Some(2u8),
                    _ => None,
                };
                if let Some(k) = kind {
                    self.weather_override = Some(k);
                    self.weather_kind = k;
                    let wp = world_payload(&self.world_state());
                    self.queue_to_ready(S_WORLD, &wp);
                    reply(self, format!("Clima cambiado a {}.", match k { 0 => "despejado", 1 => "lluvia", _ => "tormenta" }));
                } else {
                    reply(self, "Uso: /weather <clear|rain|storm>".into());
                }
            }
            "tp" | "teleport" => {
                if !need(Role::Mod) {
                    reply(self, "Sin permiso: /tp requiere rol mod o superior.".into());
                    return;
                }
                let toks: Vec<&str> = rest.split_whitespace().collect();
                if toks.len() != 4 {
                    reply(self, "Uso: /tp <jugador> <x> <y> <z>".into());
                    return;
                }
                let (x, y, z) = (toks[1].parse::<f32>(), toks[2].parse::<f32>(), toks[3].parse::<f32>());
                if let (Ok(x), Ok(y), Ok(z)) = (x, y, z) {
                    if let Some(ti) = self.find_client_index(toks[0]) {
                        let target_name = self.clients[ti].name.clone();
                        let mut st = self.clients[ti].state;
                        st.x = x.clamp(-1_000_000.0, 1_000_000.0);
                        st.y = y.clamp(-64.0, 256.0);
                        st.z = z.clamp(-1_000_000.0, 1_000_000.0);
                        self.clients[ti].state = st;
                        let mut p = Vec::new();
                        push_state(&mut p, &st);
                        self.clients[ti].queue_frame(S_CORRECT, &p);
                        let msg = format!("{} teletransportó a {} a ({:.1}, {:.1}, {:.1})", name, target_name, st.x, st.y, st.z);
                        println!("[servidor] {}", msg);
                        let p = chat_payload(0, &msg);
                        self.queue_to_ready(S_CHAT, &p);
                    } else {
                        reply(self, format!("Jugador '{}' no conectado.", toks[0]));
                    }
                } else {
                    reply(self, "Coordenadas inválidas.".into());
                }
            }
            "kick" => {
                if !need(Role::Mod) {
                    reply(self, "Sin permiso: /kick requiere rol mod o superior.".into());
                    return;
                }
                let (target, reason) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
                match self.kick_by_name(target, reason) {
                    Ok(m) => reply(self, m),
                    Err(e) => reply(self, format!("Error: {}", e)),
                }
            }
            "mute" | "unmute" => {
                if !need(Role::Mod) {
                    reply(self, "Sin permiso: requiere rol mod o superior.".into());
                    return;
                }
                let target = rest.split_whitespace().next().unwrap_or("");
                if target.is_empty() {
                    reply(self, format!("Uso: /{} <jugador>", cmd));
                    return;
                }
                match self.mute_by_name(target, cmd == "mute") {
                    Ok(m) => reply(self, m),
                    Err(e) => reply(self, format!("Error: {}", e)),
                }
            }
            "ban" => {
                if !need(Role::Admin) {
                    reply(self, "Sin permiso: /ban requiere rol admin o propietario.".into());
                    return;
                }
                let (target, reason) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
                match self.ban_by_name(target, reason) {
                    Ok(m) => {
                        println!("[servidor] {}", m);
                        let p = chat_payload(0, &format!("{} fue baneado: {}", sanitize_name(target), if reason.trim().is_empty() { "sin motivo" } else { reason.trim() }));
                        self.queue_to_ready(S_CHAT, &p);
                        reply(self, m);
                    }
                    Err(e) => reply(self, format!("Error: {}", e)),
                }
            }
            "pardon" | "unban" => {
                if !need(Role::Admin) {
                    reply(self, "Sin permiso: /pardon requiere rol admin o propietario.".into());
                    return;
                }
                match self.pardon_by_name(rest.split_whitespace().next().unwrap_or("")) {
                    Ok(m) => reply(self, m),
                    Err(e) => reply(self, format!("Error: {}", e)),
                }
            }
            "op" | "deop" => {
                if role != Role::Owner {
                    reply(self, "Sin permiso: solo el propietario puede cambiar roles.".into());
                    return;
                }
                let mut it = rest.split_whitespace();
                let target = it.next().unwrap_or("");
                if target.is_empty() {
                    reply(self, "Uso: /op <jugador> [player|mod|admin|owner]".into());
                    return;
                }
                let new_role = if cmd == "deop" {
                    Role::Player
                } else {
                    match it.next().unwrap_or("admin").to_ascii_lowercase().as_str() {
                        "owner" | "propietario" => Role::Owner,
                        "admin" => Role::Admin,
                        "mod" => Role::Mod,
                        "player" | "jugador" => Role::Player,
                        other => {
                            reply(self, format!("Rol desconocido: '{}'", other));
                            return;
                        }
                    }
                };
                match self.set_role_by_name(target, new_role) {
                    Ok(m) => {
                        reply(self, m.clone());
                        let p = chat_payload(0, &m);
                        self.queue_to_ready(S_CHAT, &p);
                    }
                    Err(e) => reply(self, format!("Error: {}", e)),
                }
            }
            "whitelist" => {
                if !need(Role::Admin) {
                    reply(self, "Sin permiso: /whitelist requiere rol admin o propietario.".into());
                    return;
                }
                match self.execute_whitelist_action(rest) {
                    Ok(m) => reply(self, m),
                    Err(e) => reply(self, format!("Error: {}", e)),
                }
            }
            "reset" => {
                if !need(Role::Admin) {
                    reply(self, "Sin permiso: /reset requiere rol admin o propietario.".into());
                    return;
                }
                let target = sanitize_name(rest.split_whitespace().next().unwrap_or(""));
                if let Some(idx) = self.find_client_index(&target) {
                    self.clients[idx].queue_error_close("Tu cuenta fue restablecida por un admin; vuelve a entrar.");
                }
                self.accounts.remove(&target);
                self.dirty_save = true;
                println!("[servidor] cuenta '{}' restablecida (credenciales borradas)", target);
                reply(self, format!("Cuenta '{}' restablecida: el próximo ingreso la registrará de nuevo.", target));
            }
            "place" => {
                if !need(Role::Admin) {
                    reply(self, "Sin permiso: /place requiere rol admin o propietario.".into());
                    return;
                }
                let msg = self.place_structure_command(rest, true);
                reply(self, msg);
            }
            "save" => {
                if !need(Role::Admin) {
                    reply(self, "Sin permiso: /save requiere rol admin o propietario.".into());
                    return;
                }
                match self.save_now(true) {
                    Ok(()) => reply(self, "Mundo guardado.".into()),
                    Err(e) => reply(self, format!("Error al guardar: {}", e)),
                }
            }
            "backup" => {
                if !need(Role::Admin) {
                    reply(self, "Sin permiso: /backup requiere rol admin o propietario.".into());
                    return;
                }
                match self.backup_now() {
                    Ok(m) => reply(self, m),
                    Err(e) => reply(self, format!("Error: {}", e)),
                }
            }
            "restore" => {
                if !need(Role::Admin) {
                    reply(self, "Sin permiso: /restore requiere rol admin o propietario.".into());
                    return;
                }
                match self.restore_from(rest) {
                    Ok(m) => println!("[servidor] {}", m),
                    Err(e) => reply(self, format!("Error: {}", e)),
                }
            }
            "stop" => {
                if !need(Role::Admin) {
                    reply(self, "Sin permiso: /stop requiere rol admin o propietario.".into());
                    return;
                }
                reply(self, "Deteniendo servidor…".into());
                self.shutdown.store(true, Ordering::Relaxed);
            }
            _ => {
                reply(self, format!("Comando desconocido: /{}. Usa /help.", cmd_raw));
            }
        }
    }

    /// `true` si el bloque cuenta como sólido para la superficie del
    /// terreno (ignora aire, fluidos, plantas y decoración no sólida).
    fn terrain_solidish(id: u8) -> bool {
        if id == 0 || (21..=32).contains(&id) {
            return false;
        }
        !matches!(
            id,
            16 | 52 | 53 | 54 | 55 | 56 | 57 | 58 | 59 | 60..=63 | 100 | 101 | 107
                | 111 | 112 | 113 | 115 | 121 | 122 | 127 | 140 | 143..=153
                | 157..=159 | 162..=165
        )
    }

    /// Altura del bloque sólido superior real de una columna teniendo en
    /// cuenta el terreno predeterminado y las ediciones existentes del
    /// servidor. `col_edits` contiene las ediciones (y->bloque) de esa
    /// columna dentro del footprint.
    fn effective_column_top(
        seed: u32,
        x: i32,
        z: i32,
        col_edits: Option<&std::collections::BTreeMap<i32, u8>>,
    ) -> i32 {
        let predicted = predict_terrain_surface_y(seed, x, z);
        let mut y = (NET_WORLD_HEIGHT - 1).max(predicted);
        // No hace falta empezar por encima del sólido editado más alto.
        let mut top_candidate = predicted;
        if let Some(ed) = col_edits {
            for (&ey, &eb) in ed.iter().rev() {
                if ey <= top_candidate {
                    break;
                }
                if Self::terrain_solidish(eb) {
                    top_candidate = ey;
                    break;
                }
            }
        }
        y = y.min(NET_WORLD_HEIGHT - 1);
        let _ = y;
        // Buscar hacia abajo desde el máximo sólido candidato.
        let mut yy = top_candidate;
        while yy > 0 {
            let block = match col_edits.and_then(|m| m.get(&yy)) {
                Some(&b) => b,
                None => {
                    if yy <= predicted {
                        1 // STONE (bloque de terreno)
                    } else {
                        0 // AIR
                    }
                }
            };
            if Self::terrain_solidish(block) {
                return yy;
            }
            yy -= 1;
        }
        0
    }

    /// Coloca una estructura `.mcstruct` en el servidor en vivo aplicando
    /// ediciones autoritativas (y guardándolas en el MRSV). Sin coordenada Y
    /// calcula la altura mediana del terreno del footprint y adapta: limpia
    /// el volumen a aire y rellena cimientos bajo la base.
    fn place_structure_command(&mut self, args: &str, chat_restricted: bool) -> String {
        let (file, req) = match parse_place_args(args) {
            Ok(v) => v,
            Err(e) => return format!("Error: {}", e),
        };
        let path = if chat_restricted {
            if file.contains('/') || file.contains('\\') || file.contains("..") || !file.to_ascii_lowercase().ends_with(".mcstruct") {
                return "Error: en chat usa solo el nombre de un .mcstruct de la carpeta 'estructuras/' (sin rutas)".into();
            }
            Path::new("estructuras").join(&file)
        } else {
            let direct = PathBuf::from(&file);
            if direct.exists() {
                direct
            } else {
                Path::new("estructuras").join(&file)
            }
        };
        let st = match load_mcstruct(&path) {
            Ok(s) => s,
            Err(e) => return format!("Error: {}", e),
        };
        let sx = st.sx as i32;
        let sy = st.sy as i32;
        let sz = st.sz as i32;
        if sy > NET_WORLD_HEIGHT {
            return format!("Error: la estructura mide {} de alto y el mundo solo {} capas", sy, NET_WORLD_HEIGHT);
        }
        let (ox, oz, explicit_y) = if let Some((x, y, z)) = req.pos {
            (x, z, Some(y))
        } else if let Some((x, z)) = req.pos_xz {
            (x, z, None)
        } else {
            return "Error: coordenadas inválidas".into();
        };
        if ox < -1_000_000 || oz < -1_000_000 || ox > 1_000_000 || oz > 1_000_000 {
            return "Error: coordenadas fuera del rango del servidor".into();
        }
        if ox.checked_add(sx).is_none() || oz.checked_add(sz).is_none() {
            return "Error: coordenadas desbordadas".into();
        }
        let x0 = ox;
        let x1 = ox + sx;
        let z0 = oz;
        let z1 = oz + sz;
        // Ediciones existentes por columna dentro del footprint.
        let mut col_edits: HashMap<(i32, i32), std::collections::BTreeMap<i32, u8>> = HashMap::new();
        for (&(dim, ex, ey, ez), se) in self.edits.iter() {
            if dim == 0 && ex >= x0 && ex < x1 && ez >= z0 && ez < z1 && ey >= 0 && ey < NET_WORLD_HEIGHT {
                col_edits
                    .entry((ex, ez))
                    .or_default()
                    .insert(ey, se.block);
            }
        }
        // Altura del terreno real por columna del footprint.
        let mut heights: Vec<i32> = Vec::with_capacity((sx * sz) as usize);
        for z in z0..z1 {
            for x in x0..x1 {
                heights.push(Self::effective_column_top(
                    self.seed,
                    x,
                    z,
                    col_edits.get(&(x, z)),
                ));
            }
        }
        let mut sorted = heights.clone();
        sorted.sort_unstable();
        let terrain_min = sorted.first().copied().unwrap_or(0);
        let terrain_max = sorted.last().copied().unwrap_or(0);
        let median = sorted[sorted.len() / 2];
        let base_y = match explicit_y {
            Some(y) => y,
            None => auto_base_y(median, sy),
        };
        if base_y < 0 || base_y + sy > NET_WORLD_HEIGHT {
            return format!(
                "Error: la estructura en y={}..{} sale del mundo (0..{})",
                base_y,
                base_y + sy - 1,
                NET_WORLD_HEIGHT - 1
            );
        }
        let mut changes: std::collections::BTreeMap<(i32, i32, i32), u8> =
            std::collections::BTreeMap::new();
        let mut put = |x: i32, y: i32, z: i32, b: u8| {
            if y >= 0 && y < NET_WORLD_HEIGHT {
                changes.insert((x, y, z), b);
            }
        };
        // Bloques actuales (terreno + ediciones) para saber si hay que limpiar.
        let current_block = |x: i32, y: i32, z: i32| -> u8 {
            if let Some(m) = col_edits.get(&(x, z)) {
                if let Some(&b) = m.get(&y) {
                    return b;
                }
            }
            let idx = (x - x0) + (z - z0) * sx;
            let h = heights.get(idx as usize).copied().unwrap_or(0);
            if y <= h { 1 } else { 0 }
        };
        if req.raw {
            for ly in 0..sy {
                for lz in 0..sz {
                    for lx in 0..sx {
                        let b = st.get(lx as usize, ly as usize, lz as usize);
                        if b == 0 && !req.include_air {
                            continue;
                        }
                        put(x0 + lx, base_y + ly, z0 + lz, b);
                    }
                }
            }
        } else {
            // Cimientos bajo la base: de la superficie del terreno hasta base_y-1.
            if req.foundation {
                let floor_limit = (base_y - req.depth.max(0)).max(0);
                for z in z0..z1 {
                    for x in x0..x1 {
                        let idx = (x - x0) + (z - z0) * sx;
                        let h = heights.get(idx as usize).copied().unwrap_or(0);
                        let mut y = h + 1;
                        if y < 1 {
                            y = 1;
                        }
                        let start = y.max(floor_limit);
                        let mut yy = start;
                        while yy < base_y {
                            put(x, yy, z, req.foundation_block);
                            yy += 1;
                        }
                    }
                }
            }
            // Volumen de la estructura: limpiar bloques existentes en el
            // footprint y colocar los bloques no-AIR.
            for ly in 0..sy {
                for lz in 0..sz {
                    for lx in 0..sx {
                        let wx = x0 + lx;
                        let wz = z0 + lz;
                        let wy = base_y + ly;
                        let b = st.get(lx as usize, ly as usize, lz as usize);
                        if b != 0 {
                            put(wx, wy, wz, b);
                        } else if req.clear && current_block(wx, wy, wz) != 0 {
                            put(wx, wy, wz, 0);
                        }
                    }
                }
            }
        }
        // Descartar ediciones que no cambian nada respecto al estado actual.
        changes.retain(|&(x, y, z), &mut b| match self.edits.get(&(0, x, y, z)) {
            Some(se) => se.block != b,
            None => !(b == 0 && current_block(x, y, z) == 0),
        });
        if changes.is_empty() {
            return format!(
                "Estructura '{}' ya estaba aplicada en ({}, {}, {}) sin cambios",
                st.name, x0, base_y, z0
            );
        }
        if changes.len() > MAX_STRUCTURE_EDITS {
            return format!(
                "Error: la colocación requiere {} ediciones (máx {}); usa --no-clear, --no-foundation o una estructura menor",
                changes.len(),
                MAX_STRUCTURE_EDITS
            );
        }
        let total_changes = changes.len();
        let mut affected_containers: Vec<(i32, i32, i32)> = Vec::new();
        let has_ready = self.ready_count() > 0;
        let mut broadcasts: Vec<BlockEdit> = Vec::with_capacity(changes.len());
        for (&(x, y, z), &b) in &changes {
            if self.containers.contains_key(&(x, y, z)) {
                affected_containers.push((x, y, z));
            }
            self.edits.insert(
                (0, x, y, z),
                StoredEdit {
                    block: b,
                    variant: 0,
                },
            );
            let edit = BlockEdit {
                x,
                y,
                z,
                block: b,
                variant: 0,
                dim: 0,
            };
            if has_ready {
                self.pending_block_broadcasts.push_back(edit);
            }
            broadcasts.push(edit);
        }
        // Los clientes que aún están recibiendo el snapshot inicial deben
        // enterarse también de las ediciones colocadas durante el join.
        for c in self.clients.iter_mut() {
            if c.joined && !c.ready && !c.closing {
                c.pending_edits.extend(broadcasts.iter().copied());
            }
        }
        for pos in affected_containers {
            self.remove_container_at(pos);
        }
        self.dirty_save = true;
        let save_note = match self.save_now(false) {
            Ok(()) => "",
            Err(_) => " (no se pudo guardar en disco ahora)",
        };
        let mode = if req.raw {
            "sin adaptar (--raw)".to_string()
        } else {
            format!(
                "adaptada al terreno (base y={}, alturas terreno {}..{}, cimientos {}, limpieza {})",
                base_y,
                terrain_min,
                terrain_max,
                if req.foundation { format!("bloque #{} prof {}", req.foundation_block, req.depth.max(0)) } else { "no".into() },
                if req.clear { "sí" } else { "no" }
            )
        };
        format!(
            "Estructura '{}' {}×{}×{} colocada en ({}, {}, {}) — {} ediciones en cola de envío — {}{}",
            st.name, sx, sy, sz, x0, base_y, z0, total_changes, mode, save_note
        )
    }

    fn flush_pending_block_broadcasts(&mut self) {
        if self.pending_block_broadcasts.is_empty() {
            return;
        }
        if self.ready_count() == 0 {
            // Sin clientes listos: los que estén entrando ya recibieron las
            // ediciones añadidas a su cola y los futuros las leerán del
            // snapshot de `self.edits`; no hace falta conservar la cola.
            self.pending_block_broadcasts.clear();
            return;
        }
        let n = self
            .pending_block_broadcasts
            .len()
            .min(BLOCK_BROADCASTS_PER_TICK);
        let batch: Vec<BlockEdit> = self.pending_block_broadcasts.drain(..n).collect();
        for e in batch {
            let mut p = Vec::with_capacity(12);
            push_edit(&mut p, &e);
            self.queue_to_ready(S_BLOCK, &p);
        }
    }

    fn execute_console_command(&mut self, line: &str) -> String {
        let line = line.trim();
        if line.is_empty() {
            return String::new();
        }
        let (cmd_raw, rest) = match line.split_once(char::is_whitespace) {
            Some((a, b)) => (a, b.trim()),
            None => (line, ""),
        };
        let cmd = cmd_raw.to_ascii_lowercase();
        let out = match cmd.as_str() {
            "help" | "?" => "Comandos de consola: list, status, say <texto>, seed, motd <texto>, time [get|set ...], weather <clear|rain|storm>, difficulty <peaceful|easy|normal|hard>, pvp <on|off>, kick <jugador> [motivo], ban <jugador> [motivo], pardon <jugador>, mute/unmute <jugador>, op <jugador> [player|mod|admin|owner], deop <jugador>, reset <jugador>, whitelist [on|off|add|remove|list], place <archivo.mcstruct> <x> <z> [--raw --air --no-clear --no-foundation --foundation-block N --depth N --y N], save, backup, restore [copia|latest], stop.".to_string(),
            "list" => {
                let mut parts = Vec::new();
                for c in self.clients.iter().filter(|c| c.joined && !c.closing) {
                    parts.push(format!(
                        "{} [#{} {} {}]",
                        c.name,
                        c.id,
                        c.role.name(),
                        if c.ready { "listo" } else { "entrando" }
                    ));
                }
                format!("Jugadores conectados ({}): {}", parts.len(), parts.join(", "))
            }
            "status" => format!(
                "MineRust v{} protocolo v{} — {} — jugadores {}/{} — ediciones {} — tick {:.1} ms — semilla {} — hora {} — clima {} — cuentas {}",
                env!("CARGO_PKG_VERSION"),
                PROTOCOL_VERSION,
                self.save_path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "(sin guardado)".into()),
                self.joined_count(),
                self.max_players,
                self.edits.len(),
                self.last_tick_ms,
                self.seed,
                self.world_time,
                match self.weather_kind { 0 => "despejado", 1 => "lluvia", _ => "tormenta" },
                self.accounts.len()
            ),
            "say" => {
                let msg = if rest.is_empty() { String::new() } else { format!("[Servidor] {}", rest) };
                if !msg.is_empty() {
                    println!("[chat] {}", msg);
                    let p = chat_payload(0, &msg);
                    self.queue_to_ready(S_CHAT, &p);
                }
                msg
            }
            "seed" => format!("Semilla: {}", self.seed),
            "motd" => {
                if !rest.is_empty() {
                    self.motd = rest.chars().take(MAX_MOTD_LEN).collect();
                    self.settings.motd = self.motd.clone();
                }
                format!("MOTD: {}", self.motd)
            }
            "time" => {
                if rest.is_empty() || rest.eq_ignore_ascii_case("get") {
                    format!("Hora del mundo: tick {}", self.world_time)
                } else {
                    let mut it = rest.split_whitespace();
                    let sub = it.next().unwrap_or("").to_ascii_lowercase();
                    let ok = match sub.as_str() {
                        "set" => it.next().and_then(|v| match v.to_ascii_lowercase().as_str() {
                            "day" | "dia" | "día" | "morning" | "mañana" => Some(0u32),
                            "noon" | "mediodia" | "mediodía" => Some(6000),
                            "night" | "noche" => Some(13000),
                            "midnight" | "medianoche" => Some(18000),
                            _ => v.parse::<u32>().ok(),
                        }).map(|v| { self.world_time = v % 24000; }),
                        "add" => it.next().and_then(|v| v.parse::<u32>().ok()).map(|v| { self.world_time = (self.world_time + v) % 24000; }),
                        _ => None,
                    };
                    if ok.is_some() {
                        self.time_dirty = true;
                        let wp = world_payload(&self.world_state());
                        self.queue_to_ready(S_WORLD, &wp);
                        format!("Hora fijada en tick {}", self.world_time)
                    } else {
                        "Uso: time [get|set <tick|day|noon|night|midnight>|add <n>]".into()
                    }
                }
            }
            "weather" => {
                let k = match rest.to_ascii_lowercase().as_str() {
                    "clear" | "sun" | "sol" | "despejado" => Some(0u8),
                    "rain" | "precip" | "lluvia" => Some(1u8),
                    "storm" | "thunder" | "tormenta" => Some(2u8),
                    _ => None,
                };
                if let Some(k) = k {
                    self.weather_override = Some(k);
                    self.weather_kind = k;
                    let wp = world_payload(&self.world_state());
                    self.queue_to_ready(S_WORLD, &wp);
                    format!("Clima fijado: {}", match k { 0 => "despejado", 1 => "lluvia", _ => "tormenta" })
                } else {
                    "Uso: weather <clear|rain|storm>".into()
                }
            }
            "difficulty" => {
                if let Some(d) = parse_difficulty(rest) {
                    self.settings.difficulty = d;
                    self.dirty_save = true;
                    let wp = world_payload(&self.world_state());
                    self.queue_to_ready(S_WORLD, &wp);
                    format!("Dificultad fijada: {}", rest)
                } else {
                    "Uso: difficulty <peaceful|easy|normal|hard>".into()
                }
            }
            "pvp" => {
                let v = rest.to_ascii_lowercase();
                if v == "on" || v == "true" || v == "1" || v == "off" || v == "false" || v == "0" {
                    self.settings.pvp = matches!(v.as_str(), "on" | "true" | "1");
                    self.dirty_save = true;
                    let wp = world_payload(&self.world_state());
                    self.queue_to_ready(S_WORLD, &wp);
                    format!("PvP: {}", if self.settings.pvp { "activado" } else { "desactivado" })
                } else {
                    "Uso: pvp <on|off>".into()
                }
            }
            "kick" => {
                let (target, reason) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
                self.kick_by_name(target, reason).unwrap_or_else(|e| format!("Error: {}", e))
            }
            "ban" => {
                let (target, reason) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
                match self.ban_by_name(target, reason) {
                    Ok(m) => {
                        let p = chat_payload(0, &m);
                        self.queue_to_ready(S_CHAT, &p);
                        m
                    }
                    Err(e) => format!("Error: {}", e),
                }
            }
            "pardon" | "unban" => self
                .pardon_by_name(rest)
                .unwrap_or_else(|e| format!("Error: {}", e)),
            "mute" | "unmute" => self
                .mute_by_name(rest.split_whitespace().next().unwrap_or(""), cmd == "mute")
                .unwrap_or_else(|e| format!("Error: {}", e)),
            "op" => {
                let mut it = rest.split_whitespace();
                let target = it.next().unwrap_or("");
                let new_role = match it.next().unwrap_or("admin").to_ascii_lowercase().as_str() {
                    "owner" | "propietario" => Role::Owner,
                    "admin" => Role::Admin,
                    "mod" => Role::Mod,
                    "player" | "jugador" => Role::Player,
                    other => {
                        return format!("Rol desconocido: '{}'", other);
                    }
                };
                self.set_role_by_name(target, new_role)
                    .unwrap_or_else(|e| format!("Error: {}", e))
            }
            "deop" => self
                .set_role_by_name(rest.split_whitespace().next().unwrap_or(""), Role::Player)
                .unwrap_or_else(|e| format!("Error: {}", e)),
            "reset" => {
                let target = sanitize_name(rest.split_whitespace().next().unwrap_or(""));
                if let Some(idx) = self.find_client_index(&target) {
                    self.clients[idx].queue_error_close("Tu cuenta fue restablecida por un admin; vuelve a entrar.");
                }
                self.accounts.remove(&target);
                self.dirty_save = true;
                format!("Cuenta '{}' restablecida", target)
            }
            "whitelist" | "wl" => self
                .execute_whitelist_action(rest)
                .unwrap_or_else(|e| format!("Error: {}", e)),
            "place" => self.place_structure_command(rest, false),
            "save" => match self.save_now(true) {
                Ok(()) => "Mundo guardado".into(),
                Err(e) => format!("Error al guardar: {}", e),
            },
            "backup" => self.backup_now().unwrap_or_else(|e| format!("Error: {}", e)),
            "restore" => self.restore_from(rest).unwrap_or_else(|e| format!("Error: {}", e)),
            "stop" | "quit" | "exit" => {
                self.shutdown.store(true, Ordering::Relaxed);
                "Deteniendo servidor…".into()
            }
            other => format!("Comando desconocido: '{}' (escribe help)", other),
        };
        if !out.is_empty() {
            println!("[servidor] {}", out);
        }
        out
    }

    fn process_console(&mut self) {
        let mut cmds = Vec::new();
        loop {
            match self.console_rx.try_recv() {
                Ok(c) => cmds.push(c),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break,
            }
        }
        for c in cmds {
            self.execute_console_command(&c);
        }
    }

    fn check_container_block(
        &self,
        pos: (i32, i32, i32),
        c: &NetContainer,
    ) -> Option<NetContainer> {
        let expect = c.expected_block();
        let mut any = false;
        let mut matches = false;
        for (&(_, x, y, z), se) in self.edits.iter() {
            if (x, y, z) == pos {
                any = true;
                if se.block == expect {
                    matches = true;
                }
            }
        }
        if any && !matches {
            None
        } else {
            Some(c.clone())
        }
    }

    fn remove_container_at(&mut self, pos: (i32, i32, i32)) {
        if self.containers.remove(&pos).is_some() {
            self.dirty_save = true;
            let p = pos_payload(pos);
            self.queue_to_ready(S_CONTAINER_REMOVE, &p);
        }
    }

    fn tick(&mut self) {
        let t_tick = Instant::now();
        self.tick = self.tick.wrapping_add(1);
        self.total_ticks = self.total_ticks.wrapping_add(1);
        self.world_time = (self.world_time + 1) % 24000;
        if self.world_time != 0 || self.time_dirty {
            // pequeño avance del reloj: se persiste periódicamente o al parar
        }
        let natural = weather_kind_at(self.seed, self.total_ticks);
        if self.weather_override.is_none() {
            self.weather_kind = natural;
        }
        self.time_dirty = true;
        self.process_console();
        self.flush_pending_block_broadcasts();
        self.pump_joining_clients();
        // Ticks autoritativos de contenedores (hornos, brewing, jukeboxes).
        let mut changed_containers: Vec<NetContainer> = Vec::new();
        for c in self.containers.values_mut() {
            let changed = match c {
                NetContainer::Furnace { .. } => tick_net_furnace(c),
                NetContainer::Brewing { .. } => tick_net_brewing(c),
                NetContainer::Jukebox { .. } => tick_net_jukebox(c),
                NetContainer::Chest { .. } => false,
            };
            if changed {
                changed_containers.push(c.clone());
            }
        }
        for c in changed_containers {
            self.dirty_save = true;
            let p = container_payload(&c);
            self.queue_to_ready(S_CONTAINER, &p);
        }
        // Envejecimiento/despawn de drops (física visual en clientes).
        let dt = TICK_MS as f32 / 1000.0;
        let mut remove_drops: Vec<u32> = Vec::new();
        for d in self.drops.values_mut() {
            d.age += dt;
            if d.pickup_delay > 0.0 {
                d.pickup_delay = (d.pickup_delay - dt).max(0.0);
            }
            if d.age > 300.0 {
                remove_drops.push(d.id);
            }
        }
        for id in remove_drops {
            self.drops.remove(&id);
            self.dirty_save = true;
            let mut p = Vec::with_capacity(4);
            p.extend_from_slice(&id.to_le_bytes());
            self.queue_to_ready(S_DROP_REMOVE, &p);
        }
        let count = self.ready_count();
        if count > 0 {
            let mut p = Vec::with_capacity(11 + count * 26);
            p.extend_from_slice(&self.tick.to_le_bytes());
            p.extend_from_slice(&self.world_time.to_le_bytes());
            p.extend_from_slice(&(count as u16).to_le_bytes());
            for c in self.clients.iter() {
                if c.joined && c.ready && !c.closing {
                    p.extend_from_slice(&c.id.to_le_bytes());
                    push_state(&mut p, &c.state);
                }
            }
            self.queue_to_ready(S_SNAPSHOT, &p);
            if self.tick % 20 == 0 {
                let wp = world_payload(&self.world_state());
                self.queue_to_ready(S_WORLD, &wp);
            }
        }
        self.flush_clients();
        self.remove_closed();
        self.lan_players.store(self.joined_count().min(u16::MAX as usize) as u16, Ordering::Relaxed);
        let elapsed_ms = t_tick.elapsed().as_millis();
        let micros = t_tick.elapsed().as_micros().min(u16::MAX as u128) as u16;
        self.last_tick_ms = micros / 1000;
        // Watchdog: aviso de ticks lentos (máx. 1 cada 5 s) y parada segura si
        // se supera `max-tick-time` (0 = desactivado). El guardado final de
        // `run()` se ejecuta al salir del bucle.
        if elapsed_ms >= 1000
            && self
                .last_tick_warn
                .map_or(true, |t| t.elapsed() >= Duration::from_secs(5))
        {
            eprintln!(
                "[servidor] aviso: tick {} lento ({} ms)",
                self.tick, elapsed_ms
            );
            self.last_tick_warn = Some(Instant::now());
        }
        if self.settings.max_tick_time_ms > 0
            && elapsed_ms >= self.settings.max_tick_time_ms as u128
        {
            eprintln!(
                "[servidor] WATCHDOG: el tick {} tardó {} ms (límite {} ms); deteniendo el servidor",
                self.tick, elapsed_ms, self.settings.max_tick_time_ms
            );
            self.shutdown.store(true, Ordering::Relaxed);
        }
    }

    fn flush_clients(&mut self) {
        for c in self.clients.iter_mut() {
            if c.write_buf.is_empty() {
                continue;
            }
            let buf = std::mem::take(&mut c.write_buf);
            let mut off = 0usize;
            while off < buf.len() {
                match c.stream.write(&buf[off..]) {
                    Ok(0) => {
                        c.closing = true;
                        c.closing_at = Some(Instant::now());
                        break;
                    }
                    Ok(n) => off += n,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => {
                        c.closing = true;
                        c.closing_at = Some(Instant::now());
                        break;
                    }
                }
            }
            if off < buf.len() && !c.closing {
                let mut rest = buf[off..].to_vec();
                rest.extend_from_slice(&c.write_buf);
                c.write_buf = rest;
                if c.ready && c.write_buf.len() > MAX_WRITE_BUF {
                    c.closing = true;
                    c.closing_at = Some(Instant::now());
                    c.write_buf.clear();
                }
            }
        }
    }

    fn remove_closed(&mut self) {
        let now = Instant::now();
        let mut leaving: Vec<(u32, String)> = Vec::new();
        for c in self.clients.iter_mut() {
            if !c.closing && c.joined && now.duration_since(c.last_heard) > Duration::from_secs(CLIENT_TIMEOUT_S) {
                c.closing = true;
                c.closing_at = Some(now);
            }
            if !c.closing && !c.joined && now.duration_since(c.accepted_at) > Duration::from_secs(HANDSHAKE_TIMEOUT_S) {
                c.closing = true;
                c.closing_at = Some(now);
                c.write_buf.clear();
            }
        }
        self.clients.retain(|c| {
            if !c.closing {
                return true;
            }
            // Si hay un mensaje de error pendiente, se intenta vaciar primero.
            if !c.write_buf.is_empty()
                && c.closing_at
                    .map(|t| now.duration_since(t) < Duration::from_secs(5))
                    .unwrap_or(false)
            {
                return true;
            }
            if c.joined && c.ready {
                leaving.push((c.id, c.name.clone()));
            }
            false
        });
        let host_left = leaving
            .iter()
            .any(|(id, _)| self.host_id == Some(*id));
        for (id, name) in leaving {
            println!("[servidor] {} (#{}) desconectado", name, id);
            self.teams.remove(&name);
            let mut lp = Vec::with_capacity(4);
            lp.extend_from_slice(&id.to_le_bytes());
            self.queue_to_ready(S_LEAVE, &lp);
        }
        if host_left {
            self.host_id = None;
            self.mob_snapshot = None;
            // Preferir propietario/admin; si no queda ninguno, cualquier
            // jugador listo hereda la simulación para no dejar el mundo sin
            // anfitrión autoritativo.
            let new_host = self
                .clients
                .iter()
                .filter(|c| c.joined && c.ready && !c.closing)
                .min_by_key(|c| match c.role {
                    Role::Owner => 0u8,
                    Role::Admin => 1,
                    Role::Mod => 2,
                    Role::Player => 3,
                })
                .map(|c| c.id);
            if let Some(new_host) = new_host {
                self.host_id = Some(new_host);
                for c in self.clients.iter_mut() {
                    if c.joined && c.ready && !c.closing {
                        c.queue_frame(S_HOST, &[(c.id == new_host) as u8]);
                    }
                }
                println!("[servidor] nuevo anfitrión autoritativo: #{}", new_host);
            }
        }
    }

    fn maybe_save(&mut self) {
        if !self.dirty_save && !self.time_dirty {
            return;
        }
        if self.save_path.is_none() {
            self.dirty_save = false;
            self.time_dirty = false;
            return;
        }
        let interval = if self.dirty_save {
            Duration::from_secs(5)
        } else {
            Duration::from_secs(60)
        };
        if self.last_save.elapsed() < interval {
            return;
        }
        if let Err(e) = self.save_now(false) {
            if let Some(p) = &self.save_path {
                eprintln!("[servidor] no se pudo guardar '{}': {}", p.display(), e);
            }
        }
    }

    fn run(&mut self, shutdown: Arc<AtomicBool>) {
        let tick = Duration::from_millis(TICK_MS);
        let mut next = Instant::now() + tick;
        while !shutdown.load(Ordering::Relaxed) {
            self.accept_clients();
            self.read_clients();
            self.process_console();
            self.tick();
            self.maybe_save();
            let now = Instant::now();
            if now < next {
                thread::sleep(next - now);
            }
            next += tick;
            let now2 = Instant::now();
            if next < now2 {
                next = now2 + tick;
            }
        }
        let mut p = Vec::new();
        push_str(&mut p, "El servidor se está deteniendo.");
        for c in self.clients.iter_mut() {
            if c.joined && c.ready && !c.closing {
                c.queue_frame(S_CHAT, &chat_payload(0, "El servidor se está deteniendo."));
            }
        }
        self.flush_clients();
        if let Err(e) = self.save_now(false) {
            eprintln!("[servidor] error al guardar al parar: {}", e);
        }
    }
}

// ---------------------------------------------------------------------------
// Servidor local en segundo plano
// ---------------------------------------------------------------------------

pub struct LocalServer {
    pub addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    console_tx: Sender<String>,
}

impl LocalServer {
    /// Arranque clásico con valores por defecto (tests y compatibilidad).
    pub fn start(
        bind: &str,
        port: u16,
        seed_opt: Option<u32>,
        max_players: usize,
        save_path: Option<PathBuf>,
        motd: &str,
    ) -> Result<LocalServer, String> {
        let mut settings = ServerSettings::default();
        settings.bind = bind.to_string();
        settings.port = port;
        settings.seed = seed_opt;
        settings.max_players = max_players;
        settings.save_path = save_path.map(|p| p.display().to_string());
        settings.motd = motd.to_string();
        settings.lan_announce = false;
        LocalServer::start_with_settings(&settings)
    }

    /// Arranque con configuración completa (`server.properties`/menú).
    pub fn start_with_settings(settings: &ServerSettings) -> Result<LocalServer, String> {
        let listener = TcpListener::bind((settings.bind.as_str(), settings.port))
            .map_err(|e| format!("no se pudo abrir {}:{}: {}", settings.bind, settings.port, e))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("no se pudo configurar el listener: {}", e))?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let (console_tx, console_rx) = mpsc::channel();
        let shutdown = Arc::new(AtomicBool::new(false));
        let lan_players = Arc::new(AtomicU16::new(0));
        let save_path = settings.save_path.as_ref().map(PathBuf::from);
        let mut state = ServerState::new(
            listener,
            settings.clone(),
            settings.seed,
            settings.max_players,
            save_path,
            &settings.motd,
            shutdown.clone(),
            console_rx,
            lan_players.clone(),
        )?;
        let sh = shutdown.clone();
        let join = thread::Builder::new()
            .name("minerust-server".to_string())
            .spawn(move || state.run(sh))
            .map_err(|e| format!("no se pudo crear el hilo del servidor: {}", e))?;
        if settings.lan_announce {
            let stop = shutdown.clone();
            let motd = settings.motd.clone();
            let max_players = settings.max_players.min(255) as u8;
            let players = lan_players.clone();
            let port = addr.port();
            thread::Builder::new()
                .name("minerust-lan-announce".to_string())
                .spawn(move || {
                    let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else { return };
                    let _ = sock.set_multicast_ttl_v4(1);
                    let target: SocketAddr = match LAN_ADDR.parse() {
                        Ok(a) => a,
                        Err(_) => return,
                    };
                    while !stop.load(Ordering::Relaxed) {
                        let msg = format_lan_announce(
                            port,
                            &motd,
                            players.load(Ordering::Relaxed),
                            max_players,
                        );
                        let _ = sock.send_to(&msg, target);
                        // pequeño respiro comprobando la parada
                        for _ in 0..12 {
                            if stop.load(Ordering::Relaxed) {
                                break;
                            }
                            thread::sleep(Duration::from_millis(100));
                        }
                    }
                })
                .ok();
        }
        Ok(LocalServer {
            addr,
            shutdown,
            join: Some(join),
            console_tx,
        })
    }

    pub fn shutdown_flag(&self) -> Arc<AtomicBool> {
        self.shutdown.clone()
    }

    pub fn console_sender(&self) -> Sender<String> {
        self.console_tx.clone()
    }

    pub fn stop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Drop for LocalServer {
    fn drop(&mut self) {
        self.stop();
    }
}

// ---------------------------------------------------------------------------
// Cliente (hilo de red + API no bloqueante)
// ---------------------------------------------------------------------------

enum ClientCmd {
    State(PlayerNetState),
    Block(BlockEdit),
    PlayerAttack(NetPlayerAttack),
    Inventory(NetInventory),
    Chat(String),
    Teleport { x: f32, y: f32, z: f32, dim: u8 },
    Profile(NetPlayerProfile),
    Sleep,
    Container(NetContainer),
    ContainerRemove(i32, i32, i32),
    DropSpawn(NetDrop),
    DropPick { id: u32, remaining: u8 },
    MobSnapshot(Vec<u8>),
    MobAction(Vec<u8>),
    Disconnect,
}

enum RawEvent {
    Joined {
        info: WelcomeInfo,
        edits: Vec<BlockEdit>,
        remotes: Vec<RemotePlayer>,
    },
    Join(RemotePlayer),
    Leave(u32),
    Snapshot { list: Vec<(u32, PlayerNetState)>, time: u32 },
    Block(BlockEdit),
    BlockAck(BlockEdit),
    BlockReject(BlockEdit),
    PlayerHit(NetPlayerHit),
    Chat { id: u32, text: String },
    World(ServerWorldState),
    Corrected(PlayerNetState),
    Container(NetContainer),
    ContainerRemove((i32, i32, i32)),
    DropSpawn(NetDrop),
    DropRemove(u32),
    MobSnapshot(Vec<u8>),
    MobAction(Vec<u8>),
    Host(bool),
    Disconnected(String),
    Error(String),
}

fn read_outer_frame(
    stream: &mut TcpStream,
    read_buf: &mut Vec<u8>,
    stop: &Arc<AtomicBool>,
) -> Result<Vec<u8>, String> {
    let mut tmp = [0u8; 4096];
    loop {
        if read_buf.len() >= 2 {
            let len = u16::from_le_bytes([read_buf[0], read_buf[1]]) as usize;
            if len == 0 || len > MAX_FRAME {
                return Err("frame inválido del servidor".to_string());
            }
            if read_buf.len() >= 2 + len {
                let raw = read_buf[2..2 + len].to_vec();
                read_buf.drain(..2 + len);
                return Ok(raw);
            }
        }
        match stream.read(&mut tmp) {
            Ok(0) => return Err("el servidor cerró la conexión".to_string()),
            Ok(n) => read_buf.extend_from_slice(&tmp[..n]),
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                if stop.load(Ordering::Relaxed) {
                    return Err("cancelado".to_string());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("error de red: {}", e)),
        }
    }
}

fn extract_secure_frames(
    read_buf: &mut Vec<u8>,
    key: &[u8; 32],
    ctr: &mut u64,
) -> Result<Vec<Vec<u8>>, String> {
    let mut out = Vec::new();
    loop {
        if read_buf.len() < 2 {
            break;
        }
        let len = u16::from_le_bytes([read_buf[0], read_buf[1]]) as usize;
        if len == 0 || len > MAX_FRAME {
            return Err("frame inválido del servidor".to_string());
        }
        if read_buf.len() < 2 + len {
            break;
        }
        let raw = read_buf[2..2 + len].to_vec();
        read_buf.drain(..2 + len);
        let pt = decrypt_wire_payload(key, ctr, &raw)
            .ok_or_else(|| "frame cifrado inválido del servidor".to_string())?;
        out.push(pt);
    }
    Ok(out)
}

fn read_secure_frame(
    stream: &mut TcpStream,
    read_buf: &mut Vec<u8>,
    key: &[u8; 32],
    ctr: &mut u64,
    stop: &Arc<AtomicBool>,
) -> Result<Vec<u8>, String> {
    // read_outer_frame extrae exactamente un frame y deja el resto en
    // read_buf (importante: el servidor suele agrupar varios frames en un
    // mismo write TCP).
    let raw = read_outer_frame(stream, read_buf, stop)?;
    decrypt_wire_payload(key, ctr, &raw)
        .ok_or_else(|| "frame cifrado inválido del servidor".to_string())
}

fn write_secure_frame(
    stream: &mut TcpStream,
    send_key: &[u8; 32],
    send_ctr: &mut u64,
    msg_type: u8,
    payload: &[u8],
) -> std::io::Result<()> {
    let wire = encrypt_wire_frame(send_key, send_ctr, msg_type, payload);
    stream.write_all(&wire)
}

fn client_thread(
    address: String,
    name: String,
    password: String,
    data_path: Option<PathBuf>,
    tx_cmd: Receiver<ClientCmd>,
    tx_ev: Sender<RawEvent>,
    stop: Arc<AtomicBool>,
) {
    let fail = |msg: String| {
        let _ = tx_ev.send(RawEvent::Error(msg));
    };
    let addrs: Vec<SocketAddr> = match address.to_socket_addrs() {
        Ok(it) => it.collect(),
        Err(e) => {
            fail(format!("dirección inválida '{}': {}", address, e));
            return;
        }
    };
    if addrs.is_empty() {
        fail(format!("no se resolvió '{}'", address));
        return;
    }
    let mut stream = None;
    let mut last_err = String::new();
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, Duration::from_secs(5)) {
            Ok(s) => {
                stream = Some(s);
                break;
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    let Some(mut stream) = stream else {
        fail(format!(
            "no se pudo conectar a '{}': {} (revisa IP/puerto, firewall y reenvío TCP del router o usa una VPN LAN)",
            address, last_err
        ));
        return;
    };
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(8)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let mut data = match &data_path {
        Some(p) => ClientData::load(p),
        None => ClientData::default(),
    };

    // 1) Saludo en claro con clave efímera del cliente.
    let eph_sk = crypto::random_array::<32>();
    let eph_pub = crypto::x25519_base(&eph_sk);
    let mut hp = Vec::new();
    hp.extend_from_slice(&PROTOCOL_VERSION.to_le_bytes());
    push_str(&mut hp, GAME_VERSION);
    hp.extend_from_slice(&eph_pub);
    push_str(&mut hp, &name);
    if stream.write_all(&frame(C_HELLO, &hp)).is_err() {
        fail("el servidor cerró la conexión en el saludo".to_string());
        return;
    }

    let mut read_buf: Vec<u8> = Vec::new();
    let key_frame = match read_outer_frame(&mut stream, &mut read_buf, &stop) {
        Ok(f) => f,
        Err(e) => {
            if e == "cancelado" {
                let _ = tx_ev.send(RawEvent::Disconnected(e));
            } else {
                fail(e);
            }
            return;
        }
    };
    let Some(&kty) = key_frame.first() else {
        fail("respuesta de handshake vacía".into());
        return;
    };
    let mut kcur = Cursor::new(&key_frame[1..]);
    if kty == S_ERROR {
        let msg = kcur.string().unwrap_or_else(|| "error del servidor".into());
        fail(msg);
        return;
    }
    if kty != S_KEY {
        fail("el servidor no envió clave de sesión (¿versión antigua?)".into());
        return;
    }
    let proto = kcur.u16().unwrap_or(0);
    let Some(server_version) = kcur.string() else {
        fail("handshake inválido (el servidor no envió su versión; actualiza ambos lados)".into());
        return;
    };
    if proto != PROTOCOL_VERSION {
        fail(format!(
            "ERROR DE VERSIÓN: protocolo incompatible — cliente MineRust v{} (protocolo v{}), servidor MineRust v{} (protocolo v{}). Actualiza ambos lados a la misma versión.",
            GAME_VERSION, PROTOCOL_VERSION, server_version, proto
        ));
        return;
    }
    if !versions_compatible(GAME_VERSION, &server_version) {
        fail(version_mismatch_message(GAME_VERSION, &server_version));
        return;
    }
    let Some(server_pub) = kcur.array::<32>() else {
        fail("handshake inválido (clave del servidor)".into());
        return;
    };
    let Some(nonce) = kcur.array::<16>() else {
        fail("handshake inválido (nonce)".into());
        return;
    };
    if let Some(pinned) = data.fingerprint_for(&address) {
        if pinned != server_pub {
            fail("La identidad del servidor cambió (posible suplantación). Borra su huella en .minerust_client.dat solo si confías en el nuevo servidor.".into());
            return;
        }
    }
    let Some(shared) = crypto::x25519(&eph_sk, &server_pub) else {
        fail("acuerdo de claves fallido (clave del servidor inválida)".into());
        return;
    };
    let (c2s, s2c) = derive_session_keys(&shared, &nonce, &eph_pub, &server_pub);
    let send_key = c2s;
    let recv_key = s2c;
    let mut send_ctr = 0u64;
    let mut recv_ctr = 0u64;

    // 2) Autenticación cifrada (token guardado > contraseña > invitado nuevo).
    let (auth_mode, secret) = if let Some(tok) = data.token_for(&address, &name) {
        (0u8, tok)
    } else if !password.is_empty() {
        (1u8, password.clone())
    } else {
        (2u8, String::new())
    };
    let mut ap = Vec::new();
    ap.push(auth_mode);
    push_str(&mut ap, &secret);
    if write_secure_frame(&mut stream, &send_key, &mut send_ctr, C_AUTH, &ap).is_err() {
        fail("el servidor cerró la conexión durante la autenticación".to_string());
        return;
    }

    let mut info: Option<WelcomeInfo> = None;
    let mut local_name: Option<String> = None;
    let mut edits: Vec<BlockEdit> = Vec::new();
    let mut remotes: BTreeMap<u32, RemotePlayer> = BTreeMap::new();
    let mut pending_token = String::new();

    // 3) Bienvenida + jugadores + edits + Ready (todo cifrado).
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = tx_ev.send(RawEvent::Disconnected("cancelado".to_string()));
            return;
        }
        let payload = match read_secure_frame(
            &mut stream,
            &mut read_buf,
            &recv_key,
            &mut recv_ctr,
            &stop,
        ) {
            Ok(p) => p,
            Err(e) => {
                if e == "cancelado" {
                    let _ = tx_ev.send(RawEvent::Disconnected(e));
                } else {
                    fail(e);
                }
                return;
            }
        };
        let Some(&ty) = payload.first() else { continue };
        let mut cur = Cursor::new(&payload[1..]);
        match ty {
            S_WELCOME => {
                let mut version_error: Option<String> = None;
                let parse = (|| -> Option<WelcomeInfo> {
                    let proto = cur.u16()?;
                    let server_version = cur.string()?;
                    if proto != PROTOCOL_VERSION {
                        version_error = Some(format!(
                            "ERROR DE VERSIÓN: protocolo incompatible — cliente MineRust v{} (protocolo v{}), servidor MineRust v{} (protocolo v{})",
                            GAME_VERSION, PROTOCOL_VERSION, server_version, proto
                        ));
                        return None;
                    }
                    if !versions_compatible(GAME_VERSION, &server_version) {
                        version_error = Some(version_mismatch_message(GAME_VERSION, &server_version));
                        return None;
                    }
                    let player_id = cur.u32()?;
                    let account_id = cur.string()?;
                    let seed = cur.u32()?;
                    let world_time = cur.u32()?;
                    let max_players = cur.u8()?;
                    let motd = cur.string()?;
                    let name = cur.string()?;
                    let inventory = read_net_inventory(&mut cur)?;
                    let role = Role::from_u8(cur.u8()?);
                    let token = cur.string()?;
                    let profile_initialized = cur.u8()? != 0;
                    let profile = read_profile(&mut cur)?;
                    let world = read_world_state(&mut cur)?;
                    let new_account = cur.u8()? != 0;
                    let is_host = cur.u8()? != 0;
                    if !cur.done() {
                        return None;
                    }
                    Some(WelcomeInfo {
                        server_version,
                        protocol: proto,
                        player_id,
                        account_id,
                        seed,
                        world_time,
                        max_players,
                        motd,
                        name,
                        inventory,
                        role,
                        token,
                        profile_initialized,
                        profile,
                        world,
                        new_account,
                        is_host,
                    })
                })();
                let Some(wi) = parse else {
                    fail(version_error.unwrap_or_else(|| "bienvenida inválida".into()));
                    return;
                };
                pending_token = wi.token.clone();
                info = Some(wi);
            }
            S_JOIN => {
                if let (Some(id), Some(r), Some(g), Some(b), Some(nm)) =
                    (cur.u32(), cur.u8(), cur.u8(), cur.u8(), cur.string())
                {
                    if info.as_ref().map(|i| i.player_id) == Some(id) {
                        local_name = Some(nm.clone());
                    }
                    remotes.insert(
                        id,
                        RemotePlayer::new(id, nm, [r, g, b], PlayerNetState::default()),
                    );
                }
            }
            S_EDITS => {
                if let Some(batch) = decode_edits(&mut cur) {
                    edits.extend(batch);
                }
            }
            S_WORLD => {
                if let Some(ws) = read_world_state(&mut cur) {
                    let _ = tx_ev.send(RawEvent::World(ws));
                }
            }
            S_CHAT => {
                if let (Some(id), Some(text)) = (cur.u32(), cur.string()) {
                    let _ = tx_ev.send(RawEvent::Chat { id, text });
                }
            }
            S_SNAPSHOT => {}
            S_READY => break,
            S_ERROR => {
                let msg = cur.string().unwrap_or_else(|| "error del servidor".into());
                fail(msg);
                return;
            }
            _ => {}
        }
    }
    let Some(mut info) = info else {
        fail("el servidor no envió bienvenida".to_string());
        return;
    };
    if !pending_token.is_empty() {
        info.token = pending_token.clone();
        data.set_token(&address, &name, &pending_token);
    }
    if info.name.is_empty() {
        if let Some(nm) = &local_name {
            info.name = nm.clone();
        }
    }
    data.set_fingerprint(&address, server_pub);
    if let Some(p) = &data_path {
        let _ = data.save(p);
    }
    let _ = tx_ev.send(RawEvent::Joined {
        info: info.clone(),
        edits,
        remotes: remotes.values().cloned().collect(),
    });

    // 4) Bucle de streaming.
    let _ = stream.set_read_timeout(Some(Duration::from_millis(15)));
    let mut temporal_buf = [0u8; 4096];
    let mut salir = false;
    // Hasta que el bucle del juego envíe su primer estado real no se manda
    // keepalive con la posición por defecto (pisaría el C_TELEPORT inicial).
    let mut last_state: Option<PlayerNetState> = None;
    let mut last_sent = Instant::now();
    while !salir && !stop.load(Ordering::Relaxed) {
        loop {
            match tx_cmd.try_recv() {
                Ok(cmd) => {
                    let res = match cmd {
                        ClientCmd::State(st) => {
                            let st = st.sanitized();
                            last_state = Some(st);
                            last_sent = Instant::now();
                            let mut p = Vec::with_capacity(22);
                            push_state(&mut p, &st);
                            write_secure_frame(&mut stream, &send_key, &mut send_ctr, C_STATE, &p)
                        }
                        ClientCmd::Block(e) => {
                            let e = BlockEdit { y: e.y.clamp(0, NET_WORLD_HEIGHT - 1), dim: e.dim.min(2), ..e };
                            let mut p = Vec::with_capacity(12);
                            push_edit(&mut p, &e);
                            write_secure_frame(&mut stream, &send_key, &mut send_ctr, C_BLOCK, &p)
                        }
                        ClientCmd::PlayerAttack(a) => {
                            let p = encode_player_attack(&a);
                            write_secure_frame(&mut stream, &send_key, &mut send_ctr, C_PLAYER_ATTACK, &p)
                        }
                        ClientCmd::Inventory(inv) => {
                            let mut p = Vec::with_capacity((INVENTORY_SLOTS + ARMOR_SLOTS + 1) * 13 + 16);
                            push_net_inventory(&mut p, &inv);
                            write_secure_frame(&mut stream, &send_key, &mut send_ctr, C_INVENTORY, &p)
                        }
                        ClientCmd::Chat(txt) => {
                            let mut p = Vec::new();
                            push_str(&mut p, &txt);
                            write_secure_frame(&mut stream, &send_key, &mut send_ctr, C_CHAT, &p)
                        }
                        ClientCmd::Teleport { x, y, z, dim } => {
                            let mut p = Vec::with_capacity(13);
                            p.extend_from_slice(&x.to_le_bytes());
                            p.extend_from_slice(&y.to_le_bytes());
                            p.extend_from_slice(&z.to_le_bytes());
                            p.push(dim.min(2));
                            write_secure_frame(&mut stream, &send_key, &mut send_ctr, C_TELEPORT, &p)
                        }
                        ClientCmd::Profile(prof) => {
                            let mut p = Vec::new();
                            push_profile(&mut p, &prof.sanitized());
                            write_secure_frame(&mut stream, &send_key, &mut send_ctr, C_PLAYER, &p)
                        }
                        ClientCmd::Sleep => {
                            write_secure_frame(&mut stream, &send_key, &mut send_ctr, C_SLEEP, &[])
                        }
                        ClientCmd::Container(c) => {
                            let mut p = Vec::new();
                            push_container(&mut p, &c);
                            write_secure_frame(&mut stream, &send_key, &mut send_ctr, C_CONTAINER, &p)
                        }
                        ClientCmd::ContainerRemove(x, y, z) => {
                            let mut p = vec![0u8; 12];
                            p[0..4].copy_from_slice(&x.to_le_bytes());
                            p[4..8].copy_from_slice(&y.to_le_bytes());
                            p[8..12].copy_from_slice(&z.to_le_bytes());
                            write_secure_frame(&mut stream, &send_key, &mut send_ctr, C_CONTAINER_REMOVE, &p)
                        }
                        ClientCmd::DropSpawn(d) => {
                            let mut p = Vec::new();
                            push_drop_body(&mut p, &d);
                            write_secure_frame(&mut stream, &send_key, &mut send_ctr, C_DROP_SPAWN, &p)
                        }
                        ClientCmd::DropPick { id, remaining } => {
                            let mut p = Vec::with_capacity(5);
                            p.extend_from_slice(&id.to_le_bytes());
                            p.push(remaining);
                            write_secure_frame(&mut stream, &send_key, &mut send_ctr, C_DROP_PICK, &p)
                        }
                        ClientCmd::MobSnapshot(data) => {
                            let data: Vec<u8> = data.into_iter().take(60_000).collect();
                            write_secure_frame(&mut stream, &send_key, &mut send_ctr, C_MOB_SNAPSHOT, &data)
                        }
                        ClientCmd::MobAction(data) => {
                            let data: Vec<u8> = data.into_iter().take(512).collect();
                            write_secure_frame(&mut stream, &send_key, &mut send_ctr, C_MOB_ACTION, &data)
                        }
                        ClientCmd::Disconnect => {
                            salir = true;
                            write_secure_frame(&mut stream, &send_key, &mut send_ctr, C_DISCONNECT, &[])
                        }
                    };
                    if res.is_err() {
                        salir = true;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    salir = true;
                    break;
                }
            }
        }
        if salir {
            break;
        }
        if last_sent.elapsed() >= Duration::from_millis(CLIENT_KEEPALIVE_MS) {
            if let Some(st) = last_state {
                let mut p = Vec::with_capacity(22);
                push_state(&mut p, &st);
                if write_secure_frame(&mut stream, &send_key, &mut send_ctr, C_STATE, &p).is_err() {
                    break;
                }
                last_sent = Instant::now();
            }
        }
        // Procesa primero los frames ya presentes en el buffer.
        let frames = match extract_secure_frames(&mut read_buf, &recv_key, &mut recv_ctr) {
            Ok(f) => f,
            Err(e) => {
                let _ = tx_ev.send(RawEvent::Disconnected(e));
                return;
            }
        };
        if frames.is_empty() {
            match stream.read(&mut temporal_buf) {
                Ok(0) => {
                    let _ = tx_ev.send(RawEvent::Disconnected("el servidor cerró la conexión".into()));
                    return;
                }
                Ok(n) => {
                    read_buf.extend_from_slice(&temporal_buf[..n]);
                    if read_buf.len() > MAX_READ_BUF {
                        let _ = tx_ev.send(RawEvent::Disconnected("buffers de red desbordados".into()));
                        return;
                    }
                    match extract_secure_frames(&mut read_buf, &recv_key, &mut recv_ctr) {
                        Ok(f) => {
                            if let Err(e) = process_stream_frames(f, &tx_ev, &mut info, &local_name) {
                                let _ = tx_ev.send(RawEvent::Disconnected(e));
                                return;
                            }
                        }
                        Err(e) => {
                            let _ = tx_ev.send(RawEvent::Disconnected(e));
                            return;
                        }
                    }
                }
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => {
                    let _ = tx_ev.send(RawEvent::Disconnected(format!("error de red: {}", e)));
                    return;
                }
            }
        } else if let Err(e) = process_stream_frames(frames, &tx_ev, &mut info, &local_name) {
            let _ = tx_ev.send(RawEvent::Disconnected(e));
            return;
        }
    }
    let _ = tx_ev.send(RawEvent::Disconnected("desconectado".into()));
}

fn process_stream_frames(
    frames: Vec<Vec<u8>>,
    tx_ev: &Sender<RawEvent>,
    _info: &mut WelcomeInfo,
    _local_name: &Option<String>,
) -> Result<(), String> {
    for payload in frames {
        let Some(&ty) = payload.first() else { continue };
        let mut cur = Cursor::new(&payload[1..]);
        match ty {
            S_JOIN => {
                if let (Some(id), Some(r), Some(g), Some(b), Some(nm)) =
                    (cur.u32(), cur.u8(), cur.u8(), cur.u8(), cur.string())
                {
                    let _ = tx_ev.send(RawEvent::Join(RemotePlayer::new(
                        id,
                        nm,
                        [r, g, b],
                        PlayerNetState::default(),
                    )));
                }
            }
            S_LEAVE => {
                if let Some(id) = cur.u32() {
                    let _ = tx_ev.send(RawEvent::Leave(id));
                }
            }
            S_SNAPSHOT => {
                let _tick = cur.u32();
                let time = cur.u32().unwrap_or(0);
                if let Some(n) = cur.u16() {
                    let mut list = Vec::with_capacity(n as usize);
                    for _ in 0..n {
                        if let (Some(id), Some(st)) = (cur.u32(), read_state(&mut cur)) {
                            list.push((id, st));
                        }
                    }
                    if !list.is_empty() || n == 0 {
                        let _ = tx_ev.send(RawEvent::Snapshot { list, time });
                    }
                }
            }
            S_BLOCK => {
                if let Some(e) = parse_edit(&mut cur) {
                    let _ = tx_ev.send(RawEvent::Block(e));
                }
            }
            S_BLOCK_ACK => {
                if let Some(e) = parse_edit(&mut cur) {
                    let _ = tx_ev.send(RawEvent::BlockAck(e));
                }
            }
            S_BLOCK_REJECT => {
                if let Some(e) = parse_edit(&mut cur) {
                    let _ = tx_ev.send(RawEvent::BlockReject(e));
                }
            }
            S_PLAYER_HIT => {
                if let Some(h) = decode_player_hit(&payload[1..]) {
                    let _ = tx_ev.send(RawEvent::PlayerHit(h));
                }
            }
            S_CHAT => {
                if let (Some(id), Some(text)) = (cur.u32(), cur.string()) {
                    let _ = tx_ev.send(RawEvent::Chat { id, text });
                }
            }
            S_WORLD => {
                if let Some(ws) = read_world_state(&mut cur) {
                    let _ = tx_ev.send(RawEvent::World(ws));
                }
            }
            S_CORRECT => {
                if let Some(st) = read_state(&mut cur) {
                    let _ = tx_ev.send(RawEvent::Corrected(st));
                }
            }
            S_CONTAINER => {
                if let Some(c) = read_container(&mut cur) {
                    let _ = tx_ev.send(RawEvent::Container(c));
                }
            }
            S_CONTAINER_REMOVE => {
                if let (Some(x), Some(y), Some(z)) = (cur.i32(), cur.i32(), cur.i32()) {
                    let _ = tx_ev.send(RawEvent::ContainerRemove((x, y, z)));
                }
            }
            S_DROP_SPAWN => {
                if let Some(d) = read_net_drop(&mut cur) {
                    let _ = tx_ev.send(RawEvent::DropSpawn(d));
                }
            }
            S_DROP_REMOVE => {
                if let Some(id) = cur.u32() {
                    let _ = tx_ev.send(RawEvent::DropRemove(id));
                }
            }
            S_MOB_SNAPSHOT => {
                let data = payload[1..].to_vec();
                if data.len() <= 60_000 {
                    let _ = tx_ev.send(RawEvent::MobSnapshot(data));
                }
            }
            S_HOST => {
                if let Some(v) = cur.u8() {
                    let _ = tx_ev.send(RawEvent::Host(v != 0));
                }
            }
            S_MOB_ACTION => {
                let data = payload[1..].to_vec();
                if !data.is_empty() && data.len() <= 512 {
                    let _ = tx_ev.send(RawEvent::MobAction(data));
                }
            }
            S_ERROR => {
                let msg = cur.string().unwrap_or_else(|| "error del servidor".into());
                return Err(msg);
            }
            _ => {}
        }
    }
    Ok(())
}

use std::collections::BTreeMap;

// ---------------------------------------------------------------------------
// Cliente multijugador (API no bloqueante para el bucle del juego)
// ---------------------------------------------------------------------------

pub struct NetClient {
    tx_cmd: Option<Sender<ClientCmd>>,
    rx_ev: Option<Receiver<RawEvent>>,
    stop: Arc<AtomicBool>,
    connecting: bool,
    connected: bool,
    player_id: Option<u32>,
    seed: Option<u32>,
    address: String,
    remote: BTreeMap<u32, RemotePlayer>,
    local_server: Option<LocalServer>,
    local_port: Option<u16>,
    chat: Vec<(u32, String)>,
    local_name: String,
    local_role: Role,
    account_id: String,
    new_account: bool,
    last_inventory: Option<NetInventory>,
    last_profile: Option<NetPlayerProfile>,
    server_time: u32,
    world_state: ServerWorldState,
    client_data_path: Option<PathBuf>,
    is_host: bool,
}

impl Default for NetClient {
    fn default() -> Self {
        Self::new()
    }
}

impl NetClient {
    pub fn new() -> Self {
        NetClient {
            tx_cmd: None,
            rx_ev: None,
            stop: Arc::new(AtomicBool::new(false)),
            connecting: false,
            connected: false,
            player_id: None,
            seed: None,
            address: String::new(),
            remote: BTreeMap::new(),
            local_server: None,
            local_port: None,
            chat: Vec::new(),
            local_name: String::new(),
            local_role: Role::Player,
            account_id: String::new(),
            new_account: false,
            last_inventory: None,
            last_profile: None,
            server_time: 0,
            world_state: ServerWorldState::default(),
            client_data_path: None,
            is_host: false,
        }
    }

    pub fn set_client_data_path(&mut self, path: Option<PathBuf>) {
        self.client_data_path = path;
    }

    pub fn is_connecting(&self) -> bool {
        self.connecting
    }

    pub fn is_connected(&self) -> bool {
        self.connected
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    pub fn player_id(&self) -> Option<u32> {
        self.player_id
    }

    pub fn seed(&self) -> Option<u32> {
        self.seed
    }

    pub fn local_port(&self) -> Option<u16> {
        self.local_port
    }

    pub fn local_name(&self) -> &str {
        &self.local_name
    }

    pub fn local_role(&self) -> Role {
        self.local_role
    }

    pub fn account_id(&self) -> &str {
        &self.account_id
    }

    pub fn is_new_account(&self) -> bool {
        self.new_account
    }

    pub fn server_time(&self) -> u32 {
        self.server_time
    }

    pub fn world_state(&self) -> ServerWorldState {
        self.world_state
    }

    pub fn remote_players(&self) -> impl Iterator<Item = &RemotePlayer> {
        self.remote.values()
    }

    pub fn remote_count(&self) -> usize {
        self.remote.len()
    }

    pub fn player_count(&self) -> usize {
        self.remote.len() + if self.connected { 1 } else { 0 }
    }

    pub fn update_animations(&mut self, dt: f32) {
        for r in self.remote.values_mut() {
            advance_walk_cycle(r, dt);
        }
    }

    pub fn chat_log(&self) -> &[(u32, String)] {
        &self.chat
    }

    pub fn player_name_by_id(&self, id: u32) -> String {
        if id == 0 {
            return "Servidor".to_string();
        }
        if Some(id) == self.player_id {
            "Tú".to_string()
        } else {
            self.remote
                .get(&id)
                .map(|r| r.name.clone())
                .unwrap_or_else(|| format!("Jugador {}", id))
        }
    }

    pub fn connect(&mut self, address: &str, name: &str) -> Result<(), String> {
        self.connect_with_password(address, name, "")
    }

    pub fn connect_with_password(
        &mut self,
        address: &str,
        name: &str,
        password: &str,
    ) -> Result<(), String> {
        if self.connecting || self.connected {
            return Err("ya hay una conexión multijugador activa".to_string());
        }
        let addr = normalize_address(address)?;
        let (tx_cmd, rx_cmd) = mpsc::channel();
        let (tx_ev, rx_ev) = mpsc::channel();
        self.stop = Arc::new(AtomicBool::new(false));
        let stop = self.stop.clone();
        let addr_thread = addr.clone();
        let name_thread = sanitize_name(name);
        let password_thread: String = password
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_PASSWORD_LEN)
            .collect();
        let data_path = self.client_data_path.clone();
        self.local_name = name_thread.clone();
        self.last_inventory = None;
        self.last_profile = None;
        self.local_role = Role::Player;
        self.account_id.clear();
        self.new_account = false;
        self.world_state = ServerWorldState::default();
        self.server_time = 0;
        self.is_host = false;
        thread::Builder::new()
            .name("minerust-client-net".to_string())
            .spawn(move || {
                client_thread(
                    addr_thread,
                    name_thread,
                    password_thread,
                    data_path,
                    rx_cmd,
                    tx_ev,
                    stop,
                )
            })
            .map_err(|e| format!("no se pudo crear el hilo de red: {}", e))?;
        self.tx_cmd = Some(tx_cmd);
        self.rx_ev = Some(rx_ev);
        self.connecting = true;
        self.connected = false;
        self.player_id = None;
        self.seed = None;
        self.remote.clear();
        self.chat.clear();
        self.address = addr;
        Ok(())
    }

    pub fn host_and_connect(
        &mut self,
        bind: &str,
        port: u16,
        save_path: Option<String>,
        seed: Option<u32>,
        motd: &str,
        name: &str,
    ) -> Result<String, String> {
        let mut settings = ServerSettings::default();
        settings.bind = bind.to_string();
        settings.port = port;
        settings.seed = seed;
        settings.save_path = save_path;
        settings.motd = motd.to_string();
        settings.lan_announce = false;
        self.host_and_connect_with_settings(&settings, name, "")
    }

    pub fn host_and_connect_with_settings(
        &mut self,
        settings: &ServerSettings,
        name: &str,
        password: &str,
    ) -> Result<String, String> {
        if self.connecting || self.connected {
            return Err("ya hay una conexión multijugador activa".to_string());
        }
        let srv = LocalServer::start_with_settings(settings)?;
        let addr = srv.addr;
        let connect_addr = if addr.ip().is_unspecified() {
            format!("127.0.0.1:{}", addr.port())
        } else {
            format!("{}", addr)
        };
        self.local_port = Some(addr.port());
        self.local_server = Some(srv);
        if let Err(e) = self.connect_with_password(&connect_addr, name, password) {
            self.local_server = None;
            self.local_port = None;
            return Err(e);
        }
        self.address = format!("local:{}", addr.port());
        Ok(self.address.clone())
    }

    pub fn disconnect(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(tx) = self.tx_cmd.take() {
            let _ = tx.send(ClientCmd::Disconnect);
        }
        self.tx_cmd = None;
        self.rx_ev = None;
        self.connecting = false;
        self.connected = false;
        self.player_id = None;
        self.seed = None;
        self.remote.clear();
        self.chat.clear();
        self.local_server = None;
        self.local_port = None;
        self.local_name.clear();
        self.local_role = Role::Player;
        self.account_id.clear();
        self.new_account = false;
        self.last_inventory = None;
        self.last_profile = None;
        self.is_host = false;
    }

    pub fn is_host(&self) -> bool {
        self.is_host
    }

    pub fn send_state(&self, state: PlayerNetState) {
        if !self.connected {
            return;
        }
        if let Some(tx) = &self.tx_cmd {
            let _ = tx.send(ClientCmd::State(state.sanitized()));
        }
    }

    pub fn send_block(&self, edit: BlockEdit) {
        if !self.connected {
            return;
        }
        if let Some(tx) = &self.tx_cmd {
            let _ = tx.send(ClientCmd::Block(edit));
        }
    }

    pub fn send_player_attack(&self, attack: NetPlayerAttack) {
        if !self.connected {
            return;
        }
        if let Some(tx) = &self.tx_cmd {
            let _ = tx.send(ClientCmd::PlayerAttack(attack.sanitized()));
        }
    }

    pub fn send_chat(&self, text: &str) {
        if !self.connected {
            return;
        }
        if let Some(tx) = &self.tx_cmd {
            let _ = tx.send(ClientCmd::Chat(text.chars().take(MAX_CHAT_LEN).collect()));
        }
    }

    pub fn send_teleport(&self, x: f32, y: f32, z: f32, dim: u8) {
        if !self.connected {
            return;
        }
        if let Some(tx) = &self.tx_cmd {
            let _ = tx.send(ClientCmd::Teleport { x, y, z, dim: dim.min(2) });
        }
    }

    pub fn send_sleep(&self) {
        if !self.connected {
            return;
        }
        if let Some(tx) = &self.tx_cmd {
            let _ = tx.send(ClientCmd::Sleep);
        }
    }

    pub fn sync_profile(&mut self, profile: NetPlayerProfile) {
        if !self.connected {
            self.last_profile = None;
            return;
        }
        let p = profile.sanitized();
        if self.last_profile == Some(p) {
            return;
        }
        if let Some(tx) = &self.tx_cmd {
            if tx.send(ClientCmd::Profile(p)).is_ok() {
                self.last_profile = Some(p);
            }
        }
    }

    pub fn sync_inventory(&mut self, inv: NetInventory) {
        if !self.connected {
            self.last_inventory = None;
            return;
        }
        let inv = inv.sanitized();
        if self.last_inventory.as_ref() == Some(&inv) {
            return;
        }
        if let Some(tx) = &self.tx_cmd {
            if tx.send(ClientCmd::Inventory(inv.clone())).is_ok() {
                self.last_inventory = Some(inv);
            }
        }
    }

    pub fn send_container(&self, container: &NetContainer) {
        if !self.connected {
            return;
        }
        if let Some(tx) = &self.tx_cmd {
            let _ = tx.send(ClientCmd::Container(container.sanitized()));
        }
    }

    pub fn send_container_remove(&self, x: i32, y: i32, z: i32) {
        if !self.connected {
            return;
        }
        if let Some(tx) = &self.tx_cmd {
            let _ = tx.send(ClientCmd::ContainerRemove(x, y, z));
        }
    }

    pub fn send_drop_spawn(&self, d: NetDrop) {
        if !self.connected {
            return;
        }
        if let Some(tx) = &self.tx_cmd {
            let _ = tx.send(ClientCmd::DropSpawn(d));
        }
    }

    pub fn send_drop_pick(&self, id: u32, remaining: u8) {
        if !self.connected || id == 0 {
            return;
        }
        if let Some(tx) = &self.tx_cmd {
            let _ = tx.send(ClientCmd::DropPick { id, remaining });
        }
    }

    pub fn send_mob_snapshot(&self, data: &[u8]) {
        if !self.connected || data.is_empty() || data.len() > 60_000 {
            return;
        }
        if let Some(tx) = &self.tx_cmd {
            let _ = tx.send(ClientCmd::MobSnapshot(data.to_vec()));
        }
    }

    pub fn send_mob_action(&self, data: &[u8]) {
        if !self.connected || data.is_empty() || data.len() > 512 {
            return;
        }
        if let Some(tx) = &self.tx_cmd {
            let _ = tx.send(ClientCmd::MobAction(data.to_vec()));
        }
    }

    pub fn poll(&mut self) -> Vec<NetEvent> {
        let mut out = Vec::new();
        let mut events: Vec<RawEvent> = Vec::new();
        if let Some(rx) = &self.rx_ev {
            let mut had_terminal = false;
            loop {
                match rx.try_recv() {
                    Ok(ev) => {
                        if matches!(ev, RawEvent::Error(_) | RawEvent::Disconnected(_)) {
                            had_terminal = true;
                        }
                        events.push(ev);
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        // Si el hilo ya envió un error/desconexión explícito
                        // (p. ej. ERROR DE VERSIÓN en el handshake), no lo
                        // tapamos con un genérico al cerrarse el canal.
                        if !had_terminal && (self.connecting || self.connected) {
                            events.push(RawEvent::Error(
                                "el hilo de red terminó inesperadamente".to_string(),
                            ));
                        }
                        break;
                    }
                }
            }
        }
        for ev in events {
            match ev {
                RawEvent::Joined { info, edits, remotes } => {
                    self.connecting = false;
                    self.connected = true;
                    self.player_id = Some(info.player_id);
                    self.seed = Some(info.seed);
                    self.local_name = info.name.clone();
                    self.local_role = info.role;
                    self.account_id = info.account_id.clone();
                    self.new_account = info.new_account;
                    self.is_host = info.is_host;
                    self.world_state = info.world;
                    self.server_time = info.world.time;
                    self.last_inventory = None;
                    self.last_profile = if info.profile_initialized {
                        Some(info.profile)
                    } else {
                        None
                    };
                    self.remote.clear();
                    for r in remotes {
                        if r.id != info.player_id {
                            self.remote.insert(r.id, r);
                        }
                    }
                    out.push(NetEvent::Joined { info, edits });
                }
                RawEvent::Join(r) => {
                    if Some(r.id) == self.player_id {
                        self.local_name = r.name;
                    } else {
                        self.remote
                            .entry(r.id)
                            .and_modify(|old| {
                                old.name = r.name.clone();
                                old.color = r.color;
                            })
                            .or_insert(r);
                    }
                }
                RawEvent::Leave(id) => {
                    self.remote.remove(&id);
                }
                RawEvent::Snapshot { list, time } => {
                    self.server_time = time;
                    self.world_state.time = time;
                    for (id, st) in list {
                        if Some(id) == self.player_id {
                            continue;
                        }
                        if let Some(r) = self.remote.get_mut(&id) {
                            r.update_from_snapshot(st);
                        }
                    }
                }
                RawEvent::Block(e) => {
                    out.push(NetEvent::Block(e));
                }
                RawEvent::BlockAck(e) => {
                    out.push(NetEvent::BlockAck(e));
                }
                RawEvent::BlockReject(e) => {
                    out.push(NetEvent::BlockReject(e));
                }
                RawEvent::PlayerHit(h) => {
                    out.push(NetEvent::PlayerHit(h));
                }
                RawEvent::Chat { id, text } => {
                    if self.chat.len() >= 200 {
                        self.chat.remove(0);
                    }
                    self.chat.push((id, text));
                }
                RawEvent::World(ws) => {
                    self.server_time = ws.time;
                    self.world_state = ws;
                    out.push(NetEvent::World(ws));
                }
                RawEvent::Corrected(st) => {
                    out.push(NetEvent::Corrected(st));
                }
                RawEvent::Container(c) => {
                    out.push(NetEvent::Container(c));
                }
                RawEvent::ContainerRemove(pos) => {
                    out.push(NetEvent::ContainerRemoved(pos));
                }
                RawEvent::DropSpawn(d) => {
                    out.push(NetEvent::DropSpawn(d));
                }
                RawEvent::DropRemove(id) => {
                    out.push(NetEvent::DropRemoved(id));
                }
                RawEvent::MobSnapshot(data) => {
                    out.push(NetEvent::MobSnapshot(data));
                }
                RawEvent::MobAction(data) => {
                    out.push(NetEvent::MobAction(data));
                }
                RawEvent::Host(is_host) => {
                    self.is_host = is_host;
                    out.push(NetEvent::Host(is_host));
                }
                RawEvent::Disconnected(reason) => {
                    let was_active = self.connecting || self.connected;
                    self.connecting = false;
                    self.connected = false;
                    self.remote.clear();
                    self.last_inventory = None;
                    self.last_profile = None;
                    if was_active {
                        out.push(NetEvent::Disconnected(reason));
                    }
                }
                RawEvent::Error(reason) => {
                    let was_active = self.connecting || self.connected;
                    self.connecting = false;
                    self.connected = false;
                    self.remote.clear();
                    self.last_inventory = None;
                    self.last_profile = None;
                    if was_active || !reason.is_empty() {
                        out.push(NetEvent::Error(reason));
                    }
                }
            }
        }
        out
    }
}

impl Drop for NetClient {
    fn drop(&mut self) {
        self.disconnect();
    }
}

// ---------------------------------------------------------------------------
// CLI del servidor dedicado
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct ServerConfig {
    pub bind: String,
    pub port: u16,
    pub seed: Option<u32>,
    pub max_players: usize,
    pub save_path: Option<String>,
    pub motd: String,
    pub help: bool,
    pub config_path: Option<String>,
    pub whitelist: bool,
    pub enforce_whitelist: bool,
    pub spawn_protection: u8,
    pub pvp: bool,
    pub difficulty: u8,
    pub gamemode: u8,
    pub backup_count: u8,
    pub lan_announce: bool,
    pub max_tick_time_ms: u32,
}

impl Default for ServerConfig {
    fn default() -> Self {
        let s = ServerSettings::default();
        ServerConfig {
            bind: s.bind,
            port: s.port,
            seed: s.seed,
            max_players: s.max_players,
            save_path: s.save_path,
            motd: s.motd,
            help: false,
            config_path: None,
            whitelist: s.whitelist,
            enforce_whitelist: s.enforce_whitelist,
            spawn_protection: s.spawn_protection,
            pvp: s.pvp,
            difficulty: s.difficulty,
            gamemode: s.gamemode,
            backup_count: s.backup_count,
            lan_announce: true,
            max_tick_time_ms: s.max_tick_time_ms,
        }
    }
}

impl ServerConfig {
    fn from_settings(s: ServerSettings, config_path: Option<String>) -> Self {
        ServerConfig {
            bind: s.bind,
            port: s.port,
            seed: s.seed,
            max_players: s.max_players,
            save_path: s.save_path,
            motd: s.motd,
            help: false,
            config_path,
            whitelist: s.whitelist,
            enforce_whitelist: s.enforce_whitelist,
            spawn_protection: s.spawn_protection,
            pvp: s.pvp,
            difficulty: s.difficulty,
            gamemode: s.gamemode,
            backup_count: s.backup_count,
            lan_announce: s.lan_announce,
            max_tick_time_ms: s.max_tick_time_ms,
        }
    }

    fn to_settings(&self) -> ServerSettings {
        ServerSettings {
            bind: self.bind.clone(),
            port: self.port,
            seed: self.seed,
            max_players: self.max_players,
            save_path: self.save_path.clone(),
            motd: self.motd.clone(),
            whitelist: self.whitelist,
            enforce_whitelist: self.enforce_whitelist,
            spawn_protection: self.spawn_protection,
            pvp: self.pvp,
            difficulty: self.difficulty,
            gamemode: self.gamemode,
            backup_count: self.backup_count,
            lan_announce: self.lan_announce,
            max_tick_time_ms: self.max_tick_time_ms,
        }
    }
}

fn find_config_arg(args: &[String]) -> Option<String> {
    let mut i = 0usize;
    while i < args.len() {
        if args[i] == "--config" {
            return args.get(i + 1).cloned();
        }
        i += 1;
    }
    None
}

fn parse_server_args_with_base(args: &[String], mut cfg: ServerConfig) -> Result<ServerConfig, String> {
    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        let next = |i: &mut usize| -> Result<String, String> {
            *i += 1;
            args.get(*i)
                .cloned()
                .ok_or_else(|| format!("falta valor para '{}'", a))
        };
        match a {
            "--help" | "-h" => cfg.help = true,
            "--config" => cfg.config_path = Some(next(&mut i)?),
            "--bind" => cfg.bind = next(&mut i)?,
            "--port" => {
                let v = next(&mut i)?;
                let p: u16 = v.parse().map_err(|_| format!("puerto inválido: {}", v))?;
                if p == 0 {
                    return Err("el puerto del servidor no puede ser 0".into());
                }
                cfg.port = p;
            }
            "--seed" => {
                let v = next(&mut i)?;
                cfg.seed = Some(v.parse::<u32>().map_err(|_| format!("semilla inválida: {}", v))?);
            }
            "--max-players" => {
                let v = next(&mut i)?;
                let n: usize = v.parse().map_err(|_| format!("max-players inválido: {}", v))?;
                if n == 0 || n > MAX_PLAYERS {
                    return Err(format!("max-players debe estar en 1..={}", MAX_PLAYERS));
                }
                cfg.max_players = n;
            }
            "--world" => cfg.save_path = Some(next(&mut i)?),
            "--no-save" => cfg.save_path = None,
            "--motd" => {
                cfg.motd = next(&mut i)?.chars().take(MAX_MOTD_LEN).collect();
            }
            "--whitelist" => cfg.whitelist = true,
            "--spawn-protection" => {
                let v = next(&mut i)?;
                let n: u16 = v.parse().map_err(|_| format!("spawn-protection inválido: {}", v))?;
                cfg.spawn_protection = n.min(128) as u8;
            }
            "--difficulty" => {
                let v = next(&mut i)?;
                cfg.difficulty = parse_difficulty(&v)
                    .ok_or_else(|| format!("dificultad inválida: {}", v))?;
            }
            "--pvp" => {
                let v = next(&mut i)?;
                cfg.pvp = matches!(v.to_ascii_lowercase().as_str(), "on" | "true" | "1" | "yes");
            }
            "--no-lan" => cfg.lan_announce = false,
            "--max-tick-time" => {
                let v = next(&mut i)?;
                let n: u64 = v
                    .parse()
                    .map_err(|_| format!("max-tick-time inválido: {}", v))?;
                cfg.max_tick_time_ms = if n == 0 {
                    0
                } else {
                    n.min(3_600_000) as u32
                };
            }
            other => return Err(format!("argumento desconocido: '{}' (usa --help)", other)),
        }
        i += 1;
    }
    Ok(cfg)
}

/// Parsea argumentos del servidor dedicado con los valores por defecto.
pub fn parse_server_args(args: &[String]) -> Result<ServerConfig, String> {
    parse_server_args_with_base(args, ServerConfig::default())
}

#[cfg(unix)]
mod signal {
    use std::sync::atomic::{AtomicBool, Ordering};
    pub static REQUESTED: AtomicBool = AtomicBool::new(false);
    extern "C" fn handler(_sig: i32) {
        REQUESTED.store(true, Ordering::SeqCst);
    }
    pub fn install() {
        REQUESTED.store(false, Ordering::SeqCst);
        unsafe {
            extern "C" {
                fn signal(signum: i32, handler: usize) -> usize;
            }
            // SIGINT = 2, SIGTERM = 15 (Linux/macOS/BSD).
            signal(2, handler as *const () as usize);
            signal(15, handler as *const () as usize);
        }
    }
    pub fn requested() -> bool {
        REQUESTED.load(Ordering::Relaxed)
    }
}

#[cfg(not(unix))]
mod signal {
    pub fn install() {}
    pub fn requested() -> bool {
        false
    }
}

/// Arranca el servidor dedicado en primer plano hasta Ctrl+C o `stop`.
pub fn run_dedicated_server(args: Vec<String>) -> Result<(), String> {
    let explicit_config = find_config_arg(&args);
    let config_path = explicit_config.clone().unwrap_or_else(|| "server.properties".to_string());
    let path = PathBuf::from(&config_path);
    let settings_opt = ServerSettings::load_file(&path)?;
    let base_settings = if let Some(s) = settings_opt {
        s
    } else {
        if explicit_config.is_some() {
            return Err(format!("no existe el archivo de configuración '{}'", config_path));
        }
        let mut s = ServerSettings::default();
        s.lan_announce = true;
        // Crear server.properties por defecto (como el servidor vanilla).
        let _ = std::fs::write(&path, s.to_properties());
        s
    };
    let base_cfg = ServerConfig::from_settings(base_settings, explicit_config.clone());
    let cfg = parse_server_args_with_base(&args, base_cfg)?;
    if cfg.help {
        println!("Uso: minerust-servidor [opciones]");
        println!("  --config <ruta>      Archivo de propiedades (defecto server.properties)");
        println!("  --bind <ip>          IP de escucha (defecto 0.0.0.0)");
        println!("  --port <puerto>      Puerto TCP (defecto {})", DEFAULT_PORT);
        println!("  --seed <u32>         Semilla para mundo nuevo (defecto 1337)");
        println!("  --max-players <1-{}> Jugadores máximos", MAX_PLAYERS);
        println!("  --world <ruta>       Guardado del servidor (defecto servidor.mcworld)");
        println!("  --no-save            Servidor en memoria (no guarda)");
        println!("  --motd <texto>       Mensaje de bienvenida");
        println!("  --whitelist          Activa la lista blanca");
        println!("  --spawn-protection <n> Radio de protección del spawn (0 off)");
        println!("  --difficulty <n>     peaceful|easy|normal|hard");
        println!("  --pvp <on|off>       PvP activado/desactivado");
        println!("  --no-lan             No anunciar por LAN multicast");
        println!("  --max-tick-time <ms> Watchdog: límite de duración de un tick (0 desactiva)");
        println!("Los valores de server.properties se usan como base; los flags CLI los sobrescriben.");
        return Ok(());
    }
    let settings = cfg.to_settings();
    let srv = LocalServer::start_with_settings(&settings)?;
    println!(
        "[servidor] MineRust v{} protocolo v{} — escuchando en {} (máx {} jugadores)",
        env!("CARGO_PKG_VERSION"),
        PROTOCOL_VERSION,
        srv.addr,
        settings.max_players
    );
    println!(
        "[servidor] mundo: {} — semilla: {} — configuración: {} — Ctrl+C o 'stop' para parar",
        settings.save_path.as_deref().unwrap_or("(memoria, sin guardado)"),
        settings.seed.unwrap_or(1337),
        config_path
    );
    signal::install();
    let tx = srv.console_sender();
    thread::spawn(move || {
        use std::io::BufRead;
        for line in std::io::stdin().lock().lines().flatten() {
            let t = line.trim();
            if t.is_empty() {
                continue;
            }
            if tx.send(t.to_string()).is_err() {
                break;
            }
        }
    });
    let flag = srv.shutdown_flag();
    while !flag.load(Ordering::Relaxed) && !signal::requested() {
        thread::sleep(Duration::from_millis(100));
    }
    if signal::requested() {
        println!("[servidor] señal recibida: guardando y deteniendo…");
    }
    drop(srv);
    println!("[servidor] detenido");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_file(tag: &str) -> PathBuf {
        let n = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "minerust_srv_{}_{}_{}.mcworld",
            tag,
            std::process::id(),
            n
        ))
    }

    fn cleanup_save(path: &Path) {
        let base = path.display().to_string();
        let _ = std::fs::remove_file(path);
        for suffix in [".tmp", ".bak", ".bak.1", ".bak.2", ".bak.3"] {
            let _ = std::fs::remove_file(format!("{}{}", base, suffix));
        }
    }

    fn wait_joined(
        c: &mut NetClient,
        timeout: Duration,
    ) -> Result<(WelcomeInfo, Vec<BlockEdit>), String> {
        let t0 = Instant::now();
        while t0.elapsed() < timeout {
            for e in c.poll() {
                match e {
                    NetEvent::Disconnected(r) | NetEvent::Error(r) => return Err(r),
                    NetEvent::Joined { info, edits } => return Ok((info, edits)),
                    _ => {}
                }
            }
            thread::sleep(Duration::from_millis(5));
        }
        Err("timeout esperando Joined".into())
    }

    fn wait_until<F: FnMut(&mut NetClient) -> bool>(
        c: &mut NetClient,
        timeout: Duration,
        mut f: F,
    ) -> bool {
        let t0 = Instant::now();
        while t0.elapsed() < timeout {
            if f(c) {
                return true;
            }
            thread::sleep(Duration::from_millis(8));
        }
        f(c)
    }

    fn wait_error(c: &mut NetClient, timeout: Duration) -> Option<String> {
        let t0 = Instant::now();
        while t0.elapsed() < timeout {
            for e in c.poll() {
                match e {
                    NetEvent::Error(r) | NetEvent::Disconnected(r) => return Some(r),
                    _ => {}
                }
            }
            thread::sleep(Duration::from_millis(5));
        }
        None
    }

    #[test]
    fn direccion_nombre_invitacion_y_lan() {
        assert_eq!(normalize_address("127.0.0.1").unwrap(), "127.0.0.1:25565");
        assert_eq!(normalize_address(" ejemplo.com:1234 ").unwrap(), "ejemplo.com:1234");
        assert!(normalize_address("   ").is_err());
        assert_eq!(sanitize_name("  pepe_01! "), "pepe_01");
        assert_eq!(sanitize_name(""), "Jugador");
        let c1 = player_color(1);
        assert_eq!(c1, player_color(1));
        assert_ne!(c1, player_color(2));

        let inv = format_invite("192.168.1.5:25565");
        assert_eq!(inv, "minerust://192.168.1.5:25565");
        assert_eq!(parse_invite(&inv).as_deref(), Some("192.168.1.5:25565"));
        assert_eq!(parse_invite("minerust:[::1]:25565").as_deref(), Some("[::1]:25565"));
        assert_eq!(parse_invite("127.0.0.1:25565"), None);

        let announce = format_lan_announce(25565, "Sala de prueba", 2, 16);
        let s = parse_lan_announce(&announce, Ipv4Addr::new(192, 168, 0, 42)).unwrap();
        assert_eq!(s.address, "192.168.0.42:25565");
        assert_eq!(s.motd, "Sala de prueba");
        assert_eq!(s.players, 2);
        assert_eq!(s.max_players, 16);
        assert!(parse_lan_announce(b"basura", Ipv4Addr::LOCALHOST).is_none());
    }

    #[test]
    fn parseo_de_argumentos_y_properties() {
        let args: Vec<String> =
            "--bind 127.0.0.1 --port 12345 --seed 42 --max-players 4 --world srv.mcworld --motd hola --whitelist --spawn-protection 8 --difficulty hard --pvp off --no-lan"
                .split_whitespace()
                .map(String::from)
                .collect();
        let cfg = parse_server_args(&args).unwrap();
        assert_eq!(cfg.bind, "127.0.0.1");
        assert_eq!(cfg.port, 12345);
        assert_eq!(cfg.seed, Some(42));
        assert_eq!(cfg.max_players, 4);
        assert_eq!(cfg.save_path.as_deref(), Some("srv.mcworld"));
        assert_eq!(cfg.motd, "hola");
        assert!(cfg.whitelist);
        assert_eq!(cfg.spawn_protection, 8);
        assert_eq!(cfg.difficulty, 3);
        assert!(!cfg.pvp);
        assert!(!cfg.lan_announce);
        assert!(parse_server_args(&["--port".into(), "0".into()]).is_err());
        assert!(parse_server_args(&["--max-players".into(), "99".into()]).is_err());
        assert!(parse_server_args(&["--desconocido".into()]).is_err());

        let props = "# comentario\nserver-port=25566\nmax-players=7\nmotd=Mi servidor\nwhite-list=true\nspawn-protection=0\npvp=false\ndifficulty=easy\nlevel-name=otro.mcworld\nbackup-count=2\nlan-announce=false\nmax-tick-time=4500\n";
        let s = ServerSettings::from_properties(props);
        assert_eq!(s.port, 25566);
        assert_eq!(s.max_players, 7);
        assert_eq!(s.motd, "Mi servidor");
        assert!(s.whitelist);
        assert_eq!(s.spawn_protection, 0);
        assert!(!s.pvp);
        assert_eq!(s.difficulty, 1);
        assert_eq!(s.save_path.as_deref(), Some("otro.mcworld"));
        assert_eq!(s.backup_count, 2);
        assert!(!s.lan_announce);
        assert_eq!(s.max_tick_time_ms, 4500);
        let round = ServerSettings::from_properties(&s.to_properties());
        assert_eq!(round.port, s.port);
        assert_eq!(round.motd, s.motd);
        assert_eq!(round.difficulty, s.difficulty);
        assert_eq!(round.whitelist, s.whitelist);
        assert_eq!(round.spawn_protection, s.spawn_protection);
        assert_eq!(round.pvp, s.pvp);
        assert_eq!(round.max_tick_time_ms, 4500);
        let wd = parse_server_args(&["--max-tick-time".into(), "0".into()]).unwrap();
        assert_eq!(wd.max_tick_time_ms, 0);
        // base de properties + override CLI
        let base = ServerConfig::from_settings(s.clone(), None);
        let over = parse_server_args_with_base(&["--port".into(), "1234".into()], base).unwrap();
        assert_eq!(over.port, 1234);
        assert_eq!(over.motd, "Mi servidor");
        assert!(over.whitelist);
    }

    #[test]
    fn client_data_persiste_token_huella_y_servidores() {
        let p = tmp_file("client");
        let _ = std::fs::remove_file(&p);
        let mut d = ClientData::default();
        d.record_server("1.2.3.4:25565", "Ana", "MOTD de prueba", 3, 10);
        d.set_fingerprint("1.2.3.4:25565", [7u8; 32]);
        let tok = crypto::hex_encode(&crypto::random_array::<32>());
        d.set_token("1.2.3.4:25565", "Ana", &tok);
        d.save(&p).unwrap();
        let back = ClientData::load(&p);
        assert_eq!(back.servers.len(), 1);
        assert_eq!(back.servers[0].address, "1.2.3.4:25565");
        assert_eq!(back.servers[0].motd, "MOTD de prueba");
        assert_eq!(back.servers[0].name, "Ana");
        assert_eq!(back.fingerprint_for("1.2.3.4:25565"), Some([7u8; 32]));
        assert_eq!(back.token_for("1.2.3.4:25565", "Ana").as_deref(), Some(tok.as_str()));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn servidor_cliente_edits_por_dimension_y_variante_persisten() {
        let save = tmp_file("persist");
        cleanup_save(&save);
        let mut srv = LocalServer::start(
            "127.0.0.1",
            0,
            Some(1337),
            4,
            Some(save.clone()),
            "test",
        )
        .unwrap();
        let addr = format!("127.0.0.1:{}", srv.addr.port());

        let mut a = NetClient::new();
        a.connect_with_password(&addr, "Ana", "clave").unwrap();
        let (info_a, edits0) = wait_joined(&mut a, Duration::from_secs(3)).unwrap();
        assert_eq!(info_a.seed, 1337);
        assert_eq!(info_a.max_players, 4);
        assert!(edits0.is_empty());
        assert_eq!(info_a.name, "Ana");
        assert_eq!(info_a.role, Role::Owner, "la primera cuenta es propietaria");
        assert_eq!(info_a.inventory, starter_kit_inventory(), "kit inicial");
        assert!(info_a.new_account);
        assert!(info_a.profile_initialized == false);
        assert!(a.is_connected());

        let mut b = NetClient::new();
        b.connect(&addr, "Beto").unwrap();
        let (info_b, _) = wait_joined(&mut b, Duration::from_secs(3)).unwrap();
        assert_eq!(info_b.role, Role::Player);
        assert_eq!(info_b.inventory, starter_kit_inventory());

        let seen_a = wait_until(&mut a, Duration::from_secs(2), |a| {
            let _ = a.poll();
            a.remote_count() >= 1
        });
        let seen_b = wait_until(&mut b, Duration::from_secs(2), |b| {
            let _ = b.poll();
            b.remote_count() >= 1
        });
        assert!(seen_a && seen_b, "los clientes deben verse entre sí");

        // B mueve su estado; A lo recibe por snapshot.
        b.send_state(PlayerNetState {
            x: 123.5,
            y: 25.0,
            z: 88.25,
            yaw: 1.0,
            pitch: 0.0,
            flags: 0,
            dim: 0,
        });
        let got_pos = wait_until(&mut a, Duration::from_secs(2), |a| {
            let _ = b.poll();
            let _ = a.poll();
            a.remote_players()
                .next()
                .map(|r| (r.state.x - 123.5).abs() < 0.01 && (r.state.z - 88.25).abs() < 0.01)
                .unwrap_or(false)
        });
        assert!(got_pos, "el snapshot debe propagar posiciones");

        // Edits: el primero en Overworld con variante; el segundo en Nether.
        // (Lejos del spawn para no chocar con la protección 33×33.)
        a.send_state(PlayerNetState {
            x: 60.5,
            y: 20.0,
            z: 60.5,
            yaw: 0.0,
            pitch: 0.0,
            flags: 0,
            dim: 0,
        });
        let ed = BlockEdit { x: 60, y: 20, z: 60, block: 1, variant: 3, dim: 0 };
        a.send_block(ed);
        let got_edit = wait_until(&mut b, Duration::from_secs(2), |b| {
            b.poll().into_iter().any(|ev| matches!(ev, NetEvent::Block(g) if g == ed))
        });
        assert!(got_edit, "el edit de Overworld se replica con variante");
        a.send_state(PlayerNetState {
            x: 60.5,
            y: 20.0,
            z: 60.5,
            yaw: 0.0,
            pitch: 0.0,
            flags: 0,
            dim: 1,
        });
        let ed_nether = BlockEdit { x: 60, y: 20, z: 60, block: 5, variant: 0, dim: 1 };
        a.send_block(ed_nether);
        let got_nether = wait_until(&mut b, Duration::from_secs(2), |b| {
            b.poll().into_iter().any(|ev| matches!(ev, NetEvent::Block(g) if g == ed_nether))
        });
        assert!(got_nether, "el edit del Nether se replica etiquetado con su dimensión");

        // Protección del spawn: un jugador normal (B) no puede editar dentro
        // del radio 16 de (96,96); el propietario (A) sí.
        b.send_state(PlayerNetState {
            x: 114.5,
            y: 30.0,
            z: 102.5,
            yaw: 0.0,
            pitch: 0.0,
            flags: 0,
            dim: 0,
        });
        let inside = BlockEdit { x: 112, y: 30, z: 102, block: 1, variant: 0, dim: 0 };
        b.send_block(inside);
        let leaked = wait_until(&mut a, Duration::from_millis(350), |a| {
            a.poll().into_iter().any(|ev| matches!(ev, NetEvent::Block(g) if g == inside))
        });
        assert!(!leaked, "el spawn protege frente a jugadores normales");
        let outside = BlockEdit { x: 114, y: 30, z: 102, block: 1, variant: 0, dim: 0 };
        b.send_block(outside);
        let ok_outside = wait_until(&mut a, Duration::from_secs(2), |a| {
            a.poll().into_iter().any(|ev| matches!(ev, NetEvent::Block(g) if g == outside))
        });
        assert!(ok_outside, "fuera del spawn el edit normal pasa");

        // Parar servidor (guarda) y reiniciar cargando el archivo.
        a.disconnect();
        b.disconnect();
        thread::sleep(Duration::from_millis(80));
        srv.stop();
        assert!(save.exists(), "archivo de servidor guardado al parar");
        let mut srv2 = LocalServer::start(
            "127.0.0.1",
            0,
            Some(999),
            4,
            Some(save.clone()),
            "test",
        )
        .unwrap();
        let mut c = NetClient::new();
        c.connect(&format!("127.0.0.1:{}", srv2.addr.port()), "Carla").unwrap();
        let (info_c, edits) = wait_joined(&mut c, Duration::from_secs(3)).unwrap();
        assert_eq!(info_c.seed, 1337, "al cargar se conserva la semilla guardada");
        assert!(edits.contains(&ed), "el edit de Overworld con variante persiste");
        assert!(edits.contains(&ed_nether), "el edit del Nether persiste");
        assert!(!edits.contains(&inside), "el edit protegido no se guardó");
        assert_eq!(info_c.name, "Carla");
        assert_eq!(info_c.role, Role::Player, "ya existía la cuenta propietaria Ana");
        c.disconnect();
        srv2.stop();
        cleanup_save(&save);
    }

    #[test]
    fn inventario_perfil_y_autenticacion_por_nombre() {
        let save = tmp_file("inv");
        cleanup_save(&save);
        let mut srv = LocalServer::start(
            "127.0.0.1",
            0,
            Some(1337),
            4,
            Some(save.clone()),
            "test",
        )
        .unwrap();
        let addr = format!("127.0.0.1:{}", srv.addr.port());
        let mut ana = NetClient::new();
        ana.connect_with_password(&addr, "Ana", "secreto").unwrap();
        let (info, _) = wait_joined(&mut ana, Duration::from_secs(3)).unwrap();
        assert_eq!(info.name, "Ana");
        assert_eq!(info.inventory, starter_kit_inventory());
        let mut inv = NetInventory::empty();
        inv.slots[0] = NetSlot { item: 3, count: 12, dur: 0, ench: 0 };
        inv.slots[35] = NetSlot { item: 150, count: 1, dur: 77, ench: 0xCAFE };
        inv.cursor = NetSlot { item: 5, count: 2, dur: 0, ench: 0 };
        inv.armor[1] = NetSlot { item: 151, count: 1, dur: 55, ench: 0x1234 };
        ana.sync_inventory(inv.clone());
        ana.send_state(PlayerNetState {
            x: 70.5,
            y: 33.0,
            z: 70.5,
            yaw: 0.25,
            pitch: 0.0,
            flags: 0,
            dim: 0,
        });
        let mut prof = NetPlayerProfile {
            x: 70.5,
            y: 33.0,
            z: 70.5,
            health: 14,
            hunger: 11,
            saturation: 3.5,
            exhaustion: 1.0,
            xp: 321,
            mode: 0,
            dim: 0,
            spawn: [70.5, 33.0, 70.5],
            achievements: 0b1011,
            dead: false,
        };
        std::thread::sleep(Duration::from_millis(60));
        ana.sync_profile(prof);
        thread::sleep(Duration::from_millis(180));
        ana.disconnect();
        thread::sleep(Duration::from_millis(80));

        // Contraseña incorrecta rechazada y nombre sin credenciales rechazado.
        let mut mal = NetClient::new();
        mal.connect_with_password(&addr, "Ana", "mala").unwrap();
        let err = wait_error(&mut mal, Duration::from_secs(3)).unwrap_or_default();
        assert!(err.to_lowercase().contains("contraseña"), "error={}", err);
        mal.disconnect();
        let mut sin = NetClient::new();
        sin.connect(&addr, "Ana").unwrap();
        let err2 = wait_error(&mut sin, Duration::from_secs(3)).unwrap_or_default();
        assert!(!err2.is_empty(), "sin token ni contraseña debe fallar");
        sin.disconnect();

        // Con token guardado en archivo local se reabre sin contraseña.
        let client_file = tmp_file("identity");
        let _ = std::fs::remove_file(&client_file);
        let mut tok = NetClient::new();
        tok.set_client_data_path(Some(client_file.clone()));
        tok.connect_with_password(&addr, "Beto", "clave-beto").unwrap();
        let (info_b, _) = wait_joined(&mut tok, Duration::from_secs(3)).unwrap();
        assert_eq!(info_b.name, "Beto");
        tok.disconnect();
        let stored = ClientData::load(&client_file);
        assert!(stored.token_for(&addr, "Beto").is_some(), "token persistido");
        assert!(stored.fingerprint_for(&addr).is_some(), "huella TOFU persistida");

        // Reiniciar: Ana recupera inventario y perfil con contraseña; Beto con token.
        srv.stop();
        let mut srv2 = LocalServer::start(
            "127.0.0.1",
            0,
            Some(999),
            4,
            Some(save.clone()),
            "test",
        )
        .unwrap();
        let addr2 = format!("127.0.0.1:{}", srv2.addr.port());
        // El token está indexado por dirección: mismo puerto no garantizado,
        // así que re-guardamos el token bajo la dirección nueva para probar el
        // flujo de login por token.
        let mut data2 = ClientData::load(&client_file);
        if let Some(t) = data2.token_for(&addr, "Beto") {
            data2.set_token(&addr2, "Beto", &t);
        } else {
            panic!("token ausente");
        }
        data2.save(&client_file).unwrap();
        let mut ana2 = NetClient::new();
        ana2.connect_with_password(&addr2, "Ana", "secreto").unwrap();
        let (info_a2, _) = wait_joined(&mut ana2, Duration::from_secs(3)).unwrap();
        assert_eq!(info_a2.name, "Ana");
        assert_eq!(info_a2.inventory, inv.sanitized(), "inventario+armadura persistidos");
        assert!(info_a2.profile_initialized);
        assert_eq!(info_a2.profile.health, 14);
        assert_eq!(info_a2.profile.hunger, 11);
        assert_eq!(info_a2.profile.xp, 321);
        assert_eq!(info_a2.profile.achievements, 0b1011);
        assert_eq!(info_a2.profile.spawn, [70.5, 33.0, 70.5]);
        assert_eq!(info_a2.profile.x, 70.5);
        // El servidor valida la posición con el estado (no con el perfil).
        prof.health = 20; // silenciar warning de mutabilidad
        let _ = prof;
        let mut beto2 = NetClient::new();
        beto2.set_client_data_path(Some(client_file.clone()));
        beto2.connect(&addr2, "Beto").unwrap();
        let (info_b2, _) = wait_joined(&mut beto2, Duration::from_secs(3)).unwrap();
        assert_eq!(info_b2.name, "Beto");
        beto2.disconnect();
        ana2.disconnect();
        thread::sleep(Duration::from_millis(100));

        // Otro nombre empieza con kit inicial y sin perfil.
        let mut carla = NetClient::new();
        carla.connect(&addr2, "Carla").unwrap();
        let (info_c, _) = wait_joined(&mut carla, Duration::from_secs(3)).unwrap();
        assert_eq!(info_c.inventory, starter_kit_inventory());
        assert!(!info_c.profile_initialized);
        carla.disconnect();
        // Muerte: inventario vacío se persiste vacío.
        let mut ana3 = NetClient::new();
        ana3.connect_with_password(&addr2, "Ana", "secreto").unwrap();
        let _ = wait_joined(&mut ana3, Duration::from_secs(3)).unwrap();
        ana3.sync_inventory(NetInventory::empty());
        thread::sleep(Duration::from_millis(180));
        ana3.disconnect();
        thread::sleep(Duration::from_millis(100));
        srv2.stop();

        let mut srv3 = LocalServer::start(
            "127.0.0.1",
            0,
            Some(999),
            4,
            Some(save.clone()),
            "test",
        )
        .unwrap();
        let mut ana4 = NetClient::new();
        ana4.connect_with_password(&format!("127.0.0.1:{}", srv3.addr.port()), "Ana", "secreto").unwrap();
        let (info_a4, _) = wait_joined(&mut ana4, Duration::from_secs(3)).unwrap();
        assert!(info_a4.inventory.is_empty(), "inventario vaciado tras muerte");
        ana4.disconnect();
        srv3.stop();
        cleanup_save(&save);
        let _ = std::fs::remove_file(&client_file);
        let _ = std::fs::remove_file(format!("{}.tmp", client_file.display()));
    }

    #[test]
    fn comandos_consola_roles_whitelist_ban_mute_y_chat() {
        let save = tmp_file("admin");
        cleanup_save(&save);
        let mut srv = LocalServer::start(
            "127.0.0.1",
            0,
            Some(1337),
            4,
            Some(save.clone()),
            "test",
        )
        .unwrap();
        let addr = format!("127.0.0.1:{}", srv.addr.port());
        let tx = srv.console_sender();
        let mut owner = NetClient::new();
        owner.connect_with_password(&addr, "Dueno", "clave-owner").unwrap();
        let (info_owner, _) = wait_joined(&mut owner, Duration::from_secs(3)).unwrap();
        assert_eq!(info_owner.role, Role::Owner);
        // Ping/estado
        let st = ping_server(&addr, 1000).unwrap();
        assert_eq!(st.protocol, PROTOCOL_VERSION);
        assert_eq!(st.motd, "test");
        assert_eq!(st.max_players, 4);
        assert_eq!(st.players, 1);

        // Whitelist: añadir y activar; el no incluido es rechazado.
        tx.send("whitelist add Amigo".into()).unwrap();
        tx.send("whitelist on".into()).unwrap();
        thread::sleep(Duration::from_millis(120));
        let mut amigo = NetClient::new();
        amigo.connect_with_password(&addr, "Amigo", "clave-amigo").unwrap();
        let (info_amigo, _) = wait_joined(&mut amigo, Duration::from_secs(3)).unwrap();
        assert_eq!(info_amigo.role, Role::Player);
        let mut intruso = NetClient::new();
        intruso.connect(&addr, "Intruso").unwrap();
        let err = wait_error(&mut intruso, Duration::from_secs(3)).unwrap_or_default();
        assert!(err.to_lowercase().contains("lista blanca"), "error={}", err);
        intruso.disconnect();

        // Chat público del invitado visible en owner; comando /seed responde.
        amigo.send_chat("hola a todos");
        let owner_ve = wait_until(&mut owner, Duration::from_secs(2), |o| {
            let _ = o.poll();
            o.chat_log().iter().any(|(_, t)| t.contains("hola a todos"))
        });
        assert!(owner_ve, "chat público llega al propietario");
        amigo.send_chat("/seed");
        let seed_resp = wait_until(&mut amigo, Duration::from_secs(2), |a| {
            let _ = a.poll();
            a.chat_log().iter().any(|(id, t)| *id == 0 && t.contains("1337"))
        });
        assert!(seed_resp, "/seed responde al jugador");
        // /msg privado
        amigo.send_chat("/msg Dueno secreto");
        let owner_priv = wait_until(&mut owner, Duration::from_secs(2), |o| {
            let _ = o.poll();
            o.chat_log().iter().any(|(_, t)| t.contains("[privado] secreto"))
        });
        assert!(owner_priv, "/msg llega en privado al destino");
        // Canal de equipo (/team + /t)
        amigo.send_chat("/team create rojo");
        owner.send_chat("/team join rojo");
        thread::sleep(Duration::from_millis(120));
        amigo.send_chat("/t nos vemos en la base");
        let team_ok = wait_until(&mut owner, Duration::from_secs(2), |o| {
            let _ = o.poll();
            o.chat_log()
                .iter()
                .any(|(_, t)| t.contains("[Equipo rojo] Amigo: nos vemos en la base"))
        });
        assert!(team_ok, "canal de equipo /t llega a los miembros");
        owner.send_chat("/team leave");
        amigo.send_chat("/team leave");
        thread::sleep(Duration::from_millis(80));

        // Mute / unmute
        tx.send("mute Amigo".into()).unwrap();
        thread::sleep(Duration::from_millis(100));
        amigo.send_chat("mensaje silenciado");
        let muted_resp = wait_until(&mut amigo, Duration::from_secs(2), |a| {
            let _ = a.poll();
            a.chat_log().iter().any(|(id, t)| *id == 0 && t.contains("silenciado"))
        });
        assert!(muted_resp, "mute bloquea el chat");
        std::thread::sleep(Duration::from_millis(100));
        let owner_no_ve = !owner.chat_log().iter().any(|(_, t)| t.contains("mensaje silenciado"));
        assert!(owner_no_ve);
        tx.send("unmute Amigo".into()).unwrap();
        thread::sleep(Duration::from_millis(100));

        // Ops: /op cambia rol desde consola.
        tx.send("op Amigo mod".into()).unwrap();
        thread::sleep(Duration::from_millis(100));
        // Ban + pardon.
        tx.send("ban Amigo abuso".into()).unwrap();
        let kicked_amigo = wait_until(&mut amigo, Duration::from_secs(2), |a| {
            a.poll()
                .into_iter()
                .any(|e| matches!(e, NetEvent::Disconnected(_) | NetEvent::Error(_)))
        });
        assert!(kicked_amigo, "ban expulsa al conectado");
        amigo.disconnect();
        let mut amigo2 = NetClient::new();
        amigo2.connect_with_password(&addr, "Amigo", "clave-amigo").unwrap();
        let err_ban = wait_error(&mut amigo2, Duration::from_secs(3)).unwrap_or_default();
        assert!(err_ban.to_lowercase().contains("expulsado"), "error={}", err_ban);
        amigo2.disconnect();
        tx.send("pardon Amigo".into()).unwrap();
        thread::sleep(Duration::from_millis(100));
        let mut amigo3 = NetClient::new();
        amigo3.connect_with_password(&addr, "Amigo", "clave-amigo").unwrap();
        let joined3 = wait_joined(&mut amigo3, Duration::from_secs(3));
        assert!(joined3.is_ok(), "pardon permite volver: {:?}", joined3.err());
        amigo3.disconnect();

        // Tiempo/clima/guardado/backup por consola.
        tx.send("time set 13000".into()).unwrap();
        tx.send("weather rain".into()).unwrap();
        tx.send("backup".into()).unwrap();
        let night = wait_until(&mut owner, Duration::from_secs(2), |o| {
            let _ = o.poll();
            o.world_state().time >= 13000 && o.world_state().time < 20000
        });
        assert!(night, "time set 13000 llega al cliente");
        owner.send_sleep();
        let slept = wait_until(&mut owner, Duration::from_secs(2), |o| {
            let _ = o.poll();
            o.world_state().time < 100
        });
        assert!(slept, "dormir adelanta el mundo al alba en el servidor");
        owner.disconnect();
        thread::sleep(Duration::from_millis(80));
        srv.stop();
        let backups: Vec<_> = std::fs::read_dir(save.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with(
                save.file_name().unwrap().to_string_lossy().as_ref(),
            ))
            .collect();
        assert!(backups.iter().any(|e| e.file_name().to_string_lossy().contains(".bak")),
            "se crea copia .bak al guardar");
        cleanup_save(&save);
        for e in backups {
            if e.file_name().to_string_lossy().contains(".snapshot-") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    #[test]
    fn guardado_v1_y_v2_siguen_cargando() {
        // v1: semilla + tiempo + 1 edit sin dimensión/variante.
        let save = tmp_file("v1");
        let mut data = Vec::new();
        data.extend_from_slice(SAVE_MAGIC);
        data.push(LEGACY_SAVE_VERSION_V1);
        data.extend_from_slice(&4242u32.to_le_bytes());
        data.extend_from_slice(&6000u32.to_le_bytes());
        data.extend_from_slice(&1u32.to_le_bytes());
        data.extend_from_slice(&10i32.to_le_bytes());
        data.push(20);
        data.extend_from_slice(&30i32.to_le_bytes());
        data.push(1);
        std::fs::write(&save, &data).unwrap();
        let mut srv = LocalServer::start(
            "127.0.0.1",
            0,
            Some(999),
            4,
            Some(save.clone()),
            "test",
        )
        .unwrap();
        let mut c = NetClient::new();
        c.connect(&format!("127.0.0.1:{}", srv.addr.port()), "Viejo").unwrap();
        let (info, edits) = wait_joined(&mut c, Duration::from_secs(3)).unwrap();
        assert_eq!(info.seed, 4242, "semilla v1 conservada");
        assert!(info.world_time >= 6000 && info.world_time < 6100);
        assert!(edits.iter().any(|e| e.x == 10 && e.y == 20 && e.z == 30 && e.block == 1 && e.dim == 0 && e.variant == 0));
        assert_eq!(info.inventory, starter_kit_inventory());
        c.disconnect();
        srv.stop();
        cleanup_save(&save);

        // v2: como v1 + inventarios por nombre (sin bloque v3).
        let save2 = tmp_file("v2");
        let mut inv = NetInventory::empty();
        inv.slots[0] = NetSlot { item: 3, count: 9, dur: 0, ench: 0 };
        let mut data = Vec::new();
        data.extend_from_slice(SAVE_MAGIC);
        data.push(LEGACY_SAVE_VERSION_V2);
        data.extend_from_slice(&777u32.to_le_bytes());
        data.extend_from_slice(&100u32.to_le_bytes());
        data.extend_from_slice(&1u32.to_le_bytes());
        data.extend_from_slice(&12i32.to_le_bytes());
        data.push(21);
        data.extend_from_slice(&34i32.to_le_bytes());
        data.push(2);
        data.extend_from_slice(&1u32.to_le_bytes()); // 1 inventario
        push_str(&mut data, "Ana");
        push_net_inventory(&mut data, &inv);
        std::fs::write(&save2, &data).unwrap();
        let mut srv2 = LocalServer::start(
            "127.0.0.1",
            0,
            Some(999),
            4,
            Some(save2.clone()),
            "test",
        )
        .unwrap();
        let mut c2 = NetClient::new();
        c2.connect_with_password(
            &format!("127.0.0.1:{}", srv2.addr.port()),
            "Ana",
            "clave-v2",
        )
        .unwrap();
        let (info2, edits2) = wait_joined(&mut c2, Duration::from_secs(3)).unwrap();
        assert_eq!(info2.seed, 777);
        assert!(edits2.iter().any(|e| e.x == 12 && e.y == 21 && e.z == 34 && e.block == 2));
        assert_eq!(info2.inventory, inv.sanitized(), "inventario v2 conservado");
        c2.disconnect();
        srv2.stop();
        cleanup_save(&save2);
    }

    #[test]
    fn alta_con_muchas_ediciones_no_choca_con_el_buffer() {
        let save = tmp_file("many");
        cleanup_save(&save);
        let mut edits = HashMap::new();
        // 30k ediciones superan de largo el antiguo tope de 256 KiB.
        for i in 0..30_000i32 {
            let x = 20 + (i % 100);
            let z = 20 + ((i / 100) % 100);
            let y = 10 + (i / 10_000);
            edits.insert((0, x, y, z), StoredEdit { block: (i % 4 + 1) as u8, variant: 0 });
        }
        let mut accounts = HashMap::new();
        let auth = Account::new(Role::Owner);
        accounts.insert("Fundador".to_string(), auth);
        let inventories = HashMap::new();
        let profiles = HashMap::new();
        let whitelist = HashSet::new();
        let bans = HashMap::new();
        let muted = HashSet::new();
        save_server_world(
            &save,
            1337,
            1234,
            0,
            2,
            true,
            &edits,
            &inventories,
            &profiles,
            &accounts,
            &whitelist,
            &bans,
            &muted,
            &crypto::random_array::<32>(),
            &HashMap::new(),
            &HashMap::new(),
            1,
        )
        .unwrap();
        let mut srv = LocalServer::start(
            "127.0.0.1",
            0,
            None,
            4,
            Some(save.clone()),
            "many",
        )
        .unwrap();
        let mut c = NetClient::new();
        c.connect(&format!("127.0.0.1:{}", srv.addr.port()), "Nuevo").unwrap();
        let (info, got) = wait_joined(&mut c, Duration::from_secs(10)).expect("join con 30k edits");
        assert_eq!(info.seed, 1337);
        assert_eq!(got.len(), 30_000, "se reciben todas las ediciones");
        assert_eq!(got.len(), edits.len());
        c.disconnect();
        srv.stop();
        cleanup_save(&save);
    }

    #[test]
    fn error_de_conexion_es_limpio() {
        let mut c = NetClient::new();
        c.connect("127.0.0.1:1", "Test").unwrap();
        let err = wait_error(&mut c, Duration::from_secs(3));
        assert!(err.is_some(), "debe reportar error de conexión");
        c.disconnect();
    }

    #[test]
    fn tick_net_contenedores_horno_brewing_y_jukebox() {
        // Horno: carbón (143) funde exactamente 8 lingotes de hierro.
        let mut c = NetContainer::Furnace {
            x: 1,
            y: 2,
            z: 3,
            slots: [
                NetSlot { item: 13, count: 8, dur: 0, ench: 0 },
                NetSlot { item: 143, count: 1, dur: 0, ench: 0 },
                NetSlot::EMPTY,
            ],
            burn: 0,
            burn_max: 0,
            cook: 0,
            cook_item: 0,
        };
        let mut completed = 0u32;
        for _ in 0..1600 {
            if tick_net_furnace(&mut c) {
                completed += 1;
            }
        }
        if let NetContainer::Furnace { slots, .. } = &c {
            assert_eq!(slots[0].count, 0, "entrada consumida");
            assert_eq!(slots[1].count, 0, "carbón consumido");
            assert_eq!(slots[2].item, 147);
            assert_eq!(slots[2].count, 8, "8 lingotes como en furnace.rs");
        } else {
            unreachable!();
        }
        assert_eq!(completed, 1600, "cada tick con llama/progreso cambia el estado");
        // Sin combustible no avanza (el cook_item vacío se normaliza a 0).
        let before = match &c {
            NetContainer::Furnace { slots, burn, cook, .. } => (*slots, *burn, *cook),
            _ => unreachable!(),
        };
        for _ in 0..50 {
            tick_net_furnace(&mut c);
        }
        match &c {
            NetContainer::Furnace { slots, burn, cook, .. } => {
                assert_eq!((*slots, *burn, *cook), before)
            }
            _ => unreachable!(),
        }

        // Jukebox: disco 13 dura 120 s = 2400 ticks y se reproduce una vez.
        let mut j = NetContainer::Jukebox {
            x: 0,
            y: 0,
            z: 0,
            disc: 269,
            playing: true,
            elapsed: 0.0,
        };
        for _ in 0..2399 {
            tick_net_jukebox(&mut j);
        }
        if let NetContainer::Jukebox { playing, .. } = &j {
            assert!(*playing);
        }
        tick_net_jukebox(&mut j);
        if let NetContainer::Jukebox { playing, elapsed, disc, .. } = &j {
            assert!(!*playing);
            assert_eq!(*elapsed, 0.0);
            assert_eq!(*disc, 269);
        }

        // Brewing: agua x3 + nether wart -> 3 pociones awkward en 400 ticks.
        let mut b = NetContainer::Brewing {
            x: 0,
            y: 0,
            z: 0,
            ingredient: NetSlot { item: 107, count: 1, dur: 0, ench: 0 },
            bottles: [
                NetSlot { item: 210, count: 1, dur: 0, ench: 0 },
                NetSlot { item: 210, count: 1, dur: 0, ench: 0 },
                NetSlot { item: 210, count: 1, dur: 0, ench: 0 },
            ],
            progress: 0,
        };
        let mut done = 0u32;
        for _ in 0..400 {
            if tick_net_brewing(&mut b) {
                done += 1;
            }
        }
        assert_eq!(done, 400, "cada tick de progreso/completado cambia el estado");
        if let NetContainer::Brewing { ingredient, bottles, progress, .. } = &b {
            assert!(ingredient.is_empty());
            for bt in bottles {
                assert_eq!(bt.item, 212, "poción awkward");
            }
            assert_eq!(*progress, 0);
        }
        // Reactivo retirado: el progreso se reinicia.
        let mut b2 = NetContainer::Brewing {
            x: 0,
            y: 0,
            z: 0,
            ingredient: NetSlot { item: 107, count: 1, dur: 0, ench: 0 },
            bottles: [
                NetSlot { item: 210, count: 1, dur: 0, ench: 0 },
                NetSlot::EMPTY,
                NetSlot::EMPTY,
            ],
            progress: 0,
        };
        for _ in 0..100 {
            tick_net_brewing(&mut b2);
        }
        if let NetContainer::Brewing { progress, .. } = &b2 {
            assert_eq!(*progress, 100);
        }
        if let NetContainer::Brewing { ingredient, .. } = &mut b2 {
            *ingredient = NetSlot::EMPTY;
        }
        tick_net_brewing(&mut b2);
        if let NetContainer::Brewing { progress, .. } = &b2 {
            assert_eq!(*progress, 0, "sin reactivo válido se reinicia");
        }
        // Wire roundtrip de los cuatro contenedores.
        for cont in [c, j, b, b2] {
            let mut p = Vec::new();
            push_container(&mut p, &cont);
            let mut cur = Cursor::new(&p);
            assert_eq!(read_container(&mut cur), Some(cont.sanitized()));
            assert!(cur.done());
        }
    }

    #[test]
    fn instantaneas_y_acciones_de_mobs_se_codifican_y_validan() {
        let mut snap = NetMobSnapshot::default();
        snap.dim = 1;
        snap.ticks = 123_456;
        snap.mobs.push(NetMobState {
            id: 7,
            kind: 8,
            x: 10.5,
            y: 31.0,
            z: -4.25,
            px: 10.0,
            py: 31.0,
            pz: -4.0,
            vx: 0.2,
            vy: -0.5,
            vz: 0.1,
            yaw: 1.25,
            prev_yaw: 1.0,
            hurt_anim: 5,
            hurt_dx: 0.6,
            hurt_dz: -0.8,
            health: 12,
            age: 77,
            fuse: 12,
            color: 3,
            size: 2,
            love: 40,
            flags: NET_MOB_FLAG_BABY | NET_MOB_FLAG_BURNING | NET_MOB_FLAG_SADDLED,
        });
        snap.xp.push(NetXpOrbState {
            id: 99,
            x: 10.0,
            y: 32.0,
            z: -4.0,
            value: 5,
            dim: 1,
        });
        snap.arrows.push(NetPoint3 { x: 1.0, y: 2.0, z: 3.0 });
        snap.fireballs.push(NetFireballState {
            x: 4.0,
            y: 5.0,
            z: 6.0,
            kind: 1,
            deflected: true,
        });
        snap.pearls.push(NetPoint3 { x: 7.0, y: 8.0, z: 9.0 });
        snap.eyes.push(NetPoint3 { x: 10.0, y: 11.0, z: 12.0 });
        snap.splashes.push(NetSplashState { x: 13.0, y: 14.0, z: 15.0, item: 250 });
        snap.snowballs.push(NetPoint3 { x: 16.0, y: 17.0, z: 18.0 });
        let bytes = encode_mob_snapshot(&snap);
        assert!(bytes.len() <= 60_000);
        let dec = decode_mob_snapshot(&bytes).expect("instantánea válida");
        assert_eq!(dec, snap.sanitized());
        assert!(decode_mob_snapshot(&bytes[..bytes.len() - 1]).is_none());
        let mut bad = bytes.clone();
        bad[0] = 9;
        assert!(decode_mob_snapshot(&bad).is_none());
        // Payload saneado: NaN/Inf y rangos enormes no rompen el wire.
        let mut crazy = snap.clone();
        crazy.mobs[0].x = f32::NAN;
        crazy.mobs[0].y = 999_999.0;
        crazy.mobs[0].size = 250;
        crazy.mobs[0].color = 0xFF;
        crazy.dim = 200;
        let clean = crazy.sanitized();
        assert_eq!(clean.mobs[0].x, 0.0);
        assert!(clean.mobs[0].valid());
        assert!(clean.dim <= 2);
        assert_eq!(decode_mob_snapshot(&encode_mob_snapshot(&crazy)).unwrap(), clean);

        let actions = vec![
            NetMobAction::Attack {
                id: 7,
                damage: 9,
                kb: [1.5, 3.0, -0.5],
                looting: 2,
                fire_aspect: 1,
            },
            NetMobAction::DeflectFireball(3),
            NetMobAction::Feed(4),
            NetMobAction::Shear(5),
            NetMobAction::Paint { id: 6, item: 90 },
            NetMobAction::Saddle(8),
            NetMobAction::Pearl { from: [1.0, 2.0, 3.0], dir: [0.0, 0.0, 1.0] },
            NetMobAction::Eye { from: [4.0, 5.0, 6.0], dir: [0.0, 1.0, 0.0] },
            NetMobAction::Splash { from: [7.0, 8.0, 9.0], dir: [1.0, 0.0, 0.0], item: 250 },
            NetMobAction::Snowball { from: [10.0, 11.0, 12.0], dir: [0.0, 0.0, -1.0] },
            NetMobAction::Arrow { from: [13.0, 14.0, 15.0], dir: [1.0, 0.0, 0.0], ratio: 0.75 },
            NetMobAction::XpPickup { id: 99, x: 10.0, y: 32.0, z: -4.0 },
            NetMobAction::XpSpawn { x: 10.0, y: 32.0, z: -4.0, total: 12, dim: 1 },
        ];
        for a in actions {
            let b = encode_mob_action(&a);
            assert!(b.len() <= 128);
            assert_eq!(decode_mob_action(&b), Some(a));
            let mut extra = b.clone();
            extra.push(0);
            assert!(decode_mob_action(&extra).is_none());
        }
        assert!(decode_mob_action(&[]).is_none());
        assert!(decode_mob_action(&[200]).is_none());
    }

    #[test]
    fn protocolo_v4_contenedores_drops_mobs_y_anfitrion() {
        let save = tmp_file("v4proto");
        cleanup_save(&save);
        let mut srv = LocalServer::start(
            "127.0.0.1",
            0,
            Some(1337),
            6,
            Some(save.clone()),
            "v4",
        )
        .unwrap();
        let addr = format!("127.0.0.1:{}", srv.addr.port());
        let mut owner = NetClient::new();
        owner.connect(&addr, "Anfitrion").unwrap();
        let (info_owner, _) = wait_joined(&mut owner, Duration::from_secs(3)).unwrap();
        assert!(info_owner.is_host, "el primer propietario es anfitrión");
        assert!(owner.is_host());
        let mut guest = NetClient::new();
        guest.connect(&addr, "Invitado").unwrap();
        let (info_guest, _) = wait_joined(&mut guest, Duration::from_secs(3)).unwrap();
        assert!(!info_guest.is_host, "el segundo cliente es invitado");
        assert!(!guest.is_host());
        // Estado cerca del área de pruebas para pasar las validaciones de alcance.
        let st = |x: f32, y: f32, z: f32| PlayerNetState {
            x,
            y,
            z,
            yaw: 0.0,
            pitch: 0.0,
            flags: 0,
            dim: 0,
        };
        owner.send_state(st(50.5, 30.0, 50.5));
        guest.send_state(st(50.5, 30.0, 50.5));
        thread::sleep(Duration::from_millis(80));

        // Contenedor: bloque CHEST + cofre lleno se difunde del anfitrión al invitado.
        owner.send_block(BlockEdit {
            x: 50,
            y: 30,
            z: 50,
            block: 17,
            variant: 0,
            dim: 0,
        });
        let mut slots = [NetSlot::EMPTY; CHEST_SLOTS_NET];
        slots[0] = NetSlot { item: 5, count: 12, dur: 0, ench: 0 };
        slots[26] = NetSlot { item: 269, count: 1, dur: 0, ench: 7 };
        let chest = NetContainer::Chest { x: 50, y: 30, z: 50, slots };
        owner.send_container(&chest);
        let got_chest = wait_until(&mut guest, Duration::from_secs(2), |g| {
            g.poll()
                .into_iter()
                .any(|e| matches!(e, NetEvent::Container(c) if c == chest.sanitized()))
        });
        assert!(got_chest, "el invitado recibe el cofre del anfitrión");
        // El invitado actualiza una ranura del cofre -> vuelve al anfitrión.
        let mut chest2 = chest.clone();
        chest2 = match chest2 {
            NetContainer::Chest { x, y, z, mut slots } => {
                slots[0].count = 3;
                NetContainer::Chest { x, y, z, slots }
            }
            _ => unreachable!(),
        };
        guest.send_container(&chest2);
        let got_chest2 = wait_until(&mut owner, Duration::from_secs(2), |o| {
            o.poll()
                .into_iter()
                .any(|e| matches!(e, NetEvent::Container(c) if c == chest2.sanitized()))
        });
        assert!(got_chest2, "el anfitrión recibe el cambio del invitado");
        // Romper el bloque del cofre lo elimina en el servidor y avisa a todos.
        owner.send_block(BlockEdit {
            x: 50,
            y: 30,
            z: 50,
            block: 0,
            variant: 0,
            dim: 0,
        });
        let removed = wait_until(&mut guest, Duration::from_secs(2), |g| {
            g.poll()
                .into_iter()
                .any(|e| matches!(e, NetEvent::ContainerRemoved((50, 30, 50))))
        });
        assert!(removed, "romper el bloque elimina el contenedor compartido");

        // Otra vez un contenedor para verificar que se persiste al guardar.
        owner.send_block(BlockEdit {
            x: 52,
            y: 30,
            z: 50,
            block: 18,
            variant: 0,
            dim: 0,
        });
        let furnace = NetContainer::Furnace {
            x: 52,
            y: 30,
            z: 50,
            slots: [
                NetSlot { item: 13, count: 2, dur: 0, ench: 0 },
                NetSlot { item: 143, count: 2, dur: 0, ench: 0 },
                NetSlot::EMPTY,
            ],
            burn: 0,
            burn_max: 0,
            cook: 0,
            cook_item: 0,
        };
        owner.send_container(&furnace);
        let got_furnace = wait_until(&mut guest, Duration::from_secs(2), |g| {
            g.poll().into_iter().any(|e| matches!(e, NetEvent::Container(c) if c.pos() == (52, 30, 50)))
        });
        assert!(got_furnace, "el horno compartido llega al invitado");

        // Drops: el anfitrión suelta un ítem -> servidor asigna id -> ambos lo ven.
        let drop = NetDrop {
            id: 0,
            x: 51.0,
            y: 30.5,
            z: 50.5,
            dim: 0,
            item: 143,
            count: 4,
            dur: 0,
            ench: 0,
            age: 0.0,
            pickup_delay: 0.0,
        };
        owner.send_drop_spawn(drop);
        let mut drop_id = 0u32;
        let got_drop = wait_until(&mut guest, Duration::from_secs(2), |g| {
            for e in g.poll() {
                if let NetEvent::DropSpawn(d) = e {
                    if d.item == 143 && d.count == 4 {
                        drop_id = d.id;
                    }
                }
            }
            drop_id != 0
        });
        assert!(got_drop, "el drop del anfitrión llega al invitado con id");
        // Recogida parcial del invitado -> el anfitrión ve la cantidad restante.
        guest.send_drop_pick(drop_id, 1);
        let partial = wait_until(&mut owner, Duration::from_secs(2), |o| {
            o.poll()
                .into_iter()
                .any(|e| matches!(e, NetEvent::DropSpawn(d) if d.id == drop_id && d.count == 1))
        });
        assert!(partial, "recogida parcial replica la cantidad restante");
        guest.send_drop_pick(drop_id, 0);
        let gone = wait_until(&mut owner, Duration::from_secs(2), |o| {
            o.poll()
                .into_iter()
                .any(|e| matches!(e, NetEvent::DropRemoved(id) if id == drop_id))
        });
        assert!(gone, "recoger el resto elimina el drop en todos");

        // Snapshot de mobs del anfitrión -> invitado; acción del invitado -> anfitrión.
        let mut snap = NetMobSnapshot::default();
        snap.dim = 0;
        snap.ticks = 42;
        snap.mobs.push(NetMobState {
            id: 1,
            kind: 0,
            x: 51.0,
            y: 30.0,
            z: 50.0,
            px: 51.0,
            py: 30.0,
            pz: 50.0,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            yaw: 0.0,
            prev_yaw: 0.0,
            hurt_anim: 0,
            hurt_dx: 0.0,
            hurt_dz: 0.0,
            health: 10,
            age: 1,
            fuse: -1,
            color: 0,
            size: 2,
            love: 0,
            flags: NET_MOB_FLAG_ON_GROUND,
        });
        let snap_bytes = encode_mob_snapshot(&snap);
        owner.send_mob_snapshot(&snap_bytes);
        let got_snap = wait_until(&mut guest, Duration::from_secs(2), |g| {
            g.poll().into_iter().any(|e| {
                matches!(e, NetEvent::MobSnapshot(b) if decode_mob_snapshot(&b) == Some(snap.sanitized()))
            })
        });
        assert!(got_snap, "la instantánea del anfitrión llega al invitado");
        let action = NetMobAction::Attack {
            id: 1,
            damage: 4,
            kb: [0.0, 3.0, 0.0],
            looting: 0,
            fire_aspect: 0,
        };
        let act_bytes = encode_mob_action(&action);
        guest.send_mob_action(&act_bytes);
        let got_act = wait_until(&mut owner, Duration::from_secs(2), |o| {
            o.poll().into_iter().any(|e| {
                matches!(e, NetEvent::MobAction(b) if decode_mob_action(&b) == Some(action.clone()))
            })
        });
        assert!(got_act, "la acción del invitado llega al anfitrión");
        // Un invitado no puede inyectar instantáneas y el anfitrión no actúa como invitado.
        let mut rogue = snap.clone();
        rogue.dim = 2;
        guest.send_mob_snapshot(&encode_mob_snapshot(&rogue));
        thread::sleep(Duration::from_millis(120));
        let rogue_seen = owner
            .poll()
            .into_iter()
            .any(|e| matches!(e, NetEvent::MobSnapshot(_)));
        assert!(!rogue_seen, "el servidor ignora instantáneas de no-anfitriones");

        // Promoción: al salir el anfitrión, el invitado hereda el rol.
        owner.disconnect();
        let promoted = wait_until(&mut guest, Duration::from_secs(3), |g| {
            g.poll()
                .into_iter()
                .any(|e| matches!(e, NetEvent::Host(true)))
        });
        assert!(promoted && guest.is_host(), "el invitado es promovido a anfitrión");
        // Nuevo cliente: recibe el estado persistido del servidor.
        guest.send_state(st(50.5, 30.0, 50.0));
        thread::sleep(Duration::from_millis(60));
        let mut late = NetClient::new();
        late.connect(&addr, "Tarde").unwrap();
        let (info_late, _) = wait_joined(&mut late, Duration::from_secs(3)).unwrap();
        assert!(!info_late.is_host);
        let mut late_saw_furnace = false;
        let mut late_saw_chest = false;
        let _ = wait_until(&mut late, Duration::from_secs(2), |l| {
            for e in l.poll() {
                if let NetEvent::Container(c) = e {
                    if c.pos() == (52, 30, 50) {
                        late_saw_furnace = true;
                    }
                    if c.pos() == (50, 30, 50) {
                        late_saw_chest = true;
                    }
                }
            }
            late_saw_furnace && late_saw_chest
        });
        assert!(late_saw_furnace, "el horno persiste para el cliente tardío");
        assert!(!late_saw_chest, "el cofre roto no revive");
        late.disconnect();
        guest.disconnect();
        thread::sleep(Duration::from_millis(100));
        srv.stop();
        cleanup_save(&save);
    }

    #[test]
    fn guardado_v4_conserva_contenedores_y_drops_y_v3_sigue_cargando() {
        // v3 legacy: mismas secciones que v4 salvo contenedores/drops.
        let save3 = tmp_file("v3");
        let mut d3 = Vec::new();
        d3.extend_from_slice(SAVE_MAGIC);
        d3.push(LEGACY_SAVE_VERSION_V3);
        d3.extend_from_slice(&4242u32.to_le_bytes());
        d3.extend_from_slice(&1500u32.to_le_bytes());
        for _ in 0..5 {
            d3.extend_from_slice(&0u32.to_le_bytes()); // edits, inv, perfiles, cuentas, whitelist
        }
        d3.extend_from_slice(&0u32.to_le_bytes()); // bans
        d3.extend_from_slice(&0u32.to_le_bytes()); // muted
        d3.extend_from_slice(&500u64.to_le_bytes()); // ticks
        d3.push(2); // difficulty
        d3.push(1); // pvp
        d3.extend_from_slice(&crypto::random_array::<32>());
        std::fs::write(&save3, &d3).unwrap();
        let mut srv3 = LocalServer::start(
            "127.0.0.1",
            0,
            Some(999),
            4,
            Some(save3.clone()),
            "v3",
        )
        .unwrap();
        let mut c3 = NetClient::new();
        c3.connect(&format!("127.0.0.1:{}", srv3.addr.port()), "Legacy").unwrap();
        let (info3, _) = wait_joined(&mut c3, Duration::from_secs(3)).unwrap();
        assert_eq!(info3.seed, 4242);
        assert!(info3.is_host);
        c3.disconnect();
        srv3.stop();
        cleanup_save(&save3);

        // v4: cofre y drop se guardan y sobreviven al reinicio del servidor.
        let save = tmp_file("v4save");
        cleanup_save(&save);
        {
            let mut srv = LocalServer::start(
                "127.0.0.1",
                0,
                Some(777),
                4,
                Some(save.clone()),
                "v4",
            )
            .unwrap();
            let addr = format!("127.0.0.1:{}", srv.addr.port());
            let mut owner = NetClient::new();
            owner.connect(&addr, "Owner").unwrap();
            let _ = wait_joined(&mut owner, Duration::from_secs(3)).unwrap();
            owner.send_state(PlayerNetState {
                x: 96.5,
                y: 30.0,
                z: 96.5,
                yaw: 0.0,
                pitch: 0.0,
                flags: 0,
                dim: 0,
            });
            thread::sleep(Duration::from_millis(60));
            let mut slots = [NetSlot::EMPTY; CHEST_SLOTS_NET];
            slots[3] = NetSlot { item: 13, count: 9, dur: 0, ench: 0 };
            let chest = NetContainer::Chest { x: 97, y: 32, z: 97, slots };
            owner.send_container(&chest);
            owner.send_drop_spawn(NetDrop {
                id: 0,
                x: 98.0,
                y: 32.0,
                z: 98.0,
                dim: 0,
                item: 143,
                count: 7,
                dur: 0,
                ench: 0,
                age: 12.5,
                pickup_delay: 0.0,
            });
            let mut seen_drop = 0u32;
            let _ = wait_until(&mut owner, Duration::from_secs(2), |o| {
                for e in o.poll() {
                    if let NetEvent::DropSpawn(d) = e {
                        if d.item == 143 {
                            seen_drop = d.id;
                        }
                    }
                }
                seen_drop != 0
            });
            assert_ne!(seen_drop, 0);
            // Dar tiempo al guardado periódico/parada ordenada.
            thread::sleep(Duration::from_millis(80));
            owner.disconnect();
            srv.stop();
        }
        let mut srv2 = LocalServer::start(
            "127.0.0.1",
            0,
            None,
            4,
            Some(save.clone()),
            "v4",
        )
        .unwrap();
        let addr2 = format!("127.0.0.1:{}", srv2.addr.port());
        let mut c = NetClient::new();
        c.connect(&addr2, "Nuevo").unwrap();
        let mut got_chest: Option<NetContainer> = None;
        let mut got_drop: Option<NetDrop> = None;
        let mut joined_late = false;
        let deadline = Instant::now() + Duration::from_secs(4);
        while Instant::now() < deadline
            && (!joined_late || got_chest.is_none() || got_drop.is_none())
        {
            for e in c.poll() {
                match e {
                    NetEvent::Joined { info, .. } => {
                        // Tras reiniciar el servidor no hay sesión previa: el
                        // primer jugador en entrar hereda el rol de anfitrión.
                        assert!(info.is_host, "el primer cliente tras reiniciar es anfitrión");
                        joined_late = true;
                    }
                    NetEvent::Container(cn) if cn.pos() == (97, 32, 97) => got_chest = Some(cn),
                    NetEvent::DropSpawn(d) if d.item == 143 => got_drop = Some(d),
                    _ => {}
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(joined_late, "el cliente tardío entra");
        let chest = got_chest.expect("contenedor persistido");
        match chest {
            NetContainer::Chest { slots, .. } => {
                assert_eq!(slots[3].item, 13);
                assert_eq!(slots[3].count, 9);
            }
            _ => panic!("se esperaba un cofre"),
        }
        let drop = got_drop.expect("drop persistido");
        assert_ne!(drop.id, 0);
        assert_eq!(drop.count, 7);
        assert!((drop.x - 98.0).abs() < 0.01);
        // El siguiente drop no reutiliza el id persistido.
        c.send_state(PlayerNetState {
            x: 96.5,
            y: 30.0,
            z: 96.5,
            yaw: 0.0,
            pitch: 0.0,
            flags: 0,
            dim: 0,
        });
        thread::sleep(Duration::from_millis(60));
        c.send_drop_spawn(NetDrop {
            id: 0,
            x: 98.0,
            y: 32.0,
            z: 98.0,
            dim: 0,
            item: 5,
            count: 1,
            dur: 0,
            ench: 0,
            age: 0.0,
            pickup_delay: 0.0,
        });
        let mut new_id = 0u32;
        let _ = wait_until(&mut c, Duration::from_secs(2), |cl| {
            for e in cl.poll() {
                if let NetEvent::DropSpawn(d) = e {
                    if d.item == 5 {
                        new_id = d.id;
                    }
                }
            }
            new_id != 0
        });
        assert!(new_id > drop.id, "los ids de drop no colisionan tras reiniciar");
        c.disconnect();
        srv2.stop();
        cleanup_save(&save);
    }

    fn collect_player_hit(c: &mut NetClient, ms: u64) -> Option<NetPlayerHit> {
        let t0 = Instant::now();
        let mut got = None;
        while t0.elapsed() < Duration::from_millis(ms) {
            for ev in c.poll() {
                if let NetEvent::PlayerHit(h) = ev {
                    got = Some(h);
                }
            }
            thread::sleep(Duration::from_millis(5));
        }
        got
    }

    #[test]
    fn protocolo_v5_pvp_valida_y_difunde_golpes() {
        let save = tmp_file("pvp");
        cleanup_save(&save);
        let mut srv = LocalServer::start(
            "127.0.0.1",
            0,
            Some(1337),
            4,
            Some(save.clone()),
            "test",
        )
        .unwrap();
        let addr = format!("127.0.0.1:{}", srv.addr.port());
        let mut ana = NetClient::new();
        ana.connect_with_password(&addr, "Ana", "clave-a").unwrap();
        let (info_a, _) = wait_joined(&mut ana, Duration::from_secs(3)).unwrap();
        let mut beto = NetClient::new();
        beto.connect(&addr, "Beto").unwrap();
        let (info_b, _) = wait_joined(&mut beto, Duration::from_secs(3)).unwrap();
        let st = |x: f32, y: f32, z: f32, flags: u8, dim: u8| PlayerNetState {
            x,
            y,
            z,
            yaw: 0.0,
            pitch: 0.0,
            flags,
            dim,
        };
        ana.send_state(st(50.5, 30.0, 50.5, 0, 0));
        beto.send_state(st(52.5, 30.0, 50.5, 0, 0));
        thread::sleep(Duration::from_millis(120));
        ana.send_player_attack(NetPlayerAttack {
            target: info_b.player_id,
            damage: 6,
            knockback: 1,
            fire_aspect: 0,
        });
        let hit = collect_player_hit(&mut beto, 1500).expect("Beto recibe el golpe");
        assert_eq!(hit.attacker, info_a.player_id);
        assert_eq!(hit.target, info_b.player_id);
        assert_eq!(hit.damage, 6);
        assert!((hit.kx - 1.0).abs() < 1e-3, "kx={}", hit.kx);
        assert!(hit.kz.abs() < 1e-3, "kz={}", hit.kz);
        assert_eq!(hit.knockback, 1);
        assert_eq!(hit.fire_aspect, 0);

        // Fuera de alcance (>6 bloques): el servidor lo ignora.
        beto.send_state(st(60.5, 30.0, 50.5, 0, 0));
        thread::sleep(Duration::from_millis(120));
        let _ = ana.poll();
        let _ = beto.poll();
        ana.send_player_attack(NetPlayerAttack {
            target: info_b.player_id,
            damage: 6,
            knockback: 0,
            fire_aspect: 0,
        });
        assert!(collect_player_hit(&mut beto, 250).is_none(), "fuera de alcance");

        // Misma dimensión obligatoria.
        beto.send_state(st(50.5, 30.0, 50.5, 0, 1));
        thread::sleep(Duration::from_millis(120));
        let _ = ana.poll();
        let _ = beto.poll();
        ana.send_player_attack(NetPlayerAttack {
            target: info_b.player_id,
            damage: 6,
            knockback: 0,
            fire_aspect: 0,
        });
        assert!(collect_player_hit(&mut beto, 250).is_none(), "otra dimensión");
        beto.send_state(st(52.5, 30.0, 50.5, 0, 0));
        thread::sleep(Duration::from_millis(120));

        // Objetivo inválido: a sí mismo o inexistente.
        let _ = ana.poll();
        let _ = beto.poll();
        ana.send_player_attack(NetPlayerAttack {
            target: info_a.player_id,
            damage: 6,
            knockback: 0,
            fire_aspect: 0,
        });
        ana.send_player_attack(NetPlayerAttack {
            target: 9999,
            damage: 6,
            knockback: 0,
            fire_aspect: 0,
        });
        assert!(collect_player_hit(&mut beto, 250).is_none(), "objetivo inválido");

        // Víctima en creativo: invulnerable.
        beto.send_state(st(52.5, 30.0, 50.5, FLAG_CREATIVE, 0));
        thread::sleep(Duration::from_millis(120));
        let _ = ana.poll();
        let _ = beto.poll();
        ana.send_player_attack(NetPlayerAttack {
            target: info_b.player_id,
            damage: 6,
            knockback: 0,
            fire_aspect: 0,
        });
        assert!(collect_player_hit(&mut beto, 250).is_none(), "creativo invulnerable");
        beto.send_state(st(52.5, 30.0, 50.5, 0, 0));
        thread::sleep(Duration::from_millis(120));

        // PvP desactivado por consola: no se difunde el golpe.
        let tx = srv.console_sender();
        tx.send("pvp off".into()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline && ana.world_state().pvp {
            let _ = ana.poll();
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!ana.world_state().pvp, "el cliente recibe pvp=false");
        let _ = ana.poll();
        let _ = beto.poll();
        ana.send_player_attack(NetPlayerAttack {
            target: info_b.player_id,
            damage: 6,
            knockback: 0,
            fire_aspect: 0,
        });
        assert!(collect_player_hit(&mut beto, 250).is_none(), "PvP desactivado");
        ana.disconnect();
        beto.disconnect();
        thread::sleep(Duration::from_millis(80));
        srv.stop();
        cleanup_save(&save);
    }

    #[test]
    fn protocolo_v5_edits_ack_rechazo_y_sin_eco() {
        let save = tmp_file("edits_result");
        cleanup_save(&save);
        let mut srv = LocalServer::start(
            "127.0.0.1",
            0,
            Some(1337),
            4,
            Some(save.clone()),
            "test",
        )
        .unwrap();
        let addr = format!("127.0.0.1:{}", srv.addr.port());
        let mut ana = NetClient::new();
        ana.connect_with_password(&addr, "Ana", "clave-a").unwrap();
        let (_, _) = wait_joined(&mut ana, Duration::from_secs(3)).unwrap();
        let mut beto = NetClient::new();
        beto.connect(&addr, "Beto").unwrap();
        let (_, _) = wait_joined(&mut beto, Duration::from_secs(3)).unwrap();
        let st = |x: f32, y: f32, z: f32| PlayerNetState {
            x,
            y,
            z,
            yaw: 0.0,
            pitch: 0.0,
            flags: 0,
            dim: 0,
        };
        ana.send_state(st(50.5, 30.0, 50.5));
        beto.send_state(st(112.5, 30.0, 102.5));
        thread::sleep(Duration::from_millis(120));
        let ed = BlockEdit { x: 52, y: 30, z: 50, block: 1, variant: 0, dim: 0 };
        ana.send_block(ed);
        let got_ack = wait_until(&mut ana, Duration::from_secs(2), |a| {
            a.poll().into_iter().any(|e| matches!(e, NetEvent::BlockAck(g) if g == ed))
        });
        let got_block = wait_until(&mut beto, Duration::from_secs(2), |b| {
            b.poll().into_iter().any(|e| matches!(e, NetEvent::Block(g) if g == ed))
        });
        assert!(got_ack, "el emisor recibe ACK de su edición aceptada");
        assert!(got_block, "el otro cliente recibe el bloque aceptado");
        // Reenviar la misma edición: ACK sin segundo broadcast.
        let _ = beto.poll();
        ana.send_block(ed);
        let dup_ack = wait_until(&mut ana, Duration::from_secs(2), |a| {
            a.poll().into_iter().any(|e| matches!(e, NetEvent::BlockAck(g) if g == ed))
        });
        assert!(dup_ack, "edición duplicada confirmada");
        let leaked_dup = wait_until(&mut beto, Duration::from_millis(180), |b| {
            b.poll().into_iter().any(|e| matches!(e, NetEvent::Block(g) if g == ed))
        });
        assert!(!leaked_dup, "duplicado no se rebroadcast");

        // Fuera de alcance: rechazo al emisor y nada al resto.
        let far = BlockEdit { x: 70, y: 30, z: 50, block: 1, variant: 0, dim: 0 };
        let _ = beto.poll();
        ana.send_block(far);
        let far_reject = wait_until(&mut ana, Duration::from_secs(2), |a| {
            a.poll().into_iter().any(|e| matches!(e, NetEvent::BlockReject(g) if g == far))
        });
        assert!(far_reject, "fuera de alcance devuelve BlockReject al emisor");
        let far_leak = wait_until(&mut beto, Duration::from_millis(180), |b| {
            b.poll().into_iter().any(|e| matches!(e, NetEvent::Block(g) if g == far))
        });
        assert!(!far_leak, "fuera de alcance no se difunde");

        // Protección de spawn: Beto (rol jugador) recibe rechazo.
        let prot = BlockEdit { x: 112, y: 30, z: 102, block: 1, variant: 0, dim: 0 };
        let _ = ana.poll();
        beto.send_block(prot);
        let prot_reject = wait_until(&mut beto, Duration::from_secs(2), |b| {
            b.poll().into_iter().any(|e| matches!(e, NetEvent::BlockReject(g) if g == prot))
        });
        assert!(prot_reject, "edición protegida devuelve rechazo");
        let prot_leak = wait_until(&mut ana, Duration::from_millis(180), |a| {
            a.poll().into_iter().any(|e| matches!(e, NetEvent::Block(g) if g == prot))
        });
        assert!(!prot_leak, "edición protegida no se difunde");

        // Dimensión incorrecta: rechazo.
        let wrong_dim = BlockEdit { x: 52, y: 30, z: 50, block: 1, variant: 0, dim: 1 };
        ana.send_block(wrong_dim);
        let wd_reject = wait_until(&mut ana, Duration::from_secs(2), |a| {
            a.poll().into_iter().any(|e| matches!(e, NetEvent::BlockReject(g) if g == wrong_dim))
        });
        assert!(wd_reject, "dimensión incorrecta devuelve rechazo");

        ana.disconnect();
        beto.disconnect();
        thread::sleep(Duration::from_millis(80));
        srv.stop();
        cleanup_save(&save);
    }

    #[test]
    fn protocolo_v5_serializa_ataque_y_golpe_pvp() {
        let a = NetPlayerAttack { target: 7, damage: 999, knockback: 9, fire_aspect: 9 };
        let enc = encode_player_attack(&a);
        assert_eq!(enc.len(), 8);
        assert_eq!(
            decode_player_attack(&enc),
            Some(NetPlayerAttack { target: 7, damage: 100, knockback: 3, fire_aspect: 2 })
        );
        assert!(decode_player_attack(&enc[..enc.len() - 1]).is_none());
        let mut extra = enc.clone();
        extra.push(0);
        assert!(decode_player_attack(&extra).is_none());

        let h = NetPlayerHit {
            attacker: 1,
            target: 2,
            damage: 7,
            kx: f32::NAN,
            kz: 2.0,
            knockback: 9,
            fire_aspect: 9,
        };
        let enc = encode_player_hit(&h);
        assert_eq!(enc.len(), 20);
        assert_eq!(
            decode_player_hit(&enc),
            Some(NetPlayerHit {
                attacker: 1,
                target: 2,
                damage: 7,
                kx: 0.0,
                kz: 1.0,
                knockback: 3,
                fire_aspect: 2,
            })
        );
        assert!(decode_player_hit(&enc[..enc.len() - 1]).is_none());
        let mut extra = enc.clone();
        extra.push(0);
        assert!(decode_player_hit(&extra).is_none());

        // Alcance PvP del servidor: distancia a la caja del objetivo.
        let att = PlayerNetState {
            x: 10.5,
            y: 20.0,
            z: 10.5,
            yaw: 0.0,
            pitch: 0.0,
            flags: 0,
            dim: 0,
        };
        let mut tgt = PlayerNetState {
            x: 15.5,
            y: 20.0,
            z: 10.5,
            yaw: 0.0,
            pitch: 0.0,
            flags: 0,
            dim: 0,
        };
        assert!(player_attack_in_reach(att, tgt));
        tgt.x = 18.0;
        assert!(!player_attack_in_reach(att, tgt));
        tgt.x = 15.5;
        tgt.dim = 1;
        assert!(!player_attack_in_reach(att, tgt));
    }

    #[test]
    fn animacion_brazos_por_velocidad_y_sprint() {
        assert_eq!(swing_amplitude(0.0, false), 0.0);
        assert_eq!(swing_amplitude(0.1, true), 0.0);
        let walk = swing_amplitude(4.3, false);
        let sprint = swing_amplitude(7.0, true);
        assert!(walk > 0.35 && walk <= 0.55, "walk={walk}");
        assert!(sprint > walk && sprint <= 0.95, "sprint={sprint} walk={walk}");
        assert!(swing_amplitude(2.0, false) < walk);
        let st0 = PlayerNetState {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            flags: FLAG_SPRINTING | FLAG_ON_GROUND,
            dim: 0,
        };
        let mut r = RemotePlayer::new(1, "Ana".to_string(), [120, 180, 220], st0);
        assert_eq!(r.speed, 0.0);
        let mut st1 = st0;
        st1.x = 0.5;
        r.update_from_snapshot(st1);
        assert!(r.speed > 5.0, "speed={}", r.speed);
        assert!(r.state.is_sprinting());
        let p0 = r.walk_phase;
        advance_walk_cycle(&mut r, 0.05);
        assert!(r.walk_phase > p0, "la fase avanza al moverse");
        for _ in 0..20 {
            r.update_from_snapshot(r.state);
        }
        assert_eq!(r.speed, 0.0);
        let p_still = r.walk_phase;
        advance_walk_cycle(&mut r, 0.05);
        assert_eq!(r.walk_phase, p_still, "parado no avanza la fase");
        let mut st2 = r.state;
        st2.x += 100.0;
        r.update_from_snapshot(st2);
        assert_eq!(r.speed, 0.0);
        let st3 = PlayerNetState { flags: FLAG_SNEAKING | FLAG_SPRINTING, ..st0 }.sanitized();
        assert!(st3.is_sneaking() && st3.is_sprinting());
    }
    #[test]
    fn version_compatibility_requires_exact_same_version_and_clear_error() {
        assert!(versions_compatible(GAME_VERSION, GAME_VERSION));
        assert!(versions_compatible(" 0.7.0 ", "0.7.0"));
        assert!(!versions_compatible("0.7.0", "0.6.0"));
        assert!(!versions_compatible("", ""));
        let msg = version_mismatch_message("0.7.0", "0.6.0");
        assert!(msg.contains("ERROR DE VERSIÓN"));
        assert!(msg.contains("cliente MineRust v0.7.0"));
        assert!(msg.contains("servidor MineRust v0.6.0"));
        assert_eq!(PROTOCOL_VERSION, 7);
        assert_eq!(NET_WORLD_HEIGHT, 256);
    }

    #[test]
    fn servidor_rechaza_hello_con_otra_version_con_mensaje_claro() {
        let srv = LocalServer::start("127.0.0.1", 0, Some(7), 4, None, "prueba").unwrap();
        let mut s = TcpStream::connect(srv.addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut payload = Vec::new();
        payload.extend_from_slice(&PROTOCOL_VERSION.to_le_bytes());
        push_str(&mut payload, "0.0.0-vieja");
        payload.extend_from_slice(&[0u8; 32]); // clave pública dummy (se rechaza antes)
        push_str(&mut payload, "Tester");
        s.write_all(&frame(C_HELLO, &payload)).unwrap();
        let mut hdr = [0u8; 2];
        s.read_exact(&mut hdr).unwrap();
        let len = u16::from_le_bytes(hdr) as usize;
        let mut body = vec![0u8; len];
        s.read_exact(&mut body).unwrap();
        assert_eq!(body[0], S_ERROR, "debe responder S_ERROR");
        let mut cur = Cursor::new(&body[1..]);
        let msg = cur.string().expect("mensaje de error");
        assert!(msg.contains("ERROR DE VERSIÓN"), "mensaje: {}", msg);
        assert!(msg.contains("cliente MineRust v0.0.0-vieja"), "mensaje: {}", msg);
        assert!(msg.contains(&format!("servidor MineRust v{}", GAME_VERSION)), "mensaje: {}", msg);
    }

    fn write_mcstruct_test(
        path: &Path,
        name: &str,
        sx: usize,
        sy: usize,
        sz: usize,
        blocks: &[u8],
    ) {
        assert_eq!(blocks.len(), sx * sy * sz);
        let mut out = Vec::new();
        out.extend_from_slice(b"MCFS");
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&(sx as u32).to_le_bytes());
        out.extend_from_slice(&(sy as u32).to_le_bytes());
        out.extend_from_slice(&(sz as u32).to_le_bytes());
        let nb = name.as_bytes();
        out.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        out.extend_from_slice(nb);
        out.extend_from_slice(&(blocks.len() as u32).to_le_bytes());
        let mut i = 0usize;
        while i < blocks.len() {
            let b = blocks[i];
            let mut j = i + 1;
            while j < blocks.len() && blocks[j] == b {
                j += 1;
            }
            out.extend_from_slice(&((j - i) as u32).to_le_bytes());
            out.push(b);
            i = j;
        }
        std::fs::write(path, out).unwrap();
    }

    fn test_house_mcstruct(blocks: &mut [u8]) {
        let sx = 4usize;
        let sz = 4usize;
        let idx = |x: usize, y: usize, z: usize| x + sx * (z + sz * y);
        for z in 0..4 {
            for x in 0..4 {
                blocks[idx(x, 0, z)] = if (x % 2 == 0) == (z % 2 == 0) { 186 } else { 109 };
                let ring = x == 0 || x == 3 || z == 0 || z == 3;
                if ring {
                    blocks[idx(x, 1, z)] = if (x + z) % 2 == 0 { 10 } else { 109 };
                    blocks[idx(x, 2, z)] = 109;
                }
            }
        }
    }

    #[test]
    fn parseo_place_y_bloques() {
        let (file, req) = parse_place_args("torre.mcstruct 10 20").unwrap();
        assert_eq!(file, "torre.mcstruct");
        assert_eq!(req.pos_xz, Some((10, 20)));
        assert_eq!(req.pos, None);
        assert!(!req.raw && !req.include_air && req.clear && req.foundation);
        assert_eq!(req.foundation_block, 109);
        assert_eq!(req.depth, 32);

        let (_, req) = parse_place_args(
            "casa.mcstruct 5 40 12 --depth=6 --foundation-block cobblestone --no-clear",
        )
        .unwrap();
        assert_eq!(req.pos, Some((5, 40, 12)));
        assert_eq!(req.depth, 6);
        assert_eq!(req.foundation_block, 4);
        assert!(!req.clear && req.foundation);

        let (_, req) = parse_place_args(
            "casa.mcstruct --y 50 7 9 --raw --air --foundation-block=bricks",
        )
        .unwrap();
        assert_eq!(req.pos, Some((7, 50, 9)));
        assert!(req.raw && req.include_air && !req.clear && !req.foundation);
        assert_eq!(req.foundation_block, 186);

        let (_, req) = parse_place_args("x.mcstruct 1 2 3 --foundation").unwrap();
        assert!(req.foundation);
        for bad in [
            "",
            "solo.mcstruct",
            "x.mcstruct 1",
            "x.mcstruct 1 2 3 --y 4",
            "x.mcstruct 1 2 3 --desconocido",
            "x.mcstruct 1 2 3 --foundation-block nada",
            "x.mcstruct 1 2 3 --depth nope",
        ] {
            assert!(parse_place_args(bad).is_err(), "debe fallar: {}", bad);
        }
        assert_eq!(parse_place_block("Stone Brick"), Some(109));
        assert_eq!(parse_place_block("obsidiana"), Some(33));
        assert_eq!(parse_place_block("196"), Some(196));
        assert_eq!(parse_place_block("197"), None);
        // Base automática: nunca bajo el nivel del mar y sin salir del mundo.
        assert_eq!(auto_base_y(10, 30), 19);
        assert_eq!(auto_base_y(22, 40), 23);
        assert_eq!(auto_base_y(10, 120), 19); // 256 - 120 = 136, cabe sobre el mar
        assert_eq!(auto_base_y(10, 240), 16); // 256 - 240 = 16
    }

    #[test]
    fn consola_place_adapta_al_terreno_difunde_y_persiste() {
        let save = tmp_file("place");
        cleanup_save(&save);
        let sf = tmp_file("place_struct");
        let mut blocks = vec![0u8; 4 * 3 * 4];
        test_house_mcstruct(&mut blocks);
        write_mcstruct_test(&sf, "Torre Prueba", 4, 3, 4, &blocks);

        let srv = LocalServer::start(
            "127.0.0.1",
            0,
            Some(1337),
            4,
            Some(save.clone()),
            "test",
        )
        .unwrap();
        let addr = format!("127.0.0.1:{}", srv.addr.port());
        let mut ana = NetClient::new();
        ana.connect_with_password(&addr, "Ana", "clave-a").unwrap();
        let (info_a, edits0) = wait_joined(&mut ana, Duration::from_secs(3)).unwrap();
        assert_eq!(info_a.role, Role::Owner);
        assert!(edits0.is_empty());

        // Colocación explícita con cimientos de profundidad limitada.
        let cmd = format!(
            "place {} 70 70 --y 70 --depth 8 --foundation-block cobblestone",
            sf.display()
        );
        srv.console_sender().send(cmd).unwrap();
        let mut got: HashMap<(i32, i32, i32), u8> = HashMap::new();
        wait_until(&mut ana, Duration::from_secs(3), |c| {
            for e in c.poll() {
                if let NetEvent::Block(e) = e {
                    got.insert((e.x, e.y, e.z), e.block);
                }
            }
            got.contains_key(&(70, 62, 70)) && got.contains_key(&(73, 72, 73))
        });
        assert_eq!(got.get(&(70, 70, 70)), Some(&186), "suelo de la estructura");
        assert_eq!(got.get(&(73, 72, 73)), Some(&109), "esquina superior");
        assert_eq!(got.get(&(70, 69, 70)), Some(&4), "cimiento superior");
        assert_eq!(got.get(&(70, 62, 70)), Some(&4), "cimiento profundidad 8");
        assert!(!got.contains_key(&(70, 61, 70)), "no rellena más allá de --depth");
        let foundation_edits = got
            .iter()
            .filter(|((_, y, _), b)| *y < 70 && **b == 4)
            .count();
        assert_eq!(foundation_edits, 8 * 16, "16 columnas × 8 capas");
        // El interior de la planta queda limpio (no se escriben bloques de relleno).
        assert_eq!(got.get(&(71, 71, 71)), None);

        // Colocación automática: base = mediana de alturas del terreno + 1.
        let cmd2 = format!("place {} 80 60 --no-foundation", sf.display());
        srv.console_sender().send(cmd2).unwrap();
        let mut hs: Vec<i32> = Vec::new();
        for z in 60..64 {
            for x in 80..84 {
                hs.push(predict_terrain_surface_y(1337, x, z));
            }
        }
        hs.sort_unstable();
        let base_y = hs[hs.len() / 2] + 1;
        let mut got2: HashMap<(i32, i32, i32), u8> = HashMap::new();
        wait_until(&mut ana, Duration::from_secs(3), |c| {
            for e in c.poll() {
                if let NetEvent::Block(e) = e {
                    got2.insert((e.x, e.y, e.z), e.block);
                }
            }
            got2.contains_key(&(80, base_y, 60))
        });
        assert_eq!(got2.get(&(80, base_y, 60)), Some(&186));
        assert!(!got2.contains_key(&(80, base_y - 1, 60)), "--no-foundation");

        // Altura 256: se puede colocar por encima de y=127 y persiste en MRSV.
        let cmd3 = format!(
            "place {} 120 120 --y 200 --no-foundation --no-clear --raw",
            sf.display()
        );
        srv.console_sender().send(cmd3).unwrap();
        let mut got3: HashMap<(i32, i32, i32), u8> = HashMap::new();
        wait_until(&mut ana, Duration::from_secs(3), |c| {
            for e in c.poll() {
                if let NetEvent::Block(e) = e {
                    got3.insert((e.x, e.y, e.z), e.block);
                }
            }
            got3.contains_key(&(120, 202, 123))
        });
        assert_eq!(got3.get(&(120, 202, 123)), Some(&109), "edificio en y=200..202");

        // Un cliente que entra después recibe todas las ediciones (S_EDITS).
        let mut beto = NetClient::new();
        beto.connect(&addr, "Beto").unwrap();
        let (_info_b, edits) = wait_joined(&mut beto, Duration::from_secs(3)).unwrap();
        assert!(edits
            .iter()
            .any(|e| (e.x, e.y, e.z) == (70, 70, 70) && e.block == 186));
        assert!(edits
            .iter()
            .any(|e| (e.x, e.y, e.z) == (70, 69, 70) && e.block == 4));
        assert!(edits
            .iter()
            .any(|e| (e.x, e.y, e.z) == (80, base_y, 60) && e.block == 186));

        // El guardado MRSV ya contiene las ediciones colocadas.
        let loaded = load_server_save(&save).unwrap().expect("guardado del servidor");
        assert_eq!(
            loaded.edits.get(&(0, 70, 70, 70)).map(|e| e.block),
            Some(186)
        );
        assert_eq!(
            loaded.edits.get(&(0, 70, 62, 70)).map(|e| e.block),
            Some(4)
        );
        assert_eq!(
            loaded.edits.get(&(0, 80, base_y, 60)).map(|e| e.block),
            Some(186)
        );
        assert_eq!(
            loaded.edits.get(&(0, 120, 202, 123)).map(|e| e.block),
            Some(109),
            "MRSV conserva ediciones por encima de y=127"
        );

        // Chat: /place exige rol admin; el propietario recibe el uso si faltan args.
        beto.send_chat("/place torre.mcstruct 10 10");
        let beto_denied = wait_until(&mut beto, Duration::from_secs(2), |c| {
            let _ = c.poll();
            c.chat_log().iter().any(|(id, t)| *id == 0 && t.contains("Sin permiso"))
        });
        assert!(beto_denied, "un jugador normal no puede usar /place");
        ana.send_chat("/place");
        let usage = wait_until(&mut ana, Duration::from_secs(2), |c| {
            let _ = c.poll();
            c.chat_log().iter().any(|(id, t)| *id == 0 && t.contains("Uso: place"))
        });
        assert!(usage, "el propietario/admin recibe el uso de /place");

        beto.disconnect();
        ana.disconnect();
        drop(srv);
        cleanup_save(&save);
        let _ = std::fs::remove_file(&sf);
    }

    #[test]
    fn cliente_rechaza_servidor_con_otra_version_en_handshake() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut hdr = [0u8; 2];
            sock.read_exact(&mut hdr).unwrap();
            let len = u16::from_le_bytes(hdr) as usize;
            let mut body = vec![0u8; len];
            sock.read_exact(&mut body).unwrap();
            assert_eq!(body[0], C_HELLO);
            let mut p = Vec::new();
            p.extend_from_slice(&PROTOCOL_VERSION.to_le_bytes());
            push_str(&mut p, "0.0.0-vieja");
            p.extend_from_slice(&[9u8; 32]);
            p.extend_from_slice(&[7u8; 16]);
            sock.write_all(&frame(S_KEY, &p)).unwrap();
            thread::sleep(Duration::from_millis(250));
        });
        let mut c = NetClient::new();
        c.connect(&addr.to_string(), "Tester").unwrap();
        let mut err = None;
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(3) && err.is_none() {
            for e in c.poll() {
                if let NetEvent::Error(m) | NetEvent::Disconnected(m) = e {
                    err = Some(m);
                }
            }
            thread::sleep(Duration::from_millis(5));
        }
        let msg = err.expect("el cliente debe rechazar la versión distinta");
        assert!(msg.contains("ERROR DE VERSIÓN"), "mensaje: {}", msg);
        assert!(msg.contains("cliente MineRust v0.7.0"), "mensaje: {}", msg);
        assert!(msg.contains("servidor MineRust v0.0.0-vieja"), "mensaje: {}", msg);
        let _ = handle.join();
    }

}
