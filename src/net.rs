//! Multijugador de MineRust (protocolo TCP binario v3).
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

use std::collections::{HashMap, HashSet};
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
pub const PROTOCOL_VERSION: u16 = 3;
pub const MAX_PLAYERS: usize = 16;
pub const MAX_NAME_LEN: usize = 16;
pub const MAX_MOTD_LEN: usize = 64;
pub const MAX_CHAT_LEN: usize = 200;
pub const MAX_PASSWORD_LEN: usize = 64;
/// Último ID de bloque válido del juego (BLOCK_COUNT = 197 -> 0..=196).
pub const MAX_BLOCK_ID: u8 = 196;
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

const SAVE_MAGIC: &[u8; 4] = b"MRSV";
const SAVE_VERSION: u8 = 3;
const LEGACY_SAVE_VERSION_V1: u8 = 1;
const LEGACY_SAVE_VERSION_V2: u8 = 2;
const MAX_LEVEL_EDITS: u32 = 8_000_000;

// ---------------------------------------------------------------------------
// Tipos públicos de estado
// ---------------------------------------------------------------------------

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
}

#[derive(Debug)]
pub enum NetEvent {
    Joined {
        info: WelcomeInfo,
        edits: Vec<BlockEdit>,
    },
    Block(BlockEdit),
    World(ServerWorldState),
    Corrected(PlayerNetState),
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
             lan-announce={}\n",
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
            self.lan_announce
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
    if !(ver == LEGACY_SAVE_VERSION_V1 || ver == LEGACY_SAVE_VERSION_V2 || ver == SAVE_VERSION) {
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
        let (dim, block, variant) = if ver >= SAVE_VERSION {
            let dim = cur.u8().ok_or("guardado de servidor truncado (edits)")?;
            let block = cur.u8().ok_or("guardado de servidor truncado (edits)")?;
            let variant = cur.u8().ok_or("guardado de servidor truncado (edits)")?;
            (dim.min(2), block, variant)
        } else {
            let block = cur.u8().ok_or("guardado de servidor truncado (edits)")?;
            (0u8, block, 0u8)
        };
        if y < 64 && block <= MAX_BLOCK_ID {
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
    if ver >= SAVE_VERSION {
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
    /// Equipos de sesión: nombre de jugador -> nombre de equipo (chat /t).
    teams: HashMap<String, String>,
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
                if save.version < SAVE_VERSION {
                    dirty_save = true;
                }
                if let Some(s) = seed_opt {
                    let _ = s;
                }
            }
        }
        let server_pub = crypto::x25519_base(&server_secret);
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
            teams: HashMap::new(),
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
                        if proto != PROTOCOL_VERSION {
                            self.reject_client(
                                ci,
                                &format!("protocolo incompatible (servidor v{})", PROTOCOL_VERSION),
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
                if e.y < 0 || e.y >= 64 || e.block > MAX_BLOCK_ID || e.variant > 15 || e.dim > 2 {
                    return;
                }
                let (st, role, name) = {
                    let c = &self.clients[ci];
                    (c.state, c.role, c.name.clone())
                };
                if e.dim != st.dim {
                    return;
                }
                let dx = (e.x as f32 + 0.5) - st.x;
                let dy = (e.y as f32 + 0.5) - st.y;
                let dz = (e.z as f32 + 0.5) - st.z;
                if (dx * dx + dy * dy + dz * dz).sqrt() > 12.0 {
                    self.send_system_to(ci, "Edición rechazada: fuera de alcance.");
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
                    return;
                }
                {
                    let c = &mut self.clients[ci];
                    if c.edit_window_start.elapsed() >= Duration::from_secs(1) {
                        c.edit_window_start = Instant::now();
                        c.edits_in_window = 0;
                    }
                    c.edits_in_window = c.edits_in_window.saturating_add(1);
                    if c.edits_in_window > 250 {
                        return;
                    }
                }
                let key = (e.dim, e.x, e.y, e.z);
                let se = StoredEdit { block: e.block, variant: e.variant };
                if self.edits.get(&key).copied() == Some(se) {
                    return;
                }
                self.edits.insert(key, se);
                self.dirty_save = true;
                self.clients[ci].last_heard = Instant::now();
                let mut p = Vec::new();
                e.variant = e.variant.min(15);
                push_edit(&mut p, &e);
                let id = self.clients[ci].id;
                self.queue_to_all_ready_except(id, S_BLOCK, &p);
                let _ = name;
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
            C_DISCONNECT => {
                self.clients[ci].closing = true;
                self.clients[ci].closing_at = Some(Instant::now());
            }
            _ => {}
        }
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
        let mut st = PlayerNetState::default();
        if profile_initialized {
            st.x = profile.x;
            st.y = profile.y;
            st.z = profile.z;
            st.dim = profile.dim;
        }
        let world = self.world_state();
        let info = WelcomeInfo {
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
        self.inventories = save.inventories;
        self.profiles = save.profiles;
        self.accounts = save.accounts;
        self.whitelist = save.whitelist;
        self.bans = save.bans;
        self.muted = save.muted;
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
                let msg = "Comandos: /help, /list, /seed, /motd, /me <texto>, /msg <jugador> <texto>, /team <create|join|leave|list>, /t <mensaje>, /time [get|set <tick>|add <n>], /weather <clear|rain|storm>, /tp <jugador> <x> <y> <z>, /kick <jugador> [motivo], /mute, /unmute, /ban, /pardon, /op <nombre> [rol], /deop, /whitelist, /save, /backup, /restore [copia], /stop.";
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
            "help" | "?" => "Comandos de consola: list, status, say <texto>, seed, motd <texto>, time [get|set ...], weather <clear|rain|storm>, difficulty <peaceful|easy|normal|hard>, pvp <on|off>, kick <jugador> [motivo], ban <jugador> [motivo], pardon <jugador>, mute/unmute <jugador>, op <jugador> [player|mod|admin|owner], deop <jugador>, reset <jugador>, whitelist [on|off|add|remove|list], save, backup, restore [copia|latest], stop.".to_string(),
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
        self.pump_joining_clients();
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
        let micros = t_tick.elapsed().as_micros().min(u16::MAX as u128) as u16;
        self.last_tick_ms = micros / 1000;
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
        for (id, name) in leaving {
            println!("[servidor] {} (#{}) desconectado", name, id);
            self.teams.remove(&name);
            let mut lp = Vec::with_capacity(4);
            lp.extend_from_slice(&id.to_le_bytes());
            self.queue_to_ready(S_LEAVE, &lp);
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
    Inventory(NetInventory),
    Chat(String),
    Teleport { x: f32, y: f32, z: f32, dim: u8 },
    Profile(NetPlayerProfile),
    Sleep,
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
    Chat { id: u32, text: String },
    World(ServerWorldState),
    Corrected(PlayerNetState),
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
    if proto != PROTOCOL_VERSION {
        fail(format!(
            "servidor incompatible (v{}); este cliente usa protocolo v{}",
            proto, PROTOCOL_VERSION
        ));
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
                let parse = (|| -> Option<WelcomeInfo> {
                    let proto = cur.u16()?;
                    if proto != PROTOCOL_VERSION {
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
                    if !cur.done() {
                        return None;
                    }
                    Some(WelcomeInfo {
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
                    })
                })();
                let Some(wi) = parse else {
                    fail("bienvenida inválida".into());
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
                            let e = BlockEdit { y: e.y.clamp(0, 63), dim: e.dim.min(2), ..e };
                            let mut p = Vec::with_capacity(12);
                            push_edit(&mut p, &e);
                            write_secure_frame(&mut stream, &send_key, &mut send_ctr, C_BLOCK, &p)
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

    pub fn poll(&mut self) -> Vec<NetEvent> {
        let mut out = Vec::new();
        let mut events: Vec<RawEvent> = Vec::new();
        if let Some(rx) = &self.rx_ev {
            loop {
                match rx.try_recv() {
                    Ok(ev) => events.push(ev),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        if self.connecting || self.connected {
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

        let props = "# comentario\nserver-port=25566\nmax-players=7\nmotd=Mi servidor\nwhite-list=true\nspawn-protection=0\npvp=false\ndifficulty=easy\nlevel-name=otro.mcworld\nbackup-count=2\nlan-announce=false\n";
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
        let round = ServerSettings::from_properties(&s.to_properties());
        assert_eq!(round.port, s.port);
        assert_eq!(round.motd, s.motd);
        assert_eq!(round.difficulty, s.difficulty);
        assert_eq!(round.whitelist, s.whitelist);
        assert_eq!(round.spawn_protection, s.spawn_protection);
        assert_eq!(round.pvp, s.pvp);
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
}
