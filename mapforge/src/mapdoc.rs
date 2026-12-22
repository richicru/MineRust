//! Lectura/escritura de mapas `.mcworld` de MineRust (MCBS v28 de 256
//! capas con flag de trucos; lee y migra v27/v26 de 256/128 capas y v25
//! de 64) sin depender del código del juego, además del formato
//! reutilizable de estructura `.mcstruct`.

use crate::blocks::{self, AIR};
use crate::volume::Volume;
use std::fs;
use std::path::Path;

pub const MAP_SIZE_X: usize = 192;
pub const MAP_SIZE_Z: usize = 192;
pub const MAP_HEIGHT: usize = 256;
/// Altura de los mapas v26 (128 capas) que se migran al cargar.
pub const V26_MAP_HEIGHT: usize = 128;
pub const CHUNK_SIZE: usize = 16;
pub const CHUNKS_X: usize = 12;
pub const CHUNKS_Z: usize = 12;
pub const BASE_CHUNKS: usize = CHUNKS_X * CHUNKS_Z;
pub const CHUNK_AREA: usize = CHUNK_SIZE * CHUNK_SIZE * MAP_HEIGHT;
pub const V26_CHUNK_AREA: usize = CHUNK_SIZE * CHUNK_SIZE * V26_MAP_HEIGHT;
pub const LEGACY_CHUNK_AREA: usize = CHUNK_SIZE * CHUNK_SIZE * 64;
pub const FORMAT_VERSION: u32 = 28;
pub const MINERUST_VERSION: &str = "0.7.0";
pub const DEFAULT_GROUND_Y: i32 = 4;
const MAGIC: &[u8; 4] = b"MCBS";
const META_MAGIC: &[u8; 4] = b"MRM1";
const STRUCT_MAGIC: &[u8; 4] = b"MCFS";

#[derive(Clone)]
pub struct MapDoc {
    pub seed: u32,
    /// Tres dimensiones [Overworld, Nether, End]; cada una con BASE_CHUNKS
    /// chunks de CHUNK_AREA bytes (los chunks dinámicos externos, si los
    /// hay, quedan intactos en `tail`).
    pub dims: [Vec<u8>; 3],
    /// Todo lo que va después de los 3×144 chunks base y antes del checksum
    /// final (estado del jugador, inventario, metadatos, extras dinámicos).
    pub tail: Vec<u8>,
    pub source_version: u32,
}

fn checksum(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0u32, |a, &b| a.wrapping_add(b as u32))
}

fn read_u32(b: &[u8], off: usize) -> Result<u32, String> {
    b.get(off..off + 4)
        .map(|s| u32::from_le_bytes(s.try_into().unwrap()))
        .ok_or_else(|| "archivo truncado".to_string())
}

fn push_f32(b: &mut Vec<u8>, v: f32) {
    b.extend_from_slice(&v.to_le_bytes());
}

fn push_i32(b: &mut Vec<u8>, v: i32) {
    b.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_le_bytes());
}

impl MapDoc {
    /// Mapa plano de 192×192×256: bedrock en y=0, piedra 1..2, tierra 3,
    /// hierba en y=4 (superficie del suelo; el jugador pisa y=5).
    pub fn new_flat(name: &str, seed: u32) -> Self {
        let mut dims = [
            vec![0u8; BASE_CHUNKS * CHUNK_AREA],
            vec![0u8; BASE_CHUNKS * CHUNK_AREA],
            vec![0u8; BASE_CHUNKS * CHUNK_AREA],
        ];
        let ow = &mut dims[0];
        for z in 0..MAP_SIZE_Z {
            for x in 0..MAP_SIZE_X {
                let cx = x / CHUNK_SIZE;
                let cz = z / CHUNK_SIZE;
                let ci = cx + cz * CHUNKS_X;
                let base = ci * CHUNK_AREA
                    + (x % CHUNK_SIZE)
                    + (z % CHUNK_SIZE) * CHUNK_SIZE;
                let layer = CHUNK_SIZE * CHUNK_SIZE;
                ow[base] = blocks::BEDROCK;
                ow[base + layer] = blocks::STONE;
                ow[base + 2 * layer] = blocks::STONE;
                ow[base + 3 * layer] = blocks::DIRT;
                ow[base + 4 * layer] = blocks::GRASS;
            }
        }
        let tail = build_new_tail(name, seed, (96.5, 5.0, 168.5), 0.0, 0.0);
        MapDoc {
            seed,
            dims,
            tail,
            source_version: FORMAT_VERSION,
        }
    }

    pub fn load(path: &str) -> Result<Self, String> {
        let data = fs::read(path).map_err(|e| format!("no se pudo leer '{}': {}", path, e))?;
        if data.len() < 20 || &data[0..4] != MAGIC {
            return Err(format!("'{}' no es un mapa .mcworld de MineRust (magic MCBS)", path));
        }
        let version = read_u32(&data, 4)?;
        if version != 25 && version != 26 && version != 27 && version != 28 {
            return Err(format!(
                "formato de mapa v{} no soportado por MapForge (v25/v26/v27/v28). Abre y guarda el mapa una vez con MineRust actualizado para actualizarlo.",
                version
            ));
        }
        let seed = read_u32(&data, 8)?;
        let n_chunks = read_u32(&data, 12)? as usize;
        if n_chunks != BASE_CHUNKS {
            return Err(format!(
                "nº de chunks base inesperado ({}; se esperaban {}). MapForge edita la región 192×192×256.",
                n_chunks, BASE_CHUNKS
            ));
        }
        let stored = read_u32(&data, data.len() - 4)?;
        let calc = checksum(&data[..data.len() - 4]);
        if stored != calc {
            return Err("checksum del mapa no coincide: archivo corrupto".to_string());
        }
        let chunk_area = if version == 26 {
            V26_CHUNK_AREA
        } else if version < 26 {
            LEGACY_CHUNK_AREA
        } else {
            // v27 (256 capas), v28 (256 capas + trucos) y actual.
            CHUNK_AREA
        };
        let mut off = 16usize;
        let mut dims: [Vec<u8>; 3] = [
            vec![0u8; BASE_CHUNKS * CHUNK_AREA],
            vec![0u8; BASE_CHUNKS * CHUNK_AREA],
            vec![0u8; BASE_CHUNKS * CHUNK_AREA],
        ];
        for dim in dims.iter_mut() {
            for ci in 0..BASE_CHUNKS {
                let src = data
                    .get(off..off + chunk_area)
                    .ok_or_else(|| "mapa truncado en los chunks base".to_string())?;
                off += chunk_area;
                let dst = &mut dim[ci * CHUNK_AREA..(ci + 1) * CHUNK_AREA];
                // Migrar v25 (64) / v26 (128) -> v27 (256): las capas
                // inferiores conservan su layout y-major y las superiores
                // quedan AIR.
                dst[..chunk_area].copy_from_slice(src);
            }
        }
        let tail_end = data.len() - 4;
        if off > tail_end {
            return Err("mapa truncado tras los chunks base".to_string());
        }
        let mut tail = data[off..tail_end].to_vec();
        if version < FORMAT_VERSION {
            tail = migrate_tail(&tail, chunk_area, version)?;
        }
        Ok(MapDoc {
            seed,
            dims,
            tail,
            source_version: version,
        })
    }

    pub fn save(&self, path: &str) -> Result<(), String> {
        let mut out = Vec::with_capacity(
            16 + 3 * BASE_CHUNKS * CHUNK_AREA + self.tail.len() + 4,
        );
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        out.extend_from_slice(&self.seed.to_le_bytes());
        out.extend_from_slice(&(BASE_CHUNKS as u32).to_le_bytes());
        for dim in &self.dims {
            if dim.len() != BASE_CHUNKS * CHUNK_AREA {
                return Err("estructura interna de chunks inválida".to_string());
            }
            out.extend_from_slice(dim);
        }
        out.extend_from_slice(&self.tail);
        let sum = checksum(&out);
        out.extend_from_slice(&sum.to_le_bytes());

        if let Some(parent) = Path::new(path).parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        let tmp = format!("{}.tmp", path);
        fs::write(&tmp, &out).map_err(|e| format!("no se pudo escribir '{}': {}", tmp, e))?;
        if Path::new(path).exists() {
            let _ = fs::copy(path, format!("{}.bak", path));
        }
        fs::rename(&tmp, path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("no se pudo guardar '{}': {}", path, e)
        })?;
        Ok(())
    }

    #[inline]
    fn flat_index(x: i32, z: i32) -> usize {
        let lx = x.rem_euclid(CHUNK_SIZE as i32) as usize;
        let lz = z.rem_euclid(CHUNK_SIZE as i32) as usize;
        let cx = x.div_euclid(CHUNK_SIZE as i32) as usize;
        let cz = z.div_euclid(CHUNK_SIZE as i32) as usize;
        let ci = cx + cz * CHUNKS_X;
        ci * CHUNK_AREA + lx + lz * CHUNK_SIZE
    }

    pub fn in_bounds(x: i32, y: i32, z: i32) -> bool {
        (0..MAP_SIZE_X as i32).contains(&x)
            && (0..MAP_SIZE_Z as i32).contains(&z)
            && (0..MAP_HEIGHT as i32).contains(&y)
    }

    /// Bloque en coordenadas del mundo (solo región base Overworld).
    pub fn get_block(&self, x: i32, y: i32, z: i32) -> u8 {
        if !Self::in_bounds(x, y, z) {
            return AIR;
        }
        let base = Self::flat_index(x, z);
        self.dims[0][base + y as usize * CHUNK_SIZE * CHUNK_SIZE]
    }

    pub fn set_block(&mut self, x: i32, y: i32, z: i32, block: u8) -> Result<(), String> {
        if !Self::in_bounds(x, y, z) {
            return Err(format!(
                "coordenada fuera del mapa 192×192×256: ({}, {}, {})",
                x, y, z
            ));
        }
        let base = Self::flat_index(x, z);
        let idx = base + y as usize * CHUNK_SIZE * CHUNK_SIZE;
        self.dims[0][idx] = block;
        Ok(())
    }

    pub fn fill_box(
        &mut self,
        x1: i32,
        y1: i32,
        z1: i32,
        x2: i32,
        y2: i32,
        z2: i32,
        block: u8,
    ) -> Result<usize, String> {
        let (xa, xb) = (x1.min(x2), x1.max(x2));
        let (ya, yb) = (y1.min(y2), y1.max(y2));
        let (za, zb) = (z1.min(z2), z1.max(z2));
        if !Self::in_bounds(xa, ya, za) || !Self::in_bounds(xb, yb, zb) {
            return Err(format!(
                "caja fuera del mapa 192×192×256: ({},{},{})..({},{},{})",
                xa, ya, za, xb, yb, zb
            ));
        }
        let mut n = 0usize;
        for y in ya..=yb {
            for z in za..=zb {
                for x in xa..=xb {
                    self.set_block(x, y, z, block)?;
                    n += 1;
                }
            }
        }
        Ok(n)
    }

    /// Estampa un volumen en `(ox, oy, oz)` (esquina mínima). Por defecto
    /// omite AIR para no borrar el terreno; `include_air` permite recortes.
    /// Devuelve (bloques colocados, celdas sobrescritas no-AIR).
    pub fn stamp(
        &mut self,
        vol: &Volume,
        ox: i32,
        oy: i32,
        oz: i32,
        include_air: bool,
    ) -> Result<(usize, usize), String> {
        let x1 = ox + vol.sx as i32 - 1;
        let y1 = oy + vol.sy as i32 - 1;
        let z1 = oz + vol.sz as i32 - 1;
        if !Self::in_bounds(ox, oy, oz) || !Self::in_bounds(x1, y1, z1) {
            return Err(format!(
                "la estructura {}×{}×{} no cabe en el mapa en ({},{},{}): límites 192×192×256 (Y 0..255)",
                vol.sx, vol.sy, vol.sz, ox, oy, oz
            ));
        }
        let mut placed = 0usize;
        let mut overwritten = 0usize;
        for y in 0..vol.sy {
            for z in 0..vol.sz {
                for x in 0..vol.sx {
                    let b = vol.get(x, y, z);
                    if b == AIR && !include_air {
                        continue;
                    }
                    let (wx, wy, wz) = (ox + x as i32, oy + y as i32, oz + z as i32);
                    if self.get_block(wx, wy, wz) != AIR {
                        overwritten += 1;
                    }
                    self.set_block(wx, wy, wz, b)?;
                    placed += 1;
                }
            }
        }
        Ok((placed, overwritten))
    }

    pub fn extract(&self, x1: i32, y1: i32, z1: i32, x2: i32, y2: i32, z2: i32) -> Result<Volume, String> {
        let (xa, xb) = (x1.min(x2), x1.max(x2));
        let (ya, yb) = (y1.min(y2), y1.max(y2));
        let (za, zb) = (z1.min(z2), z1.max(z2));
        if !Self::in_bounds(xa, ya, za) || !Self::in_bounds(xb, yb, zb) {
            return Err("región fuera del mapa 192×192×256".to_string());
        }
        let mut v = Volume::new((xb - xa + 1) as usize, (yb - ya + 1) as usize, (zb - za + 1) as usize);
        for y in ya..=yb {
            for z in za..=zb {
                for x in xa..=xb {
                    v.set((x - xa) as usize, (y - ya) as usize, (z - za) as usize, self.get_block(x, y, z));
                }
            }
        }
        Ok(v)
    }

    /// Altura de la primera celda libre sobre el terreno en (x,z) dentro de
    /// la región base (máximo bloque no-AIR + 1).
    pub fn surface_y(&self, x: i32, z: i32) -> i32 {
        let mut top = -1i32;
        for y in (0..MAP_HEIGHT as i32).rev() {
            if self.get_block(x, y, z) != AIR {
                top = y;
                break;
            }
        }
        (top + 1).max(1)
    }

    /// Actualiza spawn y posición inicial del jugador en la cola (mapa nuevo).
    pub fn set_spawn(&mut self, x: f32, y: f32, z: f32, yaw: f32, pitch: f32) {
        if self.tail.len() >= 33 {
            self.tail[1..13].copy_from_slice(&[x, y, z].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>());
            self.tail[13..25].copy_from_slice(&[x, y, z].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>());
            self.tail[25..29].copy_from_slice(&yaw.to_le_bytes());
            self.tail[29..33].copy_from_slice(&pitch.to_le_bytes());
        }
    }

    pub fn spawn_and_pos(&self) -> Option<((f32, f32, f32), (f32, f32, f32), f32, f32)> {
        if self.tail.len() < 33 {
            return None;
        }
        let f = |off: usize| f32::from_le_bytes(self.tail[off..off + 4].try_into().unwrap());
        Some((
            (f(1), f(5), f(9)),
            (f(13), f(17), f(21)),
            f(25),
            f(29),
        ))
    }

    /// Nombre del mundo desde los metadatos v24+ (si están presentes).
    pub fn world_name(&self) -> Option<String> {
        let (_start, _end, name) = find_metadata(&self.tail)?;
        Some(name)
    }

    pub fn block_histogram(&self, max_entries: usize) -> Vec<(u8, usize)> {
        let mut counts = [0usize; 256];
        for y in 0..MAP_HEIGHT as i32 {
            for z in 0..MAP_SIZE_Z as i32 {
                for x in 0..MAP_SIZE_X as i32 {
                    let b = self.get_block(x, y, z);
                    if b != AIR {
                        counts[b as usize] += 1;
                    }
                }
            }
        }
        let mut out: Vec<(u8, usize)> = counts
            .iter()
            .enumerate()
            .filter(|(_, &n)| n > 0)
            .map(|(id, &n)| (id as u8, n))
            .collect();
        out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        out.truncate(max_entries);
        out
    }
}

/// Localiza el bloque de metadatos v24 (`MRM1` + nombre + versión) dentro
/// de la cola y devuelve (inicio, fin, nombre). Se valida la longitud para
/// no confundir bytes casuales de inventario/drops con el magic.
fn find_metadata(tail: &[u8]) -> Option<(usize, usize, String)> {
    let mut search = 0usize;
    while let Some(rel) = tail[search..].windows(4).position(|w| w == META_MAGIC) {
        let start = search + rel;
        let mut off = start + 4;
        let nlen = u16::from_le_bytes(tail.get(off..off + 2)?.try_into().ok()?) as usize;
        off += 2;
        if nlen == 0 || nlen > 128 || off + nlen + 2 > tail.len() {
            search = start + 4;
            continue;
        }
        let name = std::str::from_utf8(tail.get(off..off + nlen)?).ok()?.to_string();
        off += nlen;
        let vlen = u16::from_le_bytes(tail.get(off..off + 2)?.try_into().ok()?) as usize;
        off += 2;
        if vlen == 0 || vlen > 64 || off + vlen > tail.len() {
            search = start + 4;
            continue;
        }
        if std::str::from_utf8(tail.get(off..off + vlen)?).is_ok() {
            return Some((start, off + vlen, name));
        }
        search = start + 4;
    }
    None
}

/// Migra la cola de un mapa legacy (v25 de 64 capas, v26 de 128 o v27
/// de 256 sin trucos) al layout v28: inserta el byte de trucos (0 =
/// desactivados) tras los metadatos v24 y, si hay extensión de chunks
/// dinámicos, expande cada chunk con AIR arriba hasta CHUNK_AREA.
fn migrate_tail(tail: &[u8], old_chunk_area: usize, old_version: u32) -> Result<Vec<u8>, String> {
    let Some((_ms, meta_end, _name)) = find_metadata(tail) else {
        return Ok(tail.to_vec());
    };
    let mut out = tail[..meta_end].to_vec();
    // v28: flag de trucos (0 por defecto al migrar un mapa anterior).
    out.push(0u8);
    if meta_end == tail.len() {
        return Ok(out);
    }
    // Parsear la extensión: por dimensión, contador u32 y entradas
    // (cx i32, cz i32, old_chunk_area bytes).
    let extras = &tail[meta_end..];
    let mut cur = 0usize;
    let mut counts = [0usize; 3];
    let mut ok = true;
    for c in counts.iter_mut() {
        if cur + 4 > extras.len() {
            ok = false;
            break;
        }
        let n = u32::from_le_bytes(extras[cur..cur + 4].try_into().unwrap()) as usize;
        cur += 4;
        let need = n.saturating_mul(8 + old_chunk_area);
        if n > 8192 || cur.checked_add(need).map_or(true, |e| e > extras.len()) {
            ok = false;
            break;
        }
        *c = n;
        cur += need;
    }
    if !ok || cur != extras.len() {
        return Err(format!(
            "mapa v{} con extensión de chunks dinámicos no reconocida; ábrelo y guárdalo con MineRust actualizado antes de editarlo con MapForge",
            old_version
        ));
    }
    let mut off = 0usize;
    for &n in &counts {
        out.extend_from_slice(&(n as u32).to_le_bytes());
        off += 4;
        for _ in 0..n {
            out.extend_from_slice(&extras[off..off + 8]);
            off += 8;
            let old = &extras[off..off + old_chunk_area];
            off += old_chunk_area;
            let mut new_chunk = vec![0u8; CHUNK_AREA];
            new_chunk[..old_chunk_area].copy_from_slice(old);
            out.extend_from_slice(&new_chunk);
        }
    }
    Ok(out)
}

fn build_new_tail(name: &str, seed: u32, spawn: (f32, f32, f32), yaw: f32, pitch: f32) -> Vec<u8> {
    let mut b = Vec::new();
    b.push(0u8); // dimensión Overworld
    for v in [spawn.0, spawn.1, spawn.2] {
        push_f32(&mut b, v);
    }
    for v in [spawn.0, spawn.1, spawn.2] {
        push_f32(&mut b, v);
    }
    push_f32(&mut b, yaw);
    push_f32(&mut b, pitch);
    push_i32(&mut b, 20); // salud
    push_f32(&mut b, 0.0); // fall_distance
    b.push(1); // on_ground
    b.push(0); // flying
    b.push(0); // dead
    push_u32(&mut b, 0); // slot
    push_f32(&mut b, 1.0); // sensibilidad
    push_f32(&mut b, 70.0); // FOV
    b.push(0); // modo supervivencia
    // Inventario 36 × 9 B (kit inicial del juego; slots vacíos en AIR/0).
    let mut inv = [(0u16, 0u8, 0u16); 36];
    inv[0] = (148, 1, 59);
    inv[1] = (149, 1, 59);
    inv[2] = (150, 1, 59);
    inv[3] = (151, 1, 59);
    inv[4] = (164, 8, 0);
    inv[5] = (16, 16, 0);
    inv[6] = (5, 32, 0);
    inv[7] = (4, 16, 0);
    inv[8] = (3, 32, 0);
    for (item, count, dur) in inv {
        b.extend_from_slice(&item.to_le_bytes());
        b.push(count);
        b.extend_from_slice(&dur.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
    }
    push_u32(&mut b, 0); // drops
    push_u32(&mut b, 0); // hornos
    push_u32(&mut b, 6000); // hora del mundo (mediodía)
    b.push(20); // hambre
    push_f32(&mut b, 5.0); // saturación
    push_f32(&mut b, 0.0); // agotamiento
    b.extend_from_slice(&300u16.to_le_bytes()); // aire
    b.push(0); // ardiendo
    push_u32(&mut b, 0); // vagonetas
    push_u32(&mut b, 0); // cofres
    push_u32(&mut b, 0); // conjuntos de cofres de vagoneta
    b.push(0); // end_decor
    b.push(0); // dragon_dead
    push_u32(&mut b, 0); // xp
    push_u32(&mut b, 0); // mesas de brewing
    b.extend_from_slice(&[0u8; 20]); // efectos de poción
    for _ in 0..4 {
        b.extend_from_slice(&0u16.to_le_bytes());
        b.push(0);
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
    }
    push_u32(&mut b, 0); // variantes
    b.push(0); // clima despejado
    push_u32(&mut b, 0); // remain
    push_u32(&mut b, 12000); // next
    b.push(0); // hardcore
    push_u32(&mut b, 0); // jukeboxes
    push_u32(&mut b, 0); // logros
    b.push(2); // dificultad Normal
    b.extend_from_slice(&[0u8; 15]); // effects_extra
    push_u32(&mut b, 0); // high_ench
    // Metadatos v24.
    let clean: String = name
        .chars()
        .filter(|c| !c.is_control() && *c != '"' && *c != '\\')
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let clean = if clean.trim().is_empty() { "Mundo".to_string() } else { clean.chars().take(32).collect::<String>() };
    b.extend_from_slice(META_MAGIC);
    b.extend_from_slice(&(clean.len() as u16).to_le_bytes());
    b.extend_from_slice(clean.as_bytes());
    b.extend_from_slice(&(MINERUST_VERSION.len() as u16).to_le_bytes());
    b.extend_from_slice(MINERUST_VERSION.as_bytes());
    // v28: flag de trucos del modo 1 jugador (0 = desactivados por defecto).
    b.push(0u8);
    let _ = seed;
    b
}

// ---------------------------------------------------------------------------
// Formato de estructura .mcstruct (RLE)
// ---------------------------------------------------------------------------

pub fn save_structure(path: &str, name: &str, vol: &Volume) -> Result<(), String> {
    let mut out = Vec::new();
    out.extend_from_slice(STRUCT_MAGIC);
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(vol.sx as u32).to_le_bytes());
    out.extend_from_slice(&(vol.sy as u32).to_le_bytes());
    out.extend_from_slice(&(vol.sz as u32).to_le_bytes());
    let n = name.chars().take(64).collect::<String>();
    out.extend_from_slice(&(n.len() as u16).to_le_bytes());
    out.extend_from_slice(n.as_bytes());
    let total = vol.blocks.len();
    out.extend_from_slice(&(total as u32).to_le_bytes());
    let mut i = 0usize;
    while i < total {
        let b = vol.blocks[i];
        let mut run = 1usize;
        while i + run < total && vol.blocks[i + run] == b && run < u32::MAX as usize {
            run += 1;
        }
        out.extend_from_slice(&(run as u32).to_le_bytes());
        out.push(b);
        i += run;
    }
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let tmp = format!("{}.tmp", path);
    fs::write(&tmp, &out).map_err(|e| format!("no se pudo escribir '{}': {}", tmp, e))?;
    fs::rename(&tmp, path).map_err(|e| format!("no se pudo guardar '{}': {}", path, e))?;
    Ok(())
}

pub fn load_structure(path: &str) -> Result<(String, Volume), String> {
    let data = fs::read(path).map_err(|e| format!("no se pudo leer '{}': {}", path, e))?;
    if data.len() < 24 || &data[0..4] != STRUCT_MAGIC {
        return Err(format!("'{}' no es una estructura .mcstruct de MapForge", path));
    }
    let ver = u16::from_le_bytes(data[4..6].try_into().unwrap());
    if ver != 1 {
        return Err(format!("versión de estructura no soportada: {}", ver));
    }
    let sx = read_u32(&data, 6)? as usize;
    let sy = read_u32(&data, 10)? as usize;
    let sz = read_u32(&data, 14)? as usize;
    if sx == 0 || sy == 0 || sz == 0 || sx > 1024 || sy > 1024 || sz > 1024 {
        return Err("dimensiones de estructura inválidas".to_string());
    }
    let nlen = u16::from_le_bytes(data[18..20].try_into().unwrap()) as usize;
    let mut off = 20usize;
    let name = std::str::from_utf8(
        data.get(off..off + nlen).ok_or("estructura truncada (nombre)")?,
    )
    .map_err(|_| "nombre de estructura no UTF-8".to_string())?
    .to_string();
    off += nlen;
    if off + 4 > data.len() {
        return Err("estructura truncada (total)".into());
    }
    let total = read_u32(&data, off)? as usize;
    off += 4;
    let expected = sx
        .checked_mul(sy)
        .and_then(|v| v.checked_mul(sz))
        .ok_or("dimensiones de estructura desbordadas")?;
    if total != expected || total > 512 * 1024 * 1024 {
        return Err("total de voxels inconsistente".into());
    }
    let mut blocks = Vec::with_capacity(total);
    while blocks.len() < total {
        if off + 5 > data.len() {
            return Err("estructura truncada (RLE)".into());
        }
        let run = read_u32(&data, off)? as usize;
        let block = data[off + 4];
        off += 5;
        if run == 0 || blocks.len() + run > total {
            return Err("RLE de estructura inválido".into());
        }
        for _ in 0..run {
            blocks.push(block);
        }
    }
    let mut vol = Volume::new(sx, sy, sz);
    vol.blocks = blocks;
    Ok((name, vol))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn mapa_plano_guardar_cargar_y_estampar() {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = format!("/tmp/mapforge_map_test_{}.mcworld", n);
        let mut map = MapDoc::new_flat("Prueba", 42);
        assert_eq!(map.get_block(96, 4, 96), blocks::GRASS);
        assert_eq!(map.get_block(96, 0, 96), blocks::BEDROCK);
        let mut v = Volume::new(2, 2, 2);
        for y in 0..2 { for z in 0..2 { for x in 0..2 { v.set(x, y, z, blocks::STONE_BRICK); } } }
        let (placed, _) = map.stamp(&v, 10, 5, 10, false).unwrap();
        assert_eq!(placed, 8);
        map.save(&path).unwrap();
        let mut g = MapDoc::load(&path).unwrap();
        assert_eq!(g.seed, 42);
        assert_eq!(g.get_block(10, 5, 10), blocks::STONE_BRICK);
        assert_eq!(g.get_block(96, 4, 96), blocks::GRASS);
        assert_eq!(g.world_name().as_deref(), Some("Prueba"));
        assert_eq!(g.spawn_and_pos().unwrap().0 .1, 5.0);
        // Altura 256: se puede construir por encima de la capa 127.
        g.set_block(0, 128, 0, blocks::STONE).unwrap();
        g.set_block(0, 200, 0, blocks::BRICKS).unwrap();
        g.save(&path).unwrap();
        let g = MapDoc::load(&path).unwrap();
        assert_eq!(g.get_block(0, 128, 0), blocks::STONE);
        assert_eq!(g.get_block(0, 200, 0), blocks::BRICKS);
        // Fuera de límites falla de forma explícita.
        let mut g = g;
        assert!(g.set_block(192, 5, 0, blocks::STONE).is_err());
        assert!(g.set_block(0, 256, 0, blocks::STONE).is_err());
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(format!("{}.bak", path));
    }

    #[test]
    fn estructura_roundtrip_y_edicion() {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = format!("/tmp/mapforge_struct_test_{}.mcstruct", n);
        let mut v = Volume::new(3, 2, 4);
        v.set(1, 1, 2, blocks::BRICKS);
        v.set(0, 0, 0, blocks::SANDSTONE);
        save_structure(&path, "Torre", &v).unwrap();
        let (name, v2) = load_structure(&path).unwrap();
        assert_eq!(name, "Torre");
        assert_eq!((v2.sx, v2.sy, v2.sz), (3, 2, 4));
        assert_eq!(v2.get(1, 1, 2), blocks::BRICKS);
        assert_eq!(v2.get(0, 0, 0), blocks::SANDSTONE);
        assert_eq!(v2.get(2, 1, 3), blocks::AIR);
        let _ = fs::remove_file(&path);
    }
    #[test]
    fn lee_mapa_v25_v26_y_v27_y_los_migra_a_v28() {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = format!("/tmp/mapforge_v25_test_{}.mcworld", n);
        let mut map = MapDoc::new_flat("Legacy", 9);
        map.set_block(10, 40, 10, blocks::BRICKS).unwrap();
        map.set_block(11, 100, 10, blocks::BRICKS).unwrap();
        map.set_block(12, 200, 10, blocks::BRICKS).unwrap();
        let write_version = |version: u32, old_area: usize, extra: &[u8]| -> Vec<u8> {
            let mut out = Vec::new();
            out.extend_from_slice(MAGIC);
            out.extend_from_slice(&version.to_le_bytes());
            out.extend_from_slice(&map.seed.to_le_bytes());
            out.extend_from_slice(&(BASE_CHUNKS as u32).to_le_bytes());
            for dim in &map.dims {
                for ci in 0..BASE_CHUNKS {
                    let off = ci * CHUNK_AREA;
                    out.extend_from_slice(&dim[off..off + old_area]);
                }
            }
            // map.tail (v28) termina en el byte de trucos; los layouts
            // legacy no lo llevan.
            out.extend_from_slice(&map.tail[..map.tail.len() - 1]);
            out.extend_from_slice(extra);
            let sum = checksum(&out);
            out.extend_from_slice(&sum.to_le_bytes());
            out
        };

        // v26 (128 capas): conserva y=100, pierde y=200; la extensión de
        // chunks dinámicos se expande a 256 capas (AIR arriba).
        let mut extra_v26 = Vec::new();
        extra_v26.extend_from_slice(&1u32.to_le_bytes());
        extra_v26.extend_from_slice(&12i32.to_le_bytes());
        extra_v26.extend_from_slice(&6i32.to_le_bytes());
        let mut old_extra_chunk = vec![0u8; V26_CHUNK_AREA];
        old_extra_chunk[40 * 256 + 3] = blocks::STONE_BRICK;
        extra_v26.extend_from_slice(&old_extra_chunk);
        extra_v26.extend_from_slice(&0u32.to_le_bytes());
        extra_v26.extend_from_slice(&0u32.to_le_bytes());
        let v26 = write_version(26, V26_CHUNK_AREA, &extra_v26);
        fs::write(&path, &v26).unwrap();
        let loaded = MapDoc::load(&path).unwrap();
        assert_eq!(loaded.source_version, 26);
        assert_eq!(loaded.get_block(10, 40, 10), blocks::BRICKS);
        assert_eq!(loaded.get_block(11, 100, 10), blocks::BRICKS);
        assert_eq!(loaded.get_block(12, 200, 10), blocks::AIR);
        assert_eq!(loaded.get_block(96, 4, 96), blocks::GRASS);
        assert_eq!(loaded.world_name().as_deref(), Some("Legacy"));
        // La cola migrada lleva el byte de trucos (0) + extensión de
        // CHUNK_AREA que conserva el bloque.
        let (_, meta_end, _) = find_metadata(&loaded.tail).unwrap();
        let tail_after = &loaded.tail[meta_end..];
        assert_eq!(tail_after[0], 0, "trucos desactivados al migrar");
        let ext = &tail_after[1..];
        assert_eq!(u32::from_le_bytes(ext[0..4].try_into().unwrap()), 1);
        assert_eq!(&ext[4..8], &12i32.to_le_bytes());
        assert_eq!(&ext[8..12], &6i32.to_le_bytes());
        assert_eq!(ext.len(), 12 + CHUNK_AREA + 8);
        assert_eq!(ext[12 + 40 * 256 + 3], blocks::STONE_BRICK);
        assert!(ext[12 + V26_CHUNK_AREA..12 + CHUNK_AREA].iter().all(|&b| b == AIR));

        // v25 (64 capas): conserva y=40, pierde y=100; se guarda como v28.
        let v25 = write_version(25, LEGACY_CHUNK_AREA, &[]);
        fs::write(&path, &v25).unwrap();
        let loaded = MapDoc::load(&path).unwrap();
        assert_eq!(loaded.source_version, 25);
        assert_eq!(loaded.get_block(10, 40, 10), blocks::BRICKS);
        assert_eq!(loaded.get_block(11, 100, 10), blocks::AIR);
        assert_eq!(loaded.get_block(96, 4, 96), blocks::GRASS);
        loaded.save(&path).unwrap();
        let saved = MapDoc::load(&path).unwrap();
        assert_eq!(saved.source_version, 28);
        assert_eq!(saved.get_block(10, 40, 10), blocks::BRICKS);
        assert_eq!(saved.get_block(11, 100, 10), blocks::AIR);

        // v27 (256 capas sin trucos): conserva y=200 y se guarda como v28.
        let v27 = write_version(27, CHUNK_AREA, &[]);
        fs::write(&path, &v27).unwrap();
        let loaded = MapDoc::load(&path).unwrap();
        assert_eq!(loaded.source_version, 27);
        assert_eq!(loaded.get_block(12, 200, 10), blocks::BRICKS);
        assert_eq!(loaded.world_name().as_deref(), Some("Legacy"));
        loaded.save(&path).unwrap();
        let saved = MapDoc::load(&path).unwrap();
        assert_eq!(saved.source_version, 28);
        assert_eq!(saved.get_block(12, 200, 10), blocks::BRICKS);
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(format!("{}.bak", path));
    }

}
