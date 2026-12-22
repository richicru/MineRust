//! Fase 13C — La dimensión del NETHER (wiki The Nether, rev
//! 2011-05-19 + Nether Portal § Linkage between Overworld and Nether,
//! rev 2011-11-15; ambas congeladas en `.wiki_research/`).
//!
//! Reglas congeladas de la wiki:
//! - "The Nether functions as a second map in a player's Minecraft
//!   World." → el Nether es un segundo [`World`] con generación propia
//!   ([`crate::world::World::new_nether`]); el bucle principal lo
//!   intercambia con el Overworld al teletransportar.
//! - "The Nether is proportional to the Overworld in the 1:8 ratio in
//!   terms of horizontal distances ... This does not apply on the Y-axis
//!   ... is 1:1." + el pseudocódigo del paso 1:
//!   `{X, Y, Z} → {floor(X) ×/÷ 8, Y, floor(Z) ×/÷ 8}`.
//! - Paso 2: "the game looks for the closest active portal block within
//!   a 128-block radius (actually, a maximum distance along a horizontal
//!   axis) of the player (257 × 257 × 128 tall box volume centered on
//!   destination coordinate). An active portal is defined as a portal
//!   block that does not have another portal block below it, thus only
//!   the 2 lowest portal blocks in the obsidian frame are considered.
//!   If one exists, teleport the player to the closest one."
//! - Paso 3: "the game creates one by looking for the closest possible
//!   valid position within a 16-block radius column (33 × 33 × 128 tall
//!   box volume centered on the destination coordinate) that has enough
//!   space to spawn a portal and is on solid ground. The game prefers to
//!   create the exit portal with the same facing orientation as the
//!   entry portal, but will check the other 3 directions as well.
//!   Regardless of orientation, the closest valid position is always
//!   picked."
//! - Paso 4: "if there are no valid spawn locations ... the game will
//!   finally create a portal at the destination coordinate (and clamp
//!   the Y-coordinate ...), converting any blocks (including air blocks)
//!   in the way into a portal. Such a portal has 4 extra obsidian blocks
//!   placed on both sides of the portal to prevent the player from
//!   falling." (+ Trivia: "a 1x2x1 obsidian platform in the front and
//!   back of the portal").
//! - "When the player stands in a Nether portal block for a few seconds,
//!   the player is taken to The Nether. The player can step out of a
//!   portal before it completes its animation to abort the teleport." →
//!   carga temporal cancelable ([`PORTAL_CHARGE_SECONDS`]).
//! - "It only takes one block of portal to teleport to The Nether." →
//!   basta intersectar UNA celda de portal con la caja del jugador.
//! - Trivia: "If you warp from world to world, the direction you are
//!   facing is maintained." → el yaw/pitch NO se tocan.
//! - Trivia (portal generado automáticamente): "the portal frame spawned
//!   on the other side will have the full 14 blocks" → el marco
//!   generado incluye las 4 esquinas.
//! - "If the player dies in the Nether, ... the player respawns in the
//!   overworld." → el respawn siempre devuelve al Overworld (main.rs).
//!
//! Adaptaciones a este clon (mundo finito 192×192×256 en vez de infinito):
//! - El destino Overworld se CLAMPA a los límites del mundo finito.
//! - La caja de búsqueda 257×257×128 se recorta a los límites del
//!   mundo (192×192×256).
//! - [`PORTAL_CHARGE_SECONDS`] = 1.0 s: la wiki dice "a few seconds"
//!   sin cifra; se elige 1 s (cerca de la instantaneidad de Beta 1.9 con
//!   fundido) y determinista para testear.
//! - El suelo válido del paso 3 exige las 4 celdas bajo la fila inferior
//!   del marco sólidas ("on solid ground"); si no hay ninguna posición
//!   válida en la columna 33×33 se aplica el paso 4 (portal forzado).

use macroquad::math::{vec3, Vec3};

use crate::blocks;
use crate::player::{Player, HALF_WIDTH, HEIGHT};
use crate::portal::{fb_cell, FrameBox};
use crate::world::{World, WORLD_HEIGHT, WORLD_SIZE_X, WORLD_SIZE_Z};

/// Segundos que el jugador debe permanecer dentro del portal para
/// teletransportarse (wiki Nether Portal: "stands in a Nether portal
/// block for a few seconds"; puede salir antes para cancelar).
pub const PORTAL_CHARGE_SECONDS: f32 = 1.0;

/// Radio horizontal de búsqueda de portals existentes: "within a
/// 128-block radius (actually, a maximum distance along a horizontal
/// axis)". La caja real es 257×257×128 centrada en el destino.
pub const SEARCH_RADIUS: i32 = 128;
/// Semialtura vertical de la caja de búsqueda (128 de alto -> ±64; el
/// mundo mide 256 capas, así que la caja se recorta a los límites).
pub const SEARCH_HALF_Y: i32 = 64;

/// Radio de la columna de búsqueda para CREAR un portal: "within a
/// 16-block radius column (33 × 33 ... box volume centered on the
/// destination coordinate)".
pub const CREATE_RADIUS: i32 = 16;

/// Paso 1 (wiki): `{X, Y, Z} → {floor(X) ×/÷ 8, Y, floor(Z) ×/÷ 8}`.
/// `from_nether` indica la dirección: el Nether multiplica ×8 al
/// Overworld; el Overworld divide ÷8 hacia el Nether. La Y NO se
/// modifica ("This does not apply on the Y-axis ... is 1:1"). La
/// división usa `div_euclid` (coherente con el `floor` previo de la
/// wiki). El destino Overworld se clampea al mundo finito.
pub fn convert_coords(from_nether: bool, x: f32, z: f32) -> (i32, i32) {
    let fx = x.floor() as i32;
    let fz = z.floor() as i32;
    if from_nether {
        // Nether -> Overworld: ×8, clampeado al mundo finito (el mundo
        // real es infinito; este clon mide 192×192).
        let ox = (fx * 8).clamp(2, WORLD_SIZE_X as i32 - 3);
        let oz = (fz * 8).clamp(2, WORLD_SIZE_Z as i32 - 3);
        (ox, oz)
    } else {
        // Overworld -> Nether: ÷8 (euclidiano = floor para el cociente).
        (fx.div_euclid(8), fz.div_euclid(8))
    }
}

/// Paso 2 (wiki): busca el portal ACTIVO más cercano a la caja
/// 257×257×128 centrada en `(tx, ty, tz)` (recortada al mundo).
/// "An active portal is defined as a portal block that does not have
/// another portal block below it" — solo cuenta la celda Inferior de
/// cada par (la de arriba tiene portal debajo). Devuelve la celda de
/// portal ganadora (la más cercana en distancia euclídea al destino;
/// empates: la primera en orden de barrido determinista).
pub fn find_active_portal(world: &World, tx: i32, ty: i32, tz: i32) -> Option<(i32, i32, i32)> {
    let x0 = (tx - SEARCH_RADIUS).max(0);
    let x1 = (tx + SEARCH_RADIUS).min(WORLD_SIZE_X as i32 - 1);
    let z0 = (tz - SEARCH_RADIUS).max(0);
    let z1 = (tz + SEARCH_RADIUS).min(WORLD_SIZE_Z as i32 - 1);
    let y0 = (ty - SEARCH_HALF_Y).max(0);
    let y1 = (ty + SEARCH_HALF_Y).min(WORLD_HEIGHT as i32 - 1);
    let mut best: Option<((i32, i32, i32), i64)> = None;
    for z in z0..=z1 {
        for y in y0..=y1 {
            for x in x0..=x1 {
                if world.get(x, y, z) != blocks::NETHER_PORTAL {
                    continue;
                }
                // inACTIVO: otra celda de portal Debajo -> no cuenta.
                if world.get(x, y - 1, z) == blocks::NETHER_PORTAL {
                    continue;
                }
                let dx = (x - tx) as i64;
                let dy = (y - ty) as i64;
                let dz = (z - tz) as i64;
                let d = dx * dx + dy * dy + dz * dz;
                if best.as_ref().map_or(true, |(_, bd)| d < *bd) {
                    best = Some(((x, y, z), d));
                }
            }
        }
    }
    best.map(|(p, _)| p)
}

/// Paso 3 (wiki): busca la posición más cercana y válida para CREAR un
/// portal en la columna 33×33 centrada en el destino. "that has enough
/// space to spawn a portal and is on solid ground": las 14 celdas del
/// anillo + las 6 interiores son AIR y las 4 celdas bajo la fila
/// inferior son sólidas. "The game prefers to create the exit portal
/// with the same facing orientation as the entry portal, but will check
/// the other 3 directions as well. Regardless of orientation, the
/// closest valid position is always picked." → la distancia manda y la
/// orientación preferida desempata. Devuelve el [`FrameBox`] ganador.
pub fn find_creation_spot(
    world: &World,
    tx: i32,
    ty: i32,
    tz: i32,
    prefer_axis: u8,
) -> Option<FrameBox> {
    let top = WORLD_HEIGHT as i32 - 1;
    let other_axis = 1 - prefer_axis.min(1);
    let mut best: Option<(FrameBox, i64, u8)> = None;
    for &axis in &[prefer_axis.min(1), other_axis] {
        let pref_idx = if axis == prefer_axis.min(1) { 0 } else { 1 };
        // El ancla recorre la columna 33×33; el anchor-y deja el centro
        // del interior (ay+2) cerca de ty.
        let ay_lo = (ty - 5).max(1);
        let ay_hi = (ty + 3).min(top - 4);
        for az in (tz - CREATE_RADIUS).max(0)..=(tz + CREATE_RADIUS).min(WORLD_SIZE_Z as i32 - 1)
        {
            for ay in ay_lo..=ay_hi {
                for ax in (tx - CREATE_RADIUS).max(0)..=(tx + CREATE_RADIUS).min(WORLD_SIZE_X as i32 - 1)
                {
                    // Para el eje ZY el ancho recorre z: el rol de
                    // "ancho" y "plano" se intercambian; normalizamos
                    // barrando el ancho sobre la coordenada que corra.
                    let fb: FrameBox = if axis == 0 {
                        (0, ax, ay, az)
                    } else {
                        (1, ax, ay, az)
                    };
                    // Bounds horizontales de las 4×5.
                    let (w_lo, w_hi) = if axis == 0 {
                        (ax, ax + 3)
                    } else {
                        (az, az + 3)
                    };
                    if w_lo < 0 || w_hi >= if axis == 0 { WORLD_SIZE_X as i32 } else { WORLD_SIZE_Z as i32 }
                    {
                        continue;
                    }
                    if !creation_valid(world, fb) {
                        continue;
                    }
                    // Centro del interior (doble para aritmética entera).
                    let (cx2, cy2, cz2) = if axis == 0 {
                        (2 * ax + 4, 2 * ay + 5, 2 * az + 1)
                    } else {
                        (2 * ax + 1, 2 * ay + 5, 2 * az + 4)
                    };
                    let dx = cx2 - (2 * tx + 1);
                    let dy = cy2 - (2 * ty + 1);
                    let dz = cz2 - (2 * tz + 1);
                    let d = (dx * dx + dy * dy + dz * dz) as i64;
                    if best.as_ref().map_or(true, |(_, bd, _)| d < *bd) {
                        best = Some((fb, d, pref_idx));
                    }
                }
            }
        }
    }
    best.map(|(fb, _, _)| fb)
}

/// ¿El marco `fb` tiene sitio válido para crearse? (wiki paso 3: "has
/// enough space to spawn a portal and is on solid ground"). Además del
/// anillo+interior AIR y del suelo sólido bajo la fila inferior, se
/// exige ESPACIO LIBRE delante y detrás del plano (la columna interior
/// 2-ancho × 3 alturas a cada lado): el jugador llega de pie en el
/// interior y su orientación se conserva al cruzar, así que debe poder
/// salir caminando en la dirección que mire — sin este chequeo el
/// portal de llegada podía quedar encallado dentro de la roca.
fn creation_valid(world: &World, fb: FrameBox) -> bool {
    let top = WORLD_HEIGHT as i32 - 1;
    if fb.2 < 1 || fb.2 + 4 > top - 1 {
        return false; // el marco completo (5 alturas) debe caber.
    }
    // Suelo sólido bajo las 4 celdas de la fila inferior.
    for du in 0..4 {
        let (x, y, z) = fb_cell(fb, du, -1);
        if y < 0 || !world.solid_at(x, y, z) {
            return false;
        }
    }
    // Anillo (14) + interior (6): todo AIR.
    for du in 0..4 {
        for dy in 0..5 {
            let (x, y, z) = fb_cell(fb, du, dy);
            if x < 0 || z < 0 || x >= WORLD_SIZE_X as i32 || z >= WORLD_SIZE_Z as i32 {
                return false;
            }
            if world.get(x, y, z) != blocks::AIR {
                return false;
            }
        }
    }
    // Delante y detrás del plano: columna interior (du 1..2, dy 1..3)
    // desplazada ±1 en el eje del plano, todo AIR.
    for side in [-1i32, 1] {
        for du in 1..3 {
            for dy in 1..4 {
                let (x, y, z) = fb_cell(fb, du, dy);
                let (x, z) = if fb.0 == 0 {
                    (x, z + side)
                } else {
                    (x + side, z)
                };
                if x < 0 || z < 0 || x >= WORLD_SIZE_X as i32
                    || z >= WORLD_SIZE_Z as i32
                {
                    return false;
                }
                if world.get(x, y, z) != blocks::AIR {
                    return false;
                }
            }
        }
    }
    true
}

/// Construye el portal en `fb`: anillo COMPLETO de 14 obsidiana (con
/// esquinas — wiki Trivia: "the portal frame spawned on the other side
/// will have the full 14 blocks") + 6 celdas interiores de portal.
pub fn build_portal(world: &mut World, fb: FrameBox) {
    for du in 0..4 {
        for dy in 0..5 {
            let ring = dy == 0 || dy == 4 || du == 0 || du == 3;
            let (x, y, z) = fb_cell(fb, du, dy);
            let id = if ring {
                blocks::OBSIDIAN
            } else {
                blocks::NETHER_PORTAL
            };
            world.set(x, y, z, id);
        }
    }
}

/// Paso 4 (wiki): no hay posición válida en la columna -> portal
/// FORZADO en la coordenada de destino (Y clampeada), "converting any
/// blocks ... in the way", con "4 extra obsidian blocks placed on both
/// sides ... to prevent the player from falling" (Trivia: plataforma
/// 1×2×1 delante y detrás). Devuelve el [`FrameBox`] usado.
pub fn build_forced_portal(world: &mut World, tx: i32, ty: i32, tz: i32, axis: u8) -> FrameBox {
    let axis = axis.min(1);
    let top = WORLD_HEIGHT as i32 - 1;
    // Y clampeada: el interior (3 alturas) debe caber bajo el techo.
    let ty_c = ty.clamp(8, 56);
    let ay = (ty_c - 2).clamp(1, top - 5);
    // Ancla centrada en el destino (el interior 2-ancho queda en
    // {tx-1, tx} / {tz-1, tz} según el eje).
    let (ax, az) = if axis == 0 {
        ((tx - 1).clamp(0, WORLD_SIZE_X as i32 - 4), tz.clamp(0, WORLD_SIZE_Z as i32 - 1))
    } else {
        (tx.clamp(0, WORLD_SIZE_X as i32 - 1), (tz - 1).clamp(0, WORLD_SIZE_Z as i32 - 4))
    };
    let fb: FrameBox = (axis, ax, ay, az);
    // "converting any blocks (including air blocks) in the way": despeja
    // el 4×5 completo.
    for du in 0..4 {
        for dy in 0..5 {
            let (x, y, z) = fb_cell(fb, du, dy);
            world.set(x, y, z, blocks::AIR);
        }
    }
    // Espacio libre delante/detrás (simétrico al chequeo del paso 3):
    // la columna interior 2-ancho × 3 alturas a cada lado del plano,
    // para que el jugador pueda salir caminando en la dirección que
    // mire (el yaw se conserva al cruzar).
    for side in [-1i32, 1] {
        for du in 1..3 {
            for dy in 1..4 {
                let (x, y, z) = fb_cell(fb, du, dy);
                let (x, z) = if axis == 0 {
                    (x, z + side)
                } else {
                    (x + side, z)
                };
                world.set(x, y, z, blocks::AIR);
            }
        }
    }
    build_portal(world, fb);
    // 4 obsidiana extra: plataforma 1×2×1 a cada lado del ancho
    // (du = -1 y du = 4, dy = 1..2).
    for dy in 1..=2 {
        for du in [-1, 4] {
            let (x, y, z) = fb_cell(fb, du, dy);
            world.set(x, y, z, blocks::OBSIDIAN);
        }
    }
    fb
}

/// Posición del jugador al aparecer dentro de un portal: centro del
/// interior 2-ancho, pies en la celda interior inferior (sobre la fila
/// de obsidiana). El yaw/pitch NO se tocan (wiki Trivia: "the direction
/// you are facing is maintained").
pub fn player_spawn_in_portal(fb: FrameBox) -> Vec3 {
    let y = fb.2 as f32 + 1.0;
    if fb.0 == 0 {
        // Plano XY: interior en x ∈ {ax+1, ax+2} -> centro ax+2.0.
        vec3(fb.1 as f32 + 2.0, y, fb.3 as f32 + 0.5)
    } else {
        // Plano ZY: interior en z ∈ {az+1, az+2} -> centro az+2.0.
        vec3(fb.1 as f32 + 0.5, y, fb.3 as f32 + 2.0)
    }
}

/// Eje del marco del portal que el jugador está atravesando (para la
/// preferencia de orientación del paso 3: "the game prefers to create
/// the exit portal with the same facing orientation as the entry
/// portal"). Un interior 2-ancho siempre tiene un vecino de portal en
/// la dirección del ancho; si no lo hay (portal sueltos), se asume eje
/// XY.
pub fn portal_axis_at(world: &World, x: i32, y: i32, z: i32) -> u8 {
    let p = blocks::NETHER_PORTAL;
    if world.get(x - 1, y, z) == p || world.get(x + 1, y, z) == p {
        return 0; // el ancho recorre x -> plano XY.
    }
    if world.get(x, y, z - 1) == p || world.get(x, y, z + 1) == p {
        return 1; // el ancho recorre z -> plano ZY.
    }
    0
}

/// ¿La caja del jugador intersecta ALGUNA celda de portal? (wiki: "It
/// only takes one block of portal to teleport to The Nether").
pub fn player_in_portal(world: &World, p: &Player) -> bool {
    let x0 = (p.pos.x - HALF_WIDTH).floor() as i32;
    let x1 = (p.pos.x + HALF_WIDTH).floor() as i32;
    let y0 = p.pos.y.floor() as i32;
    let y1 = (p.pos.y + HEIGHT).floor() as i32;
    let z0 = (p.pos.z - HALF_WIDTH).floor() as i32;
    let z1 = (p.pos.z + HALF_WIDTH).floor() as i32;
    for z in z0..=z1 {
        for y in y0..=y1 {
            for x in x0..=x1 {
                if world.get(x, y, z) == blocks::NETHER_PORTAL {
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
    use crate::world::WORLD_SEED;

    /// Mundo de pruebas: Overworld generulado + plataforma de piedra
    /// limpia en y=PY (superficie CY=PY+1) para construir portales.
    const PY: i32 = 30;
    const CY: i32 = 31;

    fn test_world() -> World {
        let mut w = World::new(WORLD_SEED);
        // Plataforma 21..170 × 21..170 en y=PY; aire encima hasta y=50.
        for x in 21..170 {
            for z in 21..170 {
                w.set_raw(x, PY, z, blocks::STONE);
                for y in (PY + 1)..50 {
                    w.set_raw(x, y, z, blocks::AIR);
                }
                // Debajo de la plataforma: relleno sólido (nada de
                // cuevas que rompan el "suelo").
                for y in 3..PY {
                    w.set_raw(x, y, z, blocks::STONE);
                }
            }
        }
        w.relight_full();
        w
    }

    /// Construye un portal completo (14 obsidiana + 6 interior) en el
    /// plano XY z=az, ancla (ax, ay). Devuelve las 6 celdas interiores.
    fn build_test_portal(w: &mut World, ax: i32, ay: i32, az: i32) -> Vec<(i32, i32, i32)> {
        let fb: FrameBox = (0, ax, ay, az);
        build_portal(w, fb);
        (1..3)
            .flat_map(|du| (1..4).map(move |dy| fb_cell(fb, du, dy)))
            .collect()
    }

    #[test]
    fn convert_coords_is_1_to_8() {
        // Wiki paso 1: floor(X) ×/÷ 8, Y sin modificar.
        assert_eq!(convert_coords(false, 96.7, 97.3), (12, 12)); // OW->Nether ÷8
        assert_eq!(convert_coords(false, 7.9, 15.9), (0, 1)); // floor antes de dividir
        // Nether->OW ×8: floor(12.5)=12 -> 96 (el floor de la wiki manda).
        assert_eq!(convert_coords(true, 12.5, 12.5), (96, 96));
        assert_eq!(convert_coords(true, 13.0, 13.0), (104, 104));
        assert_eq!(convert_coords(true, 3.4, 20.9), (24, 160));
        // El mundo finito clampea el destino Overworld.
        let (ox, oz) = convert_coords(true, 100.0, 100.0); // 800 -> clamp
        assert!(ox <= WORLD_SIZE_X as i32 - 3 && oz <= WORLD_SIZE_Z as i32 - 3);
    }

    #[test]
    fn finds_active_portal_and_prefers_closest() {
        let mut w = test_world();
        // Portal A ancla (38, CY-1, 40) y portal B ancla (98, CY-1, 100);
        // ambos plano XY -> interior 2-ancho en x.
        build_test_portal(&mut w, 38, CY - 1, 40);
        build_test_portal(&mut w, 98, CY - 1, 100);
        // Destino (102, CY, 102) cerca de B: las celdas activas (fila
        // inferior) son x=99 y x=100; la más cercana es x=100 (d²=8 vs 13).
        let hit = find_active_portal(&w, 102, CY, 102).expect("portal cercano");
        assert_eq!(hit.0, 100);
        assert_eq!(hit.1, CY);
        // Destino cerca de A -> gana la celda activa más cercana de A.
        let hit = find_active_portal(&w, 42, CY, 42).expect("portal cercano");
        assert_eq!(hit.0, 40);
        // Fuera del radio 128 -> None (destino a 200 de ambos).
        assert!(find_active_portal(&w, 300, CY, 300).is_none());
    }

    #[test]
    fn only_bottom_portal_cells_are_active() {
        // Wiki: "An active portal is defined as a portal block that does
        // not have another portal block below it".
        let mut w = test_world();
        let inner = build_test_portal(&mut w, 60, CY - 1, 60);
        // La celda inferior (du=1, dy=1) es la activa; las de arriba
        // tienen portal debajo.
        let bottom = inner.iter().find(|c| c.1 == CY).expect("fila inferior");
        let found = find_active_portal(&w, bottom.0, bottom.1, bottom.2).expect("activo");
        assert_eq!(found.1, CY, "solo cuenta la celda sin portal debajo");
        // Destino exactamente sobre la celda SUPERIOR: la activa sigue
        // siendo la inferior (la superior se descarta).
        let top = inner.iter().find(|c| c.1 == CY + 2).expect("fila superior");
        let found = find_active_portal(&w, top.0, top.1, top.2).expect("activo");
        assert_eq!(found.1, CY);
    }

    #[test]
    fn creation_spot_on_solid_ground() {
        let w = test_world();
        // Destino (100, CY+2, 100) sobre la plataforma: debe hallar una
        // posición válida cerca, con suelo sólido y espacio libre.
        let fb = find_creation_spot(&w, 100, CY + 2, 100, 0).expect("posición válida");
        assert!(creation_valid(&w, fb));
        // El interior del marco encontrado debe estar sobre suelo sólido.
        for du in 0..4 {
            let (x, _y, z) = fb_cell(fb, du, -1);
            assert!(w.solid_at(x, _y, z), "suelo sólido bajo el marco");
        }
        // Determinismo: dos barridos idénticos -> misma posición.
        let fb2 = find_creation_spot(&w, 100, CY + 2, 100, 0).expect("repetible");
        assert_eq!(fb, fb2);
    }

    #[test]
    fn creation_spot_prefers_entry_axis_on_ties() {
        let w = test_world();
        // En plataforma abierta ambas orientaciones valen; la preferida
        // (entrada) gana a la misma distancia.
        let fb0 = find_creation_spot(&w, 100, CY + 2, 100, 0).expect("eje 0");
        let fb1 = find_creation_spot(&w, 100, CY + 2, 100, 1).expect("eje 1");
        assert_eq!(fb0.0, 0);
        assert_eq!(fb1.0, 1);
    }

    #[test]
    fn forced_portal_when_no_space() {
        // Mundo construido a mano SIN suelo válido: sello de piedra
        // (y < 16), vacío de aire puro (y 16..50) y techo de piedra
        // (y >= 50) en 30..70. Todo marco candidato de la columna
        // 33×33 centrada en (50, 50) cae dentro del vacío: el anillo
        // tiene aire pero el "suelo sólido" del paso 3 nunca lo hay.
        let mut w = World::new(WORLD_SEED);
        for x in 30..70 {
            for z in 30..70 {
                for y in 0..WORLD_HEIGHT as i32 {
                    let b = if y < 16 || y >= 50 {
                        blocks::STONE
                    } else {
                        blocks::AIR
                    };
                    w.set_raw(x, y, z, b);
                }
            }
        }
        // Sin suelo sólido bajo ninguna posición -> paso 3 falla.
        assert!(find_creation_spot(&w, 50, 30, 50, 0).is_none());
        // El paso 4 lo fuerza en la coordenada de destino (Y clampeada)
        // con las obsidiana laterales.
        let fb = build_forced_portal(&mut w, 50, 5, 50, 0);
        assert!(fb.2 >= 1, "Y clampeada");
        for du in 0..4 {
            for dy in 0..5 {
                let (x, y, z) = fb_cell(fb, du, dy);
                let ring = dy == 0 || dy == 4 || du == 0 || du == 3;
                let want = if ring {
                    blocks::OBSIDIAN
                } else {
                    blocks::NETHER_PORTAL
                };
                assert_eq!(w.get(x, y, z), want, "marco forzado en ({},{},{})", x, y, z);
            }
        }
        // "4 extra obsidian blocks placed on both sides": du=-1 y du=4,
        // dy=1..2.
        for dy in 1..=2 {
            for du in [-1, 4] {
                let (x, y, z) = fb_cell(fb, du, dy);
                assert_eq!(w.get(x, y, z), blocks::OBSIDIAN, "plataforma lateral");
            }
        }
    }

    #[test]
    fn creation_spot_requires_front_back_clearance() {
        // Mundo sellado: piedra en 30..70 (y 0..40) salvo una ranura
        // de AIRE en el plano z=50 (y 20..24, x 40..60). El marco 4×5
        // solo cabe con ay=20 (anillo+interior AIR y suelo sólido en
        // y=19), pero delante/detrás (z=49/51) hay piedra: el paso 3
        // debe FALLAR — el jugador no podría salir del portal.
        let mut w = World::new(WORLD_SEED);
        for x in 30..70 {
            for z in 30..70 {
                for y in 0..40 {
                    w.set_raw(x, y, z, blocks::STONE);
                }
            }
        }
        for x in 40..60 {
            for y in 20..25 {
                w.set_raw(x, y, 50, blocks::AIR);
            }
        }
        assert!(find_creation_spot(&w, 50, 22, 50, 0).is_none());
        // Con la columna interior ALSO abierta delante/detrás, el
        // mismo marco es válido y se halla (ay=20 es la única altura
        // que cabe en la ranura).
        for x in 48..53 {
            for y in 20..25 {
                for z in [49, 50, 51] {
                    w.set_raw(x, y, z, blocks::AIR);
                }
            }
        }
        let fb = find_creation_spot(&w, 50, 22, 50, 0).expect("con espacio");
        assert_eq!(fb.2, 20, "ay=20 es la única altura que cabe");
    }

    #[test]
    fn forced_portal_carves_front_back_clearance() {
        // El portal forzado (paso 4) también deja libre la columna
        // interior delante/detrás del plano: el jugador debe poder
        // salir caminando en la dirección que mire.
        let mut w = World::new(WORLD_SEED);
        for x in 40..60 {
            for z in 40..60 {
                for y in 0..WORLD_HEIGHT as i32 {
                    w.set_raw(x, y, z, blocks::STONE);
                }
            }
        }
        let fb = build_forced_portal(&mut w, 50, 30, 50, 0);
        for side in [-1i32, 1] {
            for du in 1..3 {
                for dy in 1..4 {
                    let (x, y, z) = fb_cell(fb, du, dy);
                    let (x, z) = (x, z + side);
                    assert_eq!(w.get(x, y, z), blocks::AIR,
                               "espacio libre en ({},{},{})", x, y, z);
                }
            }
        }
    }

    #[test]
    fn spawn_position_stands_on_frame_floor() {
        let mut w = test_world();
        let fb: FrameBox = (0, 80, CY - 1, 80);
        build_portal(&mut w, fb);
        let pos = player_spawn_in_portal(fb);
        // Pies en la celda interior inferior, centro del ancho.
        assert!((pos.x - 82.0).abs() < 1e-3);
        assert!((pos.y - CY as f32).abs() < 1e-3);
        assert!((pos.z - 80.5).abs() < 1e-3);
        // La celda de los pies es portal y la de debajo obsidiana.
        let cell = (pos.x.floor() as i32, pos.y.floor() as i32, pos.z.floor() as i32);
        assert_eq!(w.get(cell.0, cell.1, cell.2), blocks::NETHER_PORTAL);
        assert_eq!(w.get(cell.0, cell.1 - 1, cell.2), blocks::OBSIDIAN);
        // El jugador colocado ahí intersecta el portal.
        let p = Player::new(pos);
        assert!(player_in_portal(&w, &p));
    }

    #[test]
    fn axis_detection_xy_and_zy() {
        let mut w = test_world();
        // Plano XY (ancho en x): el interior tiene vecino en x.
        build_test_portal(&mut w, 80, CY - 1, 80);
        let (x, y, z) = fb_cell((0, 80, CY - 1, 80), 1, 1);
        assert_eq!(portal_axis_at(&w, x, y, z), 0);
        // Plano ZY (ancho en z): vecino en z.
        let fb: FrameBox = (1, 120, CY - 1, 120);
        build_portal(&mut w, fb);
        let (x, y, z) = fb_cell(fb, 1, 1);
        assert_eq!(portal_axis_at(&w, x, y, z), 1);
    }

    #[test]
    fn player_outside_portal_does_not_charge() {
        let mut w = test_world();
        build_test_portal(&mut w, 80, CY - 1, 80);
        // Lejos del portal: no intersecta.
        let p = Player::new(vec3(10.5, 40.0, 10.5));
        assert!(!player_in_portal(&w, &p));
        // Dentro (pies en la celda interior inferior): sí.
        let q = Player::new(vec3(81.5, CY as f32, 80.5));
        assert!(player_in_portal(&w, &q));
    }
}