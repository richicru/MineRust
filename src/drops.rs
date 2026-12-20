//! Drops como entidades-objeto (Fase 4 del roadmap; wiki Item (entity) y
//! Drops). Al romper un bloque en supervivencia suelta una entidad física
//! con tamaño 0.25 bloques (hitbox de la wiki) que:
//!
//! - cae con gravedad y aterriza sobre el suelo,
//! - flota con un balanceo visual (lo aplica el renderizador),
//! - YACE donde cayó (el vanilla 1.0 NO tiene atracción hacia el
//!   jugador) y se recoge al tocarlo o desde una celda adyacente
//!   (17-dic-2026, pedido del usuario: «los drops deben poder cogerse
//!   desde el cuadro de al lado»),
//! - desaparece a los 5 minutos (wiki Item (entity): "despawns after 5 min").
//!
//! La física es pura y testeable sin OpenGL.

use macroquad::math::{vec3, Vec3};

use crate::inventory::{Inventory, Slot};
use crate::player::Player;
use crate::world::World;

/// Gravedad de los drops (bloques/s²). Más suave que la del jugador para
/// que el vuelo planeado se vea natural.
pub const GRAVITY: f32 = 20.0;
/// Vida máxima del drop en segundos (wiki Item (entity): 5 minutos).
pub const MAX_AGE: f32 = 300.0;
/// Máximo de drops simultáneos (los más antiguos se eliminan primero).
pub const MAX_DROPS: usize = 256;
/// Tamaño de la caja del drop (wiki Item (entity): 0.25 bloques).
pub const DROP_SIZE: f32 = 0.25;
/// Mitad del tamaño (la posición del drop es el CENTRO de su caja).
pub const DROP_HALF: f32 = DROP_SIZE / 2.0;
/// Margen vertical (bloques) para recoger desde una celda adyacente:
/// permite coger el drop de la celda de al lado aunque esté un bloque
/// más abajo (p. ej. el hueco del bloque que acabas de romper a tu lado),
/// sin atraer drops de agujeros más profundos ni de pisos superiores.
pub const PICKUP_VERTICAL_MARGIN: f32 = 1.0;

/// Un drop de ítems en el mundo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemDrop {
    /// Centro de la caja 0.25 (en bloques del mundo).
    pub pos: Vec3,
    pub vel: Vec3,
    /// ID de ítem (bloque o ítem no-bloque; ver `items.rs`).
    pub item: u16,
    pub count: u8,
    /// Durabilidad restante si es herramienta (Fase 6; wiki: los ítems
    /// tirados al suelo conservan su durabilidad). 0 en no-herramientas.
    pub dur: u16,
    /// Paquete de encantamientos (Fase 15A; wiki Enchanting: los ítems
    /// tirados conservan sus encantamientos). 0 = sin encantar.
    pub ench: u64,
    /// Edad en segundos (para el balanceo y el despawn a los 5 min).
    pub age: f32,
    /// Fase 13C (wiki The Nether — "a second map"): la dimensión donde
    /// nació el drop ([`crate::world::Dim`]). Los drops de la OTRA
    /// dimensión se congelan (no se simulan ni se recogen) hasta que el
    /// jugador vuelva. Se persiste (save.rs v13: 0/1/2); los legacy
    /// migran con Overworld.
    pub dim: crate::world::Dim,
    /// Retardo de recogida en segundos (0 = inmediato). Los objetos que
    /// suelta el jugador al morir usan un retardo para que no se recojan
    /// al instante si reaparece en el mismo punto. Transitorio: no se
    /// persiste (los guardados cargan 0).
    pub pickup_delay: f32,
    /// Identificador del drop en el servidor multijugador (0 = local).
    pub net_id: u32,
}

/// Gestor de drops del mundo.
#[derive(Clone, Debug, Default)]
pub struct DropManager {
    pub drops: Vec<ItemDrop>,
    /// Fase 13C: dimensión ACTUAL del jugador (la etiqueta que reciben los
    /// drops nuevos). Lo sincroniza main.rs al cambiar de dimensión, al
    /// cargar y al crear un mundo.
    pub dim: crate::world::Dim,
    /// Multijugador: los `spawn*` no se añaden localmente, sino a la cola
    /// `net_spawn_outbox` para que el servidor los valide/difunda.
    pub net_authoritative: bool,
    /// Altas locales pendientes de enviar al servidor.
    pub net_spawn_outbox: Vec<ItemDrop>,
    /// Recogidas locales de drops del servidor: (net_id, unidades restantes).
    pub net_picked: Vec<(u32, u8)>,
}

impl DropManager {
    pub fn new() -> DropManager {
        DropManager {
            drops: Vec::new(),
            dim: crate::world::Dim::Overworld,
            net_authoritative: false,
            net_spawn_outbox: Vec::new(),
            net_picked: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.drops.len()
    }

    pub fn is_empty(&self) -> bool {
        self.drops.is_empty()
    }

    pub fn clear(&mut self) {
        self.drops.clear();
    }

    /// Añade (o actualiza si ya existe `net_id`) un drop recibido del
    /// servidor en modo multijugador.
    pub fn insert_net_drop(&mut self, d: ItemDrop) {
        if d.item == 0 || d.count == 0 {
            return;
        }
        if d.net_id != 0 {
            if let Some(slot) = self.drops.iter_mut().find(|x| x.net_id == d.net_id) {
                // Actualización de un drop ya replicado (p.ej. recogida
                // parcial): conserva la física visual local (pos/vel/edad)
                // para no teletransportarlo a la posición inicial del
                // servidor; el servidor sigue siendo dueño de cantidad y vida.
                slot.item = d.item;
                slot.count = d.count;
                slot.dur = d.dur;
                slot.ench = d.ench;
                slot.pickup_delay = d.pickup_delay;
                return;
            }
        }
        self.drops.push(d);
        if self.drops.len() > MAX_DROPS {
            let excess = self.drops.len() - MAX_DROPS;
            self.drops.drain(0..excess);
        }
    }

    pub fn remove_net_drop(&mut self, id: u32) {
        if id != 0 {
            self.drops.retain(|d| d.net_id != id);
        }
    }

    pub fn take_net_spawn_outbox(&mut self) -> Vec<ItemDrop> {
        std::mem::take(&mut self.net_spawn_outbox)
    }

    pub fn take_net_picked(&mut self) -> Vec<(u32, u8)> {
        std::mem::take(&mut self.net_picked)
    }

    /// Suelta un drop en `pos` (centro). Si se supera MAX_DROPS se eliminan
    /// los más antiguos (los del principio del vector). Las herramientas se
    /// sueltan con durabilidad máxima (para conservar la existente usa
    /// `spawn_with_dur`).
    pub fn spawn(&mut self, pos: Vec3, item: u16, count: u8) {
        self.spawn_with_dur(pos, item, count, crate::items::max_durability(item));
    }

    /// Como `spawn` pero conservando la durabilidad `dur` de la herramienta
    /// (Fase 6: soltar y recoger una herramienta desgastada no la repara).
    pub fn spawn_with_dur(&mut self, pos: Vec3, item: u16, count: u8, dur: u16) {
        self.spawn_full(pos, item, count, dur, 0);
    }

    /// Como `spawn_with_dur` pero además conserva el paquete de
    /// encantamientos `ench` (Fase 15A: los ítems encantados tirados al
    /// suelo mantienen sus encantamientos y su brillo).
    pub fn spawn_full(&mut self, pos: Vec3, item: u16, count: u8, dur: u16, ench: u64) {
        self.spawn_full_delayed(pos, item, count, dur, ench, 0.0);
    }

    /// Como [`spawn_full`] pero con retardo de recogida (`pickup_delay`
    /// segundos): se usa para los objetos soltados al morir el jugador.
    pub fn spawn_full_delayed(
        &mut self,
        pos: Vec3,
        item: u16,
        count: u8,
        dur: u16,
        ench: u64,
        pickup_delay: f32,
    ) {
        if item == 0 || count == 0 {
            return;
        }
        let drop = ItemDrop {
            pos,
            vel: vec3(0.0, 1.5, 0.0), // pequeño impulso hacia arriba al soltarse
            item,
            count,
            dur,
            ench,
            age: 0.0,
            dim: self.dim,
            pickup_delay: pickup_delay.max(0.0),
            net_id: 0,
        };
        if self.net_authoritative {
            self.net_spawn_outbox.push(drop);
            return;
        }
        self.drops.push(drop);
        if self.drops.len() > MAX_DROPS {
            let excess = self.drops.len() - MAX_DROPS;
            self.drops.drain(0..excess);
        }
    }

    /// Física + recogida por contacto de todos los drops. `dt` va clampado
    /// por el llamador. Los drops recogidos se añaden al inventario; si no
    /// caben del todo, el drop conserva el sobrante.
    /// Devuelve los IDs de ítems RECOGIDOS (aunque quepan solo en
    /// parte — el contacto cuenta): los consume el disparador de logros
    /// de main.rs (Fase 17D; ROADMAP 17D §2 — Getting Wood, Cow Tipper,
    /// DIAMONDS!, Into Fire).
    pub fn update(
        &mut self,
        world: &World,
        player: &Player,
        inv: &mut Inventory,
        dt: f32,
    ) -> Vec<u16> {
        let mut picked: Vec<u16> = Vec::new();
        let mut i = 0usize;
        while i < self.drops.len() {
            let mut d = self.drops[i];
            // Fase 13C (wiki The Nether — "a second map"): los drops de la
            // OTRA dimensión se congelan — ni envejecen, ni caen, ni se
            // recogen hasta que el jugador vuelve.
            if d.dim != self.dim {
                i += 1;
                continue;
            }
            d.age += dt;
            if d.pickup_delay > 0.0 {
                d.pickup_delay = (d.pickup_delay - dt).max(0.0);
            }

            // Despawn a los 5 minutos (wiki Item (entity)).
            if d.age > MAX_AGE {
                self.drops.remove(i);
                continue;
            }
            // Fuera del mundo (abismo): se elimina.
            if d.pos.y < -8.0 {
                self.drops.remove(i);
                continue;
            }

            // Fase 22A (wiki Cactus_2011: «Cacti will destroy any items
            // that come into contact with them, including harvested
            // cacti blocks»): el drop cuya CELDA (posición truncada)
            // contiene un CACTUS se DESTRUYE — antes que la recogida
            // (el jugador no alcanza a través del cactus). El botín de
            // mobs que mueren junto a un cactus puede perderse así
            // (la wiki lo confirma: «many of their dropped items will
            // be destroyed»).
            let dcell = (
                d.pos.x.floor() as i32,
                d.pos.y.floor() as i32,
                d.pos.z.floor() as i32,
            );
            if world.get(dcell.0, dcell.1, dcell.2) == crate::blocks::CACTUS {
                self.drops.remove(i);
                continue;
            }

            // Recogida por contacto (vanilla 1.0: el ítem NO vuela hacia el
            // jugador —yace donde cayó—; se recoge cuando la caja del
            // jugador toca la caja del ítem).
            if d.pickup_delay <= 0.0 && Self::touches_player(d.pos, player) {
                // Recogida: añadir al inventario conservando la
                // durabilidad de las herramientas (Fase 6) y sus
                // encantamientos (Fase 15A).
                let left = inv.add_slot(crate::inventory::Slot {
                    item: d.item,
                    count: d.count,
                    dur: d.dur,
                    ench: d.ench,
                });
                let moved = left < d.count;
                if moved {
                    // Fase 17D: el contacto cuenta como recogida para los
                    // logros (aunque el inventario solo trague una parte).
                    // Solo si de verdad se transfirió algo: con el
                    // inventario lleno NO se reclama recogida (antes se
                    // repetía el sonido de pickup cada frame sin fin).
                    picked.push(d.item);
                    if d.net_id != 0 {
                        self.net_picked.push((d.net_id, left));
                    }
                }
                if left == 0 {
                    self.drops.remove(i);
                    continue;
                }
                if moved {
                    d.count = left;
                    self.drops[i] = d;
                    i += 1;
                    continue;
                }
                // Nada cupo: el drop sigue en el suelo y conserva su
                // física normal (sin sonido ni acción de red).
            }

            // Física: gravedad + colisión sencilla con el terreno.
            d.vel.y -= GRAVITY * dt;
            let new_y = d.pos.y + d.vel.y * dt;
            if d.vel.y < 0.0 {
                let foot = new_y - DROP_HALF;
                let cell = foot.floor() as i32;
                if world.solid_at(d.pos.x as i32, cell, d.pos.z as i32) {
                    // Aterriza sobre la cara superior de la celda sólida.
                    d.pos.y = cell as f32 + 1.0 + DROP_HALF;
                    d.vel.y = 0.0;
                } else {
                    d.pos.y = new_y;
                }
            } else {
                d.pos.y = new_y;
            }
            // Colisión horizontal: si la celda destino es sólida, se revierte.
            let cell = macroquad::math::IVec3::new(
                d.pos.x.floor() as i32,
                d.pos.y.floor() as i32,
                d.pos.z.floor() as i32,
            );
            if world.solid_at(cell.x, cell.y, cell.z) {
                // Rebote suave hacia arriba para no clavarse.
                d.vel.y = d.vel.y.max(0.0);
            }
            self.drops[i] = d;
            i += 1;
        }
        picked
    }

    /// ¿Se puede recoger el drop (centro `drop_pos`, tamaño 0.25) desde la
    /// posición del jugador (`player.pos` = pies, caja 0.6×1.8)?
    ///
    /// 17-dic-2026 (pedido del usuario: «los drops deben poder cogerse
    /// desde el cuadro de al lado»): basta con que el drop esté en la
    /// MISMA celda del jugador o en una de las 8 adyacentes (radio 3×3 en
    /// horizontal) y a una altura que solape con la caja del jugador
    /// (+[`PICKUP_VERTICAL_MARGIN`]). No hay atracción: el drop no se
    /// mueve; el jugador simplemente lo absorbe desde su celda o la de al
    /// lado.
    #[inline]
    fn touches_player(drop_pos: Vec3, player: &Player) -> bool {
        let vert = drop_pos.y + DROP_HALF
            > player.pos.y - PICKUP_VERTICAL_MARGIN
            && drop_pos.y - DROP_HALF
                < player.pos.y + crate::player::HEIGHT + PICKUP_VERTICAL_MARGIN;
        if !vert {
            return false;
        }
        let pcx = player.pos.x.floor() as i32;
        let pcz = player.pos.z.floor() as i32;
        let dcx = drop_pos.x.floor() as i32;
        let dcz = drop_pos.z.floor() as i32;
        (dcx - pcx).abs() <= 1 && (dcz - pcz).abs() <= 1
    }
}

/// Posición de spawn de un drop al romper el bloque (bx,by,bz): centro de
/// la celda, ligeramente por encima.
#[inline]
pub fn spawn_pos(bx: i32, by: i32, bz: i32) -> Vec3 {
    vec3(bx as f32 + 0.5, by as f32 + 0.5, bz as f32 + 0.5)
}

/// Retardo (segundos) antes de poder recoger los objetos soltados al morir.
pub const DEATH_DROP_PICKUP_DELAY: f32 = 2.0;

/// Suelta TODO el inventario (ranuras, cursor, armadura equipada y rejilla
/// de crafteo) como drops alrededor de `pos` en la dimensión `dim`, con
/// retardo de recogida, y deja esas estructuras vacías. Devuelve cuántas
/// pilas soltó. Compartido por la muerte del jugador (main.rs) y el comando
/// IA `respawn` (ai.rs).
pub fn spawn_death_slot(
    drops: &mut DropManager,
    slot: Slot,
    index: usize,
    pos: Vec3,
) -> bool {
    if slot.is_empty() {
        return false;
    }
    let ang = index as f32 * 2.3999632; // ángulo áureo: reparto determinista
    let r = 0.18 + 0.10 * (index % 4) as f32;
    let p = vec3(
        pos.x + ang.cos() * r,
        pos.y + 0.75 + 0.04 * (index % 5) as f32,
        pos.z + ang.sin() * r,
    );
    drops.spawn_full_delayed(
        p,
        slot.item,
        slot.count,
        slot.dur,
        slot.ench,
        DEATH_DROP_PICKUP_DELAY,
    );
    true
}

pub fn scatter_death_drops(
    drops: &mut DropManager,
    inventory: &mut Inventory,
    craft_grid: &mut [Slot; 9],
    armor: &mut [Slot; crate::items::ARMOR_PIECES],
    pos: Vec3,
    dim: crate::world::Dim,
) -> usize {
    drops.dim = dim;
    let mut pending: Vec<Slot> = Vec::new();
    for s in inventory.slots.iter() {
        if !s.is_empty() {
            pending.push(*s);
        }
    }
    if !inventory.cursor.is_empty() {
        pending.push(inventory.cursor);
    }
    for s in armor.iter() {
        if !s.is_empty() && crate::items::is_armor(s.item) {
            pending.push(*s);
        }
    }
    for s in craft_grid.iter() {
        if !s.is_empty() {
            pending.push(*s);
        }
    }
    *inventory = Inventory::new();
    for s in armor.iter_mut() {
        *s = Slot::EMPTY;
    }
    for s in craft_grid.iter_mut() {
        *s = Slot::EMPTY;
    }
    let mut count = 0usize;
    for slot in pending {
        if spawn_death_slot(drops, slot, count, pos) {
            count += 1;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks;
    use crate::inventory::Slot;
    use crate::player::GameMode;

    /// Mundo de prueba: suelo de piedra en y=20 y columna despejada sobre
    /// (4,4) para que los drops caigan limpios.
    fn test_world() -> World {
        let mut w = World::new(1234);
        for x in 0..16 {
            for z in 0..16 {
                w.set(x, 20, z, blocks::STONE);
            }
        }
        // Despeja el terreno generado sobre la zona de prueba.
        for y in 21..crate::world::WORLD_HEIGHT as i32 {
            for x in 3..7 {
                for z in 3..7 {
                    w.set(x, y, z, blocks::AIR);
                }
            }
        }
        w
    }

    fn player_at(x: f32, y: f32, z: f32) -> Player {
        let mut p = Player::new(vec3(x, y, z));
        p.pos = vec3(x, y, z);
        p.set_mode(GameMode::Survival);
        p
    }

    #[test]
    fn drop_falls_and_lands_on_ground() {
        let w = test_world();
        let p = player_at(100.0, 100.0, 100.0); // lejos: sin contacto
        let mut inv = Inventory::new();
        let mut dm = DropManager::new();
        dm.spawn(vec3(4.5, 30.0, 4.5), blocks::DIRT as u16, 1);
        assert_eq!(dm.len(), 1);
        // 5 segundos de caída libre: debería aterrizar sobre y=21.125.
        for _ in 0..300 {
            dm.update(&w, &p, &mut inv, 1.0 / 60.0);
        }
        assert_eq!(dm.len(), 1, "el drop sigue ahí (nadie lo recoge)");
        let d = dm.drops[0];
        assert!(
            (d.pos.y - (21.0 + DROP_HALF)).abs() < 0.01,
            "debería aterrizar en y={:.3}: {:?}",
            21.0 + DROP_HALF,
            d.pos
        );
        assert_eq!(d.vel.y, 0.0);
    }

    #[test]
    fn drop_is_not_attracted_and_stays_where_it_lands() {
        let w = test_world();
        let p = player_at(4.5, 21.0, 4.5);
        let mut inv = Inventory::new();
        let mut dm = DropManager::new();
        // Drop a 1.5 bloques: el vanilla 1.0 NO tiene atracción — el ítem
        // yace donde cayó y el jugador (que no se mueve) no lo toca.
        dm.spawn(vec3(6.0, 21.5, 4.5), blocks::COBBLESTONE as u16, 3);
        for _ in 0..120 {
            dm.update(&w, &p, &mut inv, 1.0 / 60.0);
        }
        assert_eq!(dm.len(), 1, "el drop NO se recoge sin contacto");
        let d = dm.drops[0];
        assert!(
            (d.pos.x - 6.0).abs() < 0.01 && (d.pos.z - 4.5).abs() < 0.01,
            "el drop NO se mueve hacia el jugador (sin atracción): {:?}",
            d.pos
        );
        assert_eq!(inv.count_of(blocks::COBBLESTONE as u16), 0);
    }

    #[test]
    fn drop_is_picked_up_on_contact() {
        let w = test_world();
        let p = player_at(4.5, 21.0, 4.5);
        let mut inv = Inventory::new();
        let mut dm = DropManager::new();
        // Drop a 0.2 bloques: la caja del jugador (0.6) toca la del drop
        // (0.25) -> recogida por contacto (vanilla 1.0).
        dm.spawn(vec3(4.7, 21.3, 4.5), blocks::COBBLESTONE as u16, 3);
        for _ in 0..30 {
            dm.update(&w, &p, &mut inv, 1.0 / 60.0);
        }
        assert!(dm.is_empty(), "el drop se recoge al tocarlo");
        assert_eq!(inv.count_of(blocks::COBBLESTONE as u16), 3);
    }

    #[test]
    fn pickup_respects_inventory_space() {
        let w = test_world();
        let p = player_at(4.5, 21.0, 4.5);
        let mut inv = Inventory::new();
        // Llenar todo el inventario con otro ítem salvo... no: llenarlo TODO
        // con stone deja huecos; llenamos todo con dirt para probar el sobrante.
        for s in inv.slots.iter_mut() {
            *s = Slot {
                item: blocks::DIRT as u16,
                count: 64,
                dur: 0,
            ench: 0,
            };
        }
        let mut dm = DropManager::new();
        // Drop EN CONTACTO con el jugador (dx=0.2 < 0.425): la recogida se
        // intenta, pero el inventario está lleno de dirt y las pilas ya no
        // aceptan nada -> el drop conserva las 100.
        dm.spawn(vec3(4.7, 21.5, 4.5), blocks::DIRT as u16, 100);
        for _ in 0..120 {
            dm.update(&w, &p, &mut inv, 1.0 / 60.0);
        }
        // El inventario está lleno de dirt: caben 0... pero add fusiona con
        // las pilas llenas -> no cabe nada -> el drop conserva las 100.
        assert_eq!(dm.len(), 1);
        assert_eq!(dm.drops[0].count, 100);
        assert_eq!(inv.count_of(blocks::DIRT as u16), 36 * 64);
    }

    #[test]
    fn full_inventory_does_not_repeat_pickup_claims() {
        let w = test_world();
        let p = player_at(4.5, 21.0, 4.5);
        let mut inv = Inventory::new();
        for s in inv.slots.iter_mut() {
            *s = Slot {
                item: blocks::DIRT as u16,
                count: 64,
                dur: 0,
                ench: 0,
            };
        }
        let mut dm = DropManager::new();
        dm.insert_net_drop(ItemDrop {
            pos: vec3(4.7, 21.5, 4.5),
            vel: Vec3::ZERO,
            item: blocks::DIRT as u16,
            count: 10,
            dur: 0,
            ench: 0,
            age: 0.0,
            dim: crate::world::Dim::Overworld,
            pickup_delay: 0.0,
            net_id: 77,
        });
        // Inventario lleno: no se recoge nada, no se reclama pickup (que
        // dispararía el sonido en bucle) y no se envía recogida al servidor.
        for _ in 0..10 {
            let got = dm.update(&w, &p, &mut inv, 1.0 / 60.0);
            assert!(got.is_empty(), "inventario lleno no debe sonar pickup");
        }
        assert_eq!(dm.len(), 1);
        assert_eq!(dm.drops[0].count, 10);
        assert!(dm.net_picked.is_empty());

        // Recogida parcial real: solo se reclama lo transferido, y tras
        // llenarse la última pila deja de reclamar/sonar.
        let mut inv = Inventory::new();
        for s in inv.slots.iter_mut() {
            *s = Slot {
                item: blocks::STONE as u16,
                count: 64,
                dur: 0,
                ench: 0,
            };
        }
        inv.slots[0] = Slot {
            item: blocks::DIRT as u16,
            count: 60,
            dur: 0,
            ench: 0,
        };
        let got = dm.update(&w, &p, &mut inv, 1.0 / 60.0);
        assert_eq!(got, vec![blocks::DIRT as u16]);
        assert_eq!(dm.drops[0].count, 6);
        assert_eq!(dm.net_picked, vec![(77, 6)]);
        dm.net_picked.clear();
        let got2 = dm.update(&w, &p, &mut inv, 1.0 / 60.0);
        assert!(got2.is_empty(), "pila llena: sin sonido repetido");
        assert!(dm.net_picked.is_empty());
        assert_eq!(dm.drops[0].count, 6);
    }

    #[test]
    fn drop_despawns_after_five_minutes() {
        let w = test_world();
        let p = player_at(100.0, 100.0, 100.0);
        let mut inv = Inventory::new();
        let mut dm = DropManager::new();
        dm.spawn(vec3(4.5, 30.0, 4.5), blocks::SAND as u16, 1);
        // Simular 299 s en pasos gruesos (la edad suma dt tal cual).
        dm.update(&w, &p, &mut inv, 299.0);
        assert_eq!(dm.len(), 1, "a los 299 s sigue vivo");
        dm.update(&w, &p, &mut inv, 2.0);
        assert!(dm.is_empty(), "a los 301 s despawnea (wiki: 5 min)");
    }

    #[test]
    fn spawn_caps_at_max_drops_dropping_oldest() {
        let mut dm = DropManager::new();
        for i in 0..(MAX_DROPS + 50) {
            dm.spawn(vec3(4.5, 40.0 + i as f32 * 0.5, 4.5), blocks::STONE as u16, 1);
        }
        assert_eq!(dm.len(), MAX_DROPS);
        // Los más antiguos (STONE con y bajos) se eliminaron.
        assert!(dm.drops.iter().all(|d| d.pos.y > 40.0));
    }

    #[test]
    fn spawn_ignores_invalid_items() {
        let mut dm = DropManager::new();
        dm.spawn(vec3(0.0, 0.0, 0.0), 0, 1); // ítem inválido
        dm.spawn(vec3(0.0, 0.0, 0.0), blocks::STONE as u16, 0); // cantidad 0
        assert!(dm.is_empty());
    }

    #[test]
    fn death_drop_scatters_all_inventory_armor_and_cursor() {
        let mut drops = DropManager::new();
        let mut inv = Inventory::new();
        inv.slots[0] = Slot::of(crate::blocks::DIRT as u16, 7);
        inv.slots[10] = Slot { item: crate::items::DIAMOND_PICKAXE, count: 1, dur: 90, ench: 0x55 };
        inv.cursor = Slot::of(crate::items::COAL, 3);
        let mut grid = [Slot::EMPTY; 9];
        grid[2] = Slot::of(crate::blocks::STONE as u16, 4);
        let mut armor = [Slot::EMPTY; crate::items::ARMOR_PIECES];
        armor[1] = Slot::of(crate::items::IRON_CHESTPLATE, 1);
        let n = scatter_death_drops(
            &mut drops,
            &mut inv,
            &mut grid,
            &mut armor,
            vec3(5.5, 20.0, 5.5),
            crate::world::Dim::Nether,
        );
        assert_eq!(n, 5, "dirt + pico + cursor + rejilla + armadura");
        assert!(inv.is_empty(), "inventario vacío tras morir");
        assert!(armor.iter().all(|s| s.is_empty()));
        assert!(grid.iter().all(|s| s.is_empty()));
        assert_eq!(drops.dim, crate::world::Dim::Nether);
        assert_eq!(drops.len(), 5);
        assert!(drops.drops.iter().all(|d| d.pickup_delay == DEATH_DROP_PICKUP_DELAY));
        assert!(drops
            .drops
            .iter()
            .any(|d| d.item == crate::items::DIAMOND_PICKAXE && d.dur == 90 && d.ench == 0x55));
        assert!(drops
            .drops
            .iter()
            .any(|d| d.item == crate::items::IRON_CHESTPLATE));
        // Los objetos caen cerca de la posición de la muerte y con retardo.
        assert!(drops
            .drops
            .iter()
            .all(|d| (d.pos.x - 5.5).abs() < 1.0 && (d.pos.z - 5.5).abs() < 1.0));
    }

    #[test]
    fn delayed_drop_is_not_picked_up_until_delay_expires() {
        let w = test_world();
        let p = player_at(4.5, 20.0, 4.5);
        let mut dm = DropManager::new();
        let mut inv = Inventory::new();
        dm.spawn_full_delayed(vec3(4.5, 20.0, 4.5), crate::items::COAL, 2, 0, 0, 1.0);
        assert_eq!(dm.drops[0].pickup_delay, 1.0);
        // Primeros 0.5 s: sigue en el suelo, no se recoge.
        for _ in 0..5 {
            dm.update(&w, &p, &mut inv, 0.1);
        }
        assert_eq!(dm.len(), 1, "con retardo no se recoge");
        assert_eq!(inv.count_of(crate::items::COAL), 0);
        // Al superar el retardo se recoge.
        for _ in 0..8 {
            dm.update(&w, &p, &mut inv, 0.1);
        }
        assert!(dm.is_empty(), "al expirar el retardo se recoge");
        assert_eq!(inv.count_of(crate::items::COAL), 2);
    }

    #[test]
    fn tool_drops_keep_durability() {
        let w = test_world();
        let p = player_at(4.5, 21.0, 4.5);
        let mut inv = Inventory::new();
        let mut dm = DropManager::new();
        // Herramienta desgastada (Fase 6): al recogerla conserva su dur.
        // En contacto con la caja del jugador (vanilla 1.0: sin
        // atracción, recogida al tocar).
        dm.spawn_with_dur(vec3(4.7, 21.5, 4.5), crate::items::WOODEN_PICKAXE, 1, 30);
        assert_eq!(dm.drops[0].dur, 30);
        for _ in 0..120 {
            dm.update(&w, &p, &mut inv, 1.0 / 60.0);
        }
        assert!(dm.is_empty());
        assert_eq!(inv.get(0).item, crate::items::WOODEN_PICKAXE);
        assert_eq!(inv.get(0).dur, 30, "la durabilidad se conserva al recoger");
        // spawn() normal: herramienta nueva con durabilidad máxima.
        let mut dm = DropManager::new();
        dm.spawn(vec3(4.5, 21.5, 4.5), crate::items::STONE_AXE, 1);
        assert_eq!(dm.drops[0].dur, 131);
        // Ítems normales: dur 0.
        dm.spawn(vec3(4.5, 21.5, 4.5), blocks::DIRT as u16, 1);
        assert_eq!(dm.drops[1].dur, 0);
    }

    /// Fase 22A (ROADMAP 22A §3.3; wiki Cactus_2011: «Cacti will
    /// destroy any items that come into contact with them, including
    /// harvested cacti blocks»): el drop cuya CELDA contiene un
    /// CACTUS se DESTRUYE (antes que la recogida); el de la celda
    /// vecina sobrevive.
    #[test]
    fn fase22a_cactus_destruye_items() {
        let mut w = test_world(); // suelo de piedra y=20, columna despejada x3..7 z3..7
        w.set(4, 20, 4, blocks::SAND);
        w.set(4, 21, 4, blocks::CACTUS);
        assert_eq!(
            w.get(4, 21, 4),
            blocks::CACTUS,
            "cactus válido sobre SAND"
        );
        let mut dm = DropManager::new();
        // Uno DENTRO de la celda del cactus y uno en la celda de aire
        // contigua.
        dm.spawn(vec3(4.5, 21.5, 4.5), blocks::DIRT as u16, 1);
        dm.spawn(vec3(5.5, 21.5, 4.5), blocks::DIRT as u16, 1);
        let p = player_at(10.0, 21.0, 10.0); // lejos: no recoge nada
        let mut inv = crate::inventory::Inventory::new();
        let _picked = dm.update(&w, &p, &mut inv, 1.0 / 60.0);
        assert_eq!(dm.drops.len(), 1, "el drop DENTRO del cactus se destruye");
        assert!(
            (dm.drops[0].pos.x - 5.5).abs() < 0.5,
            "el de la celda contigua sobrevive"
        );
    }

    /// 17-dic-2026 (pedido del usuario): los drops se recogen desde la
    /// celda de al lado (3×3 horizontal) sin moverse del sitio; dos celdas
    /// de distancia siguen sin recogerse.
    #[test]
    fn drops_are_picked_from_adjacent_cell() {
        let w = test_world();
        let p = player_at(4.5, 21.0, 4.5); // celda (4, 4)
        let mut inv = Inventory::new();
        let mut dm = DropManager::new();
        // Celda adyacente en +X: centro (5.5, 21.125, 4.5) — a 1.0 bloque.
        dm.spawn(vec3(5.5, 21.5, 4.5), blocks::DIRT as u16, 2);
        for _ in 0..60 {
            dm.update(&w, &p, &mut inv, 1.0 / 60.0);
        }
        assert!(dm.is_empty(), "drop de la celda adyacente recogido");
        assert_eq!(inv.count_of(blocks::DIRT as u16), 2);
        // Celda diagonal adyacente (+X,+Z): centro (5.5, ·, 5.5).
        dm.spawn(vec3(5.5, 21.5, 5.5), blocks::COBBLESTONE as u16, 1);
        for _ in 0..60 {
            dm.update(&w, &p, &mut inv, 1.0 / 60.0);
        }
        assert!(dm.is_empty(), "drop diagonal adyacente recogido");
        assert_eq!(inv.count_of(blocks::COBBLESTONE as u16), 1);
        // Dos celdas en +X (centro 7.4): NO se recoge sin acercarse —
        // el drop no es atraído (sigue en su celda).
        dm.spawn(vec3(7.4, 21.5, 4.5), blocks::SAND as u16, 1);
        let x0 = dm.drops[0].pos.x;
        for _ in 0..120 {
            dm.update(&w, &p, &mut inv, 1.0 / 60.0);
        }
        assert_eq!(dm.len(), 1, "a dos celdas no se recoge");
        assert_eq!(dm.drops[0].pos.x, x0, "el drop no se mueve (sin imán)");
        // Con el jugador en la celda contigua (6,4) sí se recoge.
        let p2 = player_at(6.5, 21.0, 4.5);
        for _ in 0..30 {
            dm.update(&w, &p2, &mut inv, 1.0 / 60.0);
        }
        assert!(dm.is_empty(), "desde la celda contigua sí se recoge");
        // Drop en la celda adyacente pero UN BLOQUE MÁS ABAJO (hueco del
        // bloque recién roto al lado, y=20.125 con el jugador en y=21).
        let mut w2 = test_world();
        let p3 = player_at(4.5, 21.0, 4.5);
        // drop en (5.5, 20.125, 4.5): celda (5,20,4), jugador (4,21,4).
        w2.set(5, 20, 4, blocks::AIR);
        dm.spawn(vec3(5.5, 20.125, 4.5), blocks::DIRT as u16, 1);
        let before = inv.count_of(blocks::DIRT as u16);
        for _ in 0..10 {
            dm.update(&w2, &p3, &mut inv, 1.0 / 60.0);
        }
        assert!(dm.is_empty(), "drop del hueco adyacente recogido desde arriba");
        assert_eq!(inv.count_of(blocks::DIRT as u16), before + 1);
        // Dos bloques más abajo (hueco de 2 de profundidad: celdas 20 y
        // 19 de aire, descansa en y=19.125) NO se recoge.
        w2.set(5, 19, 4, blocks::AIR);
        dm.spawn(vec3(5.5, 19.125, 4.5), blocks::SAND as u16, 1);
        for _ in 0..10 {
            dm.update(&w2, &p3, &mut inv, 1.0 / 60.0);
        }
        assert_eq!(dm.len(), 1, "dos bloques abajo queda fuera de alcance");
    }
}
