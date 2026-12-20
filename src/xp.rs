//! Orbes de experiencia (Fase 15A del roadmap).
//!
//! Wiki congelada (revisiones ≤ 2011-11-20 = estado en Minecraft 1.0):
//! [Experience](https://minecraft.wiki/w/Experience) rev 207538.
//!
//! - **Valor por mob** (tabla wiki): pasivos 1-3 (Pig/Sheep/Cow/
//!   Chicken), hostiles 5 (Zombie, Skeleton, Spider, Creeper, Enderman,
//!   Zombie Pigman, Ghast), Blaze 10, Magma Cube por tamaño (grande 4,
//!   mediano 2, pequeño 1), Ender Dragon 20000, End Crystal 0
//!   (decisión: la wiki no da XP por cristales).
//! - **Split en orbes**: n = clamp(1 + V/10, 1, 8) orbes con el resto
//!   distribuido (decisión documentada — la wiki solo dice "a random
//!   number of orbs … the total value will always remain within these
//!   values"). El dragón de 20000 → 8 orbes × 2500.
//! - **Orbes solo si el mob fue matado por un jugador** (wiki: Jeb,
//!   twitter + "only drop spider eyes when directly killed by the
//!   player"): el flag `by_player` lo pone mobs.rs (hit_mob/flechas/
//!   fireballs; el fuego ambiental no) y aquí solo se consuma.
//! - **Física** (decisiones documentadas — la wiki no da valores):
//!   gravedad SUAVE (12, menor que los 20 de los drops), imán hacia el
//!   jugador con radio 3.5 y recogida a 1.0, SIN despawn.
//! - **NO se persisten** (como los mobs, decisión ROADMAP 15A).

use macroquad::math::{vec3, Vec3};

use crate::mobs::{MobKind, Rng};
use crate::player::Player;
use crate::world::{Dim, World};

/// Radio del imán de orbes hacia el jugador (decisión documentada).
pub const MAGNET_RADIUS: f32 = 3.5;
/// Distancia de recogida (decisión documentada).
pub const PICKUP_RADIUS: f32 = 1.0;
/// Gravedad suave de los orbes (menor que la de los drops —
/// "gravedad suave", decisión documentada).
pub const ORB_GRAVITY: f32 = 12.0;
/// Velocidad de acercamiento del imán (decisión documentada).
pub const MAGNET_SPEED: f32 = 8.0;
/// Tope de orbes por split (wiki: "a random number of orbs").
pub const MAX_ORB_SPLIT: usize = 8;

/// Un orbe de experiencia en el mundo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct XpOrb {
    /// Centro del orbe (bloques del mundo).
    pub pos: Vec3,
    pub vel: Vec3,
    /// Puntos de experiencia que otorga al recogerse.
    pub value: u32,
    /// Dimensión donde nació (como los drops, Fase 13C): los orbes de
    /// la OTRA dimensión se congelan hasta que el jugador vuelve.
    pub dim: Dim,
    /// Identificador estable de red asignado por el anfitrión multijugador
    /// (0 en partidas locales/legacy). Permite replicar la recogida de
    /// orbes mediante acciones reenviadas al anfitrión.
    pub net_id: u32,
}

/// Gestor de orbes de experiencia del mundo (Fase 15A).
#[derive(Clone, Debug)]
pub struct XpManager {
    pub orbs: Vec<XpOrb>,
    /// Dimensión ACTUAL del jugador (la etiqueta que reciben los orbes
    /// nuevos). Lo sincroniza main.rs al cambiar de dimensión, al
    /// cargar y al crear un mundo (mismo patrón que `DropManager`).
    pub dim: Dim,
    next_net_id: u32,
}

impl XpManager {
    pub fn new() -> XpManager {
        XpManager {
            orbs: Vec::new(),
            dim: Dim::Overworld,
            next_net_id: 1,
        }
    }

    pub fn len(&self) -> usize {
        self.orbs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.orbs.len() == 0
    }

    pub fn clear(&mut self) {
        self.orbs.clear();
    }

    /// Reparte `total` puntos en orbes: n = clamp(1 + V/10, 1, 8)
    /// orbes; el resto se distribuye +1 a los primeros orbes
    /// (decisión documentada — la wiki solo acota el número aleatorio).
    pub fn split_value(total: u32) -> Vec<u32> {
        if total == 0 {
            return Vec::new();
        }
        let n = (1 + total / 10).clamp(1, MAX_ORB_SPLIT as u32) as usize;
        let base = total / n as u32;
        let rem = total % n as u32;
        (0..n)
            .map(|i| base + if (i as u32) < rem { 1 } else { 0 })
            .collect()
    }

    /// Suelta el total `total_val` como orbes en `pos` (split arriba).
    /// Sin rng: la dispersión es determinista por índice (ángulo de
    /// oro) — decisión documentada.
    pub fn spawn_value(&mut self, pos: Vec3, total_val: u32) {
        let parts = Self::split_value(total_val);
        for (k, v) in parts.iter().enumerate() {
            let a = k as f32 * 2.399_96; // ángulo de oro (radianes)
            let r = 0.8 + (k as f32 * 0.61) % 1.0 * 0.8;
            let net_id = self.next_net_id;
            self.next_net_id = self.next_net_id.wrapping_add(1).max(1);
            self.orbs.push(XpOrb {
                pos: pos + vec3(0.0, 0.3, 0.0),
                vel: vec3(a.cos() * r, 2.0 + (k as f32 * 0.37) % 1.0, a.sin() * r),
                value: *v,
                dim: self.dim,
                net_id,
            });
        }
        // Los orbes NO caducan (sin despawn, decisión documentada),
        // pero se acota la entidad para no crecer sin fim: se retiran
        // los más antiguos por encima de 512.
        const MAX_ORBS: usize = 512;
        if self.orbs.len() > MAX_ORBS {
            let excess = self.orbs.len() - MAX_ORBS;
            self.orbs.drain(0..excess);
        }
    }

    /// Sustituye los orbes por la instantánea del anfitrión (invitados) y
    /// garantiza IDs futuros por encima de los recibidos.
    pub fn net_set_orbs(&mut self, orbs: Vec<XpOrb>) {
        let mut max_id = self.next_net_id.saturating_sub(1);
        for o in &orbs {
            max_id = max_id.max(o.net_id);
        }
        self.next_net_id = max_id.saturating_add(1).max(1);
        self.orbs = orbs;
    }

    pub fn remove_net_id(&mut self, id: u32) -> bool {
        if id == 0 {
            return false;
        }
        let before = self.orbs.len();
        self.orbs.retain(|o| o.net_id != id);
        self.orbs.len() != before
    }

    /// Recogida de orbes en un invitado: no simula física localmente (la
    /// posición llega en cada instantánea), solo comprueba el contacto y
    /// devuelve los `net_id` recogidos para reenviarlos al anfitrión.
    pub fn collect_net_client(&mut self, player: &mut Player) -> Vec<u32> {
        let mut got = Vec::new();
        let pc = player.pos + vec3(0.0, 0.9, 0.0);
        let mut i = 0usize;
        while i < self.orbs.len() {
            let o = self.orbs[i];
            if o.dim != self.dim {
                i += 1;
                continue;
            }
            if (pc - o.pos).length() <= PICKUP_RADIUS {
                player.add_xp(o.value);
                if o.net_id != 0 {
                    got.push(o.net_id);
                }
                self.orbs.remove(i);
                continue;
            }
            i += 1;
        }
        got
    }

    /// Física + imán + recogida de todos los orbes. `dt` clampado por
    /// el llamador. Los orbes recogidos suman puntos al jugador.
    pub fn update(&mut self, world: &World, player: &mut Player, dt: f32) {
        let mut i = 0usize;
        while i < self.orbs.len() {
            let mut o = self.orbs[i];
            // Los orbes de la OTRA dimensión se congelan (patrón drops
            // Fase 13C).
            if o.dim != self.dim {
                i += 1;
                continue;
            }
            // Fuera del mundo (abismo): se elimina.
            if o.pos.y < -8.0 {
                self.orbs.remove(i);
                continue;
            }
            // Centro del jugador (como los drops: pos + 0.9).
            let pc = player.pos + vec3(0.0, 0.9, 0.0);
            let to_p = pc - o.pos;
            let d = to_p.length();
            if d <= PICKUP_RADIUS {
                player.add_xp(o.value);
                self.orbs.remove(i);
                continue;
            }
            if d <= MAGNET_RADIUS && d > 0.1 {
                // Imán: vuelo directo hacia el jugador (sin gravedad).
                o.vel = (to_p / d) * MAGNET_SPEED;
            } else {
                o.vel.y -= ORB_GRAVITY * dt;
            }
            o.pos += o.vel * dt;
            // Colisión sencilla con el suelo (como los drops).
            if o.vel.y < 0.0 {
                let cell = o.pos.y.floor() as i32;
                if world.solid_at(o.pos.x as i32, cell, o.pos.z as i32) {
                    o.pos.y = cell as f32 + 1.0;
                    o.vel.y = 0.0;
                }
            }
            self.orbs[i] = o;
            i += 1;
        }
    }
}

/// Valor de XP de un mob al morir (tabla wiki Experience; decisiones
/// ROADMAP 15A): pasivos 1-3 aleatorios, hostiles 5, Blaze 10, magma
/// por tamaño, dragón 20000, cristal 0.
pub fn mob_value(kind: MobKind, size: u8, rng: &mut Rng) -> u32 {
    match kind {
        // Fase 22A (wiki Squid_2011 infobox): «exp=1 - 3» — el
        // calamar entra en el grupo pasivo 1-3 (wiki Experience).
        MobKind::Pig | MobKind::Sheep | MobKind::Cow | MobKind::Chicken | MobKind::Squid => {
            rng.range(1, 4) as u32 // 1-3 (wiki).
        }
        MobKind::Zombie
        | MobKind::Skeleton
        | MobKind::Spider
        | MobKind::Creeper
        | MobKind::Enderman
        | MobKind::ZombiePigman
        | MobKind::Ghast => 5,
        MobKind::Blaze => 10,
        MobKind::MagmaCube => match size {
            2 => 4, // grande
            1 => 2, // mediano
            _ => 1, // pequeño
        },
        // Fase 16D (wiki Slime infobox): "exp=Huge: 8, Big: 4,
        // Small: 2, Tiny: 1". Los orbes los suelta TODOS los
        // tamaños (precedente Magma Cube).
        MobKind::Slime => match size {
            3 => 8, // Huge
            2 => 4, // Big
            1 => 2, // Small
            _ => 1, // Tiny
        },
        MobKind::EnderDragon => 20_000,
        MobKind::EndCrystal => 0, // decisión: la wiki no da XP.
    }
}

/// XP que suelta el jugador al morir: la MITAD (redondeo abajo); la
/// otra mitad desaparece (wiki Experience: muerte del jugador).
pub fn death_drop(xp: u32) -> u32 {
    xp / 2
}

// ---------------------------------------------------------------------------
// Tests (wiki Experience rev 2011-11-05)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn player_at(x: f32, y: f32, z: f32) -> Player {
        let mut p = Player::new(vec3(x, y, z));
        p.on_ground = true;
        p
    }

    fn test_world() -> World {
        World::new(1337)
    }

    #[test]
    fn split_valor_wiki() {
        // n = clamp(1 + V/10, 1, 8); el resto distribuido.
        assert_eq!(XpManager::split_value(0), Vec::<u32>::new());
        assert_eq!(XpManager::split_value(5), vec![5]); // 1 orbe.
        assert_eq!(XpManager::split_value(10), vec![5, 5]); // 2 orbes.
        assert_eq!(XpManager::split_value(25), vec![9, 8, 8]); // 3 orbes, resto 1.
        // Dragón: 20000 → 8 orbes.
        let d = XpManager::split_value(20_000);
        assert_eq!(d.len(), 8);
        assert_eq!(d.iter().sum::<u32>(), 20_000);
        // Cualquier valor: la suma siempre se conserva.
        for v in [1, 3, 7, 42, 99, 1234, 8925] {
            let s = XpManager::split_value(v);
            assert_eq!(s.iter().sum::<u32>(), v, "V={v}");
            assert!((1..=8).contains(&s.len()), "V={v} → {} orbes", s.len());
        }
    }

    #[test]
    fn valores_por_mob_wiki() {
        let mut rng = Rng::new(7);
        // Pasivos 1-3 (aleatorios por mob).
        for _ in 0..100 {
            let v = mob_value(MobKind::Pig, 2, &mut rng);
            assert!((1..=3).contains(&v));
        }
        for k in [MobKind::Sheep, MobKind::Cow, MobKind::Chicken] {
            let v = mob_value(k, 2, &mut rng);
            assert!((1..=3).contains(&v), "{} → {v}", k.name());
        }
        // Hostiles 5.
        for k in [
            MobKind::Zombie,
            MobKind::Skeleton,
            MobKind::Spider,
            MobKind::Creeper,
            MobKind::Enderman,
            MobKind::ZombiePigman,
            MobKind::Ghast,
        ] {
            assert_eq!(mob_value(k, 2, &mut rng), 5);
        }
        // Blaze 10; magma por tamaño; dragón 20000; cristal 0.
        assert_eq!(mob_value(MobKind::Blaze, 2, &mut rng), 10);
        assert_eq!(mob_value(MobKind::MagmaCube, 2, &mut rng), 4);
        assert_eq!(mob_value(MobKind::MagmaCube, 1, &mut rng), 2);
        assert_eq!(mob_value(MobKind::MagmaCube, 0, &mut rng), 1);
        assert_eq!(mob_value(MobKind::EnderDragon, 2, &mut rng), 20_000);
        assert_eq!(mob_value(MobKind::EndCrystal, 2, &mut rng), 0);
    }

    #[test]
    fn muerte_jugador_mitad() {
        assert_eq!(death_drop(0), 0);
        assert_eq!(death_drop(9), 4); // redondeo abajo.
        assert_eq!(death_drop(315), 157);
    }

    #[test]
    fn spawn_y_recogida() {
        let mut mgr = XpManager::new();
        let w = test_world();
        // Suelo de prueba: la spawn usa la pos del mob; ponemos el orbe
        // junto al jugador para que la recogida sea inmediata.
        let mut p = player_at(96.5, 23.0, 96.5);
        mgr.spawn_value(p.pos + vec3(0.0, 0.9, 0.0), 25);
        assert!(!mgr.is_empty());
        // Un frame con dt grande: el orbe está a < PICKUP_RADIUS.
        mgr.update(&w, &mut p, 0.5);
        assert!(mgr.is_empty(), "orbes recogidos");
        assert_eq!(p.xp, 25);
    }

    #[test]
    fn imán_atrae_desde_lejos() {
        let mut mgr = XpManager::new();
        let w = test_world();
        let mut p = player_at(96.5, 23.0, 96.5);
        // Orbe a 3 bloques (dentro del imán 3.5, fuera de recogida 1).
        mgr.orbs.push(XpOrb {
            pos: vec3(99.5, 23.9, 96.5),
            vel: vec3(0.0, 0.0, 0.0),
            value: 5,
            dim: Dim::Overworld,
            net_id: 0,
        });
        for _ in 0..60 {
            mgr.update(&w, &mut p, 0.05);
            if mgr.is_empty() {
                break;
            }
        }
        assert!(mgr.is_empty(), "el imán debió recogerlo");
        assert_eq!(p.xp, 5);
    }

    #[test]
    fn orbes_de_otra_dimension_congelados() {
        let mut mgr = XpManager::new();
        let w = test_world();
        let mut p = player_at(96.5, 23.0, 96.5);
        mgr.orbs.push(XpOrb {
            pos: p.pos + vec3(0.0, 0.9, 0.0),
            vel: vec3(0.0, 0.0, 0.0),
            value: 7,
            dim: Dim::Nether, // el jugador está en el Overworld.
            net_id: 0,
        });
        mgr.update(&w, &mut p, 0.5);
        assert_eq!(mgr.len(), 1, "congelado");
        assert_eq!(p.xp, 0);
    }

    #[test]
    fn gravedad_suave_y_suelo() {
        let mut mgr = XpManager::new();
        let w = test_world();
        let mut p = player_at(96.5, 23.0, 96.5);
        // Orbe lejos (fuera del imán) caerá con gravedad suave.
        mgr.orbs.push(XpOrb {
            pos: vec3(120.5, 40.0, 120.5),
            vel: vec3(0.0, 0.0, 0.0),
            value: 1,
            dim: Dim::Overworld,
            net_id: 0,
        });
        let y0 = mgr.orbs[0].pos.y;
        mgr.update(&w, &mut p, 0.1);
        assert!(mgr.orbs[0].pos.y < y0, "cae");
        // Sin despawn: tras mucho tiempo sigue vivo (si no cayó al void).
        for _ in 0..200 {
            mgr.update(&w, &mut p, 0.1);
        }
        // El orbe aterró en el suelo del mundo (y >= 0): NO desaparece.
        assert!(!mgr.is_empty(), "sin despawn");
    }

    #[test]
    fn recogida_net_client_devuelve_ids_y_respeta_dimension() {
        let mut mgr = XpManager::new();
        let mut p = player_at(4.5, 21.0, 4.5);
        mgr.spawn_value(p.pos + vec3(0.0, 0.9, 0.0), 25);
        assert_eq!(mgr.len(), 3, "25 XP -> 3 orbes");
        let ids: Vec<u32> = mgr.orbs.iter().map(|o| o.net_id).collect();
        assert!(ids.iter().all(|&id| id != 0));
        assert_eq!(ids, vec![1, 2, 3]);
        let got = mgr.collect_net_client(&mut p);
        assert_eq!(got, ids, "devuelve los ids de los orbes recogidos");
        assert_eq!(p.xp, 25);
        assert!(mgr.is_empty());
        // Orbe de otra dimensión no se recoge.
        let mut mgr2 = XpManager::new();
        mgr2.orbs.push(XpOrb {
            pos: p.pos + vec3(0.0, 0.9, 0.0),
            vel: Vec3::ZERO,
            value: 7,
            dim: Dim::Nether,
            net_id: 55,
        });
        assert!(mgr2.collect_net_client(&mut p).is_empty());
        assert_eq!(mgr2.len(), 1);
        // net_set_orbs no reutiliza ids y remove_net_id elimina por id.
        mgr2.net_set_orbs(vec![XpOrb {
            pos: p.pos,
            vel: Vec3::ZERO,
            value: 2,
            dim: Dim::Overworld,
            net_id: 90,
        }]);
        assert!(mgr2.remove_net_id(90));
        assert!(!mgr2.remove_net_id(90));
        let p2 = p;
        mgr2.spawn_value(p2.pos + vec3(0.0, 0.9, 0.0), 5);
        assert!(mgr2.orbs.iter().any(|o| o.net_id > 90));
    }

}