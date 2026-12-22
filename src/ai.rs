//! Modo IA (MC_AI=1): interfaz de comandos por stdin, línea a línea.
//!
//! El bucle principal entrega cada frame los comandos pendientes a
//! [`dispatch`], que muta el estado del juego a través de [`AiCtx`]
//! (referencias prestadas; ningún hilo toca GL). Las respuestas son líneas
//! con prefijo `AI> ` que el orquestador imprime en stdout.
//!
//! El parseo y la resolución de nombres son funciones puras, testeables
//! sin OpenGL.

use macroquad::prelude::{get_fps, vec3, KeyCode, Vec3};

use crate::blocks;
use crate::crafting;
use crate::drops::DropManager;
use crate::inventory::{Inventory, Slot};
use crate::items;
use crate::player::{GameMode, Player, RayHit};
use crate::world::World;

/// Contexto que el dispatcher toma prestado del juego.
pub struct AiCtx<'a> {
    pub world: &'a mut World,
    pub player: &'a mut Player,
    /// Slot seleccionado de la hotbar (0..8, índices del inventario).
    pub slot: &'a mut usize,
    /// Multiplicador de sensibilidad del ratón.
    pub sens_mult: &'a mut f32,
    /// Teclas virtuales mantenidas por la IA: (tecla, frames restantes).
    pub held: &'a mut Vec<(KeyCode, u32)>,
    /// Espera de frames pendiente: (cuenta atrás, respuesta).
    pub pending_frames: &'a mut Option<(u32, String)>,
    /// Captura de pantalla pendiente (se ejecuta tras dibujar).
    pub pending_shot: &'a mut Option<String>,
    /// Raycast del frame actual (None = no hay blanco en el alcance).
    pub hit: Option<RayHit>,
    /// Punto de aparición del mundo (para `respawn` y para dormir en una
    /// cama: wiki Bed — al dormir el spawn pasa a la cama).
    pub spawn: &'a mut Vec3,
    /// Reloj del mundo (Fase 8; wiki Daytime): hora actual y luz de cielo
    /// interna; se muta para dormir (comando `interact` sobre una Bed).
    pub time: &'a mut crate::time::TimeState,
    /// Estado de comida (Fase 9; wiki Food/Hunger): hambre, saturación y
    /// agotamiento; se muta para comer (comando `eat`) y se consulta en
    /// STATE / `food`.
    pub food: &'a mut crate::food::FoodState,
    /// Pantalla actual del juego (menú / jugando / pausa / opciones / inventario).
    pub screen: &'a mut crate::menu::Screen,
    /// Inventario del jugador (Fase 4).
    pub inventory: &'a mut Inventory,
    /// Drops-entidad del mundo (Fase 4).
    pub drops: &'a mut DropManager,
    /// Rejilla de fabricación (Fase 5): 9 celdas fila-mayor.
    pub craft_grid: &'a mut [crate::inventory::Slot; 9],
    /// Registro de hornos del mundo (Fase 7): posición -> estado.
    pub furnaces: &'a mut crate::furnace::FurnaceRegistry,
    /// Posición del horno cuya GUI está abierta (Fase 7), o None.
    pub open_furnace: &'a mut Option<(i32, i32, i32)>,
    /// Contenedor cuya GUI de cofre está abierta (Fase 12C), o None.
    pub open_chest: &'a mut Option<crate::chest::ChestOpen>,
    /// Posición de la mesa de encantamiento cuya GUI está abierta
    /// (Fase 15A), o None.
    pub open_enchant: &'a mut Option<(i32, i32, i32)>,
    /// Registro de mesas de brewing del mundo (Fase 15B; wiki Brewing
    /// Stand): comandos `brew ticks/slot/inv/take`.
    pub brewing: &'a mut std::collections::BTreeMap<(i32, i32, i32), crate::potions::BrewState>,
    /// Posición de la mesa de brewing cuya GUI está abierta (Fase
    /// 15B), o None.
    pub open_brewing: &'a mut Option<(i32, i32, i32)>,
    /// Registro de jukeboxes del mundo (Fase 17B; wiki Jukebox): el
    /// comando `interact` inserta/eyecta discos y `break` suelta el
    /// disco de un jukebox roto.
    pub jukeboxes: &'a mut crate::jukebox::JukeboxRegistry,
    /// Mobs del mundo (Fase 10; wiki Mob): spawn forzado, lista, combate,
    /// cría, esquilado y avance manual de ticks (determinismo de tests).
    pub mobs: &'a mut crate::mobs::MobManager,
    /// Vagonetas del mundo (Fase 12B; wiki Minecart): spawn, montar,
    /// combustible del horno y avance manual de ticks.
    pub carts: &'a mut crate::minecarts::CartManager,
    /// Bobber de pesca (Fase 18C; wiki Fishing_Rod_2011): comandos
    /// `fish cast|reel|ticks|state`. None = sin línea lanzada.
    pub fishing: &'a mut Option<crate::fishing::Bobber>,
    /// Registro de cofres sueltos del mundo (Fase 12C; wiki Chest):
    /// comandos `chest put` / `chest contents`.
    pub chests: &'a mut crate::chest::ChestRegistry,
    /// Fase 13C/14A (wiki The Nether / The End): dimensión ACTIVA del
    /// jugador. Se consulta en STATE (campo "dim"). La conversión de
    /// dimensión en sí la gestiona main.rs (comando `dim`, que necesita
    /// el Boot completo y se intercepta antes de prestar este ctx).
    pub dim: crate::world::Dim,
    /// Fase 17A (wiki Hardcore): ¿el mundo es hardcore? Copia de solo
    /// lectura — se consulta en STATE (campo "hardcore", al FINAL) y
    /// el comando `respawn` (ERR: «lack of the abilities to respawn»).
    /// La gestión del flag (autosave, GameOver) es de main.rs.
    pub hardcore: bool,
    /// Varios mundos con nombre: nombre del mundo actual y versión de la
    /// aplicación (se muestran en STATE antes de "cheats"/"hardcore").
    pub world_name: &'a str,
    pub game_version: &'a str,
    /// Modo 1 jugador con trucos (v28): se consulta en STATE ("cheats").
    pub cheats: bool,
    /// Clima del mundo activo (Fase 16F): comandos `weather`/
    /// `lightning` y el snapshot de efectos para [`MobManager::tick`].
    pub weather: &'a mut crate::weather::WeatherState,
    /// Logros del mundo (Fase 17D; wiki Achievement): el comando
    /// `inventory open/toggle` dispara Taking Inventory (ROADMAP 17D
    /// §2 — la tecla E del bucle principal es la vía humana).
    pub achv: &'a mut crate::achievements::Achievements,
    /// Número de frame actual (para rolls deterministas de drop).
    pub frame: u32,
    /// Progreso de minado [0,1) (Fase 6; wiki Breaking).
    pub mining: f32,
    /// Tiempo restante del golpeo del brazo en primera persona (bug #1;
    /// [0, SWING_DUR]): se consulta en STATE (campo "swing") para poder
    /// verificar la animación de forma determinista.
    pub swing: f32,
    /// Líneas de respuesta acumuladas.
    pub out: &'a mut Vec<String>,
}

/// Normaliza un nombre para comparar: minúsculas y sin espacios ni
/// puntuación ("Grass Block" == "grass_block" == "grassblock").
pub fn normalize_name(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Nombre corto de un tipo de vagoneta para los volcados de la IA
/// (Fase 12B/12C).
pub fn cart_kind_name(kind: crate::minecarts::CartKind) -> &'static str {
    match kind {
        crate::minecarts::CartKind::Empty => "empty",
        crate::minecarts::CartKind::Furnace => "furnace",
        crate::minecarts::CartKind::Chest => "chest",
    }
}

/// Resuelve un token de bloque: ID numérico (0..BLOCK_COUNT) o nombre
/// ("Stone", "stone", "grass_block", "Grass Block", ...).
pub fn parse_block(tok: &str) -> Option<u8> {
    if let Ok(id) = tok.parse::<u32>() {
        return if (id as usize) < blocks::BLOCK_COUNT {
            Some(id as u8)
        } else {
            None
        };
    }
    let n = normalize_name(tok);
    blocks::BLOCKS
        .iter()
        .position(|d| normalize_name(d.name) == n)
        .map(|i| i as u8)
}

/// Mapea un token a KeyCode para teclas virtuales (`hold`).
pub fn key_from_token(tok: &str) -> Option<KeyCode> {
    match normalize_name(tok).as_str() {
        "w" | "forward" => Some(KeyCode::W),
        "s" | "back" | "backwards" => Some(KeyCode::S),
        "a" | "left" => Some(KeyCode::A),
        "d" | "right" => Some(KeyCode::D),
        "space" | "jump" => Some(KeyCode::Space),
        "shift" | "sprint" | "lshift" | "leftshift" => Some(KeyCode::LeftShift),
        "ctrl" | "control" | "lctrl" | "leftcontrol" | "crouch" => Some(KeyCode::LeftControl),
        _ => None,
    }
}

fn next_f32(it: &mut std::str::SplitWhitespace) -> Option<f32> {
    it.next().and_then(|s| s.parse().ok())
}

fn next_i32(it: &mut std::str::SplitWhitespace) -> Option<i32> {
    it.next().and_then(|s| s.parse().ok())
}

fn next_u32(it: &mut std::str::SplitWhitespace) -> Option<u32> {
    it.next().and_then(|s| s.parse().ok())
}

fn pass_fail(out: &mut Vec<String>, name: &str, ok: bool) {
    out.push(format!("AI> {} {}", if ok { "PASS" } else { "FAIL" }, name));
}

/// Come la ranura seleccionada (Fase 9; wiki Food § Eating): mismo
/// camino lógico que el clic derecho físico (`crate::try_eat`, que
/// necesita el Boot completo; aquí se replica con las referencias
/// prestadas). Wiki "Eating while at full hunger": en supervivencia no se
/// come con el hambre llena (20/20); en creativo, cualquier comida.
fn eat_selected(ctx: &mut AiCtx) {
    let creative = ctx.player.mode == GameMode::Creative;
    let sel = ctx.inventory.selected(*ctx.slot);
    if sel.is_empty() {
        ctx.out
            .push("AI> EAT ERR la ranura seleccionada está vacía".into());
        return;
    }
    if !crate::food::is_food(sel.item) {
        ctx.out.push(format!(
            "AI> EAT ERR {} no es comida (wiki Food)",
            items::name(sel.item)
        ));
        return;
    }
    if !ctx.food.can_eat(sel.item, creative) {
        ctx.out.push(format!(
            "AI> EAT ERR hambre llena ({}/{}): en supervivencia no se puede comer con el hambre llena (wiki Food)",
            ctx.food.food,
            crate::food::MAX_FOOD
        ));
        return;
    }
    if ctx.food.eat(sel.item, creative) {
        ctx.inventory.remove(*ctx.slot, 1);
        // Fase 16C (wiki Mushroom_Stew_2011 rev 204916: "Eating the
        // stew ... returns the bowl to the player"): el bowl se
        // DEVUELVE — mismo patrón que `crate::try_eat`. Con 1
        // estofado la ranura pasa a Bowl×1; con más, el bowl va al
        // inventario (a los pies si va lleno).
        if sel.item == items::MUSHROOM_STEW {
            if sel.count == 1 {
                if let Some(s) = ctx.inventory.slots.get_mut(*ctx.slot) {
                    *s = Slot { item: items::BOWL, count: 1, dur: 0, ench: 0 };
                }
            } else {
                let left = ctx.inventory.add(items::BOWL, 1);
                if left > 0 {
                    let p = ctx.player.pos;
                    ctx.drops.spawn(vec3(p.x, p.y + 1.0, p.z), items::BOWL, left);
                }
            }
        }
        ctx.out.push(format!(
            "AI> OK eat {} — hambre {}/{} sat={:.1}",
            items::name(sel.item),
            ctx.food.food,
            crate::food::MAX_FOOD,
            ctx.food.saturation
        ));
    }
}

/// Cierra la pantalla de inventario devolviendo la pila del cursor al
/// inventario; lo que no cupo se suelta como drop junto al jugador.
fn close_inventory(ctx: &mut AiCtx) {
    let cursor_item = ctx.inventory.cursor.item;
    let cursor_dur = ctx.inventory.cursor.dur;
    let left = ctx.inventory.return_cursor();
    if left > 0 {
        let p = ctx.player.pos;
        ctx.drops.spawn_with_dur(
            vec3(p.x, p.y + 1.0, p.z),
            cursor_item,
            left,
            cursor_dur,
        );
    }
    *ctx.screen = crate::menu::Screen::Playing;
}

/// Ejecuta un comando de IA. `cmd` ya viene sin espacios sobrantes.
pub fn dispatch(ctx: &mut AiCtx, cmd: &str) {
    let mut it = cmd.split_whitespace();
    let verb = it.next().unwrap_or("");
    match verb {
        "state" => {
            let p: &Player = &*ctx.player;
            let looking = match ctx.hit {
                Some(h) => {
                    let id = ctx.world.get(h.block.x, h.block.y, h.block.z);
                    format!(
                        "\"{} ({}, {}, {})\"",
                        blocks::name(id),
                        h.block.x,
                        h.block.y,
                        h.block.z
                    )
                }
                None => "null".to_string(),
            };
            // Celda vacía adyacente (donde iría un bloque colocado ahora).
            let adjacent = match ctx.hit {
                Some(h) => format!("[{},{},{}]", h.adjacent.x, h.adjacent.y, h.adjacent.z),
                None => "null".to_string(),
            };
            // Ítem de la ranura seleccionada (Fase 4: el hotbar vive en el
            // inventario; puede estar vacío o contener un ítem no-bloque).
            let sel = ctx.inventory.selected(*ctx.slot);
            let slot_item = if sel.is_empty() {
                "null".to_string()
            } else {
                format!("\"{}\"", items::name(sel.item))
            };
            // Pila que lleva el ratón (Fase 7: útil en las GUIs de horno).
            let cursor = if ctx.inventory.cursor.is_empty() {
                "null".to_string()
            } else {
                format!(
                    "\"{} x{}\"",
                    items::name(ctx.inventory.cursor.item),
                    ctx.inventory.cursor.count
                )
            };
            // Estado del horno abierto (Fase 7; wiki Furnace).
            let furnace = match (*ctx.open_furnace, *ctx.screen) {
                (Some(pos), crate::menu::Screen::Furnace) => {
                    match ctx.furnaces.get(&pos) {
                        Some(f) => {
                            let slot_json = |i: usize| {
                                let s = f.slots[i];
                                if s.is_empty() {
                                    "null".to_string()
                                } else if s.is_tool() {
                                    format!(
                                        "\"{} dur={}/{}\"",
                                        items::name(s.item),
                                        s.dur,
                                        items::max_durability(s.item)
                                    )
                                } else {
                                    format!("\"{} x{}\"", items::name(s.item), s.count)
                                }
                            };
                            format!(
                                "{{\"pos\":[{},{},{}],\"input\":{},\"fuel\":{},\"output\":{},\"burn\":{},\"burn_max\":{},\"cook\":{},\"cook_max\":{}}}",
                                pos.0,
                                pos.1,
                                pos.2,
                                slot_json(crate::furnace::SLOT_INPUT),
                                slot_json(crate::furnace::SLOT_FUEL),
                                slot_json(crate::furnace::SLOT_OUTPUT),
                                f.burn,
                                f.burn_max,
                                f.cook,
                                crate::furnace::SMELT_TICKS
                            )
                        }
                        // Horno abierto sin registro todavía (vacío).
                        None => format!(
                            "{{\"pos\":[{},{},{}],\"input\":null,\"fuel\":null,\"output\":null,\"burn\":0,\"burn_max\":0,\"cook\":0,\"cook_max\":{}}}",
                            pos.0,
                            pos.1,
                            pos.2,
                            crate::furnace::SMELT_TICKS
                        ),
                    }
                }
                _ => "null".to_string(),
            };
            // Fase 14A (wiki The End): la luz de cielo interna del End es
            // la constante tenue END_AMBIENT_SKY (sin ciclo día/noche),
            // NO el reloj del mundo — misma lógica que Boot::internal_sky.
            let internal_sky = if ctx.dim == crate::world::Dim::End {
                crate::END_AMBIENT_SKY
            } else {
                ctx.time.internal_sky()
            };
            // Fase 14C (wiki Ender Dragon / End Crystal): vida del
            // dragón vivo (null si no hay) y cristales vivos.
            let dragon_hp = match ctx.mobs.dragon_health() {
                Some(hp) => hp.to_string(),
                None => "null".to_string(),
            };
            let crystals = ctx
                .mobs
                .mobs()
                .iter()
                .filter(|m| {
                    m.kind == crate::mobs::MobKind::EndCrystal && m.health > 0
                })
                .count();
            // Fase 15B (wiki Potion): efectos activos en SEGUNDOS
            // restantes (0 = inactivo).
            let eff_secs = |e: crate::potions::Effect| {
                p.effects.remaining(e) / crate::potions::TICKS_PER_SEC
            };
            let effects_json = format!(
                "{{\"speed\":{},\"poison\":{},\"regen\":{},\"strength\":{}}}",
                eff_secs(crate::potions::Effect::Swiftness),
                eff_secs(crate::potions::Effect::Poison),
                eff_secs(crate::potions::Effect::Regeneration),
                eff_secs(crate::potions::Effect::Strength),
            );
            ctx.out.push(format!(
                "AI> STATE {{\"x\":{:.2},\"y\":{:.2},\"z\":{:.2},\"yaw_deg\":{:.1},\"pitch_deg\":{:.1},\"on_ground\":{},\"flying\":{},\"health\":{},\"dead\":{},\"mode\":\"{}\",\"slot\":{},\"slot_item\":{},\"slot_count\":{},\"drops\":{},\"mobs\":{},\"looking\":{},\"adjacent\":{},\"sens\":{:.2},\"screen\":\"{}\",\"mining\":{:.2},\"swing\":{:.2},\"cursor\":{},\"furnace\":{},\"fps\":{},\"time\":{},\"clock\":\"{}\",\"internal_sky\":{},\"food\":{},\"saturation\":{:.1},\"exhaustion\":{:.2},\"air\":{},\"burning\":{:.1},\"in_water\":{},\"dim\":\"{}\",\"fireballs\":{},\"pearls\":{},\"eyes\":{},\"splash\":{},\"dragon_hp\":{},\"crystals\":{},\"xp\":{},\"level\":{},\"effects\":{},\"fireres\":{},\"weakness\":{},\"slowness\":{},\"bow_charge\":{},\"armor\":{},\"sneaking\":{},\"difficulty\":\"{}\",\"biome\":\"{}\",\"weather\":\"{}\",\"snowballs\":{},\"world_name\":\"{}\",\"game_version\":\"{}\",\"cheats\":{},\"hardcore\":{}}}",
                p.pos.x,
                p.pos.y,
                p.pos.z,
                p.yaw.to_degrees(),
                p.pitch.to_degrees(),
                p.on_ground,
                p.flying,
                p.health,
                p.dead,
                p.mode.name().to_lowercase(),
                *ctx.slot + 1,
                slot_item,
                sel.count,
                ctx.drops.len(),
                // Fase 10 (wiki Mob): mobs vivos.
                ctx.mobs.len(),
                looking,
                adjacent,
                *ctx.sens_mult,
                ctx.screen.name(),
                ctx.mining,
                // Bug #1: tiempo restante del golpeo del brazo (0 = reposo).
                ctx.swing,
                cursor,
                furnace,
                get_fps(),
                // Fase 8 (wiki Daytime/Light): reloj + luz de cielo interna.
                ctx.time.tick,
                crate::time::clock_string(ctx.time.tick),
                internal_sky,
                // Fase 9 (wiki Food/Hunger): hambre + saturación + agotamiento.
                ctx.food.food,
                ctx.food.saturation,
                ctx.food.exhaustion,
                // Fase 11 (wiki Water/Fire): aire bajo el agua, segundos
                // ardiendo y si los ojos están bajo el agua.
                p.air,
                p.burning,
                p.eye_in_water(ctx.world),
                // Fase 13C/14A (wiki The Nether / The End): dimensión
                // del jugador ("overworld", "nether" o "end").
                ctx.dim.name(),
                // Fase 13D (wiki Ghast/Blaze): fireballs en vuelo.
                ctx.mobs.fireballs().len(),
                // Fase 14B (wiki Ender Pearl / Eye of Ender):
                // proyectiles del jugador en el aire.
                ctx.mobs.pearls().len(),
                ctx.mobs.eyes().len(),
                // Fase 15C (wiki Splash Potion): splash en el aire.
                ctx.mobs.splashes().len(),
                // Fase 14C: dragón + cristales.
                dragon_hp,
                crystals,
                // Fase 15A (wiki Experience): puntos de experiencia y
                // nivel del jugador.
                p.xp,
                p.level(),
                // Fase 15B (wiki Potion): efectos activos (segundos).
                effects_json,
                // Mejora 2: efectos nuevos (segundos restantes).
                eff_secs(crate::potions::Effect::FireResistance),
                eff_secs(crate::potions::Effect::Weakness),
                eff_secs(crate::potions::Effect::Slowness),
                // Fase 16A (wiki Bow): ticks de carga del arco (0..20).
                p.bow_charge,
                // Fase 16B (wiki Armor/Durability): puntos de armadura
                // EFFECTIVOS (floor — determinista; el display de la
                // wiki también redondea hacia abajo).
                p.armor_points().floor() as i32,
                // Mejora 2: sigilo activo este frame (Ctrl sin volar).
                p.sneaking,
                // Mejora 2 (wiki Difficulty): dificultad activa.
                p.difficulty.name(),
                // Mejora 5: bioma en la posición del jugador.
                ctx.world
                    .biome_at(p.pos.x.floor() as i32, p.pos.z.floor() as i32)
                    .name(),
                // Fase 16F (wiki Weather): estado del clima + snowballs
                // en el aire ("armor" queda como penúltimo campo — los
                // tests del probe parsean por clave, pero el orden se
                // documenta en ROADMAP 16F §5).
                ctx.weather.kind.name(),
                ctx.mobs.snowballs().len(),
                // Varios mundos con nombre: nombre + versión del juego
                // (antes de "hardcore", que sigue siendo el ÚLTIMO campo
                // para no romper las comprobaciones endswith del probe).
                ctx.world_name.replace('\\', "\\\\").replace('"', "\\\""),
                ctx.game_version,
                // v28: trucos del modo 1 jugador (antes de "hardcore",
                // que sigue siendo el ÚLTIMO campo para no romper las
                // comprobaciones endswith del probe).
                ctx.cheats,
                // Fase 17A (wiki Hardcore): flag del mundo — ULTIMO
                // campo (patrón de append final; los tests del probe
                // parsean por clave).
                ctx.hardcore,
            ));
        }
        "look" => {
            if let (Some(dx), Some(dy)) = (next_f32(&mut it), next_f32(&mut it)) {
                let m = *ctx.sens_mult;
                ctx.player.look(dx * m, dy * m);
                ctx.out.push(format!("AI> OK look dx={} dy={}", dx, dy));
            } else {
                ctx.out.push("AI> ERR uso: look <dx_px> <dy_px>".into());
            }
        }
        "yaw" => {
            if let Some(deg) = next_f32(&mut it) {
                use std::f32::consts::{PI, TAU};
                ctx.player.yaw = (deg.to_radians() + PI).rem_euclid(TAU) - PI;
                ctx.out.push(format!("AI> OK yaw={}", deg));
            } else {
                ctx.out.push("AI> ERR uso: yaw <grados>".into());
            }
        }
        "pitch" => {
            if let Some(deg) = next_f32(&mut it) {
                let d = deg.clamp(-89.0, 89.0);
                ctx.player.pitch = d.to_radians();
                ctx.out.push(format!("AI> OK pitch={}", d));
            } else {
                ctx.out.push("AI> ERR uso: pitch <grados>".into());
            }
        }
        "hold" => {
            if let (Some(key_tok), Some(secs)) = (it.next(), next_f32(&mut it)) {
                match key_from_token(key_tok) {
                    Some(k) => {
                        let frames = ((secs.max(0.0)) * 60.0).ceil() as u32;
                        ctx.held.retain(|&(kk, _)| kk != k);
                        ctx.held.push((k, frames.max(1)));
                        ctx.out
                            .push(format!("AI> OK hold {:?} frames={}", k, frames.max(1)));
                    }
                    None => {
                        ctx.out
                            .push(format!("AI> ERR tecla desconocida: {}", key_tok))
                    }
                }
            } else {
                ctx.out
                    .push("AI> ERR uso: hold <w|a|s|d|space|shift|ctrl> <segundos>".into());
            }
        }
        "release" => {
            if let Some(key_tok) = it.next() {
                match key_from_token(key_tok) {
                    Some(k) => {
                        ctx.held.retain(|&(kk, _)| kk != k);
                        ctx.out.push(format!("AI> OK release {:?}", k));
                    }
                    None => ctx.out.push(format!("AI> ERR tecla desconocida: {}", key_tok)),
                }
            } else {
                ctx.out.push("AI> ERR uso: release <tecla>".into());
            }
        }
        "fly" => {
            match it.next().unwrap_or("toggle") {
                "on" => {
                    ctx.player.flying = true;
                    ctx.player.vel.y = 0.0;
                }
                "off" => ctx.player.flying = false,
                _ => {
                    ctx.player.flying = !ctx.player.flying;
                    ctx.player.vel.y = 0.0;
                }
            }
            ctx.out
                .push(format!("AI> OK fly={}", ctx.player.flying));
        }
        "break" => match ctx.hit {
            Some(h) => {
                let id = ctx.world.get(h.block.x, h.block.y, h.block.z);
                let creative = ctx.player.mode == GameMode::Creative;
                let roll = crate::frame_roll(ctx.frame);
                let before = ctx.inventory.selected(*ctx.slot);
                let was_tool = before.is_tool();
                // Rompe aplicando las reglas de Fase 6 (drops con la
                // herramienta + desgaste de durabilidad).
                if crate::break_with_tool(
                    ctx.world,
                    h,
                    ctx.drops,
                    ctx.inventory,
                    *ctx.slot,
                    creative,
                    roll,
                    ctx.furnaces,
                    ctx.chests,
                    // Fase 15B: registro de mesas de brewing.
                    ctx.brewing,
                    // Fase 17B: registro de jukeboxes.
                    ctx.jukeboxes,
                    ctx.food,
                ) {
                    let sel = ctx.inventory.selected(*ctx.slot);
                    let dur_info = if was_tool {
                        if sel.item == before.item && !sel.is_empty() {
                            format!(" dur={}/{}", sel.dur, items::max_durability(sel.item))
                        } else {
                            // wiki Durability: al agotarse, la herramienta
                            // se rompe (la ranura queda vacía).
                            " TOOL BROKE".to_string()
                        }
                    } else {
                        String::new()
                    };
                    ctx.out.push(format!(
                        "AI> BREAK OK {} ({}, {}, {}) drops={}{}",
                        blocks::name(id),
                        h.block.x,
                        h.block.y,
                        h.block.z,
                        ctx.drops.len(),
                        dur_info
                    ));
                } else {
                    ctx.out.push(format!(
                        "AI> BREAK ERR {} no se puede romper",
                        blocks::name(id)
                    ));
                }
            }
            None => ctx.out.push(
                "AI> BREAK ERR no hay bloque en el alcance (mira hacia abajo)".to_string(),
            ),
        },
        "place" => {
            // Argumento opcional: nombre o ID de bloque. En supervivencia el
            // bloque debe estar en el inventario: si se pasa token, se busca
            // su ranura y se selecciona; sin token se usa la ranura actual.
            let place_id = match it.next() {
                None => {
                    let sel = ctx.inventory.selected(*ctx.slot);
                    match items::to_block(sel.item) {
                        Some(b) => b,
                        None => {
                            ctx.out.push(
                                "AI> PLACE ERR la ranura seleccionada no tiene un bloque colocable"
                                    .to_string(),
                            );
                            return;
                        }
                    }
                }
                Some(tok) => match items::parse(tok).and_then(items::to_block) {
                    Some(id) => id,
                    None => {
                        ctx.out
                            .push(format!("AI> ERR bloque desconocido: {}", tok));
                        return;
                    }
                },
            };
            // Supervivencia: la ranura seleccionada debe contener el bloque;
            // si no, se busca en todo el inventario y se selecciona.
            if ctx.player.mode == GameMode::Survival {
                let sel = ctx.inventory.selected(*ctx.slot);
                if items::to_block(sel.item) != Some(place_id) {
                    match ctx.inventory.slots.iter().position(|s| {
                        !s.is_empty() && items::to_block(s.item) == Some(place_id)
                    }) {
                        Some(i) => *ctx.slot = i,
                        None => {
                            ctx.out.push(format!(
                                "AI> PLACE ERR no tienes {} en el inventario",
                                blocks::name(place_id)
                            ));
                            return;
                        }
                    }
                }
            }
            match ctx.hit {
                Some(h) => {
                    if crate::do_place(
                        ctx.world,
                        h,
                        place_id,
                        ctx.player,
                        ctx.inventory,
                        *ctx.slot,
                        // Fase 16C (wiki Mushroom_2011): la regla de
                        // luz de las setas usa el cielo interno actual
                        // (día-noche), igual que la cadena de clic
                        // derecho del juego.
                        ctx.time.internal_sky(),
                    ) {
                        let left = ctx.inventory.selected(*ctx.slot).count;
                        // Fase 19 (ROADMAP 19 §3.2): pop-out de flores
                        // alrededor de la celda colocada (mismo hook
                        // que el clic derecho físico).
                        crate::flower_popout_around_place(
                            ctx.world,
                            ctx.drops,
                            h.adjacent.x,
                            h.adjacent.y,
                            h.adjacent.z,
                        );
                        ctx.out.push(format!(
                            "AI> PLACE OK {} en ({}, {}, {}) quedan={}",
                            blocks::name(place_id),
                            h.adjacent.x,
                            h.adjacent.y,
                            h.adjacent.z,
                            left
                        ));
                    } else {
                        ctx.out.push("AI> PLACE ERR celda no válida (ocupada, no colocable o dentro del jugador)".to_string());
                    }
                }
                None => {
                    ctx.out
                        .push("AI> PLACE ERR no hay bloque en el alcance".to_string())
                }
            }
        }
        "select" => {
            match it.next().and_then(|t| t.parse::<usize>().ok()) {
                Some(n) if n >= 1 && n <= crate::inventory::HOTBAR_SLOTS => {
                    *ctx.slot = n - 1;
                    let sel = ctx.inventory.selected(*ctx.slot);
                    let desc = if sel.is_empty() {
                        "vacía".to_string()
                    } else {
                        format!("{} x{}", items::name(sel.item), sel.count)
                    };
                    ctx.out.push(format!("AI> OK select {} ({})", n, desc));
                }
                _ => ctx.out.push(format!(
                    "AI> ERR uso: select <1..{}>",
                    crate::inventory::HOTBAR_SLOTS
                )),
            }
        }
        "give" => {
            // Añade ítems al inventario (wiki: los ítems entran al
            // inventario al recogerlos; aquí es una conveniencia de IA).
            if let Some(tok) = it.next() {
                let count = it.next().and_then(|s| s.parse::<u8>().ok()).unwrap_or(1);
                let count = count.max(1);
                match items::parse(tok) {
                    Some(item) => {
                        let left = ctx.inventory.add(item, count);
                        ctx.out.push(format!(
                            "AI> OK give {} x{} (sobran {})",
                            items::name(item),
                            count,
                            left
                        ));
                    }
                    None => ctx.out
                        .push(format!("AI> ERR ítem desconocido: {}", tok)),
                }
            } else {
                ctx.out.push("AI> ERR uso: give <ítem> [cantidad]".into());
            }
        }
        "inv" => {
            // Volcado del inventario (ranuras no vacías + cursor). Las
            // herramientas muestran su durabilidad (Fase 6); el Bow
            // (Fase 16A) y las armaduras (Fase 16B) también — tienen
            // durabilidad propia aunque no minen ni talen.
            let mut parts = Vec::new();
            for (i, s) in ctx.inventory.slots.iter().enumerate() {
                if !s.is_empty() {
                    if s.is_tool() || s.item == items::BOW || items::is_armor(s.item) {
                        parts.push(format!(
                            "{}:{}x{} dur={}/{}",
                            i + 1,
                            items::name(s.item),
                            s.count,
                            s.dur,
                            items::max_durability(s.item)
                        ));
                    } else {
                        parts.push(format!("{}:{}x{}", i + 1, items::name(s.item), s.count));
                    }
                }
            }
            let cursor = if ctx.inventory.cursor.is_empty() {
                String::new()
            } else {
                format!(
                    " cursor={}:{}x{}",
                    items::name(ctx.inventory.cursor.item),
                    ctx.inventory.cursor.item,
                    ctx.inventory.cursor.count
                )
            };
            ctx.out.push(format!("AI> INV [{}]{}", parts.join(","), cursor));
        }
        "set_dur" => {
            // Fija la durabilidad de una herramienta (comodidad de IA /
            // tests: acercarla a 0 para verificar que se rompe).
            if let (Some(n), Some(dur)) = (next_i32(&mut it), next_i32(&mut it)) {
                if n >= 1 && (n as usize) <= crate::inventory::SLOTS {
                    let s = &mut ctx.inventory.slots[(n - 1) as usize];
                    if s.is_tool() {
                        let max = items::max_durability(s.item) as i32;
                        s.dur = dur.clamp(0, max) as u16;
                        if s.dur == 0 {
                            // wiki Durability: al agotarse se rompe.
                            let name = items::name(s.item);
                            *s = Slot::EMPTY;
                            ctx.out.push(format!(
                                "AI> OK set_dur {} = 0 — {} SE ROMPIÓ",
                                n, name
                            ));
                        } else {
                            ctx.out.push(format!(
                                "AI> OK set_dur {} = {} ({})",
                                n,
                                s.dur,
                                items::name(s.item)
                            ));
                        }
                    } else {
                        ctx.out.push(format!(
                            "AI> ERR set_dur: la ranura {} no tiene una herramienta ({})",
                            n,
                            if s.is_empty() { "vacía" } else { items::name(s.item) }
                        ));
                    }
                } else {
                    ctx.out.push(format!(
                        "AI> ERR uso: set_dur <1..{}> <durabilidad>",
                        crate::inventory::SLOTS
                    ));
                }
            } else {
                ctx.out.push("AI> ERR uso: set_dur <1..36> <durabilidad>".into());
            }
        }
        "assert_slot_dur" => {
            // Comprueba la durabilidad restante de una ranura (Fase 6).
            if let (Some(n), Some(want)) = (next_i32(&mut it), next_i32(&mut it)) {
                if n >= 1 && (n as usize) <= crate::inventory::SLOTS {
                    let sel = ctx.inventory.get((n - 1) as usize);
                    pass_fail(
                        ctx.out,
                        &format!("assert_slot_dur {} = {}", n, want),
                        sel.dur as i32 == want,
                    );
                } else {
                    ctx.out.push(format!(
                        "AI> ERR uso: assert_slot_dur <1..{}> <dur>",
                        crate::inventory::SLOTS
                    ));
                }
            } else {
                ctx.out.push("AI> ERR uso: assert_slot_dur <1..36> <dur>".into());
            }
        }
        "assert_slot" => {
            if let (Some(n), Some(tok), Some(count)) =
                (next_i32(&mut it), it.next(), next_i32(&mut it))
            {
                match (items::parse(tok), n >= 1) {
                    (Some(item), true) if (n as usize) <= crate::inventory::SLOTS => {
                        let sel = ctx.inventory.get((n - 1) as usize);
                        pass_fail(
                            ctx.out,
                            &format!(
                                "assert_slot {} = {} x{}",
                                n,
                                items::name(item),
                                count
                            ),
                            sel.item == item && sel.count as i32 == count,
                        );
                    }
                    _ => ctx.out.push(format!(
                        "AI> ERR uso: assert_slot <1..{}> <ítem> <cantidad>",
                        crate::inventory::SLOTS
                    )),
                }
            } else {
                ctx.out.push("AI> ERR uso: assert_slot <1..36> <ítem> <cantidad>".into());
            }
        }
        "assert_item_count" => {
            if let (Some(tok), Some(want)) = (it.next(), next_i32(&mut it)) {
                match items::parse(tok) {
                    Some(item) => pass_fail(
                        ctx.out,
                        &format!(
                            "assert_item_count {} = {}",
                            items::name(item),
                            want
                        ),
                        ctx.inventory.count_of(item) as i32 == want,
                    ),
                    None => ctx.out
                        .push(format!("AI> ERR ítem desconocido: {}", tok)),
                }
            } else {
                ctx.out
                    .push("AI> ERR uso: assert_item_count <ítem> <total>".into());
            }
        }
        "assert_drops" => match next_i32(&mut it) {
            Some(want) => pass_fail(
                ctx.out,
                &format!("assert_drops {}", want),
                ctx.drops.len() as i32 == want,
            ),
            None => ctx.out.push("AI> ERR uso: assert_drops <n>".into()),
        },
        "drops" => {
            // Fase 18A: subcomando `drops clear` — retira TODOS los
            // drops del mundo (comodidad de tests: el guardado del
            // usuario puede traer drops residuales NO deterministas
            // que ensuciarían los volcados de secciones posteriores;
            // mismo patrón que `mob clear`). Sin argumento: volcado
            // de solo lectura (abajo).
            if it.next().as_deref() == Some("clear") {
                let n = ctx.drops.len();
                ctx.drops.clear();
                ctx.out
                    .push(format!("AI> OK drops clear ({} retirados)", n));
            } else {
                // Fase 14A (bug #2, decisión FROZEN): en Java 1.0 los
                // ítems tirados YACEN DONDE CAEN (wiki Item (entity));
                // la recogida es por contacto (AABB), sin imán. Este
                // volcado de solo lectura da las posiciones para que el
                // probe camine/tp el jugador sobre los drops y
                // verifique la recogida.
                let mut parts = Vec::new();
                for d in ctx.drops.drops.iter() {
                    parts.push(format!(
                        "({:.2},{:.2},{:.2}) {}x{}",
                        d.pos.x,
                        d.pos.y,
                        d.pos.z,
                        items::name(d.item),
                        d.count
                    ));
                }
                ctx.out.push(format!("AI> DROPS [{}]", parts.join(",")));
            }
        }
        "clear_inv" => {
            for s in ctx.inventory.slots.iter_mut() {
                *s = crate::inventory::Slot::EMPTY;
            }
            ctx.out.push("AI> OK clear_inv".to_string());
        }
        "inventory" => {
            // Abre/cierra la pantalla de inventario (la tecla E es la vía
            // humana; esto es la conveniencia de IA).
            match it.next().unwrap_or("toggle") {
                "open" => {
                    if *ctx.screen == crate::menu::Screen::Playing {
                        *ctx.screen = crate::menu::Screen::Inventory;
                        // Fase 17D (wiki Achievement): abrir el
                        // inventario dispara Taking Inventory.
                        ctx.achv.on_inventory_open();
                        ctx.out.push("AI> OK inventory open".to_string());
                    } else {
                        ctx.out.push(format!(
                            "AI> ERR inventory: solo desde el juego (pantalla: {})",
                            ctx.screen.name()
                        ));
                    }
                }
                "close" => {
                    if *ctx.screen == crate::menu::Screen::Inventory {
                        close_inventory(ctx);
                        ctx.out.push("AI> OK inventory close".to_string());
                    } else {
                        ctx.out
                            .push("AI> ERR inventory: no está abierto".to_string());
                    }
                }
                "toggle" => match *ctx.screen {
                    crate::menu::Screen::Playing => {
                        *ctx.screen = crate::menu::Screen::Inventory;
                        // Fase 17D: mismo disparo que `open`.
                        ctx.achv.on_inventory_open();
                        ctx.out.push("AI> OK inventory toggle (open)".to_string());
                    }
                    crate::menu::Screen::Inventory => {
                        close_inventory(ctx);
                        ctx.out.push("AI> OK inventory toggle (close)".to_string());
                    }
                    _ => ctx.out.push(format!(
                        "AI> ERR inventory: no aplicable (pantalla: {})",
                        ctx.screen.name()
                    )),
                },
                _ => ctx.out.push("AI> ERR uso: inventory <open|close|toggle>".into()),
            }
        }
        // --- Fase 17D: logros (wiki Achievement) ---
        "achievements" => {
            // Lectura ÚNICA del árbol (ROADMAP 17D §5): NO existe un
            // comando de desbloqueo — los logros solo se ganan jugando
            // (evita el vector de trampa en el canal de IA). Formato:
            // «AI> LOGROS <n>/27: <nombres consecuídos>».
            let names = ctx.achv.earned_names();
            let n = ctx.achv.count();
            if names.is_empty() {
                ctx.out.push(format!(
                    "AI> LOGROS {}/{}: (ninguno)",
                    n,
                    crate::achievements::COUNT
                ));
            } else {
                ctx.out.push(format!(
                    "AI> LOGROS {}/{}: {}",
                    n,
                    crate::achievements::COUNT,
                    names.join(", ")
                ));
            }
        }
        // --- Fase 5: fabricación (wiki Crafting / Crafting Table) ---
        "recipes" => {
            // Lista las recetas disponibles con sus ingredientes.
            let recipes = crafting::recipes();
            ctx.out.push(format!("AI> RECIPES {}:", recipes.len()));
            for (i, r) in recipes.iter().enumerate() {
                let kind = match &r.kind {
                    crafting::RecipeKind::Shaped { .. } => "shaped",
                    crafting::RecipeKind::Shapeless { .. } => "shapeless",
                };
                let ing = crafting::ingredient_totals(r)
                    .iter()
                    .map(|&(item, n)| format!("{} x{}", items::name(item), n))
                    .collect::<Vec<_>>()
                    .join(" + ");
                ctx.out.push(format!(
                    "AI>   {}. [{}] {} -> {} x{}",
                    i + 1,
                    kind,
                    ing,
                    items::name(r.result.0),
                    r.result.1
                ));
            }
        }
        "craft" => {
            // Fabrica directamente desde el inventario (comodidad de IA;
            // equivale a colocar los ingredientes en la rejilla y fabricar).
            if let Some(tok) = it.next() {
                let times = it
                    .next()
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(1)
                    .max(1);
                match items::parse(tok) {
                    Some(item) => {
                        let recipes = crafting::recipes();
                        match crafting::recipe_for_result(&recipes, item) {
                            Some(recipe) => {
                                let (done, leftover) =
                                    crafting::craft_from_inventory(ctx.inventory, recipe, times);
                                if leftover > 0 {
                                    let p = ctx.player.pos;
                                    ctx.drops
                                        .spawn(vec3(p.x, p.y + 1.0, p.z), item, leftover);
                                }
                                if done == 0 {
                                    ctx.out.push(format!(
                                        "AI> CRAFT ERR faltan ingredientes para {} x{}",
                                        items::name(item),
                                        times
                                    ));
                                } else {
                                    // Fase 18B (ROADMAP 18B §2; wiki
                                    // Cake_2011): cada pastel fabricado
                                    // devuelve 3 cubos vacíos al
                                    // inventario (desborde a los pies).
                                    if item == items::CAKE {
                                        for _ in 0..done {
                                            crate::cake_return_buckets(
                                                ctx.inventory,
                                                ctx.drops,
                                                ctx.player.pos,
                                            );
                                        }
                                    }
                                    ctx.out.push(format!(
                                        "AI> CRAFT OK {} x{} (fabricado{} {})",
                                        items::name(item),
                                        recipe.result.1,
                                        if done == 1 { "" } else { "n" },
                                        done
                                    ));
                                }
                            }
                            None => ctx.out.push(format!(
                                "AI> CRAFT ERR no hay receta para {}",
                                items::name(item)
                            )),
                        }
                    }
                    None => ctx.out.push(format!("AI> ERR ítem desconocido: {}", tok)),
                }
            } else {
                ctx.out.push("AI> ERR uso: craft <ítem> [veces]".into());
            }
        }
        "grid_set" => {
            // Coloca ingredientes en la rejilla de fabricación (comodidad
            // de IA): los ítems salen del inventario. Celda 0..8 fila-mayor
            // (la pantalla de inventario usa 0..3 como 2x2; la mesa, 0..8).
            match (
                next_i32(&mut it),
                it.next(),
                it.next().and_then(|s| s.parse::<u8>().ok()),
            ) {
                (Some(cell), Some(tok), count_opt) if (0..=8).contains(&cell) => {
                    let count = count_opt.unwrap_or(1).clamp(1, items::MAX_STACK);
                    match items::parse(tok) {
                        Some(item) => {
                            if ctx.inventory.count_of(item) < count as u32 {
                                ctx.out.push(format!(
                                    "AI> GRID ERR no tienes {} x{} en el inventario",
                                    items::name(item),
                                    count
                                ));
                            } else {
                                // Lo que hubiera en la celda vuelve al
                                // inventario (las herramientas conservan
                                // su durabilidad, Fase 6; lo que no quepa,
                                // al suelo).
                                let old = ctx.craft_grid[cell as usize];
                                if !old.is_empty() {
                                    let left = ctx.inventory.add_slot(old);
                                    if left > 0 {
                                        let p = ctx.player.pos;
                                        ctx.drops.spawn_with_dur(
                                            vec3(p.x, p.y + 1.0, p.z),
                                            old.item,
                                            left,
                                            old.dur,
                                        );
                                    }
                                }
                                ctx.inventory.remove_item(item, count);
                                // Slot::of: las herramientas se crean con
                                // su durabilidad máxima (wiki Durability).
                                ctx.craft_grid[cell as usize] = Slot::of(item, count);
                                ctx.out.push(format!(
                                    "AI> OK grid_set {} = {} x{}",
                                    cell,
                                    items::name(item),
                                    count
                                ));
                            }
                        }
                        None => ctx.out.push(format!("AI> ERR ítem desconocido: {}", tok)),
                    }
                }
                _ => ctx.out
                    .push("AI> ERR uso: grid_set <0-8> <ítem> [cantidad]".into()),
            }
        }
        "grid_clear" => {
            // Vacía la rejilla devolviendo su contenido al inventario (las
            // herramientas conservan su durabilidad, Fase 6; lo que no
            // quepa se suelta junto al jugador).
            for s in ctx.craft_grid.iter_mut() {
                if !s.is_empty() {
                    let old = *s;
                    let left = ctx.inventory.add_slot(old);
                    if left > 0 {
                        let p = ctx.player.pos;
                        ctx.drops
                            .spawn_with_dur(vec3(p.x, p.y + 1.0, p.z), old.item, left, old.dur);
                    }
                    *s = Slot::EMPTY;
                }
            }
            ctx.out.push("AI> OK grid_clear".to_string());
        }
        "craft_output" => {
            // Clic izquierdo en la ranura de resultado (Fase 5): fabrica
            // una vez desde la rejilla. El tamaño de la rejilla depende de
            // la pantalla: inventario 2x2, mesa de trabajo 3x3.
            let size = match *ctx.screen {
                crate::menu::Screen::Inventory => 2,
                crate::menu::Screen::CraftingTable => 3,
                _ => 0,
            };
            if size == 0 {
                ctx.out.push(format!(
                    "AI> CRAFT_OUTPUT ERR la rejilla solo se usa con una pantalla de fabricación abierta (pantalla: {})",
                    ctx.screen.name()
                ));
            } else {
                let recipes = crafting::recipes();
                match crafting::craft_from_grid(ctx.craft_grid, size, &recipes) {
                    Some((item, count)) => {
                        let left = ctx.inventory.add(item, count);
                        if left > 0 {
                            let p = ctx.player.pos;
                            ctx.drops
                                .spawn(vec3(p.x, p.y + 1.0, p.z), item, left);
                        }
                        // Fase 18B (ROADMAP 18B §2; wiki Cake_2011):
                        // fabricar un pastel devuelve 3 cubos vacíos.
                        if item == items::CAKE {
                            crate::cake_return_buckets(ctx.inventory, ctx.drops, ctx.player.pos);
                        }
                        ctx.out.push(format!(
                            "AI> CRAFT_OUTPUT OK {} x{} al inventario (sobran {})",
                            items::name(item),
                            count,
                            left
                        ));
                    }
                    None => ctx.out.push(
                        "AI> CRAFT_OUTPUT ERR la rejilla no coincide con ninguna receta".to_string(),
                    ),
                }
            }
        }
        "interact" => {
            // Clic derecho sobre el bloque apuntado (wiki use/interact).
            // Fase 5: Crafting Table; Fase 7: Furnace; Fase 8: Bed (dormir
            // solo de noche, wiki Bed); Fase 11: Bucket (recoger/vaciar
            // fuentes de agua y lava, wiki Bucket); Fase 12C: Chest (GUI
            // de 27 ranuras, wiki Chest).
            match ctx.hit {
                Some(h) => {
                    let id = ctx.world.get(h.block.x, h.block.y, h.block.z);
                    // Fase 17B (wiki Jukebox): estado del jukebox
                    // ANTES del clic — el mensaje distingue insertar /
                    // eyectar / no-op.
                    let pre_juke = ctx
                        .jukeboxes
                        .get(&(h.block.x, h.block.y, h.block.z))
                        .cloned();
                    // Fase 15B (wiki Glass Bottle): "It is possible to
                    // pick up water for potions" — con Glass Bottle en
                    // la mano sobre agua se llena (prioridad sobre el
                    // cubo, como en la cadena de clic derecho física).
                    if crate::try_fill_bottle(
                        ctx.world,
                        ctx.player,
                        ctx.inventory,
                        *ctx.slot,
                        h,
                        ctx.drops,
                    ) {
                        ctx.out.push(format!(
                            "AI> OK interact: Glass Bottle llenada con agua de {} ({}, {}, {}) — la ranura ahora es {}",
                            blocks::name(id),
                            h.block.x,
                            h.block.y,
                            h.block.z,
                            items::name(ctx.inventory.selected(*ctx.slot).item)
                        ));
                    } else if crate::use_bucket(
                        ctx.world,
                        ctx.player,
                        ctx.inventory,
                        *ctx.slot,
                        h,
                        ctx.dim,
                    ) {
                        let now = items::name(ctx.inventory.selected(*ctx.slot).item);
                        ctx.out.push(format!(
                            "AI> OK interact: Bucket usado sobre {} ({}, {}, {}) — la ranura ahora es {}",
                            blocks::name(id),
                            h.block.x,
                            h.block.y,
                            h.block.z,
                            now
                        ));
                    } else if crate::use_flint_and_steel(
                        ctx.world,
                        ctx.inventory,
                        *ctx.slot,
                        h,
                        ctx.player.mode == crate::player::GameMode::Creative,
                        ctx.dim,
                    ) {
                        // Fase 13A (wiki Flint and Steel): el clic se
                        // consumió (coloca fuego o no pasa nada).
                        let fx = h.adjacent.x;
                        let fy = h.adjacent.y;
                        let fz = h.adjacent.z;
                        let placed = ctx.world.get(fx, fy, fz) == blocks::FIRE;
                        ctx.out.push(format!(
                            "AI> OK interact: Flint and Steel usado sobre {} ({}, {}, {}) — fuego en ({}, {}, {}): {}",
                            blocks::name(id),
                            h.block.x,
                            h.block.y,
                            h.block.z,
                            fx,
                            fy,
                            fz,
                            if placed { "sí" } else { "no" }
                        ));
                    } else if crate::try_interact(
                        ctx.world,
                        h,
                        ctx.screen,
                        ctx.open_furnace,
                        ctx.open_chest,
                        ctx.open_enchant,
                        ctx.open_brewing,
                        ctx.jukeboxes,
                        ctx.time,
                        ctx.spawn,
                        ctx.inventory,
                        *ctx.slot,
                        ctx.player.mode == crate::player::GameMode::Creative,
                        ctx.mobs,
                        ctx.drops,
                        ctx.player,
                    ) {
                        let msg = if id == blocks::FURNACE {
                            format!(
                                "AI> OK interact: Furnace ({}, {}, {}) abierta (GUI de fundición)",
                                h.block.x, h.block.y, h.block.z
                            )
                        } else if id == blocks::BREWING_STAND {
                            // Fase 15B (wiki Brewing Stand): GUI de 1
                            // reactivo + 3 botellas.
                            format!(
                                "AI> OK interact: Brewing Stand ({}, {}, {}) abierta (GUI de 1 reactivo + 3 botellas)",
                                h.block.x, h.block.y, h.block.z
                            )
                        } else if id == blocks::CHEST {
                            format!(
                                "AI> OK interact: Chest ({}, {}, {}) abierta (GUI de 27 ranuras)",
                                h.block.x, h.block.y, h.block.z
                            )
                        } else if id == blocks::JUKEBOX {
                            // Fase 17B (wiki Jukebox): el clic insertó
                            // un disco (reproducción silenciosa) o
                            // eyectó el que hubiera dentro.
                            let pos = (h.block.x, h.block.y, h.block.z);
                            match (&pre_juke, ctx.jukeboxes.get(&pos)) {
                                (None, Some(st)) => format!(
                                    "AI> OK interact: Jukebox ({}, {}, {}) — {} insertado: reproduciendo (reproducción SILENCIOSA, one-shot)",
                                    h.block.x, h.block.y, h.block.z, items::name(st.disc)
                                ),
                                (Some(_), None) => format!(
                                    "AI> OK interact: Jukebox ({}, {}, {}) — disco eyectado como ítem (wiki Jukebox: «stop the music and eject the disc»)",
                                    h.block.x, h.block.y, h.block.z
                                ),
                                _ => format!(
                                    "AI> OK interact: Jukebox ({}, {}, {}) — no-op (vacío y sin disco en la mano)",
                                    h.block.x, h.block.y, h.block.z
                                ),
                            }
                        } else if id == blocks::BED {
                            // Fase 14B (wiki Bed): en el Nether/End la
                            // cama explotó; en el Overworld se durmió.
                            if ctx.dim == crate::world::Dim::Nether
                                || ctx.dim == crate::world::Dim::End
                            {
                                let where_ = if ctx.dim == crate::world::Dim::Nether {
                                    "the Nether"
                                } else {
                                    "The End"
                                };
                                format!(
                                    "AI> OK interact: Bed ({}, {}, {}) — ¡EXPLOSIÓN en {}! (wiki Bed: las camas explotan al intentar dormir fuera del Overworld); la cama quedó como ítem recogible",
                                    h.block.x, h.block.y, h.block.z, where_
                                )
                            } else {
                                format!(
                                    "AI> OK interact: Bed ({}, {}, {}) — se duerme: el ciclo avanza al alba (tick 0) y el spawn pasa a la cama",
                                    h.block.x, h.block.y, h.block.z
                                )
                            }
                        } else if blocks::is_redstone_component(id)
                            || blocks::is_door(id)
                            || id == blocks::REDSTONE_ORE
                            || id == blocks::GLOWING_REDSTONE_ORE
                        {
                            // Fase 12: el mecanismo ya conmutó dentro de
                            // try_interact (palanca/botón/puerta/repetidor/
                            // mineral); el estado se verifica con
                            // `redstone info`.
                            format!(
                                "AI> OK interact: {} conmutado ({}, {}, {})",
                                blocks::name(id),
                                h.block.x,
                                h.block.y,
                                h.block.z
                            )
                        } else if blocks::is_end_portal_frame(id) {
                            // Fase 14A (wiki Eye of Ender / End Portal
                            // Frame): el clic INSERTÓ el ojo en el
                            // marco; si el anillo de 12 quedó completo,
                            // el interior 2x2 se convirtió en End
                            // Portal. El anillo candidates cuyo origen
                            // está a ≤3 del marco; su interior vive a
                            // ≤2 del marco mismo.
                            let mut activated = false;
                            for dz in -2..=2i32 {
                                for dx in -2..=2i32 {
                                    if ctx.world
                                        .get(h.block.x + dx,
                                             h.block.y,
                                             h.block.z + dz)
                                        == blocks::END_PORTAL
                                    {
                                        activated = true;
                                    }
                                }
                            }
                            format!(
                                "AI> OK interact: End Portal Frame ({}, {}, {}) — ojo de Ender insertado{}",
                                h.block.x,
                                h.block.y,
                                h.block.z,
                                if activated {
                                    " — ¡ANILLO COMPLETO: el interior 2x2 es End Portal (portal ACTIVADO)!"
                                } else {
                                    ""
                                }
                            )
                        } else {
                            "AI> OK interact: Crafting Table abierta (rejilla 3x3)".to_string()
                        };
                        ctx.out.push(msg);
                    } else if id == blocks::BED {
                        ctx.out.push(format!(
                            "AI> OK interact: Bed ({}, {}, {}) — de día no se puede dormir (wiki: ventana 12542..=23459)",
                            h.block.x, h.block.y, h.block.z
                        ));
                    } else if id == blocks::CAKE {
                        // Fase 18B (ROADMAP 18B §5; wiki Cake_2011):
                        // clic derecho sobre un pastel COLOCADO come
                        // una porción — igual que la cadena física
                        // (`try_eat_cake`): funciona con el ítem que
                        // haya en la mano (el pastel NO se come en la
                        // mano, por eso no pasa por `eat_selected`).
                        let creative = ctx.player.mode == GameMode::Creative;
                        if ctx.food.eat_cake_slice(creative) {
                            let v = ctx.world.variant_at(h.block.x, h.block.y, h.block.z);
                            let cur = if v == 0 { 6 } else { v };
                            let left = cur.saturating_sub(1);
                            if left == 0 {
                                // Última porción: el pastel desaparece
                                // sin drops (variant se borra sola).
                                ctx.world.set(h.block.x, h.block.y, h.block.z, blocks::AIR);
                                ctx.out.push(format!(
                                    "AI> OK interact: Cake ({}, {}, {}) — última porción comida, el pastel ha desaparecido",
                                    h.block.x, h.block.y, h.block.z
                                ));
                            } else {
                                ctx.world.set_variant(h.block.x, h.block.y, h.block.z, left);
                                ctx.out.push(format!(
                                    "AI> OK interact: Cake ({}, {}, {}) — porción comida ({} restantes)",
                                    h.block.x, h.block.y, h.block.z, left
                                ));
                            }
                        } else {
                            ctx.out.push(format!(
                                "AI> EAT ERR hambre llena ({}/{}): en supervivencia no se puede comer con el hambre llena (wiki Food)",
                                ctx.food.food,
                                crate::food::MAX_FOOD
                            ));
                        }
                    } else {
                        // Fase 16C (wiki Bone_Meal_2011 / Melon_Seeds_
                        // 2011): con bone meal o semillas de melón en
                        // la mano, el clic intenta el uso de granja —
                        // mismo paso que la cadena física de clic
                        // derecho (try_farm_use_p, cuerpo compartido).
                        let sel_item = ctx.inventory.selected(*ctx.slot).item;
                        let sky = if ctx.dim == crate::world::Dim::End {
                            crate::END_AMBIENT_SKY
                        } else {
                            ctx.time.internal_sky()
                        };
                        // Fase 18A (ROADMAP 18A §3.1/§3.2): la cadena de
                        // IA replica la física — azadas (ara) y semillas
                        // de trigo (plantan) pasan por el mismo cuerpo
                        // compartido `try_farm_use_p`.
                        if (sel_item == items::BONE_MEAL
                            || sel_item == items::MELON_SEEDS
                            || sel_item == items::WHEAT_SEEDS
                            // Fase 19 (ROADMAP 19 §3.4): las semillas
                            // de calabaza pasan por el mismo cuerpo
                            // compartido que las de melón.
                            || sel_item == items::PUMPKIN_SEEDS
                            || items::is_hoe(sel_item))
                            && crate::try_farm_use_p(
                                ctx.world,
                                ctx.player,
                                ctx.inventory,
                                *ctx.slot,
                                ctx.frame,
                                sky,
                                h,
                                sel_item,
                            )
                        {
                            ctx.out.push(format!(
                                "AI> OK interact: {} usado sobre {} ({}, {}, {})",
                                items::name(sel_item),
                                blocks::name(id),
                                h.block.x,
                                h.block.y,
                                h.block.z
                            ));
                        } else {
                            ctx.out.push(format!(
                                "AI> OK interact {} (sin interfaz todavía)",
                                blocks::name(id)
                            ));
                        }
                    }
                }
                None => ctx.out
                    .push("AI> INTERACT ERR no hay bloque en el alcance".to_string()),
            }
        }
        "light" => {
            // Fase 8 (wiki Light): nivel de luz FINAL en una celda +
            // desglose (cielo geométrica, bloque e interna).
            match (next_i32(&mut it), next_i32(&mut it), next_i32(&mut it)) {
                (Some(x), Some(y), Some(z)) => {
                    // Fase 14A: misma lógica dimension-aware que STATE
                    // (Boot::internal_sky): el End usa la constante tenue.
                    let internal = if ctx.dim == crate::world::Dim::End {
                        crate::END_AMBIENT_SKY
                    } else {
                        ctx.time.internal_sky()
                    };
                    let sky = ctx.world.sky_light_at(x, y, z);
                    let blk = ctx.world.block_light_at(x, y, z);
                    let final_l = ctx.world.light_at(x, y, z, internal);
                    ctx.out.push(format!(
                        "AI> LIGHT ({}, {}, {}) final={} sky={} block={} internal={}",
                        x, y, z, final_l, sky, blk, internal
                    ));
                }
                _ => ctx.out.push("AI> ERR uso: light <x> <y> <z>".into()),
            }
        }
        "food" => {
            // Fase 9 (wiki Food/Hunger): estado de comida.
            //   food               -> hambre/saturación/agotamiento actuales.
            //   food set <n> [sat] -> fija el hambre (0..20) y opcionalmente
            //                         la saturación; el agotamiento y los
            //                         temporizadores se reinician (las
            //                         pruebas quedan deterministas).
            match it.next().unwrap_or("") {
                "" => ctx.out.push(format!(
                    "AI> FOOD {} sat={:.1} exh={:.2}",
                    ctx.food.food, ctx.food.saturation, ctx.food.exhaustion
                )),
                "set" => match next_i32(&mut it) {
                    Some(n) => {
                        let sat = next_f32(&mut it);
                        ctx.food.set(n, sat);
                        ctx.out.push(format!(
                            "AI> OK food set {} sat={:.1}",
                            ctx.food.food, ctx.food.saturation
                        ));
                    }
                    None => {
                        ctx.out
                            .push("AI> ERR uso: food set <0..20> [saturación]".into())
                    }
                },
                other => ctx.out.push(format!(
                    "AI> ERR subcomando desconocido: {} (usa food | food set <n> [sat])",
                    other
                )),
            }
        }
        "eat" => {
            // Fase 9 (wiki Food): comer = clic derecho con comida en la
            // mano. `eat` come la ranura seleccionada; `eat <ítem>` busca
            // el ítem en la hotbar (1-9), lo selecciona y come.
            match it.next() {
                None => eat_selected(ctx),
                Some(tok) => match items::parse(tok) {
                    Some(item) => {
                        match (0..crate::inventory::HOTBAR_SLOTS)
                            .find(|&i| ctx.inventory.get(i).item == item)
                        {
                            Some(i) => {
                                *ctx.slot = i;
                                eat_selected(ctx);
                            }
                            None => ctx.out.push(format!(
                                "AI> EAT ERR {} no está en la hotbar (ranuras 1-9)",
                                items::name(item)
                            )),
                        }
                    }
                    None => ctx.out
                        .push(format!("AI> ERR ítem desconocido: {}", tok)),
                },
            }
        }
        "furnace" => {
            // Comandos del horno (Fase 7; wiki Furnace):
            //   furnace <x> <y> <z> set <input|fuel|output> <ítem> [cant]
            //   furnace <x> <y> <z> take <input|fuel|output>
            //   furnace <x> <y> <z> tick <n>
            //   furnace <x> <y> <z> get
            //   furnace_tick_all <n>  (ticks de TODOS los hornos)
            let first = it.next().unwrap_or("");
            match first {
                "tick_all" => {
                    let n = next_u32(&mut it).unwrap_or(1).min(20000);
                    for _ in 0..n {
                        for f in ctx.furnaces.values_mut() {
                            f.tick();
                        }
                    }
                    ctx.out.push(format!("AI> OK furnace_tick_all {} ticks ({} hornos)", n, ctx.furnaces.len()));
                }
                _ => {
                    // Forma con posición: furnace <x> <y> <z> <sub> ...
                    // El primer token (`first`, ya consumido) es la coord x.
                    let pos = (
                        first.parse::<i32>().ok(),
                        next_i32(&mut it),
                        next_i32(&mut it),
                    );
                    match pos {
                        (Some(x), Some(y), Some(z)) => {
                            match it.next().unwrap_or("") {
                                "set" => {
                                    let slot_idx = match it.next().unwrap_or("") {
                                        "input" | "0" => crate::furnace::SLOT_INPUT,
                                        "fuel" | "1" => crate::furnace::SLOT_FUEL,
                                        "output" | "2" => crate::furnace::SLOT_OUTPUT,
                                        other => {
                                            ctx.out.push(format!(
                                                "AI> ERR ranura desconocida: {} (usa input|fuel|output)",
                                                other
                                            ));
                                            return;
                                        }
                                    };
                                    match it.next() {
                                        Some(tok) => match items::parse(tok) {
                                            Some(item) => {
                                                let mut count = next_u32(&mut it)
                                                    .unwrap_or(1)
                                                    .max(1)
                                                    .min(items::max_stack(item) as u32)
                                                    as u8;
                                                if items::tool_info(item).is_some() {
                                                    count = 1; // las herramientas no se apilan
                                                }
                                                let f = ctx.furnaces
                                                    .entry((x, y, z))
                                                    .or_insert_with(crate::furnace::FurnaceState::new);
                                                // Las herramientas entran con su
                                                // durabilidad máxima (wiki Durability).
                                                let dur = if items::tool_info(item).is_some() {
                                                    items::max_durability(item)
                                                } else {
                                                    0
                                                };
                                                f.slots[slot_idx] = crate::inventory::Slot {
                                                    item,
                                                    count,
                                                    dur,
                                                ench: 0,
                                                };
                                                ctx.out.push(format!(
                                                    "AI> OK furnace set ({},{},{}) {} = {} x{}",
                                                    x, y, z,
                                                    ["input", "fuel", "output"][slot_idx],
                                                    items::name(item),
                                                    count
                                                ));
                                                // Aviso (wiki Fuel): el ítem
                                                // no arde en el horno.
                                                if slot_idx == crate::furnace::SLOT_FUEL
                                                    && !crate::furnace::is_fuel(item)
                                                {
                                                    ctx.out.push(format!(
                                                        "AI> AVISO {} no es combustible",
                                                        items::name(item)
                                                    ));
                                                }
                                            }
                                            None => ctx.out.push(format!(
                                                "AI> ERR ítem desconocido: {}",
                                                tok
                                            )),
                                        },
                                        None => ctx.out.push(
                                            "AI> ERR uso: furnace <x> <y> <z> set <input|fuel|output> <ítem> [cantidad]".into(),
                                        ),
                                    }
                                }
                                "take" => {
                                    let slot_idx = match it.next().unwrap_or("") {
                                        "input" | "0" => crate::furnace::SLOT_INPUT,
                                        "fuel" | "1" => crate::furnace::SLOT_FUEL,
                                        "output" | "2" => crate::furnace::SLOT_OUTPUT,
                                        other => {
                                            ctx.out.push(format!(
                                                "AI> ERR ranura desconocida: {}",
                                                other
                                            ));
                                            return;
                                        }
                                    };
                                    match ctx.furnaces.get_mut(&(x, y, z)) {
                                        Some(f) => {
                                            let s = f.slots[slot_idx];
                                            if s.is_empty() {
                                                ctx.out.push(format!(
                                                    "AI> OK furnace take ({},{},{}) {}: vacío",
                                                    x, y, z,
                                                    ["input", "fuel", "output"][slot_idx]
                                                ));
                                            } else {
                                                f.slots[slot_idx] = crate::inventory::Slot::EMPTY;
                                                let left = ctx.inventory.add(s.item, s.count);
                                                if left > 0 {
                                                    let p = ctx.player.pos;
                                                    ctx.drops.spawn_with_dur(
                                                        vec3(p.x, p.y + 1.0, p.z),
                                                        s.item,
                                                        left,
                                                        s.dur,
                                                    );
                                                }
                                                ctx.out.push(format!(
                                                    "AI> OK furnace take ({},{},{}) {}: {} x{} (sobran {})",
                                                    x, y, z,
                                                    ["input", "fuel", "output"][slot_idx],
                                                    items::name(s.item),
                                                    s.count,
                                                    left
                                                ));
                                            }
                                        }
                                        None => ctx.out.push(format!(
                                            "AI> ERR furnace take ({},{},{}) no existe",
                                            x, y, z
                                        )),
                                    }
                                }
                                "tick" => {
                                    let n = next_u32(&mut it).unwrap_or(1).min(20000);
                                    match ctx.furnaces.get_mut(&(x, y, z)) {
                                        Some(f) => {
                                            for _ in 0..n {
                                                f.tick();
                                            }
                                            ctx.out.push(format!(
                                                "AI> OK furnace tick ({},{},{}) x{}: burn={}/{} cook={}",
                                                x, y, z, n, f.burn, f.burn_max, f.cook
                                            ));
                                        }
                                        None => ctx.out.push(format!(
                                            "AI> ERR furnace tick ({},{},{}) no existe",
                                            x, y, z
                                        )),
                                    }
                                }
                                "get" => match ctx.furnaces.get(&(x, y, z)) {
                                    Some(f) => {
                                        let parts: Vec<String> = ["input", "fuel", "output"]
                                            .iter()
                                            .enumerate()
                                            .map(|(i, nm)| {
                                                let s = f.slots[i];
                                                if s.is_empty() {
                                                    format!("{}=empty", nm)
                                                } else {
                                                    format!("{}={}x{}", nm, items::name(s.item), s.count)
                                                }
                                            })
                                            .collect();
                                        ctx.out.push(format!(
                                            "AI> OK furnace get ({},{},{}) {} burn={} burn_max={} cook={}/{}",
                                            x, y, z,
                                            parts.join(" "),
                                            f.burn,
                                            f.burn_max,
                                            f.cook,
                                            crate::furnace::SMELT_TICKS
                                        ));
                                    }
                                    None => ctx.out.push(format!(
                                        "AI> OK furnace get ({},{},{}) empty",
                                        x, y, z
                                    )),
                                },
                                other => ctx.out.push(format!(
                                    "AI> ERR subcomando desconocido: {} (usa set|take|tick|get)",
                                    other
                                )),
                            }
                        }
                        _ => ctx.out.push(
                            "AI> ERR uso: furnace <x> <y> <z> <set|take|tick|get> ... | furnace_tick_all <n>".into(),
                        ),
                    }
                }
            }
        }
        "tp" => {
            if let (Some(x), Some(y), Some(z)) =
                (next_f32(&mut it), next_f32(&mut it), next_f32(&mut it))
            {
                ctx.player.pos = vec3(x, y, z);
                ctx.player.vel = vec3(0.0, 0.0, 0.0);
                ctx.out.push(format!("AI> OK tp ({}, {}, {})", x, y, z));
            } else {
                ctx.out.push("AI> ERR uso: tp <x> <y> <z>".into());
            }
        }
        "biome" => {
            // Mejora 5: bioma en (x,z) o en la posición del jugador.
            let x = next_i32(&mut it);
            let z = next_i32(&mut it);
            let (x, z) = match (x, z) {
                (Some(x), Some(z)) => (x, z),
                (None, None) => (
                    ctx.player.pos.x.floor() as i32,
                    ctx.player.pos.z.floor() as i32,
                ),
                _ => {
                    ctx.out.push("AI> ERR uso: biome [x z]".into());
                    return;
                }
            };
            let b = ctx.world.biome_at(x, z);
            ctx.out.push(format!(
                "AI> BIOME {} ({}) at ({}, {})",
                b.name(),
                b.label(),
                x,
                z
            ));
        }
        "locate" => {
            // Mejora 5: localiza la aldea/mina/stronghold más cercana.
            let token = it.next().unwrap_or("");
            let p = ctx.player.pos;
            let dist = |x: i32, z: i32| {
                let dx = (x as f32 - p.x) as f64;
                let dz = (z as f32 - p.z) as f64;
                dx * dx + dz * dz
            };
            match crate::ai::normalize_name(token).as_str() {
                "village" | "aldea" => {
                    let best = ctx
                        .world
                        .villages
                        .iter()
                        .copied()
                        .min_by(|a, b| dist(a.0, a.1).partial_cmp(&dist(b.0, b.1)).unwrap());
                    match best {
                        Some((x, z)) => ctx.out.push(format!(
                            "AI> LOCATE village ({}, {}) surface_y~{}",
                            x,
                            z,
                            ctx.world.height_at(x.max(0) as usize, z.max(0) as usize) + 1
                        )),
                        None => ctx.out.push("AI> LOCATE village none".into()),
                    }
                }
                "mineshaft" | "mina" | "mine" => {
                    let best = ctx
                        .world
                        .mineshafts
                        .iter()
                        .copied()
                        .min_by(|a, b| dist(a.0, a.1).partial_cmp(&dist(b.0, b.1)).unwrap());
                    match best {
                        Some((x, z)) => ctx.out.push(format!(
                            "AI> LOCATE mineshaft ({}, {}) surface_y~{}",
                            x,
                            z,
                            ctx.world.height_at(x.max(0) as usize, z.max(0) as usize) + 1
                        )),
                        None => ctx.out.push("AI> LOCATE mineshaft none".into()),
                    }
                }
                "stronghold" | "fortaleza" => match ctx.world.nearest_stronghold(p.x as i32, p.z as i32) {
                    Some([x, y, z]) => ctx
                        .out
                        .push(format!("AI> LOCATE stronghold ({}, {}, {})", x, y, z)),
                    None => ctx.out.push("AI> LOCATE stronghold none".into()),
                },
                _ => ctx
                    .out
                    .push("AI> ERR uso: locate <village|mineshaft|stronghold>".into()),
            }
        }
        "stronghold" => {
            // Fase 14A (wiki Stronghold): el stronghold es un laberinto
            // de Stone Brick con una sala del portal del End. El comando
            // reporta el centro de la sala del portal del stronghold MÁS
            // CERCANO al jugador y la y del anillo del portal (el suelo
            // del stronghold es cy; el anillo de marcos vive en cy+1).
            // El jugador puede de ahí `tp` a la sala y usar `interact`
            // con el Eye of Ender para activar el portal.
            if ctx.world.strongholds.is_empty() {
                ctx.out.push(
                    "AI> STRONGHOLD none (esta dimensión no tiene strongholds)".into(),
                );
            } else {
                let p = ctx.player.pos;
                match ctx.world.nearest_stronghold(p.x as i32, p.z as i32) {
                    Some([cx, cy, cz]) => ctx.out.push(format!(
                        "AI> STRONGHOLD center=({}, {}, {}) portal_y={}",
                        cx,
                        cy,
                        cz,
                        cy + 1
                    )),
                    None => ctx.out.push("AI> STRONGHOLD none".into()),
                }
            }
        }
        "get" => {
            // Fase 15A (ROADMAP 15A §8): `get ench` lista los
            // encantamientos del ítem de la ranura seleccionada (no
            // consume coordenadas).
            let first = it.next().unwrap_or("");
            if matches!(normalize_name(first).as_str(), "ench" | "enchantment" | "enchantments") {
                let sel = ctx.inventory.selected(*ctx.slot);
                if sel.is_empty() {
                    ctx.out.push("AI> GET ench: la ranura seleccionada está vacía".into());
                } else {
                    let list = crate::enchant::describe(sel.ench);
                    if list.is_empty() {
                        ctx.out.push(format!(
                            "AI> GET ench {}: sin encantamientos",
                            items::name(sel.item)
                        ));
                    } else {
                        ctx.out.push(format!(
                            "AI> GET ench {}: {}",
                            items::name(sel.item),
                            list.join(", ")
                        ));
                    }
                }
            } else if let Ok(x) = first.parse::<i32>() {
                if let (Some(y), Some(z)) = (next_i32(&mut it), next_i32(&mut it)) {
                    let id = ctx.world.get(x, y, z);
                    ctx.out.push(format!(
                        "AI> GET ({}, {}, {}) = {} ({})",
                        x,
                        y,
                        z,
                        blocks::name(id),
                        id
                    ));
                } else {
                    ctx.out.push("AI> ERR uso: get <x> <y> <z>".into());
                }
            } else {
                ctx.out.push("AI> ERR uso: get <x> <y> <z> | get ench".into());
            }
        }
        // --- Fase 15A (wiki Experience): gestión de la experiencia.
        // `xp get` / `xp set <puntos>` / `xp give <puntos>`. ---
        "xp" => {
            match it.next().unwrap_or("") {
                "get" => ctx.out.push(format!(
                    "AI> OK xp {} (nivel {})",
                    ctx.player.xp,
                    ctx.player.level()
                )),
                "set" => match next_u32(&mut it) {
                    Some(n) => {
                        ctx.player.xp = n;
                        ctx.out.push(format!(
                            "AI> OK xp = {} (nivel {})",
                            n,
                            ctx.player.level()
                        ));
                    }
                    None => ctx.out.push("AI> ERR uso: xp set <puntos>".into()),
                },
                "give" => match next_u32(&mut it) {
                    Some(n) => {
                        ctx.player.add_xp(n);
                        ctx.out.push(format!(
                            "AI> OK xp +{} → {} (nivel {})",
                            n,
                            ctx.player.xp,
                            ctx.player.level()
                        ));
                    }
                    None => ctx.out.push("AI> ERR uso: xp give <puntos>".into()),
                },
                _ => ctx.out.push("AI> ERR uso: xp get|set <n>|give <puntos>".into()),
            }
        }
        // --- Fase 15A (ROADMAP 15A §8): `enchant force <nombre>
        // <poder>` aplica un encantamiento DIRECTO al ítem de la
        // ranura seleccionada (soporte de test/creativo, documentado:
        // no pasa por la mesa ni cobra niveles). Los nombres con
        // espacios van con guion bajo ("bane_of_arthropods"). ---
        "enchant" => {
            if it.next().unwrap_or("") != "force" {
                ctx.out.push("AI> ERR uso: enchant force <nombre> <poder>".into());
                return;
            }
            let (tok, poder) = match (it.next(), next_u32(&mut it)) {
                (Some(t), Some(p)) => (t, p),
                _ => {
                    ctx.out.push("AI> ERR uso: enchant force <nombre> <poder>".into());
                    return;
                }
            };
            let want = normalize_name(tok);
            let kind = (0..crate::enchant::ENCH_COUNT).find(|k| {
                normalize_name(crate::enchant::NAMES[*k]) == want
            });
            let Some(k) = kind else {
                ctx.out.push(format!("AI> ERR encantamiento desconocido: {}", tok));
                return;
            };
            let slot = *ctx.slot;
            let sel = ctx.inventory.selected(slot);
            if sel.is_empty() || !crate::enchant::enchantable(sel.item) {
                ctx.out.push("AI> ERR la ranura no tiene un ítem encantable".into());
                return;
            }
            // Respeta la categoría del ítem (wiki "Enchantable item"):
            // espada → armas; pico/hacha/pala → herramientas.
            let Some(cat) = crate::enchant::category_of(sel.item) else {
                unreachable!("enchantable checked above");
            };
            if !cat.contains(&k) {
                ctx.out.push(format!(
                    "AI> ERR {} no encanta en {}",
                    crate::enchant::NAMES[k],
                    items::name(sel.item)
                ));
                return;
            }
            let power = poder.min(crate::enchant::MAX_LEVEL[k] as u32) as u8;
            ctx.inventory.slots[slot].ench = crate::enchant::set(sel.ench, k, power);
            ctx.out.push(format!(
                "AI> OK enchant force {} {} → {}",
                tok,
                power,
                items::name(sel.item)
            ));
        }
        "set" => {
            if let (Some(x), Some(y), Some(z), Some(tok)) =
                (next_i32(&mut it), next_i32(&mut it), next_i32(&mut it), it.next())
            {
                match parse_block(tok) {
                    Some(id) => {
                        // Fase 18A: validación de límites — fuera del
                        // mundo, `World::set` es un NO-OP silencioso;
                        // el comando lo reporta como ERROR (un «SET
                        // OK» mentira era la trampa que hundió el
                        // §40 del probe con el jugador junto a un
                        // borde del mundo).
                        if x < 0
                            || y < 0
                            || z < 0
                            || x >= crate::world::WORLD_SIZE_X as i32
                            || y >= crate::world::WORLD_HEIGHT as i32
                            || z >= crate::world::WORLD_SIZE_Z as i32
                        {
                            ctx.out.push(format!(
                                "AI> SET ERR ({}, {}, {}) fuera del mundo (x 0..{}, y 0..{}, z 0..{})",
                                x,
                                y,
                                z,
                                crate::world::WORLD_SIZE_X as i32 - 1,
                                crate::world::WORLD_HEIGHT as i32 - 1,
                                crate::world::WORLD_SIZE_Z as i32 - 1
                            ));
                        } else {
                            ctx.world.set(x, y, z, id);
                            // Fase 21B (ROADMAP 21B §3.8): trampilla y
                            // portón se escriben con variante 0 POR
                            // DEFECTO (trampilla = cara suelo cerrada;
                            // portón = eje X cerrado) — pisa cualquier
                            // entrada heredada de un bloque previo con
                            // variante en la celda.
                            if id == blocks::TRAPDOOR || id == blocks::FENCE_GATE {
                                ctx.world.set_variant(x, y, z, 0);
                            }
                            ctx.out.push(format!(
                                "AI> SET OK ({}, {}, {}) = {}",
                                x,
                                y,
                                z,
                                blocks::name(id)
                            ));
                        }
                    }
                    None => ctx.out
                        .push(format!("AI> ERR bloque desconocido: {}", tok)),
                }
            } else {
                ctx.out
                    .push("AI> ERR uso: set <x> <y> <z> <bloque>".into());
            }
        }
        "variant" => {
            // Fase 16E (wiki Stairs_2011 / Slab_2011): lectura de la
            // variante (orientación de escalera 0..3 / mitad de losa
            // 0..1) de una celda. `none` si la celda no la necesita.
            if let (Some(x), Some(y), Some(z)) =
                (next_i32(&mut it), next_i32(&mut it), next_i32(&mut it))
            {
                if ctx.world.variants.contains_key(&(x, y, z)) {
                    ctx.out.push(format!(
                        "AI> OK variant ({}, {}, {}) = {}",
                        x,
                        y,
                        z,
                        ctx.world.variant_at(x, y, z)
                    ));
                } else {
                    ctx.out.push(format!(
                        "AI> OK variant ({}, {}, {}) = none",
                        x, y, z
                    ));
                }
            } else {
                ctx.out.push("AI> ERR uso: variant <x> <y> <z>".into());
            }
        }
        "screenshot" => {
            if let Some(path) = it.next() {
                *ctx.pending_shot = Some(path.to_string());
                ctx.out.push(format!("AI> SHOT pendiente: {}", path));
            } else {
                ctx.out.push("AI> ERR uso: screenshot <ruta.png>".into());
            }
        }
        "frames" => {
            if let Some(tok) = it.next() {
                match tok.parse::<u32>() {
                    Ok(n) => {
                        let n = n.max(1);
                        *ctx.pending_frames =
                            Some((n, format!("FRAMES OK esperados {}", n)));
                    }
                    Err(_) => ctx.out.push(format!("AI> ERR número entero inválido: {}", tok)),
                }
            } else {
                ctx.out.push("AI> ERR uso: frames <n>".into());
            }
        }
        "assert_block" => {
            if let (Some(x), Some(y), Some(z), Some(tok)) =
                (next_i32(&mut it), next_i32(&mut it), next_i32(&mut it), it.next())
            {
                let want = if normalize_name(tok) == "air" {
                    blocks::AIR
                } else {
                    match parse_block(tok) {
                        Some(id) => id,
                        None => {
                            ctx.out
                                .push(format!("AI> ERR bloque desconocido: {}", tok));
                            return;
                        }
                    }
                };
                let got = ctx.world.get(x, y, z);
                pass_fail(
                    ctx.out,
                    &format!(
                        "assert_block ({}, {}, {}) = {}",
                        x,
                        y,
                        z,
                        blocks::name(want)
                    ),
                    got == want,
                );
            } else {
                ctx.out.push("AI> ERR uso: assert_block <x> <y> <z> <bloque|air>".into());
            }
        }
        "assert_looking" => {
            let tok = it.next().unwrap_or("any");
            let n = normalize_name(tok);
            let ok = match ctx.hit {
                None => n == "none" || n == "null",
                Some(h) => {
                    let id = ctx.world.get(h.block.x, h.block.y, h.block.z);
                    n == "any" || normalize_name(blocks::name(id)) == n
                }
            };
            pass_fail(ctx.out, &format!("assert_looking {}", tok), ok);
        }
        "assert_on_ground" => {
            pass_fail(ctx.out, "assert_on_ground", ctx.player.on_ground)
        }
        "assert_flying" => {
            let want = match it.next().map(|t| normalize_name(t)) {
                Some(w) => w == "on" || w == "true",
                None => ctx.player.flying,
            };
            pass_fail(ctx.out, &format!("assert_flying={}", want), ctx.player.flying == want);
        }
        "sens" => {
            if let Some(tok) = it.next() {
                if let Ok(m) = tok.parse::<f32>() {
                    *ctx.sens_mult = m.clamp(0.1, 10.0);
                } else {
                    ctx.out.push(format!("AI> ERR multiplicador inválido: {}", tok));
                }
            }
            ctx.out.push(format!("AI> SENS {:.2}", *ctx.sens_mult));
        }
        "damage" => match next_i32(&mut it) {
            Some(n) => {
                ctx.player.damage(n);
                ctx.out.push(format!(
                    "AI> OK damage {} (vida={})",
                    n, ctx.player.health
                ));
            }
            None => ctx.out.push("AI> ERR uso: damage <hp>".into()),
        },
        "heal" => {
            let n = next_i32(&mut it).unwrap_or(crate::player::MAX_HEALTH);
            ctx.player.heal(n);
            ctx.out.push(format!("AI> OK heal (vida={})", ctx.player.health));
        }
        "kill" => {
            // Fase 17C (wiki Kill 2011): «Inflicts 1000 damage points
            // (500 hearts is utterly unsurvivable even when wearing a
            // full set of diamond armor) to the user, killing them and
            // returning them to their spawn point. This does not work
            // in Creative mode. Due to the amount of damage, worn armor
            // is always destroyed.» damage(1000) lo cubre TODO: en
            // supervivencia vida→0 (dead=true) y wear_armor(1000) ROMPE
            // todas las piezas (durabilidad máx < 1000); en creativo
            // damage() es no-op -> ERR fiel. El «returning to spawn» es
            // el flujo muerte→respawn normal (Espacio / `respawn`);
            // hardcore deriva a game over (Fase 17A).
            if ctx.player.mode == GameMode::Creative {
                ctx.out.push(
                    "AI> ERR kill: no funciona en modo creativo (wiki Kill)"
                        .to_string(),
                );
            } else if ctx.player.dead {
                ctx.out
                    .push("AI> ERR kill: el jugador ya está muerto".to_string());
            } else {
                ctx.player.damage(1000);
                ctx.out.push(format!(
                    "AI> OK kill (vida={}, muerto={})",
                    ctx.player.health, ctx.player.dead
                ));
            }
        }
        "respawn" => {
            // Fase 17A (wiki Hardcore): «differing primarily by the lack
            // of the abilities to respawn» — en hardcore NO hay respawn:
            // la muerte lleva a la pantalla de fin de juego (main.rs).
            if ctx.hardcore {
                ctx.out.push(
                    "AI> ERR respawn: mundo hardcore — no hay respawn".to_string(),
                );
            } else {
                if ctx.player.dead {
                    let pos = ctx.player.pos;
                    crate::drops::scatter_death_drops(
                        ctx.drops,
                        ctx.inventory,
                        ctx.craft_grid,
                        &mut ctx.player.armor,
                        pos,
                        ctx.dim,
                    );
                }
                ctx.player.respawn(*ctx.spawn);
                ctx.out.push(format!(
                    "AI> OK respawn ({:.1}, {:.1}, {:.1}) vida={}",
                    ctx.player.pos.x, ctx.player.pos.y, ctx.player.pos.z,
                    ctx.player.health
                ));
            }
        }
        "assert_health" => match next_i32(&mut it) {
            Some(want) => pass_fail(
                ctx.out,
                &format!("assert_health {}", want),
                ctx.player.health == want,
            ),
            None => ctx.out.push("AI> ERR uso: assert_health <hp>".into()),
        },
        "difficulty" => {
            // Mejora 2 (wiki Difficulty): consulta/cambia la dificultad.
            match it.next().unwrap_or("get") {
                "get" => ctx
                    .out
                    .push(format!("AI> DIFFICULTY {}", ctx.player.difficulty.name())),
                "cycle" | "next" => {
                    ctx.player.difficulty = ctx.player.difficulty.next();
                    ctx.out.push(format!(
                        "AI> OK difficulty {}",
                        ctx.player.difficulty.name()
                    ));
                }
                "set" => match it.next().and_then(crate::difficulty::Difficulty::from_token) {
                    Some(d) => {
                        ctx.player.difficulty = d;
                        ctx.out.push(format!("AI> OK difficulty {}", d.name()));
                    }
                    None => ctx.out.push(
                        "AI> ERR uso: difficulty <get|cycle|set peaceful|easy|normal|hard>"
                            .into(),
                    ),
                },
                _ => ctx.out.push(
                    "AI> ERR uso: difficulty <get|cycle|set peaceful|easy|normal|hard>"
                        .into(),
                ),
            }
        }
        "gamemode" => {
            // Conmutación de modo de juego (wiki Game mode). El jugador
            // muerto no cambia de modo (como en el juego).
            if ctx.player.dead {
                ctx.out
                    .push("AI> ERR gamemode: el jugador está muerto".to_string());
            } else {
                match it.next().unwrap_or("toggle") {
                    "toggle" => {
                        ctx.player.set_mode(ctx.player.mode.other());
                        ctx.out.push(format!(
                            "AI> OK gamemode toggle -> {}",
                            ctx.player.mode.name()
                        ));
                    }
                    tok => match GameMode::from_token(tok) {
                        Some(m) => {
                            ctx.player.set_mode(m);
                            ctx.out
                                .push(format!("AI> OK gamemode {}", m.name()));
                        }
                        None => ctx.out.push(format!(
                            "AI> ERR modo desconocido: {} (usa survival|creative|toggle)",
                            tok
                        )),
                    },
                }
            }
        }
        "assert_mode" => {
            match it.next().and_then(GameMode::from_token) {
                Some(want) => pass_fail(
                    ctx.out,
                    &format!("assert_mode {}", want.name()),
                    ctx.player.mode == want,
                ),
                None => ctx.out
                    .push("AI> ERR uso: assert_mode <survival|creative>".into()),
            }
        }
        // --- Fase 10 (wiki Mob): comandos de mobs ---
        "mobs" => {
            // Lista JSON-ish de mobs vivos (evidencia para el conductor IA).
            let list: Vec<String> = ctx
                .mobs
                .mobs()
                .iter()
                .map(|m| {
                    format!(
                        "{{\"id\":{},\"kind\":\"{}\",\"pos\":[{:.1},{:.1},{:.1}],\"health\":{},\"baby\":{},\"sheared\":{},\"color\":{},\"burning\":{},\"provoked\":{},\"love\":{},\"fuse\":{}}}",
                        m.id,
                        m.kind.name(),
                        m.pos.x,
                        m.pos.y,
                        m.pos.z,
                        m.health,
                        m.baby,
                        m.sheared,
                        // Fase 22B: color de lana de la oveja (data
                        // value 0-15; el resto de especies 0).
                        m.color,
                        m.burning,
                        // Fase 14B (wiki Enderman): la agresividad
                        // NEUTRAL-hasta-mirar vive en `provoked`.
                        m.provoked,
                        m.love,
                        match m.fuse {
                            Some(f) => f.to_string(),
                            None => "null".to_string(),
                        }
                    )
                })
                .collect();
            ctx.out.push(format!(
                "AI> MOBS {{\"count\":{},\"hostile\":{},\"passive\":{},\"arrows\":{},\"list\":[{}]}}",
                ctx.mobs.len(),
                ctx.mobs.count_hostile(),
                ctx.mobs.count_passive(),
                ctx.mobs.arrows().len(),
                list.join(",")
            ));
        }
        "mob" => {
            let sub = it.next().unwrap_or("");
            match sub {
                "spawn" => {
                    // mob spawn <tipo> [x y z] — por defecto, 3 bloques
                    // delante del jugador. El tipo puede tener varias
                    // palabras ("zombie pigman", "magma cube"): se
                    // recogen las palabras NO numéricas iniciales hasta
                    // formar el nombre (las coordenadas son números).
                    let rest: Vec<String> = it.by_ref().map(|s| s.to_string()).collect();
                    let mut tok_parts: Vec<String> = Vec::new();
                    for w in &rest {
                        if w.parse::<f32>().is_ok() {
                            break;
                        }
                        tok_parts.push(w.clone());
                    }
                    if tok_parts.is_empty() {
                        ctx.out.push("AI> ERR uso: mob spawn <tipo> [x y z]".into());
                    } else {
                        let tok = tok_parts.join(" ");
                        // Fase 16D (wiki Slime): las variantes de
                        // tamaño "tiny/small/big/huge slime" se
                        // resuelven AQUÍ (from_token sólo conoce
                        // nombres de especie — "tinyslime" no
                        // existe). El tamaño se aplica con
                        // set_mob_size tras spawnar; por defecto
                        // spawn_at nace BIG (size 2, paralelo del
                        // precedente "Magma Cubes nacen GRANDES").
                        let (tok_kind, slime_size) = match tok.as_str() {
                            "tiny slime" => (Some(crate::mobs::MobKind::Slime), Some(0u8)),
                            "small slime" => (Some(crate::mobs::MobKind::Slime), Some(1)),
                            "big slime" => (Some(crate::mobs::MobKind::Slime), Some(2)),
                            "huge slime" => (Some(crate::mobs::MobKind::Slime), Some(3)),
                            _ => (crate::mobs::MobKind::from_token(&tok), None),
                        };
                        match tok_kind {
                            Some(kind) if kind == crate::mobs::MobKind::EnderDragon => {
                                // Fase 14C (wiki Ender Dragon: "only one
                                // Enderdragon exists"): guarda de uno solo.
                                // SIN coordenadas explícitas: aparición
                                // SOBRE el centro de la isla del End (la
                                // posición delante del jugador quedaría
                                // dentro de la isla). CON coordenadas: se
                                // respetan (utilidad de test).
                                if ctx.mobs.dragon_alive() {
                                    ctx.out.push(
                                        "AI> ERR: solo puede existir un Ender Dragon".into(),
                                    );
                                } else {
                                    let mut nums = rest[tok_parts.len()..]
                                        .iter()
                                        .filter_map(|w| w.parse::<f32>().ok());
                                    let pos = match (nums.next(), nums.next(), nums.next()) {
                                        (Some(x), Some(y), Some(z)) => vec3(x, y, z),
                                        _ => {
                                            let cx =
                                                (crate::world::WORLD_SIZE_X / 2) as f32;
                                            let cz =
                                                (crate::world::WORLD_SIZE_Z / 2) as f32;
                                            let sy = ctx
                                                .world
                                                .end_surface_y(cx as i32, cz as i32);
                                            let mut y =
                                                if sy >= 0 { (sy + 10) as f32 } else { 40.0 };
                                            y = y.max(crate::mobs::DRAGON_MIN_Y + 2.0);
                                            vec3(cx, y, cz)
                                        }
                                    };
                                    let id = ctx.mobs.spawn_at(kind, pos);
                                    ctx.out.push(format!(
                                        "AI> OK mob spawn {} id={} at ({:.1}, {:.1}, {:.1})",
                                        kind.name(),
                                        id,
                                        pos.x,
                                        pos.y,
                                        pos.z
                                    ));
                                }
                            }
                            Some(kind) => {
                                let mut nums = rest[tok_parts.len()..]
                                    .iter()
                                    .filter_map(|w| w.parse::<f32>().ok());
                                let pos = match (nums.next(), nums.next(), nums.next()) {
                                    (Some(x), Some(y), Some(z)) => vec3(x, y, z),
                                    _ => {
                                        let p = ctx.player.pos;
                                        let f = ctx.player.horizontal_forward();
                                        vec3(p.x + f.x * 3.0, p.y + 0.5, p.z + f.z * 3.0)
                                    }
                                };
                                let id = ctx.mobs.spawn_at(kind, pos);
                                // Fase 16D: variante de tamaño del
                                // slime ("tiny/small/big/huge slime").
                                if let Some(sz) = slime_size {
                                    ctx.mobs.set_mob_size(id, sz);
                                }
                                // Fase 22B (ROADMAP 22B §3.1): las
                                // ovejas tiran el color NATURAL
                                // ponderado (0-9999) igual que el
                                // spawn natural — así el probe puede
                                // verificar la distribución.
                                if kind == crate::mobs::MobKind::Sheep {
                                    ctx.mobs.roll_sheep_color(id);
                                }
                                ctx.out.push(format!(
                                    "AI> OK mob spawn {} id={} at ({:.1}, {:.1}, {:.1})",
                                    kind.name(),
                                    id,
                                    pos.x,
                                    pos.y,
                                    pos.z
                                ));
                            }
                            None => ctx.out.push(format!(
                                "AI> ERR mob desconocido: {} (pig|sheep|cow|chicken|zombie|skeleton|creeper|spider|slime|tiny slime|small slime|big slime|huge slime|ghast|blaze|zombie pigman|magma cube|enderman|enderdragon|end crystal)",
                                tok
                            )),
                        }
                    }
                }
                "kill" => match next_u32(&mut it) {
                    Some(id) => {
                        if ctx.mobs.kill(id, ctx.drops) {
                            ctx.out.push(format!("AI> OK mob kill {}", id));
                        } else {
                            ctx.out.push(format!("AI> ERR mob {} no existe", id));
                        }
                    }
                    None => ctx.out.push("AI> ERR uso: mob kill <id>".into()),
                },
                "effects" => match next_u32(&mut it) {
                    // Fase 15C (wiki Splash Potion): efectos de poción
                    // activos de un mob (segundos restantes; soporte de
                    // tests del estallido splash).
                    Some(id) => match ctx.mobs.get(id) {
                        Some(m) => ctx.out.push(format!(
                            "AI> OK mob effects {}: {}",
                            id,
                            m.effects.describe()
                        )),
                        None => ctx.out.push(format!("AI> ERR mob {} no existe", id)),
                    },
                    None => ctx.out.push("AI> ERR uso: mob effects <id>".into()),
                },
                "hurt" => match (next_u32(&mut it), next_i32(&mut it)) {
                    (Some(id), Some(dmg)) => {
                        let before = ctx.mobs.get(id).map(|m| m.health);
                        match before {
                            Some(_) => {
                                let died =
                                    ctx.mobs.hit_mob(id, dmg, macroquad::math::Vec3::ZERO, ctx.drops, 0);
                                match ctx.mobs.get(id) {
                                    Some(m) if m.health > 0 => ctx.out.push(format!(
                                        "AI> OK mob hurt {} -{} (vida={})",
                                        id, dmg, m.health
                                    )),
                                    // Fase 14C: dragón/cristal con vida
                                    // <= 0 SIGUEN en la lista un tick (su
                                    // muerte — explosión/santuario/bedrock —
                                    // la resuelve el paso especial con
                                    // acceso al mundo en el siguiente
                                    // tick).
                                    Some(_) => ctx.out.push(format!(
                                        "AI> OK mob hurt {} -{} (MURIÓ; la explosión se resuelve en el siguiente tick)",
                                        id, dmg
                                    )),
                                    None => ctx.out.push(format!(
                                        "AI> OK mob hurt {} -{} (MURIÓ)",
                                        id, dmg
                                    )),
                                }
                                let _ = died;
                            }
                            None => ctx.out.push(format!("AI> ERR mob {} no existe", id)),
                        }
                    }
                    _ => ctx.out.push("AI> ERR uso: mob hurt <id> <daño>".into()),
                },
                "attack" => match next_u32(&mut it) {
                    Some(id) => {
                        // Golpe cuerpo a cuerpo con el ítem de la ranura
                        // seleccionada (mismo camino lógico que el clic
                        // izquierdo físico): daño de espada 1.0 + knockback
                        // + durabilidad.
                        if ctx.mobs.get(id).is_none() {
                            ctx.out.push(format!("AI> ERR mob {} no existe", id));
                        } else {
                            let sel = ctx.inventory.selected(*ctx.slot);
                            let dmg = items::melee_damage(sel.item);
                            let kb = match ctx.mobs.get(id) {
                                Some(m) => {
                                    let d = crate::mobs::toward(ctx.player.pos, m.pos);
                                    vec3(d.x * 6.0, 4.5, d.z * 6.0)
                                }
                                None => vec3(0.0, 4.5, 0.0),
                            };
                            let died = ctx.mobs.hit_mob(id, dmg, kb, ctx.drops, 0);
                            if ctx.player.mode == GameMode::Survival {
                                // Espada: sin Unbreaking posible (roll
                                // irrelevante).
                                crate::damage_tool(ctx.inventory, *ctx.slot, 1.0);
                            }
                            if died {
                                ctx.out.push(format!(
                                    "AI> OK mob attack {} (daño {}, MURIÓ)",
                                    id, dmg
                                ));
                            } else {
                                ctx.out.push(format!("AI> OK mob attack {} (daño {})", id, dmg));
                            }
                        }
                    }
                    None => ctx.out.push("AI> ERR uso: mob attack <id>".into()),
                },
                "shear" => match next_u32(&mut it) {
                    Some(id) => {
                        // Esquilar: exige TIJERAS en la mano (como el clic
                        // derecho físico) y gasta durabilidad en
                        // supervivencia.
                        let sel = ctx.inventory.selected(*ctx.slot);
                        if sel.item != items::SHEARS {
                            ctx.out.push(
                                "AI> ERR shear: necesitas Tijeras en la ranura seleccionada".into(),
                            );
                        } else {
                            match ctx.mobs.shear(id, ctx.drops) {
                                Some(n) => {
                                    if ctx.player.mode == GameMode::Survival {
                                        // Tijeras: no encantables (roll
                                        // irrelevante).
                                        crate::damage_tool(ctx.inventory, *ctx.slot, 1.0);
                                    }
                                    ctx.out.push(format!(
                                        "AI> OK shear {} -> {} de lana",
                                        id, n
                                    ));
                                }
                                None => ctx.out.push(format!(
                                    "AI> ERR shear {}: no es una oveja o ya está esquilada",
                                    id
                                )),
                            }
                        }
                    }
                    None => ctx.out.push("AI> ERR uso: mob shear <id>".into()),
                },
                // Fase 22B (ROADMAP 22B §3.2; wiki Sheep_2011/Dye_2011):
                // PINTAR una oveja — espejo de `mob shear`: la ranura
                // seleccionada debe ser un TINTE (cualquiera de los 16:
                // ink sac, los 14 tintes de 22A y LAPIS/BONE_MEAL
                // directos). Solo ovejas NO esquiladas; consume 1 tinte.
                "paint" => match next_u32(&mut it) {
                    Some(id) => {
                        let sel = ctx.inventory.selected(*ctx.slot);
                        if crate::mobs::dye_color(sel.item).is_none() {
                            ctx.out.push(
                                "AI> ERR paint: necesitas un tinte en la ranura seleccionada".into(),
                            );
                        } else {
                            match ctx.mobs.paint(id, sel.item) {
                                Some(color) => {
                                    ctx.inventory.remove(*ctx.slot, 1);
                                    const COLOR_NAMES: [&str; 16] = [
                                        "white", "orange", "magenta", "light blue",
                                        "yellow", "lime", "pink", "gray", "light gray",
                                        "cyan", "purple", "blue", "brown", "green",
                                        "red", "black",
                                    ];
                                    ctx.out.push(format!(
                                        "AI> OK paint {} -> {}",
                                        id, COLOR_NAMES[(color & 15) as usize]
                                    ));
                                }
                                None => ctx.out.push(format!(
                                    "AI> ERR paint {}: no es una oveja con lana (o está esquilada)",
                                    id
                                )),
                            }
                        }
                    }
                    None => ctx.out.push("AI> ERR uso: mob paint <id>".into()),
                },
                "milk" => match next_u32(&mut it) {
                    Some(id) => {
                        // Fase 18B (ROADMAP 18B §3; wiki
                        // Milk_Bucket_2011): ordeñar — exige un cubo
                        // VACÍO en la mano (como el clic derecho
                        // físico), solo VACAS e ILIMITADO.
                        let sel = ctx.inventory.selected(*ctx.slot);
                        if sel.item != items::BUCKET {
                            ctx.out.push(
                                "AI> ERR milk: necesitas un Cubo en la ranura seleccionada".into(),
                            );
                        } else if ctx.mobs.milk(id) {
                            ctx.inventory.remove(*ctx.slot, 1);
                            ctx.inventory.add(items::MILK_BUCKET, 1);
                            ctx.out.push(format!("AI> OK milk {} -> Milk Bucket", id));
                        } else {
                            ctx.out.push(format!(
                                "AI> ERR milk {}: no es una vaca",
                                id
                            ));
                        }
                    }
                    None => ctx.out.push("AI> ERR uso: mob milk <id>".into()),
                },
                "saddle" => match next_u32(&mut it) {
                    Some(id) => {
                        // Fase 18D (ROADMAP 18D §3.1; wiki
                        // Saddle_2011): ensillar — exige la SILLA en
                        // la mano (como el clic derecho físico), solo
                        // CERDOS y NO repetido («cannot be placed on
                        // any other mobs» / «cannot be recovered»).
                        // Cuerpo compartido `saddle_core`.
                        if ctx.inventory.selected(*ctx.slot).item != items::SADDLE {
                            ctx.out.push(
                                "AI> ERR saddle: necesitas una Silla en la ranura seleccionada"
                                    .into(),
                            );
                        } else if crate::saddle_core(
                            ctx.player,
                            ctx.inventory,
                            *ctx.slot,
                            ctx.mobs,
                            id,
                        ) {
                            ctx.out.push(format!(
                                "AI> OK saddle {} — cerdo ensillado (silla consumida)",
                                id
                            ));
                        } else {
                            ctx.out.push(format!(
                                "AI> ERR saddle {}: no es un cerdo o ya está ensillado",
                                id
                            ));
                        }
                    }
                    None => ctx.out.push("AI> ERR uso: mob saddle <id>".into()),
                },
                "ride" => match next_u32(&mut it) {
                    Some(id) => {
                        // Fase 18D (ROADMAP 18D §3.2/§3.4; wiki
                        // Saddle_2011): montar («allows the player to
                        // ride them») o bajar («climb off ... as they
                        // please») — cuerpo compartido `ride_core`.
                        match crate::ride_core(ctx.player, ctx.mobs, id) {
                            crate::RideOutcome::Mounted => ctx.out.push(format!(
                                "AI> OK ride {} — montado en el cerdo ensillado",
                                id
                            )),
                            crate::RideOutcome::Dismounted => ctx.out.push(format!(
                                "AI> OK ride {} — desmontado",
                                id
                            )),
                            crate::RideOutcome::Noop => ctx.out.push(format!(
                                "AI> ERR ride {}: el cerdo no está ensillado o ya montas otra cosa",
                                id
                            )),
                        }
                    }
                    None => ctx.out.push("AI> ERR uso: mob ride <id>".into()),
                },
                "dismount" => {
                    // Fase 18D: bajarse del cerdo montado (idéntico a
                    // `mob ride <id del cerdo montado>`).
                    match ctx.player.riding_pig {
                        Some(pid) => {
                            let _ = crate::ride_core(ctx.player, ctx.mobs, pid);
                            ctx.out.push("AI> OK dismount — bajado del cerdo".into());
                        }
                        None => {
                            ctx.out.push("AI> ERR dismount: no estás montado".into());
                        }
                    }
                },
                "feed" => match next_u32(&mut it) {
                    Some(id) => {
                        // Alimentar: exige TRIGO en la mano (wiki Breeding)
                        // y consume 1 unidad.
                        let sel = ctx.inventory.selected(*ctx.slot);
                        if sel.item != items::WHEAT {
                            ctx.out
                                .push("AI> ERR feed: necesitas Trigo en la ranura seleccionada".into());
                        } else if ctx.mobs.feed(id) {
                            ctx.inventory.remove(*ctx.slot, 1);
                            ctx.out.push(format!(
                                "AI> OK feed {} -> modo amor ({} ticks)",
                                id,
                                crate::mobs::LOVE_TICKS
                            ));
                        } else {
                            ctx.out.push(format!(
                                "AI> ERR feed {}: no es pasivo adulto o ya está enamorado/enfriado",
                                id
                            ));
                        }
                    }
                    None => ctx.out.push("AI> ERR uso: mob feed <id>".into()),
                },
                "ticks" => match next_u32(&mut it) {
                    // Avance manual de ticks de juego (determinismo de
                    // tests: mechas, cría, fuego, spawn natural...).
                    Some(n) => {
                        let n = n.min(2000);
                        for _ in 0..n {
                            ctx.mobs.tick(
                                ctx.world,
                                ctx.player,
                                ctx.time,
                                ctx.drops,
                                &ctx.weather.fx(ctx.dim),
                            );
                        }
                        ctx.out.push(format!("AI> OK mob ticks {} aplicados", n));
                    }
                    None => ctx.out.push("AI> ERR uso: mob ticks <n>".into()),
                },
                "clear" => {
                    let n = ctx.mobs.len();
                    ctx.mobs.clear();
                    ctx.out.push(format!("AI> OK mob clear ({} retirados)", n));
                }
                _ => ctx.out.push(
                    "AI> ERR uso: mob spawn|kill|hurt|attack|shear|feed|milk|saddle|ride|dismount|ticks|clear ...".into(),
                ),
            }
        }
        "drink" => {
            // Fase 15B (wiki Potion / Glass Bottle): BEBER la bebida de
            // la ranura seleccionada — o la primera ranura del
            // inventario con el ítem dado (`drink <ítem>`). Replica la
            // lógica de `crate::try_drink` con las referencias
            // prestadas (mismo patrón que `eat_selected`): la poción
            // se consume, su efecto se aplica REFRESCANDO la duración
            // (interpretación documentada) y se devuelve 1 Glass
            // Bottle (a los pies si el inventario va lleno).
            let sel_idx = match it.next() {
                None => Some(*ctx.slot),
                Some(tok) => match items::parse(tok) {
                    None => {
                        ctx.out
                            .push(format!("AI> ERR drink: ítem desconocido '{}'", tok));
                        None
                    }
                    Some(want) => {
                        match (0..crate::inventory::SLOTS).find(|&i| {
                            let s = ctx.inventory.get(i);
                            !s.is_empty() && s.item == want
                        }) {
                            Some(i) => Some(i),
                            None => {
                                ctx.out.push(format!(
                                    "AI> ERR drink: no hay '{}' en el inventario",
                                    items::name(want)
                                ));
                                None
                            }
                        }
                    }
                },
            };
            if let Some(i) = sel_idx {
                let sel = ctx.inventory.get(i);
                if sel.is_empty() {
                    ctx.out.push("AI> ERR drink: la ranura está vacía".into());
                } else if sel.item == items::MILK_BUCKET {
                    // Fase 18B (ROADMAP 18B §4; wiki Milk_Bucket_2011
                    // §Usage): beber leche cancela TODOS los efectos,
                    // NO cambia el hambre y devuelve el cubo (replica
                    // `crate::try_drink_milk` con referencias prestadas).
                    ctx.player.effects.clear();
                    ctx.inventory.remove(i, 1);
                    let left = ctx.inventory.add(items::BUCKET, 1);
                    if left > 0 {
                        let p = ctx.player.pos;
                        ctx.drops
                            .spawn(vec3(p.x, p.y + 1.0, p.z), items::BUCKET, left);
                    }
                    ctx.out.push(format!(
                        "AI> OK drink {} — efectos: {}",
                        items::name(sel.item),
                        ctx.player.effects.describe()
                    ));
                } else if !crate::potions::is_drinkable(sel.item) {
                    ctx.out.push(format!(
                        "AI> ERR drink: {} no es una bebida con efecto (wiki Potion)",
                        items::name(sel.item)
                    ));
                } else {
                    // Fase 16C (wiki Brewing_2011: Potion of Healing
                    // "Restores healthbar|6 per potion. Instant"): la
                    // curación es INSTANTÁNEA (+6 HP, tope MAX_HEALTH) —
                    // el enum `Effect` es de duración, así que el heal
                    // vive en `potions::instant_heal` (mismo caso
                    // especial que `crate::try_drink`).
                    if let Some(hp) = crate::potions::instant_heal(sel.item) {
                        ctx.player.heal(hp);
                    }
                    if let Some(dmg) = crate::potions::instant_damage(sel.item) {
                        ctx.player.damage(dmg);
                    }
                    ctx.player.effects.drink(sel.item);
                    ctx.inventory.remove(i, 1);
                    let left = ctx.inventory.add(items::GLASS_BOTTLE, 1);
                    if left > 0 {
                        let p = ctx.player.pos;
                        ctx.drops
                            .spawn(vec3(p.x, p.y + 1.0, p.z), items::GLASS_BOTTLE, left);
                    }
                    ctx.out.push(format!(
                        "AI> OK drink {} — efectos: {}",
                        items::name(sel.item),
                        ctx.player.effects.describe()
                    ));
                }
            }
        }
        "brew" => {
            // Fase 15B (wiki Brewing Stand): avance manual de la
            // destilación y gestión de las ranuras de la mesa (soporte
            // de tests, mismo patrón que `fluid ticks` / `redstone
            // ticks`). La mesa objetivo es la ABIERTA (interact sobre
            // ella); si no hay ninguna abierta, la primera del
            // registro (orden BTreeMap por posición).
            match it.next() {
                Some("ticks") => match next_u32(&mut it) {
                    Some(n) => {
                        let n = n.min(2000);
                        let mut done = 0u32;
                        for _ in 0..n {
                            for st in ctx.brewing.values_mut() {
                                if st.tick() {
                                    done += 1;
                                }
                            }
                        }
                        ctx.out.push(format!(
                            "AI> OK brew ticks {} aplicados ({} operaciones completadas)",
                            n, done
                        ));
                    }
                    None => ctx.out.push("AI> ERR uso: brew ticks <n>".into()),
                },
                Some("slot") => {
                    // `brew slot <0..3> <ítem> [n]`: 0 = reactivo,
                    // 1..3 = botellas. REEMPLAZA el contenido de la
                    // ranura (soporte de test determinista).
                    let slot_i: Option<usize> = match next_u32(&mut it) {
                        Some(n) if n <= 3 => Some(n as usize),
                        _ => {
                            ctx.out
                                .push("AI> ERR uso: brew slot <0=reactivo|1..3=botella> <ítem> [n]".into());
                            None
                        }
                    };
                    if let Some(slot_i) = slot_i {
                        let item = match it.next() {
                            Some(tok) => match items::parse(tok) {
                                Some(id) => Some(id),
                                None => {
                                    ctx.out.push(format!(
                                        "AI> ERR brew slot: ítem desconocido '{}'",
                                        tok
                                    ));
                                    None
                                }
                            },
                            None => {
                                ctx.out
                                    .push("AI> ERR uso: brew slot <0..3> <ítem> [n]".into());
                                None
                            }
                        };
                        if let Some(item) = item {
                            let n = next_u32(&mut it).unwrap_or(1).max(1) as u8;
                            // Mesa objetivo: la ABIERTA; si no, la
                            // primera del registro (orden BTreeMap).
                            let target_pos = match *ctx.open_brewing {
                                Some(pos) => Some(pos),
                                None => ctx.brewing.keys().next().copied(),
                            };
                            match target_pos {
                                None => ctx.out
                                    .push("AI> ERR brew slot: no hay mesa de brewing (ábre con interact)".into()),
                                Some(pos) => {
                                    let st = ctx
                                        .brewing
                                        .entry(pos)
                                        .or_insert_with(crate::potions::BrewState::new);
                                    let max = items::max_stack(item);
                                    let count = n.min(max);
                                    let target = if slot_i == 0 {
                                        &mut st.ingredient
                                    } else {
                                        &mut st.bottles[slot_i - 1]
                                    };
                                    *target = crate::inventory::Slot {
                                        item,
                                        count,
                                        dur: 0,
                                        ench: 0,
                                    };
                                    ctx.out.push(format!(
                                        "AI> OK brew slot {} = {} x{} en ({}, {}, {})",
                                        slot_i,
                                        items::name(item),
                                        count,
                                        pos.0,
                                        pos.1,
                                        pos.2
                                    ));
                                }
                            }
                        }
                    }
                }
                Some("inv") => {
                    // Volcado de la mesa objetivo (la ABIERTA; si no,
                    // la primera del registro): reactivo + 3 botellas
                    // + progreso.
                    let target_pos = match *ctx.open_brewing {
                        Some(pos) => Some(pos),
                        None => ctx.brewing.keys().next().copied(),
                    };
                    match target_pos {
                        None => ctx.out
                            .push("AI> ERR brew inv: no hay mesa de brewing (ábre con interact)".into()),
                        Some(pos) => {
                            let st = ctx
                                .brewing
                                .entry(pos)
                                .or_insert_with(crate::potions::BrewState::new);
                            let slot_str = |s: &crate::inventory::Slot| {
                                if s.is_empty() {
                                    "null".to_string()
                                } else {
                                    format!("{} x{}", items::name(s.item), s.count)
                                }
                            };
                            ctx.out.push(format!(
                                "AI> OK brew inv ({}, {}, {}): ing={} bottles=[{}, {}, {}] progress={}/{} ({}%)",
                                pos.0,
                                pos.1,
                                pos.2,
                                slot_str(&st.ingredient),
                                slot_str(&st.bottles[0]),
                                slot_str(&st.bottles[1]),
                                slot_str(&st.bottles[2]),
                                st.progress,
                                crate::potions::BREW_TICKS,
                                st.progress_pct(),
                            ));
                        }
                    }
                }
                Some("take") => {
                    // `brew take <0..3>`: vacía la ranura al
                    // inventario (lo que no cupo, a los pies). La mesa
                    // objetivo: la ABIERTA; si no, la primera del
                    // registro.
                    match next_u32(&mut it) {
                        Some(n) if n <= 3 => {
                            let target_pos = match *ctx.open_brewing {
                                Some(pos) => Some(pos),
                                None => ctx.brewing.keys().next().copied(),
                            };
                            match target_pos {
                                None => ctx.out
                                    .push("AI> ERR brew take: no hay mesa de brewing (ábre con interact)".into()),
                                Some(pos) => {
                                    let st = ctx
                                        .brewing
                                        .entry(pos)
                                        .or_insert_with(crate::potions::BrewState::new);
                                    let taken = if n == 0 {
                                        std::mem::replace(&mut st.ingredient, crate::inventory::Slot::EMPTY)
                                    } else {
                                        std::mem::replace(
                                            &mut st.bottles[n as usize - 1],
                                            crate::inventory::Slot::EMPTY,
                                        )
                                    };
                                    if taken.is_empty() {
                                        ctx.out.push(format!(
                                            "AI> OK brew take {}: ranura vacía",
                                            n
                                        ));
                                    } else {
                                        let left = ctx.inventory.add(taken.item, taken.count);
                                        if left > 0 {
                                            let p = ctx.player.pos;
                                            ctx.drops.spawn(
                                                vec3(p.x, p.y + 1.0, p.z),
                                                taken.item,
                                                left,
                                            );
                                        }
                                        ctx.out.push(format!(
                                            "AI> OK brew take {}: {} x{} al inventario",
                                            n,
                                            items::name(taken.item),
                                            taken.count
                                        ));
                                    }
                                }
                            }
                        }
                        _ => ctx.out.push("AI> ERR uso: brew take <0=reactivo|1..3=botella>".into()),
                    }
                }
                _ => ctx.out.push(
                    "AI> ERR uso: brew ticks <n> | brew slot <0..3> <ítem> [n] | brew inv | brew take <0..3>"
                        .into(),
                ),
            }
        }
        "effects" => {
            // Fase 15B (wiki Potion): volcado de los efectos activos y
            // avance manual de sus ticks (soporte de tests).
            match it.next() {
                None => ctx.out.push(format!(
                    "AI> OK effects: {}",
                    ctx.player.effects.describe()
                )),
                Some("clear") => {
                    // Fase 15B (soporte de tests): limpia los efectos
                    // activos para aislar sub-comprobaciones (mismo
                    // patrón que `brew slot`).
                    ctx.player.effects.clear();
                    ctx.out.push("AI> OK effects clear".to_string());
                }
                Some("ticks") => match next_u32(&mut it) {
                    Some(n) => {
                        let n = n.min(2000);
                        for _ in 0..n {
                            let (dmg, heal) = ctx.player.effects.tick();
                            // Mismo criterio que `tick_effects`
                            // (main.rs): el veneno NUNCA baja de 1 HP
                            // (wiki Poison) y en creativo el daño es
                            // no-op; la regeneración cura hasta el
                            // máximo.
                            if dmg > 0
                                && ctx.player.mode != crate::player::GameMode::Creative
                            {
                                ctx.player.health = (ctx.player.health - dmg).max(1);
                            }
                            if heal > 0 && ctx.player.health < crate::player::MAX_HEALTH {
                                ctx.player.health =
                                    (ctx.player.health + heal).min(crate::player::MAX_HEALTH);
                            }
                        }
                        ctx.out.push(format!(
                            "AI> OK effects ticks {} aplicados — vida {} — efectos: {}",
                            n,
                            ctx.player.health,
                            ctx.player.effects.describe()
                        ));
                    }
                    None => ctx.out.push("AI> ERR uso: effects ticks <n>".into()),
                },
                _ => ctx.out
                    .push("AI> ERR uso: effects | effects clear | effects ticks <n>".into()),
            }
        }
        "throw" => {
            // Fase 15C (wiki Splash Potion: "may be thrown as a
            // weapon"): lanza la splash de la ranura seleccionada con
            // el apuntado actual (mismo camino lógico que el clic
            // derecho: `crate::try_throw_splash`).
            match it.next() {
                Some("splash") => {
                    let sel_item = ctx.inventory.selected(*ctx.slot).item;
                    if ctx.player.dead {
                        ctx.out.push("AI> ERR throw splash: muerto".into());
                    } else if !items::is_splash_potion(sel_item) {
                        ctx.out.push(
                            "AI> ERR throw splash: la ranura seleccionada no es una Splash Potion"
                                .into(),
                        );
                    } else {
                        let creative =
                            ctx.player.mode == crate::player::GameMode::Creative;
                        let dir = ctx.player.forward();
                        let from = ctx.player.eye_pos() + dir * 0.5;
                        ctx.mobs.spawn_splash(from, dir, sel_item);
                        if !creative {
                            ctx.inventory.remove(*ctx.slot, 1);
                        }
                        ctx.out.push(format!(
                            "AI> OK throw splash: {} lanzada ({})",
                            items::name(sel_item),
                            if creative { "creativo: no se consume" } else { "supervivencia: -1" }
                        ));
                    }
                }
                Some("snowball") => {
                    // Fase 16F (wiki Snowball_2011 rev 207838): lanza
                    // la Snowball de la ranura seleccionada con el
                    // apuntado actual (mismo camino lógico que el clic
                    // derecho: `crate::try_throw_snowball`).
                    let sel_item = ctx.inventory.selected(*ctx.slot).item;
                    if ctx.player.dead {
                        ctx.out.push("AI> ERR throw snowball: muerto".into());
                    } else if sel_item != items::SNOWBALL {
                        ctx.out.push(
                            "AI> ERR throw snowball: la ranura seleccionada no es una Snowball"
                                .into(),
                        );
                    } else {
                        let creative =
                            ctx.player.mode == crate::player::GameMode::Creative;
                        let dir = ctx.player.forward();
                        let from = ctx.player.eye_pos() + dir * 0.5;
                        ctx.mobs.spawn_snowball(from, dir);
                        if !creative {
                            ctx.inventory.remove(*ctx.slot, 1);
                        }
                        ctx.out.push(format!(
                            "AI> OK throw snowball: Snowball lanzada ({})",
                            if creative { "creativo: no se consume" } else { "supervivencia: -1" }
                        ));
                    }
                }
                _ => ctx.out.push("AI> ERR uso: throw splash|snowball".into()),
            }
        }
        "weather" => {
            // Fase 16F (wiki Weather/Rain/Thunderstorm): el clima del
            // Overworld. `weather <clear|rain|snow|precip|storm|stop>`
            // fuerza el estado; `weather ticks <n>` tickea el clima de
            // forma síncrona (≤ 2000 — determinista para tests/sonda).
            // `rain`/`snow` son aliases de `precip` (la precipitación
            // es lluvia o nieve según la columna — ROADMAP 16F §3.2).
            match it.next() {
                Some(sub) => match sub {
                    "clear" | "stop" => {
                        ctx.weather.force(crate::weather::Kind::Clear);
                        ctx.out.push("AI> OK weather clear".into());
                    }
                    "rain" | "snow" | "precip" => {
                        ctx.weather.force(crate::weather::Kind::Precip);
                        ctx.out.push(format!("AI> OK weather {} (precip)", sub));
                    }
                    "storm" | "thunderstorm" => {
                        ctx.weather.force(crate::weather::Kind::Storm);
                        ctx.out.push("AI> OK weather storm".into());
                    }
                    "get" => {
                        ctx.out.push(format!(
                            "AI> OK weather {} remain={} next={}",
                            ctx.weather.kind.name(),
                            ctx.weather.remain,
                            ctx.weather.next
                        ));
                    }
                    "ticks" => {
                        let n = next_u32(&mut it).unwrap_or(0);
                        let n = n.min(2000);
                        for _ in 0..n {
                            ctx.weather.tick(ctx.world, ctx.mobs, ctx.player, ctx.dim);
                        }
                        ctx.out.push(format!(
                            "AI> OK weather ticks {} (estado {})",
                            n,
                            ctx.weather.kind.name()
                        ));
                    }
                    _ => ctx.out.push(
                        "AI> ERR uso: weather <clear|rain|snow|precip|storm|stop|get|ticks <n>>"
                            .into(),
                    ),
                },
                None => ctx.out.push(
                    "AI> ERR uso: weather <clear|rain|snow|precip|storm|stop|get|ticks <n>>"
                        .into(),
                ),
            }
        }
        "toggledownfall" => {
            // Fase 17C (wiki Commands 2011: «toggledownfall - Toggles
            // rain and snow»). La wiki lo anota «this only works on 1.9
            // pre-release 5 servers» (anacronismo para la 1.0 — ROADMAP
            // 17C §5): el clon lo mapea al toggle de precipitación —
            // Clear -> Precip, si no -> Clear.
            let next = if ctx.weather.kind == crate::weather::Kind::Clear {
                crate::weather::Kind::Precip
            } else {
                crate::weather::Kind::Clear
            };
            ctx.weather.force(next);
            ctx.out
                .push(format!("AI> OK toggledownfall -> {}", next.name()));
        }
        "lightning" => {
            // Fase 16F (wiki Thunderstorm_2011): rayo FORZADO en la
            // columna (x, z) — mismo efecto que un rayo natural (fuego,
            // daño, conversiones, portal). `y` se acepta y se ignora
            // (el rayo cae sobre el tope de la columna — el strike
            // natural tampoco elige y).
            let x = next_i32(&mut it);
            let _y = next_i32(&mut it);
            let z = next_i32(&mut it);
            match (x, z) {
                (Some(x), Some(z)) => {
                    ctx.weather.strike(ctx.world, ctx.mobs, ctx.player, x, z);
                    ctx.out.push(format!(
                        "AI> OK lightning ({}, {}) sobre el tope de la columna",
                        x, z
                    ));
                }
                _ => ctx.out.push("AI> ERR uso: lightning <x> <y> <z>".into()),
            }
        }
        "bow" => {
            // Fase 16A (wiki Bow 2011): dispara el arco de la ranura
            // seleccionada con una carga concreta (mismo camino
            // lógico que soltar el clic derecho, pero SIN esperar al
            // mouse — determinista para tests). `bow shoot [charge]`:
            // charge ∈ 0..=20 ticks (defecto 20 = carga completa).
            match it.next() {
                Some("shoot") => {
                    let sel_item = ctx.inventory.selected(*ctx.slot).item;
                    if ctx.player.dead {
                        ctx.out.push("AI> ERR bow shoot: muerto".into());
                    } else if sel_item != items::BOW {
                        ctx.out.push(
                            "AI> ERR bow shoot: la ranura seleccionada no es un Bow".into(),
                        );
                    } else {
                        let charge = next_u32(&mut it).unwrap_or(crate::mobs::BOW_CHARGE_MAX);
                        let charge = charge.min(crate::mobs::BOW_CHARGE_MAX);
                        let creative =
                            ctx.player.mode == crate::player::GameMode::Creative;
                        if !creative && ctx.inventory.count_of(items::ARROW) == 0 {
                            ctx.out
                                .push("AI> ERR bow shoot: sin flechas en el inventario".into());
                        } else {
                            let ratio = charge as f32 / crate::mobs::BOW_CHARGE_MAX as f32;
                            let dir = ctx.player.forward();
                            let from = ctx.player.eye_pos() + dir * 0.5;
                            ctx.mobs.spawn_player_arrow(from, dir, ratio);
                            if !creative {
                                ctx.inventory.remove_item(items::ARROW, 1);
                                // Durabilidad -1 (a 0 se rompe); el Bow
                                // no es encantable, Unbreaking no aplica.
                                if let Some(s) = ctx.inventory.slots.get_mut(*ctx.slot) {
                                    if s.item == items::BOW && s.dur > 0 {
                                        s.dur -= 1;
                                        if s.dur == 0 {
                                            *s = crate::inventory::Slot::EMPTY;
                                        }
                                    }
                                }
                            }
                            ctx.out.push(format!(
                                "AI> OK bow shoot: carga {}/{} (daño {}, velocidad {:.1})",
                                charge,
                                crate::mobs::BOW_CHARGE_MAX,
                                crate::mobs::player_arrow_damage(ratio),
                                crate::mobs::player_arrow_speed(ratio),
                            ));
                        }
                    }
                }
                _ => ctx.out.push("AI> ERR uso: bow shoot [charge 0-20]".into()),
            }
        }
        "equip" => {
            // Fase 16B (wiki Armor 2011): equipa la armadura de la
            // ranura seleccionada en su ranura (yelmo/pechera/pildoras/
            // botas); la pieza antigua (si la hay) vuelve a la ranura
            // seleccionada. Mismo camino lógico que el clic de la GUI
            // (`click_armor_slot`) — determinista para tests.
            let sel = ctx.inventory.selected(*ctx.slot);
            if sel.is_empty() {
                ctx.out.push("AI> ERR equip: la ranura seleccionada está vacía".into());
            } else if let Some((piece, _)) = items::armor_info(sel.item) {
                if let Some(old) = ctx.player.equip_armor(piece, sel) {
                    ctx.inventory.slots[*ctx.slot] = old;
                }
                ctx.out.push(format!(
                    "AI> OK equip: {} → ranura {} (armadura efectiva {:.2})",
                    items::name(sel.item),
                    piece + 1,
                    ctx.player.armor_points(),
                ));
            } else {
                ctx.out.push(format!(
                    "AI> ERR equip: {} no es una armadura",
                    items::name(sel.item)
                ));
            }
        }
        "armor" => {
            // Volcado de la armadura equipada (Fase 16B; wiki
            // Armor/Durability 2011): piezas + puntos EFECTIVOS
            // (fórmula wiki: (Σ pts_base)×(Σ dur_actual)/(Σ dur_base)).
            let names = ["yelmo", "pechera", "pildoras", "botas"];
            let mut parts = Vec::new();
            for (i, s) in ctx.player.armor.iter().enumerate() {
                if s.is_empty() {
                    parts.push(format!("{}=vacía", names[i]));
                } else {
                    parts.push(format!(
                        "{}={}x1 dur={}/{}",
                        names[i],
                        items::name(s.item),
                        s.dur,
                        items::max_durability(s.item)
                    ));
                }
            }
            ctx.out.push(format!(
                "AI> ARMOR [{}] puntos_efectivos={:.2}",
                parts.join(","),
                ctx.player.armor_points(),
            ));
        }
        "fish" => {
            // Fase 18C (wiki Fishing_Rod_2011): lanzar/recoger la
            // línea, avanzar el bobber y volcar su estado. `cast` y
            // `reel` COMPARTEN el cuerpo físico (`player_fish_step`
            // usa [`crate::fishing::reel`] — mismas reglas de
            // durabilidad: captura 1 uso, clavado 2, resto 0).
            match it.next() {
                Some("cast") => {
                    if ctx.inventory.selected(*ctx.slot).item != items::FISHING_ROD {
                        ctx.out.push(
                            "AI> ERR fish cast: necesitas una caña de pescar en la mano"
                                .into(),
                        );
                    } else if ctx.fishing.is_some() {
                        ctx.out.push("AI> ERR fish cast: la línea ya está lanzada".into());
                    } else {
                        let eye = ctx.player.eye_pos();
                        let dir = ctx.player.forward();
                        let roll = crate::frame_roll(ctx.frame);
                        *ctx.fishing =
                            Some(crate::fishing::Bobber::cast(eye, dir, roll));
                        ctx.out.push("AI> OK fish cast — bobber lanzado (state=flying)".into());
                    }
                }
                Some("reel") => {
                    if ctx.fishing.is_none() {
                        ctx.out.push("AI> ERR fish reel: no hay línea lanzada".into());
                    } else if ctx.inventory.selected(*ctx.slot).item
                        != items::FISHING_ROD
                    {
                        ctx.out.push(
                            "AI> ERR fish reel: necesitas una caña de pescar en la mano"
                                .into(),
                        );
                    } else {
                        let bob = ctx.fishing.take().unwrap();
                        let creative = ctx.player.mode == GameMode::Creative;
                        let out = crate::fishing::reel(
                            &bob,
                            ctx.inventory,
                            *ctx.slot,
                            ctx.drops,
                            ctx.player.pos,
                            creative,
                        );
                        let state_name = match out.state {
                            crate::fishing::BobberState::Flying => "flying",
                            crate::fishing::BobberState::Water => "water",
                            crate::fishing::BobberState::Stuck => "stuck",
                            crate::fishing::BobberState::Bite => "bite",
                        };
                        let broke = if out.broke { " TOOL BROKE" } else { "" };
                        if out.caught {
                            ctx.out.push(format!(
                                "AI> OK fish reel — captura: Raw Fish x1 (estado={} usos={}){}",
                                state_name, out.uses, broke
                            ));
                        } else {
                            ctx.out.push(format!(
                                "AI> OK fish reel — sin captura (estado={} usos={}){}",
                                state_name, out.uses, broke
                            ));
                        }
                    }
                }
                Some("ticks") => match next_u32(&mut it) {
                    Some(n) => {
                        if ctx.fishing.is_none() {
                            ctx.out.push("AI> ERR fish ticks: no hay línea lanzada".into());
                        } else {
                            let n = n.min(2000);
                            // Roll FIJO por lote (determinismo de
                            // tests: el retardo de picada se sorts al
                            // entrar en el agua / al escapar).
                            let roll = crate::frame_roll(ctx.frame);
                            if let Some(bob) = ctx.fishing.as_mut() {
                                for _ in 0..n {
                                    bob.tick(ctx.world, roll);
                                }
                            }
                            ctx.out.push(format!("AI> OK fish ticks {} aplicados", n));
                        }
                    }
                    None => ctx.out.push("AI> ERR uso: fish ticks <n>".into()),
                },
                Some("state") => {
                    match *ctx.fishing {
                        None => {
                            ctx.out.push("AI> FISH none — sin línea lanzada".into())
                        }
                        Some(bob) => {
                            let state_name = match bob.state {
                                crate::fishing::BobberState::Flying => "flying",
                                crate::fishing::BobberState::Water => "water",
                                crate::fishing::BobberState::Stuck => "stuck",
                                crate::fishing::BobberState::Bite => "bite",
                            };
                            let extra = match bob.state {
                                crate::fishing::BobberState::Bite => format!(
                                    " window={}/{}",
                                    bob.bite_window_ticks,
                                    crate::fishing::BITE_WINDOW_TICKS
                                ),
                                crate::fishing::BobberState::Water => format!(
                                    " water_age={}/{}",
                                    bob.water_age, bob.bite_delay_ticks
                                ),
                                _ => format!(" age={}", bob.age),
                            };
                            let sel = ctx.inventory.selected(*ctx.slot);
                            let dur = if sel.item == items::FISHING_ROD {
                                format!(
                                    " dur={}/{}",
                                    sel.dur,
                                    items::max_durability(items::FISHING_ROD)
                                )
                            } else {
                                String::new()
                            };
                            ctx.out.push(format!(
                                "AI> FISH state={} pos=({:.2}, {:.2}, {:.2}){}{}",
                                state_name, bob.pos.x, bob.pos.y, bob.pos.z, extra, dur
                            ));
                        }
                    }
                }
                _ => ctx.out
                    .push("AI> ERR uso: fish cast|reel|ticks <n>|state".into()),
            }
        }
        "fluid" => {
            // Fase 11 (wiki Fluid/Water/Lava): inspección y avance manual
            // de la simulación de fluidos (determinismo de tests).
            match it.next() {
                Some("ticks") => match next_u32(&mut it) {
                    Some(n) => {
                        let n = n.min(2000);
                        for _ in 0..n {
                            ctx.world.tick_fluids();
                        }
                        ctx.out.push(format!("AI> OK fluid ticks {} aplicados", n));
                    }
                    None => ctx.out.push("AI> ERR uso: fluid ticks <n>".into()),
                },
                Some("info") => {
                    match (next_i32(&mut it), next_i32(&mut it), next_i32(&mut it)) {
                        (Some(x), Some(y), Some(z)) => {
                            let id = ctx.world.get(x, y, z);
                            let pending = ctx
                                .world
                                .fluid_pending
                                .contains_key(&(x, y, z));
                            if blocks::is_fluid(id) {
                                ctx.out.push(format!(
                                    "AI> OK fluid info ({}, {}, {}): {} nivel {} pendiente {}",
                                    x,
                                    y,
                                    z,
                                    blocks::name(id),
                                    blocks::fluid_level(id),
                                    pending
                                ));
                            } else {
                                ctx.out.push(format!(
                                    "AI> OK fluid info ({}, {}, {}): {} (no es fluido) pendiente {}",
                                    x,
                                    y,
                                    z,
                                    blocks::name(id),
                                    pending
                                ));
                            }
                        }
                        _ => ctx.out.push("AI> ERR uso: fluid info <x> <y> <z>".into()),
                    }
                }
                _ => ctx.out.push("AI> ERR uso: fluid ticks <n> | fluid info <x> <y> <z>".into()),
            }
        }
        "redstone" => {
            // Fase 12 (wiki Redstone Wire/Torch/Lever/Button/Pressure
            // Plates/Wooden Door/Redstone Repeater): inspección y avance
            // manual de la simulación de redstone (determinismo de
            // tests). Las placas dependen de las ENTIDADES: el tick usa
            // la posición actual del jugador como única entidad.
            match it.next() {
                Some("ticks") => match next_u32(&mut it) {
                    Some(n) => {
                        let n = n.min(2000);
                        let standers = vec![ctx.player.pos];
                        let carts = ctx.carts.positions();
                        for _ in 0..n {
                            crate::redstone::tick(ctx.world, &standers, &[], &carts);
                        }
                        ctx.out.push(format!("AI> OK redstone ticks {} aplicados", n));
                    }
                    None => ctx.out.push("AI> ERR uso: redstone ticks <n>".into()),
                },
                Some("info") => {
                    match (next_i32(&mut it), next_i32(&mut it), next_i32(&mut it)) {
                        (Some(x), Some(y), Some(z)) => {
                            let id = ctx.world.get(x, y, z);
                            let pos = (x, y, z);
                            if blocks::is_wire(id) {
                                ctx.out.push(format!(
                                    "AI> OK redstone info ({}, {}, {}): {} nivel {} pendiente {}",
                                    x,
                                    y,
                                    z,
                                    blocks::name(id),
                                    blocks::wire_power(id),
                                    ctx.world.rs.pending.contains(&pos)
                                ));
                            } else if blocks::is_redstone_component(id) || blocks::is_door(id) {
                                let estado: String = if blocks::is_door(id) {
                                    if id == blocks::WOOD_DOOR_OPEN_BOTTOM
                                        || id == blocks::WOOD_DOOR_OPEN_TOP
                                    {
                                        " abierta".into()
                                    } else {
                                        " cerrada".into()
                                    }
                                } else if blocks::is_lever(id) {
                                    if id == blocks::LEVER_ON {
                                        " encendida".into()
                                    } else {
                                        " apagada".into()
                                    }
                                } else if blocks::is_button(id) {
                                    if id == blocks::STONE_BUTTON_DOWN {
                                        " presionado".into()
                                    } else {
                                        " suelto".into()
                                    }
                                } else if blocks::is_plate(id) {
                                    if ctx.world.rs.plates_pressed.contains(&pos) {
                                        " pisada".into()
                                    } else {
                                        " sin pisar".into()
                                    }
                                } else if blocks::is_rs_torch(id) {
                                    if id == blocks::REDSTONE_TORCH_ON {
                                        " encendida".into()
                                    } else {
                                        " apagada".into()
                                    }
                                } else if blocks::is_repeater(id) {
                                    format!(
                                        " dir {} retardo {} {}",
                                        blocks::repeater_dir(id),
                                        blocks::repeater_delay(id),
                                        if blocks::repeater_on(id) {
                                            "activo"
                                        } else {
                                            "inactivo"
                                        }
                                    )
                                } else {
                                    String::new()
                                };
                                ctx.out.push(format!(
                                    "AI> OK redstone info ({}, {}, {}): {}{} pendiente {}",
                                    x,
                                    y,
                                    z,
                                    blocks::name(id),
                                    estado,
                                    ctx.world.rs.pending.contains(&pos)
                                ));
                            } else {
                                ctx.out.push(format!(
                                    "AI> OK redstone info ({}, {}, {}): {} (no es componente de redstone)",
                                    x, y, z, blocks::name(id)
                                ));
                            }
                        }
                        _ => ctx.out.push("AI> ERR uso: redstone info <x> <y> <z>".into()),
                    }
                }
                _ => ctx.out.push(
                    "AI> ERR uso: redstone ticks <n> | redstone info <x> <y> <z>".into(),
                ),
            }
        }
        "fire" => {
            // Fase 13A (wiki Fire): consultas del fuego activo. El fuego
            // se COLOCA con Flint and Steel (`interact`) o con `set`, y
            // se apaga con agua/arena-grava/golpe.
            match it.next().unwrap_or("") {
                "count" => {
                    ctx.out
                        .push(format!("AI> OK fire count {}", ctx.world.fires.len()));
                }
                _ => ctx.out.push("AI> ERR uso: fire count".into()),
            }
        }
        "cart" => {
            // Fase 12B (wiki Minecart / Minecart with Furnace): spawn,
            // lista, info, combustible, montar/desmontar y avance MANUAL
            // de ticks (determinismo de tests junto a los ticks
            // automáticos de 20 Hz del bucle).
            match it.next() {
                Some("spawn") => {
                    let tipo = it.next().unwrap_or("");
                    let kind = match normalize_name(tipo).as_str() {
                        "" | "empty" | "cart" | "minecart" => crate::minecarts::CartKind::Empty,
                        "furnace" => crate::minecarts::CartKind::Furnace,
                        // Fase 12C (wiki Minecart with Chest, también
                        // "Storage Minecart").
                        "chest" | "storage" => crate::minecarts::CartKind::Chest,
                        _ => {
                            ctx.out.push(
                                "AI> ERR cart spawn: tipo desconocido (empty|furnace|chest)"
                                    .into(),
                            );
                            return;
                        }
                    };
                    let cell = match (next_i32(&mut it), next_i32(&mut it), next_i32(&mut it)) {
                        (Some(x), Some(y), Some(z)) => (x, y, z),
                        _ => {
                            // Sin coordenadas: la celda de los pies del
                            // jugador.
                            let p = ctx.player.pos;
                            (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32)
                        }
                    };
                    let id = ctx.carts.spawn(cell, kind);
                    ctx.out.push(format!(
                        "AI> OK cart spawn {} {} ({}, {}, {})",
                        id,
                        cart_kind_name(kind),
                        cell.0,
                        cell.1,
                        cell.2
                    ));
                }
                Some("list") => {
                    let n = ctx.carts.len();
                    for c in ctx.carts.carts.iter() {
                        ctx.out.push(format!(
                            "AI> CART {} {} pos=({:.2}, {:.2}, {:.2}) vel={:.2} cell=({}, {}, {}) fuel={} {}",
                            c.id,
                            cart_kind_name(c.kind),
                            c.pos.x,
                            c.pos.y,
                            c.pos.z,
                            c.speed,
                            c.cell.0,
                            c.cell.1,
                            c.cell.2,
                            c.fuel,
                            if c.rider { "montada" } else { "libre" }
                        ));
                    }
                    ctx.out.push(format!("AI> OK cart list {}", n));
                }
                Some("info") => match next_u32(&mut it) {
                    Some(id) => match ctx.carts.find(id) {
                        Some(i) => {
                            let c = &ctx.carts.carts[i];
                            let shape =
                                crate::minecarts::rail_shape(ctx.world, c.cell);
                            let conns = shape.connections();
                            // Fase 12C: la vagoneta con cofre informa del
                            // nº de ranuras OCUPADAS de su contenido.
                            let ranuras = if c.kind == crate::minecarts::CartKind::Chest {
                                format!(
                                    " ranuras={}/{}",
                                    c.chest_slots.iter().filter(|s| !s.is_empty()).count(),
                                    crate::chest::CHEST_SLOTS
                                )
                            } else {
                                String::new()
                            };
                            ctx.out.push(format!(
                                "AI> OK cart info {}: {} pos=({:.2}, {:.2}, {:.2}) vel={:.2} cell=({}, {}, {}) conexiones={} fuel={}{} {}",
                                id,
                                cart_kind_name(c.kind),
                                c.pos.x,
                                c.pos.y,
                                c.pos.z,
                                c.speed,
                                c.cell.0,
                                c.cell.1,
                                c.cell.2,
                                conns.len(),
                                c.fuel,
                                ranuras,
                                if c.rider { "montada" } else { "libre" }
                            ));
                        }
                        None => ctx.out.push(format!(
                            "AI> ERR cart info {}: no existe esa vagoneta",
                            id
                        )),
                    },
                    None => ctx.out.push("AI> ERR uso: cart info <id>".into()),
                },
                Some("fuel") => match (next_u32(&mut it), next_u32(&mut it)) {
                    (Some(id), Some(ticks)) => match ctx.carts.find(id) {
                        Some(i) => {
                            ctx.carts.carts[i].fuel = ticks;
                            ctx.out.push(format!(
                                "AI> OK cart fuel {} -> {} ticks (1 carbón = {})",
                                id,
                                ticks,
                                crate::minecarts::FUEL_TICKS_PER_COAL
                            ));
                        }
                        None => ctx.out.push(format!(
                            "AI> ERR cart fuel {}: no existe esa vagoneta",
                            id
                        )),
                    },
                    _ => ctx.out.push("AI> ERR uso: cart fuel <id> <ticks>".into()),
                },
                Some("ride") => match next_u32(&mut it) {
                    Some(id) => match ctx.carts.find(id) {
                        Some(i) => {
                            // Fase 12C (wiki Minecart with Chest): la
                            // vagoneta con cofre NO se puede montar.
                            if ctx.carts.carts[i].kind == crate::minecarts::CartKind::Chest {
                                ctx.out.push(format!(
                                    "AI> ERR ride {}: una vagoneta con cofre no se puede montar",
                                    id
                                ));
                                return;
                            }
                            // Montar (wiki Minecart: clic derecho): el
                            // jugador queda dentro; su posición sigue a la
                            // vagoneta (sync_rider en el bucle).
                            ctx.carts.carts[i].rider = true;
                            ctx.player.riding_cart = Some(id);
                            ctx.player.pos = ctx.carts.carts[i].pos;
                            ctx.player.vel = vec3(0.0, 0.0, 0.0);
                            ctx.out.push(format!("AI> OK ride {}", id));
                        }
                        None => ctx.out.push(format!(
                            "AI> ERR ride {}: no existe esa vagoneta",
                            id
                        )),
                    },
                    None => ctx.out.push("AI> ERR uso: cart ride <id>".into()),
                },
                Some("dismount") => {
                    if ctx.player.riding_cart.is_some() {
                        if let Some(id) = ctx.player.riding_cart {
                            if let Some(i) = ctx.carts.find(id) {
                                ctx.carts.carts[i].rider = false;
                            }
                        }
                        ctx.player.riding_cart = None;
                        ctx.player.vel = vec3(0.0, 0.0, 0.0);
                        ctx.out.push("AI> OK dismount".into());
                    } else {
                        ctx.out
                            .push("AI> ERR dismount: el jugador no va montado".into());
                    }
                }
                // Fase 12C (wiki Minecart with Chest): manipulación
                // directa del contenido de cofre (tests deterministas;
                // la GUI de clics se prueba con la sonda de IA).
                Some("put") => match (next_u32(&mut it), next_u32(&mut it)) {
                    (Some(id), Some(slot)) if slot < crate::chest::CHEST_SLOTS as u32 => {
                        let item = it.next().and_then(items::parse);
                        let count = next_u32(&mut it).unwrap_or(1).clamp(1, 64) as u8;
                        match (item, ctx.carts.find(id)) {
                            (Some(item), Some(i)) => {
                                if ctx.carts.carts[i].kind != crate::minecarts::CartKind::Chest {
                                    ctx.out.push(format!(
                                        "AI> ERR cart put {}: esa vagoneta no lleva cofre",
                                        id
                                    ));
                                } else {
                                    ctx.carts.carts[i].chest_slots[slot as usize] =
                                        crate::inventory::Slot::of(item, count);
                                    ctx.out.push(format!(
                                        "AI> OK cart put {} ranura {} <- {} x{}",
                                        id,
                                        slot,
                                        items::name(item),
                                        count
                                    ));
                                }
                            }
                            (None, _) => ctx.out.push(
                                "AI> ERR cart put: ítem desconocido".into(),
                            ),
                            (_, None) => ctx.out.push(format!(
                                "AI> ERR cart put {}: no existe esa vagoneta",
                                id
                            )),
                        }
                    }
                    _ => ctx.out.push(
                        "AI> ERR uso: cart put <id> <ranura 0-26> <ítem> [cantidad]".into(),
                    ),
                },
                Some("contents") => match next_u32(&mut it) {
                    Some(id) => match ctx.carts.find(id) {
                        Some(i) => {
                            let c = &ctx.carts.carts[i];
                            if c.kind != crate::minecarts::CartKind::Chest {
                                ctx.out.push(format!(
                                    "AI> ERR cart contents {}: esa vagoneta no lleva cofre",
                                    id
                                ));
                            } else {
                                let filled: Vec<String> = c
                                    .chest_slots
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, s)| !s.is_empty())
                                    .map(|(i, s)| {
                                        format!("{}={} x{}", i, items::name(s.item), s.count)
                                    })
                                    .collect();
                                ctx.out.push(format!(
                                    "AI> OK cart contents {}: {}/{} ranuras: {}",
                                    id,
                                    filled.len(),
                                    crate::chest::CHEST_SLOTS,
                                    if crate::chest::is_empty(&c.chest_slots) {
                                        "(vacío)".to_string()
                                    } else {
                                        filled.join("; ")
                                    }
                                ));
                            }
                        }
                        None => ctx.out.push(format!(
                            "AI> ERR cart contents {}: no existe esa vagoneta",
                            id
                        )),
                    },
                    None => ctx.out.push("AI> ERR uso: cart contents <id>".into()),
                },
                Some("step") => match next_u32(&mut it) {
                    // Avance manual de ticks de vagoneta (mismo dt que el
                    // bucle: 1/20 s). Obstáculos VACÍOS: el test controla
                    // el mundo (determinismo).
                    Some(n) => {
                        let n = n.min(2000);
                        let dt = crate::furnace::TICK_MS as f32 / 1000.0;
                        for _ in 0..n {
                            ctx.carts.tick(ctx.world, dt, &[]);
                        }
                        ctx.out.push(format!("AI> OK cart step {} aplicados", n));
                    }
                    None => ctx.out.push("AI> ERR uso: cart step <n>".into()),
                },
                Some("clear") => {
                    let n = ctx.carts.len();
                    ctx.player.riding_cart = None;
                    ctx.carts.carts.clear();
                    ctx.out.push(format!("AI> OK cart clear ({} retiradas)", n));
                }
                _ => ctx.out.push(
                    "AI> ERR uso: cart spawn <empty|furnace|chest> [x y z] | cart list | \
                     cart info <id> | cart fuel <id> <ticks> | cart ride <id> | \
                     cart dismount | cart put <id> <ranura> <ítem> [cant] | \
                     cart contents <id> | cart step <n> | cart clear"
                        .into(),
                ),
            }
        }
        "rail" => {
            // Fase 12B (wiki Rail/Powered Rail/Detector Rail): inspección
            // de un raíl colocado (forma, encendido, vagoneta encima).
            match it.next() {
                Some("info") => {
                    match (next_i32(&mut it), next_i32(&mut it), next_i32(&mut it)) {
                        (Some(x), Some(y), Some(z)) => {
                            let id = ctx.world.get(x, y, z);
                            if !blocks::is_rail(id) {
                                ctx.out.push(format!(
                                    "AI> OK rail info ({}, {}, {}): {} (no es raíl)",
                                    x,
                                    y,
                                    z,
                                    blocks::name(id)
                                ));
                            } else {
                                let pos = (x, y, z);
                                let shape = crate::minecarts::rail_shape(ctx.world, pos);
                                const DIRN: [&str; 4] = ["+X", "-X", "+Z", "-Z"];
                                let conns: Vec<String> = shape
                                    .connections()
                                    .iter()
                                    .map(|(d, dy)| {
                                        format!(
                                            "{}{}",
                                            DIRN[*d],
                                            if *dy > 0 {
                                                "+1"
                                            } else if *dy < 0 {
                                                "-1"
                                            } else {
                                                ""
                                            }
                                        )
                                    })
                                    .collect();
                                let estado = if blocks::is_powered_rail(id) {
                                    if ctx.world.rs.rails_lit.contains(&pos) {
                                        " encendido"
                                    } else {
                                        " apagado"
                                    }
                                } else {
                                    ""
                                };
                                let cart_on =
                                    ctx.carts.carts.iter().any(|c| c.cell == pos);
                                ctx.out.push(format!(
                                    "AI> OK rail info ({}, {}, {}): {}{} conexiones [{}]{}",
                                    x,
                                    y,
                                    z,
                                    blocks::name(id),
                                    estado,
                                    conns.join(" "),
                                    if cart_on { " vagoneta encima" } else { "" }
                                ));
                            }
                        }
                        _ => ctx.out.push("AI> ERR uso: rail info <x> <y> <z>".into()),
                    }
                }
                _ => ctx.out.push("AI> ERR uso: rail info <x> <y> <z>".into()),
            }
        }
        "chest" => {
            // Fase 12C (wiki Chest): manipulación directa del contenido
            // de un cofre suelto (tests deterministas; la GUI de clics se
            // prueba con la sonda de IA).
            match it.next() {
                Some("put") => {
                    match (next_i32(&mut it), next_i32(&mut it), next_i32(&mut it)) {
                        (Some(x), Some(y), Some(z)) => {
                            let slot = next_u32(&mut it);
                            let item = it.next().and_then(items::parse);
                            let count = next_u32(&mut it).unwrap_or(1).clamp(1, 64) as u8;
                            match (slot, item) {
                                (Some(slot), Some(item))
                                    if slot < crate::chest::CHEST_SLOTS as u32 =>
                                {
                                    let pos = (x, y, z);
                                    let c = ctx
                                        .chests
                                        .entry(pos)
                                        .or_insert_with(crate::chest::empty);
                                    c[slot as usize] = crate::inventory::Slot::of(item, count);
                                    ctx.out.push(format!(
                                        "AI> OK chest put ({}, {}, {}) ranura {} <- {} x{}",
                                        x,
                                        y,
                                        z,
                                        slot,
                                        items::name(item),
                                        count
                                    ));
                                }
                                (Some(slot), _) => ctx.out.push(format!(
                                    "AI> ERR chest put: ranura o ítem inválido ({})",
                                    slot
                                )),
                                (None, _) => ctx.out.push(
                                    "AI> ERR chest put: falta la ranura (0-26)".into(),
                                ),
                            }
                        }
                        _ => ctx.out.push(
                            "AI> ERR uso: chest put <x> <y> <z> <ranura 0-26> <ítem> [cantidad]"
                                .into(),
                        ),
                    }
                }
                Some("contents") => {
                    match (next_i32(&mut it), next_i32(&mut it), next_i32(&mut it)) {
                        (Some(x), Some(y), Some(z)) => {
                            let pos = (x, y, z);
                            match ctx.chests.get(&pos) {
                                Some(slots) => {
                                    let filled: Vec<String> = slots
                                        .iter()
                                        .enumerate()
                                        .filter(|(_, s)| !s.is_empty())
                                        .map(|(i, s)| {
                                            format!("{}={} x{}", i, items::name(s.item), s.count)
                                        })
                                        .collect();
                                    ctx.out.push(format!(
                                        "AI> OK chest contents ({}, {}, {}): {}/{} ranuras: {}",
                                        x,
                                        y,
                                        z,
                                        filled.len(),
                                        crate::chest::CHEST_SLOTS,
                                        if crate::chest::is_empty(slots) {
                                            "(vacío)".to_string()
                                        } else {
                                            filled.join("; ")
                                        }
                                    ));
                                }
                                None => ctx.out.push(format!(
                                    "AI> OK chest contents ({}, {}, {}): 0/{} ranuras: (vacío, sin contenedor)",
                                    x,
                                    y,
                                    z,
                                    crate::chest::CHEST_SLOTS
                                )),
                            }
                        }
                        _ => ctx.out.push("AI> ERR uso: chest contents <x> <y> <z>".into()),
                    }
                }
                _ => ctx.out.push(
                    "AI> ERR uso: chest put <x> <y> <z> <ranura> <ítem> [cant] | \
                     chest contents <x> <y> <z>"
                        .into(),
                ),
            }
        }
        // Fase 17C (wiki Commands: «? - An alias for the help
        // command»): `?` es idéntico a `help`.
        "help" | "?" => {
            ctx.out.push(
                "AI> comandos: state | look <dx> <dy> | yaw <g> | pitch <g> | hold <tecla> <s> | \
                 release <tecla> | fly <on|off|toggle> | break | place [bloque] | select <1-9> | \
                 give <ítem> [cantidad] | inv | clear_inv | inventory <open|close|toggle> | \
                 achievements | \
                 recipes | craft <ítem> [veces] | grid_set <0-8> <ítem> [cant] | grid_clear | \
                 craft_output | interact | light <x> <y> <z> | \
                 assert_slot <1-36> <ítem> <cant> | assert_item_count <ítem> <total> | assert_drops <n> | drops [clear] | \
                 tp <x> <y> <z> | get <x> <y> <z> | set <x> <y> <z> <bloque> | variant <x> <y> <z> | \
                 screenshot <ruta> | \
                 frames <n> | assert_block <x> <y> <z> <bloque|air> | assert_looking <any|none|nombre> | \
                 assert_on_ground | assert_flying <on|off> | assert_health <hp> | \
                 damage <hp> | heal [hp] | kill | respawn | sens <mult> | \
                 gamemode <survival|creative|toggle> | assert_mode <survival|creative> | \
                 difficulty <get|cycle|set peaceful|easy|normal|hard> | \
                 biome [x z] | locate <village|mineshaft|stronghold> | \
                 save [ruta] | saveas <nombre> | worlds | load [ruta] | new_world [hardcore|creative] | pause | cheats [get|on|off|toggle] | \
                 time get | time set <ticks|day|noon|sunset|night|midnight|sunrise> | time add <n> | \
                 food | food set <0..20> [sat] | eat [ítem] | \
                 menu <play|play_creative|play_hardcore|continue|worlds|delete_world|options|back|quit|resume|save_now|save_as|save_quit|quit_no_save|sens+|sens-|fov+|fov-|fps+|fps-|scale+|scale-|graphics|cheats_toggle> | \
                 mobs | mob spawn <tipo> [x y z] | mob kill|hurt|attack|shear|feed|effects <id> | \
                 mob ticks <n> | mob clear | \
                 fluid ticks <n> | fluid info <x> <y> <z> | \
                 redstone ticks <n> | redstone info <x> <y> <z> | \
                 cart spawn <empty|furnace|chest> [x y z] | cart list | cart info <id> | \
                 cart fuel <id> <ticks> | cart ride <id> | cart dismount | \
                 cart put <id> <ranura> <ítem> [cant] | cart contents <id> | \
                 cart step <n> | cart clear | rail info <x> <y> <z> | \
                 chest put <x> <y> <z> <ranura> <ítem> [cant] | chest contents <x> <y> <z> | \
                 fire count | \
                 xp get | xp set <n> | xp give <n> | enchant force <enc> <lvl> | get ench | \
                 brew ticks <n> | brew slot <0..3> <ítem> [cant] | brew inv | brew take <0..3> | \
                 drink [ítem] | effects | effects clear | effects ticks <n> | throw splash|snowball | \
                 weather <clear|rain|snow|precip|storm|stop|get|ticks <n>> | toggledownfall | lightning <x> <y> <z> | \
                 bow shoot [carga 0-20] | equip | armor | quit | stop | save-all | ?"
                    .to_string(),
            );
        }
        "" => {}
        _ => ctx.out.push(format!(
            "AI> ERR comando desconocido: {} (usa 'help')",
            verb
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_block_by_name_and_id() {
        assert_eq!(parse_block("Stone"), Some(blocks::STONE));
        assert_eq!(parse_block("stone"), Some(blocks::STONE));
        assert_eq!(parse_block("STONE"), Some(blocks::STONE));
        assert_eq!(parse_block("grass_block"), Some(blocks::GRASS_BLOCK));
        assert_eq!(parse_block("Grass Block"), Some(blocks::GRASS_BLOCK));
        assert_eq!(parse_block("diamond_ore"), Some(blocks::DIAMOND_ORE));
        assert_eq!(parse_block("14"), Some(14));
        assert_eq!(parse_block("0"), Some(blocks::AIR));
        // Fase 5: bloques de fabricación.
        assert_eq!(parse_block("Crafting Table"), Some(blocks::CRAFTING_TABLE));
        assert_eq!(parse_block("crafting_table"), Some(blocks::CRAFTING_TABLE));
        assert_eq!(parse_block("Torch"), Some(blocks::TORCH));
        assert_eq!(parse_block("Chest"), Some(blocks::CHEST));
        assert_eq!(parse_block("Furnace"), Some(blocks::FURNACE));
        assert_eq!(parse_block("18"), Some(blocks::FURNACE));
        // Fase 8: la cama es un bloque más (BLOCK_COUNT = 20, 0..=19).
        assert_eq!(parse_block("Bed"), Some(blocks::BED));
        assert_eq!(parse_block("bed"), Some(blocks::BED));
        assert_eq!(parse_block("19"), Some(blocks::BED));
        // Fase 10: la lana es un bloque más (BLOCK_COUNT = 21, 0..=20).
        assert_eq!(parse_block("Wool"), Some(blocks::WOOL));
        assert_eq!(parse_block("wool"), Some(blocks::WOOL));
        assert_eq!(parse_block("20"), Some(blocks::WOOL));
        // Fase 11: agua (21..=28), lava (29..=32) y obsidiana (33).
        assert_eq!(parse_block("Water"), Some(blocks::WATER_BASE));
        assert_eq!(parse_block("water"), Some(blocks::WATER_BASE));
        assert_eq!(parse_block("21"), Some(blocks::WATER_BASE));
        assert_eq!(parse_block("Lava"), Some(blocks::LAVA_BASE));
        assert_eq!(parse_block("29"), Some(blocks::LAVA_BASE));
        assert_eq!(parse_block("Obsidian"), Some(blocks::OBSIDIAN));
        assert_eq!(parse_block("33"), Some(blocks::OBSIDIAN));
        // Fuera de rango o inexistentes.
        assert_eq!(parse_block("34"), Some(blocks::REDSTONE_ORE)); // Fase 12.
        // Fase 12B: mineral de oro (96) y raíles (97..=99).
        assert_eq!(parse_block("Gold Ore"), Some(blocks::GOLD_ORE));
        assert_eq!(parse_block("96"), Some(blocks::GOLD_ORE));
        assert_eq!(parse_block("Rail"), Some(blocks::RAIL));
        assert_eq!(parse_block("97"), Some(blocks::RAIL));
        assert_eq!(parse_block("Powered Rail"), Some(blocks::POWERED_RAIL));
        assert_eq!(parse_block("98"), Some(blocks::POWERED_RAIL));
        assert_eq!(parse_block("Detector Rail"), Some(blocks::DETECTOR_RAIL));
        assert_eq!(parse_block("99"), Some(blocks::DETECTOR_RAIL));
        // Fase 13A: el fuego es el bloque 100; Fase 13B: el portal del
        // Nether es el bloque 101; Fase 13C: Netherrack 102, Soul Sand
        // 103 y Glowstone 104; Fase 13D: Nether Brick 105, Nether Brick
        // Fence 106, Nether Wart 107 y Monster Spawner 108 (BLOCK_COUNT
        // = 109; ids 109..111 reservados — escaleras/losas no existen
        // en este motor).
        assert_eq!(parse_block("Fire"), Some(blocks::FIRE));
        assert_eq!(parse_block("fire"), Some(blocks::FIRE));
        assert_eq!(parse_block("100"), Some(blocks::FIRE));
        assert_eq!(parse_block("Nether Portal"), Some(blocks::NETHER_PORTAL));
        assert_eq!(parse_block("nether_portal"), Some(blocks::NETHER_PORTAL));
        assert_eq!(parse_block("101"), Some(blocks::NETHER_PORTAL));
        assert_eq!(parse_block("Netherrack"), Some(blocks::NETHERRACK));
        assert_eq!(parse_block("netherrack"), Some(blocks::NETHERRACK));
        assert_eq!(parse_block("102"), Some(blocks::NETHERRACK));
        assert_eq!(parse_block("Soul Sand"), Some(blocks::SOUL_SAND));
        assert_eq!(parse_block("103"), Some(blocks::SOUL_SAND));
        assert_eq!(parse_block("Glowstone"), Some(blocks::GLOWSTONE));
        assert_eq!(parse_block("104"), Some(blocks::GLOWSTONE));
        assert_eq!(parse_block("Nether Brick"), Some(blocks::NETHER_BRICK));
        assert_eq!(parse_block("105"), Some(blocks::NETHER_BRICK));
        assert_eq!(parse_block("Nether Brick Fence"), Some(blocks::NETHER_BRICK_FENCE));
        assert_eq!(parse_block("106"), Some(blocks::NETHER_BRICK_FENCE));
        assert_eq!(parse_block("Nether Wart"), Some(blocks::NETHER_WART));
        assert_eq!(parse_block("107"), Some(blocks::NETHER_WART));
        assert_eq!(parse_block("Monster Spawner"), Some(blocks::MONSTER_SPAWNER));
        assert_eq!(parse_block("108"), Some(blocks::MONSTER_SPAWNER));
        // Fase 14A (wiki Stone Bricks / End Stone / Technical blocks):
        // los cinco bloques nuevos se parsean por nombre e ID.
        assert_eq!(parse_block("Stone Brick"), Some(blocks::STONE_BRICK));
        assert_eq!(parse_block("109"), Some(blocks::STONE_BRICK));
        assert_eq!(parse_block("End Stone"), Some(blocks::END_STONE));
        assert_eq!(parse_block("110"), Some(blocks::END_STONE));
        assert_eq!(parse_block("End Portal Frame"), Some(blocks::END_PORTAL_FRAME));
        assert_eq!(parse_block("111"), Some(blocks::END_PORTAL_FRAME));
        assert_eq!(parse_block("End Portal"), Some(blocks::END_PORTAL));
        assert_eq!(parse_block("112"), Some(blocks::END_PORTAL));
        // Fase 14C (wiki Dragon Egg): el trofeo se parsea por nombre
        // (con o sin guion bajo) y por ID 114.
        assert_eq!(parse_block("Dragon Egg"), Some(blocks::DRAGON_EGG));
        assert_eq!(parse_block("dragon_egg"), Some(blocks::DRAGON_EGG));
        assert_eq!(parse_block("114"), Some(blocks::DRAGON_EGG));
        // Fase 15A: caña de azúcar 115, estantería 116, mesa de
        // encantamiento 117, mineral de lapislázuli 118 y bloque de
        // lapislázuli 119; el 120 es el hueco siguiente.
        assert_eq!(parse_block("Sugar Cane"), Some(blocks::SUGAR_CANE));
        assert_eq!(parse_block("sugar_cane"), Some(blocks::SUGAR_CANE));
        assert_eq!(parse_block("115"), Some(blocks::SUGAR_CANE));
        assert_eq!(parse_block("Bookshelf"), Some(blocks::BOOKSHELF));
        assert_eq!(parse_block("116"), Some(blocks::BOOKSHELF));
        assert_eq!(parse_block("Enchantment Table"), Some(blocks::ENCHANTMENT_TABLE));
        assert_eq!(parse_block("enchantment_table"), Some(blocks::ENCHANTMENT_TABLE));
        assert_eq!(parse_block("117"), Some(blocks::ENCHANTMENT_TABLE));
        assert_eq!(parse_block("Lapis Lazuli Ore"), Some(blocks::LAPIS_ORE));
        assert_eq!(parse_block("118"), Some(blocks::LAPIS_ORE));
        assert_eq!(parse_block("Lapis Lazuli Block"), Some(blocks::LAPIS_BLOCK));
        assert_eq!(parse_block("119"), Some(blocks::LAPIS_BLOCK));
        // Fase 15B: la mesa de brewing es el bloque 120. Fase 16C:
        // BLOCK_COUNT = 128 — los bloques 121-127 son las setas, el
        // melón, las copas/tallo del hongo grande y el tallo de melón.
        assert_eq!(parse_block("Brewing Stand"), Some(blocks::BREWING_STAND));
        assert_eq!(parse_block("brewing_stand"), Some(blocks::BREWING_STAND));
        assert_eq!(parse_block("120"), Some(blocks::BREWING_STAND));
        assert_eq!(parse_block("121"), Some(blocks::MUSHROOM_BROWN));
        assert_eq!(parse_block("Brown Mushroom"), Some(blocks::MUSHROOM_BROWN));
        assert_eq!(parse_block("Melon"), Some(blocks::MELON));
        // Fase 16E: BLOCK_COUNT = 140 — los bloques 128-139 son las
        // escaleras y losas de la 16E; el hueco siguiente es 140.
        assert_eq!(parse_block("128"), Some(blocks::WOOD_STAIRS));
        assert_eq!(parse_block("Wooden Stairs"), Some(blocks::WOOD_STAIRS));
        assert_eq!(parse_block("129"), Some(blocks::COBBLE_STAIRS));
        assert_eq!(parse_block("Cobblestone Stairs"), Some(blocks::COBBLE_STAIRS));
        assert_eq!(parse_block("130"), Some(blocks::STONE_BRICK_STAIRS));
        assert_eq!(parse_block("Stone Brick Stairs"), Some(blocks::STONE_BRICK_STAIRS));
        assert_eq!(parse_block("131"), Some(blocks::NETHER_BRICK_STAIRS));
        assert_eq!(parse_block("Nether Brick Stairs"), Some(blocks::NETHER_BRICK_STAIRS));
        assert_eq!(parse_block("132"), Some(blocks::STONE_SLAB));
        assert_eq!(parse_block("Stone Slab"), Some(blocks::STONE_SLAB));
        assert_eq!(parse_block("133"), Some(blocks::WOOD_SLAB));
        assert_eq!(parse_block("Wooden Slab"), Some(blocks::WOOD_SLAB));
        assert_eq!(parse_block("134"), Some(blocks::COBBLE_SLAB));
        assert_eq!(parse_block("Cobblestone Slab"), Some(blocks::COBBLE_SLAB));
        assert_eq!(parse_block("135"), Some(blocks::STONE_BRICK_SLAB));
        assert_eq!(parse_block("Stone Brick Slab"), Some(blocks::STONE_BRICK_SLAB));
        assert_eq!(parse_block("136"), Some(blocks::STONE_DOUBLE_SLAB));
        assert_eq!(parse_block("Stone Double Slab"), Some(blocks::STONE_DOUBLE_SLAB));
        assert_eq!(parse_block("137"), Some(blocks::WOOD_DOUBLE_SLAB));
        assert_eq!(parse_block("Wooden Double Slab"), Some(blocks::WOOD_DOUBLE_SLAB));
        assert_eq!(parse_block("138"), Some(blocks::COBBLE_DOUBLE_SLAB));
        assert_eq!(parse_block("Cobblestone Double Slab"), Some(blocks::COBBLE_DOUBLE_SLAB));
        assert_eq!(parse_block("139"), Some(blocks::STONE_BRICK_DOUBLE_SLAB));
        assert_eq!(parse_block("Stone Brick Double Slab"), Some(blocks::STONE_BRICK_DOUBLE_SLAB));
        // Fase 16F (wiki Snow_2011 / Snow_Block_2011): los bloques de
        // nieve son 140/141. Fase 17B: el Jukebox ocupa el ID de
        // bloque 142 (el espacio de ítems empezó en 143).
        assert_eq!(parse_block("140"), Some(blocks::SNOW_LAYER));
        assert_eq!(parse_block("Snow Layer"), Some(blocks::SNOW_LAYER));
        assert_eq!(parse_block("141"), Some(blocks::SNOW_BLOCK));
        assert_eq!(parse_block("Snow Block"), Some(blocks::SNOW_BLOCK));
        assert_eq!(parse_block("142"), Some(blocks::JUKEBOX));
        assert_eq!(parse_block("Jukebox"), Some(blocks::JUKEBOX));
        assert_eq!(parse_block("mystery"), None);
        assert_eq!(parse_block(""), None);
    }

    #[test]
    fn normalize_names_match() {
        assert_eq!(normalize_name("Grass Block"), normalize_name("grass_block"));
        assert_eq!(normalize_name("Oak Planks"), "oakplanks");
        assert_eq!(normalize_name("DIAMOND ORE"), "diamondore");
    }

    #[test]
    fn key_tokens() {
        assert_eq!(key_from_token("W"), Some(KeyCode::W));
        assert_eq!(key_from_token("a"), Some(KeyCode::A));
        assert_eq!(key_from_token("space"), Some(KeyCode::Space));
        assert_eq!(key_from_token("Jump"), Some(KeyCode::Space));
        assert_eq!(key_from_token("shift"), Some(KeyCode::LeftShift));
        assert_eq!(key_from_token("ctrl"), Some(KeyCode::LeftControl));
        assert_eq!(key_from_token("foo"), None);
    }
}
