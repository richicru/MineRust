//! Multijugador básico y eficiente (TCP binario, sin dependencias externas).
//!
//! - **Servidor dedicado headless** (`minerust-servidor`): sin ventana ni
//!   OpenGL. Mantiene la semilla, los edits de bloques y los estados de los
//!   jugadores; no necesita cargar el mundo entero en RAM. Los clientes
//!   generan el terreno determinista con la misma semilla y el servidor solo
//!   replica los cambios (edits), jugadores y posiciones.
//! - **Cliente** (`minecraft-basico`): se conecta desde el menú
//!   Multijugador; también puede crear un servidor local en segundo plano
//!   y conectarse a él.
//!
//! Protocolo: frames `[len u16 LE][tipo u8][payload]`, little-endian.
//! Snapshots de jugadores a 20 Hz (50 ms), ediciones de bloque puntuales,
//! TCP_NODELAY, buffers no bloqueantes en el servidor y límite de buffer de
//! escritura para clientes lentos. El servidor no hace busy-wait: duerme
//! hasta el siguiente tick.

use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const DEFAULT_PORT: u16 = 25565;
pub const PROTOCOL_VERSION: u16 = 2;
pub const MAX_PLAYERS: usize = 16;
pub const MAX_NAME_LEN: usize = 16;
pub const MAX_MOTD_LEN: usize = 64;
/// Último ID de bloque válido del juego (BLOCK_COUNT = 197 -> 0..=196).
pub const MAX_BLOCK_ID: u8 = 196;
/// Periodo del tick del servidor y de los snapshots (20 Hz).
pub const TICK_MS: u64 = 50;
/// Periodo con el que el cliente envía su estado (20 Hz).
pub const STATE_MS: u32 = 50;
/// Timeout de inactividad de un cliente en el servidor. Amplio: el
/// cliente envía estados/keepalive a menudo, pero una ventana minimizada
/// o el foco perdido no deben expulsar al jugador.
pub const CLIENT_TIMEOUT_S: u64 = 300;
/// Intervalo del keepalive del cliente si el bucle del juego no envía
/// estados temporalmente (ventana minimizada, pausa, etc.).
pub const CLIENT_KEEPALIVE_MS: u64 = 500;

/// Bits de `PlayerNetState.flags` compartidos entre cliente y servidor.
pub const FLAG_SNEAKING: u8 = 1;
pub const FLAG_FLYING: u8 = 2;
pub const FLAG_CREATIVE: u8 = 4;
pub const FLAG_ON_GROUND: u8 = 8;
pub const FLAG_SPRINTING: u8 = 16;

const MAX_FRAME: usize = 65_535;
const MAX_READ_BUF: usize = 64 * 1024;
const MAX_WRITE_BUF: usize = 256 * 1024;
const EDITS_PER_BATCH: usize = 1024;

// Tipos de mensaje.
const C_HELLO: u8 = 1;
const C_STATE: u8 = 2;
const C_BLOCK: u8 = 3;
const C_CHAT: u8 = 4;
const C_DISCONNECT: u8 = 5;
const C_INVENTORY: u8 = 6;
const S_WELCOME: u8 = 10;
const S_JOIN: u8 = 11;
const S_LEAVE: u8 = 12;
const S_EDITS: u8 = 13;
const S_READY: u8 = 14;
const S_SNAPSHOT: u8 = 15;
const S_BLOCK: u8 = 16;
const S_CHAT: u8 = 17;
const S_ERROR: u8 = 18;

const SAVE_MAGIC: &[u8; 4] = b"MRSV";
const SAVE_VERSION: u8 = 2;
const LEGACY_SAVE_VERSION: u8 = 1;

/// Cambio de bloque replicado por el servidor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockEdit {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub block: u8,
}

/// Número de ranuras del inventario (9 de hotbar + 27 principales).
pub const INVENTORY_SLOTS: usize = 36;
/// Piezas de armadura equipada (yelmo, pechera, pantalones, botas).
pub const ARMOR_SLOTS: usize = 4;

/// Ranura de inventario en el protocolo/guardado del servidor (independiente
/// de los tipos del cliente para que la librería `net` siga sin OpenGL).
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
}

/// Inventario multijugador: 36 ranuras, pila del cursor y armadura equipada.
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
    /// Normaliza ranuras vacías/inconsistentes (item 0 o count 0 → EMPTY).
    pub fn sanitized(&self) -> Self {
        let clean = |s: NetSlot| if s.is_empty() { NetSlot::EMPTY } else { s };
        let mut out = NetInventory {
            slots: [NetSlot::EMPTY; INVENTORY_SLOTS],
            cursor: clean(self.cursor),
            armor: [NetSlot::EMPTY; ARMOR_SLOTS],
        };
        for (i, s) in self.slots.iter().enumerate() {
            out.slots[i] = clean(*s);
        }
        for (i, s) in self.armor.iter().enumerate() {
            out.armor[i] = clean(*s);
        }
        out
    }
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
        RemotePlayer {
            id,
            name,
            color,
            state,
            speed: 0.0,
            walk_phase: 0.0,
        }
    }

    /// Aplica un snapshot y actualiza la velocidad suavizada para la
    /// animación de caminar/correr. Ignora saltos grandes (teleport).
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

/// Amplitud (radianes) del balanceo de brazos/piernas: 0 parado, media
/// al andar y mayor al esprintar. Función pura testeable.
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

/// Avanza la fase del ciclo de caminar/correr de un jugador remoto.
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

#[derive(Clone, Debug)]
pub struct WelcomeInfo {
    pub player_id: u32,
    pub seed: u32,
    pub world_time: u32,
    pub max_players: u8,
    pub motd: String,
    /// Nombre asignado por el servidor (puede llevar sufijo si ya estaba
    /// en uso al conectar).
    pub name: String,
    /// Inventario persistido del jugador para ese nombre.
    pub inventory: NetInventory,
}

#[derive(Debug)]
pub enum NetEvent {
    /// Conexión completada y mundo inicial recibido: el llamador debe crear
    /// el mundo con `info.seed`, aplicar `edits` y entrar a jugar.
    Joined {
        info: WelcomeInfo,
        edits: Vec<BlockEdit>,
    },
    /// Otro jugador cambió un bloque (o el servidor confirmó el nuestro).
    Block(BlockEdit),
    Disconnected(String),
    Error(String),
}

/// Color determinista y legible para un jugador.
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

/// Nombre de jugador por defecto a partir del usuario del sistema.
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

/// Añade el puerto por defecto si la dirección no incluye `:puerto`.
pub fn normalize_address(raw: &str) -> Result<String, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("dirección vacía".to_string());
    }
    if s.contains(':') {
        // IPv6 literal sin puerto: [::1]
        if s.starts_with('[') && s.ends_with(']') {
            return Ok(format!("{}:{}", s, DEFAULT_PORT));
        }
        Ok(s.to_string())
    } else {
        Ok(format!("{}:{}", s, DEFAULT_PORT))
    }
}

// ---------------------------------------------------------------------------
// Codificación binaria
// ---------------------------------------------------------------------------

fn push_str(buf: &mut Vec<u8>, s: &str) {
    let n = s.len().min(255) as u8;
    buf.push(n);
    buf.extend_from_slice(&s.as_bytes()[..n as usize]);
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
    fn string(&mut self) -> Option<String> {
        let n = self.u8()? as usize;
        let s = std::str::from_utf8(self.b.get(self.o..self.o + n)?).ok()?.to_string();
        self.o += n;
        Some(s)
    }
    fn done(&self) -> bool {
        self.o == self.b.len()
    }
}

fn frame(msg_type: u8, payload: &[u8]) -> Vec<u8> {
    let len = 1 + payload.len();
    let mut out = Vec::with_capacity(2 + len);
    out.extend_from_slice(&(len as u16).to_le_bytes());
    out.push(msg_type);
    out.extend_from_slice(payload);
    out
}

fn parse_edit(cur: &mut Cursor) -> Option<BlockEdit> {
    let x = cur.i32()?;
    let y = cur.u8()? as i32;
    let z = cur.i32()?;
    let block = cur.u8()?;
    Some(BlockEdit { x, y, z, block })
}

fn push_edit(buf: &mut Vec<u8>, e: &BlockEdit) {
    buf.extend_from_slice(&e.x.to_le_bytes());
    buf.push(e.y.clamp(0, 255) as u8);
    buf.extend_from_slice(&e.z.to_le_bytes());
    buf.push(e.block);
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

fn frame_block(e: &BlockEdit) -> Vec<u8> {
    let mut p = Vec::with_capacity(10);
    push_edit(&mut p, e);
    frame(S_BLOCK, &p)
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
    let s = NetSlot { item, count, dur, ench };
    Some(if s.is_empty() { NetSlot::EMPTY } else { s })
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
// Guardado compacto del servidor
// ---------------------------------------------------------------------------

struct ServerSave {
    seed: u32,
    world_time: u32,
    edits: HashMap<(i32, i32, i32), u8>,
    inventories: HashMap<String, NetInventory>,
}

fn load_server_save(path: &std::path::Path) -> Result<Option<ServerSave>, String> {
    let data = match std::fs::read(path) {
        Ok(d) => d,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("no se pudo leer '{}': {}", path.display(), e)),
    };
    if data.len() < 17 || &data[0..4] != SAVE_MAGIC {
        return Err(format!("guardado de servidor inválido: '{}'", path.display()));
    }
    let ver = data[4];
    if ver != SAVE_VERSION && ver != LEGACY_SAVE_VERSION {
        return Err(format!("versión de guardado de servidor no soportada: {}", ver));
    }
    let seed = u32::from_le_bytes(data[5..9].try_into().unwrap());
    let world_time = u32::from_le_bytes(data[9..13].try_into().unwrap());
    let n = u32::from_le_bytes(data[13..17].try_into().unwrap()) as usize;
    let need = 17usize
        .checked_add(n.checked_mul(10).ok_or("guardado de servidor demasiado grande")?)
        .ok_or("guardado de servidor demasiado grande")?;
    if ver == LEGACY_SAVE_VERSION && data.len() != need {
        return Err("guardado de servidor truncado o con tamaño inconsistente".to_string());
    }
    if data.len() < need {
        return Err("guardado de servidor truncado o con tamaño inconsistente".to_string());
    }
    let mut edits = HashMap::with_capacity(n);
    let mut off = 17;
    for _ in 0..n {
        let x = i32::from_le_bytes(data[off..off + 4].try_into().unwrap());
        let y = data[off + 4] as i32;
        let z = i32::from_le_bytes(data[off + 5..off + 9].try_into().unwrap());
        let block = data[off + 9];
        off += 10;
        if y < 64 && block <= MAX_BLOCK_ID {
            edits.insert((x, y, z), block);
        }
    }
    let mut inventories = HashMap::new();
    if ver >= 2 {
        let mut cur = Cursor::new(&data[off..]);
        let Some(n_inv) = cur.u32() else {
            return Err("guardado de servidor truncado (inventarios)".to_string());
        };
        if n_inv as usize > 4096 {
            return Err("guardado de servidor con demasiados inventarios".to_string());
        }
        for _ in 0..n_inv {
            let Some(raw_name) = cur.string() else {
                return Err("guardado de servidor corrupto (nombre de jugador)".to_string());
            };
            let Some(inv) = read_net_inventory(&mut cur) else {
                return Err("guardado de servidor corrupto (inventario)".to_string());
            };
            let name = sanitize_name(&raw_name);
            if !inv.is_empty() {
                inventories.insert(name, inv);
            }
        }
        if !cur.done() {
            return Err("guardado de servidor con bytes sobrantes".to_string());
        }
    }
    Ok(Some(ServerSave {
        seed,
        world_time: world_time % 24000,
        edits,
        inventories,
    }))
}

fn save_server_world(
    path: &std::path::Path,
    seed: u32,
    world_time: u32,
    edits: &HashMap<(i32, i32, i32), u8>,
    inventories: &HashMap<String, NetInventory>,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let mut keys: Vec<&(i32, i32, i32)> = edits.keys().collect();
    keys.sort_unstable();
    let mut inv_names: Vec<&String> = inventories
        .iter()
        .filter(|(_, inv)| !inv.is_empty())
        .map(|(k, _)| k)
        .collect();
    inv_names.sort();
    let mut buf = Vec::with_capacity(21 + keys.len() * 10 + inv_names.len() * 560);
    buf.extend_from_slice(SAVE_MAGIC);
    buf.push(SAVE_VERSION);
    buf.extend_from_slice(&seed.to_le_bytes());
    buf.extend_from_slice(&(world_time % 24000).to_le_bytes());
    buf.extend_from_slice(&(keys.len() as u32).to_le_bytes());
    for &&(x, y, z) in &keys {
        buf.extend_from_slice(&x.to_le_bytes());
        buf.push(y.clamp(0, 255) as u8);
        buf.extend_from_slice(&z.to_le_bytes());
        buf.push(edits[&(x, y, z)]);
    }
    // Inventarios por nombre (v2).
    buf.extend_from_slice(&(inv_names.len() as u32).to_le_bytes());
    for name in &inv_names {
        push_str(&mut buf, name);
        push_net_inventory(&mut buf, &inventories[*name]);
    }
    let tmp = path.with_extension("mcworld.tmp");
    {
        let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        f.write_all(&buf).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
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
    read_buf: Vec<u8>,
    write_buf: Vec<u8>,
    id: u32,
    name: String,
    color: [u8; 3],
    state: PlayerNetState,
    joined: bool,
    closing: bool,
    last_heard: Instant,
}

impl ClientConn {
    fn queue(&mut self, bytes: &[u8]) {
        if self.closing {
            return;
        }
        self.write_buf.extend_from_slice(bytes);
        if self.write_buf.len() > MAX_WRITE_BUF {
            self.closing = true;
        }
    }
}

struct ServerState {
    listener: TcpListener,
    seed: u32,
    world_time: u32,
    edits: HashMap<(i32, i32, i32), u8>,
    /// Inventarios persistidos por nombre de jugador (v2).
    inventories: HashMap<String, NetInventory>,
    clients: Vec<ClientConn>,
    next_id: u32,
    max_players: usize,
    save_path: Option<PathBuf>,
    dirty_save: bool,
    last_save: Instant,
    motd: String,
    tick: u32,
}

impl ServerState {
    fn new(
        listener: TcpListener,
        seed_opt: Option<u32>,
        max_players: usize,
        save_path: Option<PathBuf>,
        motd: &str,
    ) -> Result<Self, String> {
        let mut seed = seed_opt.unwrap_or(1337);
        let mut world_time = 0u32;
        let mut edits = HashMap::new();
        let mut inventories = HashMap::new();
        if let Some(path) = &save_path {
            if let Some(save) = load_server_save(path)? {
                seed = save.seed;
                world_time = save.world_time;
                edits = save.edits;
                inventories = save.inventories;
                if let Some(s) = seed_opt {
                    // Si se pasa --seed explícito con un mundo ya guardado,
                    // se respeta la semilla guardada para no corromper edits.
                    let _ = s;
                }
            }
        }
        Ok(ServerState {
            listener,
            seed,
            world_time,
            edits,
            inventories,
            clients: Vec::new(),
            next_id: 1,
            max_players: max_players.clamp(1, MAX_PLAYERS),
            save_path,
            dirty_save: false,
            last_save: Instant::now(),
            motd: motd.chars().take(MAX_MOTD_LEN).collect(),
            tick: 0,
        })
    }

    fn joined_count(&self) -> usize {
        self.clients.iter().filter(|c| c.joined && !c.closing).count()
    }

    fn accept_clients(&mut self) {
        loop {
            match self.listener.accept() {
                Ok((stream, _addr)) => {
                    if self.clients.len() >= self.max_players + 8 {
                        let _ = stream.set_nonblocking(true);
                        let mut c = ClientConn {
                            stream,
                            read_buf: Vec::new(),
                            write_buf: Vec::new(),
                            id: 0,
                            name: String::new(),
                            color: [200, 200, 200],
                            state: PlayerNetState::default(),
                            joined: false,
                            closing: true,
                            last_heard: Instant::now(),
                        };
                        let p = b"servidor lleno";
                        let mut pl = Vec::new();
                        push_str(&mut pl, std::str::from_utf8(p).unwrap());
                        c.queue(&frame(S_ERROR, &pl));
                        continue;
                    }
                    let _ = stream.set_nonblocking(true);
                    let _ = stream.set_nodelay(true);
                    self.clients.push(ClientConn {
                        stream,
                        read_buf: Vec::new(),
                        write_buf: Vec::new(),
                        id: 0,
                        name: String::new(),
                        color: [200, 200, 200],
                        state: PlayerNetState::default(),
                        joined: false,
                        closing: false,
                        last_heard: Instant::now(),
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
    }

    fn queue_to_all(&mut self, bytes: &[u8]) {
        for c in self.clients.iter_mut() {
            if c.joined && !c.closing {
                c.queue(bytes);
            }
        }
    }

    fn read_clients(&mut self) {
        let mut i = 0usize;
        while i < self.clients.len() {
            let mut to_close = false;
            let mut incoming: Vec<Vec<u8>> = Vec::new();
            {
                let c = &mut self.clients[i];
                if c.closing {
                    i += 1;
                    continue;
                }
                let mut tmp = [0u8; 4096];
                loop {
                    match c.stream.read(&mut tmp) {
                        Ok(0) => {
                            to_close = true;
                            break;
                        }
                        Ok(n) => {
                            c.read_buf.extend_from_slice(&tmp[..n]);
                            if c.read_buf.len() > MAX_READ_BUF {
                                to_close = true;
                                break;
                            }
                            if n < tmp.len() {
                                break;
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => {
                            to_close = true;
                            break;
                        }
                    }
                }
                loop {
                    if c.read_buf.len() < 2 {
                        break;
                    }
                    let len = u16::from_le_bytes([c.read_buf[0], c.read_buf[1]]) as usize;
                    if len == 0 || len > MAX_FRAME {
                        c.closing = true;
                        break;
                    }
                    if c.read_buf.len() < 2 + len {
                        break;
                    }
                    let payload = c.read_buf[2..2 + len].to_vec();
                    c.read_buf.drain(..2 + len);
                    incoming.push(payload);
                }
            }
            for payload in incoming {
                if !self.clients[i].closing {
                    self.handle_client_frame(i, &payload);
                }
            }
            if to_close {
                self.clients[i].closing = true;
            }
            i += 1;
        }
    }

    fn handle_client_frame(&mut self, ci: usize, payload: &[u8]) {
        let Some(&msg_type) = payload.first() else {
            return;
        };
        let mut cur = Cursor::new(&payload[1..]);
        self.clients[ci].last_heard = Instant::now();
        if !self.clients[ci].joined {
            if msg_type != C_HELLO {
                self.clients[ci].closing = true;
                return;
            }
            let Some(proto) = cur.u16() else {
                self.clients[ci].closing = true;
                return;
            };
            let Some(raw_name) = cur.string() else {
                self.clients[ci].closing = true;
                return;
            };
            if proto != PROTOCOL_VERSION {
                let mut p = Vec::new();
                push_str(&mut p, &format!("protocolo incompatible (servidor v{})", PROTOCOL_VERSION));
                self.clients[ci].queue(&frame(S_ERROR, &p));
                self.clients[ci].closing = true;
                return;
            }
            if self.joined_count() >= self.max_players {
                let mut p = Vec::new();
                push_str(&mut p, "servidor lleno");
                self.clients[ci].queue(&frame(S_ERROR, &p));
                self.clients[ci].closing = true;
                return;
            }
            let mut name = sanitize_name(&raw_name);
            if self.clients.iter().any(|c| c.joined && !c.closing && c.name == name) {
                name = format!("{}{}", &name[..name.len().min(MAX_NAME_LEN.saturating_sub(3))], self.next_id % 1000);
            }
            let id = self.next_id;
            self.next_id = self.next_id.wrapping_add(1).max(1);
            let color = player_color(id);
            let inventory = self
                .inventories
                .get(&name)
                .cloned()
                .unwrap_or_default()
                .sanitized();
            let welcome_info = WelcomeInfo {
                player_id: id,
                seed: self.seed,
                world_time: self.world_time,
                max_players: self.max_players as u8,
                motd: self.motd.clone(),
                name: name.clone(),
                inventory: inventory.clone(),
            };
            // Bienvenida.
            let mut wp = Vec::new();
            wp.extend_from_slice(&PROTOCOL_VERSION.to_le_bytes());
            wp.extend_from_slice(&welcome_info.player_id.to_le_bytes());
            wp.extend_from_slice(&welcome_info.seed.to_le_bytes());
            wp.extend_from_slice(&welcome_info.world_time.to_le_bytes());
            wp.push(welcome_info.max_players);
            push_str(&mut wp, &welcome_info.motd);
            push_net_inventory(&mut wp, &welcome_info.inventory);
            let welcome_frame = frame(S_WELCOME, &wp);
            // Lista de jugadores existentes (incluido el nuevo, para que el
            // cliente tenga nombres/colores de todos).
            let mut join_frames: Vec<Vec<u8>> = Vec::new();
            let mut others = Vec::new();
            for c in self.clients.iter() {
                if c.joined && !c.closing && c.id != id {
                    others.push((c.id, c.name.clone(), c.color));
                }
            }
            for (oid, oname, ocolor) in &others {
                let mut jp = Vec::new();
                jp.extend_from_slice(&oid.to_le_bytes());
                jp.extend_from_slice(ocolor);
                push_str(&mut jp, oname);
                join_frames.push(frame(S_JOIN, &jp));
            }
            {
                let mut self_jp = Vec::new();
                self_jp.extend_from_slice(&id.to_le_bytes());
                self_jp.extend_from_slice(&color);
                push_str(&mut self_jp, &name);
                join_frames.push(frame(S_JOIN, &self_jp));
            }
            // Edits actuales en lotes.
            let mut edits_list: Vec<BlockEdit> = self
                .edits
                .iter()
                .map(|(&(x, y, z), &block)| BlockEdit { x, y, z, block })
                .collect();
            edits_list.sort_by_key(|e| (e.x, e.y, e.z));
            let mut edit_frames: Vec<Vec<u8>> = Vec::new();
            for chunk in edits_list.chunks(EDITS_PER_BATCH) {
                let mut ep = Vec::with_capacity(2 + chunk.len() * 10);
                ep.extend_from_slice(&(chunk.len() as u16).to_le_bytes());
                for e in chunk {
                    push_edit(&mut ep, e);
                }
                edit_frames.push(frame(S_EDITS, &ep));
            }
            // Configurar cliente.
            {
                let c = &mut self.clients[ci];
                c.joined = true;
                c.id = id;
                c.name = name.clone();
                c.color = color;
                c.state = PlayerNetState::default();
                c.queue(&welcome_frame);
                for f in &join_frames {
                    c.queue(f);
                }
                for f in &edit_frames {
                    c.queue(f);
                }
                c.queue(&frame(S_READY, &[]));
            }
            // Anunciar el nuevo jugador a los demás.
            let mut jp = Vec::new();
            jp.extend_from_slice(&id.to_le_bytes());
            jp.extend_from_slice(&color);
            push_str(&mut jp, &name);
            let join_broadcast = frame(S_JOIN, &jp);
            for c in self.clients.iter_mut() {
                if c.joined && !c.closing && c.id != id {
                    c.queue(&join_broadcast);
                }
            }
            return;
        }
        match msg_type {
            C_STATE => {
                if let Some(st) = read_state(&mut cur) {
                    self.clients[ci].state = st;
                }
            }
            C_BLOCK => {
                if let Some(e) = parse_edit(&mut cur) {
                    if e.y < 0 || e.y >= 64 || e.block > MAX_BLOCK_ID || !cur.done() {
                        return;
                    }
                    // Validación básica de alcance respecto al estado conocido
                    // del jugador (evita edits a millones de bloques).
                    let st = self.clients[ci].state;
                    let dx = (e.x as f32 - st.x).abs();
                    let dz = (e.z as f32 - st.z).abs();
                    if dx > 96.0 + 16.0 && dz > 96.0 + 16.0 {
                        return;
                    }
                    self.edits.insert((e.x, e.y, e.z), e.block);
                    self.dirty_save = true;
                    let f = frame_block(&e);
                    self.queue_to_all(&f);
                }
            }
            C_CHAT => {
                if let Some(txt) = cur.string() {
                    let id = self.clients[ci].id;
                    let mut cp = Vec::new();
                    cp.extend_from_slice(&id.to_le_bytes());
                    push_str(&mut cp, &txt);
                    let f = frame(S_CHAT, &cp);
                    self.queue_to_all(&f);
                }
            }
            C_INVENTORY => {
                if let Some(inv) = read_net_inventory(&mut cur) {
                    if cur.done() {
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
                }
            }
            C_DISCONNECT => {
                self.clients[ci].closing = true;
            }
            _ => {}
        }
    }

    fn tick(&mut self) {
        self.tick = self.tick.wrapping_add(1);
        self.world_time = (self.world_time + 1) % 24000;
        if self.joined_count() > 0 {
            let mut p = Vec::with_capacity(11 + self.joined_count() * 26);
            p.extend_from_slice(&self.tick.to_le_bytes());
            p.extend_from_slice(&self.world_time.to_le_bytes());
            p.extend_from_slice(&(self.joined_count() as u16).to_le_bytes());
            for c in self.clients.iter() {
                if c.joined && !c.closing {
                    p.extend_from_slice(&c.id.to_le_bytes());
                    push_state(&mut p, &c.state);
                }
            }
            let f = frame(S_SNAPSHOT, &p);
            self.queue_to_all(&f);
        }
        self.flush_clients();
        self.remove_closed();
    }

    fn flush_clients(&mut self) {
        for c in self.clients.iter_mut() {
            if c.closing || c.write_buf.is_empty() {
                continue;
            }
            let buf = std::mem::take(&mut c.write_buf);
            let mut off = 0usize;
            while off < buf.len() {
                match c.stream.write(&buf[off..]) {
                    Ok(0) => {
                        c.closing = true;
                        break;
                    }
                    Ok(n) => off += n,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => {
                        c.closing = true;
                        break;
                    }
                }
            }
            if off < buf.len() && !c.closing {
                let mut rest = buf[off..].to_vec();
                rest.extend_from_slice(&c.write_buf);
                c.write_buf = rest;
                if c.write_buf.len() > MAX_WRITE_BUF {
                    c.closing = true;
                }
            }
        }
    }

    fn remove_closed(&mut self) {
        let now = Instant::now();
        let mut leaving = Vec::new();
        for c in self.clients.iter_mut() {
            if c.joined
                && !c.closing
                && now.duration_since(c.last_heard) > Duration::from_secs(CLIENT_TIMEOUT_S)
            {
                c.closing = true;
            }
        }
        self.clients.retain(|c| {
            if c.closing {
                if c.joined {
                    leaving.push(c.id);
                }
                false
            } else {
                true
            }
        });
        for id in leaving {
            let mut lp = Vec::with_capacity(4);
            lp.extend_from_slice(&id.to_le_bytes());
            let f = frame(S_LEAVE, &lp);
            for c in self.clients.iter_mut() {
                if c.joined && !c.closing {
                    c.queue(&f);
                }
            }
            println!("[servidor] jugador {} desconectado", id);
        }
    }

    fn maybe_save(&mut self) {
        if !self.dirty_save {
            return;
        }
        if self.last_save.elapsed() < Duration::from_secs(5) {
            return;
        }
        self.save_now();
    }

    fn save_now(&mut self) {
        if let Some(path) = &self.save_path {
            if !self.dirty_save && self.tick > 0 && path.exists() {
                // En apagado forzamos igualmente si hay cambios pendientes;
                // si nunca hubo edits no hace falta tocar el archivo.
            }
            if self.dirty_save {
                match save_server_world(
                    path,
                    self.seed,
                    self.world_time,
                    &self.edits,
                    &self.inventories,
                ) {
                    Ok(()) => {
                        self.dirty_save = false;
                        self.last_save = Instant::now();
                    }
                    Err(e) => eprintln!("[servidor] no se pudo guardar '{}': {}", path.display(), e),
                }
            }
        } else {
            self.dirty_save = false;
        }
    }

    fn run(&mut self, shutdown: Arc<AtomicBool>) {
        let tick = Duration::from_millis(TICK_MS);
        let mut next = Instant::now() + tick;
        while !shutdown.load(Ordering::Relaxed) {
            self.accept_clients();
            self.read_clients();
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
        // Avisar y cerrar clientes; guardar cambios.
        let f = frame(S_ERROR, &[]);
        for c in self.clients.iter_mut() {
            if c.joined && !c.closing {
                c.queue(&f);
            }
        }
        self.flush_clients();
        self.save_now();
    }
}

/// Servidor local en segundo plano (para el servidor dedicado o para
/// «Crear servidor y jugar» desde el menú).
pub struct LocalServer {
    pub addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl LocalServer {
    /// Arranca un servidor en `bind:port` (`port = 0` elige uno libre).
    /// `seed_opt`: semilla para un mundo nuevo; si `save_path` ya existe se
    /// carga su semilla/edits/tiempo. `max_players` se limita a 1..=16.
    pub fn start(
        bind: &str,
        port: u16,
        seed_opt: Option<u32>,
        max_players: usize,
        save_path: Option<PathBuf>,
        motd: &str,
    ) -> Result<LocalServer, String> {
        let listener = TcpListener::bind((bind, port))
            .map_err(|e| format!("no se pudo abrir {}:{}: {}", bind, port, e))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("no se pudo configurar el listener: {}", e))?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let mut state = ServerState::new(listener, seed_opt, max_players, save_path, motd)?;
        let shutdown = Arc::new(AtomicBool::new(false));
        let sh = shutdown.clone();
        let join = thread::Builder::new()
            .name("minerust-server".to_string())
            .spawn(move || state.run(sh))
            .map_err(|e| format!("no se pudo crear el hilo del servidor: {}", e))?;
        Ok(LocalServer {
            addr,
            shutdown,
            join: Some(join),
        })
    }

    /// Señal de parada (para el servidor dedicado).
    pub fn shutdown_flag(&self) -> Arc<AtomicBool> {
        self.shutdown.clone()
    }

    /// Detiene el servidor (espera a que guarde y termine el hilo).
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
// Cliente (hilo de red + API no bloqueante para el bucle del juego)
// ---------------------------------------------------------------------------

enum ClientCmd {
    State(PlayerNetState),
    Block(BlockEdit),
    Inventory(NetInventory),
    Chat(String),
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
    Snapshot(Vec<(u32, PlayerNetState)>),
    Block(BlockEdit),
    Chat { id: u32, text: String },
    Disconnected(String),
    Error(String),
}

fn client_thread(
    address: String,
    name: String,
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
        fail(format!("no se pudo conectar a '{}': {}", address, last_err));
        return;
    };
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(8)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));

    // Hello.
    let mut hp = Vec::new();
    hp.extend_from_slice(&PROTOCOL_VERSION.to_le_bytes());
    push_str(&mut hp, &sanitize_name(&name));
    if stream.write_all(&frame(C_HELLO, &hp)).is_err() {
        fail("el servidor cerró la conexión en el saludo".to_string());
        return;
    }

    let mut read_buf: Vec<u8> = Vec::new();
    let mut info: Option<WelcomeInfo> = None;
    let mut local_name: Option<String> = None;
    let mut edits: Vec<BlockEdit> = Vec::new();
    let mut remotes: BTreeMap<u32, RemotePlayer> = BTreeMap::new();

    let read_frame_blocking = |stream: &mut TcpStream,
                               read_buf: &mut Vec<u8>|
     -> Result<Vec<u8>, String> {
        let mut tmp = [0u8; 4096];
        loop {
            if read_buf.len() >= 2 {
                let len = u16::from_le_bytes([read_buf[0], read_buf[1]]) as usize;
                if len == 0 || len > MAX_FRAME {
                    return Err("frame inválido del servidor".to_string());
                }
                if read_buf.len() >= 2 + len {
                    let payload = read_buf[2..2 + len].to_vec();
                    read_buf.drain(..2 + len);
                    return Ok(payload);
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
    };

    // Handshake: Welcome + lista de jugadores + edits + Ready.
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = tx_ev.send(RawEvent::Disconnected("cancelado".to_string()));
            return;
        }
        let payload = match read_frame_blocking(&mut stream, &mut read_buf) {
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
                let Some(_proto) = cur.u16() else { fail("bienvenida inválida".into()); return };
                let Some(player_id) = cur.u32() else { fail("bienvenida inválida".into()); return };
                let Some(seed) = cur.u32() else { fail("bienvenida inválida".into()); return };
                let Some(world_time) = cur.u32() else { fail("bienvenida inválida".into()); return };
                let Some(max_players) = cur.u8() else { fail("bienvenida inválida".into()); return };
                let Some(motd) = cur.string() else { fail("bienvenida inválida".into()); return };
                let inventory = read_net_inventory(&mut cur).unwrap_or_default();
                info = Some(WelcomeInfo {
                    player_id,
                    seed,
                    world_time,
                    max_players,
                    motd,
                    name: String::new(),
                    inventory,
                });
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
                        RemotePlayer::new(
                            id,
                            nm,
                            [r, g, b],
                            PlayerNetState::default(),
                        ),
                    );
                }
            }
            S_EDITS => {
                if let Some(n) = cur.u16() {
                    for _ in 0..n {
                        if let Some(e) = parse_edit(&mut cur) {
                            edits.push(e);
                        }
                    }
                }
            }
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
    if let Some(nm) = local_name {
        info.name = nm;
    }
    let _ = tx_ev.send(RawEvent::Joined {
        info: info.clone(),
        edits,
        remotes: remotes.values().cloned().collect(),
    });

    // Bucle de streaming.
    let _ = stream.set_read_timeout(Some(Duration::from_millis(15)));
    let mut temporal_buf = [0u8; 4096];
    let mut salir = false;
    let mut last_state: Option<PlayerNetState> = Some(PlayerNetState::default());
    let mut last_sent = Instant::now();
    while !salir && !stop.load(Ordering::Relaxed) {
        // Enviar comandos pendientes del cliente.
        loop {
            match tx_cmd.try_recv() {
                Ok(cmd) => {
                    let f = match cmd {
                        ClientCmd::State(st) => {
                            let st = st.sanitized();
                            last_state = Some(st);
                            last_sent = Instant::now();
                            let mut p = Vec::with_capacity(22);
                            push_state(&mut p, &st);
                            frame(C_STATE, &p)
                        }
                        ClientCmd::Block(e) => {
                            let mut p = Vec::with_capacity(10);
                            push_edit(&mut p, &e);
                            frame(C_BLOCK, &p)
                        }
                        ClientCmd::Inventory(inv) => {
                            let mut p = Vec::with_capacity((INVENTORY_SLOTS + ARMOR_SLOTS + 1) * 13 + 16);
                            push_net_inventory(&mut p, &inv);
                            frame(C_INVENTORY, &p)
                        }
                        ClientCmd::Chat(txt) => {
                            let mut p = Vec::new();
                            push_str(&mut p, &txt);
                            frame(C_CHAT, &p)
                        }
                        ClientCmd::Disconnect => {
                            salir = true;
                            frame(C_DISCONNECT, &[])
                        }
                    };
                    if stream.write_all(&f).is_err() {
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
        // Keepalive: si el bucle del juego no ha enviado estado en
        // CLIENT_KEEPALIVE_MS (ventana minimizada, pausa larga...), repetir
        // el último estado para que el servidor no nos expire.
        if last_sent.elapsed() >= Duration::from_millis(CLIENT_KEEPALIVE_MS) {
            if let Some(st) = last_state {
                let mut p = Vec::with_capacity(22);
                push_state(&mut p, &st);
                let f = frame(C_STATE, &p);
                if stream.write_all(&f).is_err() {
                    break;
                }
                last_sent = Instant::now();
            }
        }
        // Leer lo que llegue (con timeout corto para atender comandos).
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
                loop {
                    if read_buf.len() < 2 {
                        break;
                    }
                    let len = u16::from_le_bytes([read_buf[0], read_buf[1]]) as usize;
                    if len == 0 || len > MAX_FRAME {
                        let _ = tx_ev.send(RawEvent::Disconnected("frame inválido".into()));
                        return;
                    }
                    if read_buf.len() < 2 + len {
                        break;
                    }
                    let payload = read_buf[2..2 + len].to_vec();
                    read_buf.drain(..2 + len);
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
                            let _time = cur.u32();
                            if let Some(n) = cur.u16() {
                                let mut list = Vec::with_capacity(n as usize);
                                for _ in 0..n {
                                    if let (Some(id), Some(st)) = (cur.u32(), read_state(&mut cur)) {
                                        list.push((id, st));
                                    }
                                }
                                if !list.is_empty() || n == 0 {
                                    let _ = tx_ev.send(RawEvent::Snapshot(list));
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
                        S_ERROR => {
                            let msg = cur.string().unwrap_or_else(|| "error del servidor".into());
                            let _ = tx_ev.send(RawEvent::Disconnected(msg));
                            return;
                        }
                        _ => {}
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
    }
    let _ = tx_ev.send(RawEvent::Disconnected("desconectado".into()));
}

/// Cliente multijugador del juego. `poll` es no bloqueante.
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
    /// Nombre asignado por el servidor (o el pedido mientras conecta).
    local_name: String,
    /// Último inventario enviado al servidor (evita tráfico redundante).
    last_inventory: Option<NetInventory>,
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
            last_inventory: None,
        }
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

    /// Nombre con el que estamos conectados (asignado por el servidor).
    pub fn local_name(&self) -> &str {
        &self.local_name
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

    /// Avanza las animaciones de brazos/piernas de todos los jugadores
    /// remotos. Se llama cada frame desde el bucle principal.
    pub fn update_animations(&mut self, dt: f32) {
        for r in self.remote.values_mut() {
            advance_walk_cycle(r, dt);
        }
    }

    pub fn chat_log(&self) -> &[(u32, String)] {
        &self.chat
    }

    pub fn player_name_by_id(&self, id: u32) -> String {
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
        self.local_name = name_thread.clone();
        self.last_inventory = None;
        thread::Builder::new()
            .name("minerust-client-net".to_string())
            .spawn(move || client_thread(addr_thread, name_thread, rx_cmd, tx_ev, stop))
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

    /// Crea un servidor local en segundo plano y se conecta al loopback.
    /// `port` 0 elige un puerto libre; `save_path` guarda edits/estado.
    pub fn host_and_connect(
        &mut self,
        bind: &str,
        port: u16,
        save_path: Option<String>,
        seed: Option<u32>,
        motd: &str,
        name: &str,
    ) -> Result<String, String> {
        if self.connecting || self.connected {
            return Err("ya hay una conexión multijugador activa".to_string());
        }
        let path = save_path.map(PathBuf::from);
        let srv = LocalServer::start(bind, port, seed, MAX_PLAYERS, path, motd)?;
        let addr = srv.addr;
        let connect_addr = if addr.ip().is_unspecified() {
            format!("127.0.0.1:{}", addr.port())
        } else {
            format!("{}", addr)
        };
        self.local_port = Some(addr.port());
        self.local_server = Some(srv);
        if let Err(e) = self.connect(&connect_addr, name) {
            self.local_server = None;
            self.local_port = None;
            return Err(e);
        }
        // Mostrar una dirección útil en la interfaz.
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
        self.last_inventory = None;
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
            let _ = tx.send(ClientCmd::Chat(text.chars().take(200).collect()));
        }
    }

    /// Sincroniza el inventario local con el servidor solo si cambió. El
    /// servidor lo guarda por nombre de jugador y lo devuelve al reconectar.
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

    /// Drena eventos de red sin bloquear. Actualiza el mapa de jugadores
    /// remotos y devuelve solo los eventos que el juego necesita.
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
                    if !info.name.is_empty() {
                        self.local_name = info.name.clone();
                    }
                    self.last_inventory = None;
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
                RawEvent::Snapshot(list) => {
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
                    if self.chat.len() >= 64 {
                        self.chat.remove(0);
                    }
                    self.chat.push((id, text));
                }
                RawEvent::Disconnected(reason) => {
                    let was_active = self.connecting || self.connected;
                    self.connecting = false;
                    self.connected = false;
                    self.remote.clear();
                    self.last_inventory = None;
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
// Servidor dedicado (CLI)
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
}

/// Parsea argumentos del servidor dedicado:
/// `--bind <ip>`, `--port <1-65535>`, `--seed <u32>`, `--max-players <1-16>`,
/// `--world <ruta>`, `--no-save`, `--motd <texto>`, `--help`.
pub fn parse_server_args(args: &[String]) -> Result<ServerConfig, String> {
    let mut cfg = ServerConfig {
        bind: "0.0.0.0".to_string(),
        port: DEFAULT_PORT,
        seed: None,
        max_players: MAX_PLAYERS,
        save_path: Some("servidor.mcworld".to_string()),
        motd: "MineRust servidor básico".to_string(),
        help: false,
    };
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
            "--motd" => cfg.motd = next(&mut i)?,
            other => return Err(format!("argumento desconocido: '{}' (usa --help)", other)),
        }
        i += 1;
    }
    Ok(cfg)
}

/// Arranca el servidor dedicado en primer plano hasta Ctrl+C (o EOF/stop).
/// Sin ventana, sin OpenGL: pensado para consumir muy poca CPU/RAM.
pub fn run_dedicated_server(args: Vec<String>) -> Result<(), String> {
    let cfg = parse_server_args(&args)?;
    if cfg.help {
        println!("Uso: minerust-servidor [opciones]");
        println!("  --bind <ip>          IP de escucha (defecto 0.0.0.0)");
        println!("  --port <puerto>      Puerto TCP (defecto {})", DEFAULT_PORT);
        println!("  --seed <u32>         Semilla para mundo nuevo (defecto 1337)");
        println!("  --max-players <1-{}> Jugadores máximos", MAX_PLAYERS);
        println!("  --world <ruta>       Guardado del servidor (defecto servidor.mcworld)");
        println!("  --no-save            Servidor en memoria (no guarda edits)");
        println!("  --motd <texto>       Mensaje de bienvenida");
        return Ok(());
    }
    let srv = LocalServer::start(
        &cfg.bind,
        cfg.port,
        cfg.seed,
        cfg.max_players,
        cfg.save_path.as_ref().map(PathBuf::from),
        &cfg.motd,
    )?;
    println!(
        "[servidor] MineRust protocolo v{} — escuchando en {} (máx {} jugadores)",
        PROTOCOL_VERSION, srv.addr, cfg.max_players
    );
    println!(
        "[servidor] mundo: {} — semilla: {} — Ctrl+C para parar",
        cfg.save_path.as_deref().unwrap_or("(memoria, sin guardado)"),
        cfg.seed.unwrap_or(1337)
    );
    let flag = srv.shutdown_flag();
    thread::spawn(move || {
        use std::io::BufRead;
        for line in std::io::stdin().lock().lines().flatten() {
            let t = line.trim();
            if t == "stop" || t == "quit" || t == "exit" {
                flag.store(true, Ordering::Relaxed);
                break;
            }
        }
    });
    while !srv.shutdown_flag().load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(100));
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
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("minerust_srv_{}_{}_{}.mcworld", tag, std::process::id(), n))
    }

    fn wait_joined(c: &mut NetClient, timeout: Duration) -> Result<NetEvent, String> {
        let t0 = Instant::now();
        while t0.elapsed() < timeout {
            for e in c.poll() {
                match e {
                    NetEvent::Disconnected(r) | NetEvent::Error(r) => return Err(r),
                    other => return Ok(other),
                }
            }
            thread::sleep(Duration::from_millis(5));
        }
        Err("timeout esperando Joined".into())
    }

    #[test]
    fn direccion_y_nombre() {
        assert_eq!(normalize_address("127.0.0.1").unwrap(), "127.0.0.1:25565");
        assert_eq!(normalize_address(" ejemplo.com:1234 ").unwrap(), "ejemplo.com:1234");
        assert!(normalize_address("   ").is_err());
        assert_eq!(sanitize_name("  pepe_01! "), "pepe_01");
        assert_eq!(sanitize_name(""), "Jugador");
        let c1 = player_color(1);
        assert_eq!(c1, player_color(1));
        assert_ne!(c1, player_color(2));
    }

    #[test]
    fn parseo_de_argumentos_del_servidor() {
        let args: Vec<String> = "--bind 127.0.0.1 --port 12345 --seed 42 --max-players 4 --world srv.mcworld --motd hola"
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
        assert!(parse_server_args(&["--port".into(), "0".into()]).is_err());
        assert!(parse_server_args(&["--max-players".into(), "99".into()]).is_err());
        assert!(parse_server_args(&["--desconocido".into()]).is_err());
    }

    #[test]
    fn servidor_cliente_edits_y_persistencia() {
        let save = tmp_file("persist");
        let _ = std::fs::remove_file(&save);
        let mut srv = LocalServer::start(
            "127.0.0.1",
            0,
            Some(1337),
            4,
            Some(save.clone()),
            "test",
        )
        .unwrap();
        let port = srv.addr.port();
        let addr = format!("127.0.0.1:{}", port);

        let mut a = NetClient::new();
        a.connect(&addr, "Ana").unwrap();
        let ev = wait_joined(&mut a, Duration::from_secs(3)).unwrap();
        let (info_a, edits0) = match ev {
            NetEvent::Joined { info, edits } => (info, edits),
            other => panic!("evento inesperado: {:?}", other),
        };
        assert_eq!(info_a.seed, 1337);
        assert_eq!(info_a.max_players, 4);
        assert!(edits0.is_empty());
        assert_eq!(info_a.name, "Ana");
        assert!(info_a.inventory.is_empty(), "inventario nuevo vacío");
        assert!(a.is_connected());

        let mut b = NetClient::new();
        b.connect(&addr, "Beto").unwrap();
        let evb = wait_joined(&mut b, Duration::from_secs(3)).unwrap();
        assert!(matches!(evb, NetEvent::Joined { .. }));
        // Ambos se ven mutuamente tras el snapshot.
        let t0 = Instant::now();
        let mut seen = false;
        while t0.elapsed() < Duration::from_secs(2) {
            a.poll();
            b.poll();
            if a.remote_count() >= 1 && b.remote_count() >= 1 {
                seen = true;
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(seen, "los clientes deben verse entre sí");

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
        let t0 = Instant::now();
        let mut got_pos = false;
        while t0.elapsed() < Duration::from_secs(2) {
            a.poll();
            b.poll();
            if let Some(r) = a.remote_players().next() {
                if (r.state.x - 123.5).abs() < 0.01 && (r.state.z - 88.25).abs() < 0.01 {
                    got_pos = true;
                    break;
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(got_pos, "el snapshot debe propagar posiciones");

        // Edit de bloque de A -> B lo recibe.
        let ed = BlockEdit { x: 10, y: 20, z: 30, block: 1 };
        a.send_block(ed);
        let t0 = Instant::now();
        let mut got_edit = false;
        while t0.elapsed() < Duration::from_secs(2) {
            for e in b.poll() {
                if let NetEvent::Block(got) = e {
                    if got == ed {
                        got_edit = true;
                    }
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(got_edit, "el edit debe replicarse al otro cliente");

        // Parar servidor (guarda) y reiniciar cargando el archivo.
        a.disconnect();
        b.disconnect();
        // Dar tiempo al servidor a procesar despedidas antes de parar.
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
        let evc = wait_joined(&mut c, Duration::from_secs(3)).unwrap();
        match evc {
            NetEvent::Joined { info, edits } => {
                assert_eq!(info.seed, 1337, "al cargar se conserva la semilla guardada");
                assert!(edits.iter().any(|e| *e == ed), "el edit persiste en el guardado");
            }
            other => panic!("evento inesperado: {:?}", other),
        }
        c.disconnect();
        srv2.stop();
        let _ = std::fs::remove_file(&save);
    }

    #[test]
    fn inventario_por_nombre_persiste_y_se_aisla() {
        let save = tmp_file("inv");
        let _ = std::fs::remove_file(&save);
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
        ana.connect(&addr, "Ana").unwrap();
        match wait_joined(&mut ana, Duration::from_secs(3)).unwrap() {
            NetEvent::Joined { info, .. } => {
                assert_eq!(info.name, "Ana");
                assert!(info.inventory.is_empty());
            }
            other => panic!("evento inesperado: {:?}", other),
        }
        let mut inv = NetInventory::empty();
        inv.slots[0] = NetSlot { item: 3, count: 12, dur: 0, ench: 0 };
        inv.slots[35] = NetSlot { item: 150, count: 1, dur: 77, ench: 0xCAFE };
        inv.cursor = NetSlot { item: 5, count: 2, dur: 0, ench: 0 };
        inv.armor[1] = NetSlot { item: 151, count: 1, dur: 55, ench: 0x1234 };
        ana.sync_inventory(inv.clone());
        // El servidor procesa el C_INVENTORY en su siguiente tick (50 ms).
        thread::sleep(Duration::from_millis(180));
        ana.disconnect();
        thread::sleep(Duration::from_millis(80));
        srv.stop();
        assert!(save.exists());

        // Reiniciar: Ana recupera su inventario por nombre; Beto está vacío.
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
        let mut ana2 = NetClient::new();
        ana2.connect(&addr2, "Ana").unwrap();
        match wait_joined(&mut ana2, Duration::from_secs(3)).unwrap() {
            NetEvent::Joined { info, .. } => {
                assert_eq!(info.name, "Ana");
                assert_eq!(info.inventory, inv.sanitized(), "inventario de Ana persistido");
            }
            other => panic!("evento inesperado: {:?}", other),
        }
        let mut beto = NetClient::new();
        beto.connect(&addr2, "Beto").unwrap();
        match wait_joined(&mut beto, Duration::from_secs(3)).unwrap() {
            NetEvent::Joined { info, .. } => {
                assert_eq!(info.name, "Beto");
                assert!(info.inventory.is_empty(), "el inventario es por nombre");
            }
            other => panic!("evento inesperado: {:?}", other),
        }
        // Simular muerte de Ana: sincroniza inventario vacío y se guarda vacío.
        ana2.sync_inventory(NetInventory::empty());
        thread::sleep(Duration::from_millis(180));
        ana2.disconnect();
        beto.disconnect();
        thread::sleep(Duration::from_millis(80));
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
        let mut ana3 = NetClient::new();
        ana3.connect(&format!("127.0.0.1:{}", srv3.addr.port()), "Ana").unwrap();
        match wait_joined(&mut ana3, Duration::from_secs(3)).unwrap() {
            NetEvent::Joined { info, .. } => {
                assert_eq!(info.name, "Ana");
                assert!(info.inventory.is_empty(), "inventario vaciado tras muerte");
            }
            other => panic!("evento inesperado: {:?}", other),
        }
        ana3.disconnect();
        srv3.stop();
        let _ = std::fs::remove_file(&save);
        let _ = std::fs::remove_file(format!("{}.tmp", save.display()));
    }

    #[test]
    fn guardado_de_servidor_v1_sigue_cargando() {
        let save = tmp_file("v1");
        let mut data = Vec::new();
        data.extend_from_slice(SAVE_MAGIC);
        data.push(LEGACY_SAVE_VERSION);
        data.extend_from_slice(&4242u32.to_le_bytes());
        data.extend_from_slice(&6000u32.to_le_bytes());
        data.extend_from_slice(&1u32.to_le_bytes()); // 1 edit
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
        match wait_joined(&mut c, Duration::from_secs(3)).unwrap() {
            NetEvent::Joined { info, edits } => {
                assert_eq!(info.seed, 4242, "semilla v1 conservada");
                assert!(info.world_time >= 6000 && info.world_time < 6100);
                assert!(edits.iter().any(|e| e.x == 10 && e.y == 20 && e.z == 30 && e.block == 1));
                assert!(info.inventory.is_empty());
            }
            other => panic!("evento inesperado: {:?}", other),
        }
        c.disconnect();
        srv.stop();
        let _ = std::fs::remove_file(&save);
    }

    #[test]
    fn error_de_conexion_es_limpio() {
        let mut c = NetClient::new();
        // Puerto cerrado en loopback: el error debe llegar como evento, sin pánico.
        c.connect("127.0.0.1:1", "Test").unwrap();
        let t0 = Instant::now();
        let mut got_err = false;
        while t0.elapsed() < Duration::from_secs(3) {
            for e in c.poll() {
                if let NetEvent::Error(_) | NetEvent::Disconnected(_) = e {
                    got_err = true;
                }
            }
            if got_err {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(got_err, "debe reportar error de conexión");
        c.disconnect();
    }

    #[test]
    fn animacion_brazos_por_velocidad_y_sprint() {
        // Parado: sin balanceo. Andando: amplitud media. Corriendo: mayor.
        assert_eq!(swing_amplitude(0.0, false), 0.0);
        assert_eq!(swing_amplitude(0.1, true), 0.0);
        let walk = swing_amplitude(4.3, false);
        let sprint = swing_amplitude(7.0, true);
        assert!(walk > 0.35 && walk <= 0.55, "walk={walk}");
        assert!(sprint > walk && sprint <= 0.95, "sprint={sprint} walk={walk}");
        assert!(swing_amplitude(2.0, false) < walk);
        // Un jugador que se mueve 0.35 bloques entre snapshots (7 m/s)
        // gana velocidad suavizada y avanza la fase del ciclo.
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
        // Al quedarse quieto la velocidad se desvanece hasta 0.
        for _ in 0..20 {
            r.update_from_snapshot(r.state);
        }
        assert_eq!(r.speed, 0.0);
        let p_still = r.walk_phase;
        advance_walk_cycle(&mut r, 0.05);
        assert_eq!(r.walk_phase, p_still, "parado no avanza la fase");
        // Un teleport grande (más de 5 bloques) no genera animación.
        let mut st2 = r.state;
        st2.x += 100.0;
        r.update_from_snapshot(st2);
        assert_eq!(r.speed, 0.0);
        // Los flags de sprint/sigilo sobreviven a sanitized().
        let st3 = PlayerNetState { flags: FLAG_SNEAKING | FLAG_SPRINTING, ..st0 }.sanitized();
        assert!(st3.is_sneaking() && st3.is_sprinting());
    }

}
