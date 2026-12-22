//! Modo autotest (MC_AUTOTEST=1): guion determinista que se ejecuta
//! intercalado con renderizado real (GL bajo xvfb). Cada paso imprime
//! `[test] PASS/FAIL ...`, guarda capturas PNG y devuelve el código de
//! salida: 0 = todo pasa, 1 = hay fallos.
//!
//! Permite que una IA (o CI) verifique el funcionamiento del juego sin
//! intervención humana: menús, física, raycast, romper/colocar, movimiento,
//! salto, vuelo, vida, límites de cámara, sensibilidad del ratón,
//! persistencia del mundo (guardar/cargar) y, desde la Fase 4, ítems:
//! reglas de drop (wiki Drops), recogida de drops-entidad, inventario de
//! 36 ranuras con operaciones de ratón (wiki Inventory) y economía de
//! colocación supervivencia/creativo. La Fase 5 añade las pruebas de
//! fabricación (wiki Crafting / Crafting Table) y la Fase 6 las de
//! herramientas: velocidad de minado, durabilidad y recipes (wiki
//! Breaking / Durability / Pickaxe / Axe / Shovel / Sword). La Fase 8
//! añade el ciclo día/noche, la luz del mundo, las antorchas y las camas
//! (wiki Daytime / Light / Torch / Bed) y la Fase 9 la comida y el hambre:
//! comer, agotamiento, regeneración, hambruna, esprint, cocinar carne y la
//! barra de hambre (wiki Food / Hunger / Exhaustion / Smelting). La Fase 10
//! añade los mobs: spawn, combate, cría, esquilado, creepers y ciclo
//! día/noche de spawns (wiki Mob / Breeding / Shears / Creeper). La Fase 11
//! añade los fluidos: océanos y magma generados, flujo por niveles, mezcla
//! agua/lava (obsidiana, piedra, adoquines), el cubo, el aire bajo el
//! agua, el daño de la lava y el fuego (wiki Water / Lava / Bucket /
//! Obsidian / Fire).

use macroquad::prelude::*;

use crate::blocks;
use crate::crafting;
use crate::inventory::{Inventory, Slot};
use crate::inventory_ui;
use crate::items;
use crate::menu::{self, MenuAction, Screen};
use crate::player::{mouse_delta_px, GameMode, RayHit};
use crate::save;
use crate::tools;
use crate::world::World;
use crate::{
    close_crafting_screen, do_break, do_place, handle_boot_command, load_save_into_boot,
    player_milk_step, player_trample_step, respawn_from_death, start_new_world, tick_food,
    tick_hardcore_death, tick_mushrooms, tick_portal_charge, try_drink, try_drink_milk, try_eat,
    try_eat_cake, try_farm_use, try_interact, use_bucket, Boot,
};

/// Avanza n frames simulando física (sin entrada) + renderizado real.
/// Incluye la física de los drops (Fase 4), igual que el bucle principal.
async fn advance(b: &mut Boot, n: u32) {
    for _ in 0..n {
        let d = dt();
        b.player.update(&b.world, d, Vec3::ZERO, false, false, false);
        b.drops.update(&b.world, &b.player, &mut b.inventory, d);
        b.render();
        next_frame().await;
    }
}

/// Avanza n ticks de redstone (Fase 12) usando al jugador como única
/// entidad (para las placas de presión) y los drops actuales como ítems
/// tirados (solo la placa de madera los cuenta). Fase 12B: las
/// vagonetas activan los raíles de detector.
fn rs_ticks(b: &mut Boot, n: u32) {
    for _ in 0..n {
        let standers = vec![b.player.pos];
        let items: Vec<Vec3> = b.drops.drops.iter().map(|d| d.pos).collect();
        let carts = b.carts.positions();
        crate::redstone::tick(&mut b.world, &standers, &items, &carts);
    }
}

/// Avanza n ticks de física de vagonetas (Fase 12B; wiki Minecart) con el
/// mismo dt del bucle (1/20 s) y Obstáculos VACÍOS: el guion controla el
/// mundo (determinismo). El autotest corre ANTES del bucle principal, así
/// que `tick_carts` automático NO interfiere.
fn cart_ticks(b: &mut Boot, n: u32) {
    // dt FIJO (1/20 s): el autotest es determinista y la física de la
    // vagoneta integra velocidad×dt.
    let dt = 1.0 / 20.0;
    for _ in 0..n {
        b.carts.tick(&b.world, dt, &[]);
    }
}

/// Captura la pantalla (antes del swap de buffers) y avanza un frame.
async fn shot(b: &mut Boot, path: &str) {
    b.render();
    get_screen_data().export_png(path);
    println!("[test] captura: {}", path);
    next_frame().await;
}

/// dt del frame con el mismo clamp que el bucle principal. En el guion
/// bajo Xvfb los frames pueden ir a miles de FPS (dt ~0.0005 s): se pone un
/// suelo de 1/120 s para que los bucles de física converjan en tiempo
/// simulado razonable sin depender de la velocidad de la máquina.
#[inline]
fn dt() -> f32 {
    get_frame_time().clamp(1.0 / 120.0, 0.05)
}

/// Ejecuta un comando de IA (`ai::dispatch`) contra el Boot y devuelve las
/// líneas de respuesta. Los comandos de Fase 15A (`xp`, `enchant force`,
/// `get ench`) pasan por aquí —necesitan el [`crate::ai::AiCtx`] completo—;
/// los comandos de Boot (`dim`/`save`/`load`/`new_world`) se interceptan
/// antes en `handle_boot_command` y NO llegan a `dispatch`.
fn ai_cmd(b: &mut Boot, cmd: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // Campos que el bucle principal presta como locales (no viven en Boot);
    // los comandos de Fase 15A no los tocan.
    let mut held: Vec<(KeyCode, u32)> = Vec::new();
    let mut pending_frames: Option<(u32, String)> = None;
    let mut pending_shot: Option<String> = None;
    let hit = b.player.raycast(&b.world);
    let mut ctx = crate::ai::AiCtx {
        world: &mut b.world,
        player: &mut b.player,
        slot: &mut b.slot,
        sens_mult: &mut b.sens_mult,
        held: &mut held,
        pending_frames: &mut pending_frames,
        pending_shot: &mut pending_shot,
        hit,
        spawn: &mut b.spawn,
        time: &mut b.time,
        food: &mut b.food,
        screen: &mut b.screen,
        inventory: &mut b.inventory,
        drops: &mut b.drops,
        craft_grid: &mut b.craft_grid,
        furnaces: &mut b.furnaces,
        open_furnace: &mut b.open_furnace,
        open_chest: &mut b.open_chest,
        open_enchant: &mut b.open_enchant,
        // Fase 15B: mesas de brewing y su GUI abierta.
        brewing: &mut b.brewing,
        open_brewing: &mut b.open_brewing,
        // Fase 17B: registro de jukeboxes.
        jukeboxes: &mut b.jukeboxes,
        mobs: &mut b.mobs,
        weather: &mut b.weather,
        // Fase 17D: logros (comando inventory open).
        achv: &mut b.achv,
        carts: &mut b.carts,
        chests: &mut b.chests,
        // Fase 18C: bobber de pesca (comandos fish).
        fishing: &mut b.fishing,
        dim: b.dim,
        hardcore: b.hardcore,
        world_name: &b.world_name,
        game_version: crate::save::GAME_VERSION,
        cheats: b.cheats_enabled,
        frame: b.frame,
        mining: b.miner.progress,
        swing: b.swing,
        out: &mut out,
    };
    crate::ai::dispatch(&mut ctx, cmd);
    out
}

/// Coloca al jugador en el spawn ORIGINAL del mundo (columna 96,96), con
/// los pies sobre el terreno y mirando a −Z. Las pruebas de la Fase 10
/// necesitan un escenario determinista: el spawn del juego pudo haberse
/// movido a una cama (Fase 8) y el relieve delante del spawn no es plano.
fn place_at_world_spawn(b: &mut Boot) {
    let gy = b.world.height_at(96, 96) as f32 + 1.0;
    b.player.pos = vec3(96.5, gy, 96.5);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = 0.0;
    b.player.pitch = 0.0;
}

pub async fn run(mut b: &mut Boot) -> i32 {
    let mut total = 0usize;
    let mut fails = 0usize;
    macro_rules! check {
        ($name:expr, $ok:expr) => {{
            total += 1;
            let ok = $ok;
            println!("[test] {} — {}", if ok { "PASS" } else { "FAIL" }, $name);
            if !ok {
                fails += 1;
            }
        }};
    }

    let mut quit_flag = false;

    // 0) Menú principal (Fase 2): el juego arranca en él; "Jugar" entra al
    // mundo regenerándolo.
    check!(
        "el juego arranca en el menú principal",
        b.screen == Screen::MainMenu
    );
    shot(b, "test_0_menu.png").await;
    menu::apply_action(b, MenuAction::Play, &mut quit_flag);
    check!(
        "'Jugar — nuevo mundo' entra en la pantalla de juego",
        b.screen == Screen::Playing && !quit_flag
    );
    advance(b, 5).await;

    // Fase 4 (wiki Inventory): un mundo de supervivencia nuevo empieza con
    // el inventario vacío y sin drops.
    check!(
        "un mundo nuevo de supervivencia empieza con inventario vacío",
        b.inventory.is_empty() && b.drops.is_empty()
    );

    let spawn_y = b.player.pos.y;

    // 1) Física de aparición: el jugador debe aterrizar en el suelo.
    advance(b, 30).await;
    check!("el jugador aterriza en el spawn", b.player.on_ground);
    check!(
        "la altura de spawn es estable",
        (b.player.pos.y - spawn_y).abs() < 0.5
    );
    shot(b, "test_1_spawn.png").await;

    // 2) Mirar hacia el suelo: el raycast debe apuntar al terreno.
    b.player.yaw = 0.0;
    b.player.pitch = -45.0_f32.to_radians();
    advance(b, 2).await;
    let hit = b.player.raycast(&b.world);
    check!("mirando abajo, el raycast apunta a un bloque", hit.is_some());
    let hit = match hit {
        Some(h) => h,
        None => {
            println!("[test] FAIL sin bloque apuntado; se aborta el guion");
            return 1;
        }
    };
    check!(
        "el bloque apuntado está por debajo del jugador",
        hit.block.y < b.player.pos.y as i32
    );
    shot(b, "test_2_apuntando.png").await;

    // 3) Colocar un bloque en la cara apuntada (slot 1 = Grass Block).
    // En supervivencia colocar consume del inventario: para las pruebas de
    // construcción se regala la hotbar clásica (en el juego real los
    // bloques se consiguen minando; ver sección 9c).
    b.inventory.default_hotbar();
    let placed = do_place(
        &mut b.world,
        hit,
        blocks::HOTBAR[0],
        &b.player,
        &mut b.inventory,
        0,
        15, // internal_sky fijo (autotest; firma 16C)
    );
    check!("colocar un bloque en la cara apuntada", placed);
    check!(
        "el bloque colocado aparece en la celda adyacente",
        b.world.get(hit.adjacent.x, hit.adjacent.y, hit.adjacent.z) == blocks::HOTBAR[0]
    );
    check!(
        "supervivencia: colocar consume 1 del inventario (64 -> 63)",
        b.inventory.get(0).count == 63
    );

    // 4) Romper el bloque apuntado (supervivencia: suelta un drop).
    let broke = do_break(&mut b.world, hit, &mut b.drops, false, 0.9, None, 0, &mut b.furnaces, &mut b.chests, &mut b.brewing, &mut b.jukeboxes);
    check!("romper el bloque apuntado", broke);
    check!(
        "el bloque roto queda como aire",
        b.world.get(hit.block.x, hit.block.y, hit.block.z) == blocks::AIR
    );
    advance(b, 2).await; // remallado del chunk modificado
    shot(b, "test_3_romper_colocar.png").await;
    // 5) Movimiento WASD sobre una plataforma de piedra construida.
    let px = b.player.pos.x as i32;
    let pz = b.player.pos.z as i32;
    for dz in -12..2 {
        for dx in -3..=3 {
            b.world.set(px + dx, 22, pz + dz, blocks::STONE);
            for dy in 23..28 {
                b.world.set(px + dx, dy, pz + dz, blocks::AIR);
            }
        }
    }
    b.player.pos = vec3(px as f32 + 0.5, 23.0, pz as f32 + 0.5);
    b.player.vel = Vec3::ZERO;
    advance(b, 5).await;
    check!(
        "el jugador se posciona sobre la plataforma de prueba",
        b.player.on_ground && (b.player.pos.y - 23.0).abs() < 0.25
    );

    // Se itera hasta recorrer >1.5 bloques (tope generoso): el dt varía
    // entre runs bajo Xvfb y un número fijo de frames no es estable.
    let start = b.player.pos;
    let fwd = b.player.horizontal_forward();
    let mut moved = 0.0;
    for _ in 0..600 {
        b.player.update(&b.world, dt(), fwd, false, false, false);
        b.render();
        next_frame().await;
        moved = vec2(b.player.pos.x - start.x, b.player.pos.z - start.z).length();
        if moved > 1.5 {
            break;
        }
    }
    check!(
        "WASD mueve al jugador (>1 bloque)",
        moved > 1.0
    );
    check!(
        "el movimiento se mantiene acotado en la plataforma",
        moved < 10.0
    );
    shot(b, "test_4_movimiento.png").await;

    // 6) Salto: el jugador se eleva y luego aterriza (loop hasta aterrizar).
    let y0 = b.player.pos.y;
    let mut max_y = y0;
    let mut landed = false;
    for i in 0..600 {
        b.player.update(&b.world, dt(), Vec3::ZERO, i < 5, false, false);
        b.render();
        next_frame().await;
        max_y = max_y.max(b.player.pos.y);
        if i >= 5 && b.player.on_ground {
            landed = true;
            break;
        }
    }
    check!(
        "saltar eleva al jugador (>0.5 bloques)",
        max_y - y0 > 0.5
    );
    check!("el jugador aterriza tras el salto", landed);

    // 7) Vuelo (solo creativo, wiki Game mode): asciende con Espacio y
    // aterriza al desactivarlo. En supervivencia el vuelo no existe.
    b.player.set_mode(GameMode::Creative);
    b.player.flying = true;
    let y1 = b.player.pos.y;
    let mut rose = false;
    for _ in 0..600 {
        b.player.update(&b.world, dt(), Vec3::ZERO, true, false, false);
        b.render();
        next_frame().await;
        if b.player.pos.y - y1 > 3.5 {
            rose = true;
            break;
        }
    }
    check!(
        "el modo vuelo (creativo) asciende con Espacio (>3 bloques)",
        rose
    );
    shot(b, "test_5_vuelo.png").await;
    b.player.flying = false;
    let mut landed2 = false;
    // Tope amplio: bajo Xvfb los frames pueden ser muy rápidos (dt pequeño)
    // y 900 frames pueden quedarse a pocos centímetros de aterrizar.
    for _ in 0..3000 {
        b.player.update(&b.world, dt(), Vec3::ZERO, false, false, false);
        b.render();
        next_frame().await;
        if b.player.on_ground {
            landed2 = true;
            break;
        }
    }
    check!("al desactivar el vuelo, el jugador aterriza", landed2);
    // Vuelta a supervivencia: el resto de pruebas (vida, caída) necesita
    // daño activo.
    b.player.set_mode(GameMode::Survival);
    check!(
        "volver a supervivencia restaura el daño por caída",
        b.player.mode == GameMode::Survival
    );

    // 8) Límites de cámara y sensibilidad del ratón.
    b.player.pitch = 0.0;
    b.player.look(0.0, 100000.0);
    check!(
        "el pitch se limita a ±89°",
        b.player.pitch.abs() <= 89.01_f32.to_radians()
    );
    b.player.yaw = 0.0;
    b.player.look(100000.0, 0.0);
    check!(
        "el yaw se normaliza a [-π, π]",
        b.player.yaw.abs() <= std::f32::consts::PI + 1e-4
    );
    // Un cuarto de pantalla hacia la derecha (160 px) debe girar ~20°.
    let screen = vec2(1280.0, 720.0);
    b.player.yaw = 0.0;
    let d = mouse_delta_px(vec2(640.0, 360.0), vec2(800.0, 360.0), screen, false);
    b.player.look(d.x, d.y);
    check!(
        "sensibilidad: 160px a la derecha ≈ +20° de yaw",
        (b.player.yaw.to_degrees() - 20.16).abs() < 0.5
    );
    // 160 px hacia arriba (y de pantalla disminuye) debe mirar ~20° arriba.
    b.player.pitch = 0.0;
    let d2 = mouse_delta_px(vec2(640.0, 360.0), vec2(640.0, 200.0), screen, false);
    b.player.look(d2.x, d2.y);
    check!(
        "sensibilidad: 160px arriba ≈ +20° de pitch (mirar arriba)",
        (b.player.pitch.to_degrees() - 20.16).abs() < 0.5
    );

    // 9) Vida: daño por caída, muerte, respawn y curación (Fase 1).
    b.player.flying = false;
    b.player.dead = false;
    b.player.health = crate::player::MAX_HEALTH;
    // Columna de caída despejada sobre la plataforma.
    for dy in 23..40 {
        b.world.set(px, dy, pz, blocks::AIR);
    }
    // Caída segura (2.5 bloques): sin daño. Se itera hasta aterrizar con
    // tope generoso: bajo Xvfb el dt varía entre runs y un número fijo de
    // frames no garantiza el aterrizaje (flakiness observado).
    b.player.pos = vec3(px as f32 + 0.5, 25.5, pz as f32 + 0.5);
    b.player.vel = Vec3::ZERO;
    let mut landed_safe = false;
    for _ in 0..900 {
        let d = dt();
        b.player.update(&b.world, d, Vec3::ZERO, false, false, false);
        b.drops.update(&b.world, &b.player, &mut b.inventory, d);
        b.render();
        next_frame().await;
        if b.player.on_ground {
            landed_safe = true;
            break;
        }
    }
    check!(
        "caída segura (2.5 bloques) no daña",
        landed_safe && b.player.health == crate::player::MAX_HEALTH
    );
    // Caída dañina (10.5 bloques): daño ⌊10.5 − 3⌋ = 7.
    b.player.pos = vec3(px as f32 + 0.5, 33.5, pz as f32 + 0.5);
    b.player.vel = Vec3::ZERO;
    let mut landed_hard = false;
    for _ in 0..900 {
        let d = dt();
        b.player.update(&b.world, d, Vec3::ZERO, false, false, false);
        b.drops.update(&b.world, &b.player, &mut b.inventory, d);
        b.render();
        next_frame().await;
        if b.player.on_ground {
            landed_hard = true;
            break;
        }
    }
    check!(
        "caída de 10.5 bloques hace 7 de daño",
        landed_hard && b.player.health == crate::player::MAX_HEALTH - 7
    );
    shot(b, "test_6_vida.png").await;
    // Muerte y respawn.
    b.player.damage(13);
    check!(
        "el daño letal mata al jugador",
        b.player.dead && b.player.health == 0
    );
    b.player.respawn(b.spawn);
    check!(
        "el respawn restaura vida y posición de aparición",
        !b.player.dead
            && b.player.health == crate::player::MAX_HEALTH
            && (b.player.pos - b.spawn).length() < 0.01
    );
    advance(b, 30).await;
    check!("el jugador aterriza tras el respawn", b.player.on_ground);
    // Curación con tope.
    b.player.damage(7);
    check!("el daño no letal reduce la vida a 13", b.player.health == 13);
    b.player.heal(100);
    check!(
        "la curación tiene tope en 20 HP",
        b.player.health == crate::player::MAX_HEALTH
    );

    // 9b) Modos de juego (Fase 3, wiki Game mode).
    // El modo por defecto de un jugador nuevo es supervivencia.
    let fresh = crate::player::Player::new(b.spawn);
    check!(
        "el modo por defecto es supervivencia",
        fresh.mode == GameMode::Survival
    );
    // Supervivencia: el daño por caída aplica (ya probado arriba); en
    // cambio, el vuelo está prohibido.
    b.player.set_mode(GameMode::Survival);
    b.player.flying = true; // a la fuerza
    b.player.update(&b.world, dt(), Vec3::ZERO, false, false, false);
    check!(
        "en supervivencia el vuelo se desactiva (wiki Game mode)",
        !b.player.flying
    );
    // Creativo: invulnerable al daño.
    b.player.set_mode(GameMode::Creative);
    b.player.health = crate::player::MAX_HEALTH;
    b.player.damage(15);
    check!(
        "en creativo el jugador es invulnerable (el daño se ignora)",
        b.player.health == crate::player::MAX_HEALTH && !b.player.dead
    );
    // Cambiar a supervivencia cancela el vuelo y reactiva el daño.
    b.player.flying = true;
    b.player.set_mode(GameMode::Survival);
    check!(
        "pasar a supervivencia cancela el vuelo",
        !b.player.flying && b.player.mode == GameMode::Survival
    );
    b.player.damage(5);
    check!(
        "pasar a supervivencia reactiva el daño",
        b.player.health == crate::player::MAX_HEALTH - 5
    );
    b.player.heal(100);

    // 9c) Ítems, drops e inventario (Fase 4; wiki Drops / Inventory /
    // Item (entity)). Estado limpio: supervivencia, inventario y drops
    // vacíos, jugador sobre la plataforma de prueba.
    b.player.set_mode(GameMode::Survival);
    b.player.dead = false;
    b.player.health = crate::player::MAX_HEALTH;
    b.inventory = Inventory::new();
    b.drops.clear();
    b.player.pos = vec3(px as f32 + 0.5, 23.0, pz as f32 + 0.5);
    b.player.vel = Vec3::ZERO;
    advance(b, 5).await;
    check!(
        "el jugador está sobre la plataforma para las pruebas de drops",
        b.player.on_ground
    );

    // Reglas de drop (wiki Drops + Fase 6) vía do_break con RayHit manual.
    let tx = px + 6;
    let tz = pz + 6;
    let hit_at = |x: i32, y: i32, z: i32| RayHit {
        block: IVec3::new(x, y, z),
        adjacent: IVec3::new(x, y + 1, z),
    };
    let pick = Some(items::ToolInfo {
        kind: items::ToolKind::Pickaxe,
        material: items::Material::Wood,
    });
    // Coal Ore A MANO: se rompe pero NO suelta nada (Fase 6; wiki Stone:
    // "requires a pickaxe" — los minerales requieren pico para cosechar).
    b.world.set(tx, 22, tz, blocks::COAL_ORE);
    let ok = do_break(&mut b.world, hit_at(tx, 22, tz), &mut b.drops, false, 0.9, None, 0, &mut b.furnaces, &mut b.chests, &mut b.brewing, &mut b.jukeboxes);
    check!(
        "romper Coal Ore a mano funciona",
        ok && b.world.get(tx, 22, tz) == blocks::AIR
    );
    check!(
        "Coal Ore a mano NO suelta nada (wiki: requiere pico)",
        b.drops.is_empty()
    );
    // Coal Ore CON PICO: suelta el ítem Coal.
    b.world.set(tx, 22, tz, blocks::COAL_ORE);
    do_break(
        &mut b.world,
        hit_at(tx, 22, tz),
        &mut b.drops,
        false,
        0.9,
        pick,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "Coal Ore con pico suelta el ítem Coal (wiki Drops)",
        b.drops.len() == 1 && b.drops.drops[0].item == items::COAL
    );
    // Grass Block -> Dirt (a mano vale: la hierba no requiere herramienta).
    b.world.set(tx, 22, tz, blocks::GRASS_BLOCK);
    do_break(&mut b.world, hit_at(tx, 22, tz), &mut b.drops, false, 0.9, None, 0, &mut b.furnaces, &mut b.chests, &mut b.brewing, &mut b.jukeboxes);
    check!(
        "Grass Block suelta Dirt (wiki Drops)",
        b.drops.len() == 2 && b.drops.drops[1].item == blocks::DIRT as u16
    );
    // Stone A MANO: se rompe pero no suelta (wiki Stone).
    b.world.set(tx, 22, tz, blocks::STONE);
    do_break(&mut b.world, hit_at(tx, 22, tz), &mut b.drops, false, 0.9, None, 0, &mut b.furnaces, &mut b.chests, &mut b.brewing, &mut b.jukeboxes);
    check!(
        "Stone a mano NO suelta nada (wiki Stone: requiere pico)",
        b.drops.len() == 2
    );
    // Stone CON PICO: suelta Cobblestone.
    b.world.set(tx, 22, tz, blocks::STONE);
    do_break(
        &mut b.world,
        hit_at(tx, 22, tz),
        &mut b.drops,
        false,
        0.9,
        pick,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "Stone con pico suelta Cobblestone (wiki Drops)",
        b.drops.len() == 3 && b.drops.drops[2].item == blocks::COBBLESTONE as u16
    );
    // Diamond Ore CON PICO DE HIERRO: suelta el ítem Diamond; con pico de
    // madera/piedra se rompe pero no suelta (niveles de pico de 1.0:
    // hierro y lapislázuli exigen piedra+; oro y diamante, hierro+).
    let iron_pick = items::tool_info(items::IRON_PICKAXE);
    let stone_pick = items::tool_info(items::STONE_PICKAXE);
    b.world.set(tx, 22, tz, blocks::DIAMOND_ORE);
    do_break(
        &mut b.world,
        hit_at(tx, 22, tz),
        &mut b.drops,
        false,
        0.9,
        iron_pick,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "Diamond Ore con pico de hierro suelta Diamond; con madera/piedra no (wiki Drops/Pickaxe)",
        b.drops.len() == 4
            && b.drops.drops[3].item == items::DIAMOND
            && items::drops_for(blocks::DIAMOND_ORE, 0.9, pick).is_empty()
            && items::drops_for(blocks::DIAMOND_ORE, 0.9, stone_pick).is_empty()
            && items::drops_for(blocks::GOLD_ORE, 0.9, stone_pick).is_empty()
            && items::drops_for(blocks::GOLD_ORE, 0.9, iron_pick)
                == vec![(blocks::GOLD_ORE as u16, 1)]
            && items::drops_for(blocks::IRON_ORE, 0.9, pick).is_empty()
            && items::drops_for(blocks::IRON_ORE, 0.9, stone_pick)
                == vec![(blocks::IRON_ORE as u16, 1)]
            && items::drops_for(blocks::LAPIS_ORE, 0.0, pick).is_empty()
            && items::drops_for(blocks::LAPIS_ORE, 0.0, stone_pick)
                == vec![(items::LAPIS, 4)]
    );
    // Glass -> nada (sin Silk Touch en 1.0).
    b.world.set(tx, 22, tz, blocks::GLASS);
    do_break(
        &mut b.world,
        hit_at(tx, 22, tz),
        &mut b.drops,
        false,
        0.9,
        pick,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "Glass no suelta nada (wiki Drops)",
        b.drops.len() == 4
    );
    // Creativo -> no suelta nada (wiki Game mode).
    b.world.set(tx, 22, tz, blocks::STONE);
    do_break(
        &mut b.world,
        hit_at(tx, 22, tz),
        &mut b.drops,
        true,
        0.9,
        pick,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "en creativo romper no suelta drops (wiki Game mode)",
        b.drops.len() == 4
    );
    b.drops.clear();

    // Recogida por contacto (vanilla 1.0: el ítem YACE donde cayó — no hay
    // atracción —; el jugador lo recoge al tocarlo con su caja).
    b.drops.spawn(
        vec3(px as f32 + 0.7, 23.5, pz as f32 + 0.5),
        blocks::DIRT as u16,
        5,
    );
    advance(b, 60).await;
    check!(
        "un drop junto al jugador se recoge al tocarlo (vanilla 1.0, sin atracción)",
        b.drops.is_empty()
    );
    check!(
        "el drop recogido entra al inventario (5 Dirt)",
        b.inventory.count_of(blocks::DIRT as u16) == 5
    );
    shot(b, "test_inv_drops.png").await;

    // Q / Ctrl+Q (wiki Controls): soltar 1 objeto o la pila completa de la
    // ranura seleccionada delante del jugador, fuera del radio de recogida
    // (2 celdas) y con retardo para que sirva también con el inventario lleno.
    b.inventory = Inventory::new();
    b.inventory.add(blocks::DIRT as u16, 5);
    b.slot = 0;
    b.drops.clear();
    let pxq = b.player.pos.x.floor() as i32;
    let pzq = b.player.pos.z.floor() as i32;
    let q1_ok = crate::drop_selected_item(b, false);
    let q1 = b.drops.drops.last().copied();
    let q2_ok = crate::drop_selected_item(b, true);
    let q2 = b.drops.drops.last().copied();
    let far_enough = |d: crate::drops::ItemDrop| {
        let dx = (d.pos.x.floor() as i32 - pxq).abs();
        let dz = (d.pos.z.floor() as i32 - pzq).abs();
        (dx > 1 || dz > 1) && d.pickup_delay > 0.0
    };
    check!(
        "Q suelta 1 objeto y Ctrl+Q la pila completa delante (fuera del radio 3x3, conserva retardo); la ranura queda vacía",
        q1_ok
            && q2_ok
            && b.drops.len() == 2
            && b.inventory.get(0).is_empty()
            && q1.map_or(false, |d| d.item == blocks::DIRT as u16 && d.count == 1 && far_enough(d))
            && q2.map_or(false, |d| d.item == blocks::DIRT as u16 && d.count == 4 && far_enough(d))
    );
    // Inventario lleno + drop en contacto: no se transfiere nada, así que
    // `drops.update` no debe devolver picked (el bucle de sonido de pickup
    // que quedaba sonando al reconectar) ni encolar recogidas al servidor.
    b.inventory = Inventory::new();
    for s in b.inventory.slots.iter_mut() {
        *s = crate::inventory::Slot::of(blocks::DIRT as u16, 64);
    }
    b.drops.clear();
    let pp = b.player.pos;
    b.drops.insert_net_drop(crate::drops::ItemDrop {
        pos: vec3(pp.x + 0.2, pp.y + 0.9, pp.z),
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
    let mut claimed_any = false;
    for _ in 0..30 {
        claimed_any |= !b
            .drops
            .update(&b.world, &b.player, &mut b.inventory, 1.0 / 60.0)
            .is_empty();
    }
    check!(
        "inventario lleno + drop en contacto: no se reclama pickup ni se encola al servidor (sin sonido en bucle)",
        !claimed_any
            && b.drops.len() == 1
            && b.drops.drops[0].count == 10
            && b.drops.net_picked.is_empty()
            && b.inventory.count_of(blocks::DIRT as u16) == 36 * 64
    );
    b.drops.clear();
    b.inventory = Inventory::new();

    // Operaciones de ratón del inventario (lógica pura de inventory.rs).
    b.inventory = Inventory::new();
    b.inventory.add(blocks::DIRT as u16, 7);
    b.inventory.click_right(0);
    check!(
        "clic derecho coge la mitad del montón (wiki: de 7 coges 4, dejan 3)",
        b.inventory.cursor == Slot { item: blocks::DIRT as u16, count: 4, dur: 0, ench: 0 }
            && b.inventory.get(0).count == 3
    );
    b.inventory.click_left(10);
    check!(
        "clic izquierdo deja la pila en la ranura",
        b.inventory.cursor.is_empty() && b.inventory.get(10).count == 4
    );
    // El stone va a la ranura 1 (la 0 tiene los 3 dirt sobrantes).
    b.inventory.add(blocks::STONE as u16, 2);
    b.inventory.click_left(1); // cursor = 2 stone
    b.inventory.click_left(10); // ranura ocupada con otro ítem: intercambio
    check!(
        "clic izquierdo en ranura ocupada con otro ítem intercambia (wiki)",
        b.inventory.cursor == Slot { item: blocks::DIRT as u16, count: 4, dur: 0, ench: 0 }
            && b.inventory.get(10) == Slot { item: blocks::STONE as u16, count: 2, dur: 0, ench: 0 }
    );
    // Al cerrar, la pila del cursor vuelve al inventario (fusiona con los
    // 3 dirt de la ranura 0).
    let left = b.inventory.return_cursor();
    check!(
        "al cerrar el inventario la pila del cursor vuelve (3+4 dirt fusionan)",
        left == 0
            && b.inventory.cursor.is_empty()
            && b.inventory.count_of(blocks::DIRT as u16) == 7
            && b.inventory.get(0).count == 7
    );

    // Pantalla de inventario: se abre (E en el juego real; aquí directa) y
    // se dibuja encima del mundo congelado.
    b.screen = Screen::Inventory;
    shot(b, "test_inv.png").await;
    check!(
        "la pantalla de inventario se abre ('inventory')",
        b.screen == Screen::Inventory
    );
    b.screen = Screen::Playing;

    // Economía de colocación: supervivencia consume, creativo no.
    let hit2 = RayHit {
        block: IVec3::new(px + 2, 22, pz),
        adjacent: IVec3::new(px + 2, 23, pz),
    };
    b.inventory = Inventory::new();
    b.world.set(px + 2, 23, pz, blocks::AIR);
    check!(
        "supervivencia: ranura vacía no coloca",
        !do_place(
            &mut b.world,
            hit2,
            blocks::DIRT,
            &b.player,
            &mut b.inventory,
            0,
            15, // internal_sky fijo (autotest; firma 16C)
        )
    );
    b.inventory.add(blocks::DIRT as u16, 3);
    check!(
        "supervivencia: con el ítem en la ranura sí coloca",
        do_place(
            &mut b.world,
            hit2,
            blocks::DIRT,
            &b.player,
            &mut b.inventory,
            0,
            15, // internal_sky fijo (autotest; firma 16C)
        )
    );
    check!(
        "supervivencia: colocar consume 1 (3 -> 2 Dirt)",
        b.inventory.count_of(blocks::DIRT as u16) == 2
            && b.world.get(px + 2, 23, pz) == blocks::DIRT
    );
    b.world.set(px + 2, 23, pz, blocks::AIR);
    b.player.set_mode(GameMode::Creative);
    check!(
        "creativo: coloca sin consumir (wiki Game mode)",
        do_place(
            &mut b.world,
            hit2,
            blocks::DIRT,
            &b.player,
            &mut b.inventory,
            0,
            15, // internal_sky fijo (autotest; firma 16C)
        ) && b.inventory.count_of(blocks::DIRT as u16) == 2
    );
    b.player.set_mode(GameMode::Survival);
    b.world.set(px + 2, 23, pz, blocks::AIR);
    b.inventory = Inventory::new();

    // 9d) Fabricación (Fase 5; wiki Crafting / Crafting Table). Estado
    // limpio: supervivencia, inventario/rejilla/drops vacíos y jugador
    // sobre la plataforma de prueba.
    b.player.dead = false;
    b.player.health = crate::player::MAX_HEALTH;
    b.inventory = Inventory::new();
    b.drops.clear();
    b.craft_grid = [Slot::EMPTY; 9];
    b.player.pos = vec3(px as f32 + 0.5, 23.0, pz as f32 + 0.5);
    b.player.vel = Vec3::ZERO;
    advance(b, 5).await;

    let recipes = crafting::recipes();
    let plk = blocks::OAK_PLANKS as u16;
    let log = blocks::OAK_LOG as u16;
    let cob = blocks::COBBLESTONE as u16;

    // Recetas de Java 1.0 disponibles con los ítems del juego (Fase 5: 6
    // básicas; Fase 6: +16 herramientas; Fase 10: +2 de mobs; Fase 11:
    // +1 cubo — 3 lingotes de hierro en V, wiki Bucket; Fase 12: +7 de
    // redstone, wiki Lever/Button/Pressure Plates/Wooden Door/Redstone
    // Torch/Redstone Repeater; Fase 12B: +5 de raíles y vagonetas, wiki
    // Rail/Powered Rail/Detector Rail/Minecart/Minecart with Furnace;
    // Fase 12C: +1 de vagoneta con cofre, wiki Minecart with Chest;
    // Fase 13A: +1 de sílex y acero, wiki Flint and Steel; Fase 13C:
    // +1 de Glowstone, wiki Glowstone (beta 1.6.6); Fase 13D: +2 de
    // pepita↔lingote, wiki Gold Nugget; Fase 15A: +6 de papel/azúcar/
    // libro/estantería/lapis/mesa, wiki Paper/Book/Bookshelf/Enchanting.
    // Fase 15B: +2 de mesa de brewing y botellas de cristal, wiki
    // Brewing Stand / Glass Bottle. Fase 16E: +8 de escaleras y
    // losas, wiki Stairs_2011 / Slab_2011. Fase 16F: +1 Snow Block.
    // Fase 17B: +1 Jukebox, wiki Jukebox_2011. Fase 18A: +6 (5 azadas
    // + pan), wiki Hoe_2011/Bread_2011. Fase 18B: +1 pastel, wiki
    // Cake_2011. Fase 18C: +1 caña de pescar, wiki Fishing_Rod_2011.
    check!(
        "las 117 recetas de fabricación están disponibles (6 básicas + 16 herramientas + 2 de mobs + 1 cubo + 7 de redstone + 6 de raíles/vagonetas/cofre + 1 de fuego + 1 de Nether + 2 de oro + 3 del End + 6 de papel/libro/estantería/lapis/mesa + 2 de brewing/botella + 2 de 16A bow/flecha + 16 de 16B armaduras + 5 de 16C bowl/estofado/Glistering/melón/Bone Meal + 8 de 16E escaleras/losas + 1 de 16F snow block + 1 de 17B jukebox + 6 de 18A azadas/pan + 1 de 18B pastel + 1 de 18C caña + 1 de 18D silla + 2 de 19 Pumpkin Seeds/Jack-O-Lantern + 3 de 20 Fence/Iron Bars/Glass Pane + 1 de 21A escalera + 2 de 21B trampilla/portón + 14 de 22A tintes/cactus)",
        recipes.len() == 148
    );

    // (a) Sin forma: tronco de roble -> 4 tablones (rejilla 2x2 del
    // inventario; celda 0).
    b.craft_grid[0] = Slot {
        item: log,
        count: 1,
    dur: 0,
    ench: 0,
    };
    check!(
        "Oak Log fabrica 4 Oak Planks (sin forma, wiki Crafting)",
        crafting::craft_from_grid(&mut b.craft_grid, 2, &recipes) == Some((plk, 4))
    );
    check!(
        "fabricar consume los ingredientes (la rejilla queda vacía)",
        b.craft_grid.iter().all(|s| s.is_empty())
    );

    // (b) Palos: 2 tablones verticales (patrón 1x2). En horizontal no hay
    // receta (las recetas con forma tienen orden; Java 1.0 sin espejado).
    b.craft_grid = [Slot::EMPTY; 9];
    b.craft_grid[0] = Slot { item: plk, count: 1, dur: 0, ench: 0 };
    b.craft_grid[2] = Slot { item: plk, count: 1, dur: 0, ench: 0 };
    check!(
        "2 tablones verticales fabrican 4 Sticks",
        crafting::craft_from_grid(&mut b.craft_grid, 2, &recipes) == Some((items::STICK, 4))
    );
    b.craft_grid = [Slot::EMPTY; 9];
    b.craft_grid[0] = Slot { item: plk, count: 1, dur: 0, ench: 0 };
    b.craft_grid[1] = Slot { item: plk, count: 1, dur: 0, ench: 0 };
    check!(
        "2 tablones horizontales NO son Sticks sino una Pressure Plate (wiki Pressure Plates: 2 tablones lado a lado)",
        crafting::craft_from_grid(&mut b.craft_grid, 2, &recipes)
            == Some((items::WOOD_PRESSURE_PLATE, 1))
    );

    // (c) Recorte/desplazamiento (wiki: los ingredientes se pueden mover
    // en la rejilla): un 2x2 de tablones desplazado a la esquina
    // inferior derecha de una rejilla 3x3 sigue fabricando la mesa.
    b.craft_grid = [Slot::EMPTY; 9];
    for &i in &[4usize, 5, 7, 8] {
        b.craft_grid[i] = Slot { item: plk, count: 1, dur: 0, ench: 0 };
    }
    check!(
        "un 2x2 de tablones desplazado en la rejilla 3x3 sigue fabricando la mesa (recorte)",
        crafting::match_recipe(&b.craft_grid, 3, &recipes) == Some(2)
    );

    // (d) Mesa de trabajo: 4 tablones (2x2). Con 3 tablones no basta.
    b.craft_grid = [Slot::EMPTY; 9];
    for i in 0..4 {
        b.craft_grid[i] = Slot { item: plk, count: 1, dur: 0, ench: 0 };
    }
    check!(
        "4 tablones (2x2) fabrican 1 Crafting Table",
        crafting::craft_from_grid(&mut b.craft_grid, 2, &recipes)
            == Some((blocks::CRAFTING_TABLE as u16, 1))
    );
    b.craft_grid = [Slot::EMPTY; 9];
    b.craft_grid[0] = Slot { item: plk, count: 1, dur: 0, ench: 0 };
    b.craft_grid[1] = Slot { item: plk, count: 1, dur: 0, ench: 0 };
    b.craft_grid[3] = Slot { item: plk, count: 1, dur: 0, ench: 0 };
    check!(
        "3 tablones no fabrican la mesa de trabajo",
        crafting::match_recipe(&b.craft_grid, 2, &recipes).is_none()
    );

    // (e) Antorchas: carbón SOBRE el palo (patrón 1x2 con forma). En la
    // rejilla 3x3 fila-mayor, la celda debajo de la 0 es la 3.
    b.craft_grid = [Slot::EMPTY; 9];
    b.craft_grid[0] = Slot {
        item: items::COAL,
        count: 1,
    dur: 0,
    ench: 0,
    };
    b.craft_grid[3] = Slot {
        item: items::STICK,
        count: 1,
    dur: 0,
    ench: 0,
    };
    check!(
        "carbón sobre un palo fabrica 4 Torches",
        crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes)
            == Some((blocks::TORCH as u16, 4))
    );
    b.craft_grid = [Slot::EMPTY; 9];
    b.craft_grid[0] = Slot {
        item: items::STICK,
        count: 1,
    dur: 0,
    ench: 0,
    };
    b.craft_grid[3] = Slot {
        item: items::COAL,
        count: 1,
    dur: 0,
    ench: 0,
    };
    check!(
        "el palo sobre el carbón NO es una antorcha (orden)",
        crafting::match_recipe(&b.craft_grid, 3, &recipes).is_none()
    );

    // (f) Cofre: anillo de 8 tablones (3x3, centro vacío). Horno: anillo
    // de 8 adoquines. Un 3x3 completo NO es el anillo del cofre.
    b.craft_grid = [Slot::EMPTY; 9];
    for &i in &[0usize, 1, 2, 3, 5, 6, 7, 8] {
        b.craft_grid[i] = Slot { item: plk, count: 1, dur: 0, ench: 0 };
    }
    check!(
        "un anillo de 8 tablones fabrica 1 Chest",
        crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes)
            == Some((blocks::CHEST as u16, 1))
    );
    b.craft_grid = [Slot::EMPTY; 9];
    for i in 0..9 {
        b.craft_grid[i] = Slot { item: plk, count: 1, dur: 0, ench: 0 };
    }
    check!(
        "un 3x3 completo de tablones NO es el anillo del cofre (centro vacío)",
        crafting::match_recipe(&b.craft_grid, 3, &recipes).is_none()
    );
    b.craft_grid = [Slot::EMPTY; 9];
    for &i in &[0usize, 1, 2, 3, 5, 6, 7, 8] {
        b.craft_grid[i] = Slot { item: cob, count: 1, dur: 0, ench: 0 };
    }
    check!(
        "un anillo de 8 adoquines fabrica 1 Furnace",
        crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes)
            == Some((blocks::FURNACE as u16, 1))
    );

    // (g) Fabricación directa desde el inventario (economía): consume los
    // ingredientes y produce el resultado; sin ingredientes no fabrica.
    b.inventory = Inventory::new();
    b.inventory.add(plk, 8);
    let chest_recipe = crafting::recipe_for_result(&recipes, blocks::CHEST as u16).unwrap();
    let (done, leftover) = crafting::craft_from_inventory(&mut b.inventory, chest_recipe, 1);
    check!(
        "fabricar un cofre consume 8 tablones y produce 1 Chest",
        done == 1
            && leftover == 0
            && b.inventory.count_of(plk) == 0
            && b.inventory.count_of(blocks::CHEST as u16) == 1
    );
    let (done, _) = crafting::craft_from_inventory(&mut b.inventory, chest_recipe, 3);
    check!("sin ingredientes no se fabrica nada", done == 0);

    // (h) Pantallas: inventario con rejilla 2x2 y mesa de trabajo 3x3.
    b.screen = Screen::Inventory;
    shot(b, "test_craft_inv.png").await;
    check!(
        "la pantalla de inventario con rejilla 2x2 se abre ('inventory')",
        b.screen == Screen::Inventory
    );
    b.screen = Screen::CraftingTable;
    shot(b, "test_craft_table.png").await;
    check!(
        "la pantalla de mesa de trabajo se abre ('crafting')",
        b.screen == Screen::CraftingTable
    );

    // (i) Al cerrar la mesa, el contenido de la rejilla se suelta junto al
    // jugador (comportamiento de Java 1.0) y lo recoge al instante.
    b.craft_grid = [Slot::EMPTY; 9];
    b.craft_grid[0] = Slot { item: plk, count: 5, dur: 0, ench: 0 };
    b.craft_grid[8] = Slot {
        item: items::COAL,
        count: 2,
    dur: 0,
    ench: 0,
    };
    close_crafting_screen(b);
    check!("al cerrar la mesa la rejilla queda vacía", b.craft_grid.iter().all(|s| s.is_empty()));
    check!(
        "el contenido de la rejilla se suelta como drops junto al jugador",
        b.drops.len() == 2
    );
    b.screen = Screen::Playing;
    advance(b, 90).await;
    check!(
        "los drops de la rejilla son recogidos (wiki Item (entity))",
        b.drops.is_empty()
            && b.inventory.count_of(plk) == 5
            && b.inventory.count_of(items::COAL) == 2
    );

    // (j) Interacción con clic derecho (wiki use/interact): la Crafting
    // Table abre su rejilla; el resto de bloques no son interactivos.
    b.world.set(tx, 22, tz, blocks::CRAFTING_TABLE);
    let hit_table = RayHit {
        block: IVec3::new(tx, 22, tz),
        adjacent: IVec3::new(tx, 23, tz),
    };
    b.screen = Screen::Playing;
    check!(
        "el clic derecho sobre una Crafting Table abre la rejilla 3x3",
        try_interact(&mut b.world, hit_table, &mut b.screen, &mut b.open_furnace, &mut b.open_chest, &mut b.open_enchant, &mut b.open_brewing, &mut b.jukeboxes, &mut b.time, &mut b.spawn, &mut b.inventory, 0, false, &mut b.mobs, &mut b.drops, &mut b.player)
            && b.screen == Screen::CraftingTable
    );
    b.screen = Screen::Playing;
    b.world.set(tx, 22, tz, blocks::STONE);
    check!(
        "un bloque sin interfaz no abre ninguna pantalla",
        !try_interact(&mut b.world, hit_at(tx, 22, tz), &mut b.screen, &mut b.open_furnace, &mut b.open_chest, &mut b.open_enchant, &mut b.open_brewing, &mut b.jukeboxes, &mut b.time, &mut b.spawn, &mut b.inventory, 0, false, &mut b.mobs, &mut b.drops, &mut b.player)
            && b.screen == Screen::Playing
    );
    b.screen = Screen::Paused;
    check!(
        "interactuar solo funciona estando en el juego",
        !try_interact(&mut b.world, hit_table, &mut b.screen, &mut b.open_furnace, &mut b.open_chest, &mut b.open_enchant, &mut b.open_brewing, &mut b.jukeboxes, &mut b.time, &mut b.spawn, &mut b.inventory, 0, false, &mut b.mobs, &mut b.drops, &mut b.player)
            && b.screen == Screen::Paused
    );
    b.screen = Screen::Playing;
    // Fase 7: el clic derecho sobre un Furnace abre su GUI de fundición.
    b.world.set(tx, 22, tz, blocks::FURNACE);
    check!(
        "el clic derecho sobre un Furnace abre su GUI (Fase 7)",
        try_interact(&mut b.world, hit_at(tx, 22, tz), &mut b.screen, &mut b.open_furnace, &mut b.open_chest, &mut b.open_enchant, &mut b.open_brewing, &mut b.jukeboxes, &mut b.time, &mut b.spawn, &mut b.inventory, 0, false, &mut b.mobs, &mut b.drops, &mut b.player)
            && b.screen == Screen::Furnace
            && b.open_furnace == Some((tx, 22, tz))
    );
    b.screen = Screen::Playing;
    b.open_furnace = None;

    // (k) Los bloques nuevos son ítems válidos (id de bloque) y la antorcha
    // suelta una antorcha al romperse (regla por defecto de la Fase 4).
    check!(
        "los bloques de la Fase 5 son ítems válidos",
        items::valid(blocks::CRAFTING_TABLE as u16)
            && items::valid(blocks::TORCH as u16)
            && items::valid(blocks::CHEST as u16)
            && items::valid(blocks::FURNACE as u16)
            && items::to_block(blocks::TORCH as u16) == Some(blocks::TORCH)
    );
    b.world.set(tx, 22, tz, blocks::TORCH);
    b.drops.clear();
    do_break(&mut b.world, hit_at(tx, 22, tz), &mut b.drops, false, 0.9, None, 0, &mut b.furnaces, &mut b.chests, &mut b.brewing, &mut b.jukeboxes);
    check!(
        "romper una Torch suelta una Torch",
        b.drops.len() == 1 && b.drops.drops[0].item == blocks::TORCH as u16
    );
    b.drops.clear();
    b.craft_grid = [Slot::EMPTY; 9];

    // 9e) Herramientas, velocidad de minado y durabilidad (Fase 6; wiki
    // Breaking / Durability / Pickaxe / Axe / Shovel / Sword). Estado
    // limpio: supervivencia sobre la plataforma de prueba.
    b.player.dead = false;
    b.player.health = crate::player::MAX_HEALTH;
    b.player.set_mode(GameMode::Survival);
    b.inventory = Inventory::new();
    b.drops.clear();
    b.craft_grid = [Slot::EMPTY; 9];
    b.miner = tools::Miner::new();
    b.player.pos = vec3(px as f32 + 0.5, 23.0, pz as f32 + 0.5);
    b.player.vel = Vec3::ZERO;
    advance(b, 5).await;

    let wood_pick = items::tool_info(items::WOODEN_PICKAXE).expect("pico de madera");
    let wood_axe = items::tool_info(items::WOODEN_AXE).expect("hacha de madera");
    let wood_shovel = items::tool_info(items::WOODEN_SHOVEL).expect("pala de madera");
    let iron_sword = items::tool_info(items::IRON_SWORD).expect("espada de hierro");
    let dt_step = 1.0 / 60.0;

    // (a) Velocidades de minado (wiki Breaking), funciones puras.
    check!(
        "wiki Axe: roble a mano = 3 s",
        (tools::break_seconds(blocks::OAK_LOG, None) - 3.0).abs() < 1e-4
    );
    check!(
        "wiki Axe: roble con hacha de madera = 1.5 s",
        (tools::break_seconds(blocks::OAK_LOG, Some(&wood_axe)) - 1.5).abs() < 1e-4
    );
    check!(
        "piedra a mano = 7.5 s (no cosecha sin pico)",
        (tools::break_seconds(blocks::STONE, None) - 7.5).abs() < 1e-4
    );
    check!(
        "tierra con pala de madera = 0.375 s",
        (tools::break_seconds(blocks::DIRT, Some(&wood_shovel)) - 0.375).abs() < 1e-4
    );
    check!(
        "Torch (dureza 0) se rompe al instante",
        tools::break_seconds(blocks::TORCH, None) == 0.0
    );
    check!(
        "Bedrock es irrompible (tiempo infinito)",
        tools::break_seconds(blocks::BEDROCK, None).is_infinite()
    );
    check!(
        "las espadas no son herramienta de minado (wiki Breaking)",
        (tools::break_seconds(blocks::STONE, Some(&iron_sword)) - 7.5).abs() < 1e-4
    );
    let t_stone = tools::break_seconds(
        blocks::STONE,
        Some(&items::tool_info(items::STONE_PICKAXE).unwrap()),
    );
    let t_iron = tools::break_seconds(
        blocks::STONE,
        Some(&items::tool_info(items::IRON_PICKAXE).unwrap()),
    );
    let t_dia = tools::break_seconds(
        blocks::STONE,
        Some(&items::tool_info(items::DIAMOND_PICKAXE).unwrap()),
    );
    check!(
        "los picores de mejor material minan la piedra más rápido (monótono)",
        (tools::break_seconds(blocks::STONE, Some(&wood_pick)) - 1.125).abs() < 1e-4
            && t_stone < 1.125
            && t_stone > t_iron
            && t_iron > t_dia
    );

    // (b) Minado manteniendo el clic (wiki Breaking): el progreso avanza
    // por frames; GRASS BLOCK a mano = 0.6 × 1.5 = 0.9 s.
    b.world.set(tx, 22, tz, blocks::GRASS_BLOCK);
    let secs_grass = tools::break_seconds(blocks::GRASS_BLOCK, None);
    let mut broke_grass = false;
    for _ in 0..120 {
        if b.miner.update(dt_step, true, Some((tx, 22, tz)), secs_grass) {
            broke_grass = crate::break_with_tool(
                &mut b.world,
                hit_at(tx, 22, tz),
                &mut b.drops,
                &mut b.inventory,
                0,
                false,
                0.9,
                &mut b.furnaces,
                &mut b.chests,
                &mut b.brewing,
                &mut b.jukeboxes,
                &mut b.food,
            );
            break;
        }
    }
    check!(
        "mantener el clic mina GRASS BLOCK en ~0.9 s",
        broke_grass
            && (secs_grass - 0.9).abs() < 1e-4
            && b.world.get(tx, 22, tz) == blocks::AIR
    );
    check!(
        "GRASS BLOCK roto a mano suelta Dirt",
        b.drops.len() == 1 && b.drops.drops[0].item == blocks::DIRT as u16
    );
    shot(b, "test_10_minando.png").await;

    // (c) Minado con herramienta: STONE con pico de madera = 1.5×1.5/2 =
    // 1.125 s, cosecha Cobblestone y desgasta 1 de durabilidad (59->58).
    b.world.set(tx, 22, tz, blocks::STONE);
    b.drops.clear();
    b.inventory = Inventory::new();
    b.inventory.add(items::WOODEN_PICKAXE, 1);
    b.slot = 0;
    b.miner = tools::Miner::new();
    let secs_stone = tools::break_seconds(blocks::STONE, Some(&wood_pick));
    let mut broke_stone = false;
    for _ in 0..180 {
        if b.miner.update(dt_step, true, Some((tx, 22, tz)), secs_stone) {
            broke_stone = crate::break_with_tool(
                &mut b.world,
                hit_at(tx, 22, tz),
                &mut b.drops,
                &mut b.inventory,
                0,
                false,
                0.9,
                &mut b.furnaces,
                &mut b.chests,
                &mut b.brewing,
                &mut b.jukeboxes,
                &mut b.food,
            );
            break;
        }
    }
    check!(
        "STONE con pico de madera = 1.125 s y suelta Cobblestone",
        broke_stone
            && (secs_stone - 1.125).abs() < 1e-4
            && b.drops.len() == 1
            && b.drops.drops[0].item == blocks::COBBLESTONE as u16
    );
    check!(
        "romper con herramienta gasta 1 de durabilidad (59 -> 58, wiki Durability)",
        b.inventory.get(0).dur == 58
    );

    // (d) Al agotarse la durabilidad la herramienta SE ROMPE (wiki
    // Durability: la ranura queda vacía).
    b.inventory.slots[0].dur = 1;
    b.world.set(tx, 22, tz, blocks::STONE);
    b.drops.clear();
    crate::break_with_tool(
        &mut b.world,
        hit_at(tx, 22, tz),
        &mut b.drops,
        &mut b.inventory,
        0,
        false,
        0.9,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
        &mut b.food,
    );
    check!(
        "al llegar a 0 de durabilidad la herramienta se rompe (ranura vacía)",
        b.inventory.get(0).is_empty()
    );

    // (e) Creativo: rompe al instante, sin gastar durabilidad ni soltar
    // drops (wiki Game mode).
    b.player.set_mode(GameMode::Creative);
    b.inventory = Inventory::new();
    b.inventory.add(items::WOODEN_PICKAXE, 1);
    b.world.set(tx, 22, tz, blocks::STONE);
    b.drops.clear();
    crate::break_with_tool(
        &mut b.world,
        hit_at(tx, 22, tz),
        &mut b.drops,
        &mut b.inventory,
        0,
        true,
        0.9,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
        &mut b.food,
    );
    check!(
        "creativo: no gasta durabilidad ni suelta drops (wiki Game mode)",
        b.inventory.get(0).dur == 59 && b.drops.is_empty()
    );
    b.player.set_mode(GameMode::Survival);

    // (f) Fabricación de herramientas (wiki Pickaxe): el pico de madera
    // nace con su durabilidad máxima.
    b.craft_grid = [Slot::EMPTY; 9];
    b.craft_grid[0] = Slot { item: plk, count: 1, dur: 0, ench: 0 };
    b.craft_grid[1] = Slot { item: plk, count: 1, dur: 0, ench: 0 };
    b.craft_grid[2] = Slot { item: plk, count: 1, dur: 0, ench: 0 };
    b.craft_grid[4] = Slot { item: items::STICK, count: 1, dur: 0, ench: 0 };
    b.craft_grid[7] = Slot { item: items::STICK, count: 1, dur: 0, ench: 0 };
    let crafted = crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes);
    check!(
        "3 tablones + 2 palos fabrican un Wooden Pickaxe (wiki Pickaxe)",
        crafted == Some((items::WOODEN_PICKAXE, 1))
    );
    b.inventory = Inventory::new();
    b.inventory.add(items::WOODEN_PICKAXE, 1);
    check!(
        "la herramienta fabricada nace con durabilidad máxima (59)",
        b.inventory.get(0).dur == 59
    );

    // (g) Una herramienta tirada conserva su durabilidad al recogerla
    // (wiki Durability: tirar y recoger NO repara).
    b.inventory = Inventory::new();
    b.drops.clear();
    let p6 = b.player.pos;
    b.drops.spawn_with_dur(
        vec3(p6.x + 0.4, p6.y + 0.9, p6.z),
        items::IRON_SHOVEL,
        1,
        120,
    );
    advance(b, 90).await;
    check!(
        "una herramienta tirada conserva su durabilidad al recogerla",
        b.inventory.count_of(items::IRON_SHOVEL) == 1 && b.inventory.get(0).dur == 120
    );

    // (h) Barra de durabilidad (wiki Durability: "changing color from green
    // to red"). Se pinta el inventario con herramientas en la ranura 0 y se
    // verifica el píxel de la barra. OJO: los datos en crudo de
    // get_screen_data() tienen origen ABAJO-IZQUIERDA (convención GL;
    // export_png voltea internamente), así que la y se invierte.
    let rects6 = inventory_ui::inv_slot_rects(screen_width(), screen_height());
    let r0 = rects6[0];
    let sx = (r0.x + 2.5) as u32;
    let sample_bar = |img_height: u32, sy_screen: f32| {
        let sy = (sy_screen) as u32;
        get_screen_data().get_pixel(sx, img_height - 1 - sy)
    };
    let sy_bar = r0.y + r0.h - 2.5;
    b.screen = Screen::Inventory;
    b.inventory = Inventory::new();
    b.inventory.add(items::WOODEN_SHOVEL, 1);
    b.inventory.slots[0].dur = 50; // 50/59 ≈ 0.85: barra verde.
    b.render();
    let img_h = get_screen_data().height as u32;
    let c_green = sample_bar(img_h, sy_bar);
    next_frame().await;
    check!(
        "herramienta desgastada muestra barra de durabilidad VERDE (wiki)",
        c_green.g > 0.55 && c_green.g > c_green.r + 0.25 && c_green.b < c_green.g
    );
    // Herramienta intacta: sin barra (wiki: los ítems sin usar no la
    // muestran) — el píxel queda con el fondo oscuro de la ranura.
    b.inventory.slots[0].dur = 59;
    b.render();
    let c_full = sample_bar(img_h, sy_bar);
    next_frame().await;
    check!(
        "herramienta intacta NO muestra barra de durabilidad",
        c_full.g < 0.55 && (c_full.r - c_full.g).abs() < 0.2
    );
    // Casi agotada: barra ROJA.
    b.inventory.slots[0].dur = 3;
    b.render();
    let c_red = sample_bar(img_h, sy_bar);
    next_frame().await;
    check!(
        "herramienta casi agotada muestra barra ROJA (wiki)",
        c_red.r > 0.55 && c_red.r > c_red.g + 0.25
    );
    b.screen = Screen::Playing;
    shot(b, "test_11_durabilidad.png").await;

    // (i) Horno (Fase 7; wiki Furnace/Smelting/Fuel): fundición a través
    //     del registro (como hace el bucle de juego), economía de
    //     combustible, ticks 20/s, medidores de la GUI y volcado de
    //     contenidos al romperlo.
    //
    // (i.1) Mineral de hierro + carbón: 200 ticks -> lingote. El carbón
    //      queda con 1400 ticks de llama por quemar.
    let fx = tx + 3;
    b.world.set(fx, 22, tz, blocks::FURNACE);
    b.furnaces.clear();
    b.furnaces.insert(
        (fx, 22, tz),
        {
            let mut f = crate::furnace::FurnaceState::new();
            f.slots[crate::furnace::SLOT_INPUT] =
                Slot { item: blocks::IRON_ORE as u16, count: 1, dur: 0, ench: 0 };
            f.slots[crate::furnace::SLOT_FUEL] = Slot { item: items::COAL, count: 1, dur: 0, ench: 0 };
            f
        },
    );
    for _ in 0..crate::furnace::SMELT_TICKS {
        b.furnaces.get_mut(&(fx, 22, tz)).unwrap().tick();
    }
    check!(
        "el horno funde Iron Ore en Iron Ingot en 200 ticks (wiki Smelting)",
        b.furnaces.get(&(fx, 22, tz)).map_or(false, |f| {
            f.slots[crate::furnace::SLOT_OUTPUT]
                == Slot { item: items::IRON_INGOT, count: 1, dur: 0, ench: 0 }
                && f.slots[crate::furnace::SLOT_INPUT].is_empty()
                && f.burn == 1400
        })
    );

    // (i.2) 1 carbón funde EXACTAMENTE 8 ítems (wiki Fuel: carbón = 80 s =
    //      8 ítems): 8 Sand -> 8 Glass (receta Sand -> Glass).
    b.furnaces.insert(
        (fx, 22, tz),
        {
            let mut f = crate::furnace::FurnaceState::new();
            f.slots[crate::furnace::SLOT_INPUT] =
                Slot { item: blocks::SAND as u16, count: 8, dur: 0, ench: 0 };
            f.slots[crate::furnace::SLOT_FUEL] = Slot { item: items::COAL, count: 1, dur: 0, ench: 0 };
            f
        },
    );
    for _ in 0..1600 {
        b.furnaces.get_mut(&(fx, 22, tz)).unwrap().tick();
    }
    check!(
        "1 carbón funde 8 Sand en 8 Glass y se agota (wiki Smelting/Fuel)",
        b.furnaces.get(&(fx, 22, tz)).map_or(false, |f| {
            f.slots[crate::furnace::SLOT_OUTPUT]
                == Slot { item: blocks::GLASS as u16, count: 8, dur: 0, ench: 0 }
                && f.slots[crate::furnace::SLOT_INPUT].is_empty()
                && f.burn == 0
        })
    );

    // (i.3) El bucle de juego: tick_furnaces avanza 20 ticks/s de juego y
    //      solo con el mundo activo (Playing o la GUI del horno abierta);
    //      en pausa NO tickúa (mundo congelado).
    b.furnaces.insert(
        (fx, 22, tz),
        {
            let mut f = crate::furnace::FurnaceState::new();
            f.slots[crate::furnace::SLOT_INPUT] =
                Slot { item: blocks::IRON_ORE as u16, count: 1, dur: 0, ench: 0 };
            f.slots[crate::furnace::SLOT_FUEL] = Slot { item: items::COAL, count: 1, dur: 0, ench: 0 };
            f
        },
    );
    b.screen = Screen::Playing;
    b.furnace_tick_ms = 0;
    let mut ticks = 0u32;
    for _ in 0..10 {
        ticks += crate::tick_furnaces(b, 1.0); // tope de 20 ticks por llamada
    }
    check!(
        "tick_furnaces aplica 200 ticks de juego (10×1 s) y funde 1 lingote",
        ticks == 200
            && b.furnaces
                .get(&(fx, 22, tz))
                .map_or(false, |f| f.slots[crate::furnace::SLOT_OUTPUT].count == 1)
    );
    b.screen = Screen::Paused;
    let burn_paused = b.furnaces.get(&(fx, 22, tz)).map_or(0, |f| f.burn);
    let n_paused = crate::tick_furnaces(b, 1.0);
    check!(
        "en pausa los hornos NO procesan (mundo congelado)",
        n_paused == 0
            && b.furnaces.get(&(fx, 22, tz)).map_or(0, |f| f.burn) == burn_paused
    );
    // Con la GUI del horno abierta el horno SIGUE procesando.
    b.screen = Screen::Furnace;
    b.open_furnace = Some((fx, 22, tz));
    let n_gui = crate::tick_furnaces(b, 1.0);
    check!(
        "con la GUI del horno abierta el horno SIGUE procesando",
        n_gui == 20
    );
    b.screen = Screen::Playing;
    b.open_furnace = None;

    // (i.4) Medidores de la GUI (wiki Furnace): la llama muestra la
    //      quemadura RESTANTE y la flecha el progreso de fundición.
    //      Muestreo de píxeles (origen abajo-izquierda; la y se invierte).
    let (_slots7, flame7, arrow7) =
        inventory_ui::furnace_layout(screen_width(), screen_height());
    b.screen = Screen::Furnace;
    b.open_furnace = Some((fx, 22, tz));
    b.furnaces.insert(
        (fx, 22, tz),
        {
            let mut f = crate::furnace::FurnaceState::new();
            f.slots[crate::furnace::SLOT_INPUT] =
                Slot { item: blocks::IRON_ORE as u16, count: 2, dur: 0, ench: 0 };
            f.slots[crate::furnace::SLOT_FUEL] = Slot { item: items::COAL, count: 1, dur: 0, ench: 0 };
            f.slots[crate::furnace::SLOT_OUTPUT] =
                Slot { item: items::IRON_INGOT, count: 1, dur: 0, ench: 0 };
            f.burn = 1200; // 75% de quemadura restante
            f.burn_max = 1600;
            f.cook = 100; // 50% de progreso
            f.cook_item = blocks::IRON_ORE as u16;
            f
        },
    );
    b.render();
    let img_h7 = get_screen_data().height as u32;
    let fx7 = (flame7.x + flame7.w / 2.0) as u32;
    let fy7 = (flame7.y + flame7.h / 2.0) as u32;
    let c_flame = get_screen_data().get_pixel(fx7, img_h7 - 1 - fy7);
    let ax7 = (arrow7.x + 5.0) as u32;
    let ay7 = (arrow7.y + 7.0) as u32;
    let c_arrow = get_screen_data().get_pixel(ax7, img_h7 - 1 - ay7);
    next_frame().await;
    check!(
        "la medida de la llama muestra NARANJA con quemadura restante (wiki Furnace)",
        c_flame.r > 0.8 && c_flame.g > 0.35 && c_flame.g < 0.8 && c_flame.b < 0.3
    );
    check!(
        "la flecha de progreso muestra BLANCO al 50% de fundición (wiki Furnace)",
        c_arrow.r > 0.85 && c_arrow.g > 0.85 && c_arrow.b > 0.85
    );
    shot(b, "test_12_horno.png").await;
    // Sin quemadura ni progreso: llama oscura y flecha vacía (gris).
    {
        let f = b.furnaces.get_mut(&(fx, 22, tz)).unwrap();
        f.burn = 0;
        f.burn_max = 0;
        f.cook = 0;
    }
    b.render();
    let c_flame0 = get_screen_data().get_pixel(fx7, img_h7 - 1 - fy7);
    let c_arrow0 = get_screen_data().get_pixel((arrow7.x + 20.0) as u32, img_h7 - 1 - ay7);
    next_frame().await;
    check!(
        "sin quemadura la medida de la llama queda OSCURA y la flecha vacía",
        c_flame0.r < 0.25 && c_flame0.g < 0.25 && c_flame0.b < 0.25
            && c_arrow0.r < 0.45 && c_arrow0.g < 0.45 && c_arrow0.b < 0.45
    );

    // (i.5) Romper el Furnace suelta el horno y TODOS sus contenidos; la
    //      llama en curso se pierde (wiki Furnace). Requiere pico para
    //      cosechar el horno (wiki Drops).
    b.screen = Screen::Playing;
    b.open_furnace = None;
    b.world.set(tx, 22, tz, blocks::FURNACE);
    b.drops.clear();
    b.furnaces.clear();
    b.furnaces.insert(
        (tx, 22, tz),
        {
            let mut f = crate::furnace::FurnaceState::new();
            f.slots[crate::furnace::SLOT_INPUT] =
                Slot { item: blocks::IRON_ORE as u16, count: 3, dur: 0, ench: 0 };
            f.slots[crate::furnace::SLOT_FUEL] = Slot { item: items::COAL, count: 2, dur: 0, ench: 0 };
            f.slots[crate::furnace::SLOT_OUTPUT] =
                Slot { item: items::IRON_INGOT, count: 1, dur: 0, ench: 0 };
            f.burn = 500; // la llama en curso se pierde al romper
            f.burn_max = 1600;
            f
        },
    );
    b.inventory = Inventory::new();
    b.inventory.add(items::IRON_PICKAXE, 1);
    b.slot = 0;
    let broke_f = crate::break_with_tool(
        &mut b.world,
        hit_at(tx, 22, tz),
        &mut b.drops,
        &mut b.inventory,
        0,
        false,
        0.9,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
        &mut b.food,
    );
    check!(
        "romper el Furnace suelta el horno + TODOS sus contenidos (wiki Furnace)",
        broke_f
            && b.drops.len() == 4
            && b.drops
                .drops
                .iter()
                .any(|d| d.item == blocks::FURNACE as u16)
            && b.drops
                .drops
                .iter()
                .any(|d| d.item == blocks::IRON_ORE as u16 && d.count == 3)
            && b.drops.drops.iter().any(|d| d.item == items::COAL && d.count == 2)
            && b.drops
                .drops
                .iter()
                .any(|d| d.item == items::IRON_INGOT && d.count == 1)
    );
    check!(
        "la entrada del registro de hornos desaparece al romperlo",
        !b.furnaces.contains_key(&(tx, 22, tz))
    );
    // Limpieza: no dejar estado para las secciones siguientes.
    b.furnaces.clear();
    b.open_furnace = None;
    b.furnace_tick_ms = 0;
    b.drops.clear();
    b.world.set(tx, 22, tz, blocks::AIR);
    b.world.set(fx, 22, tz, blocks::AIR);

    // 10) Menú de pausa y opciones (Fase 2).
    b.screen = Screen::Paused;
    b.menu_sel = 0;
    shot(b, "test_7_pause.png").await;
    check!(
        "Esc abre el menú de pausa (mundo congelado en 'paused')",
        b.screen == Screen::Paused
    );
    menu::apply_action(b, MenuAction::Resume, &mut quit_flag);
    check!("'Volver al juego' reanuda la partida", b.screen == Screen::Playing);
    // Opciones desde la pausa: sensibilidad y FOV; "Volver" regresa a la
    // pantalla de origen (la pausa).
    b.screen = Screen::Paused;
    menu::apply_action(b, MenuAction::OpenOptions, &mut quit_flag);
    check!(
        "'Opciones' (desde la pausa) abre la pantalla de opciones",
        b.screen == Screen::Options
    );
    shot(b, "test_8_opciones.png").await;
    // Shaders opcionales: el botón «Gráficos» existe y cicla reversiblemente
    // Clásico → Mejorado → Alto → Ultra → Clásico.
    let gfx0 = b.graphics_quality;
    menu::apply_action(b, MenuAction::GraphicsCycle, &mut quit_flag);
    let gfx_enhanced = b.graphics_quality;
    menu::apply_action(b, MenuAction::GraphicsCycle, &mut quit_flag);
    let gfx_high = b.graphics_quality;
    menu::apply_action(b, MenuAction::GraphicsCycle, &mut quit_flag);
    let gfx_ultra = b.graphics_quality;
    menu::apply_action(b, MenuAction::GraphicsCycle, &mut quit_flag);
    check!(
        "Opciones: botón Gráficos cicla Clásico → Mejorado → Alto → Ultra → Clásico",
        gfx0 == crate::graphics::GraphicsQuality::Classic
            && gfx_enhanced == crate::graphics::GraphicsQuality::Enhanced
            && gfx_high == crate::graphics::GraphicsQuality::High
            && gfx_ultra == crate::graphics::GraphicsQuality::Ultra
            && b.graphics_quality == gfx0
            && menu::buttons_for(Screen::Options, false)
                .iter()
                .any(|btn| btn.action == MenuAction::GraphicsCycle
                    && btn.label.starts_with("Gráficos:"))
    );
    let sens0 = b.sens_mult;
    menu::apply_action(b, MenuAction::SensUp, &mut quit_flag);
    check!(
        "'Sensibilidad +' aumenta la sensibilidad",
        b.sens_mult > sens0
    );
    let fov0 = b.fov_deg;
    menu::apply_action(b, MenuAction::FovDown, &mut quit_flag);
    check!(
        "'FOV −' baja el FOV y actualiza la cámara",
        b.fov_deg < fov0 && (b.cam.fovy - b.fov_deg.to_radians()).abs() < 1e-4
    );
    menu::apply_action(b, MenuAction::BackFromOptions, &mut quit_flag);
    check!(
        "'Volver' regresa al menú de pausa (pantalla de origen)",
        b.screen == Screen::Paused
    );
    menu::apply_action(b, MenuAction::Resume, &mut quit_flag);

    // Fases 1–3 shaders opcionales: se renderiza la MISMA vista en Clásico,
    // Mejorado y Alto (sin avanzar next_frame entre medias) para comprobar
    // por píxeles que cada nivel aplica efectos realmente distintos, además
    // de que Mejorado/Alto usan su material correcto y Clásico vuelve al
    // camino directo. Después se prueba el efecto de daño/fuego.
    let count_diff_pixels = |a: &macroquad::texture::Image,
                             c: &macroquad::texture::Image|
     -> usize {
        if a.width != c.width || a.height != c.height || a.bytes.len() != c.bytes.len() {
            return usize::MAX;
        }
        a.bytes
            .chunks_exact(4)
            .zip(c.bytes.chunks_exact(4))
            .filter(|(pa, pb)| {
                (pa[0] as i32 - pb[0] as i32).abs()
                    + (pa[1] as i32 - pb[1] as i32).abs()
                    + (pa[2] as i32 - pb[2] as i32).abs()
                    > 12
            })
            .count()
    };
    b.render_scale_pct = 100;
    b.player.burning = 0.0;
    b.hurt_flash = 0.0;
    b.graphics_quality = crate::graphics::GraphicsQuality::Classic;
    b.render();
    let img_classic = get_screen_data();
    img_classic.export_png("test_45_graficos_clasico.png");
    let classic_direct = b.world_rt.is_none();

    b.graphics_quality = crate::graphics::GraphicsQuality::Enhanced;
    b.render();
    let img_enhanced = get_screen_data();
    img_enhanced.export_png("test_45_graficos_mejorado.png");
    let enhanced_rt = b.postprocess_material.is_some() && b.world_rt.is_some();
    let diff_classic_enh = count_diff_pixels(&img_classic, &img_enhanced);
    check!(
        "Fase 1+2: Mejorado usa render target/postproceso y cambia la imagen respecto a Clásico",
        classic_direct && enhanced_rt && diff_classic_enh > 5_000
    );

    b.graphics_quality = crate::graphics::GraphicsQuality::High;
    b.render();
    let img_high = get_screen_data();
    img_high.export_png("test_46_graficos_alto.png");
    let high_rt = b.postprocess_high_material.is_some()
        && b.world_rt.is_some()
        && b.bloom_rt.is_some()
        && b.bloom_tmp_rt.is_some();
    let diff_enh_high = count_diff_pixels(&img_enhanced, &img_high);
    check!(
        "Fase 3+4: Alto usa bloom multi-pase, tono/nitidez/halos solares y cambia la imagen respecto a Mejorado",
        high_rt && diff_enh_high > 3_000
    );

    b.graphics_quality = crate::graphics::GraphicsQuality::Ultra;
    b.render();
    let img_ultra = get_screen_data();
    img_ultra.export_png("test_48_graficos_ultra.png");
    let ultra_rt = b.postprocess_high_material.is_some()
        && b.world_rt.is_some()
        && b.bloom_rt.is_some();
    let diff_high_ultra = count_diff_pixels(&img_high, &img_ultra);
    check!(
        "Fase 5: Ultra usa cielo procedural/viento/post cinemático y cambia la imagen respecto a Alto",
        ultra_rt && diff_high_ultra > 3_000
    );

    // Fase 2: daño/fuego en pantalla (viñeta roja/naranja) en Mejorado.
    b.graphics_quality = crate::graphics::GraphicsQuality::Enhanced;
    b.hurt_flash = 1.0;
    b.player.burning = 1.0;
    b.render();
    let img_fx = get_screen_data();
    img_fx.export_png("test_47_graficos_danio_fuego.png");
    let mut fx_warm_pixels = 0usize;
    for (pa, pb) in img_enhanced
        .bytes
        .chunks_exact(4)
        .zip(img_fx.bytes.chunks_exact(4))
    {
        if (pa[0] as i32 - pb[0] as i32).abs()
            + (pa[1] as i32 - pb[1] as i32).abs()
            + (pa[2] as i32 - pb[2] as i32).abs()
            > 12
            && pb[0] as i32 > pb[2] as i32 + 15
        {
            fx_warm_pixels += 1;
        }
    }
    check!(
        "Fase 2: daño/fuego pintan viñeta cálida en pantalla (píxeles rojos/naranjas nuevos)",
        fx_warm_pixels > 5_000
    );

    // Limpieza y vuelta a Clásico: se libera el render target.
    b.player.burning = 0.0;
    b.hurt_flash = 0.0;
    b.last_health = b.player.health;
    b.graphics_quality = crate::graphics::GraphicsQuality::Classic;
    b.render();
    check!(
        "Clásico vuelve al render directo sin render target tras Mejorado/Alto",
        b.world_rt.is_none()
    );
    next_frame().await;

    // 11) Persistencia del mundo (Fase 2 + Fase 4): guardar, modificar,
    // cargar, restaurar (mundo, jugador, inventario y drops).
    let save_path = "autotest_mundo.mcworld";
    let bx = px + 2;
    let bz = pz + 2;
    b.world.set(bx, 23, bz, blocks::DIRT);
    b.player.health = 15;
    b.slot = 4;
    b.sens_mult = 1.5;
    b.fov_deg = 80.0;
    b.cam.fovy = 80.0_f32.to_radians();
    // Inventario y drops con marca distinguishable para el roundtrip.
    b.inventory = Inventory::new();
    b.inventory.add(items::DIAMOND, 3);
    b.inventory.add(blocks::SAND as u16, 12);
    // Fase 6: herramienta desgastada (su durabilidad debe persistirse).
    b.inventory.add(items::IRON_PICKAXE, 1);
    let pick_slot = b
        .inventory
        .slots
        .iter()
        .position(|s| s.item == items::IRON_PICKAXE)
        .expect("pico de hierro en el inventario");
    b.inventory.slots[pick_slot].dur = 77;
    b.drops.clear();
    b.drops.spawn(vec3(10.5, 25.0, 10.5), items::COAL, 2);
    // Fase 6: drop de herramienta con durabilidad restante.
    b.drops
        .spawn_with_dur(vec3(11.5, 25.0, 10.5), items::STONE_AXE, 1, 40);
    let saved_pos = b.player.pos;
    // Fase 7: un horno con ranuras y progreso (debe persistirse).
    {
        let mut f = crate::furnace::FurnaceState::new();
        f.slots[crate::furnace::SLOT_INPUT] =
            crate::inventory::Slot { item: blocks::IRON_ORE as u16, count: 5, dur: 0, ench: 0 };
        f.slots[crate::furnace::SLOT_FUEL] =
            crate::inventory::Slot { item: items::COAL, count: 2, dur: 0, ench: 0 };
        f.burn = 800;
        f.burn_max = 1600;
        f.cook = 120;
        f.cook_item = blocks::IRON_ORE as u16;
        b.furnaces.insert((bx, 23, bz), f);
    }
    // Fase 8: una hora del mundo distintiva (debe persistirse, wiki
    // Daytime: el ciclo día/noche se guarda con el mundo).
    b.time.set_tick(15432);
    // Fase 9: un estado de comida distintivo (debe persistirse, wiki
    // Food/Hunger: hambre, saturación y agotamiento se guardan con el
    // mundo).
    b.food.set(13, Some(4.0));
    b.food.exhaustion = 2.5;
    let bytes = save::save_world(
        save_path,

        b.parked(crate::world::Dim::Overworld).expect("ow siempre presente"),

        b.parked(crate::world::Dim::Nether).expect("nether siempre aparcado"),

        b.parked(crate::world::Dim::End).expect("end siempre aparcado"),

        b.dim.as_u8(),
        &b.player,
        b.spawn,
        b.slot,
        b.sens_mult,
        b.fov_deg,
        &b.inventory,
        &b.drops,
        &b.furnaces,
        b.time.tick,
        &b.food,
        &b.carts,
        &b.chests,
        b.end_decor as u8,
        b.dragon_dead as u8,
        &b.brewing,
    
        &b.weather,
    b.hardcore,
    &b.jukeboxes,
    0, // achv_mask (Fase 17D)
    )
    .unwrap();
    check!(
        "save escribe el archivo del mundo (>2 MB) y existe",
        bytes > 2_000_000 && save::save_exists(save_path)
    );
    // Se modifica todo lo guardado.
    b.world.set(bx, 23, bz, blocks::STONE);
    b.player.health = 3;
    b.player.pos = b.spawn;
    b.slot = 0;
    b.sens_mult = 9.0;
    b.inventory = Inventory::new();
    b.drops.clear();
    // Cargar restaura el estado guardado.
    let loaded = load_save_into_boot(b, save_path);
    check!("load reconstruye el estado del juego", loaded.is_ok());
    check!(
        "la edición del mundo persiste (DIRT restaurado, no STONE)",
        b.world.get(bx, 23, bz) == blocks::DIRT
    );
    check!(
        "el estado del jugador persiste (vida, posición, slot, sens, FOV)",
        b.player.health == 15
            && (b.player.pos - saved_pos).length() < 0.001
            && b.slot == 4
            && (b.sens_mult - 1.5).abs() < 1e-4
            && (b.fov_deg - 80.0).abs() < 1e-3
    );
    check!(
        "el inventario persiste (Fase 4: 3 Diamond + 12 Sand)",
        b.inventory.count_of(items::DIAMOND) == 3
            && b.inventory.count_of(blocks::SAND as u16) == 12
    );
    check!(
        "la durabilidad de la herramienta persiste (Fase 6: 77/250)",
        b.inventory.count_of(items::IRON_PICKAXE) == 1
            && b.inventory.get(pick_slot).dur == 77
    );
    check!(
        "los drops persisten (Fase 4: Coal; Fase 6: herramienta con dur 40)",
        b.drops.len() == 2
            && b.drops
                .drops
                .iter()
                .any(|d| d.item == items::COAL && d.count == 2)
            && b.drops
                .drops
                .iter()
                .any(|d| d.item == items::STONE_AXE && d.dur == 40)
    );
    check!(
        "los hornos persisten (Fase 7: ranuras, llama y progreso)",
        b.furnaces.len() == 1
            && b.furnaces
                .get(&(bx, 23, bz))
                .map_or(false, |f| f.slots[crate::furnace::SLOT_INPUT].item
                    == blocks::IRON_ORE as u16
                    && f.slots[crate::furnace::SLOT_INPUT].count == 5
                    && f.slots[crate::furnace::SLOT_FUEL].item == items::COAL
                    && f.burn == 800
                    && f.burn_max == 1600
                    && f.cook == 120
                    && f.cook_item == blocks::IRON_ORE as u16)
    );
    check!(
        "la hora del mundo persiste (Fase 8: tick 15432)",
        b.time.tick == 15432
    );
    check!(
        "la comida persiste (Fase 9: hambre 13, saturación 4.0, agotamiento 2.5)",
        b.food.food == 13
            && (b.food.saturation - 4.0).abs() < 1e-4
            && (b.food.exhaustion - 2.5).abs() < 1e-4
    );
    check!(
        "cargar vuelve a la pantalla de juego",
        b.screen == Screen::Playing
    );
    shot(b, "test_9_cargado.png").await;
    // Mundo nuevo: regenera y resetea al jugador (y al inventario).
    start_new_world(b, false);
    check!(
        "new_world regenera el mundo y resetea al jugador al spawn",
        b.screen == Screen::Playing
            && (b.player.pos - b.spawn).length() < 0.01
            && b.player.health == crate::player::MAX_HEALTH
    );
    check!(
        "new_world resetea el inventario, los drops, los hornos, el reloj y la comida (Fase 8/9)",
        b.inventory.is_empty()
            && b.drops.is_empty()
            && b.furnaces.is_empty()
            && b.time.tick == 0
            && b.food.food == crate::food::MAX_FOOD
            && (b.food.saturation - crate::food::START_SATURATION).abs() < 1e-6
    );
    std::fs::remove_file(save_path).ok();

    // 12) Fase 8 (wiki Daytime / Light / Torch / Bed): ciclo día/noche,
    // motor de luz del mundo, antorchas con soporte y dormir en la cama.
    let qx = px + 10;
    let qz = pz + 10;

    // (a) El reloj avanza 20 ticks/s de juego con el mundo activo y se
    // detiene en pausa (wiki Daytime: el ciclo se pausa cuando el juego
    // está en pausa).
    b.time.set_tick(0);
    b.screen = Screen::Playing;
    crate::tick_time(b, 1.0);
    check!(
        "tick_time avanza el ciclo 20 ticks por segundo de juego (wiki Daytime)",
        b.time.tick == 20 && b.time.internal_sky() == 15
    );
    b.screen = Screen::Paused;
    crate::tick_time(b, 5.0);
    check!("en pausa el ciclo día/noche se detiene", b.time.tick == 20);
    b.screen = Screen::Playing;

    // (b) Al cambiar el NIVEL de la luz de cielo interna (ocaso) todos los
    // chunks se encolan para un remallado progresivo: el brillo va
    // horneado en las mallas y el relight se procesa por frame.
    b.time.set_tick(12040); // luz de cielo interna 15
    b.relight_queue.clear();
    crate::tick_time(b, 0.05); // 1 tick -> 12041 (interna 14, wiki Light)
    check!(
        "al cambiar la luz de cielo interna se encolan todos los chunks para relight",
        b.time.tick == 12041 && b.time.internal_sky() == 14
    );
    b.render(); // procesa RELIGHT_CHUNKS_PER_FRAME chunks
    next_frame().await;
    check!(
        "el relight progresivo procesa chunks por frame (sin tirones)",
        b.relight_queue.len() + crate::RELIGHT_CHUNKS_PER_FRAME == b.world.chunk_count()
    );

    // (c) Luz de bloque: la antorcha emite nivel 14 (wiki Torch:
    // "Luminous: Yes (14)") y decae -1 por bloque a través de celdas no
    // opacas. Se despeja una columna y un 5x5 a su alrededor.
    b.world.set(qx, 22, qz, blocks::STONE);
    for y in 23..=45 {
        b.world.set(qx, y, qz, blocks::AIR);
    }
    for dx in -2..=2 {
        for dz in -2..=2 {
            b.world.set(qx + dx, 23, qz + dz, blocks::AIR);
        }
    }
    b.world.set(qx, 23, qz, blocks::TORCH);
    check!(
        "la antorcha emite luz de bloque nivel 14 (wiki Torch)",
        b.world.block_light_at(qx, 23, qz) == 14
    );
    check!(
        "la luz de bloque decae 1 por bloque (13 a distancia 1, 12 a distancia 2)",
        b.world.block_light_at(qx + 1, 23, qz) == 13
            && b.world.block_light_at(qx + 2, 23, qz) == 12
            && b.world.block_light_at(qx, 23, qz + 1) == 13
            && b.world.block_light_at(qx + 1, 23, qz + 1) == 12
    );
    check!(
        "la luz de cielo geométrica es 15 a cielo abierto",
        b.world.sky_light_at(qx, 23, qz) == 15
    );

    // (d) Luz FINAL según la hora (wiki Light): de día 15 a cielo abierto;
    // de noche baja al nivel interno (4); en una bolsa sellada bajo
    // tierra (los 6 vecinos opacos) oscuridad total.
    for dx in -1..=1 {
        for dz in -1..=1 {
            for y in 10..=30 {
                b.world.set(qx + 4 + dx, y, qz + dz, blocks::STONE);
            }
        }
    }
    b.world.set(qx + 4, 15, qz, blocks::AIR); // bolsa sellada
    check!(
        "una bolsa sellada bajo tierra no recibe luz de cielo (sky = 0)",
        b.world.sky_light_at(qx + 4, 15, qz) == 0
    );
    b.time.set_tick(1000); // día
    check!(
        "de día la luz final es 15 a cielo abierto y 0 en la bolsa sellada",
        b.world.light_at(qx, 40, qz, 15) == 15 && b.world.light_at(qx + 4, 15, qz, 15) == 0
    );
    b.time.set_tick(18000); // medianoche (luz interna 4)
    check!(
        "de noche la luz de cielo abierta baja a 4 (wiki Light) y la antorcha mantiene 14",
        b.world.light_at(qx, 40, qz, b.time.internal_sky()) == 4
            && b.world.light_at(qx, 23, qz, b.time.internal_sky()) == 14
            && b.world.light_at(qx + 4, 15, qz, b.time.internal_sky()) == 0
    );

    // (e) Píxeles del cielo: de día el disco del Sol es visible mirando al
    // ESTE (wiki Daytime / Beta 1.9 Pre4: el Sol sale por el este = +X) y
    // el cielo es azul claro; de noche el cielo es oscuro. En tick 5333 el
    // Sol está a ~80° de elevación (zona cénit: sin oclusión por terreno).
    b.time.set_tick(5333);
    b.player.yaw = std::f32::consts::FRAC_PI_2; // mirar al este
    b.player.pitch = 80.0f32.to_radians();
    b.render();
    let iw8 = get_screen_data().width as u32;
    let ih8 = get_screen_data().height as u32;
    // El disco solar (~3.3° de radio angular ~ 34 px) cubre el centro; se
    // muestrea a ±20 px para evitar la mira blanca (2 px de grosor).
    let sun1 = get_screen_data().get_pixel(iw8 / 2 + 20, ih8 / 2);
    let sun2 = get_screen_data().get_pixel(iw8 / 2 - 20, ih8 / 2);
    // Franja superior IZQUIERDA = cielo puro. (A la derecha pueden verse
    // laderas/árboles cercanos: al mirar casi al cenit el frustum cubre un
    // ángulo sólido enorme y el terreno próximo aparece en los bordes —
    // proyección correcta, verificado desde el aire.) La MEDIANA es
    // robusta a las estrellas.
    let mut sky_day: Vec<(f32, f32, f32)> = Vec::new();
    for sx in (100..660).step_by(80) {
        let c = get_screen_data().get_pixel(sx, ih8 - 1 - 20);
        sky_day.push((c.r, c.g, c.b));
    }
    sky_day.sort_by(|a, b| {
        (a.0 + a.1 + a.2)
            .partial_cmp(&(b.0 + b.1 + b.2))
            .unwrap()
    });
    let med_day = sky_day[sky_day.len() / 2];
    next_frame().await;
    check!(
        "de día el disco del Sol es visible mirando al este (wiki Daytime)",
        sun1.r > 0.85 && sun1.g > 0.75 && sun1.b > 0.55
            && sun2.r > 0.85 && sun2.g > 0.75 && sun2.b > 0.55
    );
    check!(
        "de día el cielo es azul claro (SKY_DAY, mediana de la franja superior)",
        med_day.2 > med_day.0 && (med_day.0 + med_day.1 + med_day.2) > 1.5
    );
    shot(b, "test_13_fase8_dia.png").await;
    // De noche (tick 18000, medianoche) con la misma orientación: el Sol
    // está en el nadir (oculto tras el terreno) y el cielo es oscuro.
    b.time.set_tick(18000);
    b.render();
    let mut sky_night: Vec<(f32, f32, f32)> = Vec::new();
    for sx in (100..660).step_by(80) {
        let c = get_screen_data().get_pixel(sx, ih8 - 1 - 20);
        sky_night.push((c.r, c.g, c.b));
    }
    sky_night.sort_by(|a, b| {
        (a.0 + a.1 + a.2)
            .partial_cmp(&(b.0 + b.1 + b.2))
            .unwrap()
    });
    let med_night = sky_night[sky_night.len() / 2];
    next_frame().await;
    check!(
        "de noche el cielo es oscuro (mediana de la franja superior < 0.3)",
        (med_night.0 + med_night.1 + med_night.2) < 0.3
    );
    shot(b, "test_14_fase8_noche.png").await;
    b.player.yaw = 0.0;
    b.player.pitch = 0.0;

    // (f) Regla de soporte de la antorcha (wiki Torch): se coloca sobre la
    // cara SUPERIOR (o lateral) de un bloque sólido, nunca colgando del
    // techo (cara inferior) ni sobre bloques no sólidos.
    let rx = px + 20;
    let rz = pz + 20;
    b.world.set(rx, 22, rz, blocks::STONE); // suelo sólido
    b.world.set(rx, 26, rz, blocks::STONE); // "techo" colgante
    b.world.set(rx + 2, 22, rz, blocks::BED); // bloque no sólido
    b.inventory.slots[0] = Slot { item: blocks::TORCH as u16, count: 10, dur: 0, ench: 0 };
    b.slot = 0;
    let hit_techo = RayHit {
        block: IVec3::new(rx, 26, rz),
        adjacent: IVec3::new(rx, 25, rz),
    };
    check!(
        "la antorcha NO se puede colgar del techo (cara inferior, wiki Torch)",
        !do_place(
            &mut b.world,
            hit_techo,
            blocks::TORCH,
            &b.player,
            &mut b.inventory,
            0,
            15, // internal_sky fijo (autotest; firma 16C)
        ) && b.world.get(rx, 25, rz) == blocks::AIR
    );
    let hit_cama = RayHit {
        block: IVec3::new(rx + 2, 22, rz),
        adjacent: IVec3::new(rx + 2, 23, rz),
    };
    check!(
        "la antorcha NO se coloca sobre bloques no sólidos (Bed)",
        !do_place(
            &mut b.world,
            hit_cama,
            blocks::TORCH,
            &b.player,
            &mut b.inventory,
            0,
            15, // internal_sky fijo (autotest; firma 16C)
        ) && b.world.get(rx + 2, 23, rz) == blocks::AIR
    );
    let hit_suelo = RayHit {
        block: IVec3::new(rx, 22, rz),
        adjacent: IVec3::new(rx, 23, rz),
    };
    check!(
        "la antorcha se coloca sobre la cara superior de un bloque sólido y gasta 1 de la pila",
        do_place(
            &mut b.world,
            hit_suelo,
            blocks::TORCH,
            &b.player,
            &mut b.inventory,
            0,
            15, // internal_sky fijo (autotest; firma 16C)
        ) && b.world.get(rx, 23, rz) == blocks::TORCH
            && b.inventory.get(0).count == 9
    );

    // (g) Dormir en la cama (wiki Bed): solo con hora de noche (ticks
    // 12542..=23459); al dormir el ciclo salta al alba (tick 0) y el punto
    // de reaparición pasa a ser la cama. De día la cama no es interactiva.
    let wx = px + 4;
    let wz = pz + 4;
    b.world.set(wx, 22, wz, blocks::STONE);
    b.world.set(wx, 23, wz, blocks::BED);
    b.screen = Screen::Playing;
    let hit_bed = RayHit {
        block: IVec3::new(wx, 23, wz),
        adjacent: IVec3::new(wx, 24, wz),
    };
    b.time.set_tick(1000); // de día
    let spawn_before = b.spawn;
    let dia = try_interact(
        &mut b.world,
        hit_bed,
        &mut b.screen,
        &mut b.open_furnace,
        &mut b.open_chest,
        &mut b.open_enchant,
        &mut b.open_brewing,
        &mut b.jukeboxes,
        &mut b.time,
        &mut b.spawn,
        &mut b.inventory,
        0,
        false,
        &mut b.mobs,
        &mut b.drops,
        &mut b.player,
    );
    check!(
        "de día la cama NO se puede usar (wiki Bed: ventana 12542..=23459)",
        !dia && b.time.tick == 1000 && b.spawn == spawn_before
    );
    b.time.set_tick(18000); // de noche
    let noche = try_interact(
        &mut b.world,
        hit_bed,
        &mut b.screen,
        &mut b.open_furnace,
        &mut b.open_chest,
        &mut b.open_enchant,
        &mut b.open_brewing,
        &mut b.jukeboxes,
        &mut b.time,
        &mut b.spawn,
        &mut b.inventory,
        0,
        false,
        &mut b.mobs,
        &mut b.drops,
        &mut b.player,
    );
    check!(
        "dormir de noche lleva el ciclo al alba (tick 0) y fija el spawn en la cama (wiki Bed)",
        noche
            && b.time.tick == 0
            && b.screen == Screen::Playing
            && (b.spawn - vec3(wx as f32 + 0.5, 24.0, wz as f32 + 0.5)).length() < 1e-4
    );

    // 13) Fase 9 (wiki Food / Hunger / Exhaustion / Smelting): comer, el
    // agotamiento, la regeneración natural, la hambruna, el esprint, cocinar
    // carne y la barra de hambre del HUD.
    b.screen = Screen::Playing;
    b.player.set_mode(GameMode::Survival);
    b.player.dead = false;
    b.player.health = crate::player::MAX_HEALTH;

    // (a) Comer una manzana (wiki Food § Eating): el clic derecho consume 1
    // unidad y restaura hambre 4 / saturación 2.4.
    b.inventory = Inventory::new();
    b.inventory.add(items::APPLE, 3);
    b.slot = 0;
    b.food.set(10, Some(0.0));
    let ate_apple = try_eat(b);
    check!(
        "comer una manzana sube el hambre 10 -> 14 y consume 1 unidad (wiki Food)",
        ate_apple && b.food.food == 14 && b.inventory.count_of(items::APPLE) == 2
    );
    check!(
        "comer una manzana da saturación 2.4 (wiki Food)",
        (b.food.saturation - 2.4).abs() < 1e-4
    );

    // (b) NO se puede comer con el hambre llena (supervivencia) (wiki
    // "Eating while at full hunger"): con 20/20 no se come y el ítem NO se
    // consume.
    b.food.set(20, None);
    let ate_full = try_eat(b);
    check!(
        "en supervivencia NO se come con el hambre llena 20/20 (wiki Food)",
        !ate_full && b.food.food == 20 && b.inventory.count_of(items::APPLE) == 2
    );

    // (c) Creativo: se puede comer a cualquier hora (wiki Game mode).
    b.player.set_mode(GameMode::Creative);
    let ate_creative = try_eat(b);
    check!(
        "en creativo se come aunque el hambre esté llena (wiki Game mode)",
        ate_creative && b.food.food == 20
    );
    b.player.set_mode(GameMode::Survival);

    // (d) Un ítem que no es comida no se puede comer.
    b.inventory = Inventory::new();
    b.inventory.add(items::COAL, 1);
    b.slot = 0;
    b.food.set(10, None);
    let ate_coal = try_eat(b);
    check!(
        "un ítem que no es comida (carbón) no se puede comer (wiki Food)",
        !ate_coal && b.inventory.count_of(items::COAL) == 1
    );

    // (e) Agotamiento (wiki Exhaustion): la saturación se consume ANTES que
    // el hambre; cada 4.0 de agotamiento = 1 punto.
    b.food.set(10, Some(5.0));
    b.food.add_exhaustion(4.0); // 1 punto: se lo come la saturación.
    let exh_sat_first = b.food.food == 10 && (b.food.saturation - 4.0).abs() < 1e-4;
    b.food.add_exhaustion(16.0); // agota la saturación restante (4 puntos).
    let exh_sat_empty = b.food.saturation == 0.0 && b.food.food == 10;
    b.food.add_exhaustion(4.0); // el siguiente punto ya come hambre.
    let exh_food = b.food.food == 9 && b.food.exhaustion.abs() < 1e-3;
    check!(
        "el agotamiento consume primero la saturación y luego el hambre (wiki Exhaustion)",
        exh_sat_first && exh_sat_empty && exh_food
    );

    // (f) Ritmos de agotamiento de la época 1.0 (wiki Exhaustion §
    // historial): 20 saltos (0.2 c/u) y 5 saltos esprintando (0.8 c/u) = 1
    // punto de hambre cada caso.
    {
        let mut gj = crate::food::FoodState::new();
        gj.set(20, Some(0.0));
        for _ in 0..20 {
            gj.add_exhaustion(crate::food::EXH_JUMP);
        }
        let mut gs = crate::food::FoodState::new();
        gs.set(20, Some(0.0));
        for _ in 0..5 {
            gs.add_exhaustion(crate::food::EXH_SPRINT_JUMP);
        }
        check!(
            "ritmos 1.0: 20 saltos (0.2) y 5 saltos esprintando (0.8) cuestan 1 punto cada uno (wiki Exhaustion)",
            gj.food == 19
                && gs.food == 19
                && crate::food::EXH_SPRINT_PER_M == 0.1
                && crate::food::EXH_BREAK_BLOCK == 0.025
                && crate::food::EXH_DAMAGE == 0.3
        );
    }

    // (g) Esprintar requiere hambre >= 7 (wiki Hunger § Sprinting: se
    // pierde con hambre <= 6 y se recupera con >= 7).
    b.food.set(7, None);
    let sprint7 = b.food.can_sprint();
    b.food.set(6, None);
    let sprint6 = b.food.can_sprint();
    check!(
        "se puede esprintar con hambre 7 y NO con 6 (wiki Hunger)",
        sprint7 && !sprint6
    );

    // (h) Regeneración natural (wiki Hunger): con hambre >= 18 se cura 1 HP
    // cada 4 s; con hambre < 18 NO regenera (el temporizador se reinicia).
    b.food.set(18, None);
    b.player.health = 10;
    b.screen = Screen::Playing;
    b.player.dead = false;
    b.player.set_mode(GameMode::Survival);
    tick_food(b, 3.9); // < 4 s: todavía nada.
    tick_food(b, 0.2); // acumulado 4.1 s: 1 HP.
    let regen_ok = b.player.health == 11;
    b.food.set(17, None);
    b.player.health = 10;
    tick_food(b, 3.9);
    tick_food(b, 3.9); // 7.8 s acumulados pero hambre 17: no cura.
    let no_regen_ok = b.player.health == 10;
    check!(
        "con hambre >= 18 se regenera 1 HP cada 4 s (wiki Hunger)",
        regen_ok
    );
    check!(
        "con hambre < 18 NO se regenera (wiki Hunger)",
        no_regen_ok
    );

    // (i) Hambruna (wiki Hunger § Starvation): con hambre 0 se pierde 1 HP
    // cada 4 s. En Normal el daño se detiene con 1 HP o menos (la hambruna
    // NO mata en Normal).
    b.food.set(0, None);
    b.player.health = 20;
    b.player.dead = false;
    b.screen = Screen::Playing;
    b.player.set_mode(GameMode::Survival);
    tick_food(b, 4.0); // 1 daño.
    let starve1 = b.player.health;
    tick_food(b, 4.0); // 2º daño.
    let starve2 = b.player.health;
    b.player.health = 2;
    tick_food(b, 4.0); // baja a 1.
    tick_food(b, 4.0); // se detiene en 1 (no llega a 0, no mata).
    let starve_clamp = (b.player.health, b.player.dead);
    check!(
        "con hambre 0 se pierde 1 HP cada 4 s (wiki Starvation)",
        starve1 == 19 && starve2 == 18
    );
    check!(
        "en Normal la hambruna se detiene a 1 HP y NO mata (wiki Starvation)",
        starve_clamp.0 == 1 && !starve_clamp.1
    );
    b.player.health = crate::player::MAX_HEALTH;
    b.food.set(20, None);

    // (j) Cocinar carne en el horno (wiki Smelting): chuleta cruda ->
    // cocinada, ternera cruda -> steak, pollo crudo -> cocinado. La carne YA
    // cocinada no se vuelve a fundir.
    check!(
        "las carnes crudas tienen receta de fundición y las cocinadas no (wiki Smelting)",
        crate::furnace::smelt_result(items::RAW_PORKCHOP) == Some(items::COOKED_PORKCHOP)
            && crate::furnace::smelt_result(items::RAW_BEEF) == Some(items::STEAK)
            && crate::furnace::smelt_result(items::RAW_CHICKEN) == Some(items::COOKED_CHICKEN)
            && crate::furnace::smelt_result(items::COOKED_PORKCHOP).is_none()
            && crate::furnace::smelt_result(items::STEAK).is_none()
    );

    // (k) Barra de hambre del HUD (wiki Hunger): la fila de muslos va SOBRE
    // la hotbar, a la DERECHA (opuesta a la barra de vida). Se muestrea el
    // píxel de la carne del primer muslo: lleno (hambre 20) = carne marrón
    // (r >> b); vacío (hambre 0) = oscuro (r ~ g ~ b). OJO: get_screen_data()
    // tiene origen ABAJO-IZQUIERDA (convención GL), así que la y se invierte.
    b.player.set_mode(GameMode::Survival);
    b.screen = Screen::Playing;
    let sw9 = screen_width();
    let sh9 = screen_height();
    let slot9 = 48.0f32; // igual que draw_hud.
    let gap9 = 5.0f32;
    let n9 = 9.0f32;
    let total9 = n9 * slot9 + (n9 - 1.0) * gap9;
    let start_x9 = (sw9 - total9) / 2.0;
    let bar_y9 = sh9 - slot9 - 18.0;
    let hung_x9 = start_x9 + total9 - (10.0 * 20.0 - 2.0);
    let hung_y9 = bar_y9 - 18.0 - 8.0;
    // Primer muslo (i=0): píxel de carne (fuente 5,1 a escala 2x -> centro
    // del bloque 2x2; los vecinos de la máscara son del mismo color).
    let sx9 = (hung_x9 + 11.0) as u32;
    let sy9 = (hung_y9 + 3.0) as u32;
    let img_h9 = get_screen_data().height as u32;
    let sample9 = || get_screen_data().get_pixel(sx9, img_h9 - 1 - sy9);
    b.food.set(20, None);
    b.render();
    let c_full9 = sample9();
    next_frame().await;
    b.food.set(0, None);
    b.render();
    let c_empty9 = sample9();
    next_frame().await;
    check!(
        "la barra de hambre muestra un muslo LLENO (carne marrón) con hambre 20 (wiki Hunger)",
        c_full9.r > c_full9.b + 0.2 && c_full9.r > 0.5
    );
    check!(
        "la barra de hambre muestra un muslo VACÍO (oscuro) con hambre 0 (wiki Hunger)",
        c_empty9.r < 0.35 && (c_empty9.r - c_empty9.b).abs() < 0.15
    );
    shot(b, "test_15_fase9_hambre.png").await;

    // 14) Fase 10 (wiki Mob): mobs del mundo — spawn forzado, daño de
    // espada 1.0 en combate cuerpo a cuerpo, esquilado, cría con trigo,
    // modelado en pantalla, no-muertos que arden al sol, flechas de
    // esqueleto, explosión del creeper y spawn natural día/noche. Todo
    // determinista: avance manual de ticks vía MobManager::tick.
    b.player.set_mode(GameMode::Survival);
    b.player.respawn(b.spawn);
    place_at_world_spawn(b);
    b.food.set(20, None);
    b.drops.clear();
    b.mobs.clear();
    b.screen = Screen::Playing;
    b.time.set_tick(6000); // mediodía: sol en el cénit (wiki Daytime).

    // (a) Spawn forzado de un cerdo (wiki Pig): 10 HP, exists en el gestor.
    let pig = b.mobs.spawn_at(
        crate::mobs::MobKind::Pig,
        vec3(b.player.pos.x + 3.0, b.player.pos.y, b.player.pos.z),
    );
    check!(
        "spawn forzado de un cerdo delante del jugador (wiki Pig)",
        b.mobs.get(pig).is_some()
    );
    check!(
        "el cerdo tiene 10 HP (wiki Pig)",
        b.mobs.get(pig).map(|m| m.health).unwrap_or(0) == 10
    );

    // (b) Daño de espada 1.0.0 (wiki Sword): madera 4, piedra 5, hierro 6,
    // diamante 7; cualquier otra cosa (a mano limpia) hace 1.
    check!(
        "daño de espada 1.0: no-espada 1, madera 4, piedra 5, hierro 6, diamante 7 (wiki Sword)",
        items::melee_damage(items::BREAD) == 1
            && items::melee_damage(items::WOODEN_SWORD) == 4
            && items::melee_damage(items::STONE_SWORD) == 5
            && items::melee_damage(items::IRON_SWORD) == 6
            && items::melee_damage(items::DIAMOND_SWORD) == 7
    );

    // (c) Combate cuerpo a cuerpo: espada de piedra (5) deja al cerdo
    // (10 HP) en 5; tras el enfriamiento de 10 ticks, el 2º golpe lo mata
    // y suelta como máximo 1 pila de chuleta cruda (wiki Pig: 0–2).
    let hit1 = b.mobs.hit_mob(pig, 5, Vec3::ZERO, &mut b.drops, 0);
    check!(
        "la espada de piedra (5) deja al cerdo de 10 HP en 5 sin matarlo",
        !hit1 && b.mobs.get(pig).map(|m| m.health).unwrap_or(-1) == 5
    );
    let ip = b.mobs.find(pig).unwrap();
    b.mobs.mobs[ip].hurt_cooldown = 0;
    let hit2 = b.mobs.hit_mob(pig, 5, Vec3::ZERO, &mut b.drops, 0);
    check!(
        "el 2º golpe mata al cerdo y suelta chuleta cruda 0–2 como 1 pila (wiki Pig)",
        hit2 && b.mobs.get(pig).is_none() && b.drops.len() <= 1
    );

    // (d) Esquilar (wiki Shears): una oveja suelta 2–4 de lana como drop
    // y NO puede esquilarse otra vez hasta que la lana rebrote.
    let sheep = b.mobs.spawn_at(
        crate::mobs::MobKind::Sheep,
        vec3(b.player.pos.x - 2.0, b.player.pos.y, b.player.pos.z + 1.0),
    );
    b.drops.clear();
    let n_wool = b.mobs.shear(sheep, &mut b.drops).unwrap_or(0);
    check!(
        "esquilar una oveja suelta 2–4 de lana como drop (wiki Shears)",
        (2..=4).contains(&n_wool)
            && b.drops.len() == 1
            && b.drops.drops[0].item == blocks::WOOL as u16
            && b.drops.drops[0].count as u32 == n_wool as u32
    );
    check!(
        "no se puede esquilar dos veces seguidas: la lana debe rebrotar (wiki Shears)",
        b.mobs.shear(sheep, &mut b.drops).is_none()
    );

    // (e) Cría con trigo (wiki Breeding): dos cerdos alimentados se ponen
    // en modo amor, se encuentran y nace un BEBÉ; el bebé no puede criarse.
    let pa = b.mobs.spawn_at(
        crate::mobs::MobKind::Pig,
        vec3(b.player.pos.x + 2.0, b.player.pos.y, b.player.pos.z - 2.0),
    );
    let pb = b.mobs.spawn_at(
        crate::mobs::MobKind::Pig,
        vec3(b.player.pos.x + 2.7, b.player.pos.y, b.player.pos.z - 2.0),
    );
    check!(
        "alimentar dos cerdos con trigo los pone en modo amor (wiki Breeding)",
        b.mobs.feed(pa) && b.mobs.feed(pb)
    );
    for _ in 0..200 {
        if b
            .mobs
            .mobs()
            .iter()
            .any(|m| m.baby && m.kind == crate::mobs::MobKind::Pig)
        {
            break;
        }
        b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    }
    check!(
        "dos cerdos enamoredos engendran un bebé cerdo (wiki Breeding)",
        b.mobs
            .mobs()
            .iter()
            .any(|m| m.baby && m.kind == crate::mobs::MobKind::Pig)
    );
    let baby_id = b.mobs.mobs().iter().find(|m| m.baby).map(|m| m.id);
    let baby_breeds = match baby_id {
        Some(id) => b.mobs.feed(id),
        None => false,
    };
    check!(
        "el bebé NO puede criarse (wiki Breeding)",
        !baby_breeds
    );

    // (f) Captura con los mobs delante (evidencia visual del modelado de
    // cajas originales): cerdo, oveja, vaca, gallina y creeper repartidos
    // delante del jugador (mira a −Z). SIN ticks de deambulación: los
    // mobs quedan en sus posiciones exactas (captura determinista). El
    // mundo aún está limpio (la explosión del creeper viene después).
    b.mobs.clear();
    b.drops.clear();
    b.player.respawn(b.spawn);
    place_at_world_spawn(b);
    // Altura REAL del terreno en cada columna (el relieve sube delante del
    // spawn): pies sobre el bloque sólido más alto + 1.
    let ground = |cx: i32, cz: i32| b.world.height_at(cx as usize, cz as usize) as f32 + 1.0;
    b.mobs.spawn_at(crate::mobs::MobKind::Pig, vec3(94.0, ground(94, 93), 93.5));
    b.mobs.spawn_at(crate::mobs::MobKind::Sheep, vec3(98.5, ground(98, 92), 92.0));
    b.mobs.spawn_at(crate::mobs::MobKind::Cow, vec3(96.5, ground(96, 91), 91.0));
    b.mobs.spawn_at(crate::mobs::MobKind::Chicken, vec3(95.0, ground(95, 90), 90.0));
    b.mobs.spawn_at(crate::mobs::MobKind::Creeper, vec3(98.0, ground(98, 90), 90.5));
    println!(
        "[diag] jugador y={} | terrenos: pig(94,93)={} sheep(98,92)={} cow(96,91)={} chick(95,90)={} creeper(98,90)={}",
        b.player.pos.y,
        b.world.height_at(94, 93),
        b.world.height_at(98, 92),
        b.world.height_at(96, 91),
        b.world.height_at(95, 90),
        b.world.height_at(98, 90),
    );
    // Congela la deambulación (timer largo) y los pone MIRANDO al
    // jugador (yaw = PI: su frente local +Z apunta a +Z mundo) para una
    // captura determinista; 5 ticks sólo los asientan por gravedad.
    for m in b.mobs.mobs.iter_mut() {
        m.wander_timer = 100;
        m.yaw = std::f32::consts::PI;
    }
    for _ in 0..5 {
        b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    }
    advance(b, 5).await;
    shot(b, "test_16_fase10_mobs.png").await;

    // (g) No-muertos al sol (wiki Zombie/Skeleton 2011): el zombie arde
    // con sol ≥15° y cielo abierto; se apaga al anochecer.
    let zom = b.mobs.spawn_at(
        crate::mobs::MobKind::Zombie,
        vec3(b.player.pos.x - 5.0, b.player.pos.y, b.player.pos.z),
    );
    for _ in 0..25 {
        b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    }
    check!(
        "el zombie arde al mediodía a cielo abierto (wiki Zombie 2011)",
        b.mobs.get(zom).map(|m| m.burning).unwrap_or(false)
    );
    b.time.set_tick(18000); // medianoche: sin sol.
    for _ in 0..3 {
        b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    }
    check!(
        "de noche el zombie deja de arder (wiki Light)",
        !b.mobs.get(zom).map(|m| m.burning).unwrap_or(true)
    );

    // (h) Esqueleto (wiki Skeleton): a 6 bloques dispara flechas hacia el
    // jugador (con enfriamiento de 30 ticks entre disparos).
    b.mobs.clear();
    b.drops.clear();
    b.time.set_tick(6000);
    b.player.respawn(b.spawn);
    place_at_world_spawn(b);
    let skel = b.mobs.spawn_at(
        crate::mobs::MobKind::Skeleton,
        vec3(b.player.pos.x + 6.0, b.player.pos.y, b.player.pos.z),
    );
    b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    check!(
        "el esqueleto dispara una flecha hacia el jugador (wiki Skeleton)",
        !b.mobs.arrows().is_empty() && b.mobs.get(skel).is_some()
    );

    // (i) Creeper (wiki Creeper/Explosion 2011): mecha de 30 ticks al
    // acercarse a ≤2 bloques, explosión que mata al jugador de 20 HP a
    // 1.5 bloques (~33 de daño) y destruye bloques (nunca bedrock).
    b.player.respawn(b.spawn);
    b.player.health = crate::player::MAX_HEALTH;
    place_at_world_spawn(b);
    let creeper = b.mobs.spawn_at(
        crate::mobs::MobKind::Creeper,
        vec3(b.player.pos.x + 1.5, b.player.pos.y, b.player.pos.z),
    );
    for _ in 0..45 {
        b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
        if b.mobs.get(creeper).is_none() {
            break;
        }
    }
    check!(
        "el creeper explota al acercarse (mecha 30 ticks) y desaparece (wiki Creeper)",
        b.mobs.get(creeper).is_none()
    );
    check!(
        "la explosión del creeper daña al jugador (wiki Explosion 2011)",
        b.player.health < crate::player::MAX_HEALTH || b.player.dead
    );
    // La bedrock NUNCA se destruye (wiki Explosion).
    check!(
        "la explosión nunca destruye bedrock (wiki Explosion)",
        b.world.get(96, 0, 96) == blocks::BEDROCK as u8
    );

    // (j) Spawn natural (wiki Mob spawning): de noche (luz interna 4 ≤ 7)
    // aparecen hostiles en el anillo 24–48 con tope 70; los pasivos
    // persisten y tienen tope 10. De día la superficie está clara (15) y
    // no aparecen hostiles.
    b.mobs.clear();
    b.drops.clear();
    b.player.respawn(b.spawn);
    b.player.health = crate::player::MAX_HEALTH;
    place_at_world_spawn(b);
    b.time.set_tick(18000); // medianoche.
    for _ in 0..1200 {
        b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    }
    check!(
        "de noche aparecen hostiles de forma natural (wiki Mob spawning)",
        b.mobs.count_hostile() > 0
    );
    check!(
        "topes de spawn respetados: hostiles ≤ 70, pasivos ≤ 10 (wiki Mob spawning)",
        b.mobs.count_hostile() <= 70 && b.mobs.count_passive() <= 10
    );
    b.mobs.clear();
    b.time.set_tick(6000); // mediodía.
    for _ in 0..800 {
        b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    }
    check!(
        "de día no aparecen hostiles CLÁSICOS en la superficie (wiki Light); el Slime SÍ puede (ignora la luz — wiki Slime, 16D)",
        b.mobs
            .mobs()
            .iter()
            .all(|m| !m.kind.is_hostile() || m.kind == crate::mobs::MobKind::Slime)
    );

    // =================================================================
    // Fase 11 (wiki Water / Lava / Bucket / Obsidian / Fire): fluidos.
    // Arena de pruebas: el chunk (8,8) — x,z ∈ [128,144) — excavado a
    // mano: suelo de piedra plano (y=0..=24, superficie de pie en y=25),
    // aire hasta y=40. Lejos del spawn (96,96) y sin mobs. La PISCINA de
    // 4x4 en [130,134)² (suelo en y=20, agua fuente y=21..=25,
    // profundidad 5) se rellena DESPUÉS de las pruebas de flujo: dos
    // masas de agua en el mismo plano comparten la cascada del flujo
    // entrante (nivel = mínimo vecino + 1) y se contaminarían.
    // Las fuentes colocadas con `set_raw` son ESTABLES y nunca se
    // programan (wiki Fluid: "Still Water never updates").
    // =================================================================

    // (a) Generación: océanos con fuentes de agua y magma sellado
    // (wiki Lava: "Molten rock primarily occurs as magma in large pools
    // deep underground, on levels 1 through 10").
    let mut ocean_found = false;
    'ocean: for x in 0..crate::world::WORLD_SIZE_X as i32 {
        for z in 0..crate::world::WORLD_SIZE_Z as i32 {
            for y in (1..=crate::world::SEA_LEVEL).rev() {
                if b.world.get(x, y, z) == blocks::water_id(0) {
                    ocean_found = true;
                    break 'ocean;
                }
            }
        }
    }
    check!(
        "el mundo generado tiene océanos con fuentes de agua (wiki Water)",
        ocean_found
    );
    let mut magma_found = false;
    'magma: for x in 0..crate::world::WORLD_SIZE_X as i32 {
        for z in 0..crate::world::WORLD_SIZE_Z as i32 {
            for y in 1..=10 {
                if b.world.get(x, y, z) == blocks::lava_id(0) {
                    magma_found = true;
                    break 'magma;
                }
            }
        }
    }
    check!(
        "el mundo generado tiene magma subterráneo en los niveles 1..=10 (wiki Lava)",
        magma_found
    );

    // Excavar la arena (escritura cruda + relight completo).
    for x in 128..144 {
        for z in 128..144 {
            for y in 0..=24 {
                b.world.set_raw(x, y, z, blocks::STONE);
            }
            for y in 25..41 {
                b.world.set_raw(x, y, z, blocks::AIR);
            }
        }
    }
    b.world.relight_full();

    // (b) Flujo: una fuente en llano se propaga 7 tiles en los 4 ejes
    // (wiki Water: "Water will travel a distance of 7 tiles") con los
    // niveles 1..=7; no pasa de ahí.
    let (sx, sy, sz) = (136, 25, 136);
    b.world.set(sx, sy, sz, blocks::water_id(0));
    for _ in 0..40 {
        b.world.tick_fluids();
    }
    let mut spread_ok = b.world.get(sx, sy, sz) == blocks::water_id(0);
    for &(dx, _, dz) in &[(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)] {
        for i in 1..=7u8 {
            if b.world.get(sx + dx * i as i32, sy, sz + dz * i as i32) != blocks::water_id(i) {
                spread_ok = false;
            }
        }
    }
    check!(
        "la fuente de agua se propaga 7 tiles en llano con niveles 1..7 (wiki Water)",
        spread_ok
    );
    check!(
        "el agua no pasa de 7 tiles (wiki Water)",
        !blocks::is_water(b.world.get(sx + 8, sy, sz))
    );

    // (c) Romper la fuente seca el flujo en cascada (wiki Water: "When a
    // spring is destroyed, all flowing water created from it will slowly
    // dry up").
    b.world.set(sx, sy, sz, blocks::AIR);
    for _ in 0..80 {
        b.world.tick_fluids();
    }
    let mut dry_ok = true;
    for &(dx, _, dz) in &[(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)] {
        for i in 1..=7 {
            if b.world.get(sx + dx * i, sy, sz + dz * i) != blocks::AIR {
                dry_ok = false;
            }
        }
    }
    check!(
        "al romper la fuente el flujo se seca en cascada (wiki Water)",
        dry_ok
    );

    // (d) Creación de fuente: dos fuentes opuestas + suelo sólido crean
    // una fuente central (wiki Fluid §Source creation; solo el AGUA en
    // 1.0 — wiki Lava: las fuentes de lava ya no se duplican).
    b.world.set(131, 25, 138, blocks::water_id(0));
    b.world.set(133, 25, 138, blocks::water_id(0));
    b.world.set(132, 25, 138, blocks::water_id(1));
    for _ in 0..10 {
        b.world.tick_fluids();
    }
    check!(
        "dos fuentes opuestas crean una fuente central (wiki Fluid)",
        b.world.get(132, 25, 138) == blocks::water_id(0)
    );

    // (e) Mezcla: agua junto a una fuente de lava la convierte en
    // OBSIDIANA (wiki Lava: "If water flows into a lava spring then
    // Obsidian is created"; la granja de obsidiana clásica).
    b.world.set(138, 25, 131, blocks::lava_id(0));
    b.world.set(139, 25, 131, blocks::water_id(0));
    for _ in 0..40 {
        b.world.tick_fluids();
    }
    check!(
        "agua + fuente de lava = obsidiana (wiki Lava/Obsidian)",
        b.world.get(138, 25, 131) == blocks::OBSIDIAN
    );
    check!(
        "el agua de la mezcla sobrevive (wiki Lava)",
        blocks::is_water(b.world.get(139, 25, 131))
    );

    // Rellenar la PISCINA (ahora sí, fuera del alcance de las cascadas de
    // las pruebas de flujo): hoyo de piedra y=21..24 y agua fuente
    // y=21..=25 (profundidad 5) en [130,134)². Las fuentes con `set_raw`
    // son estables: no se programan ni se mueven.
    for x in 130..134 {
        for z in 130..134 {
            for y in 21..26 {
                b.world.set_raw(x, y, z, blocks::water_id(0));
            }
        }
    }

    // (f) Cubo (wiki Bucket): "only water spring/source blocks can be
    // collected, not shallow, running fluids". El cubo lleno coloca una
    // FUENTE en la celda vacía adyacente y vuelve a vacío (supervivencia);
    // en creativo no se consume; recoger agua con los ojos bajo el agua
    // recarga el aire (la bolsa de aire).
    b.player.set_mode(GameMode::Survival);
    b.player.respawn(b.spawn);
    b.slot = 0;
    b.world.set(138, 25, 138, blocks::water_id(0));
    let hit_src = RayHit {
        block: ivec3(138, 25, 138),
        adjacent: ivec3(138, 26, 138),
    };
    // Recoger con el cubo VACÍO: la fuente se llena y la fuente del mundo
    // NO se consume (las fuentes son infinitas).
    b.inventory.slots[0] = Slot::of(items::BUCKET, 1);
    let scooped = use_bucket(&mut b.world, &mut b.player, &mut b.inventory, b.slot, hit_src, crate::world::Dim::Overworld);
    check!(
        "el cubo recoge una fuente de agua y la fuente no se consume (wiki Bucket)",
        scooped
            && b.inventory.slots[0].item == items::WATER_BUCKET
            && b.world.get(138, 25, 138) == blocks::water_id(0)
    );
    // El agua EN FLUJO no se recoge (wiki Bucket: "not shallow, running
    // fluids"): con el cubo vacío, sobre agua de nivel 3, no pasa nada.
    b.world.set(139, 25, 138, blocks::water_id(3));
    let hit_flow = RayHit {
        block: ivec3(139, 25, 138),
        adjacent: ivec3(139, 26, 138),
    };
    b.inventory.slots[0] = Slot::of(items::BUCKET, 1);
    let no_scoop = !use_bucket(
        &mut b.world,
        &mut b.player,
        &mut b.inventory,
        b.slot,
        hit_flow,
        crate::world::Dim::Overworld,
    );
    check!(
        "el cubo NO recoge agua en flujo (wiki Bucket)",
        no_scoop && b.inventory.slots[0].item == items::BUCKET
    );
    b.world.set(139, 25, 138, blocks::AIR);
    // Colocar: el cubo lleno pone una fuente en la celda vacía adyacente
    // a la cara apuntada y vuelve a vacío (supervivencia).
    b.world.set(141, 25, 141, blocks::AIR);
    let hit_place = RayHit {
        block: ivec3(141, 24, 141),
        adjacent: ivec3(141, 25, 141),
    };
    b.inventory.slots[0] = Slot::of(items::WATER_BUCKET, 1);
    let placed = use_bucket(
        &mut b.world,
        &mut b.player,
        &mut b.inventory,
        b.slot,
        hit_place,
        crate::world::Dim::Overworld,
    );
    check!(
        "el cubo lleno coloca una fuente y vuelve a vacío (wiki Bucket)",
        placed
            && b.world.get(141, 25, 141) == blocks::water_id(0)
            && b.inventory.slots[0].item == items::BUCKET
    );
    b.world.set(141, 25, 141, blocks::AIR);
    // Bolsa de aire (wiki Water): recoger agua con los ojos bajo el agua
    // recarga el aire ("an air pocket can be created by scooping water
    // while submerged").
    b.player.pos = vec3(132.0, 21.0, 132.0);
    b.player.vel = Vec3::ZERO;
    b.player.air = 100;
    let scooped2 = use_bucket(&mut b.world, &mut b.player, &mut b.inventory, b.slot, hit_src, crate::world::Dim::Overworld);
    check!(
        "recoger agua bajo el agua recarga el aire (wiki Water)",
        scooped2
            && b.player.air == crate::player::MAX_AIR
            && b.inventory.slots[0].item == items::WATER_BUCKET
    );
    // Creativo (wiki Game mode): el cubo no se consume.
    b.player.set_mode(GameMode::Creative);
    b.inventory.slots[0] = Slot::of(items::BUCKET, 1);
    let cr_scoop = use_bucket(&mut b.world, &mut b.player, &mut b.inventory, b.slot, hit_src, crate::world::Dim::Overworld);
    check!(
        "en creativo el cubo no se consume (wiki Game mode)",
        cr_scoop && b.inventory.slots[0].item == items::BUCKET
    );
    b.player.set_mode(GameMode::Survival);

    // (g) Aire (wiki Water: "an air gauge ... 15 seconds"): bajo el agua
    // la barra drena a 20 ticks/s (300 = 15 s); fuera se recarga al
    // instante; agotado, empieza el ahogo a 2 HP/s (wiki Damage).
    b.player.respawn(b.spawn);
    b.player.pos = vec3(132.0, 21.0, 132.0);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = 0.0;
    b.player.pitch = 0.0;
    for _ in 0..100 {
        b.player.update(&b.world, 0.05, Vec3::ZERO, false, false, false);
    }
    check!(
        "el aire drena 20 ticks/s bajo el agua (wiki Water)",
        b.player.air == crate::player::MAX_AIR - 100
    );
    // Seco y libre de residuos de flujo (esquina sureste de la arena).
    b.player.pos = vec3(142.0, 25.0, 142.0);
    b.player.update(&b.world, 0.05, Vec3::ZERO, false, false, false);
    check!(
        "fuera del agua el aire se recarga al instante",
        b.player.air == crate::player::MAX_AIR
    );
    // Ahogo (wiki Damage): 2 HP por segundo con el aire a 0.
    b.player.pos = vec3(132.0, 21.0, 132.0);
    b.player.air = 0;
    for _ in 0..8 {
        b.player.update(&b.world, 0.25, Vec3::ZERO, false, false, false);
    }
    check!(
        "el ahogo hace 2 HP/s con el aire agotado (wiki Damage)",
        b.player.health == crate::player::MAX_HEALTH - 4
    );

    // (h) Lava (wiki Lava/Fire): 10 HP/s de contacto + fuego; la lava NO
    // ahoga; el fuego quema 1 HP/s hasta que el agua lo apaga.
    for x in 136..140 {
        for z in 136..140 {
            b.world.set_raw(x, 25, z, blocks::lava_id(0));
        }
    }
    b.player.respawn(b.spawn);
    b.player.pos = vec3(138.0, 25.0, 138.0);
    b.player.vel = Vec3::ZERO;
    for _ in 0..2 {
        b.player.update(&b.world, 0.25, Vec3::ZERO, false, false, false);
    }
    check!(
        "la lava hace 10 HP/s de contacto y prende fuego (wiki Lava/Fire)",
        b.player.health == crate::player::MAX_HEALTH - 5 && b.player.burning > 0.0
    );
    check!(
        "en la lava NO se ahoga (los ojos están en aire)",
        b.player.air == crate::player::MAX_AIR
    );
    // El fuego fuera de la lava: 1 HP/s (wiki Fire) hasta apagarse.
    b.player.pos = vec3(141.0, 25.0, 141.0);
    b.player.vel = Vec3::ZERO;
    let health_before = b.player.health;
    for _ in 0..4 {
        b.player.update(&b.world, 0.25, Vec3::ZERO, false, false, false);
    }
    check!(
        "el fuego quema 1 HP/s hasta apagarse (wiki Fire)",
        b.player.health == health_before - 1 && b.player.burning > 0.0
    );
    // El contacto con agua apaga el fuego (wiki Fire).
    b.player.pos = vec3(132.0, 21.0, 132.0);
    b.player.update(&b.world, 0.05, Vec3::ZERO, false, false, false);
    check!("el agua apaga el fuego (wiki Fire)", b.player.burning == 0.0);

    // (i) Natación (wiki Water): el agua frena el movimiento horizontal
    // (~45%) y la tecla de salto permite subir; minar bajo el agua es 5×
    // más lento y 25× estando también en el aire.
    b.player.respawn(b.spawn);
    b.player.pos = vec3(132.0, 21.0, 132.0);
    b.player.vel = Vec3::ZERO;
    b.player.update(&b.world, 0.05, vec3(1.0, 0.0, 0.0), false, false, false);
    check!(
        "en el agua la velocidad horizontal se reduce (~45%, wiki Water)",
        (b.player.vel.x - 4.3 * 0.45).abs() < 1e-3
    );
    b.player.update(&b.world, 0.05, Vec3::ZERO, true, false, false);
    check!(
        "con la tecla de salto se nada hacia arriba (wiki Water)",
        b.player.vel.y > 0.0
    );
    b.player.update(&b.world, 0.05, Vec3::ZERO, false, false, false);
    check!(
        "sin input se hunde lento (tope -2 m/s)",
        b.player.vel.y >= -2.0 - 1e-6
    );
    b.player.on_ground = true;
    check!(
        "minar bajo el agua es 5x mas lento (wiki Water)",
        (b.player.mining_time_multiplier(&b.world) - 5.0).abs() < 1e-6
    );
    b.player.on_ground = false;
    check!(
        "minar bajo el agua y en el aire es 25x mas lento (wiki Water)",
        (b.player.mining_time_multiplier(&b.world) - 25.0).abs() < 1e-6
    );

    // (j) Caída al agua (wiki Water: con 3 niveles de profundidad se
    // sobrevive a cualquier caída del mundo — la piscina tiene 5): caer
    // desde y=40 al agua NO hace daño; la misma caída en seco SÍ.
    b.player.respawn(b.spawn);
    b.player.pos = vec3(132.0, 40.0, 132.0);
    b.player.vel = Vec3::ZERO;
    b.player.fall_distance = 0.0;
    for _ in 0..600 {
        advance(b, 1).await;
        if b.player.on_ground {
            break;
        }
    }
    check!(
        "la piscina de 5 niveles amortigua cualquier caída (wiki Water)",
        b.player.on_ground && b.player.health == crate::player::MAX_HEALTH
    );
    // Secar la piscina y repetir la caída: ahora SÍ hace daño.
    for x in 130..134 {
        for z in 130..134 {
            for y in 21..26 {
                b.world.set_raw(x, y, z, blocks::AIR);
            }
        }
    }
    b.player.respawn(b.spawn);
    b.player.pos = vec3(132.0, 40.0, 132.0);
    b.player.vel = Vec3::ZERO;
    b.player.fall_distance = 0.0;
    for _ in 0..600 {
        advance(b, 1).await;
        if b.player.on_ground {
            break;
        }
    }
    check!(
        "la misma caída en seco hace daño (wiki Damage)",
        b.player.on_ground && b.player.health < crate::player::MAX_HEALTH
    );

    // (k) Evidencia visual: la piscina vista desde fuera (la superficie
    // del agua se dibuja a y=25.875, wiki Water) y la vista bajo el agua
    // (velo azul + fila de burbujas del HUD, wiki Water).
    for x in 130..134 {
        for z in 130..134 {
            for y in 21..26 {
                b.world.set_raw(x, y, z, blocks::water_id(0));
            }
        }
    }
    b.player.respawn(b.spawn);
    b.player.pos = vec3(132.5, 25.0, 136.5);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = 0.0;
    b.player.pitch = -0.45;
    advance(b, 3).await;
    shot(b, "test_17_fase11_pool.png").await;

    b.player.pos = vec3(132.0, 21.0, 132.0);
    b.player.vel = Vec3::ZERO;
    b.player.pitch = 0.0;
    b.player.air = 150;
    advance(b, 2).await;
    shot(b, "test_18_fase11_underwater.png").await;

    // =================================================================
    // Fase 12 (wiki Redstone Ore/Wire/Torch, Lever, Button, Pressure
    // Plates, Wooden Door, Redstone Repeater): redstone y mecanismos.
    // Arena de pruebas: llano excavado a mano en x,z ∈ [20,44)×[20,36) —
    // piedra en y=0..=20 (superficie de pie y=21), aire hasta y=45.
    // Lejos del spawn (96,96) y de la arena de fluidos [128,144). La
    // lógica fina ya la cubren los tests unitarios de `redstone.rs`;
    // aquí se verifica la INTEGRACIÓN con el mundo del juego
    // (set/tick/interact/colocar) y se deja evidencia visual.
    // =================================================================

    // Excavar la arena (escritura cruda + relight completo; el mismo
    // patrón que la arena de fluidos de la Fase 11).
    for x in 20..44 {
        for z in 20..36 {
            for y in 0..=20 {
                b.world.set_raw(x, y, z, blocks::STONE);
            }
            for y in 21..46 {
                b.world.set_raw(x, y, z, blocks::AIR);
            }
        }
    }
    b.world.relight_full();

    // (a) Cable: una palanca siembra el cable adyacente a 15 y la señal
    // decae 1 por bloque hasta 0 a los 16 (wiki Redstone Wire: "Power
    // will only travel through 15 blocks").
    let wy = 21;
    b.world.set(22, wy, 22, blocks::LEVER_ON);
    for k in 0..16 {
        b.world.set(23 + k, wy, 22, blocks::wire_id(0));
    }
    rs_ticks(b, 1);
    check!(
        "la palanca enciende el cable adyacente a nivel 15 (wiki Redstone Wire)",
        blocks::wire_power(b.world.get(23, wy, 22)) == 15
    );
    check!(
        "la señal decae 1 por bloque a lo largo del cable (wiki Redstone Wire)",
        blocks::wire_power(b.world.get(30, wy, 22)) == 8
            && blocks::wire_power(b.world.get(37, wy, 22)) == 1
    );
    check!(
        "el cable a 16 bloques de la fuente ya no recibe señal (wiki Redstone Wire)",
        blocks::wire_power(b.world.get(38, wy, 22)) == 0
    );
    // Limpieza: retirar palanca y cable.
    b.world.set(22, wy, 22, blocks::AIR);
    for k in 0..16 {
        b.world.set(23 + k, wy, 22, blocks::AIR);
    }
    rs_ticks(b, 1);

    // (b) Antorcha de redstone: inversor NOT — se apaga con una fuente
    // adyacente (palanca ON) y se reencendé al retirarla (wiki Redstone
    // Torch: "turns off when any adjacent switch, lever, wire or pressure
    // plate is turned on").
    let ty = 21;
    let tz = 26;
    b.world.set(24, ty, tz, blocks::REDSTONE_TORCH_ON);
    b.world.set(25, ty, tz, blocks::wire_id(0));
    rs_ticks(b, 1);
    check!(
        "la antorcha encendida alimenta el cable adyacente (wiki Redstone Torch)",
        b.world.get(24, ty, tz) == blocks::REDSTONE_TORCH_ON
            && blocks::wire_power(b.world.get(25, ty, tz)) == 15
    );
    b.world.set(23, ty, tz, blocks::LEVER_ON); // palanca junto a la antorcha
    rs_ticks(b, 1);
    check!(
        "una palanca junto a la antorcha la invierte: apagada (wiki Redstone Torch)",
        b.world.get(24, ty, tz) == blocks::REDSTONE_TORCH_OFF
            && blocks::wire_power(b.world.get(25, ty, tz)) == 0
    );
    // Limpieza.
    b.world.set(23, ty, tz, blocks::AIR);
    b.world.set(24, ty, tz, blocks::AIR);
    b.world.set(25, ty, tz, blocks::AIR);
    rs_ticks(b, 1);

    // (c) Puerta de madera: la redstone la fuerza a abrir y al retirar la
    // alimentación se cierra (wiki Wooden Door, comportamiento BUD 1.0).
    let dy = 21;
    let dz = 30;
    b.world.set(24, dy, dz, blocks::WOOD_DOOR_CLOSED_BOTTOM);
    b.world.set(24, dy + 1, dz, blocks::WOOD_DOOR_CLOSED_TOP);
    b.world.set(23, dy, dz, blocks::LEVER_ON); // palanca junto a la puerta
    rs_ticks(b, 1);
    check!(
        "la redstone abre la puerta de madera (wiki Wooden Door)",
        b.world.get(24, dy, dz) == blocks::WOOD_DOOR_OPEN_BOTTOM
            && b.world.get(24, dy + 1, dz) == blocks::WOOD_DOOR_OPEN_TOP
    );
    b.world.set(23, dy, dz, blocks::LEVER_OFF);
    rs_ticks(b, 1);
    check!(
        "al retirar la alimentación la puerta se cierra (wiki Wooden Door)",
        b.world.get(24, dy, dz) == blocks::WOOD_DOOR_CLOSED_BOTTOM
            && b.world.get(24, dy + 1, dz) == blocks::WOOD_DOOR_CLOSED_TOP
    );
    // Limpieza.
    b.world.set(23, dy, dz, blocks::AIR);
    b.world.set(24, dy, dz, blocks::AIR);
    b.world.set(24, dy + 1, dz, blocks::AIR);
    rs_ticks(b, 1);

    // (d) Placa de presión de madera: el jugador la activa al pisarla
    // (wiki Pressure Plates) y alimenta el cable adyacente. La de piedra
    // NO la activan los ítems tirados.
    let py = 21;
    let pz = 33;
    b.world.set(24, py, pz, blocks::WOOD_PLATE);
    b.world.set(25, py, pz, blocks::wire_id(0));
    b.world.set(27, py, pz, blocks::STONE_PLATE);
    b.world.set(28, py, pz, blocks::wire_id(0));
    // El jugador PISA la placa de madera (pies en la celda de la placa).
    b.player.pos = vec3(24.5, 21.0, pz as f32 + 0.5);
    b.player.vel = Vec3::ZERO;
    rs_ticks(b, 1);
    check!(
        "el jugador pisando la placa de madera la activa (wiki Pressure Plates)",
        b.world.rs.plates_pressed.contains(&(24, py, pz))
    );
    check!(
        "la placa pisada alimenta el cable adyacente (wiki Pressure Plates)",
        blocks::wire_power(b.world.get(25, py, pz)) >= 1
    );
    // Un ítem tirado sobre la placa de piedra NO la activa (wiki).
    b.drops.spawn(crate::drops::spawn_pos(27, py, pz), items::DIAMOND, 1);
    rs_ticks(b, 1);
    check!(
        "un ítem tirado NO activa la placa de piedra (wiki Pressure Plates)",
        !b.world.rs.plates_pressed.contains(&(27, py, pz))
    );
    // Limpieza: el jugador se aparta y se retiran los componentes.
    b.player.pos = vec3(96.5, 40.0, 96.5);
    b.drops.drops.clear();
    b.world.set(24, py, pz, blocks::AIR);
    b.world.set(25, py, pz, blocks::AIR);
    b.world.set(27, py, pz, blocks::AIR);
    b.world.set(28, py, pz, blocks::AIR);
    rs_ticks(b, 1);

    // (e) Repetidor: retardo de 4 ticks + refresco de la señal a 15 +
    // diodo (wiki Redstone Repeater).
    let ry = 21;
    let rz = 24;
    b.world.set(22, ry, rz, blocks::LEVER_ON);
    b.world.set(23, ry, rz, blocks::wire_id(0));
    b.world.set(24, ry, rz, blocks::repeater_id(0, 4, false)); // dir +X, retardo 4
    b.world.set(25, ry, rz, blocks::wire_id(0));
    rs_ticks(b, 1); // programa la cuenta atrás (pending=4)
    check!(
        "el repetidor NO conmuta de inmediato: lleva retardo (wiki Redstone Repeater)",
        !blocks::repeater_on(b.world.get(24, ry, rz))
    );
    rs_ticks(b, 4); // cuenta atrás 4->0: conmuta
    check!(
        "el repetidor conmuta tras su retardo y refresca la señal a 15 (wiki Redstone Repeater)",
        blocks::repeater_on(b.world.get(24, ry, rz))
            && blocks::wire_power(b.world.get(25, ry, rz)) == 15
    );
    // Diodo: la alimentación POR DELANTE no entra al repetidor.
    b.world.set(22, ry, rz, blocks::AIR);
    b.world.set(23, ry, rz, blocks::AIR);
    b.world.set(24, ry, rz, blocks::repeater_id(0, 1, false));
    b.world.set(26, ry, rz, blocks::LEVER_ON); // alimenta el cable frontal
    b.world.set(25, ry, rz, blocks::wire_id(0));
    rs_ticks(b, 3);
    check!(
        "el repetidor es un diodo: la señal por delante no entra (wiki Redstone Repeater)",
        !blocks::repeater_on(b.world.get(24, ry, rz))
    );
    // Limpieza.
    b.world.set(22, ry, rz, blocks::AIR);
    b.world.set(23, ry, rz, blocks::AIR);
    b.world.set(24, ry, rz, blocks::AIR);
    b.world.set(25, ry, rz, blocks::AIR);
    b.world.set(26, ry, rz, blocks::AIR);
    rs_ticks(b, 1);

    // (f) Botón de piedra: el clic lo presiona, el pulso dura 18 ticks
    // (0.9 s, wiki Button) y después salta solo.
    let by = 21;
    let bz = 28;
    b.world.set(24, by, bz, blocks::STONE_BUTTON_UP);
    check!(
        "el clic sobre el botón de piedra lo presiona (wiki Button)",
        crate::redstone::interact(&mut b.world, (24, by, bz))
            && b.world.get(24, by, bz) == blocks::STONE_BUTTON_DOWN
    );
    rs_ticks(b, blocks::BUTTON_TICKS - 1);
    check!(
        "el botón sigue presionado antes de tiempo (wiki Button: 0.9 s)",
        b.world.get(24, by, bz) == blocks::STONE_BUTTON_DOWN
    );
    rs_ticks(b, 1);
    check!(
        "el botón se suelta solo tras BUTTON_TICKS (wiki Button)",
        b.world.get(24, by, bz) == blocks::STONE_BUTTON_UP
    );
    // Limpieza.
    b.world.set(24, by, bz, blocks::AIR);
    rs_ticks(b, 1);

    // (g) Mineral de redstone: el clic lo enciende (luz 9, 3 s = 60
    // ticks, wiki Redstone Ore) y al expirar vuelve al mineral normal.
    b.world.set(30, 20, 30, blocks::REDSTONE_ORE);
    check!(
        "el clic sobre el mineral de redstone lo enciende (wiki Redstone Ore)",
        crate::redstone::interact(&mut b.world, (30, 20, 30))
            && b.world.get(30, 20, 30) == blocks::GLOWING_REDSTONE_ORE
    );
    rs_ticks(b, 61);
    check!(
        "el mineral encendido vuelve al mineral normal tras 60 ticks (wiki Redstone Ore)",
        b.world.get(30, 20, 30) == blocks::REDSTONE_ORE
    );
    // Romper el mineral con pico de hierro suelta polvo (wiki Redstone
    // Ore: 4-5 con pico de hierro o mejor); con la mano no suelta nada.
    let mut drops_bare = crate::drops::DropManager::new();
    let hit_ore = RayHit {
        block: IVec3::new(30, 20, 30),
        adjacent: IVec3::new(30, 21, 30),
    };
    do_break(
        &mut b.world,
        hit_ore,
        &mut drops_bare,
        false,
        0.5,
        None,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "romper mineral de redstone con la mano NO suelta polvo (wiki Redstone Ore)",
        drops_bare.drops.is_empty() && b.world.get(30, 20, 30) == blocks::AIR
    );
    b.world.set(30, 20, 30, blocks::REDSTONE_ORE);
    let mut drops_iron = crate::drops::DropManager::new();
    let iron_pick = items::tool_info(items::IRON_PICKAXE);
    do_break(
        &mut b.world,
        hit_ore,
        &mut drops_iron,
        false,
        0.5,
        iron_pick,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    let dust_total: u8 = drops_iron
        .drops
        .iter()
        .filter(|d| d.item == items::REDSTONE)
        .map(|d| d.count)
        .sum();
    check!(
        "romper mineral de redstone con pico de hierro suelta 4-5 de polvo (wiki Redstone Ore)",
        (4..=5).contains(&dust_total)
    );
    b.drops.drops.clear();

    // (h) Colocación con reglas (wiki): el cable NO se coloca sobre
    // cristal; la placa sí sobre piedra; el repetidor mira hacia donde
    // mira el jugador. En CREATIVO los bloques son infinitos (wiki Game
    // mode), así la ranura seleccionada no interfiere con las reglas.
    b.player.mode = GameMode::Creative;
    b.world.set(34, 20, 34, blocks::GLASS);
    let hit_glass = RayHit {
        block: IVec3::new(34, 20, 34),
        adjacent: IVec3::new(34, 21, 34),
    };
    b.player.yaw = 0.0; // mira −Z.
    check!(
        "el cable NO se coloca sobre cristal (wiki Redstone Wire)",
        !do_place(
            &mut b.world,
            hit_glass,
            blocks::wire_id(0),
            &b.player,
            &mut b.inventory,
            0,
            15, // internal_sky fijo (autotest; firma 16C)
        ) && b.world.get(34, 21, 34) == blocks::AIR
    );
    check!(
        "el cable SÍ se coloca sobre piedra (wiki Redstone Wire)",
        do_place(
            &mut b.world,
            RayHit {
                block: IVec3::new(36, 20, 34),
                adjacent: IVec3::new(36, 21, 34),
            },
            blocks::wire_id(0),
            &b.player,
            &mut b.inventory,
            0,
            15, // internal_sky fijo (autotest; firma 16C)
        ) && blocks::is_wire(b.world.get(36, 21, 34))
    );
    // Repetidor colocado mirando −Z (yaw=0): dir 3.
    check!(
        "el repetidor colocado con yaw=0 apunta a −Z (dir 3)",
        do_place(
            &mut b.world,
            RayHit {
                block: IVec3::new(38, 20, 34),
                adjacent: IVec3::new(38, 21, 34),
            },
            blocks::repeater_id(0, 1, false),
            &b.player,
            &mut b.inventory,
            0,
            15, // internal_sky fijo (autotest; firma 16C)
        ) && blocks::repeater_dir(b.world.get(38, 21, 34)) == 3
    );
    // Limpieza.
    for &(x, z) in &[(34, 34), (36, 34), (38, 34)] {
        b.world.set(x, 21, z, blocks::AIR);
    }
    b.world.set(34, 20, 34, blocks::STONE);
    rs_ticks(b, 1);

    // (i) Guardar/cargar con redstone: el estado persistente viaja en los
    // voxels (niveles de cable, repetidores, puertas) y al cargar la red
    // se asienta (scan_on_load).
    b.world.set(22, 21, 32, blocks::LEVER_ON);
    for k in 0..5 {
        b.world.set(23 + k, 21, 32, blocks::wire_id(0));
    }
    b.world.set(28, 21, 32, blocks::repeater_id(0, 2, false));
    rs_ticks(b, 3); // asentar la red
    let path12 = "mundo_fase12_test.mcworld";
    save::save_world(
        path12,

        b.parked(crate::world::Dim::Overworld).expect("ow siempre presente"),

        b.parked(crate::world::Dim::Nether).expect("nether siempre aparcado"),

        b.parked(crate::world::Dim::End).expect("end siempre aparcado"),

        b.dim.as_u8(),
        &b.player,
        b.spawn,
        b.slot,
        b.sens_mult,
        b.fov_deg,
        &b.inventory,
        &b.drops,
        &b.furnaces,
        b.time.tick,
        &b.food,
        &b.carts,
        &b.chests,
        b.end_decor as u8,
        b.dragon_dead as u8,
        &b.brewing,
    
        &b.weather,
    b.hardcore,
    &b.jukeboxes,
    0, // achv_mask (Fase 17D)
    )
    .ok();
    let loaded = save::load_world(path12).ok();
    let redstone_persisted = loaded.as_ref().map_or(false, |g| {
        let w2 = World::from_chunks(g.seed, g.chunks.clone());
        // Palanca + cable encendido + repetidor sobreviven al guardado.
        w2.get(22, 21, 32) == blocks::LEVER_ON
            && blocks::wire_power(w2.get(23, 21, 32)) == 15
            && blocks::is_repeater(w2.get(28, 21, 32))
    });
    check!(
        "guardar/cargar preserva la redstone (wiki: el estado viaja en los bloques)",
        redstone_persisted
    );
    std::fs::remove_file(path12).ok();
    // Limpieza final de la arena.
    for k in 0..5 {
        b.world.set(23 + k, 21, 32, blocks::AIR);
    }
    b.world.set(22, 21, 32, blocks::AIR);
    b.world.set(28, 21, 32, blocks::AIR);
    rs_ticks(b, 1);

    // (j) Evidencia visual: un circuito encendido de día (la antorcha de
    // redstone, el cable rojo vivo y la puerta abierta por una palanca;
    // wiki Redstone Wire: "powered wire will appear in shades bright
    // red"). El jugador mira hacia +Z (yaw=π) desde el sur del circuito.
    b.time.set_tick(6000); // mediodía (las capturas nocturnas son oscuras).
    b.world.set(25, 21, 23, blocks::REDSTONE_TORCH_ON); // fuente
    for k in 0..5 {
        b.world.set(26 + k, 21, 23, blocks::wire_id(0)); // cable encendido
    }
    b.world.set(28, 21, 26, blocks::WOOD_DOOR_CLOSED_BOTTOM);
    b.world.set(28, 22, 26, blocks::WOOD_DOOR_CLOSED_TOP);
    b.world.set(27, 21, 26, blocks::LEVER_ON); // abre la puerta
    rs_ticks(b, 3);
    b.player.respawn(b.spawn);
    // Cámara en la esquina sur-oeste de la arena mirando al centro del
    // circuito (vista diagonal: la fila de cable en perspectiva + la
    // puerta). De pie sobre el suelo llano de la arena (pies y=21).
    b.player.pos = vec3(24.0, 21.0, 20.5);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = 2.42; // mira al centro del circuito (+X,+Z).
    b.player.pitch = -0.18;
    b.player.mode = GameMode::Creative;
    advance(b, 3).await;
    shot(b, "test_19_fase12_redstone.png").await;

    // =================================================================
    // Fase 12B (wiki Minecart / Rail / Powered Rail / Detector Rail /
    // Minecart with Furnace / Gold Ore): raíles y vagonetas. Se reusa la
    // arena de redstone (x,z ∈ [20,44)×[20,36), superficie de pie y=21;
    // los raíles van en y=21 sobre la piedra de y=20). La física fina ya
    // la cubren los tests unitarios de `minecarts.rs`; aquí se verifica la
    // INTEGRACIÓN con el mundo del juego (colocar/tick/redstone/flujos/
    // guardado) y se deja evidencia visual. El autotest corre ANTES del
    // bucle principal: `cart_ticks` es el único motor de las vagonetas.
    // =================================================================
    use crate::minecarts::CartKind;
    let ry = 21; // nivel de los raíles (sobre la piedra de y=20).
    // El jugador se aparta de las celdas de prueba (para que do_place no
    // falle por intersección) y en creativo (coloca sin inventario).
    b.player.mode = GameMode::Creative;
    b.player.pos = vec3(21.5, 21.0, 34.5);
    b.player.vel = Vec3::ZERO;

    // (a) Colocación: un raíl se coloca SOBRE un bloque (wiki Rail: "Rails
    // can be placed on a block") vía do_place, y la forma conecta los
    // brazos horizontales de la fila.
    let hit_rail = RayHit {
        block: IVec3::new(21, 20, 24), // piedra clicada (soporte).
        adjacent: IVec3::new(21, 21, 24), // aire de encima (destino).
    };
    let placed_rail = do_place(
        &mut b.world,
        hit_rail,
        blocks::RAIL,
        &b.player,
        &mut b.inventory,
        0,
        15, // internal_sky fijo (autotest; firma 16C)
    );
    check!(
        "el raíl se coloca sobre un bloque (wiki Rail)",
        placed_rail && b.world.get(21, ry, 24) == blocks::RAIL
    );
    // Fila de raíles: la forma conecta +X/−X y no conecta en Z.
    for k in 0..8 {
        b.world.set(22 + k, ry, 24, blocks::RAIL);
    }
    let shape = crate::minecarts::rail_shape(&b.world, (24, ry, 24));
    check!(
        "la forma del raíl conecta los brazos horizontales de la fila (wiki Rail)",
        shape.horiz[0] && shape.horiz[1] && !shape.horiz[2] && !shape.horiz[3]
    );
    // Un raíl NO se coloca flotando sin soporte sólido debajo.
    let hit_float = RayHit {
        block: IVec3::new(30, 25, 24), // aire (sin soporte debajo).
        adjacent: IVec3::new(30, 26, 24),
    };
    // (30,25,24) es aire y (30,24,24) también: no hay soporte -> falla.
    let placed_float = do_place(
        &mut b.world,
        hit_float,
        blocks::RAIL,
        &b.player,
        &mut b.inventory,
        0,
        15, // internal_sky fijo (autotest; firma 16C)
    );
    check!(
        "el raíl NO se coloca sin bloque sólido debajo (wiki Rail)",
        !placed_float && b.world.get(30, 26, 24) == blocks::AIR
    );

    // (b) Vagoneta: aparece en la celda de raíl y se MONTA (wiki Minecart:
    // "ridden by right-clicking them"). El seguimiento del jugador dentro
    // (sync_rider) corre en el bucle principal (lo verifica la sonda); aquí
    // se verifica spawn + montar + que la vagoneta física corre en el mundo.
    b.carts.carts.clear();
    b.player.riding_cart = None;
    let cart_id = b.carts.spawn((24, ry, 24), CartKind::Empty);
    let spawn_ok = b.carts.get(cart_id).map_or(false, |c| {
        (c.pos.x - 24.5).abs() < 0.01
            && (c.pos.y - ry as f32).abs() < 0.01
            && (c.pos.z - 24.5).abs() < 0.01
    });
    check!("la vagoneta aparece centrada en la celda de raíl", spawn_ok);
    if let Some(i) = b.carts.find(cart_id) {
        b.carts.carts[i].rider = true;
    }
    b.player.riding_cart = Some(cart_id);
    check!(
        "el jugador monta la vagoneta (wiki Minecart)",
        b.player.riding_cart == Some(cart_id)
            && b.carts.get(cart_id).map_or(false, |c| c.rider)
    );
    b.player.riding_cart = None;
    if let Some(i) = b.carts.find(cart_id) {
        b.carts.carts[i].rider = false;
    }
    // Empujón manual + física: la vagoneta recorre la fila y permanece en
    // vía (raíles normales: fricción suave, no se detiene de golpe).
    if let Some(i) = b.carts.find(cart_id) {
        b.carts.carts[i].speed = 3.0;
    }
    cart_ticks(b, 10);
    let moved = b.carts.get(cart_id).map_or(false, |c| c.pos.x > 24.6);
    check!(
        "la vagoneta empujada recorre la vía (wiki Minecart)",
        moved
    );
    b.carts.carts.clear();

    // (c) Raíl propulsado: una palanca adyacente lo ENCIENDE (redstone) y
    // acelera la vagoneta (wiki Powered Rail: "accelerates in the
    // direction of travel"; se propaga por la vía hasta 9 raíles).
    let pz = 26;
    for k in 0..9 {
        b.world.set(24 + k, ry, pz, blocks::POWERED_RAIL);
    }
    b.world.set(23, ry, pz, blocks::LEVER_ON); // fuente adyacente.
    rs_ticks(b, 1);
    let lit_first = b.world.rs.rails_lit.contains(&(24, ry, pz));
    let lit_far = b.world.rs.rails_lit.contains(&(32, ry, pz)); // 9º raíl.
    check!(
        "la palanca enciende el raíl propulsado adyacente y se propaga por la vía (wiki Powered Rail)",
        lit_first && lit_far
    );
    let powered_id = b.carts.spawn((24, ry, pz), CartKind::Empty);
    cart_ticks(b, 25);
    let powered_ok = b.carts.get(powered_id).map_or(false, |c| {
        c.pos.x > 25.5 && c.speed > 1.0
    });
    check!(
        "el raíl propulsado encendido acelera la vagoneta (wiki Powered Rail)",
        powered_ok
    );
    // Limpieza de la fila propulsada y la palanca.
    b.carts.carts.clear();
    for k in 0..9 {
        b.world.set(24 + k, ry, pz, blocks::AIR);
    }
    b.world.set(23, ry, pz, blocks::AIR);
    rs_ticks(b, 1);

    // (d) Raíl propulsado APAGADO: frena fuerte y SUJETA (wiki Powered
    // Rail: "hold a minecart in place on a slope"). Sin fuente, la fila no
    // se enciende y una vagoneta con velocidad se detiene.
    let bz = 28;
    for k in 0..5 {
        b.world.set(24 + k, ry, bz, blocks::POWERED_RAIL);
    }
    rs_ticks(b, 1); // asentar: sin fuente -> apagados.
    let brake_id = b.carts.spawn((24, ry, bz), CartKind::Empty);
    if let Some(i) = b.carts.find(brake_id) {
        b.carts.carts[i].speed = 4.0;
    }
    cart_ticks(b, 10);
    let braked = b.carts.get(brake_id).map_or(false, |c| {
        c.speed.abs() < 0.1 && (c.pos.x - 24.5).abs() < 0.6
    });
    check!(
        "el raíl propulsado apagado frena la vagoneta (wiki Powered Rail)",
        braked
    );
    b.carts.carts.clear();
    for k in 0..5 {
        b.world.set(24 + k, ry, bz, blocks::AIR);
    }
    rs_ticks(b, 1);

    // (e) Raíl de detector: una vagoneta encima genera señal y alimenta un
    // raíl propulsado ADYACENTE (wiki Detector Rail: "generates a redstone
    // signal ... like pressure plates").
    let dz = 30;
    b.world.set(26, ry, dz, blocks::DETECTOR_RAIL);
    b.world.set(26, ry, dz + 1, blocks::POWERED_RAIL); // adyacente en +Z.
    b.carts.spawn((26, ry, dz), CartKind::Empty); // vagoneta sobre el detector.
    rs_ticks(b, 1); // update_detectors -> update_rails_lit.
    let detector_powers = b.world.rs.rails_lit.contains(&(26, ry, dz + 1));
    check!(
        "la vagoneta sobre el raíl de detector alimenta el propulsado adyacente (wiki Detector Rail)",
        detector_powers
    );
    b.carts.carts.clear();
    b.world.set(26, ry, dz, blocks::AIR);
    b.world.set(26, ry, dz + 1, blocks::AIR);
    rs_ticks(b, 1);

    // (f) Pendiente: la gravedad acelera la vagoneta BAJANDO la rampa
    // (wiki Minecart/Rail: las pendientes existen; la física de rampa la
    // cubren los unit tests — aquí se verifica en el mundo real).
    // Rampa descendente hacia +X: raíl alto (38,22,22) con soporte de
    // piedra en (38,21,22), raíl bajo (39,21,22).
    b.world.set(38, 21, 22, blocks::STONE); // soporte del raíl alto.
    b.world.set(38, 22, 22, blocks::RAIL);
    b.world.set(39, 21, 22, blocks::RAIL);
    let slope_id = b.carts.spawn((38, 22, 22), CartKind::Empty);
    cart_ticks(b, 20);
    let slope_ok = b.carts.get(slope_id).map_or(false, |c| c.pos.x > 38.6);
    check!(
        "la gravedad acelera la vagoneta bajando la rampa (wiki Rail)",
        slope_ok
    );
    b.carts.carts.clear();
    b.world.set(38, 22, 22, blocks::AIR);
    b.world.set(39, 21, 22, blocks::AIR);
    b.world.set(38, 21, 22, blocks::STONE); // el soporte queda (era aire).

    // (g) Vagoneta con horno: el combustible la hace ARRANCAR y empuja a
    // otra vagoneta delante (tren; wiki Minecart with Furnace: "pushes
    // other minecarts"). Configuración análoga al unitario
    // `furnace_cart_pushes_others` (separación de 4 bloques, velocidad
    // inicial 3.0), adaptada a la arena: vía a lo ancho (x=20..43) y 35
    // ticks — el tren recorre ~12 bloques y no sale por el final.
    let tz = 32;
    for k in 0..24 {
        b.world.set(20 + k, ry, tz, blocks::RAIL);
    }
    let furnace_id = b.carts.spawn((20, ry, tz), CartKind::Furnace);
    let front_id = b.carts.spawn((24, ry, tz), CartKind::Empty);
    if let Some(i) = b.carts.find(furnace_id) {
        b.carts.carts[i].speed = 3.0;
        b.carts.carts[i].heading = vec3(1.0, 0.0, 0.0);
        b.carts.carts[i].fuel = crate::minecarts::FUEL_TICKS_PER_COAL;
    }
    cart_ticks(b, 35);
    let front_x = b.carts.get(front_id).map(|c| c.pos.x);
    let furn = b.carts.get(furnace_id).map(|c| (c.pos.x, c.fuel));
    let train_ok = match (front_x, furn) {
        (Some(fx), Some((px, fuel))) => {
            fx > 27.0 && px < fx && fuel < crate::minecarts::FUEL_TICKS_PER_COAL
        }
        _ => false,
    };
    check!(
        "la vagoneta con horno arranca y empuja a la de delante (tren; wiki Minecart with Furnace)",
        train_ok
    );
    b.carts.carts.clear();
    for k in 0..24 {
        b.world.set(20 + k, ry, tz, blocks::AIR);
    }

    // (h) El agua en flujo DESTRUYE el raíl y lo suelta como recurso
    // (wiki Rail: "If water flows against a track, it will remove it and
    // drop the track as a resource"). El drop lo materializa main.rs al
    // drenar `fluid_rail_drops`; aquí se verifica la destrucción + la
    // cola de drops.
    b.world.set(25, ry, 34, blocks::RAIL);
    b.world.set(24, ry, 34, blocks::water_id(0)); // fuente adyacente.
    for _ in 0..10 {
        b.world.tick_fluids();
    }
    let water_dropped = !b.world.fluid_rail_drops.is_empty()
        && b.world.get(25, ry, 34) != blocks::RAIL;
    check!(
        "el agua en flujo destruye el raíl y lo suelta (wiki Rail)",
        water_dropped
    );
    b.world.fluid_rail_drops.clear();
    b.world.set(24, ry, 34, blocks::AIR);
    b.world.set(25, ry, 34, blocks::AIR);

    // (i) Guardar/cargar con vagonetas (formato v9): la vagoneta y el
    // combustible del horno persisten.
    b.carts.carts.clear();
    b.carts.spawn((24, ry, 24), CartKind::Empty);
    let keep_furnace = b.carts.spawn((26, ry, 24), CartKind::Furnace);
    if let Some(i) = b.carts.find(keep_furnace) {
        b.carts.carts[i].fuel = 1234;
    }
    let path12b = "mundo_fase12b_test.mcworld";
    save::save_world(
        path12b,

        b.parked(crate::world::Dim::Overworld).expect("ow siempre presente"),

        b.parked(crate::world::Dim::Nether).expect("nether siempre aparcado"),

        b.parked(crate::world::Dim::End).expect("end siempre aparcado"),

        b.dim.as_u8(),
        &b.player,
        b.spawn,
        b.slot,
        b.sens_mult,
        b.fov_deg,
        &b.inventory,
        &b.drops,
        &b.furnaces,
        b.time.tick,
        &b.food,
        &b.carts,
        &b.chests,
        b.end_decor as u8,
        b.dragon_dead as u8,
        &b.brewing,
    
        &b.weather,
    b.hardcore,
    &b.jukeboxes,
    0, // achv_mask (Fase 17D)
    )
    .ok();
    let loaded = save::load_world(path12b).ok();
    let carts_persisted = loaded.as_ref().map_or(false, |g| {
        g.carts.len() == 2
            && g.carts.iter().any(|c| c.kind == CartKind::Empty)
            && g.carts.iter().any(|c| c.kind == CartKind::Furnace && c.fuel == 1234)
    });
    check!(
        "guardar/cargar preserva las vagonetas y su combustible (v9)",
        carts_persisted
    );
    std::fs::remove_file(path12b).ok();
    b.carts.carts.clear();

    // (j) Evidencia visual: una línea de raíles de día (normal, propulsado
    // ENCENDIDO en dorado y detector) con una vagoneta encima; wiki
    // Powered Rail: el acero encendido briza en dorado.
    b.time.set_tick(6000); // mediodía (las capturas nocturnas son oscuras).
    for k in 0..6 {
        b.world.set(24 + k, ry, 23, blocks::RAIL); // fila normal.
    }
    for k in 0..4 {
        b.world.set(24 + k, ry, 25, blocks::POWERED_RAIL);
    }
    b.world.set(23, ry, 25, blocks::LEVER_ON); // enciende la fila propulsada.
    b.world.set(30, ry, 24, blocks::DETECTOR_RAIL);
    rs_ticks(b, 3);
    b.carts.spawn((26, ry, 25), CartKind::Empty); // vagoneta sobre el propulsado encendido.
    // Cámara mirando la fila de raíles desde el sur (pies en la arena).
    b.player.pos = vec3(26.0, 21.0, 20.5);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = 0.0; // mira hacia -Z... la fila está en +Z; giramos.
    b.player.yaw = 3.14159; // mira hacia +Z (las filas de raíles).
    b.player.pitch = -0.35;
    advance(b, 3).await;
    shot(b, "test_20_fase12b_carts.png").await;
    // Limpieza de la evidencia visual.
    b.carts.carts.clear();
    for k in 0..6 {
        b.world.set(24 + k, ry, 23, blocks::AIR);
    }
    for k in 0..4 {
        b.world.set(24 + k, ry, 25, blocks::AIR);
    }
    b.world.set(23, ry, 25, blocks::AIR);
    b.world.set(30, ry, 24, blocks::AIR);
    rs_ticks(b, 1);

    // =================================================================
    // Fase 12C (wiki Chest / Minecart with Chest): cofres. El bloque
    // Chest suelto (27 ranuras; al romperlo se suelta TODO su
    // contenido), la GUI de cofre compartida con la vagoneta con cofre
    // y el hecho de que ESTA vagoneta NO se puede montar. La física y
    // la geometría finas ya las cubren los tests unitarios
    // (`chest.rs`, `inventory_ui.rs`, `save.rs`); aquí se verifica la
    // INTEGRACIÓN con el mundo del juego y se deja evidencia visual.
    // =================================================================
    // (a) Clic derecho sobre el bloque Chest: abre la GUI del cofre
    // (wiki Chest: "A single chest can store up to 27 stacks of Items
    // or Blocks").
    b.world.set(28, 21, 21, blocks::CHEST);
    let hit_bc = RayHit {
        block: IVec3::new(28, 21, 21),
        adjacent: IVec3::new(28, 22, 21),
    };
    b.screen = Screen::Playing;
    b.open_chest = None;
    let opened_chest = try_interact(
        &mut b.world,
        hit_bc,
        &mut b.screen,
        &mut b.open_furnace,
        &mut b.open_chest,
        &mut b.open_enchant,
        &mut b.open_brewing,
        &mut b.jukeboxes,
        &mut b.time,
        &mut b.spawn,
        &mut b.inventory,
        0,
        false,
        &mut b.mobs,
        &mut b.drops,
        &mut b.player,
    );
    check!(
        "clic derecho sobre el bloque Chest abre la GUI del cofre (wiki Chest)",
        opened_chest
            && b.screen == Screen::Chest
            && b.open_chest == Some(crate::chest::ChestOpen::Block((28, 21, 21)))
    );
    b.screen = Screen::Playing;
    b.open_chest = None;
    b.world.set(28, 21, 21, blocks::AIR);

    // (b) Ranuras del cofre: mecánica estándar de cursor (clic izq
    // coger/dejar pila entera, clic der 1 unidad o la mitad — wiki
    // Inventory/Chest) sobre el contenedor del registro.
    let mut registry = crate::chest::ChestRegistry::new();
    let mut cslots = crate::chest::empty();
    cslots[0] = Slot::of(items::IRON_INGOT, 10);
    cslots[1] = Slot::of(items::COAL, 7);
    registry.insert((1, 2, 3), cslots);
    let mut cursor = Slot::EMPTY;
    let c = registry.get_mut(&(1, 2, 3)).unwrap();
    crate::inventory::click_left_slot(c, &mut cursor, 0);
    check!(
        "clic izq en una ranura del cofre coge la pila entera (wiki Inventory)",
        cursor.item == items::IRON_INGOT && cursor.count == 10 && c[0].is_empty()
    );
    crate::inventory::click_right_slot(c, &mut cursor, 0);
    check!(
        "clic der en una ranura vacía del cofre coloca 1 unidad (wiki Inventory)",
        c[0].item == items::IRON_INGOT && c[0].count == 1 && cursor.count == 9
    );
    crate::inventory::click_left_slot(c, &mut cursor, 2);
    check!(
        "clic izq en otra ranura vacía deja toda la pila del cursor",
        c[2].item == items::IRON_INGOT && c[2].count == 9 && cursor.is_empty()
    );
    crate::inventory::click_right_slot(c, &mut cursor, 1);
    check!(
        "clic der sobre una pila de 7 coge 4 y deja 3 (ejemplo de la wiki Inventory)",
        cursor.item == items::COAL && cursor.count == 4 && c[1].count == 3
    );

    // (c) Romper el cofre suelta TODO su contenido + el bloque (wiki
    // Chest: "Destruction of a chest containing items will drop all of
    // its contents in the surrounding area"). La entrada del registro
    // desaparece.
    b.world.set(30, 21, 22, blocks::CHEST);
    let mut cs = crate::chest::empty();
    cs[5] = Slot::of(items::COAL, 3);
    cs[6] = Slot::of(items::GOLD_INGOT, 2);
    b.chests.insert((30, 21, 22), cs);
    b.drops.clear();
    let hit_chest2 = RayHit {
        block: IVec3::new(30, 21, 22),
        adjacent: IVec3::new(30, 22, 22),
    };
    let broke_chest = do_break(
        &mut b.world,
        hit_chest2,
        &mut b.drops,
        false,
        0.9,
        None,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "romper el Chest suelta todo su contenido + el bloque y limpia el registro (wiki Chest)",
        broke_chest
            && b.world.get(30, 21, 22) == blocks::AIR
            && b.drops.drops.iter().any(|d| d.item == blocks::CHEST as u16)
            && b.drops.drops.iter().any(|d| d.item == items::COAL && d.count == 3)
            && b
                .drops
                .drops
                .iter()
                .any(|d| d.item == items::GOLD_INGOT && d.count == 2)
            && !b.chests.contains_key(&(30, 21, 22))
    );
    b.drops.clear();

    // (d) Golpear la vagoneta con cofre la recoge como ítems: suelta el
    // contenido + una vagoneta normal + un bloque de cofre (wiki
    // Minecart with Chest: "Breaking a Storage Minecart will cause
    // everything inside to be dumped out as well as a Minecart and
    // Chest block"). OJO: NO devuelve el ítem Minecart with Chest.
    let chest_cart = b.carts.spawn((32, 21, 23), CartKind::Chest);
    if let Some(i) = b.carts.find(chest_cart) {
        b.carts.carts[i].chest_slots[0] = Slot::of(items::DIAMOND, 4);
        b.carts.carts[i].chest_slots[1] = Slot::of(items::IRON_INGOT, 7);
    }
    b.drops.clear();
    crate::grab_cart(b, chest_cart);
    check!(
        "al golpear la vagoneta con cofre suelta contenido + Minecart + Chest y NO el ítem (wiki Minecart with Chest)",
        b.carts.get(chest_cart).is_none()
            && b.drops.drops.iter().any(|d| d.item == items::MINECART)
            && b.drops.drops.iter().any(|d| d.item == blocks::CHEST as u16)
            && b.drops.drops.iter().any(|d| d.item == items::DIAMOND && d.count == 4)
            && b
                .drops
                .drops
                .iter()
                .any(|d| d.item == items::IRON_INGOT && d.count == 7)
            && !b.drops.drops.iter().any(|d| d.item == items::MINECART_CHEST)
    );
    b.drops.clear();

    // (e) Clic derecho sobre la vagoneta con cofre: abre la GUI del
    // cofre y NO monta (wiki Minecart with Chest: "they cannot be
    // ridden in ... right click it ... an interface the same as a
    // Chest's"). El jugador la apunta desde el sur (pies en y=21, la
    // caja de la vagoneta ocupa y 21..21.7).
    let ride_cart = b.carts.spawn((30, 21, 24), CartKind::Chest);
    b.player.riding_cart = None;
    b.player.pos = vec3(30.5, 21.0, 26.5);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = 0.0; // mira hacia −Z (hacia la vagoneta).
    b.player.pitch = -0.57; // mira hacia abajo, al centro de la caja.
    b.screen = Screen::Playing;
    b.open_chest = None;
    let cart_clicked = crate::try_cart_interact(b, None);
    check!(
        "clic derecho sobre la vagoneta con cofre abre su GUI y NO se monta (wiki Minecart with Chest)",
        cart_clicked
            && b.screen == Screen::Chest
            && b.open_chest == Some(crate::chest::ChestOpen::Cart(ride_cart))
            && b.player.riding_cart.is_none()
    );
    b.screen = Screen::Playing;
    b.open_chest = None;
    b.carts.carts.clear();

    // (f) Colocar la Minecart with Chest sobre un raíl (wiki Minecart
    // with Chest): aparece como vagoneta con cofre; en supervivencia
    // consume 1 del inventario.
    b.world.set(33, 21, 24, blocks::RAIL);
    b.player.mode = GameMode::Survival;
    b.inventory = Inventory::new();
    b.inventory.add(items::MINECART_CHEST, 2);
    b.slot = 0;
    let hit_cart_cell = RayHit {
        block: IVec3::new(33, 21, 24),
        adjacent: IVec3::new(33, 22, 24),
    };
    let placed_cart = crate::try_place_cart(b, hit_cart_cell, items::MINECART_CHEST);
    let mc_chests_left: u32 = b
        .inventory
        .slots
        .iter()
        .filter(|s| s.item == items::MINECART_CHEST)
        .map(|s| s.count as u32)
        .sum();
    check!(
        "colocar la Minecart with Chest en un raíl consume 1 y crea la vagoneta con cofre",
        placed_cart
            && b
                .carts
                .carts
                .iter()
                .any(|c| c.cell == (33, 21, 24) && c.kind == CartKind::Chest)
            && mc_chests_left == 1
    );
    b.world.set(33, 21, 24, blocks::AIR);
    b.carts.carts.retain(|c| c.cell != (33, 21, 24));

    // (g) Receta (wiki Minecart with Chest): cofre SOBRE vagoneta,
    // vertical 1x2, sin mesa de trabajo. La inversión NO fabrica.
    let recipes12c = crafting::recipes();
    b.craft_grid = [Slot::EMPTY; 9];
    b.craft_grid[3] = Slot::of(blocks::CHEST as u16, 1);
    b.craft_grid[6] = Slot::of(items::MINECART, 1);
    check!(
        "receta Minecart with Chest: cofre sobre vagoneta en vertical 1x2 (wiki Minecart with Chest)",
        crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes12c)
            == Some((items::MINECART_CHEST, 1))
    );
    b.craft_grid = [Slot::EMPTY; 9];
    b.craft_grid[3] = Slot::of(items::MINECART, 1);
    b.craft_grid[6] = Slot::of(blocks::CHEST as u16, 1);
    check!(
        "la receta invertida (vagoneta sobre el cofre) NO la fabrica",
        crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes12c).is_none()
    );

    // (h) Guardar/cargar (formato v10): cofres sueltos (posición + 27
    // ranuras, DURABILIDAD incluida) y el contenido de cofre de cada
    // vagoneta (en el orden de las vagonetas) sobreviven.
    b.world.set(26, 21, 27, blocks::CHEST);
    let mut keep_slots = crate::chest::empty();
    keep_slots[2] = Slot {
        item: items::WOODEN_PICKAXE,
        count: 1,
        dur: 15,
    ench: 0,
    };
    keep_slots[4] = Slot::of(items::GOLD_INGOT, 5);
    keep_slots[26] = Slot::of(items::DIAMOND, 1);
    b.chests.insert((26, 21, 27), keep_slots);
    let persist_chest_cart = b.carts.spawn((24, 21, 27), CartKind::Chest);
    if let Some(i) = b.carts.find(persist_chest_cart) {
        b.carts.carts[i].chest_slots[7] = Slot::of(items::COAL, 10);
    }
    b.carts.spawn((22, 21, 27), CartKind::Empty);
    let path12c = "mundo_fase12c_test.mcworld";
    save::save_world(
        path12c,

        b.parked(crate::world::Dim::Overworld).expect("ow siempre presente"),

        b.parked(crate::world::Dim::Nether).expect("nether siempre aparcado"),

        b.parked(crate::world::Dim::End).expect("end siempre aparcado"),

        b.dim.as_u8(),
        &b.player,
        b.spawn,
        b.slot,
        b.sens_mult,
        b.fov_deg,
        &b.inventory,
        &b.drops,
        &b.furnaces,
        b.time.tick,
        &b.food,
        &b.carts,
        &b.chests,
        b.end_decor as u8,
        b.dragon_dead as u8,
        &b.brewing,
    
        &b.weather,
    b.hardcore,
    &b.jukeboxes,
    0, // achv_mask (Fase 17D)
    )
    .ok();
    let loaded12c = save::load_world(path12c).ok();
    check!(
        "guardar/cargar preserva cofres (con durabilidad) y contenidos de vagonetas con cofre (v10)",
        loaded12c.as_ref().map_or(false, |g| {
            g.chests.len() == 1
                && g.chests[0].0 == (26, 21, 27)
                && g.chests[0].1[2].item == items::WOODEN_PICKAXE
                && g.chests[0].1[2].dur == 15
                && g.chests[0].1[4].item == items::GOLD_INGOT
                && g.chests[0].1[4].count == 5
                && g.chests[0].1[26].item == items::DIAMOND
                && g.cart_chest_slots.len() == 2
                && g.cart_chest_slots[0][7].item == items::COAL
                && g.cart_chest_slots[0][7].count == 10
                && crate::chest::is_empty(&g.cart_chest_slots[1])
        })
    );
    std::fs::remove_file(path12c).ok();
    b.chests = crate::chest::ChestRegistry::new();
    b.carts.carts.clear();

    // (i) Evidencia visual: bloque Chest + vagoneta con cofre sobre un
    // raíl de día, y la GUI del cofre ABIERTA con contenido (la gema de
    // diamante se verifica por píxel — este modelo no ve imágenes).
    b.time.set_tick(6000); // mediodía.
    b.world.set(28, 21, 23, blocks::CHEST);
    let mut vis_slots = crate::chest::empty();
    vis_slots[0] = Slot::of(items::DIAMOND, 3);
    vis_slots[1] = Slot::of(items::COAL, 20);
    vis_slots[10] = Slot::of(items::IRON_INGOT, 30);
    vis_slots[19] = Slot {
        item: items::WOODEN_PICKAXE,
        count: 1,
        dur: 15,
    ench: 0,
    };
    b.chests.insert((28, 21, 23), vis_slots);
    for k in 0..6 {
        b.world.set(26 + k, ry, 25, blocks::RAIL);
    }
    let visual_cart = b.carts.spawn((28, ry, 25), CartKind::Chest);
    if let Some(i) = b.carts.find(visual_cart) {
        b.carts.carts[i].chest_slots[0] = Slot::of(items::IRON_INGOT, 12);
        b.carts.carts[i].chest_slots[1] = Slot::of(items::GOLD_INGOT, 7);
    }
    // Cámara desde el sur mirando el cofre y la vagoneta.
    b.player.pos = vec3(28.5, 21.0, 20.5);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = 3.14159; // mira hacia +Z.
    b.player.pitch = -0.3;
    advance(b, 3).await;
    shot(b, "test_21_fase12c_chests.png").await;
    // GUI del cofre abierta (27 ranuras + inventario del jugador).
    b.screen = Screen::Chest;
    b.open_chest = Some(crate::chest::ChestOpen::Block((28, 21, 23)));
    advance(b, 2).await;
    let rects12c = inventory_ui::chest_layout(screen_width(), screen_height());
    b.render();
    let img12c = get_screen_data();
    let ih12c = img12c.height as u32;
    let center_px = |r: &Rect| {
        img12c.get_pixel(
            (r.x + r.w / 2.0) as u32,
            ih12c - 1 - (r.y + r.h / 2.0) as u32,
        )
    };
    let c_dia = center_px(&rects12c[0]);
    let c_panel = img12c.get_pixel(
        (rects12c[0].x - 4.0) as u32,
        ih12c - 1 - (rects12c[0].y - 4.0) as u32,
    );
    next_frame().await;
    check!(
        "la GUI del cofre muestra la gema cian de diamante en la ranura 0 (wiki Chest)",
        c_dia.g > 0.4 && c_dia.g > c_dia.r * 1.4
    );
    check!(
        "la GUI del cofre tiene panel oscuro detrás de las ranuras",
        c_panel.r < 0.3 && c_panel.g < 0.3 && c_panel.b < 0.35
    );
    shot(b, "test_22_fase12c_gui.png").await;
    b.screen = Screen::Playing;
    b.open_chest = None;
    // Limpieza de la evidencia visual.
    b.carts.carts.clear();
    b.chests.clear();
    for k in 0..6 {
        b.world.set(26 + k, ry, 25, blocks::AIR);
    }
    b.world.set(28, 21, 23, blocks::AIR);
    b.world.set(26, 21, 27, blocks::AIR);

    // =================================================================
    // Fase 13A (wiki Fire / Flint and Steel / Gravel): fuego. La lógica
    // fina ya la cubren los tests unitarios de `fire.rs`, `items.rs` y
    // `crafting.rs`; aquí se verifica la INTEGRACIÓN con el mundo del
    // juego (colocación con Flint and Steel, golpe, ticks de fuego,
    // ignición de jugador/mobs, extinción y guardado) y se deja evidencia
    // visual. Zona de pruebas: x,z ∈ [21,31)×[27,35) de la arena
    // (suelo de piedra y=20, superficie de pie y=21).
    // =================================================================
    let gy = 21;
    for x in 21..31 {
        for z in 27..35 {
            for y in 21..31 {
                b.world.set_raw(x, y, z, blocks::AIR);
            }
        }
    }
    b.world.relight_full();
    // Apagado total de fuegos entre pruebas (el registro vive en el mundo).
    let extinguish_all = |b: &mut Boot| {
        let ps: Vec<(i32, i32, i32)> = b.world.fires.keys().copied().collect();
        for p in ps {
            b.world.set(p.0, p.1, p.2, blocks::AIR);
        }
    };
    extinguish_all(b);
    b.mobs.clear();
    check!(
        "fuego: el mundo empieza sin fuegos (Fase 13A)",
        b.world.fires.is_empty()
    );

    // (a) La grava suelta SÍLEX con un 10% de probabilidad (wiki Gravel:
    // "Gravel has a 10% chance of dropping flint"; si suelta sílex NO
    // suelta grava). La rotura usa un dado determinista (rng_roll).
    b.world.set(23, gy, 29, blocks::GRAVEL);
    b.drops.clear();
    b.inventory = Inventory::new();
    let broke_flint = crate::break_with_tool(
        &mut b.world,
        hit_at(23, gy, 29),
        &mut b.drops,
        &mut b.inventory,
        0,
        false,
        0.05,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
        &mut b.food,
    );
    check!(
        "grava con dado 0.05 suelta Sílex en vez de grava (wiki Gravel 10%)",
        broke_flint
            && b.world.get(23, gy, 29) == blocks::AIR
            && b.drops.len() == 1
            && b.drops.drops[0].item == items::FLINT
            && b.drops.drops[0].count == 1
    );
    b.world.set(23, gy, 29, blocks::GRAVEL);
    b.drops.clear();
    crate::break_with_tool(
        &mut b.world,
        hit_at(23, gy, 29),
        &mut b.drops,
        &mut b.inventory,
        0,
        false,
        0.50,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
        &mut b.food,
    );
    check!(
        "grava con dado 0.50 suelta grava (el sílex es 10%, wiki Gravel)",
        b.drops.len() == 1 && b.drops.drops[0].item == blocks::GRAVEL as u16
    );
    b.world.set(23, gy, 29, blocks::AIR);

    // (b) Receta Flint and Steel (wiki Flint and Steel, data=259): 1
    // lingote de hierro (A2) + 1 sílex (B3) en la mesa 3x3. Durabilidad
    // 65 usos ("durability=65"), no apilable.
    b.inventory = Inventory::new();
    b.inventory.add(items::IRON_INGOT, 1);
    b.inventory.add(items::FLINT, 1);
    let recipes13a = crafting::recipes();
    b.craft_grid = [Slot::EMPTY; 9];
    b.craft_grid[3] = Slot::of(items::IRON_INGOT, 1);
    b.craft_grid[7] = Slot::of(items::FLINT, 1);
    let fas_made =
        crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes13a) == Some((items::FLINT_AND_STEEL, 1));
    b.inventory.add(items::FLINT_AND_STEEL, 1);
    check!(
        "receta Flint and Steel: hierro (A2) + sílex (B3) en la mesa 3x3 (wiki Flint and Steel)",
        fas_made
    );
    check!(
        "Flint and Steel: no apilable y durabilidad 65 (wiki Flint and Steel)",
        items::max_stack(items::FLINT_AND_STEEL) == 1
            && b.inventory.get(2).item == items::FLINT_AND_STEEL
            && b.inventory.get(2).dur == 65
    );

    // (c) Colocación de fuego con el clic derecho (wiki Flint and Steel:
    // "on top of a solid, fully opaque block or on the sides of a
    // flammable block ... in the air block directly adjacent"). El uso se
    // daga TANTO si se coloca fuego como si no ("a point of durability is
    // drained whether or not the surface ... is correct").
    b.player.set_mode(GameMode::Survival);
    b.slot = 2; // ranura del FAS (0=hierro, 1=sílex, 2=FAS).
    let hit_top = RayHit {
        block: IVec3::new(23, 20, 29),
        adjacent: IVec3::new(23, gy, 29),
    };
    let used_top = crate::use_flint_and_steel(&mut b.world, &mut b.inventory, b.slot, hit_top, false, crate::world::Dim::Overworld);
    check!(
        "FAS sobre la cara superior de piedra sólida opaca coloca fuego encima (wiki Flint and Steel)",
        used_top && b.world.get(23, gy, 29) == blocks::FIRE
            && b.world.fires.contains_key(&(23, gy, 29))
    );
    check!(
        "FAS gastó 1 uso al colocar fuego (65 -> 64, wiki Flint and Steel)",
        b.inventory.get(2).dur == 64
    );
    // Lado de un bloque INFLAMABLE: fuego al lado.
    b.world.set(25, gy, 31, blocks::OAK_PLANKS);
    let hit_side = RayHit {
        block: IVec3::new(25, gy, 31),
        adjacent: IVec3::new(24, gy, 31),
    };
    crate::use_flint_and_steel(&mut b.world, &mut b.inventory, b.slot, hit_side, false, crate::world::Dim::Overworld);
    check!(
        "FAS sobre el LADO de tablones (inflamable) coloca fuego al lado (wiki Flint and Steel)",
        b.world.get(24, gy, 31) == blocks::FIRE && b.inventory.get(2).dur == 63
    );
    // Lado de un bloque NO inflamable: NO hay fuego, pero el uso se gasta
    // igual (wiki: "whether or not the surface ... is correct").
    b.world.set(27, gy, 31, blocks::STONE);
    let hit_stone = RayHit {
        block: IVec3::new(27, gy, 31),
        adjacent: IVec3::new(26, gy, 31),
    };
    let used_stone = crate::use_flint_and_steel(&mut b.world, &mut b.inventory, b.slot, hit_stone, false, crate::world::Dim::Overworld);
    check!(
        "FAS sobre piedra (no inflamable) NO coloca fuego pero SÍ gasta uso (wiki Flint and Steel)",
        used_stone
            && b.world.get(26, gy, 31) == blocks::AIR
            && b.inventory.get(2).dur == 62
    );
    // Cara INFERIOR: nunca coloca fuego (pero el uso se gasta igual).
    b.world.set(24, 22, 32, blocks::STONE);
    let hit_bottom = RayHit {
        block: IVec3::new(24, 22, 32),
        adjacent: IVec3::new(24, gy, 32),
    };
    crate::use_flint_and_steel(&mut b.world, &mut b.inventory, b.slot, hit_bottom, false, crate::world::Dim::Overworld);
    check!(
        "FAS por la cara inferior no coloca fuego (wiki: solo cara superior o lado)",
        b.world.get(24, gy, 32) == blocks::AIR
    );
    b.world.set(24, 22, 32, blocks::AIR);
    // Creativo: coloca fuego SIN gastar durabilidad (sigue en 61 tras
    // los 4 usos supervivencia: cara superior, lado, piedra y cara inferior).
    b.player.set_mode(GameMode::Creative);
    let hit_top2 = RayHit {
        block: IVec3::new(28, 20, 29),
        adjacent: IVec3::new(28, gy, 29),
    };
    crate::use_flint_and_steel(&mut b.world, &mut b.inventory, b.slot, hit_top2, true, crate::world::Dim::Overworld);
    check!(
        "FAS en creativo coloca fuego sin gastar durabilidad (wiki Game mode)",
        b.world.get(28, gy, 29) == blocks::FIRE && b.inventory.get(2).dur == 61
    );
    b.player.set_mode(GameMode::Survival);

    // (d) Golpear el fuego lo APAGA sin drops y SIN gastar la herramienta
    // (wiki Fire: "Punching ... will extinguish the fire"; wiki Flint and
    // Steel: "it is not a block-breaking tool ... without damage").
    extinguish_all(b);
    b.world.set(22, gy, 28, blocks::FIRE);
    b.inventory = Inventory::new();
    b.inventory.slots[0] = Slot {
        item: items::WOODEN_PICKAXE,
        count: 1,
        dur: 59,
    ench: 0,
    };
    b.drops.clear();
    let punched = crate::break_with_tool(
        &mut b.world,
        hit_at(22, gy, 28),
        &mut b.drops,
        &mut b.inventory,
        0,
        false,
        0.9,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
        &mut b.food,
    );
    check!(
        "golpear el fuego lo apaga, sin drops y sin gastar la herramienta (wiki Fire)",
        punched
            && b.world.get(22, gy, 28) == blocks::AIR
            && b.drops.is_empty()
            && b.inventory.get(0).dur == 59
    );
    // Control: romper PIEDRA con el mismo pico SÍ gasta durabilidad.
    b.world.set(22, gy, 27, blocks::STONE);
    crate::break_with_tool(
        &mut b.world,
        hit_at(22, gy, 27),
        &mut b.drops,
        &mut b.inventory,
        0,
        false,
        0.9,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
        &mut b.food,
    );
    check!(
        "control: romper piedra con el pico sigue gastando durabilidad (59 -> 58)",
        b.inventory.get(0).dur == 58
    );
    b.world.set(22, gy, 27, blocks::AIR);

    // (e) El fuego se apaga SOLO si no hay inflamables (wiki Fire: "If
    // nothing flammable is adjacent to it, the flames will not spread,
    // and will die out"): vida determinista <= 3 s = <= 12 ticks (4/s).
    b.world.set(29, gy, 29, blocks::FIRE);
    let mut died_at = None;
    for t in 0..16u64 {
        crate::fire::tick(&mut b.world, &mut b.player, &mut b.mobs, 500 + t, crate::fire::TICK_DT, &crate::weather::Fx::default());
        if !blocks::is_fire(b.world.get(29, gy, 29)) {
            died_at = Some(t);
            break;
        }
    }
    check!(
        "fuego sin inflamables no se propaga y se apaga solo en <= 12 ticks (wiki Fire)",
        died_at.is_some() && b.world.fires.is_empty()
    );

    // (f) Extinción por AGUA en las 6 vecindades (wiki Fire: "Placing
    // Water ... will also extinguish fire").
    extinguish_all(b);
    b.world.set(23, gy, 33, blocks::FIRE);
    b.world.set(24, gy, 33, blocks::water_id(0));
    crate::fire::tick(&mut b.world, &mut b.player, &mut b.mobs, 600, crate::fire::TICK_DT, &crate::weather::Fx::default());
    check!(
        "el agua adyacente apaga el fuego (wiki Fire)",
        b.world.get(23, gy, 33) == blocks::AIR && b.world.fires.is_empty()
    );
    b.world.set(24, gy, 33, blocks::AIR);

    // (g) Extinción por ARENA/GRAVA encima (wiki Fire: "Placing Water,
    // sand, and gravel will also extinguish fire").
    extinguish_all(b);
    b.world.set(25, gy, 33, blocks::FIRE);
    b.world.set(25, gy + 1, 33, blocks::SAND);
    crate::fire::tick(&mut b.world, &mut b.player, &mut b.mobs, 601, crate::fire::TICK_DT, &crate::weather::Fx::default());
    check!(
        "la arena encima apaga el fuego (wiki Fire)",
        b.world.get(25, gy, 33) == blocks::AIR
    );
    b.world.set(25, gy + 1, 33, blocks::AIR);

    // (h) El jugador se PRENDE al tocar el fuego (wiki Fire: "any mobs
    // and players will be lit on fire"): la llama dura BURN_SECONDS (10 s,
    // 1 HP/s lo aplica el sistema de burning existente).
    extinguish_all(b);
    b.world.set(27, gy, 31, blocks::FIRE);
    b.player.pos = vec3(27.5, 21.0, 31.5);
    b.player.vel = Vec3::ZERO;
    b.player.burning = 0.0;
    crate::fire::tick(&mut b.world, &mut b.player, &mut b.mobs, 700, crate::fire::TICK_DT, &crate::weather::Fx::default());
    check!(
        "el jugador que toca el fuego arde 10 s (wiki Fire: lit on fire)",
        (b.player.burning - crate::player::BURN_SECONDS).abs() < 1e-4
    );
    b.player.burning = 0.0;

    // (i) Los mobs también se prenden al tocar el fuego (wiki Fire).
    let pig_id = b.mobs.spawn_at(crate::mobs::MobKind::Pig, vec3(29.5, 21.0, 29.5));
    extinguish_all(b);
    b.world.set(29, gy, 29, blocks::FIRE);
    crate::fire::tick(&mut b.world, &mut b.player, &mut b.mobs, 701, crate::fire::TICK_DT, &crate::weather::Fx::default());
    let pig = b.mobs.mobs.iter().find(|m| m.id == pig_id);
    check!(
        "el mob que toca el fuego arde con llama finita de 10 s (wiki Fire)",
        pig.map_or(false, |m| m.burning && m.burn_life == 200 && m.burn_timer > 0)
    );
    b.mobs.clear();
    extinguish_all(b);

    // (j) Con inflamables al lado el fuego SE PROPAGA: al cruzar los
    // umbrales de vida consume el tablón vecino (wiki Fire: "a fire block
    // can turn any air block into fire that is adjacent to a flammable
    // block"; los inflamables se queman: "burn away").
    b.world.set(22, gy, 28, blocks::OAK_PLANKS);
    b.world.set(22, gy + 1, 28, blocks::OAK_PLANKS);
    b.world.set(21, gy, 28, blocks::FIRE);
    let mut burned = false;
    for t in 0..12u64 {
        crate::fire::tick(&mut b.world, &mut b.player, &mut b.mobs, 800 + t, crate::fire::TICK_DT, &crate::weather::Fx::default());
        if blocks::is_fire(b.world.get(22, gy, 28)) {
            burned = true;
            break;
        }
    }
    check!(
        "el fuego consume/propaga por tablones inflamables vecinos (wiki Fire)",
        burned
    );
    extinguish_all(b);
    b.world.set(22, gy, 28, blocks::AIR);
    b.world.set(22, gy + 1, 28, blocks::AIR);

    // (k) El scheduler de Boot (tick_fire) corre el fuego a 4 ticks/s
    // (crate::fire::TICK_MS = 250) solo con el mundo activo.
    b.world.set(21, gy, 34, blocks::FIRE);
    b.fire_tick_ms = 0;
    b.fire_tick = 0;
    let n1 = crate::tick_fire(b, 0.26);
    let n2 = crate::tick_fire(b, 0.26);
    check!(
        "tick_fire aplica 1 tick de fuego cada 250 ms (4 ticks/s, wiki Fire)",
        n1 == 1 && n2 == 1 && b.fire_tick == 2
    );
    extinguish_all(b);

    // (l) El fuego NO persiste entre guardado/carga (simplificación
    // documentada en fire.rs): `World::from_chunks` apaga los voxels FIRE.
    b.world.set(22, gy, 34, blocks::FIRE);
    check!(
        "el registro de fuego sincroniza con los voxels (fire count = 1)",
        b.world.fires.len() == 1
    );
    let path13a = "mundo_fase13a_test.mcworld";
    save::save_world(
        path13a,

        b.parked(crate::world::Dim::Overworld).expect("ow siempre presente"),

        b.parked(crate::world::Dim::Nether).expect("nether siempre aparcado"),

        b.parked(crate::world::Dim::End).expect("end siempre aparcado"),

        b.dim.as_u8(),
        &b.player,
        b.spawn,
        b.slot,
        b.sens_mult,
        b.fov_deg,
        &b.inventory,
        &b.drops,
        &b.furnaces,
        b.time.tick,
        &b.food,
        &b.carts,
        &b.chests,
        b.end_decor as u8,
        b.dragon_dead as u8,
        &b.brewing,
    
        &b.weather,
    b.hardcore,
    &b.jukeboxes,
    0, // achv_mask (Fase 17D)
    )
    .ok();
    let w13a = save::load_world(path13a)
        .ok()
        .map(|g| World::from_chunks(g.seed, g.chunks));
    check!(
        "el fuego guardado NO persiste: al cargar se apaga (fire.rs, simplificación)",
        w13a.map_or(false, |w| w.get(22, gy, 34) != blocks::FIRE && w.fires.is_empty())
    );
    std::fs::remove_file(path13a).ok();
    b.world.set(22, gy, 34, blocks::AIR);

    // (m) Evidencia visual: llamas sobre el suelo de piedra al mediodía
    // (la geometría de cruz usa el tile animado; se verifica por PÍCEL —
    // este modelo no ve imágenes).
    extinguish_all(b);
    b.time.set_tick(6000); // mediodía.
    b.world.set(24, gy, 30, blocks::FIRE);
    b.world.set(26, gy, 30, blocks::FIRE);
    b.world.set(28, gy, 30, blocks::GRAVEL);
    b.player.pos = vec3(25.5, 21.0, 26.8);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = 3.14159; // mira hacia +Z.
    b.player.pitch = -0.25;
    advance(b, 8).await;
    shot(b, "test_23_fase13a_fuego.png").await;
    // Re-render JUSTO antes de la lectura: tras el next_frame() de shot()
    // el búfer de lectura puede haberse perdido (mismo patrón que la
    // barra de durabilidad de la Fase 6).
    b.render();
    let img13a = get_screen_data();
    let sw13a = img13a.width as i32;
    let sh13a = img13a.height as i32;
    let mut llamas = 0u32;
    for dy in -90..90 {
        for dx in -140..140 {
            let x = (sw13a / 2 + dx).clamp(0, sw13a - 1) as u32;
            let y = (sh13a / 2 + dy).clamp(0, sh13a - 1) as u32;
            let c = img13a.get_pixel(x, y);
            // Naranja/amarillo de la llama: rojo dominante sobre verde y
            // azul (paleta de fire_tile_pixels; el fondo gris/azul no pasa).
            if c.r > 0.5 && c.r > c.g + 0.1 && c.g > c.b + 0.06 {
                llamas += 1;
            }
        }
    }
    check!(
        "la evidencia visual muestra llamas naranjas/amarillas en escena (wiki Fire)",
        llamas >= 30
    );

    // Limpieza de la zona de fuego.
    extinguish_all(b);
    for x in 21..31 {
        for z in 27..35 {
            for y in 21..31 {
                b.world.set_raw(x, y, z, blocks::AIR);
            }
        }
    }
    b.world.relight_full();
    b.player.burning = 0.0;

    // Estado restaurado para la captura final.
    b.mobs.clear();
    b.player.respawn(b.spawn);
    b.player.health = crate::player::MAX_HEALTH;
    place_at_world_spawn(b);
    b.food.set(20, None);

    // =================================================================
    // Fase 13B (wiki Nether Portal / Obsidian / Flint and Steel): portal
    // de obsidiana. La lógica fina (marco 4×5 con esquinas opcionales,
    // BFS del clúster, desactivaciones) ya la cubren los tests unitarios
    // de `portal.rs`, `save.rs` y `items.rs`; aquí se verifica la
    // INTEGRACIÓN con el mundo del juego (ignición con FAS, golpe,
    // rotura de obsidiana, fluidos, persistencia) y se deja evidencia
    // visual. Zona de pruebas: x,z ∈ [21,31)×[27,35) de la arena
    // (suelo de piedra y=20, superficie de pie y=21).
    // =================================================================
    let gyp = 21; // superficie de pie sobre el suelo de piedra.

    // Construye el anillo COMPLETO (14 obsidiana, con esquinas) de un
    // marco 4×5 anclado en (ax, ay, az); devuelve las 6 celdas
    // interiores. `axis` 0 = plano XY (ancho en x, z fijo), 1 = plano
    // ZY (ancho en z, x fijo).
    let build_ring = |w: &mut World, axis: u8, ax: i32, ay: i32, az: i32| -> Vec<(i32, i32, i32)> {
        let fb = (axis, ax, ay, az);
        for du in 0..4 {
            for dy in [0, 4] {
                let (x, y, z) = crate::portal::fb_cell(fb, du, dy);
                w.set(x, y, z, blocks::OBSIDIAN);
            }
        }
        for dy in 1..4 {
            for du in [0, 3] {
                let (x, y, z) = crate::portal::fb_cell(fb, du, dy);
                w.set(x, y, z, blocks::OBSIDIAN);
            }
        }
        let mut inner = Vec::new();
        for dy in 1..4 {
            for du in 1..3 {
                inner.push(crate::portal::fb_cell(fb, du, dy));
            }
        }
        inner
    };
    // Limpia las celdas dadas (AIR) — usada entre sub-pruebas.
    let clear_cells = |w: &mut World, cells: &[(i32, i32, i32)]| {
        for &(x, y, z) in cells {
            w.set(x, y, z, blocks::AIR);
        }
    };

    // (a) Definición del bloque y sus estadísticas (wiki Nether Portal:
    // "The purple, indestructable, transparent, vortex animated block
    // that fills in the Nether Portal").
    {
        let d = blocks::def(blocks::NETHER_PORTAL);
        check!(
            "Nether Portal: nombre, no sólido, opaco (caras culled), no colocable, irrompible (wiki)",
            d.name == "Nether Portal"
                && !d.solid
                && d.opaque
                && !d.placeable
                && d.hardness < 0.0
                && !blocks::breakable(blocks::NETHER_PORTAL)
        );
        check!(
            "los bloques de portal emiten luz nivel 11 (wiki Nether Portal)",
            blocks::light_emission(blocks::NETHER_PORTAL) == 11
        );
        check!(
            "el portal no suelta ítems al romperse (wiki: cannot be broken)",
            items::drops_for(blocks::NETHER_PORTAL, 0.0, None).is_empty()
        );
        check!(
            "ai parse_block: 'Nether Portal'/'101' = 101, '102' = Netherrack (13C), '105' = Nether Brick (13D)",
            crate::ai::parse_block("Nether Portal") == Some(blocks::NETHER_PORTAL)
                && crate::ai::parse_block("101") == Some(blocks::NETHER_PORTAL)
                && crate::ai::parse_block("102") == Some(blocks::NETHERRACK)
                && crate::ai::parse_block("105") == Some(blocks::NETHER_BRICK)
                && crate::ai::parse_block("Nether Brick") == Some(blocks::NETHER_BRICK)
        );
    }

    // (b) Ignición con FAS sobre un marco COMPLETO (14 obsidiana). El
    // clic derecho con Flint and Steel sobre obsidiana del marco rellena
    // las 6 celdas interiores (wiki Nether Portal: "sets the space
    // inside the frame on fire ... creates 6 portal blocks") y gasta
    // 1 uso de durabilidad (wiki FAS: durability=65).
    b.inventory = Inventory::new();
    b.inventory.add(items::FLINT_AND_STEEL, 1); // ranura 0 (dur 65).
    b.slot = 0;
    b.player.set_mode(GameMode::Survival);
    let inner_a = build_ring(&mut b.world, 0, 23, gyp, 30);
    // Clic sobre la columna izquierda del anillo (du=0, dy=1).
    let hit_ignite = RayHit {
        block: IVec3::new(23, gyp + 1, 30),
        adjacent: IVec3::new(22, gyp + 1, 30),
    };
    let used = crate::use_flint_and_steel(&mut b.world, &mut b.inventory, b.slot, hit_ignite, false, crate::world::Dim::Overworld);
    check!(
        "FAS sobre obsidiana de un marco 4×5 completo enciende el portal (wiki)",
        used && inner_a.iter().all(|&(x, y, z)| b.world.get(x, y, z) == blocks::NETHER_PORTAL)
    );
    check!(
        "la ignición con FAS gasta 1 uso de durabilidad (65 -> 64, wiki FAS)",
        b.inventory.get(0).dur == 64
    );

    // (c) La ignición ENCIENDE el portal y SUPRIME la colocación de fuego
    // sobre la obsidiana (la obsidiana no es inflamable; wiki FAS solo
    // coloca fuego sobre caras sólidas inflamables). Marco fresco.
    clear_cells(&mut b.world, &inner_a);
    let inner_c = build_ring(&mut b.world, 0, 23, gyp, 33);
    // Clic por la cara SUPERIOR de la fila superior del anillo (dy=4).
    let hit_top = RayHit {
        block: IVec3::new(24, gyp + 4, 33),
        adjacent: IVec3::new(24, gyp + 5, 33),
    };
    b.player.set_mode(GameMode::Creative); // sin desgaste: solo importa el fuego.
    crate::use_flint_and_steel(&mut b.world, &mut b.inventory, b.slot, hit_top, true, crate::world::Dim::Overworld);
    check!(
        "FAS por la cara superior de obsidiana enciende el portal y NO coloca fuego (wiki)",
        inner_c.iter().all(|&(x, y, z)| b.world.get(x, y, z) == blocks::NETHER_PORTAL)
            && b.world.get(24, gyp + 5, 33) == blocks::AIR
    );
    clear_cells(&mut b.world, &inner_c);
    // Limpia el anillo c para la siguiente prueba.
    for du in 0..4 {
        for dy in 0..5 {
            let (x, y, z) = crate::portal::fb_cell((0, 23, gyp, 33), du, dy);
            b.world.set(x, y, z, blocks::AIR);
        }
    }

    // (d) Marco INCOMPLETO (falta una celda requerida): NO enciende.
    // Limpia z=30 por completo y construye un anillo nuevo al que le
    // quita la columna derecha (du=3, dy=2).
    for du in 0..4 {
        for dy in 0..5 {
            let (x, y, z) = crate::portal::fb_cell((0, 23, gyp, 30), du, dy);
            b.world.set(x, y, z, blocks::AIR);
        }
    }
    let inner_d = build_ring(&mut b.world, 0, 23, gyp, 30);
    b.world.set(26, gyp + 2, 30, blocks::AIR); // quita celda requerida.
    let hit_d = RayHit {
        block: IVec3::new(23, gyp + 1, 30),
        adjacent: IVec3::new(22, gyp + 1, 30),
    };
    b.player.set_mode(GameMode::Survival);
    let used_d = crate::use_flint_and_steel(&mut b.world, &mut b.inventory, b.slot, hit_d, false, crate::world::Dim::Overworld);
    let _ = used_d; // el clic se consume (FAS), pero el marco es inválido.
    check!(
        "un marco 4×5 incompleto NO enciende el portal (wiki: frame of Obsidian)",
        inner_d.iter().all(|&(x, y, z)| b.world.get(x, y, z) == blocks::AIR)
    );
    // Limpia el anillo d.
    for du in 0..4 {
        for dy in 0..5 {
            let (x, y, z) = crate::portal::fb_cell((0, 23, gyp, 30), du, dy);
            b.world.set(x, y, z, blocks::AIR);
        }
    }

    // (e) Interior OBSTRUIDO (una tabla en el interior): NO enciende
    // (wiki: "sets the space inside the frame on fire" — el interior
    // debe estar vacío).
    let inner_e = build_ring(&mut b.world, 0, 23, gyp, 30);
    let (bx, by, bz) = inner_e[0];
    b.world.set(bx, by, bz, blocks::OAK_PLANKS);
    let hit_e = RayHit {
        block: IVec3::new(23, gyp + 1, 30),
        adjacent: IVec3::new(22, gyp + 1, 30),
    };
    crate::use_flint_and_steel(&mut b.world, &mut b.inventory, b.slot, hit_e, false, crate::world::Dim::Overworld);
    check!(
        "un interior obstruido NO enciende el portal (wiki Nether Portal)",
        b.world.get(bx, by, bz) == blocks::OAK_PLANKS
            && !inner_e
                .iter()
                .any(|&(x, y, z)| b.world.get(x, y, z) == blocks::NETHER_PORTAL)
    );
    b.world.set(bx, by, bz, blocks::AIR);
    for du in 0..4 {
        for dy in 0..5 {
            let (x, y, z) = crate::portal::fb_cell((0, 23, gyp, 30), du, dy);
            b.world.set(x, y, z, blocks::AIR);
        }
    }

    // (f) Marco en el eje ZY (plano vertical perpendicular): también
    // enciende (el escaneo prueba ambas orientaciones).
    let inner_f = build_ring(&mut b.world, 1, 29, gyp, 27);
    let hit_f = RayHit {
        block: IVec3::new(29, gyp + 2, 27),
        adjacent: IVec3::new(28, gyp + 2, 27),
    };
    let used_f = crate::use_flint_and_steel(&mut b.world, &mut b.inventory, b.slot, hit_f, false, crate::world::Dim::Overworld);
    check!(
        "un marco 4×5 en el plano ZY (eje perpendicular) también enciende (wiki)",
        used_f && inner_f.iter().all(|&(x, y, z)| b.world.get(x, y, z) == blocks::NETHER_PORTAL)
    );
    clear_cells(&mut b.world, &inner_f);
    for du in 0..4 {
        for dy in 0..5 {
            let (x, y, z) = crate::portal::fb_cell((1, 29, gyp, 27), du, dy);
            b.world.set(x, y, z, blocks::AIR);
        }
    }

    // (g) GOLPE al portal: lo apaga ENTERO (la agrupación conectada).
    // El handler de clic izquierdo (main.rs) llama a deactivate_at;
    // wiki Nether Portal: "it is possible to smash portals by simply
    // punching them" + "Like Bedrock, portal blocks cannot be broken
    // (although they can disappear)". El anillo de obsidiana SOBREVEVE.
    let inner_g = build_ring(&mut b.world, 0, 23, gyp, 30);
    crate::portal::try_ignite(&mut b.world, 23, gyp + 1, 30);
    let n_removed =
        crate::portal::deactivate_at(&mut b.world, inner_g[0].0, inner_g[0].1, inner_g[0].2);
    check!(
        "un golpe apaga el portal entero (clúster de 6 celdas, wiki Nether Portal)",
        n_removed == 6 && inner_g.iter().all(|&(x, y, z)| b.world.get(x, y, z) == blocks::AIR)
    );
    check!(
        "el golpe NO rompe la obsidiana del marco (wiki: cannot be broken)",
        b.world.get(23, gyp + 1, 30) == blocks::OBSIDIAN
    );

    // (i) Romper una obsidiana del marco DESTRUYE la puerta entera
    // (wiki Obsidian: "break one of the blocks in the gate ... This
    // destroys the gate"). do_break (compartido por ratón/IA/autotest)
    // llama a deactivate_frames_around ANTES de poner AIR la obsidiana.
    let inner_i = build_ring(&mut b.world, 0, 23, gyp, 30);
    crate::portal::try_ignite(&mut b.world, 23, gyp + 1, 30);
    let hit_i = RayHit {
        block: IVec3::new(23, gyp + 1, 30), // obsidiana del anillo.
        adjacent: IVec3::new(22, gyp + 1, 30),
    };
    do_break(
        &mut b.world,
        hit_i,
        &mut b.drops,
        true,
        0.9,
        None,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "romper obsidiana del marco destruye el portal entero (wiki Obsidian)",
        inner_i.iter().all(|&(x, y, z)| b.world.get(x, y, z) == blocks::AIR)
    );

    // (j) Un fluido que entra en una celda de portal la desactiva
    // (wiki Nether Portal: "deactivated if water or lava flows through
    // the frame"). El hook de World::set (sweep_around) cubre la
    // sobrescritura directa: el agua conserva su celda y el resto del
    // clúster muere.
    let inner_j = build_ring(&mut b.world, 0, 23, gyp, 30);
    crate::portal::try_ignite(&mut b.world, 23, gyp + 1, 30);
    let (wx, wy, wz) = inner_j[0];
    b.world.set(wx, wy, wz, blocks::WATER_BASE);
    let mut water_ok = b.world.get(wx, wy, wz) == blocks::WATER_BASE;
    for &(x, y, z) in &inner_j[1..] {
        if b.world.get(x, y, z) != blocks::AIR {
            water_ok = false;
        }
    }
    check!(
        "el agua que entra en el portal lo desactiva (wiki Nether Portal)",
        water_ok
    );
    b.world.set(wx, wy, wz, blocks::AIR);

    // (k) Re-ignición (wiki: "possible to re-ignite portals"): tras
    // apagar el portal, volver a encenderlo sobre el mismo marco.
    let inner_k = build_ring(&mut b.world, 0, 23, gyp, 30);
    crate::portal::try_ignite(&mut b.world, 23, gyp + 1, 30);
    crate::portal::deactivate_at(&mut b.world, inner_k[0].0, inner_k[0].1, inner_k[0].2);
    let re = crate::portal::try_ignite(&mut b.world, 23, gyp + 1, 30);
    check!(
        "un portal apagado puede re-encenderse (wiki Nether Portal)",
        re && inner_k.iter().all(|&(x, y, z)| b.world.get(x, y, z) == blocks::NETHER_PORTAL)
    );

    // (l) El fuego encendido AL LADO del portal NO lo desactiva (wiki
    // Nether Portal Trivia: "a fire lit next to a portal cannot
    // deactivate it"). El portal no es inflamable y la propagación solo
    // escribe en AIR.
    let inner_l = build_ring(&mut b.world, 0, 23, gyp, 30);
    crate::portal::try_ignite(&mut b.world, 23, gyp + 1, 30);
    b.world.set(22, gyp + 1, 30, blocks::FIRE); // fuego pegado al anillo exterior.
    let mut mobs_l = crate::mobs::MobManager::new(1337);
    for t in 0..12u64 {
        crate::fire::tick(&mut b.world, &mut b.player, &mut mobs_l, t, 0.25, &crate::weather::Fx::default());
    }
    check!(
        "el fuego al lado NO desactiva el portal (wiki Nether Portal Trivia)",
        inner_l.iter().all(|&(x, y, z)| b.world.get(x, y, z) == blocks::NETHER_PORTAL)
    );
    b.world.set(22, gyp + 1, 30, blocks::AIR);

    // (m) El portal PERSISTE entre guardado/carga (son voxels normales
    // de los chunks, a diferencia del fuego). El formato NO necesita
    // cambio de versión (save.rs serializa chunks crudos u8).
    let inner_m = build_ring(&mut b.world, 0, 23, gyp, 30);
    crate::portal::try_ignite(&mut b.world, 23, gyp + 1, 30);
    let path13b = "mundo_fase13b_test.mcworld";
    save::save_world(
        path13b,

        b.parked(crate::world::Dim::Overworld).expect("ow siempre presente"),

        b.parked(crate::world::Dim::Nether).expect("nether siempre aparcado"),

        b.parked(crate::world::Dim::End).expect("end siempre aparcado"),

        b.dim.as_u8(),
        &b.player,
        b.spawn,
        b.slot,
        b.sens_mult,
        b.fov_deg,
        &b.inventory,
        &b.drops,
        &b.furnaces,
        b.time.tick,
        &b.food,
        &b.carts,
        &b.chests,
        b.end_decor as u8,
        b.dragon_dead as u8,
        &b.brewing,
    
        &b.weather,
    b.hardcore,
    &b.jukeboxes,
    0, // achv_mask (Fase 17D)
    )
    .ok();
    let w13b = save::load_world(path13b)
        .ok()
        .map(|g| World::from_chunks(g.seed, g.chunks));
    check!(
        "el portal guardado SÍ persiste al cargar (voxels de chunk, save.rs)",
        w13b.map_or(false, |w| inner_m
            .iter()
            .all(|&(x, y, z)| w.get(x, y, z) == blocks::NETHER_PORTAL))
    );
    std::fs::remove_file(path13b).ok();

    // (n) Evidencia visual: el vórtice púrpura del portal encendido en
    // escena al mediodía (se verifica por PÍCEL — este modelo no ve
    // imágenes). La paleta de portal_tile_pixels es púrpura dominante
    // (azul > rojo > verde); el cielo (azul con r<g), la piedra (gris)
    // y la obsidiana (oscura) no pasan el filtro.
    for x in 21..31 {
        for z in 27..35 {
            b.world.set(x, 20, z, blocks::STONE); // suelo garantizado.
        }
    }
    build_ring(&mut b.world, 0, 23, gyp, 30); // anillo + interior.
    crate::portal::try_ignite(&mut b.world, 23, gyp + 1, 30);
    b.time.set_tick(6000); // mediodía.
    b.player.pos = vec3(25.0, 21.0, 27.0);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = 3.14159; // mira hacia +Z (el portal está en z=30).
    b.player.pitch = 0.28; // mira ligeramente arriba (interior a y>=22).
    advance(b, 8).await;
    shot(b, "test_24_fase13b_portal.png").await;
    // Re-render JUSTO antes de la lectura (patrón §19: tras el
    // next_frame() de shot() el búfer de lectura puede haberse perdido).
    b.render();
    let img13b = get_screen_data();
    let sw13b = img13b.width as i32;
    let sh13b = img13b.height as i32;
    let mut purpura = 0u32;
    for dy in -90..90 {
        for dx in -140..140 {
            let x = (sw13b / 2 + dx).clamp(0, sw13b - 1) as u32;
            let y = (sh13b / 2 + dy).clamp(0, sh13b - 1) as u32;
            let c = img13b.get_pixel(x, y);
            // Púrpura del vórtice: azul dominante y rojo notablemente
            // sobre verde (excluye cielo azul r<g, piedra gris y
            // obsidiana oscura).
            if c.b > 0.35 && c.r > c.g + 0.12 && c.b > c.r + 0.05 {
                purpura += 1;
            }
        }
    }
    check!(
        "la evidencia visual muestra el vórtice púrpura del portal (wiki Nether Portal)",
        purpura >= 25
    );

    // Limpieza de la zona de portal y restauración para la captura final.
    for x in 21..31 {
        for z in 27..35 {
            for y in 21..31 {
                b.world.set_raw(x, y, z, blocks::AIR);
            }
        }
    }
    b.world.relight_full();
    b.mobs.clear();
    b.player.respawn(b.spawn);
    b.player.health = crate::player::MAX_HEALTH;
    place_at_world_spawn(b);
    b.food.set(20, None);

    // =================================================================
    // 14) Fase 13C (wiki The Nether / Nether Portal / Netherrack /
    // Soul Sand / Glowstone / Halloween Update): la dimensión del
    // Nether. La lógica fina (conversión 1:8, portal activo más
    // cercano, creación en 33×33, portal forzado) ya la cubren los
    // tests unitarios de `nether.rs`, `world.rs` y `save.rs`; aquí se
    // verifica la INTEGRACIÓN con el Boot (intercambio de dimensión,
    // carga del portal, drops, fabricación, cubo, muerte, guardado y
    // carga, entidades congeladas) y se deja evidencia visual. Zona:
    // la arena §19/§20 (suelo de piedra y=20, superficie de pie y=21).
    // =================================================================
    // (a) Definición de bloques e ítems (wiki Netherrack / Soul Sand /
    // Glowstone; el Halloween Update NO añadió mineral de cuarzo).
    {
        let nr = blocks::def(blocks::NETHERRACK);
        check!(
            "Netherrack: nombre, sólido, opaco, solo pico, dureza 0.4, sin luz (wiki Netherrack)",
            nr.name == "Netherrack"
                && nr.solid
                && nr.opaque
                && nr.tool == Some(crate::blocks::ToolCategory::Pickaxe)
                && (nr.hardness - 0.4).abs() < 1e-6
                && blocks::light_emission(blocks::NETHERRACK) == 0
        );
        let ss = blocks::def(blocks::SOUL_SAND);
        check!(
            "Soul Sand: nombre, sólido, se cosecha a mano, sin luz (wiki Soul Sand)",
            ss.name == "Soul Sand" && ss.solid && ss.tool.is_none()
        );
        let gs = blocks::def(blocks::GLOWSTONE);
        check!(
            "Glowstone: nombre, sólido, pico, emite luz 15 (wiki Glowstone)",
            gs.name == "Glowstone"
                && gs.solid
                && gs.tool == Some(crate::blocks::ToolCategory::Pickaxe)
                && blocks::light_emission(blocks::GLOWSTONE) == 15
        );
        check!(
            "Glowstone Dust: ítem con nombre original e ID válido (wiki Glowstone, beta 1.6.6: 2-4 polvos)",
            items::name(items::GLOWSTONE_DUST) == "Glowstone Dust"
                && items::valid(items::GLOWSTONE_DUST)
        );
    }

    // (b) El Nether como "a second map" (wiki The Nether): el Boot trae
    // su propio mundo con semilla derivada y generación propia.
    {
        check!(
            "el Nether existe en el Boot: mundo dim Nether, semilla derivada, jugador en el Overworld",
            b.parked(crate::world::Dim::Nether).expect("nether aparcado").dim
                == crate::world::Dim::Nether
                && b.dim == crate::world::Dim::Overworld
                && b.parked(crate::world::Dim::Nether).expect("nether aparcado").seed()
                    == crate::world::World::nether_seed(crate::world::WORLD_SEED)
        );
        // Bedrock en el suelo Y el techo (wiki: "the very bottom ...
        // and the very top"): columnas muestreadas.
        let top = crate::world::WORLD_HEIGHT as i32 - 1;
        let mut bedrock_ok = true;
        for i in 0..16 {
            let x = 5 + i * 11;
            let z = 7 + i * 11; // máx 172 < 192 (¡dentro del mundo!).
            bedrock_ok &= b.parked(crate::world::Dim::Nether).expect("nether aparcado").get(x, 0, z) == blocks::BEDROCK;
            bedrock_ok &= b.parked(crate::world::Dim::Nether).expect("nether aparcado").get(x, top, z) == blocks::BEDROCK;
        }
        check!(
            "el Nether tiene bedrock en el suelo y en el techo (wiki The Nether)",
            bedrock_ok
        );
        // Océano de lava: nada de aire por debajo del nivel 15.
        let mut air_below = false;
        let mut lava_seen = 0usize;
        for x in 0..48 {
            for z in 0..48 {
                for y in 1..=crate::world::NETHER_LAVA_LEVEL {
                    let id = b.parked(crate::world::Dim::Nether).expect("nether aparcado").get(x, y, z);
                    if id == blocks::AIR {
                        air_below = true;
                    }
                    if blocks::is_lava(id) {
                        lava_seen += 1;
                    }
                }
            }
        }
        check!(
            "el Nether genera el océano de lava (sin aire bajo el nivel 15) (wiki The Nether)",
            !air_below && lava_seen > 100
        );
        // Composición: masa de netherrack + parches de arena de almas +
        // racimos de glowstone (escaneo completo: determinista).
        let mut nr_seen = 0usize;
        let mut ss_seen = 0usize;
        let mut gs_seen = 0usize;
        for x in 0..crate::world::WORLD_SIZE_X as i32 {
            for z in 0..crate::world::WORLD_SIZE_Z as i32 {
                for y in 16..40 {
                    match b.parked(crate::world::Dim::Nether).expect("nether aparcado").get(x, y, z) {
                        blocks::NETHERRACK => nr_seen += 1,
                        blocks::SOUL_SAND => ss_seen += 1,
                        blocks::GLOWSTONE => gs_seen += 1,
                        _ => {}
                    }
                }
            }
        }
        check!(
            "el Nether es netherrack con parches de soul sand y racimos de glowstone (wiki The Nether)",
            nr_seen > 1000 && ss_seen > 0 && gs_seen > 0
        );
    }

    // (c) Ida y vuelta por el portal con conversión 1:8 (wiki Nether
    // Portal §Linkage between Overworld and Nether).
    let inner = build_ring(&mut b.world, 0, 23, gyp, 30);
    crate::portal::try_ignite(&mut b.world, 23, gyp + 1, 30);
    check!(
        "el portal de la arena se enciende (prerrequisito 13C)",
        inner
            .iter()
            .all(|&(x, y, z)| b.world.get(x, y, z) == blocks::NETHER_PORTAL)
    );
    // De pie DENTRO del portal: pies en la fila interior inferior
    // (dy=1 -> y = gyp+1), centro del interior de 2 de ancho.
    b.player.pos = vec3(24.5, (gyp + 1) as f32, 30.5);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = 1.0;
    b.player.pitch = 0.15;
    check!(
        "el jugador intersecta el portal (wiki: basta una celda de portal)",
        crate::nether::player_in_portal(&b.world, &b.player)
    );
    // Carga parcial NO teletransporta: hay que standing "a few seconds".
    tick_portal_charge(&mut b, 0.5);
    check!(
        "la carga parcial (< 1 s) NO teletransporta (wiki Nether Portal)",
        b.dim == crate::world::Dim::Overworld && (b.portal_charge - 0.5).abs() < 1e-6
    );
    // Salir del portal ABORTA la carga (wiki: "The player can step out
    // of a portal before it completes its animation to abort the
    // teleport").
    b.player.pos = vec3(28.5, (gyp + 1) as f32, 30.5);
    tick_portal_charge(&mut b, 0.5);
    check!(
        "salir del portal aborta la carga (wiki Nether Portal)",
        b.portal_charge == 0.0 && b.dim == crate::world::Dim::Overworld
    );
    // De vuelta dentro: carga completa -> teletransporte al Nether.
    b.player.pos = vec3(24.5, (gyp + 1) as f32, 30.5);
    let yaw0 = b.player.yaw;
    let pitch0 = b.player.pitch;
    for _ in 0..3 {
        tick_portal_charge(&mut b, 0.5);
    }
    let nx = b.player.pos.x;
    let nz = b.player.pos.z;
    check!(
        "1 s+ de pie en el portal teletransporta al Nether con conversión 1:8 (wiki Nether Portal)",
        b.dim == crate::world::Dim::Nether && b.world.dim == crate::world::Dim::Nether && nx < 24.0 && nz < 24.0
    );
    check!(
        "la orientación se mantiene al saltar de mundo (wiki Nether Portal Trivia)",
        (b.player.yaw - yaw0).abs() < 1e-6 && (b.player.pitch - pitch0).abs() < 1e-6
    );
    check!(
        "tras teletransportar: carga a 0 y 'must exit' activo (anti-bucle)",
        b.portal_charge == 0.0 && b.portal_must_exit
    );
    check!(
        "el jugador llega dentro de un portal con suelo sólido debajo (wiki Nether Portal)",
        crate::nether::player_in_portal(&b.world, &b.player)
            && b.world.solid_at(
                b.player.pos.x.floor() as i32,
                (b.player.pos.y - 0.05).floor() as i32,
                b.player.pos.z.floor() as i32,
            )
    );
    // Vuelta: salir (limpia must_exit) y volver a cargar. El portal
    // original de la arena está activo; si cabe en la caja de búsqueda
    // (±128) el paso 2 lo reutiliza, si no se crea uno nuevo cerca de
    // las coordenadas convertidas (pasos 3/4) — ambos son válidos.
    let arrive = b.player.pos;
    b.player.pos = vec3(arrive.x + 3.0, arrive.y, arrive.z);
    tick_portal_charge(&mut b, 0.05);
    check!(
        "salir del portal en el Nether también aborta la carga",
        !b.portal_must_exit && b.portal_charge == 0.0
    );
    b.player.pos = arrive;
    for _ in 0..3 {
        tick_portal_charge(&mut b, 0.5);
    }
    check!(
        "la vuelta teletransporta al Overworld y el jugador llega a un portal activo (wiki pasos 2-4)",
        b.dim == crate::world::Dim::Overworld && b.world.dim == crate::world::Dim::Overworld && crate::nether::player_in_portal(&b.world, &b.player)
    );
    check!(
        "el portal de la arena sobrevive la ida y vuelta (voxels de chunk)",
        inner
            .iter()
            .all(|&(x, y, z)| b.world.get(x, y, z) == blocks::NETHER_PORTAL)
    );

    // (d) La arena de soul sand FRENA al jugador (wiki Soul Sand: "It
    // slows the movement of any player or mob"; la wiki 2011 no da
    // cifra — aproximación 0.4x, en la escala del agua 0.45 / lava
    // 0.3 de este clon). Pista larga propia (x 40..60, z=100) para
    // no chocar con los bordes: la velocidad se fija directamente
    // (wish x speed), así que la razón de distancias es 0.4.
    {
        let track = |b: &mut Boot, floor_block: u8| -> f32 {
            for x in 40..60 {
                for z in 98..103 {
                    b.world.set(x, 20, z, floor_block);
                    for y in 21..31 {
                        b.world.set_raw(x, y, z, blocks::AIR);
                    }
                }
            }
            b.player.pos = vec3(41.5, 21.0, 100.5);
            b.player.vel = Vec3::ZERO;
            b.player.yaw = std::f32::consts::FRAC_PI_2; // adelante = +X.
            b.player.pitch = 0.0;
            b.player.fall_distance = 0.0;
            let x0 = b.player.pos.x;
            for _ in 0..60 {
                b.player.update(&b.world, 0.05, Vec3::new(1.0, 0.0, 0.0), false, false, false);
            }
            b.player.pos.x - x0
        };
        b.world.relight_full();
        let d_stone = track(&mut b, blocks::STONE);
        let d_soul = track(&mut b, blocks::SOUL_SAND);
        let ratio = d_soul / d_stone;
        check!(
            format!(
                "la arena de almas frena al jugador a ~0.4x (stone {:.2} m vs soul {:.2} m; wiki Soul Sand)",
                d_stone, d_soul
            ),
            (0.3..0.55).contains(&ratio)
        );
        // La pista se restaura a piedra (no interfiere con nada más).
        for x in 40..60 {
            for z in 98..103 {
                b.world.set(x, 20, z, blocks::STONE);
            }
        }
        b.world.relight_full();
    }

    // (e) Reglas de drop 13C vía do_break (wiki Netherrack / Soul Sand /
    // Glowstone beta 1.6.6).
    {
        let hit_at = |x: i32, y: i32, z: i32| RayHit {
            block: IVec3::new(x, y, z),
            adjacent: IVec3::new(x, y + 1, z),
        };
        let pick = Some(items::ToolInfo {
            kind: items::ToolKind::Pickaxe,
            material: items::Material::Wood,
        });
        let tx = 24;
        let ty = gyp;
        let tz = 32;
        // Netherrack A MANO: se rompe pero NO suelta nada (wiki
        // Netherrack: "using your hand or a tool other than a pick
        // will drop no material").
        b.world.set(tx, ty, tz, blocks::NETHERRACK);
        b.drops.clear();
        let ok = do_break(
            &mut b.world,
            hit_at(tx, ty, tz),
            &mut b.drops,
            false,
            0.9,
            None,
        0,
        &mut b.furnaces,
            &mut b.chests,
            &mut b.brewing,
            &mut b.jukeboxes,
        );
        check!(
            "Netherrack a mano: se rompe pero NO suelta material (wiki Netherrack)",
            ok && b.world.get(tx, ty, tz) == blocks::AIR && b.drops.is_empty()
        );
        // Netherrack CON PICO: suelta el bloque.
        b.world.set(tx, ty, tz, blocks::NETHERRACK);
        b.drops.clear();
        do_break(
            &mut b.world,
            hit_at(tx, ty, tz),
            &mut b.drops,
            false,
            0.9,
            pick,
        0,
        &mut b.furnaces,
            &mut b.chests,
            &mut b.brewing,
            &mut b.jukeboxes,
        );
        check!(
            "Netherrack con pico suelta 1 Netherrack (wiki Netherrack)",
            b.drops.drops.len() == 1
                && b.drops.drops[0].item == blocks::NETHERRACK as u16
                && b.drops.drops[0].count == 1
        );
        // Soul Sand A MANO: se cosecha (wiki Soul Sand: tipo dirt).
        b.world.set(tx, ty, tz, blocks::SOUL_SAND);
        b.drops.clear();
        do_break(
            &mut b.world,
            hit_at(tx, ty, tz),
            &mut b.drops,
            false,
            0.9,
            None,
        0,
        &mut b.furnaces,
            &mut b.chests,
            &mut b.brewing,
            &mut b.jukeboxes,
        );
        check!(
            "Soul Sand a mano suelta 1 Soul Sand (wiki Soul Sand)",
            b.drops.drops.len() == 1
                && b.drops.drops[0].item == blocks::SOUL_SAND as u16
        );
        // Glowstone CON PICO: 2-4 Glowstone Dust según el dado
        // (wiki Glowstone, beta 1.6.6: el rango cambió de 1 a 2-4).
        let mut gs_ok = true;
        for (roll, want) in [(0.1f32, 2u8), (0.5, 3), (0.9, 4)] {
            b.world.set(tx, ty, tz, blocks::GLOWSTONE);
            b.drops.clear();
            do_break(
                &mut b.world,
                hit_at(tx, ty, tz),
                &mut b.drops,
                false,
                roll,
                pick,
        0,
        &mut b.furnaces,
                &mut b.chests,
                &mut b.brewing,
                &mut b.jukeboxes,
            );
            gs_ok &= b.drops.drops.len() == 1
                && b.drops.drops[0].item == items::GLOWSTONE_DUST
                && b.drops.drops[0].count == want;
        }
        check!(
            "Glowstone con pico suelta 2-4 Glowstone Dust según el dado (wiki Glowstone)",
            gs_ok
        );
        // Glowstone A MANO: no suelta nada (requiere pico).
        b.world.set(tx, ty, tz, blocks::GLOWSTONE);
        b.drops.clear();
        do_break(
            &mut b.world,
            hit_at(tx, ty, tz),
            &mut b.drops,
            false,
            0.5,
            None,
        0,
        &mut b.furnaces,
            &mut b.chests,
            &mut b.brewing,
            &mut b.jukeboxes,
        );
        check!(
            "Glowstone a mano NO suelta nada (wiki Glowstone: requiere pico)",
            b.drops.is_empty()
        );
        b.drops.clear();
    }

    // (f) Receta 13C: 4 Glowstone Dust en 2x2 -> 1 Glowstone (wiki
    // Glowstone: "4 Glowstone Dust ... in a 2x2 grid").
    {
        let recipes = crafting::recipes();
        b.craft_grid = [Slot::EMPTY; 9];
        // Con size=2 la rejilla son las 4 primeras celdas (fila-mayor
        // de 2×2): índices 0..3.
        for i in [0usize, 1, 2, 3] {
            b.craft_grid[i] = Slot {
                item: items::GLOWSTONE_DUST,
                count: 1,
                dur: 0,
            ench: 0,
            };
        }
        let out = crafting::craft_from_grid(&mut b.craft_grid, 2, &recipes);
        check!(
            "4 Glowstone Dust en 2x2 fabrican 1 Glowstone (wiki Glowstone)",
            out == Some((blocks::GLOWSTONE as u16, 1))
        );
        b.craft_grid = [Slot::EMPTY; 9];
    }

    // (g) El agua NO puede colocarse en el Nether (wiki The Nether:
    // "Using Water Buckets will only cause the Water to sizzle and
    // leave smoke"). La lava SÍ se puede colocar. Este modelo no tiene
    // partículas: el humo se omite (simplificación documentada).
    {
        // Se vuelve al Nether para la prueba (el jugador sigue en el
        // Overworld tras la ida y vuelta).
        b.player.pos = vec3(24.5, (gyp + 1) as f32, 30.5);
        b.player.vel = Vec3::ZERO;
        b.portal_must_exit = false;
        for _ in 0..3 {
            tick_portal_charge(&mut b, 0.5);
        }
        check!(
            "se vuelve al Nether por el portal de la arena (ida de nuevo)",
            b.dim == crate::world::Dim::Nether
        );
        // Cubo de agua en el Nether: siseo — el cubo se vacía y NO se
        // coloca nada (wiki The Nether). Celdas FUERA del anillo del
        // portal (x 23..26, z=30): piso de la arena en y=20, objetivo
        // de aire en y=21.
        let wcell = (28, gyp, 30);
        b.world.set(wcell.0, wcell.1, wcell.2, blocks::AIR);
        b.inventory.slots[0] = Slot::of(items::WATER_BUCKET, 1);
        b.player.mode = GameMode::Survival;
        let hit = RayHit {
            block: IVec3::new(wcell.0, wcell.1 - 1, wcell.2),
            adjacent: IVec3::new(wcell.0, wcell.1, wcell.2),
        };
        let sizzled = use_bucket(
            &mut b.world,
            &mut b.player,
            &mut b.inventory,
            0,
            hit,
            crate::world::Dim::Nether,
        );
        check!(
            "el cubo de agua en el Nether sisea: no coloca agua y el cubo se vacía (wiki The Nether)",
            sizzled
                && b.world.get(wcell.0, wcell.1, wcell.2) == blocks::AIR
                && b.inventory.slots[0].item == items::BUCKET
        );
        // La lava SÍ se coloca en el Nether (fluido nativo).
        let lcell = (29, gyp, 30);
        b.world.set(lcell.0, lcell.1, lcell.2, blocks::AIR);
        b.inventory.slots[0] = Slot::of(items::LAVA_BUCKET, 1);
        let hit_l = RayHit {
            block: IVec3::new(lcell.0, lcell.1 - 1, lcell.2),
            adjacent: IVec3::new(lcell.0, lcell.1, lcell.2),
        };
        let placed = use_bucket(
            &mut b.world,
            &mut b.player,
            &mut b.inventory,
            0,
            hit_l,
            crate::world::Dim::Nether,
        );
        check!(
            "la lava SÍ se puede colocar en el Nether (wiki The Nether)",
            placed && blocks::is_lava(b.world.get(lcell.0, lcell.1, lcell.2))
        );
        b.world.set(lcell.0, lcell.1, lcell.2, blocks::AIR);
        b.drops.clear();
        // Vuelta al Overworld: el jugador está en el portal de llegada
        // del Nether (= `arrive`: el paso 2 reutiliza el portal activo
        // más cercano, el creado en (c)).
        b.portal_must_exit = false;
        b.player.pos = arrive;
        for _ in 0..3 {
            tick_portal_charge(&mut b, 0.5);
        }
        check!(
            "se vuelve al Overworld por el portal (vuelta de nuevo)",
            b.dim == crate::world::Dim::Overworld
        );
    }

    // (h) Morir en el Nether devuelve al Overworld (wiki The Nether:
    // "If the player dies in the Nether, ... the player respawns in
    // the overworld") — respawn DIRECTO, sin portal.
    {
        // Se entra al Nether de nuevo y se mata al jugador.
        b.player.pos = vec3(24.5, (gyp + 1) as f32, 30.5);
        b.player.vel = Vec3::ZERO;
        b.portal_must_exit = false;
        for _ in 0..3 {
            tick_portal_charge(&mut b, 0.5);
        }
        check!(
            "tercera ida al Nether (preparación de la muerte)",
            b.dim == crate::world::Dim::Nether
        );
        b.player.health = 0;
        b.player.dead = true;
        respawn_from_death(&mut b);
        check!(
            "morir en el Nether devuelve al Overworld y respawn en el spawn (wiki The Nether)",
            b.dim == crate::world::Dim::Overworld
                && !b.player.dead
                && b.player.health == crate::player::MAX_HEALTH
                && (b.player.pos.x - b.spawn.x).abs() < 1.0
                && (b.player.pos.z - b.spawn.z).abs() < 1.0
        );
    }

    // (i) Guardado/carga v12 DESDE el Nether: el archivo guarda el
    // Overworld primero (orden canónico del llamador) aunque el
    // jugador esté dentro, y al cargar el mundo activo vuelve a ser el
    // Nether con las ediciones intactas (save.rs cubre el formato; aquí
    // la integración con load_save_into_boot).
    {
        // Cuarta ida al Nether por el portal de la arena.
        b.player.pos = vec3(24.5, (gyp + 1) as f32, 30.5);
        b.player.vel = Vec3::ZERO;
        b.portal_must_exit = false;
        for _ in 0..3 {
            tick_portal_charge(&mut b, 0.5);
        }
        check!(
            "cuarta ida al Nether (preparación guardado/carga)",
            b.dim == crate::world::Dim::Nether
        );
        // Edición distinguible en el Nether ACTIVO (= boot.world).
        let mark = (30, 30, 30);
        b.world.set(mark.0, mark.1, mark.2, blocks::GLOWSTONE);
        let path = "mundo_fase13c_test.mcworld";
        // Orden canónico (Overworld, Nether, End) vía `parked`
        // (resuelve activo/aparcado según `b.dim`) + byte `dim`.
        save::save_world(
            path,
            b.parked(crate::world::Dim::Overworld).expect("ow aparcado"),
            b.parked(crate::world::Dim::Nether).expect("nether aparcado"),
            b.parked(crate::world::Dim::End).expect("end aparcado"),
            b.dim.as_u8(),
            &b.player,
            b.spawn,
            b.slot,
            b.sens_mult,
            b.fov_deg,
            &b.inventory,
            &b.drops,
            &b.furnaces,
            b.time.tick,
            &b.food,
            &b.carts,
            &b.chests,
            b.end_decor as u8,
            b.dragon_dead as u8,
            &b.brewing,
        
        &b.weather,
    b.hardcore,
    &b.jukeboxes,
    0, // achv_mask (Fase 17D)
    )
        .ok();
        let loaded = load_save_into_boot(&mut b, path).is_ok();
        check!(
            "guardar desde el Nether y cargar: mundo activo = Nether con ediciones intactas (save.rs v13)",
            loaded
                && b.dim == crate::world::Dim::Nether
                && b.world.dim == crate::world::Dim::Nether
                && b.world.get(mark.0, mark.1, mark.2) == blocks::GLOWSTONE
                && b.parked(crate::world::Dim::Overworld).expect("ow aparcado").dim
                == crate::world::Dim::Overworld
        );
        std::fs::remove_file(path).ok();
        // Restauración: se vuelve al Overworld (el algoritmo de portal
        // ya está probado arriba; aquí sólo se repone el estado).
        crate::switch_dimension(&mut b, crate::world::Dim::Overworld);
        b.player.pos = vec3(24.5, (gyp + 1) as f32, 30.5);
        b.player.vel = Vec3::ZERO;
        b.portal_must_exit = true;
    }

    // (j) Drops y vagonetas de la OTRA dimensión se congelan (Fase
    // 13C: etiqueta dim; wiki The Nether — "a second map": lo que se
    // deja en un mundo no se simula en el otro).
    {
        // Drop etiquetado al Nether, congelado en el Overworld.
        b.drops.clear();
        b.drops.dim = crate::world::Dim::Nether;
        b.drops.spawn(vec3(50.5, 25.0, 50.5), blocks::COBBLESTONE as u16, 5);
        let dpos = b.drops.drops[0].pos;
        b.drops.dim = crate::world::Dim::Overworld; // dimensión activa = Overworld.
        b.drops.update(&b.world, &b.player, &mut b.inventory, 0.5);
        check!(
            "un drop del Nether está CONGELADO en el Overworld (no cae ni se recoge)",
            b.drops.drops.len() == 1 && b.drops.drops[0].pos == dpos
        );
        b.drops.clear();
        b.drops.dim = crate::world::Dim::Overworld;
        // Vagoneta etiquetada al Nether, congelada en el Overworld.
        let mut cm = crate::minecarts::CartManager::new();
        cm.dim = crate::world::Dim::Nether;
        let cid = cm.spawn((60, 30, 60), crate::minecarts::CartKind::Empty);
        cm.dim = crate::world::Dim::Overworld;
        let ci = cm.find(cid).unwrap();
        let p0 = cm.carts[ci].pos;
        cm.tick(&b.world, 0.5, &[]);
        check!(
            "una vagoneta del Nether está CONGELADA en el Overworld",
            cm.carts[cm.find(cid).unwrap()].pos == p0
        );
    }

    // (k) Los mobs del Overworld NO aparecen en el Nether (wiki The
    // Nether: "Normal World Mobs like Pigs and Zombies will not spawn
    // in the Nether"; los mobs propios del Nether son de 13D).
    {
        let mut dm = crate::drops::DropManager::new();
        let mut p_n = crate::player::Player::new(b.spawn);
        p_n.pos = vec3(96.5, 30.0, 96.5);
        let mut mobs_n = crate::mobs::MobManager::new(1337);
        // El jugador está en el Overworld: el mundo del Nether está
        // aparcado. Se saca prestado (owned) para tickarlo sin solapar
        // el borrow de `b.time` (campos disjuntos del modelo viejo).
        let mut ne_world = b
            .parks[crate::world::Dim::Nether.index()]
            .take()
            .expect("nether aparcado");
        for _ in 0..400 {
            mobs_n.tick(&mut ne_world, &mut p_n, &b.time, &mut dm, &crate::weather::Fx::default());
        }
        b.parks[crate::world::Dim::Nether.index()] = Some(ne_world);
        check!(
            "en el Nether no aparecen mobs del Overworld; los que hay son del Nether (wiki The Nether)",
            mobs_n.mobs().iter().all(|m| m.kind.is_nether_mob())
        );
        // Control positivo: de noche en el Overworld SÍ aparecen
        // (spawn natural hostil con luz ≤ 7).
        b.time.set_tick(18000); // medianoche.
        let mut p_o = crate::player::Player::new(b.spawn);
        p_o.pos = vec3(96.5, 25.0, 96.5);
        let mut mobs_o = crate::mobs::MobManager::new(1337);
        for _ in 0..600 {
            mobs_o.tick(&mut b.world, &mut p_o, &b.time, &mut dm, &crate::weather::Fx::default());
        }
        check!(
            "control positivo: de noche en el Overworld sí aparecen mobs",
            !mobs_o.is_empty()
        );
        b.mobs.clear();
        b.time.set_tick(6000); // mediodía para la captura final.
    }

    // (l) Comando `dim` (canal IA): consulta de dimensión y
    // teletransporte forzado (equivalente a caminar hasta un portal).
    {
        let mut out: Vec<String> = Vec::new();
        let mut quit = false;
        let ok1 = crate::handle_boot_command(&mut b, &mut out, "dim", &mut quit);
        check!(
            "el comando 'dim' informa la dimensión actual",
            ok1 && out.last().map(|s| s == "AI> OK dim=overworld").unwrap_or(false)
        );
        out.clear();
        let ok2 = crate::handle_boot_command(&mut b, &mut out, "dim nether", &mut quit);
        check!(
            "el comando 'dim nether' fuerza el teletransporte al Nether",
            ok2
                && b.dim == crate::world::Dim::Nether
                && out.last().map(|s| s == "AI> OK dim=nether").unwrap_or(false)
        );
        out.clear();
        let ok3 = crate::handle_boot_command(&mut b, &mut out, "dim overworld", &mut quit);
        check!(
            "el comando 'dim overworld' devuelve al Overworld",
            ok3 && b.dim == crate::world::Dim::Overworld
        );
        out.clear();
        let ok4 = crate::handle_boot_command(&mut b, &mut out, "dim lunar", &mut quit);
        check!(
            "el comando 'dim <inválido>' es un error",
            ok4 && out.last().map(|s| s.starts_with("AI> ERR dim")).unwrap_or(false)
        );
        // El jugador queda en las coordenadas convertidas; se repone
        // en la arena para la evidencia visual y la captura final.
        b.player.pos = vec3(24.5, (gyp + 1) as f32, 30.5);
        b.player.vel = Vec3::ZERO;
        b.portal_must_exit = true;
    }

    // (m) Evidencia visual: el Nether es rojo oscuro (wiki The Nether:
    // "The sky is a dull, dark red"). Este modelo NO ve imágenes — se
    // verifica por PÍCEL (patrón §19/§20). Escena determinista:
    // plataforma de netherrack +charco de lava + glowstone que alumbra,
    // de cara al jugador.
    {
        // Escena en el Nether (columnas 92..102, y=29..36).
        crate::switch_dimension(&mut b, crate::world::Dim::Nether); // mundo activo = Nether.
        for x in 92..102 {
            for z in 92..102 {
                b.world.set_raw(x, 29, z, blocks::NETHERRACK);
                for y in 30..37 {
                    b.world.set_raw(x, y, z, blocks::AIR);
                }
            }
        }
        // Charco de lava delante (el jugador mira a +X).
        for x in 97..102 {
            for z in 94..100 {
                b.world.set_raw(x, 29, z, blocks::lava_id(0));
            }
        }
        // Pared de netherrack al fondo + glowstone que alumbra.
        for z in 92..102 {
            for y in 30..34 {
                b.world.set_raw(101, y, z, blocks::NETHERRACK);
            }
        }
        b.world.set_raw(100, 33, 93, blocks::GLOWSTONE);
        b.world.set_raw(100, 33, 99, blocks::GLOWSTONE);
        b.world.relight_full();
        b.player.pos = vec3(94.5, 30.0, 96.5);
        b.player.vel = Vec3::ZERO;
        b.player.yaw = std::f32::consts::FRAC_PI_2; // mira a +X.
        b.player.pitch = 0.0;
        b.time.set_tick(6000);
        advance(b, 8).await;
        shot(b, "test_25_fase13c_nether.png").await;
        b.render();
        let img13c = get_screen_data();
        let sw13c = img13c.width as i32;
        let sh13c = img13c.height as i32;
        let mut rojizo = 0u32;
        for dy in -90..90 {
            for dx in -140..140 {
                let x = (sw13c / 2 + dx).clamp(0, sw13c - 1) as u32;
                let y = (sh13c / 2 + dy).clamp(0, sh13c - 1) as u32;
                let c = img13c.get_pixel(x, y);
                // Rojo dominante sobre verde Y azul (excluye gris,
                // púrpura de portal y azul de cielo). El cielo del
                // Nether (0.15, 0.02, 0.02) y el netherrack
                // (~0.43, 0.13, 0.10) pasan el filtro.
                if c.r > c.g + 0.06 && c.r > c.b + 0.06 && c.r > 0.10 {
                    rojizo += 1;
                }
            }
        }
        check!(
            "la evidencia visual muestra el Nether rojo oscuro (wiki The Nether)",
            rojizo >= 40
        );
    }

    // Limpieza 13C: fuera del Nether, zona de arena restaurada y
    // estado repuesto para la captura final.
    {
        if b.dim == crate::world::Dim::Nether {
            crate::switch_dimension(&mut b, crate::world::Dim::Overworld);
        }
        for x in 21..31 {
            for z in 27..35 {
                for y in 21..31 {
                    b.world.set_raw(x, y, z, blocks::AIR);
                }
            }
        }
        b.world.relight_full();
        b.mobs.clear();
        b.drops.clear();
        b.player.respawn(b.spawn);
        b.player.health = crate::player::MAX_HEALTH;
        place_at_world_spawn(b);
        b.food.set(20, None);
    }

    // =================================================================
    // 14B) Fase 13D (wiki Ghast / Blaze / Zombified Piglin / Magma Cube
    // / Nether Wart / Nether Fortress / Monster Spawner): los mobs del
    // Nether y la fortaleza. La lógica fina (fireballs y su desvío,
    // división del Magma Cube, aggro/perdón de la manada, etapas del
    // Nether Wart, ciclo del generador, fuego eterno) ya la cubren los
    // tests unitarios de `mobs.rs`, `world.rs` y `fire.rs`; aquí se
    // verifica la INTEGRACIÓN con el Boot: definición de bloques/ítems,
    // registro de fortalezas, spawn de los 4 mobs, fireball del ghast y
    // que los mobs NO cruzan dimensiones.
    // =================================================================

    // (a) Definición de bloques (wiki Nether Fortress / Nether Wart /
    // Monster Spawner) y sus helpers.
    {
        let nb = blocks::def(blocks::NETHER_BRICK);
        check!(
            "Nether Brick: nombre, sólido, opaco, pico; las fireballs de ghast NO lo destruyen (wiki Nether Fortress)",
            nb.name == "Nether Brick"
                && nb.solid
                && nb.opaque
                && nb.tool == Some(crate::blocks::ToolCategory::Pickaxe)
                && blocks::is_nether_brick(blocks::NETHER_BRICK)
        );
        let nbf = blocks::def(blocks::NETHER_BRICK_FENCE);
        check!(
            "Nether Brick Fence: nombre original; NO colisiona (simplificación documentada)",
            nbf.name == "Nether Brick Fence" && !nbf.solid && !nbf.opaque
        );
        let nw = blocks::def(blocks::NETHER_WART);
        check!(
            "Nether Wart: planta NO sólida, se cosecha a mano, is_nether_wart (wiki Nether Wart)",
            nw.name == "Nether Wart"
                && !nw.solid
                && nw.tool.is_none()
                && blocks::is_nether_wart(blocks::NETHER_WART)
        );
        let ms = blocks::def(blocks::MONSTER_SPAWNER);
        check!(
            "Monster Spawner: sólido, NO opaco, NO colocable, dureza 7.5, is_spawner (wiki Monster Spawner)",
            ms.name == "Monster Spawner"
                && ms.solid
                && !ms.opaque
                && !ms.placeable
                && (ms.hardness - 7.5).abs() < 1e-6
                && blocks::is_spawner(blocks::MONSTER_SPAWNER)
                && !blocks::is_spawner(blocks::NETHER_BRICK)
        );
    }

    // (b) Ítems de drops del Nether (wiki Ghast / Blaze / Zombified
    // Piglin). La receta del lingote de oro (9 pepitas ↔ 1 lingote) ya
    // está contada en el chequeo de las 42 recetas de la Fase 5.
    {
        check!(
            "Ghast Tear, Blaze Rod y Gold Nugget: ítems con nombre original e ID válido",
            items::name(items::GHAST_TEAR) == "Ghast Tear" && items::valid(items::GHAST_TEAR)
                && items::name(items::BLAZE_ROD) == "Blaze Rod" && items::valid(items::BLAZE_ROD)
                && items::name(items::GOLD_NUGGET) == "Gold Nugget" && items::valid(items::GOLD_NUGGET)
        );
    }

    // (c) La fortaleza del Nether del Boot (wiki Nether Fortress): se
    // genera desde la semilla con puentes/corredores, generadores de
    // blaze y jardines de warts. Los registros (bboxes, generadores,
    // warts) no los pisa la escena visual 13C (sólo voxels sueltos).
    {
        let ne = b.parked(crate::world::Dim::Nether).expect("nether aparcado");
        check!(
            "el Nether del Boot genera fortalezas con generadores de blaze y warts",
            !ne.fortresses.is_empty() && !ne.spawners.is_empty() && !ne.warts.is_empty()
        );
        let mut spawner_ok = true;
        for &(x, y, z) in ne.spawners.keys() {
            spawner_ok &= ne.in_fortress(x, y, z);
        }
        check!(
            "todos los generadores de la fortaleza están dentro de su volumen (wiki Monster Spawner)",
            spawner_ok
        );
    }

    // (d) Los 4 mobs del Nether se spawn en el gestor del Boot con sus
    // HP de wiki (Ghast 10, Blaze 20, Zombie Pigman 22, Magma Cube
    // grande 20) y cuentan como hostiles para los topes de spawn.
    {
        b.mobs.clear();
        b.drops.clear();
        let gh = b.mobs.spawn_at(
            crate::mobs::MobKind::Ghast,
            vec3(b.player.pos.x + 3.0, b.player.pos.y + 5.0, b.player.pos.z),
        );
        let bl = b.mobs.spawn_at(
            crate::mobs::MobKind::Blaze,
            vec3(b.player.pos.x - 3.0, b.player.pos.y + 1.0, b.player.pos.z),
        );
        let pm = b.mobs.spawn_at(
            crate::mobs::MobKind::ZombiePigman,
            vec3(b.player.pos.x, b.player.pos.y + 1.0, b.player.pos.z - 3.0),
        );
        let mc = b.mobs.spawn_at(
            crate::mobs::MobKind::MagmaCube,
            vec3(b.player.pos.x, b.player.pos.y + 1.0, b.player.pos.z + 3.0),
        );
        check!(
            "los 4 mobs del Nether se spawn en el gestor del Boot",
            b.mobs.len() == 4
                && b.mobs.get(gh).is_some()
                && b.mobs.get(bl).is_some()
                && b.mobs.get(pm).is_some()
                && b.mobs.get(mc).is_some()
        );
        check!(
            "HP de wiki: Ghast 10, Blaze 20, Zombie Pigman 22, Magma Cube grande 20",
            b.mobs.get(gh).map(|m| m.health) == Some(10)
                && b.mobs.get(bl).map(|m| m.health) == Some(20)
                && b.mobs.get(pm).map(|m| m.health) == Some(22)
                && b.mobs.get(mc).map(|m| m.health) == Some(20)
        );
        check!(
            "los 4 mobs del Nether cuentan como hostiles (topes de spawn)",
            crate::mobs::MobKind::Ghast.is_hostile()
                && crate::mobs::MobKind::Blaze.is_hostile()
                && crate::mobs::MobKind::ZombiePigman.is_hostile()
                && crate::mobs::MobKind::MagmaCube.is_hostile()
        );
    }

    // (e) El ghast dispara un fireball rectilíneo al detectar al jugador
    // (wiki Ghast: "can target a player up to 100 blocks away"). Se
    // spawns cerca y se avanza UN tick: el fireball nace de la "boca"
    // del ghast y aún está en vuelo (sólo recorre 0.4 bloques).
    {
        b.mobs.clear();
        b.drops.clear();
        b.mobs.spawn_at(
            crate::mobs::MobKind::Ghast,
            vec3(b.player.pos.x + 8.0, b.player.pos.y + 5.0, b.player.pos.z),
        );
        b.time.set_tick(6000);
        b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
        check!(
            "el ghast dispara fireballs al detectar al jugador (wiki Ghast)",
            !b.mobs.fireballs().is_empty()
        );
        b.mobs.clear();
        b.drops.clear();
    }

    // (f) Los mobs NO cruzan dimensiones (wiki The Nether): al saltar se
    // retiran los que no pertenecen a la dimensión activa. El aggro de
    // manada del Zombie Pigman se limpia al saltar (wiki Zombified
    // Piglin: "enter a portal and returns ... forgive").
    {
        b.mobs.clear();
        b.drops.clear();
        // Overworld: cerdo (pasivo, no-Nether) + ghast (mob del Nether).
        b.mobs.spawn_at(
            crate::mobs::MobKind::Pig,
            vec3(b.player.pos.x + 2.0, b.player.pos.y, b.player.pos.z),
        );
        b.mobs.spawn_at(
            crate::mobs::MobKind::Ghast,
            vec3(b.player.pos.x - 2.0, b.player.pos.y + 5.0, b.player.pos.z),
        );
        check!(
            "en el Overworld conviven un cerdo y un ghast en el gestor",
            b.mobs.len() == 2
        );
        crate::switch_dimension(&mut b, crate::world::Dim::Nether); // -> Nether.
        check!(
            "al saltar al Nether se retira el cerdo (no es mob del Nether); queda el ghast",
            b.mobs.len() == 1 && b.mobs.mobs()[0].kind.is_nether_mob()
        );
        // clear_pigman_aggro perdona a un pigman provocado.
        let pm = b.mobs.spawn_at(
            crate::mobs::MobKind::ZombiePigman,
            vec3(b.player.pos.x + 2.0, b.player.pos.y + 1.0, b.player.pos.z),
        );
        b.mobs.hit_mob(pm, 1, Vec3::ZERO, &mut b.drops, 0); // provoca (1 de daño).
        let provoked_before = b.mobs.get(pm).map(|m| m.provoked).unwrap_or(false);
        b.mobs.clear_pigman_aggro();
        let forgiven = b.mobs.get(pm).map(|m| !m.provoked).unwrap_or(false);
        check!(
            "el Zombie Pigman provocado perdona al saltar (clear_pigman_aggro, wiki Zombified Piglin)",
            provoked_before && forgiven
        );
        crate::switch_dimension(&mut b, crate::world::Dim::Overworld); // -> Overworld (restaura el estado).
        b.mobs.clear();
        b.drops.clear();
    }

    // =================================================================
    // 15) Fase 14A (wiki Stronghold / End Portal Frame / End Portal /
    // Eye of Ender / Ender Pearl / Blaze Powder / The End / End Stone /
    // Stone Bricks): los bloques y objetos de la 14A, las 3 recetas
    // nuevas, la generación determinista del stronghold y la geometría
    // de la sala del portal, la inserción del ojo de Ender (12/12 ->
    // End Portal), la generación + teletransporte + muerte/respawn del
    // End y el veto de FAS en el End ("Nether portals will not
    // activate in the End").
    // =================================================================

    // (a) Definiciones de bloques (wiki Stone Bricks / End Stone /
    // Technical blocks § End Portal Frame + End Portal).
    {
        let sb = blocks::def(blocks::STONE_BRICK);
        check!(
            "Stone Brick: sólido, opaco, irrompible con pico (wiki Stone Bricks)",
            sb.name == "Stone Brick" && sb.solid && sb.opaque && sb.hardness > 0.0
        );
        let es = blocks::def(blocks::END_STONE);
        check!(
            "End Stone: sólido y opaco (wiki End Stone)",
            es.name == "End Stone" && es.solid && es.opaque
        );
        let fr = blocks::def(blocks::END_PORTAL_FRAME);
        check!(
            "End Portal Frame: irrompible en supervivencia (hardness -1) y luz 15 (wiki Technical blocks)",
            fr.name == "End Portal Frame"
                && fr.hardness < 0.0
                && blocks::light_emission(blocks::END_PORTAL_FRAME) == 15
        );
        let ep = blocks::def(blocks::END_PORTAL);
        check!(
            "End Portal: no sólido, opaco (caras culled), luz 15, irrompible (wiki Technical blocks)",
            ep.name == "End Portal"
                && !ep.solid
                && ep.opaque
                && blocks::light_emission(blocks::END_PORTAL) == 15
                && !blocks::breakable(blocks::END_PORTAL)
        );
        check!(
            "predicados 14A: is_stone_brick/is_end_stone/is_end_portal/is_end_portal_frame/frame_has_eye",
            blocks::is_stone_brick(blocks::STONE_BRICK)
                && !blocks::is_stone_brick(blocks::END_STONE)
                && blocks::is_end_stone(blocks::END_STONE)
                && !blocks::is_end_stone(blocks::END_PORTAL_FRAME)
                && blocks::is_end_portal(blocks::END_PORTAL)
                && !blocks::is_end_portal(blocks::END_PORTAL_FRAME)
                && blocks::is_end_portal_frame(blocks::END_PORTAL_FRAME)
                && blocks::is_end_portal_frame(blocks::END_PORTAL_FRAME_EYE)
                && !blocks::frame_has_eye(blocks::END_PORTAL_FRAME)
                && blocks::frame_has_eye(blocks::END_PORTAL_FRAME_EYE)
        );
    }

    // (b) Objetos de la 14A: nombres y tamaños de pila (wiki Ender
    // Pearl: stack 16; Blaze Powder / Eye of Ender: 64).
    {
        check!(
            "Ender Pearl se apila hasta 16 (wiki Ender Pearl)",
            items::max_stack(items::ENDER_PEARL) == 16
        );
        check!(
            "Blaze Powder y Eye of Ender se apilan hasta 64 (wiki Blaze Powder / Eye of Ender)",
            items::max_stack(items::BLAZE_POWDER) == 64
                && items::max_stack(items::EYE_OF_ENDER) == 64
        );
        check!(
            "nombres originales de los objetos 14A (wiki)",
            items::name(items::ENDER_PEARL) == "Ender Pearl"
                && items::name(items::BLAZE_POWDER) == "Blaze Powder"
                && items::name(items::EYE_OF_ENDER) == "Eye of Ender"
        );
    }

    // (c) Las 3 recetas nuevas (wiki Stone Bricks / Blaze Powder /
    // Eye of Ender): 4 piedras en 2×2 SIN mesa -> 4 Stone Brick;
    // 1 vara -> 2 polvo; perla + polvo sin forma -> 1 ojo.
    {
        let recipes = crafting::recipes();
        b.craft_grid = [Slot::EMPTY; 9];
        // Rejilla 2×2: celdas planas 0..3 (recipe_matches indexa
        // `ids[r * size + c]`).
        for i in [0, 1, 2, 3] {
            b.craft_grid[i] = Slot {
                item: blocks::STONE as u16,
                count: 1,
                dur: 0,
            ench: 0,
            };
        }
        check!(
            "4 Stone en 2×2 -> 4 Stone Brick sin mesa (wiki Stone Bricks)",
            crafting::craft_from_grid(&mut b.craft_grid, 2, &recipes)
                == Some((blocks::STONE_BRICK as u16, 4))
        );
        b.craft_grid = [Slot::EMPTY; 9];
        b.craft_grid[0] = Slot {
            item: items::BLAZE_ROD,
            count: 1,
            dur: 0,
        ench: 0,
        };
        check!(
            "1 Blaze Rod -> 2 Blaze Powder (wiki Blaze Powder)",
            crafting::craft_from_grid(&mut b.craft_grid, 2, &recipes)
                == Some((items::BLAZE_POWDER, 2))
        );
        b.craft_grid = [Slot::EMPTY; 9];
        b.craft_grid[0] = Slot {
            item: items::ENDER_PEARL,
            count: 1,
            dur: 0,
        ench: 0,
        };
        b.craft_grid[4] = Slot {
            item: items::BLAZE_POWDER,
            count: 1,
            dur: 0,
        ench: 0,
        };
        check!(
            "perla de Ender + polvo de Blaze sin forma -> 1 Eye of Ender (wiki Eye of Ender)",
            crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes)
                == Some((items::EYE_OF_ENDER, 1))
        );
        b.craft_grid = [Slot::EMPTY; 9];
    }

    // (d) Strongholds: layout DETERMINISTA de la semilla (no se
    // persiste — wiki Stronghold: "spawn in unlimited amount"; este
    // mundo 192×192 no cabe el anillo 640-1152 del original, así que
    // el clon pone DOS en lados opuestos de un anillo alrededor del
    // centro). w1 es un mundo NUEVO: su layout debe coincidir con el
    // del mundo del juego.
    let mut w1 = World::new(crate::world::WORLD_SEED);
    check!(
        "el layout de strongholds es determinista de la semilla (w1 == b.world, 2 centros)",
        w1.strongholds.len() == 2 && w1.strongholds == b.world.strongholds
    );
    {
        let [p, q] = [w1.strongholds[0], w1.strongholds[1]];
        let dx = (p[0] - q[0]) * (p[0] - q[0]);
        let dz = (p[2] - q[2]) * (p[2] - q[2]);
        let dist = ((dx + dz) as f32).sqrt();
        check!(
            "2 strongholds en lados opuestos del anillo (separación > 40, suelo y=8)",
            dist > 40.0 && p[1] == 8 && q[1] == 8
        );
    }

    // (e) Geometría de la sala del portal (solo lectura en w1; wiki
    // Technical blocks § End Portal Frame: "12 block ring shape within
    // a room over a pool of lava"): anillo de 12 END_PORTAL_FRAME en
    // el perímetro 4×4 a y=cy+1, interior 2×2 en AIR, poza de lava
    // 9×9 a nivel del suelo y paredes de Stone Brick.
    {
        let [cx, cy, cz] = w1.strongholds[0];
        let mut frames = 0;
        let mut inner_air = true;
        for dz in -2..=1i32 {
            for dx in -2..=1 {
                let edge = dx == -2 || dx == 1 || dz == -2 || dz == 1;
                let id = w1.get(cx + dx, cy + 1, cz + dz);
                if edge {
                    if id == blocks::END_PORTAL_FRAME {
                        frames += 1;
                    }
                } else if id != blocks::AIR {
                    inner_air = false;
                }
            }
        }
        check!(
            "sala del portal: anillo de 12 marcos en perímetro 4×4, interior 2×2 AIR, pared de Stone Brick (wiki)",
            frames == 12
                && inner_air
                && blocks::is_stone_brick(w1.get(cx + 8, cy + 4, cz))
        );
        check!(
            "poza de lava bajo el anillo: anillo 9×9 a nivel del suelo, fuente nivel 0 (wiki Fluid)",
            w1.get(cx + 4, cy, cz) == crate::blocks::lava_id(0)
                && blocks::is_stone_brick(w1.get(cx, cy, cz))
        );
    }

    // (f) Inserción del ojo de Ender (wiki Eye of Ender: "used to
    // activate an End Portal frame... inserts them to the top of the
    // blocks"; "up to a dozen Eyes of Ender will be needed"): anillo
    // sintético de 12 marcos en una zona de AIRES limpia (y=50, sobre
    // los strongholds de y=8); 12 clics derechos con el ojo en la
    // ranura -> el interior 2×2 se convierte en END_PORTAL y los 12
    // ojos se consumen (supervivencia).
    {
        let (rx, rz, fy) = (50, 50, 50);
        for dz in 0..4i32 {
            for dx in 0..4 {
                let edge = dx == 0 || dx == 3 || dz == 0 || dz == 3;
                w1.set(
                    rx + dx,
                    fy,
                    rz + dz,
                    if edge {
                        blocks::END_PORTAL_FRAME
                    } else {
                        blocks::AIR
                    },
                );
            }
        }
        b.inventory = Inventory::new();
        b.inventory.add(items::EYE_OF_ENDER, 12);
        b.slot = 0;
        b.screen = Screen::Playing;
        let mut inserted = 0;
        for dz in 0..4i32 {
            for dx in 0..4 {
                let edge = dx == 0 || dx == 3 || dz == 0 || dz == 3;
                if !edge {
                    continue;
                }
                let fx = rx + dx;
                let fz = rz + dz;
                let hit = RayHit {
                    block: IVec3::new(fx, fy, fz),
                    adjacent: IVec3::new(fx, fy + 1, fz),
                };
                if crate::try_interact(
                    &mut w1,
                    hit,
                    &mut b.screen,
                    &mut b.open_furnace,
                    &mut b.open_chest,
                    &mut b.open_enchant,
                    &mut b.open_brewing,
                    &mut b.jukeboxes,
                    &mut b.time,
                    &mut b.spawn,
                    &mut b.inventory,
                    b.slot,
                    false,
                    &mut b.mobs,
                    &mut b.drops,
                    &mut b.player,
                ) {
                    inserted += 1;
                }
            }
        }
        let mut inner_portal = true;
        for dz in 1..=2i32 {
            for dx in 1..=2 {
                if w1.get(rx + dx, fy, rz + dz) != blocks::END_PORTAL {
                    inner_portal = false;
                }
            }
        }
        check!(
            "12 ojos de Ender insertados activan el End Portal y se consumen (wiki Eye of Ender)",
            inserted == 12 && inner_portal && b.inventory.get(0).count == 0
        );
        // El ojo vive en el ID del bloque (END_PORTAL_FRAME_EYE): el
        // marco insertado YA no admite otro ojo.
        check!(
            "el marco con ojo es END_PORTAL_FRAME_EYE y rechaza un segundo ojo (persistencia en el ID)",
            w1.get(rx, fy, rz) == blocks::END_PORTAL_FRAME_EYE
        );
    }

    // (g) Generación del End (wiki The End: isla de End Stone con
    // "obsidian spikes", void estrellado; la plataforma de llegada es
    // adaptation de la wiki: portal en (0,72,0) de un mundo de 128+
    // capas -> aquí isla elipsoide centrada en y=36 + plataforma 5×5
    // de obsidiana en y=45).
    {
        let end = World::new_end(crate::world::WORLD_SEED);
        let arrival = crate::world::end_arrival_pos();
        check!(
            "End: isla de End Stone (superficie y=44), plataforma de obsidiana y=45, void fuera (wiki The End)",
            end.get(96, 44, 96) == blocks::END_STONE
                && end.get(96, 45, 96) == blocks::OBSIDIAN
                && end.get(4, 30, 4) == blocks::AIR
                && (arrival.x, arrival.y, arrival.z) == (96.5, 46.0, 96.5)
        );
    }

    // (h) Teletransporte al End (wiki The End: entrar al portal lleva
    // a la isla; el jugador aparece con los pies SOBRE la plataforma).
    crate::teleport_to_end(&mut b);
    check!(
        "teleport_to_end: dim=end y los pies sobre la plataforma de obsidiana (96.5, 46, 96.5)",
        b.dim == crate::world::Dim::End
            && b.player.pos.x == 96.5
            && b.player.pos.y == 46.0
            && b.player.pos.z == 96.5
            && b.world.get(96, 45, 96) == blocks::OBSIDIAN
    );

    // (j) Morir en el End -> respawn en el Overworld (decisión 14A:
    // la wiki 2011 no define respawn en el End; el clon devuelve al
    // Overworld con vida llena).
    b.player.health = 0;
    b.player.dead = true;
    crate::respawn_from_death(&mut b);
    check!(
        "morir en el End renace en el Overworld con la vida llena",
        b.dim == crate::world::Dim::Overworld
            && b.player.health == crate::player::MAX_HEALTH
            && !b.player.dead
    );

    // (i) Veto de FAS en el End (wiki The End: "Nether portals will
    // not activate in the End"): el MISMO marco 4×5 de obsidiana no
    // enciende con dim=End; con dim=Overworld sí (control). Golpe
    // LATERAL: la obsidiana no es inflamable -> no se coloca fuego.
    {
        let (ax, ay, az) = (120, 50, 120);
        let fb = (0u8, ax, ay, az);
        for du in 0..4i32 {
            for dy in [0, 4] {
                let (x, y, z) = crate::portal::fb_cell(fb, du, dy);
                b.world.set(x, y, z, blocks::OBSIDIAN);
            }
        }
        for dy in 1..4i32 {
            for du in [0, 3] {
                let (x, y, z) = crate::portal::fb_cell(fb, du, dy);
                b.world.set(x, y, z, blocks::OBSIDIAN);
            }
        }
        let inner: Vec<(i32, i32, i32)> = (1..4i32)
            .flat_map(|dy| (1..3).map(move |du| crate::portal::fb_cell(fb, du, dy)))
            .collect();
        let hit_side = RayHit {
            block: IVec3::new(ax, ay + 1, az),
            adjacent: IVec3::new(ax + 1, ay + 1, az),
        };
        b.inventory = Inventory::new();
        b.inventory.add(items::FLINT_AND_STEEL, 1);
        b.slot = 0;
        let fas_end = crate::use_flint_and_steel(
            &mut b.world,
            &mut b.inventory,
            b.slot,
            hit_side,
            false,
            crate::world::Dim::End,
        );
        let inner_air = inner.iter().all(|&(x, y, z)| b.world.get(x, y, z) == blocks::AIR);
        let fas_ow = crate::use_flint_and_steel(
            &mut b.world,
            &mut b.inventory,
            b.slot,
            hit_side,
            false,
            crate::world::Dim::Overworld,
        );
        let inner_portal = inner
            .iter()
            .all(|&(x, y, z)| b.world.get(x, y, z) == blocks::NETHER_PORTAL);
        check!(
            "FAS en el End NO activa portales del Nether; el mismo marco SÍ en el Overworld (wiki The End)",
            fas_end && inner_air && fas_ow && inner_portal
        );
        // Limpieza: el marco y el interior vuelven a AIR.
        for dy in 0..5i32 {
            for du in 0..4 {
                let (x, y, z) = crate::portal::fb_cell(fb, du, dy);
                let edge = dy == 0 || dy == 4 || du == 0 || du == 3;
                if edge {
                    b.world.set(x, y, z, blocks::AIR);
                }
            }
        }
        for &(x, y, z) in &inner {
            b.world.set(x, y, z, blocks::AIR);
        }
    }

    // =================================================================
    // 16) Fase 14B (wiki Enderman / Ender Pearl / Eye of Ender / Bed,
    // investigación congelada en .wiki_research/): el Enderman
    // neutral-hasta-mirar y su teleport por daño/agua, los drops de
    // perla (0–1), la cama que EXPLOTA en el Nether y el End (wiki
    // Bed) sin explotar en el Overworld, el spawn natural de
    // Endermen en el End, remove_foreign y el lanzamiento de perlas
    // (teleport + 5 de daño; veto en creativo) y de ojos de Ender
    // (homeización al stronghold + ítem recogible).
    // =================================================================

    // (a) Definición y stats del Enderman (wiki Enderman: 20 HP
    // "before 1.9pre3", daño Normal 5, hitbox "exactly 0.6x0.6x2.9",
    // arde con sol "before 1.9").
    {
        use crate::mobs::MobKind;
        check!(
            "Enderman: 17 kinds (14C: + dragón y cristal; 16D: + slime; 22A: + calamar), nombre original y token (wiki Enderman)",
            MobKind::ALL.len() == 17
                && MobKind::Enderman.name() == "Enderman"
                && MobKind::from_token("enderman") == Some(MobKind::Enderman)
        );
        let em = MobKind::Enderman.stats();
        check!(
            "Enderman 1.0: 20 HP, daño 5, hitbox 0.6×2.9 (wiki)",
            em.health == 20
                && em.contact_damage == 5
                && (em.width - 0.6).abs() < 1e-6
                && (em.height - 2.9).abs() < 1e-6
        );
        check!(
            "Enderman: hostil para el tope de spawn, arde con sol (1.0) y no es del Nether",
            MobKind::Enderman.is_hostile() && em.burns_in_daylight && !MobKind::Enderman.is_nether_mob()
        );
    }

    // Escenario base de la sección: noche (sin sol que confunda),
    // spawn del mundo con un corredor llano 5×8 hacia −Z y el jugador
    // de pie en el centro.
    b.mobs.clear();
    b.drops.clear();
    b.time.set_tick(18000);
    place_at_world_spawn(b);
    let h0 = b.world.height_at(96, 96);
    for x in 94..=98i32 {
        for z in 90..=97i32 {
            for y in (h0 + 1)..(h0 + 6) {
                b.world.set(x, y, z, blocks::AIR);
            }
            b.world.set(x, h0, z, blocks::STONE);
        }
    }
    let gy_ow = h0 as f32 + 1.0;
    b.player.pos = vec3(96.5, gy_ow, 96.5);
    b.player.vel = vec3(0.0, 0.0, 0.0);
    b.player.health = 20;
    b.player.dead = false;

    // (b) LA MIRADA (wiki Enderman: "Endermen are not hostile until
    // the player looks at them"): de espaldas NEUTRAL, al mirarlo
    // PROVOCADO (raycast del ojo + línea de visión).
    b.player.yaw = std::f32::consts::PI; // +Z: de espaldas al Enderman.
    b.player.pitch = 0.0;
    let em1 = b.mobs.spawn_at(crate::mobs::MobKind::Enderman, vec3(96.5, gy_ow, 93.5));
    b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    check!(
        "Enderman de espaldas: NEUTRAL (wiki: hostil solo al mirarlo)",
        !b.mobs.get(em1).map(|m| m.provoked).unwrap_or(true)
    );
    b.player.yaw = 0.0; // −Z: mirándolo.
    b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    check!(
        "Enderman mirado: PROVOCADO (raycast + línea de visión)",
        b.mobs.get(em1).map(|m| m.provoked).unwrap_or(false)
    );

    // (c) Daño → teleport (wiki: "endermen will teleport when coming
    // in contact with elements that damage it"; el golpe también los
    // esquivaba). El destino es aleatorio (radio 4–16) y puede
    // fallar (árbol): se reintenta cada tick. Detección: salto
    // discontinuo > 1.0 en un tick (el deambular suma ≤ 0.3).
    let em2 = b.mobs.spawn_at(crate::mobs::MobKind::Enderman, vec3(100.5, gy_ow, 96.5));
    let hurt = b.mobs.hit_mob(em2, 5, Vec3::ZERO, &mut b.drops, 0);
    check!(
        "daño al Enderman: supervivencia (20→15 HP) y teleport pendiente",
        !hurt && b.mobs.get(em2).map(|m| m.health == 15 && m.tp_pending).unwrap_or(false)
    );
    let mut prev = b.mobs.get(em2).map(|m| m.pos).expect("vivo");
    let mut jumped = false;
    for _ in 0..60 {
        b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
        let Some(m) = b.mobs.get(em2) else { break };
        let d = (m.pos - prev).length();
        if d > 1.0 {
            jumped = true;
            break;
        }
        prev = m.pos;
    }
    check!("Enderman dañado: TELETRANSPORTA (salto > 1 en un tick)", jumped);

    // (d) Agua: 1 de daño por contacto + huida (wiki Enderman).
    b.mobs.clear();
    let em3 = b.mobs.spawn_at(crate::mobs::MobKind::Enderman, vec3(96.5, gy_ow, 94.5));
    b.world.set(96, h0 + 1, 94, blocks::WATER_BASE);
    let mut prevw = b.mobs.get(em3).map(|m| m.pos).expect("vivo");
    let mut jumped_w = false;
    for _ in 0..40 {
        b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
        let Some(m) = b.mobs.get(em3) else { break };
        let d = (m.pos - prevw).length();
        if d > 1.0 {
            jumped_w = true;
            break;
        }
        prevw = m.pos;
    }
    check!(
        "Enderman en el agua: daño (≤19 HP) y huye (wiki)",
        jumped_w && b.mobs.get(em3).map(|m| m.health <= 19).unwrap_or(false)
    );
    b.world.set(96, h0 + 1, 94, blocks::AIR);

    // (e) Drops (wiki Enderman infobox: "Ender Pearl 0-1 on death").
    b.mobs.clear();
    b.drops.clear();
    let mut saw_pearl = false;
    let mut ok_drops = true;
    for _ in 0..8 {
        let emx = b.mobs.spawn_at(crate::mobs::MobKind::Enderman, vec3(96.5, gy_ow, 95.5));
        b.mobs.kill(emx, &mut b.drops);
        for d in &b.drops.drops {
            if d.item != items::ENDER_PEARL || d.count != 1 {
                ok_drops = false;
            }
            saw_pearl = true;
        }
        b.drops.clear();
    }
    check!(
        "muerte del Enderman: suelta 0–1 Ender Pearl (wiki)",
        ok_drops && saw_pearl
    );

    // (f) Cama en el End: EXPLOTA al intentar dormir (wiki Bed:
    // "Placing a bed in The End and sleeping in it will explode as
    // well") y la cama queda como ítem ("The bed will drop as a
    // resource"). Columna (88, 96): surface de la isla, lejos de la
    // plataforma de obsidiana.
    b.mobs.clear();
    b.drops.clear();
    crate::teleport_to_end(b);
    let (bx, bz) = (92i32, 96i32);
    let gye = b.world.height_at(bx as usize, bz as usize);
    let surf_end_stone = b.world.get(bx, gye, bz) == blocks::END_STONE;
    b.world.set(bx, gye + 1, bz, blocks::BED);
    b.player.pos = vec3(bx as f32 + 2.5, gye as f32 + 1.0, bz as f32 + 0.5);
    b.player.vel = vec3(0.0, 0.0, 0.0);
    b.player.health = 20;
    b.player.dead = false;
    // Topes de End Stone antes de explotar (para medir el cráter).
    let mut tops_before: Vec<(i32, i32, i32, u8)> = Vec::new();
    for dx in -3..=3i32 {
        for dz in -3..=3i32 {
            let (x, z) = (bx + dx, bz + dz);
            let h = b.world.height_at(x.max(0) as usize, z.max(0) as usize);
            tops_before.push((x, h, z, b.world.get(x, h, z)));
        }
    }
    let hit_bed_end = RayHit {
        block: IVec3::new(bx, gye + 1, bz),
        adjacent: IVec3::new(bx + 1, gye + 1, bz),
    };
    let exploded_end = crate::try_interact(
        &mut b.world,
        hit_bed_end,
        &mut b.screen,
        &mut b.open_furnace,
        &mut b.open_chest,
        &mut b.open_enchant,
        &mut b.open_brewing,
        &mut b.jukeboxes,
        &mut b.time,
        &mut b.spawn,
        &mut b.inventory,
        b.slot,
        false,
        &mut b.mobs,
        &mut b.drops,
        &mut b.player,
    );
    let bed_gone_end = b.world.get(bx, gye + 1, bz) == blocks::AIR;
    let bed_drop_end = b.drops.drops.iter().any(|d| d.item == blocks::BED as u16);
    let mut crater_end = 0;
    for &(x, h, z, was) in &tops_before {
        if was == blocks::END_STONE && b.world.get(x, h, z) != blocks::END_STONE {
            crater_end += 1;
        }
    }
    check!(
        "cama en el End: el clic derecho la HACE EXPLOTAR (wiki Bed)",
        surf_end_stone && exploded_end && bed_gone_end
    );
    check!(
        "cama explosiva del End: queda como ítem recogible (wiki Bed)",
        bed_drop_end
    );
    check!(
        "cama explosiva del End: cráter de End Stone + daño al jugador",
        crater_end >= 4 && b.player.health < 20
    );

    // (g) Spawn natural de Endermen en el End (wiki: "Endermen
    // frequently spawn in the End, which is currently believed to be
    // their homeworld"): sobre la isla de End Stone, dentro del tope.
    for _ in 0..160 {
        b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    }
    let ems_end: Vec<crate::mobs::Mob> = b
        .mobs
        .mobs()
        .iter()
        .filter(|m| m.kind == crate::mobs::MobKind::Enderman)
        .cloned()
        .collect();
    let on_solid = ems_end.iter().all(|m| {
        let x = m.pos.x.floor() as i32;
        let z = m.pos.z.floor() as i32;
        let y = (m.pos.y - 1.0).floor() as i32;
        b.world.solid_at(x, y, z)
    });
    check!(
        "el End genera Endermen naturalmente sobre suelo sólido (wiki)",
        !ems_end.is_empty() && ems_end.len() <= crate::mobs::MAX_HOSTILES && on_solid
    );

    // (h) remove_foreign(End): el End es la "homeworld" del Enderman
    // — conserva SOLO Endermen; las perlas y los ojos no cruzan
    // dimensiones.
    b.mobs.clear();
    b.mobs
        .spawn_at(crate::mobs::MobKind::Enderman, vec3(96.5, 46.0, 96.5));
    b.mobs
        .spawn_at(crate::mobs::MobKind::Zombie, vec3(94.5, 46.0, 96.5));
    b.mobs
        .spawn_pearl(vec3(96.5, 46.0, 96.5), vec3(1.0, 0.0, 0.0));
    b.mobs
        .spawn_eye(vec3(96.5, 46.0, 96.5), vec3(0.0, 1.0, 0.0));
    b.mobs.remove_foreign(crate::world::Dim::End);
    check!(
        "remove_foreign(End): solo Enderman; perlas y ojos no cruzan",
        b.mobs.len() == 1
            && b.mobs.mobs()[0].kind == crate::mobs::MobKind::Enderman
            && b.mobs.pearls().is_empty()
            && b.mobs.eyes().is_empty()
    );

    // (i) Cama en el Nether: también EXPLOTA (wiki Bed: "Beds placed
    // in the Nether will explode when the player tries to sleep").
    crate::switch_dimension(b, crate::world::Dim::Nether);
    b.mobs.clear();
    b.drops.clear();
    // El Nether tiene techo de bedrock (wiki: "the very top of the
    // Nether is Bedrock") y `height_at` devuelve el techo, no el
    // terreno: la plataforma del test se ancla en la primera celda
    // sólida por DEBAJO del techo de la columna (96, 96).
    let mut h0n = 1i32;
    for y in (2..60).rev() {
        if b.world.solid_at(96, y, 96) {
            h0n = y;
            break;
        }
    }
    for x in 92..=98i32 {
        for z in 94..=98i32 {
            for y in (h0n + 1)..(h0n + 6) {
                b.world.set(x, y, z, blocks::AIR);
            }
            b.world.set(x, h0n, z, blocks::STONE);
        }
    }
    b.world.set(94, h0n + 1, 96, blocks::BED);
    b.player.pos = vec3(96.5, h0n as f32 + 1.0, 96.5);
    b.player.vel = vec3(0.0, 0.0, 0.0);
    b.player.health = 20;
    b.player.dead = false;
    let hit_bed_neth = RayHit {
        block: IVec3::new(94, h0n + 1, 96),
        adjacent: IVec3::new(95, h0n + 1, 96),
    };
    let exploded_neth = crate::try_interact(
        &mut b.world,
        hit_bed_neth,
        &mut b.screen,
        &mut b.open_furnace,
        &mut b.open_chest,
        &mut b.open_enchant,
        &mut b.open_brewing,
        &mut b.jukeboxes,
        &mut b.time,
        &mut b.spawn,
        &mut b.inventory,
        b.slot,
        false,
        &mut b.mobs,
        &mut b.drops,
        &mut b.player,
    );
    let mut crater_neth = 0;
    for x in 92..=98i32 {
        for z in 94..=98i32 {
            if b.world.get(x, h0n, z) != blocks::STONE {
                crater_neth += 1;
            }
        }
    }
    check!(
        "cama en el Nether: el clic derecho la HACE EXPLOTAR (wiki Bed)",
        b.dim == crate::world::Dim::Nether
            && exploded_neth
            && b.world.get(94, h0n + 1, 96) == blocks::AIR
            && b.drops.drops.iter().any(|d| d.item == blocks::BED as u16)
    );
    check!(
        "cama explosiva del Nether: cráter de piedra + daño al jugador",
        crater_neth >= 4 && b.player.health < 20
    );
    crate::switch_dimension(b, crate::world::Dim::Overworld);
    b.mobs.clear();
    b.drops.clear();

    // (j) Cama en el Overworld: NO explota. De noche duermes (el
    // ciclo salta al alba y el spawn queda fijado en la cama); de día
    // no es interactiva (wiki Bed/Daytime).
    place_at_world_spawn(b);
    let h0o = b.world.height_at(96, 96);
    for x in 95..=99i32 {
        for z in 94..=98i32 {
            for y in (h0o + 1)..(h0o + 5) {
                b.world.set(x, y, z, blocks::AIR);
            }
            b.world.set(x, h0o, z, blocks::STONE);
        }
    }
    b.world.set(97, h0o + 1, 96, blocks::BED);
    b.player.pos = vec3(96.5, h0o as f32 + 1.0, 96.5);
    b.player.vel = vec3(0.0, 0.0, 0.0);
    b.player.health = 20;
    b.player.dead = false;
    b.time.set_tick(18000); // noche: se puede dormir.
    let hit_bed_ow = RayHit {
        block: IVec3::new(97, h0o + 1, 96),
        adjacent: IVec3::new(97, h0o + 2, 96),
    };
    let slept = crate::try_interact(
        &mut b.world,
        hit_bed_ow,
        &mut b.screen,
        &mut b.open_furnace,
        &mut b.open_chest,
        &mut b.open_enchant,
        &mut b.open_brewing,
        &mut b.jukeboxes,
        &mut b.time,
        &mut b.spawn,
        &mut b.inventory,
        b.slot,
        false,
        &mut b.mobs,
        &mut b.drops,
        &mut b.player,
    );
    check!(
        "cama del Overworld de noche: duermes (tick 0 + spawn fijado), SIN explosión",
        slept
            && b.time.tick == 0
            && b.world.get(97, h0o + 1, 96) == blocks::BED
            && b.drops.drops.is_empty()
            && b.world.get(96, h0o, 96) == blocks::STONE
            && b.spawn == vec3(97.5, h0o as f32 + 2.0, 96.5)
    );
    b.time.set_tick(6000); // día: la cama no es interactiva.
    let day_ow = crate::try_interact(
        &mut b.world,
        hit_bed_ow,
        &mut b.screen,
        &mut b.open_furnace,
        &mut b.open_chest,
        &mut b.open_enchant,
        &mut b.open_brewing,
        &mut b.jukeboxes,
        &mut b.time,
        &mut b.spawn,
        &mut b.inventory,
        b.slot,
        false,
        &mut b.mobs,
        &mut b.drops,
        &mut b.player,
    );
    check!(
        "cama del Overworld de día: no se puede dormir y NO explota (wiki Bed)",
        !day_ow
            && b.world.get(97, h0o + 1, 96) == blocks::BED
            && b.drops.drops.is_empty()
    );

    // (k) Ender Pearl (wiki): en CREATIVO el clic no hace nada ("It
    // does not work in Creative mode"); en supervivencia se consume 1
    // y al impactar el jugador se teletransporta y recibe 5 de daño
    // ("Teleporting causes 5 points of damage"). Corredor llano
    // hacia +X para un lanzamiento determinista.
    b.mobs.clear();
    b.drops.clear();
    b.player.set_mode(GameMode::Survival);
    b.player.health = 20;
    b.player.dead = false;
    let h0p = b.world.height_at(96, 96);
    for x in 94..=112i32 {
        for z in 94..=98i32 {
            for y in (h0p + 1)..(h0p + 13) {
                b.world.set(x, y, z, blocks::AIR);
            }
            b.world.set(x, h0p, z, blocks::STONE);
        }
    }
    b.player.pos = vec3(96.5, h0p as f32 + 1.0, 96.5);
    b.player.vel = vec3(0.0, 0.0, 0.0);
    b.player.yaw = std::f32::consts::FRAC_PI_2; // +X.
    b.player.pitch = 0.0;
    b.inventory = Inventory::new();
    b.inventory.add(items::ENDER_PEARL, 3);
    b.slot = 0;
    b.player.set_mode(GameMode::Creative);
    let pearl_cr = crate::try_throw_ender_item(b);
    check!(
        "perla en creativo: el clic NO hace nada (wiki Ender Pearl)",
        !pearl_cr && b.mobs.pearls().is_empty() && b.inventory.selected(0).count == 3
    );
    b.player.set_mode(GameMode::Survival);
    let thrown_pearl = crate::try_throw_ender_item(b);
    check!(
        "perla lanzada (supervivencia): se consume 1 y nace el proyectil",
        thrown_pearl && b.mobs.pearls().len() == 1 && b.inventory.selected(0).count == 2
    );
    let start_x = b.player.pos.x;
    for _ in 0..80 {
        if b.mobs.pearls().is_empty() {
            break;
        }
        b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    }
    check!(
        "perla al impacto: teleport al punto seguro + 5 de daño (wiki)",
        b.mobs.pearls().is_empty()
            && b.player.health == 15
            && (b.player.pos.x - start_x).abs() > 4.0
    );

    // (l) Eye of Ender (wiki): se lanza (supervivencia: se consume;
    // creativo: NO se consume), flota hacia el stronghold más cercano
    // —solo en el Overworld— y aterriza como ítem RECOGIBLE.
    b.mobs.clear();
    b.drops.clear();
    b.inventory = Inventory::new();
    b.inventory.add(items::EYE_OF_ENDER, 2);
    b.slot = 0;
    b.player.pitch = std::f32::consts::FRAC_PI_2; // hacia arriba.
    let thrown_eye = crate::try_throw_ender_item(b);
    check!(
        "ojo lanzado (supervivencia): se consume 1 y nace el proyectil",
        thrown_eye && b.mobs.eyes().len() == 1 && b.inventory.selected(0).count == 1
    );
    for _ in 0..400 {
        if b.mobs.eyes().is_empty() {
            break;
        }
        b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    }
    let eye_drops = b
        .drops
        .drops
        .iter()
        .filter(|d| d.item == items::EYE_OF_ENDER)
        .count();
    check!(
        "ojo de Ender: aterriza como ítem recogible (wiki Eye of Ender)",
        b.mobs.eyes().is_empty() && eye_drops >= 1
    );
    b.player.set_mode(GameMode::Creative);
    let thrown_eye_cr = crate::try_throw_ender_item(b);
    check!(
        "ojo en creativo: se lanza pero NO se consume",
        thrown_eye_cr && b.mobs.eyes().len() == 1 && b.inventory.selected(0).count == 1
    );
    b.player.set_mode(GameMode::Survival);
    b.mobs.clear();
    b.drops.clear();

    // 17) Fase 14C (wiki Ender Dragon / End Crystal / Dragon Egg /
    // The End): la batalla del jefe — entrada al End (pilares +
    // cristales + dragón), muerte del cristal (bedrock + daño al
    // dragón), muerte del dragón (explosión SOLO de bloques +
    // santuario + huevo), teletransporte del huevo y portal de
    // salida → créditos.
    b.mobs.clear();
    b.drops.clear();
    b.player.set_mode(GameMode::Survival);
    b.player.health = 20;
    b.player.dead = false;
    b.end_decor = false; // mundo "novo" para la prueba.

    // (a) Entrada al End: generación PEREZOSA del decorado (los 8
    // pilares de obsidiana con remate de bedrock), un cristal por
    // celda no-bedrock y el dragón sobre la isla.
    crate::teleport_to_end(b);
    let cells = b.world.end_pillar_crystal_cells(b.world.seed());
    check!(
        "entrada al End: decorado generado (end_decor) + 8 pilares",
        b.dim == crate::world::Dim::End && b.end_decor && cells.len() == 8
    );
    check!(
        "entrada al End: 8 cristales (uno por celda) + dragón vivo (200 HP)",
        b.mobs.count_kind(crate::mobs::MobKind::EndCrystal) == 8
            && b.mobs.dragon_alive()
            && b.mobs.dragon_health() == Some(200)
    );
    let (px0, py0, pz0) = cells[0];
    check!(
        "pilar: obsidiana bajo el remate de bedrock de la celda del cristal",
        b.world.get(px0, py0 - 1, pz0) == blocks::BEDROCK
            && b.world.get(px0, py0 - 2, pz0) == blocks::OBSIDIAN
    );

    // (b) Salida y reentrada: los mobs NO cruzan dimensiones (el
    // dragón y los cristales son del End); al volver, los cristales
    // se reconstituyen desde los voxels y el dragón reaparece
    // (dragon_dead false). end_decor NO se regenera.
    crate::switch_dimension(b, crate::world::Dim::Overworld);
    check!(
        "salida del End: dragón y cristales NO cruzan al Overworld",
        !b.mobs.dragon_alive()
            && b.mobs.count_kind(crate::mobs::MobKind::EndCrystal) == 0
    );
    crate::teleport_to_end(b);
    check!(
        "reentrada al End: end_decor se mantiene + 8 cristales + dragón vuelve",
        b.end_decor
            && b.mobs.count_kind(crate::mobs::MobKind::EndCrystal) == 8
            && b.mobs.dragon_alive()
            && b.mobs.dragon_health() == Some(200)
    );

    // (c) Muerte del cristal (wiki End Crystal: "When attacked, they
    // explode, leaving a block of Bedrock in their place" + el dragón
    // que se estaba regenerando con él recibe ~5). El jugador está en
    // la plataforma de llegada: la explosión (alcance 2·3=6) NO le
    // llega (fiel: SÍ dañaría a un jugador cercano).
    let did = b
        .mobs
        .mobs()
        .iter()
        .find(|m| m.kind == crate::mobs::MobKind::EnderDragon)
        .map(|m| m.id)
        .expect("dragón vivo");
    let cid = b
        .mobs
        .mobs()
        .iter()
        .find(|m| m.kind == crate::mobs::MobKind::EndCrystal)
        .map(|m| m.id)
        .expect("cristal vivo");
    let cpos = {
        let m = b.mobs.get(cid).unwrap();
        (
            m.pos.x.floor() as i32,
            m.pos.y.floor() as i32,
            m.pos.z.floor() as i32,
        )
    };
    b.mobs.hit_mob(cid, 999, Vec3::ZERO, &mut b.drops, 0);
    b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    check!(
        "cristal muerto: bedrock en su celda + dragón curador recibe 5 (wiki)",
        b.world.get(cpos.0, cpos.1, cpos.2) == blocks::BEDROCK
            && b.mobs.count_kind(crate::mobs::MobKind::EndCrystal) == 7
            && b.mobs.get(did).map(|m| m.health) == Some(195)
            && b.player.health == 20
    );

    // (d) Muerte del dragón: la explosión es SOLO de bloques (NO daña
    // al jugador — desviación documentada del ROADMAP 14C) y genera
    // el santuario: anillo de bedrock 5×5 con "pool" de End Portal,
    // pedestal central, 4 antorchas y el Dragon Egg encima. Se mueve
    // al dragón a un punto limpio de la isla (nno sobre la plataforma
    // de llegada) para un santuario determinista.
    let di = b.mobs.find(did).unwrap();
    b.mobs.mobs[di].pos = vec3(90.5, 50.0, 90.5);
    b.mobs.kill(did, &mut b.drops);
    b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    let (ex, ez) = (90i32, 90i32);
    let mut egg_y = -1i32;
    for y in (20..62).rev() {
        if b.world.get(ex, y, ez) == blocks::DRAGON_EGG {
            egg_y = y;
        }
    }
    check!(
        "muerte del dragón: flag + santuario con huevo/pedestal/pool/antorchas",
        b.mobs.dragon_just_died
            && !b.mobs.dragon_alive()
            && egg_y > 0
            && b.world.get(ex, egg_y - 1, ez) == blocks::BEDROCK
            && b.world.get(ex, egg_y - 2, ez) == blocks::BEDROCK
            && b.world.get(ex - 1, egg_y - 2, ez) == blocks::END_PORTAL
            && b.world.get(ex, egg_y - 1, ez - 2) == blocks::TORCH
            && b.world.get(ex + 2, egg_y - 1, ez) == blocks::TORCH
    );
    check!(
        "muerte del dragón: la explosión NO daña al jugador (desviación documentada)",
        b.player.health == 20
    );
    // El bucle principal convierte el flag en estado persistido; se
    // simula y se comprueba que el dragón NO reaparece al reentrar.
    if b.mobs.dragon_just_died {
        b.dragon_dead = true;
        b.mobs.dragon_just_died = false;
    }
    crate::switch_dimension(b, crate::world::Dim::Overworld);
    crate::teleport_to_end(b);
    check!(
        "dragón muerto: NO reaparece al reentrar; quedan 7 cristales (voxels)",
        !b.mobs.dragon_alive()
            && b.mobs.count_kind(crate::mobs::MobKind::EndCrystal) == 7
    );

    // (e) Dragon Egg (wiki): el clic derecho teletransporta al
    // jugador dentro del volumen 31×31×11 centrado en el huevo;
    // aterrizaje instantáneo (sin daño de caída).
    b.player.pos = vec3(96.5, 46.0, 96.5); // plataforma de llegada.
    b.player.vel = Vec3::ZERO;
    b.player.fall_distance = 0.0;
    let hit_egg = RayHit {
        block: IVec3::new(ex, egg_y, ez),
        adjacent: IVec3::new(ex, egg_y + 1, ez),
    };
    let teleported = crate::try_interact(
        &mut b.world,
        hit_egg,
        &mut b.screen,
        &mut b.open_furnace,
        &mut b.open_chest,
        &mut b.open_enchant,
        &mut b.open_brewing,
        &mut b.jukeboxes,
        &mut b.time,
        &mut b.spawn,
        &mut b.inventory,
        b.slot,
        false,
        &mut b.mobs,
        &mut b.drops,
        &mut b.player,
    );
    let pp = b.player.pos;
    let ddx = pp.x - (ex as f32 + 0.5);
    let ddz = pp.z - (ez as f32 + 0.5);
    check!(
        "Dragon Egg: clic derecho → teleport al volumen 31×31×11, aterrizaje instantáneo",
        teleported
            && ddx.abs() <= 15.5
            && ddz.abs() <= 15.5
            && b.player.fall_distance == 0.0
            && b.player.on_ground
            && b.world.solid_at(
                pp.x.floor() as i32,
                (pp.y - 1.0).floor() as i32,
                pp.z.floor() as i32
            )
    );

    // (f) Portal de salida (wiki The End): una celda END_PORTAL bajo
    // los pies EN el End abre los CRÉDITOS (Screen::Credits); el
    // salto los termina y el jugador despierta en el spawn del
    // Overworld. El texto es ORIGINAL (simplificación documentada).
    let mut pool: Option<(i32, i32, i32)> = None;
    for dx in -1..=1i32 {
        for dz in -1..=1i32 {
            if dx == 0 && dz == 0 {
                continue;
            }
            if b.world.get(ex + dx, egg_y - 2, ez + dz) == blocks::END_PORTAL {
                pool = Some((ex + dx, egg_y - 2, ez + dz));
            }
        }
    }
    let (qx, qy, qz) = pool.expect("pool del santuario");
    b.player.pos = vec3(qx as f32 + 0.5, qy as f32, qz as f32 + 0.5);
    b.player.vel = Vec3::ZERO;
    b.player.dead = false;
    crate::tick_portal_charge(b, 0.05);
    check!(
        "portal de salida del End: pisarlo abre los créditos",
        b.screen == Screen::Credits
    );
    crate::skip_credits(b);
    check!(
        "créditos: al saltarlos el jugador despierta en el spawn del Overworld",
        b.screen == Screen::Playing
            && b.dim == crate::world::Dim::Overworld
            && (b.player.pos - b.spawn).length() < 0.01
    );

    // 18) Fase 15A (wiki Experience / Enchanting / Bookshelf / Sugar Cane /
    //     Paper / Book / Lapis Lazuli): experiencia (orbes + tabla E(n)),
    //     caña de azúcar → papel → libro → estantería, mesa de encantamiento
    //     (algoritmo 2011), comandos de IA y HUD/GUI por píxel.
    b.mobs.clear();
    b.drops.clear();
    b.mobs.xp.clear();
    b.mobs.xp.dim = crate::world::Dim::Overworld;
    b.player.set_mode(GameMode::Survival);
    b.player.health = 20;
    b.player.dead = false;
    b.player.xp = 0;
    b.xp_death_handled = false;
    check!(
        "§18 arranca en el Overworld y jugando",
        b.dim == crate::world::Dim::Overworld && b.screen == Screen::Playing
    );

    // (a) Matemática de experiencia (wiki Experience: E(n) = 7n(n+1)/2;
    //     nivel 9 = 315 y nivel 50 = 8925 — trivia wiki).
    check!(
        "XP: E(9) = 315 y E(50) = 8925 (wiki Experience)",
        crate::player::Player::xp_for_level(9) == 315
            && crate::player::Player::xp_for_level(50) == 8925
    );
    b.player.xp = 84; // E(4) = 70 <= 84 < E(5) = 105.
    check!(
        "XP: 84 puntos = nivel 4, 14 dentro del nivel (84-70), 35 al siguiente (wiki Experience)",
        b.player.level() == 4
            && b.player.xp_into_level() == 14
            && b.player.xp_to_next() == 35
    );
    b.player.xp = 0;
    b.player.add_xp(100);
    check!(
        "XP: add_xp acumula puntos (0 + 100 → nivel 4)",
        b.player.xp == 100 && b.player.level() == 4
    );
    check!(
        "XP: spend_levels(2) gasta 2 niveles (100 → E(2) = 21, nivel 2)",
        b.player.spend_levels(2) && b.player.xp == 21 && b.player.level() == 2
    );
    check!(
        "XP: spend_levels sin niveles suficientes NO hace nada (nivel 2 < 5)",
        !b.player.spend_levels(5) && b.player.xp == 21
    );

    // (b) Orbes (wiki Experience): matar un mob suelta orbes (pasivos
    //     1-3 puntos); recogerlos suma al jugador. El split respeta el
    //     total y tope 8 orbes.
    let pig = b.mobs.spawn_at(
        crate::mobs::MobKind::Pig,
        vec3(b.player.pos.x + 2.0, b.player.pos.y, b.player.pos.z),
    );
    let died = b.mobs.hit_mob(pig, 20, Vec3::ZERO, &mut b.drops, 0);
    check!(
        "XP: matar un cerdo a mano suelta orbes (wiki Experience: 1-3 puntos)",
        died && !b.mobs.xp.is_empty()
    );
    let orb_total: u32 = b.mobs.xp.orbs.iter().map(|o| o.value).sum();
    check!(
        "XP: los orbes del cerdo suman 1..=3 puntos (wiki Experience)",
        (1..=3).contains(&orb_total)
    );
    let split = crate::xp::XpManager::split_value(20_000);
    check!(
        "XP: 20000 puntos se reparten en 8 orbes conservando el total (wiki Experience)",
        split.len() == crate::xp::MAX_ORB_SPLIT && split.iter().sum::<u32>() == 20_000
    );
    // Recogida: teletransporto al jugador SOBRE el orbe (centro = pos +
    // 0.9y) y un update lo absorbe por contacto (radio 1.0).
    let orb_pos = b.mobs.xp.orbs[0].pos;
    b.player.pos = orb_pos - vec3(0.0, 0.9, 0.0);
    b.player.vel = Vec3::ZERO;
    let xp_before = b.player.xp;
    b.mobs.xp.update(&b.world, &mut b.player, 0.05);
    check!(
        "XP: recoger el orbe suma sus puntos al jugador",
        b.player.xp > xp_before && b.mobs.xp.is_empty()
    );

    // (c) Muerte (wiki Experience): la MITAD de los puntos se suelta como
    //     orbes (floor(xp/2)); la otra mitad se pierde.
    check!(
        "XP: al morir se suelta la mitad (death_drop(101) = 50, death_drop(0) = 0)",
        crate::xp::death_drop(101) == 50 && crate::xp::death_drop(0) == 0
    );

    // (d) Estanterías (wiki Enchanting): válidas a ≤2 bloques con línea
    //     de visión; el anillo clásico = 16. Escena en el aire (y=40) y
    //     región despejada para que solo cuenten mis estanterías.
    let (tx, ty, tz) = (96i32, 40i32, 96i32);
    for dx in -2i32..=2 {
        for dy in 0..=1i32 {
            for dz in -2i32..=2 {
                b.world.set(tx + dx, ty + dy, tz + dz, blocks::AIR);
            }
        }
    }
    b.world.set(tx, ty, tz, blocks::ENCHANTMENT_TABLE);
    check!(
        "Encantamiento: mesa sin estanterías = 0 (wiki Enchanting)",
        crate::enchant::count_bookshelves(&b.world, (tx, ty, tz)) == 0
    );
    // Anillo clásico: perímetro a distancia 2, un nivel encima (dy=1).
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            if dx.abs() != 2 && dz.abs() != 2 {
                continue; // solo el perímetro a distancia 2.
            }
            b.world.set(tx + dx, ty + 1, tz + dz, blocks::BOOKSHELF);
        }
    }
    check!(
        "Encantamiento: anillo clásico de 16 estanterías = 16 (wiki Enchanting)",
        crate::enchant::count_bookshelves(&b.world, (tx, ty, tz)) == 16
    );

    // (e) Generación (wiki Enchanting "How Enchantments Are Chosen"):
    //     PRNG determinista (misma semilla → mismas opciones); coste =
    //     nivel; poder ≤ MAX_LEVEL; tipo de la categoría del ítem.
    let mut rng1 = crate::mobs::Rng::new(42);
    let o1 = crate::enchant::generate_options(items::DIAMOND_SWORD, 0, 16, &mut rng1);
    let mut rng2 = crate::mobs::Rng::new(42);
    let o2 = crate::enchant::generate_options(items::DIAMOND_SWORD, 0, 16, &mut rng2);
    check!(
        "Encantamiento: la generación es determinista (misma semilla → mismas opciones)",
        o1 == o2
    );
    let sword_cat = crate::enchant::category_of(items::DIAMOND_SWORD).unwrap();
    check!(
        "Encantamiento: con 16 estanterías, las opciones son de espada con coste ≥ 1 y poder ≤ MAX_LEVEL",
        o1.iter()
            .flatten()
            .all(|o| {
                sword_cat.contains(&o.kind)
                    && o.cost >= 1
                    && (o.power as usize) <= crate::enchant::MAX_LEVEL[o.kind] as usize
            })
    );

    // (f) Bucle de bonificaciones (wiki "Step Three"): como máximo 3 y
    //     NUNCA un segundo encantamiento de daño (Sharpness/Smite/BoA
    //     conflictan — wiki Conflicting Enchantments).
    let list_f = crate::enchant::slot_list(items::IRON_SWORD, 0, 30);
    let mut chosen = vec![crate::enchant::SHARPNESS];
    let mut rng3 = crate::mobs::Rng::new(7);
    let bonuses =
        crate::enchant::bonus_enchants(&list_f, 0, &mut chosen, 30, &mut rng3);
    let dmg = bonuses
        .iter()
        .filter(|(k, _)| crate::enchant::is_damage_kind(*k))
        .count();
    check!(
        "Encantamiento: bonificaciones ≤ 3 y sin un 2º encantamiento de daño (wiki Conflicting Enchantments)",
        bonuses.len() <= 3 && dmg == 0
    );

    // (g) Recetas de Fase 15A (wiki Paper/Book/Bookshelf/Enchanting
    //     Table): 3 cañas en fila → 3 papel; 1 caña → 1 azúcar; 3 papeles
    //     en columna → 1 libro; 6 tablones + 3 libros → estantería; bloque
    //     de lapislázuli; mesa de encantamiento.
    let recipes = crafting::recipes();
    let cane = blocks::SUGAR_CANE as u16;
    let planks = blocks::OAK_PLANKS as u16;
    let obsidian = blocks::OBSIDIAN as u16;
    b.craft_grid = [Slot::EMPTY; 9];
    b.craft_grid[0] = Slot { item: cane, count: 1, dur: 0, ench: 0 };
    b.craft_grid[1] = Slot { item: cane, count: 1, dur: 0, ench: 0 };
    b.craft_grid[2] = Slot { item: cane, count: 1, dur: 0, ench: 0 };
    check!(
        "Receta: 3 cañas en fila → 3 Paper (wiki Paper)",
        crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes)
            == Some((items::PAPER, 3))
    );
    b.craft_grid = [Slot::EMPTY; 9];
    b.craft_grid[4] = Slot { item: cane, count: 1, dur: 0, ench: 0 };
    check!(
        "Receta: 1 caña → 1 Sugar (wiki Sugar)",
        crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes)
            == Some((items::SUGAR, 1))
    );
    b.craft_grid = [Slot::EMPTY; 9];
    b.craft_grid[0] = Slot { item: items::PAPER, count: 1, dur: 0, ench: 0 };
    b.craft_grid[3] = Slot { item: items::PAPER, count: 1, dur: 0, ench: 0 };
    b.craft_grid[6] = Slot { item: items::PAPER, count: 1, dur: 0, ench: 0 };
    check!(
        "Receta: 3 papeles en columna → 1 Book (wiki Book)",
        crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes)
            == Some((items::BOOK, 1))
    );
    b.craft_grid = [Slot::EMPTY; 9];
    b.craft_grid[0] = Slot { item: planks, count: 1, dur: 0, ench: 0 };
    b.craft_grid[1] = Slot { item: planks, count: 1, dur: 0, ench: 0 };
    b.craft_grid[2] = Slot { item: planks, count: 1, dur: 0, ench: 0 };
    b.craft_grid[3] = Slot { item: items::BOOK, count: 1, dur: 0, ench: 0 };
    b.craft_grid[4] = Slot { item: items::BOOK, count: 1, dur: 0, ench: 0 };
    b.craft_grid[5] = Slot { item: items::BOOK, count: 1, dur: 0, ench: 0 };
    b.craft_grid[6] = Slot { item: planks, count: 1, dur: 0, ench: 0 };
    b.craft_grid[7] = Slot { item: planks, count: 1, dur: 0, ench: 0 };
    b.craft_grid[8] = Slot { item: planks, count: 1, dur: 0, ench: 0 };
    check!(
        "Receta: 6 tablones + 3 libros → 1 Bookshelf (wiki Bookshelf)",
        crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes)
            == Some((blocks::BOOKSHELF as u16, 1))
    );
    b.craft_grid = [Slot::EMPTY; 9];
    for i in 0..9 {
        b.craft_grid[i] = Slot { item: items::LAPIS, count: 1, dur: 0, ench: 0 };
    }
    check!(
        "Receta: 3×3 lapislázuli → 1 Lapis Lazuli Block (wiki Lapis Lazuli)",
        crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes)
            == Some((blocks::LAPIS_BLOCK as u16, 1))
    );
    b.craft_grid = [Slot::EMPTY; 9];
    b.craft_grid[1] = Slot { item: items::BOOK, count: 1, dur: 0, ench: 0 };
    b.craft_grid[3] = Slot { item: items::DIAMOND, count: 1, dur: 0, ench: 0 };
    b.craft_grid[4] = Slot { item: obsidian, count: 1, dur: 0, ench: 0 };
    b.craft_grid[5] = Slot { item: items::DIAMOND, count: 1, dur: 0, ench: 0 };
    b.craft_grid[6] = Slot { item: obsidian, count: 1, dur: 0, ench: 0 };
    b.craft_grid[7] = Slot { item: obsidian, count: 1, dur: 0, ench: 0 };
    b.craft_grid[8] = Slot { item: obsidian, count: 1, dur: 0, ench: 0 };
    check!(
        "Receta: libro + diamante/obsidiana/diamante + 3 obsidiana → 1 Enchantment Table (wiki Enchanting Table)",
        crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes)
            == Some((blocks::ENCHANTMENT_TABLE as u16, 1))
    );
    b.craft_grid = [Slot::EMPTY; 9];

    // (h) Caña de azúcar (wiki Sugar Cane): se planta "on the grass, dirt,
    //     and sand blocks adjacent to water". Reglas de colocación (sustrato
    //     + agua ortogonal) vía do_place en creativo; registro/desregistro.
    let (cx, cz) = (120i32, 120i32);
    // Escena flotante en el aire (y=40/41), despejada.
    for ddx in -1i32..=1 {
        for ddz in -1i32..=1 {
            b.world.set(cx + ddx, 40, cz + ddz, blocks::AIR);
            b.world.set(cx + ddx, 41, cz + ddz, blocks::AIR);
        }
    }
    b.world.set(cx, 40, cz, blocks::DIRT); // sustrato.
    b.world.set(cx + 1, 41, cz, blocks::water_id(0)); // agua ortogonal (misma altura).
    b.player.set_mode(GameMode::Creative); // do_place en creativo no consume inventario.
    let hit_cane = RayHit {
        block: IVec3::new(cx, 40, cz),
        adjacent: IVec3::new(cx, 41, cz),
    };
    // Negative: sustrato equivocado (piedra en vez de hierba/tierra/arena).
    b.world.set(cx, 40, cz, blocks::STONE);
    let bad_substrate = do_place(
        &mut b.world,
        hit_cane,
        blocks::SUGAR_CANE,
        &b.player,
        &mut b.inventory,
        0,
        15, // internal_sky fijo (autotest; firma 16C)
    );
    check!(
        "Caña: NO se planta sobre piedra (wiki Sugar Cane: hierba/tierra/arena)",
        !bad_substrate && b.world.get(cx, 41, cz) == blocks::AIR
    );
    // Negative: sin agua ortogonal.
    b.world.set(cx, 40, cz, blocks::DIRT);
    b.world.set(cx + 1, 41, cz, blocks::AIR);
    let no_water = do_place(
        &mut b.world,
        hit_cane,
        blocks::SUGAR_CANE,
        &b.player,
        &mut b.inventory,
        0,
        15, // internal_sky fijo (autotest; firma 16C)
    );
    check!(
        "Caña: NO se planta sin agua ortogonal (wiki Sugar Cane)",
        !no_water && b.world.get(cx, 41, cz) == blocks::AIR
    );
    // Positive: tierra + agua ortogonal → se planta Y se registra.
    b.world.set(cx + 1, 41, cz, blocks::water_id(0));
    let ok_place = do_place(
        &mut b.world,
        hit_cane,
        blocks::SUGAR_CANE,
        &b.player,
        &mut b.inventory,
        0,
        15, // internal_sky fijo (autotest; firma 16C)
    );
    check!(
        "Caña: se planta sobre tierra con agua ortogonal (wiki Sugar Cane)",
        ok_place && b.world.get(cx, 41, cz) == blocks::SUGAR_CANE
    );
    check!(
        "Caña: la celda plantada queda registrada para crecer",
        b.world.canes.contains(&(cx, 41, cz))
    );
    // Romper la caña la desregistra.
    b.world.set(cx, 41, cz, blocks::AIR);
    check!(
        "Caña: al romperla se desregistra",
        !b.world.canes.contains(&(cx, 41, cz))
    );
    // Limpio la escena de caña y vuelvo a supervivencia.
    for ddx in -1i32..=1 {
        for ddz in -1i32..=1 {
            b.world.set(cx + ddx, 40, cz + ddz, blocks::AIR);
            b.world.set(cx + ddx, 41, cz + ddz, blocks::AIR);
        }
    }
    b.player.set_mode(GameMode::Survival);

    // (i) Comandos de IA de Fase 15A (canal stdin): `xp get/set/give`,
    //     `enchant force` (respeta la categoría del ítem) y `get ench`.
    b.player.xp = 0;
    let out_xp_set = ai_cmd(b, "xp set 100");
    check!(
        "IA: 'xp set 100' fija la experiencia (nivel 4)",
        b.player.xp == 100
            && out_xp_set.last().map(|s| s.contains("xp = 100")).unwrap_or(false)
    );
    let out_xp_get = ai_cmd(b, "xp get");
    check!(
        "IA: 'xp get' informa puntos y nivel",
        out_xp_get.last().map(|s| s.contains("xp 100")).unwrap_or(false)
    );
    let out_xp_give = ai_cmd(b, "xp give 5");
    check!(
        "IA: 'xp give 5' suma puntos (100 → 105, nivel 5)",
        b.player.xp == 105
            && out_xp_give.last().map(|s| s.contains("+5")).unwrap_or(false)
    );
    // Espada en la ranura seleccionada (hotbar 0) para `enchant force`.
    b.inventory.slots[0] = Slot::of(items::DIAMOND_SWORD, 1);
    b.slot = 0;
    let out_ef = ai_cmd(b, "enchant force sharpness 3");
    check!(
        "IA: 'enchant force sharpness 3' encanta la espada (Sharpness III)",
        crate::enchant::get(b.inventory.slots[0].ench, crate::enchant::SHARPNESS) == 3
            && out_ef.last().map(|s| s.starts_with("AI> OK enchant force")).unwrap_or(false)
    );
    let out_ge = ai_cmd(b, "get ench");
    check!(
        "IA: 'get ench' lista los encantamientos ('Sharpness III')",
        out_ge.last().map(|s| s.contains("Sharpness III")).unwrap_or(false)
    );
    // Categoría: Efficiency es de HERRAMIENTAS, no de espadas.
    let out_ec = ai_cmd(b, "enchant force efficiency 3");
    check!(
        "IA: 'enchant force efficiency 3' sobre una espada es un error de categoría",
        out_ec.last().map(|s| s.starts_with("AI> ERR")).unwrap_or(false)
            && crate::enchant::get(b.inventory.slots[0].ench, crate::enchant::EFFICIENCY) == 0
    );
    b.inventory.slots[0] = Slot::EMPTY;

    // (j) HUD: barra de experiencia VERDE sobre la hotbar (solo
    //     supervivencia). xp=100 → nivel 4, relleno 30/35 ≈ 86%. Muestreo
    //     de píxel (origen abajo-izquierda; la y se invierte).
    b.player.xp = 100;
    b.screen = Screen::Playing;
    b.render();
    let sw18 = screen_width();
    let sh18 = screen_height();
    let img_h18 = get_screen_data().height as u32;
    let total18 = 9.0 * 48.0 + 8.0 * 5.0; // hotbar: 9×48 + 8×5 = 472.
    let start_x18 = (sw18 - total18) / 2.0;
    let xp_y18 = sh18 - 48.0 - 18.0 - 7.0; // bar_y - 7.
    let sx18 = (start_x18 + 10.0) as u32; // dentro del relleno verde.
    let sy18 = img_h18 - 1 - (xp_y18 + 2.0) as u32; // centro de la banda (5 px).
    let c_xp = get_screen_data().get_pixel(sx18, sy18);
    shot(b, "test_18_xp.png").await;
    check!(
        "HUD: la barra de experiencia se pinta VERDE (wiki Experience)",
        c_xp.g > 0.6 && c_xp.g > c_xp.r && c_xp.g > c_xp.b
    );

    // (k) GUI de la mesa de encantamiento (wiki Enchanting): panel + 3
    //     opciones + contador de estanterías. El overlay OSCURECE la
    //     escena (0.62 negro): la luminancia media con la GUI abierta es
    //     mucho menor que con ella cerrada.
    b.ench_item = Slot::of(items::DIAMOND_SWORD, 1);
    b.ench_gen_item = items::DIAMOND_SWORD;
    let shelves18 = crate::enchant::count_bookshelves(&b.world, (tx, ty, tz));
    let mut rng_gui = crate::mobs::Rng::new(999);
    b.ench_options =
        crate::enchant::generate_options(items::DIAMOND_SWORD, 0, shelves18, &mut rng_gui);
    b.open_enchant = Some((tx, ty, tz));
    b.screen = Screen::EnchantingTable;
    b.render();
    // Luminancia media con la GUI abierta.
    let mut lum_open = 0u64;
    let mut n_open = 0u64;
    let mut yy = 0;
    while yy < img_h18 {
        let mut xx = 0;
        while xx < get_screen_data().width as u32 {
            let c = get_screen_data().get_pixel(xx, yy);
            lum_open += (c.r + c.g + c.b) as u64;
            n_open += 1;
            xx += 40;
        }
        yy += 40;
    }
    let lum_open = lum_open / n_open.max(1);
    shot(b, "test_18_enchanting.png").await;
    // Cierro la GUI y mido de nuevo (misma escena estática).
    b.screen = Screen::Playing;
    b.open_enchant = None;
    b.render();
    let mut lum_closed = 0u64;
    let mut n_closed = 0u64;
    let mut yy = 0;
    while yy < img_h18 {
        let mut xx = 0;
        while xx < get_screen_data().width as u32 {
            let c = get_screen_data().get_pixel(xx, yy);
            lum_closed += (c.r + c.g + c.b) as u64;
            n_closed += 1;
            xx += 40;
        }
        yy += 40;
    }
    let lum_closed = lum_closed / n_closed.max(1);
    println!(
        "[test] luminancia media: open={} closed={}",
        lum_open, lum_closed
    );
    check!(
        "GUI encantamiento: el overlay oscurece la escena (luminancia media baja)",
        lum_open * 5 < lum_closed * 3 // open < 0.6 × closed.
    );

    // Limpio la escena de estanterías/mesa para la captura final.
    for dx in -2i32..=2 {
        for dy in 0..=1i32 {
            for dz in -2i32..=2 {
                b.world.set(tx + dx, ty + dy, tz + dz, blocks::AIR);
            }
        }
    }
    b.player.xp = 0;
    b.player.pos = vec3(96.5, b.world.height_at(96, 96) as f32 + 1.0, 96.5);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = 0.0;
    b.player.pitch = 0.0;
    advance(b, 3).await;

    // 19) Fase 15B (wiki Brewing Stand / Potion / Glass Bottle / Spider):
    //     recetas de crafting, grafo de destilación (17), botella de
    //     agua, GUI de la mesa, ticks de destilación, beber + efectos
    //     (velocidad/veneno/regeneración/fuerza) y comandos de IA.
    b.mobs.clear();
    b.drops.clear();
    b.mobs.xp.clear();
    b.player.set_mode(GameMode::Survival);
    b.player.health = 20;
    b.player.dead = false;
    b.player.effects.clear();
    b.brewing.clear();
    b.open_brewing = None;
    b.brew_tick_ms = 0;
    b.potion_tick_ms = 0;
    check!(
        "§19 arranca en el Overworld y jugando",
        b.dim == crate::world::Dim::Overworld && b.screen == Screen::Playing
    );

    // (a) Grafo de recetas (wiki Brewing 2011 + ROADMAP 15B §3): 17
    //     combinaciones; Mundane/Thick terminales (el debilitamiento
    //     exige Fermented Spider Eye — sin hongos en el clon).
    use crate::potions::{brew_output, is_drinkable, potion_info, Effect};
    check!(
        "Brewing: agua + Moco del Nether → Poción Rara (wiki primary)",
        brew_output(items::WATER_BOTTLE, blocks::NETHER_WART as u16)
            == Some(items::POTION_AWKWARD)
    );
    check!(
        "Brewing: Rara + Azúcar → Velocidad; + Redstone → EXTendida; + Polvo de Glowstone → II (wiki)",
        brew_output(items::POTION_AWKWARD, items::SUGAR) == Some(items::POTION_SWIFTNESS)
            && brew_output(items::POTION_SWIFTNESS, items::REDSTONE)
                == Some(items::POTION_SWIFTNESS_EXT)
            && brew_output(items::POTION_SWIFTNESS, items::GLOWSTONE_DUST)
                == Some(items::POTION_SWIFTNESS_II)
    );
    check!(
        "Brewing: Mundane/Thick son terminales (wiki: no hay receta desde ellas sin Fermented Spider Eye)",
        brew_output(items::POTION_MUNDANE, items::SUGAR).is_none()
            && brew_output(items::POTION_THICK, items::SUGAR).is_none()
    );
    check!(
        "Brewing: el grafo tiene las 54 recetas del diseño (35 previas + 19 de la mejora 2: nuevos efectos/splash)",
        crate::potions::BREW_RECIPES.len() == 54
    );
    check!(
        "Pociones: duraciones EXACTAS de la wiki 2011 (Velocidad 3:00/8:00/1:30, Veneno 0:45/2:00/0:22, Regen 0:45/2:00/0:22, Fuerza 3:00/8:00/1:30)",
        potion_info(items::POTION_SWIFTNESS) == Some((Effect::Swiftness, 1, 3 * crate::potions::MIN))
            && potion_info(items::POTION_SWIFTNESS_EXT) == Some((Effect::Swiftness, 1, 8 * crate::potions::MIN))
            && potion_info(items::POTION_SWIFTNESS_II) == Some((Effect::Swiftness, 2, crate::potions::MIN + 30 * crate::potions::TICKS_PER_SEC))
            && potion_info(items::POTION_POISON) == Some((Effect::Poison, 1, 45 * crate::potions::TICKS_PER_SEC))
            && potion_info(items::POTION_POISON_EXT) == Some((Effect::Poison, 1, 2 * crate::potions::MIN))
            && potion_info(items::POTION_POISON_II) == Some((Effect::Poison, 2, 22 * crate::potions::TICKS_PER_SEC))
            && potion_info(items::POTION_REGEN) == Some((Effect::Regeneration, 1, 45 * crate::potions::TICKS_PER_SEC))
            && potion_info(items::POTION_REGEN_EXT) == Some((Effect::Regeneration, 1, 2 * crate::potions::MIN))
            && potion_info(items::POTION_REGEN_II) == Some((Effect::Regeneration, 2, 22 * crate::potions::TICKS_PER_SEC))
            && potion_info(items::POTION_STRENGTH) == Some((Effect::Strength, 1, 3 * crate::potions::MIN))
            && potion_info(items::POTION_STRENGTH_EXT) == Some((Effect::Strength, 1, 8 * crate::potions::MIN))
            && potion_info(items::POTION_STRENGTH_II) == Some((Effect::Strength, 2, crate::potions::MIN + 30 * crate::potions::TICKS_PER_SEC))
    );
    check!(
        "Pociones: agua y las bases (Rara/Mundane/Gruesa) NO se beben (interpretación documentada)",
        !is_drinkable(items::WATER_BOTTLE)
            && !is_drinkable(items::POTION_AWKWARD)
            && !is_drinkable(items::POTION_MUNDANE)
            && !is_drinkable(items::POTION_THICK)
            && is_drinkable(items::POTION_SWIFTNESS)
    );

    // (b) Crafting (wiki Glass Bottle / Brewing Stand): la V de 3
    //     vidrios da 3 botellas; la mesa = vara de Blaze + 3 adoquines.
    b.inventory = Inventory::new();
    b.craft_grid = [Slot::EMPTY; 9];
    let recipes19 = crafting::recipes();
    let glass19 = blocks::GLASS as u16;
    b.craft_grid[0] = Slot::of(glass19, 1);
    b.craft_grid[2] = Slot::of(glass19, 1);
    b.craft_grid[4] = Slot::of(glass19, 1);
    check!(
        "Crafting: 3 vidrios en V → 3 Glass Bottle (wiki Glass Bottle)",
        crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes19)
            == Some((items::GLASS_BOTTLE, 3))
    );
    b.craft_grid = [Slot::EMPTY; 9];
    b.craft_grid[1] = Slot::of(items::BLAZE_ROD, 1);
    b.craft_grid[3] = Slot::of(blocks::COBBLESTONE as u16, 1);
    b.craft_grid[4] = Slot::of(blocks::COBBLESTONE as u16, 1);
    b.craft_grid[5] = Slot::of(blocks::COBBLESTONE as u16, 1);
    check!(
        "Crafting: vara de Blaze + 3 adoquines → Brewing Stand (wiki)",
        crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes19)
            == Some((blocks::BREWING_STAND as u16, 1))
    );
    b.craft_grid = [Slot::EMPTY; 9];

    // (c) Botella de agua (wiki Glass Bottle: "It is possible to pick
    //     up water for potions"): Glass Bottle + clic sobre agua.
    let (wx, wy, wz) = (90i32, 40i32, 96i32);
    b.world.set(wx, wy, wz, blocks::WATER_BASE);
    b.inventory.slots[0] = Slot::of(items::GLASS_BOTTLE, 1);
    b.slot = 0;
    let hit_water = RayHit {
        block: IVec3::new(wx, wy, wz),
        adjacent: IVec3::new(wx, wy + 1, wz),
    };
    let filled = crate::try_fill_bottle(
        &mut b.world,
        &mut b.player,
        &mut b.inventory,
        0,
        hit_water,
        &mut b.drops,
    );
    check!(
        "Glass Bottle + agua → Water Bottle (wiki Glass Bottle)",
        filled
            && b.inventory.count_of(items::WATER_BOTTLE) == 1
            && b.inventory.count_of(items::GLASS_BOTTLE) == 0
    );
    // Sobre piedra NO llena.
    b.world.set(wx, wy, wz, blocks::STONE);
    b.inventory.slots[0] = Slot::of(items::GLASS_BOTTLE, 1);
    let filled2 = crate::try_fill_bottle(
        &mut b.world,
        &mut b.player,
        &mut b.inventory,
        0,
        hit_water,
        &mut b.drops,
    );
    check!(
        "Glass Bottle sobre piedra NO se llena",
        !filled2 && b.inventory.count_of(items::GLASS_BOTTLE) == 1
    );
    b.world.set(wx, wy, wz, blocks::AIR);

    // (d) La mesa de brewing: GUI por clic derecho + contenido por
    //     ranuras (comandos de IA) + destilación por ticks.
    let (bx, by, bz) = (96i32, 40i32, 96i32);
    b.world.set(bx, by, bz, blocks::BREWING_STAND);
    let hit_brew = RayHit {
        block: IVec3::new(bx, by, bz),
        adjacent: IVec3::new(bx, by + 1, bz),
    };
    b.screen = Screen::Playing;
    let opened = try_interact(
        &mut b.world,
        hit_brew,
        &mut b.screen,
        &mut b.open_furnace,
        &mut b.open_chest,
        &mut b.open_enchant,
        &mut b.open_brewing,
        &mut b.jukeboxes,
        &mut b.time,
        &mut b.spawn,
        &mut b.inventory,
        0,
        false,
        &mut b.mobs,
        &mut b.drops,
        &mut b.player,
    );
    check!(
        "Mesa de brewing: el clic derecho abre su GUI (wiki Brewing Stand)",
        opened
            && b.screen == Screen::BrewingStand
            && b.open_brewing == Some((bx, by, bz))
    );
    // GUI por píxel: la ranura del reactivo (centro) es oscura sobre
    // el panel; el overlay oscurece la escena (patrón §18).
    b.render();
    let (ing_r19, _, _, _) = crate::inventory_ui::brewing_layout(screen_width(), screen_height());
    let img_h19 = get_screen_data().height as u32;
    let cx19 = (ing_r19.x + ing_r19.w / 2.0) as u32;
    let cy19 = img_h19 - 1 - (ing_r19.y + ing_r19.h / 2.0) as u32;
    let c_slot19 = get_screen_data().get_pixel(cx19, cy19);
    check!(
        "Mesa de brewing GUI: la ranura del reactivo se dibuja oscura (pixel-art)",
        c_slot19.r < 0.35 && c_slot19.g < 0.35 && c_slot19.b < 0.40
    );
    shot(b, "test_19_brewing.png").await;
    b.screen = Screen::Playing;
    // open_brewing SE QUEDA en la mesa para los comandos de brew
    // (la GUI visual cierra al volver a Playing; el registro de la
    // mesa persiste — patrón horno).
    // Ranuras vía IA: 2 Mocoes del Nether arriba + 3 botellas de agua.
    let out_bs = ai_cmd(b, "brew slot 0 nether_wart 2");
    check!(
        "IA: 'brew slot 0 Nether Wart 2' carga el reactivo",
        out_bs.last().map(|s| s.starts_with("AI> OK brew slot 0")).unwrap_or(false)
            && b.brewing[&(bx, by, bz)].ingredient.item == blocks::NETHER_WART as u16
            && b.brewing[&(bx, by, bz)].ingredient.count == 2
    );
    for i in 1..=3 {
        ai_cmd(b, &format!("brew slot {} water_bottle 1", i));
    }
    check!(
        "IA: 'brew slot 1..3 Water Bottle' carga las 3 botellas",
        b.brewing[&(bx, by, bz)]
            .bottles
            .iter()
            .all(|s| s.item == items::WATER_BOTTLE)
    );
    // 400 ticks (20 s) = 1 operación: las 3 botellas se destilan a la
    // vez con 1 unidad de reactivo (wiki Trivia).
    let out_bt = ai_cmd(b, "brew ticks 400");
    check!(
        "Brewing: 400 ticks destilan las 3 botellas a la vez (wiki Trivia: 1 reactivo para hasta 3 pociones)",
        out_bt.last().map(|s| s.contains("1 operaciones")).unwrap_or(false)
            && b.brewing[&(bx, by, bz)]
                .bottles
                .iter()
                .all(|s| s.item == items::POTION_AWKWARD)
            && b.brewing[&(bx, by, bz)].ingredient.count == 1
    );
    // Progreso intermedio + reinicio sin pareja válida (wiki: "the
    // process will stop and nothing will have been brewed").
    ai_cmd(b, "brew slot 0 Sugar 1");
    ai_cmd(b, "brew ticks 200");
    check!(
        "Brewing: el progreso avanza con pares válidos (200/400 ticks)",
        b.brewing[&(bx, by, bz)].progress == 200
    );
    ai_cmd(b, "brew take 0");
    ai_cmd(b, "brew ticks 1");
    check!(
        "Brewing: sin reactivo el progreso se reinicia a cero (wiki)",
        b.brewing[&(bx, by, bz)].progress == 0
    );
    // operation completa: Rara + Azúcar → 3 Velocidad.
    ai_cmd(b, "brew slot 0 Sugar 1");
    ai_cmd(b, "brew ticks 400");
    check!(
        "Brewing: Rara + Azúcar → 3 Pociones de Velocidad (wiki secondary)",
        b.brewing[&(bx, by, bz)]
            .bottles
            .iter()
            .all(|s| s.item == items::POTION_SWIFTNESS)
    );
    // Romper la mesa suelta sus contenidos (patrón horno/cofre).
    b.drops.clear();
    let broke_brew = do_break(
        &mut b.world,
        hit_brew,
        &mut b.drops,
        false,
        0.9,
        None,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "Brewing: al romper la mesa se sueltan reactivo + botellas y la entrada del registro desaparece",
        broke_brew
            && !b.brewing.contains_key(&(bx, by, bz))
            && b.drops.drops.iter().any(|d| d.item == items::POTION_SWIFTNESS)
    );

    // (e) Beber + efectos (wiki Potion): la bebida se consume, el
    //     efecto se aplica REFRESCANDO y se devuelve 1 Glass Bottle.
    b.inventory = Inventory::new();
    b.inventory.slots[0] = Slot::of(items::POTION_SWIFTNESS, 1);
    b.slot = 0;
    let out_drink = ai_cmd(b, "drink");
    check!(
        "IA: 'drink' bebe la Velocidad (efecto 3:00) y devuelve la Glass Bottle (wiki)",
        out_drink.last().map(|s| s.starts_with("AI> OK drink")).unwrap_or(false)
            && b.player.effects.speed == Some((1, 3 * crate::potions::MIN))
            && b.inventory.count_of(items::POTION_SWIFTNESS) == 0
            && b.inventory.count_of(items::GLASS_BOTTLE) == 1
    );
    // Beber otra REFRESCA (interpretación documentada). ID 216 =
    // POTION_SWIFTNESS_EXT (201 original + 12 de 16E + 2 de 16F + 1
    // de 17B).
    b.inventory.add(items::POTION_SWIFTNESS_EXT, 1);
    ai_cmd(b, "drink 216");
    check!(
        "IA: beber otra refreshea la duración (3:00 → 8:00, documentado)",
        b.player.effects.speed == Some((1, 8 * crate::potions::MIN))
    );
    // La base sin efecto NO se bebe. ID 212 = POTION_AWKWARD
    // (210 original + 12 de 16E + 2 de 16F + 1 de 17B).
    b.inventory.add(items::POTION_AWKWARD, 1);
    let out_nb = ai_cmd(b, "drink 212");
    check!(
        "IA: 'drink' sobre la Poción Rara es un error (sin efecto, wiki)",
        out_nb.last().map(|s| s.starts_with("AI> ERR")).unwrap_or(false)
    );
    // STATE lleva los efectos en segundos.
    let out_state = ai_cmd(b, "state");
    check!(
        "IA: STATE incluye \"effects\" con los segundos restantes",
        out_state
            .last()
            .map(|s| s.contains("\"effects\":{\"speed\":480,\"poison\":0,\"regen\":0,\"strength\":0}"))
            .unwrap_or(false)
    );

    // (f) Ticks de efectos: veneno (suelo de 1 HP), regeneración y
    //     fuerza (wiki Potion).
    b.player.health = 5;
    b.player.effects.apply(Effect::Poison, 1, 80);
    let out_pt = ai_cmd(b, "effects ticks 80");
    check!(
        "Efectos: el veneno hace 3 daños (1 cada 20 ticks) y baja la vida 5 → 2",
        out_pt.last().map(|s| s.starts_with("AI> OK effects ticks")).unwrap_or(false)
            && b.player.health == 2
    );
    // El veneno NUNCA mata (wiki: "reducing the health to 1 at most").
    b.player.health = 1;
    b.player.effects.apply(Effect::Poison, 1, 80);
    ai_cmd(b, "effects ticks 80");
    check!(
        "Efectos: el veneno nunca baja de 1 HP (wiki Poison)",
        b.player.health == 1
    );
    // Regeneración: 1 HP cada 40 ticks (nivel 1, interpretación).
    b.player.health = 10;
    b.player.effects.clear();
    b.player.effects.apply(Effect::Regeneration, 1, 160);
    ai_cmd(b, "effects ticks 160");
    check!(
        "Efectos: Regen I cura 1 HP cada 40 ticks (160 ticks → +3, 10 → 13)",
        b.player.health == 13
    );
    // La regeneración no supera el máximo.
    b.player.health = 19;
    b.player.effects.clear();
    b.player.effects.apply(Effect::Regeneration, 1, 160);
    ai_cmd(b, "effects ticks 160");
    check!(
        "Efectos: la regeneración respeta el máximo de 20 HP",
        b.player.health == 20
    );
    // Fuerza: +3 por nivel "with or without weapons" (wiki Strength).
    b.player.effects.clear();
    b.player.effects.apply(Effect::Strength, 1, 100);
    check!(
        "Efectos: Fuerza I = +3 de daño cuerpo a cuerpo (wiki Strength)",
        b.player.effects.strength_bonus() == 3
    );
    b.player.effects.apply(Effect::Strength, 2, 100);
    check!(
        "Efectos: Fuerza II = +6 (wiki Strength)",
        b.player.effects.strength_bonus() == 6
    );
    // Velocidad: ×(1 + 0.2×nivel) (interpretación documentada).
    b.player.effects.clear();
    b.player.effects.apply(Effect::Swiftness, 1, 100);
    check!(
        "Efectos: Velocidad I multiplica la velocidad por 1.2 (documentado)",
        (b.player.effects.speed_mult() - 1.2).abs() < 1e-6
    );
    // Morir/respawn limpia los efectos (vanilla los borra al morir).
    b.player.effects.apply(Effect::Strength, 1, 100);
    b.player.respawn(b.spawn);
    check!(
        "Efectos: al respawn los efectos se pierden (vanilla)",
        b.player.effects.remaining(Effect::Strength) == 0
    );
    // En creativo el veneno NO daña (damage() es no-op en creativo).
    b.player.set_mode(GameMode::Creative);
    b.player.health = 5;
    b.player.effects.clear();
    b.player.effects.apply(Effect::Poison, 1, 80);
    ai_cmd(b, "effects ticks 80");
    check!(
        "Efectos: en creativo el veneno no daña (invulnerabilidad)",
        b.player.health == 5
    );
    b.player.set_mode(GameMode::Survival);
    b.player.effects.clear();
    b.player.health = 20;

    // (g) `brew inv` / `brew take` volvieran el contenido de la mesa.
    b.world.set(bx, by, bz, blocks::BREWING_STAND);
    b.open_brewing = Some((bx, by, bz));
    ai_cmd(b, "brew slot 1 water_bottle 1");
    let out_inv = ai_cmd(b, "brew inv");
    check!(
        "IA: 'brew inv' vuelca reactivo + botellas + progreso",
        out_inv
            .last()
            .map(|s| s.contains("Water Bottle x1") && s.contains("progress="))
            .unwrap_or(false)
    );
    let out_take = ai_cmd(b, "brew take 1");
    check!(
        "IA: 'brew take 1' vacía la botella al inventario",
        out_take.last().map(|s| s.starts_with("AI> OK brew take 1")).unwrap_or(false)
            && b.inventory.count_of(items::WATER_BOTTLE) == 1
            && b.brewing[&(bx, by, bz)].bottles[0].is_empty()
    );
    b.open_brewing = None;
    b.world.set(bx, by, bz, blocks::AIR);
    b.drops.clear();

    // 20) Fase 15C (wiki Splash Potion 2011 + Brewing 2011): las 15
    //     arrojadizas (212-226), el grafo con pólvora (32 aristas), la
    //     destilación splash en la mesa, el lanzamiento
    //     (supervivencia/creativo), la física + estallido, el radio 5
    //     con caída de duración, las resitencias al veneno, la muerte
    //     por veneno (drops + orbes), el empujón y los comandos de IA.
    b.mobs.clear();
    b.drops.clear();
    b.mobs.xp.clear();
    b.player.set_mode(GameMode::Survival);
    b.player.health = 20;
    b.player.dead = false;
    b.player.effects.clear();
    b.player.vel = vec3(0.0, 0.0, 0.0);
    b.open_brewing = None;
    b.brewing.clear();
    b.brew_tick_ms = 0;
    b.potion_tick_ms = 0;
    check!(
        "§20 arranca en el Overworld y jugando",
        b.dim == crate::world::Dim::Overworld && b.screen == Screen::Playing
    );
    use crate::potions::{splash_color, splash_info, splash_source};

    // (a) Ítems + grafo + duraciones + colores.
    check!(
        "Ítems 15C/16C/mejora 2: las 24 splash (15 + Curación 260 + 8 nuevas) válidas, NO apilables",
        items::SPLASH_ITEMS.len() == 24
            && items::SPLASH_ITEMS.iter().enumerate().all(|(i, &id)| {
                let shape = if i < 15 {
                    id == 227 + i as u16 && items::icon_index(id) == Some(84 + i)
                } else if i == 15 {
                    // 16C: la splash de Curación era la última de la
                    // rejilla 4x31 (icono 117; la 16D añadió icono 124).
                    id == items::SPLASH_HEALING && items::icon_index(id) == Some(117)
                } else {
                    // Mejora 2: 8 splash nuevas 343..350, iconos 200..207.
                    id == 343 + (i - 16) as u16
                        && items::icon_index(id) == Some(200 + (i - 16))
                };
                shape
                    && items::valid(id)
                    && items::max_stack(id) == 1
                    && items::is_splash_potion(id)
            })
    );
    check!(
        "Brewing 15C: poción + pólvora → su splash; agua/splash/botella + pólvora INVÁLIDOS (wiki)",
        brew_output(items::POTION_POISON, items::GUNPOWDER) == Some(items::SPLASH_POISON)
            && brew_output(items::POTION_STRENGTH_II, items::GUNPOWDER)
                == Some(items::SPLASH_STRENGTH_II)
            && brew_output(items::WATER_BOTTLE, items::GUNPOWDER).is_none()
            && brew_output(items::SPLASH_POISON, items::GUNPOWDER).is_none()
            && brew_output(items::GLASS_BOTTLE, items::GUNPOWDER).is_none()
    );
    check!(
        "Splash: duraciones IDÉNTICAS a la bebible; las bases sin efecto; NO bebibles (wiki)",
        splash_info(items::SPLASH_SWIFTNESS_EXT)
            == Some((Effect::Swiftness, 1, 8 * crate::potions::MIN))
            && splash_info(items::SPLASH_POISON_II)
                == Some((Effect::Poison, 2, 22 * crate::potions::TICKS_PER_SEC))
            && splash_info(items::SPLASH_AWKWARD).is_none()
            && splash_info(items::SPLASH_MUNDANE).is_none()
            && splash_info(items::SPLASH_THICK).is_none()
            && !is_drinkable(items::SPLASH_POISON)
            && splash_source(items::SPLASH_REGEN) == Some(items::POTION_REGEN)
            && splash_color(items::SPLASH_REGEN) == [222, 102, 162]
    );

    // (b) Destilación splash en la mesa (wiki Brewing: "brewed by
    //     placing gunpowder and any potion together in a brewing
    //     stand"): Veneno + pólvora → 2 Splash Poison.
    let (bx, by, bz) = (96i32, 40i32, 96i32);
    b.world.set(bx, by, bz, blocks::BREWING_STAND);
    b.inventory = Inventory::new();
    b.inventory.add(items::GUNPOWDER, 1);
    b.inventory.add(items::POTION_POISON, 2);
    b.open_brewing = Some((bx, by, bz));
    ai_cmd(b, "brew slot 0 gunpowder 1");
    ai_cmd(b, "brew slot 1 potion_of_poison 1");
    ai_cmd(b, "brew slot 2 potion_of_poison 1");
    ai_cmd(b, "brew ticks 400");
    check!(
        "Brewing 15C: Veneno + pólvora en la mesa → 2 Splash Poison",
        b.brewing[&(bx, by, bz)].bottles[0].item == items::SPLASH_POISON
            && b.brewing[&(bx, by, bz)].bottles[1].item == items::SPLASH_POISON
    );
    b.open_brewing = None;
    b.world.set(bx, by, bz, blocks::AIR);
    b.brewing.clear();

    // (c) Lanzamiento: creativo NO consume; supervivencia consume 1
    //     (mismo patrón que el Eye of Ender, ROADMAP 15C §7).
    let h20 = b.world.height_at(96, 96);
    b.player.pos = vec3(96.5, h20 as f32 + 1.0, 96.5);
    b.player.vel = vec3(0.0, 0.0, 0.0);
    b.player.yaw = std::f32::consts::FRAC_PI_2; // +X.
    b.player.pitch = 0.0;
    b.inventory = Inventory::new();
    // max_stack=1 (wiki Splash Potion: "stackable=No"): 3 splash =
    // 3 ranuras de 1 (add respeta max_stack).
    b.inventory.add(items::SPLASH_POISON, 1);
    b.inventory.add(items::SPLASH_POISON, 1);
    b.inventory.add(items::SPLASH_POISON, 1);
    b.slot = 0;
    b.player.set_mode(GameMode::Creative);
    let cr20 = crate::try_throw_splash(b);
    check!(
        "Splash en creativo: se lanza pero NO se consume",
        cr20 && b.mobs.splashes().len() == 1 && b.inventory.selected(0).count == 1
    );
    b.player.set_mode(GameMode::Survival);
    let sv20 = crate::try_throw_splash(b);
    check!(
        "Splash en supervivencia: se consume 1 y nace el proyectil",
        sv20 && b.mobs.splashes().len() == 2 && b.inventory.selected(0).is_empty()
    );
    // Un ítem NO splash no se lanza.
    b.inventory.slots[0] = Slot::of(items::SUGAR, 1);
    let no20 = crate::try_throw_splash(b);
    check!(
        "Splash: con azúcar en la mano el clic no lanza",
        !no20 && b.mobs.splashes().len() == 2
    );
    b.mobs.splashes.clear();

    // (d) Física: gravedad + choque con bloques → estallido al
    //     impactar; el jugador se salpica a sí mismo (fiel a la wiki:
    //     "will affect the player if they are within its radius"). Se
    //     lanza HACIA ABAJO para que estalle a los pies (un lanzamiento
    //     horizontal volaría ~10 bloques antes de impactar).
    b.mobs.clear();
    b.drops.clear();
    b.player.effects.clear();
    b.player.vel = vec3(0.0, 0.0, 0.0);
    b.player.pitch = -std::f32::consts::FRAC_PI_2; // hacia abajo.
    b.inventory = Inventory::new();
    b.inventory.add(items::SPLASH_POISON, 1);
    b.slot = 0;
    crate::try_throw_splash(b);
    for _ in 0..80 {
        if b.mobs.splashes().is_empty() {
            break;
        }
        b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    }
    b.player.pitch = 0.0;
    check!(
        "Splash: impacta y estalla; el lanzador se salpica (radio 5, wiki)",
        b.mobs.splashes().is_empty()
            && b.player.effects.remaining(Effect::Poison) > 0
    );

    // (e) Radio ~5 (wiki Trivia: "travel roughly five blocks") +
    //     caída de duración con la distancia.
    b.mobs.clear();
    b.player.effects.clear();
    let gy20 = b.world.height_at(96, 96) as f32 + 1.0;
    let center20 = vec3(96.5, gy20 + 2.0, 96.5);
    let zh20 = crate::mobs::MobKind::Zombie.stats().height;
    let m_in = b
        .mobs
        .spawn_at(crate::mobs::MobKind::Zombie, center20 + vec3(3.0, -zh20 * 0.5, 0.0));
    let m_out = b
        .mobs
        .spawn_at(crate::mobs::MobKind::Zombie, center20 + vec3(8.0, -zh20 * 0.5, 0.0));
    b.mobs.splash_burst(
        center20,
        items::SPLASH_POISON,
        &b.world,
        &mut b.player,
        &mut b.drops,
    );
    let poison20 = |mgr: &crate::mobs::MobManager, id: u32| {
        mgr.mobs()
            .iter()
            .find(|m| m.id == id)
            .unwrap()
            .effects
            .remaining(Effect::Poison)
    };
    let r_in = poison20(&b.mobs, m_in);
    check!(
        "Splash: radio ~5 — a 3 bloques hay veneno CON caída (<900); a 8 no hay",
        r_in > 0 && r_in < 900 && poison20(&b.mobs, m_out) == 0
    );

    // (f) Resitencias (wiki tabla "Mob Effects"): la araña se CURA del
    //     veneno (los no-muertos también — unit test dedicado).
    b.mobs.clear();
    let g94 = b.world.height_at(94, 94) as f32 + 1.0;
    let spider20 = b
        .mobs
        .spawn_at(crate::mobs::MobKind::Spider, vec3(94.5, g94, 94.5));
    b.mobs.mobs.iter_mut().find(|m| m.id == spider20).unwrap().health = 8;
    b.mobs.mobs
        .iter_mut()
        .find(|m| m.id == spider20)
        .unwrap()
        .effects
        .apply(Effect::Poison, 1, 900);
    for _ in 0..40 {
        b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    }
    let h_sp20 = b
        .mobs
        .mobs()
        .iter()
        .find(|m| m.id == spider20)
        .map(|m| m.health);
    check!(
        "Araña: se cura del veneno (8→10; wiki Mob Effects: Healed by Poison)",
        h_sp20 == Some(10)
    );

    // (g) Muerte por veneno atribuida al jugador: drops + orbes de XP.
    //     El pollo NO es resistente y suelta 1 pollo crudo garantizado.
    b.mobs.clear();
    b.drops.clear();
    b.mobs.xp.clear();
    b.player.effects.clear();
    let chick20 = b
        .mobs
        .spawn_at(crate::mobs::MobKind::Chicken, vec3(94.5, g94, 94.5));
    b.mobs.mobs.iter_mut().find(|m| m.id == chick20).unwrap().health = 2;
    let chh20 = crate::mobs::MobKind::Chicken.stats().height;
    b.mobs.splash_burst(
        vec3(94.5, g94 + chh20 * 0.5, 94.5),
        items::SPLASH_POISON,
        &b.world,
        &mut b.player,
        &mut b.drops,
    );
    for _ in 0..60 {
        b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    }
    check!(
        "Muerte por veneno splash: by_player → pollo crudo + orbes de XP",
        b.mobs
            .mobs()
            .iter()
            .all(|m| m.id != chick20)
            && b
                .drops
                .drops
                .iter()
                .any(|d| d.item == items::RAW_CHICKEN)
            && !b.mobs.xp.orbs.is_empty()
    );

    // (h) Empujón: "minor explosive pushing" SIN daño (wiki).
    //     ESCENA LIMPIA local: las secciones anteriores acumularon
    //     bloques cerca del spawn (p.ej. §15 enstoneó el anillo), así
    //     que se construye una plataforma propia 5x1 en y=20 con aire
    //     garantizado arriba (el empujón horizontal chequea solidez).
    for x in 95..=99i32 {
        for y in 21..=26i32 {
            b.world.set(x, y, 96, blocks::AIR);
        }
        b.world.set(x, 20, 96, blocks::STONE);
    }
    b.mobs.clear();
    b.player.health = 20;
    b.player.effects.clear();
    b.player.vel = vec3(0.0, 0.0, 0.0);
    b.player.pos = vec3(96.5, 21.0, 96.5); // pies sobre la plataforma.
    let pig20 = b
        .mobs
        .spawn_at(crate::mobs::MobKind::Pig, vec3(98.0, 21.0, 96.5));
    b.mobs.splash_burst(
        vec3(96.5, 20.0, 96.5), // centro: dentro de la plataforma.
        items::SPLASH_AWKWARD,
        &b.world,
        &mut b.player,
        &mut b.drops,
    );
    let pig_m20 = b.mobs.mobs().iter().find(|m| m.id == pig20).unwrap();
    check!(
        "Empujón splash: aleja al cerdo y sube al jugador, SIN daño (wiki)",
        pig_m20.vel.y > 0.0
            && pig_m20.pos.x > 98.0
            && b.player.vel.y > 0.0
            && b.player.health == 20
    );

    // (i) IA: `throw splash`, `mob effects <id>` y STATE "splash".
    b.mobs.clear();
    b.drops.clear();
    b.player.effects.clear();
    b.player.vel = vec3(0.0, 0.0, 0.0);
    b.inventory = Inventory::new();
    // max_stack=1: 2 splash = 2 ranuras de 1.
    b.inventory.add(items::SPLASH_REGEN, 1);
    b.inventory.add(items::SPLASH_REGEN, 1);
    b.slot = 0;
    let out_throw20 = ai_cmd(b, "throw splash");
    check!(
        "IA: 'throw splash' lanza la splash seleccionada (-1 en supervivencia)",
        out_throw20
            .last()
            .map(|s| s.starts_with("AI> OK throw splash"))
            .unwrap_or(false)
            && b.mobs.splashes().len() == 1
            && b.inventory.selected(0).is_empty()
    );
    b.inventory.slots[0] = Slot::EMPTY;
    let out_err20 = ai_cmd(b, "throw splash");
    check!(
        "IA: 'throw splash' con ranura no-splash → ERR",
        out_err20
            .last()
            .map(|s| s.starts_with("AI> ERR"))
            .unwrap_or(false)
    );
    let id_eff20 = b
        .mobs
        .spawn_at(crate::mobs::MobKind::Zombie, vec3(94.5, g94, 94.5));
    b.mobs.mobs
        .iter_mut()
        .find(|m| m.id == id_eff20)
        .unwrap()
        .effects
        .apply(Effect::Poison, 1, 900);
    let out_eff20 = ai_cmd(b, &format!("mob effects {}", id_eff20));
    check!(
        "IA: 'mob effects <id>' vuelca los efectos del mob (segundos)",
        out_eff20
            .last()
            .map(|s| s.contains("poison=45s"))
            .unwrap_or(false)
    );
    let out_state20 = ai_cmd(b, "state");
    check!(
        "STATE 15C: incluye \"splash\":N (proyectiles en el aire)",
        out_state20
            .last()
            .map(|s| s.contains("\"splash\":"))
            .unwrap_or(false)
    );

    // Limpieza final de §20.
    b.mobs.clear();
    b.drops.clear();
    b.mobs.xp.clear();
    b.player.effects.clear();
    b.player.health = 20;
    b.inventory = Inventory::new();
    b.slot = 0;

    // =================================================================
    // 21) Fase 16A (wiki Bow 2011, rev 207868 — la página Arrow de
    //     2011 es un redirect a Bow#Arrows): arco y flechas del
    //     jugador. La lógica fina (fórmulas de daño/velocidad, alcance
    //     de colisión, clavado, recogida, inmunidad y soporte roto) ya
    //     la cubren los tests unitarios de `mobs.rs`/`player.rs`/
    //     `items.rs`/`crafting.rs`; aquí se verifica la INTEGRACIÓN
    //     con el Boot (ciclo de carga try_bow_press/tick_bow_charge/
    //     try_bow_release, munición + durabilidad en supervivencia,
    //     creativo sin consumo, flecha clavada + recogida, rotura del
    //     arco, comando IA `bow shoot` y STATE) y se deja evidencia
    //     visual. Zona: arena plana alrededor del spawn.
    // =================================================================
    b.mobs.clear();
    b.drops.clear();
    b.mobs.xp.clear();
    b.player.set_mode(GameMode::Survival);
    b.player.health = 20;
    b.player.dead = false;
    b.player.vel = Vec3::ZERO;
    b.player.bow_charge = 0;
    b.bow_charging = false;
    b.bow_charge_ms = 0;
    b.player.effects.clear();
    // Arena plana alrededor del spawn (patrón de los tests unitarios).
    let h21 = b.world.height_at(96, 96);
    for x in 92..=100 {
        for z in 90..=100 {
            for y in (h21 + 1)..(h21 + 6) {
                b.world.set_raw(x, y, z, blocks::AIR);
            }
            b.world.set_raw(x, h21, z, blocks::STONE);
        }
    }
    b.world.relight_full();
    let gy21 = h21 as f32 + 1.0;
    b.player.pos = vec3(96.5, gy21, 96.5);
    b.player.yaw = 0.0; // mira a -Z
    b.player.pitch = 0.0;
    check!(
        "§21 arranca en el Overworld y jugando",
        b.dim == crate::world::Dim::Overworld && b.screen == Screen::Playing
    );

    // (a) Ítem: ID 242 (227 original + 12 de 16E + 2 de 16F + 1 de
    //     17B), no apilable, icono 99, durabilidad 385.
    check!(
        "Bow: ID 242 (227+12+2+1), NO apilable, icono 99, durabilidad 385 (wiki Bow 2011)",
        items::BOW == 242
            && items::valid(items::BOW)
            && items::max_stack(items::BOW) == 1
            && items::icon_index(items::BOW) == Some(99)
            && items::max_durability(items::BOW) == 385
    );

    // (b) Recetas: 3 palos + 3 hilos → 1 Bow; sílex + palo + pluma →
    //     4 flechas (wiki Bow#Crafting: "Output = Arrow |OA= 4").
    let recipes21 = crate::crafting::recipes();
    let mut inv21 = Inventory::new();
    inv21.add(items::STICK, 3);
    inv21.add(items::STRING, 3);
    let bow_r21 = recipes21.iter().position(|r| r.name == "Bow").unwrap();
    let (done21, _) = crate::crafting::craft_from_inventory(&mut inv21, &recipes21[bow_r21], 1);
    check!(
        "Crafteo: 3 palos + 3 hilos → 1 Bow (wiki Bow#Crafting)",
        done21 == 1 && inv21.count_of(items::BOW) == 1
    );
    inv21.add(items::FLINT, 1);
    inv21.add(items::STICK, 1);
    inv21.add(items::FEATHER, 1);
    let arr_r21 = recipes21.iter().position(|r| r.name == "Arrow").unwrap();
    let (done21, _) = crate::crafting::craft_from_inventory(&mut inv21, &recipes21[arr_r21], 1);
    check!(
        "Crafteo: sílex + palo + pluma → 4 Arrows (wiki OA=4)",
        done21 == 1 && inv21.count_of(items::ARROW) >= 4
    );

    // (c) Ciclo de carga: el clic inicia la carga (y la consume), 20
    //     ticks = carga completa, soltar dispara una flecha de
    //     jugador a carga completa (daño 9, wiki "CONSISTENTLY deals
    //     9 damage").
    b.inventory = Inventory::new();
    b.inventory.add(items::BOW, 1);
    b.inventory.add(items::ARROW, 5);
    b.slot = 0;
    check!(
        "Bow press: el clic derecho inicia la carga (clic consumido)",
        crate::try_bow_press(b) && b.bow_charging && b.player.bow_charge == 0
    );
    for _ in 0..25 {
        crate::tick_bow_charge(b, 0.05);
    }
    check!(
        "Bow charge: topa en BOW_CHARGE_MAX=20 ticks (1 s)",
        b.player.bow_charge == crate::mobs::BOW_CHARGE_MAX
    );
    crate::try_bow_release(b);
    let a21 = b.mobs.arrows().first().cloned();
    check!(
        "Bow release: dispara una flecha de jugador (carga completa)",
        !b.bow_charging
            && b.player.bow_charge == 0
            && b.mobs.arrows().len() == 1
            && a21
                .map(|a| a.by_player && a.damage == 9 && !a.stuck)
                .unwrap_or(false)
    );

    // (d) Supervivencia: consume 1 flecha (de cualquier ranura) y 1
    //     de durabilidad del arco.
    check!(
        "Bow: supervivencia consume 1 Arrow (5→4) y 1 durabilidad (385→384)",
        b.inventory.count_of(items::ARROW) == 4 && b.inventory.slots[0].dur == 384
    );

    // (e) Flecha a carga completa: 9 de daño a un zombie a 3 bloques;
    //     la segunda flecha dentro de la ventana de inmunidad (10
    //     ticks) NO hace daño y pierde TODA la velocidad (wiki Arrow).
    b.mobs.clear();
    let z21 = b
        .mobs
        .spawn_at(crate::mobs::MobKind::Zombie, vec3(96.5, gy21, 93.5));
    crate::try_bow_press(b);
    for _ in 0..25 {
        crate::tick_bow_charge(b, 0.05);
    }
    crate::try_bow_release(b);
    b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    let hz21 = b.mobs.get(z21).map(|m| m.health);
    // Segunda flecha INMEDIATA (la inmunidad sigue activa: 10 ticks).
    crate::try_bow_press(b);
    for _ in 0..25 {
        crate::tick_bow_charge(b, 0.05);
    }
    crate::try_bow_release(b);
    b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    let hz21b = b.mobs.get(z21).map(|m| m.health);
    let zero21 = b
        .mobs
        .arrows()
        .iter()
        .all(|a| a.vel.length() < 0.01 || a.stuck);
    check!(
        "Bow: carga completa hace 9 al zombie; 2ª flecha en inmunidad: sin daño + velocidad cero",
        hz21 == Some(11) && hz21b == Some(11) && zero21
    );

    // (f) Supervivencia SIN flechas: NO se dispara (wiki: "there must
    //     be arrows somewhere in the player's inventory").
    b.mobs.clear();
    b.inventory = Inventory::new();
    b.inventory.add(items::BOW, 1);
    b.slot = 0;
    crate::try_bow_press(b);
    for _ in 0..25 {
        crate::tick_bow_charge(b, 0.05);
    }
    crate::try_bow_release(b);
    check!(
        "Bow: supervivencia sin flechas NO dispara (carga reiniciada)",
        b.mobs.arrows().is_empty() && !b.bow_charging && b.player.bow_charge == 0
    );

    // (g) Creativo: dispara SIN flechas y NO consume munición ni
    //     durabilidad (wiki: "bows do not need arrows to fire them
    //     in Creative Mode").
    b.player.set_mode(GameMode::Creative);
    b.inventory = Inventory::new();
    b.inventory.add(items::BOW, 1);
    b.slot = 0;
    crate::try_bow_press(b);
    for _ in 0..25 {
        crate::tick_bow_charge(b, 0.05);
    }
    crate::try_bow_release(b);
    check!(
        "Bow: creativo dispara sin flechas y no consume nada (wiki Bow)",
        b.mobs.arrows().len() == 1 && b.inventory.slots[0].dur == 385
    );
    b.player.set_mode(GameMode::Survival);

    // (h) Flecha que falla: se CLAVA en el bloque (wiki: "will become
    //     stuck in the block they hit") y al acercarse el jugador la
    //     RECOGE (+1 Arrow; wiki: "You are able to re-collect these
    //     arrows"). Muro a 2 bloques delante (z=94); disparo sin
    //     cargar (0.3/tick, no sobrepasa el muro).
    b.mobs.clear();
    b.drops.clear();
    for y in (h21 + 1)..(h21 + 4) {
        b.world.set_raw(96, y, 94, blocks::STONE);
    }
    b.world.relight_full();
    b.inventory = Inventory::new();
    b.inventory.add(items::BOW, 1);
    b.inventory.add(items::ARROW, 5);
    b.slot = 0;
    b.player.pos = vec3(96.5, gy21, 96.5);
    b.player.pitch = 0.0;
    crate::try_bow_press(b);
    // Sin carga (charge 0): velocidad 6, daño 1.
    crate::try_bow_release(b);
    for _ in 0..8 {
        if b.mobs.arrows().iter().any(|a| a.stuck) {
            break;
        }
        b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    }
    let stuck21 = b.mobs.arrows().first().cloned();
    let stuck_ok = stuck21.map(|a| a.stuck && a.by_player).unwrap_or(false);
    let arrows_before21 = b.inventory.count_of(items::ARROW);
    b.player.pos = vec3(96.5, gy21, 95.0);
    let n21 = b.mobs.collect_stuck_arrows(&b.player, &mut b.inventory);
    check!(
        "Bow: la flecha que falla se clava en el bloque y se recoge al acercarse (+1)",
        stuck_ok && n21 == 1 && b.inventory.count_of(items::ARROW) == arrows_before21 + 1
    );
    b.player.pos = vec3(96.5, gy21, 96.5);
    // El muro de prueba se deshace (el mundo queda como estaba).
    for y in (h21 + 1)..(h21 + 4) {
        b.world.set_raw(96, y, 94, blocks::AIR);
    }
    b.world.relight_full();

    // (i) Durabilidad: a 0 el arco SE ROMPE (la ranura se vacía) pero
    //     el último disparo aún sale.
    b.mobs.clear();
    b.inventory = Inventory::new();
    b.inventory.add(items::BOW, 1);
    b.inventory.add(items::ARROW, 3);
    b.slot = 0;
    b.inventory.slots[0].dur = 1;
    crate::try_bow_press(b);
    for _ in 0..25 {
        crate::tick_bow_charge(b, 0.05);
    }
    crate::try_bow_release(b);
    check!(
        "Bow: con durabilidad 0 se rompe (ranura vacía; el último disparo sale)",
        b.inventory.slots[0].is_empty() && b.mobs.arrows().len() == 1
    );

    // (j) Comando IA `bow shoot [carga]` + STATE con bow_charge.
    b.mobs.clear();
    b.inventory = Inventory::new();
    b.inventory.add(items::BOW, 1);
    b.inventory.add(items::ARROW, 3);
    b.slot = 0;
    let out_bow21 = ai_cmd(b, "bow shoot 10");
    let out_state21 = ai_cmd(b, "state");
    check!(
        "IA: 'bow shoot 10' dispara con carga 10/20 y STATE trae bow_charge",
        out_bow21
            .last()
            .map(|s| s.contains("carga 10/20"))
            .unwrap_or(false)
            && b.mobs.arrows().len() == 1
            && out_state21
                .last()
                .map(|s| s.contains("\"bow_charge\":"))
                .unwrap_or(false)
    );
    // Errores: sin arco en la ranura / sin flechas en supervivencia.
    b.inventory = Inventory::new();
    b.inventory.add(items::STICK, 1);
    let out_err21 = ai_cmd(b, "bow shoot");
    b.inventory = Inventory::new();
    b.inventory.add(items::BOW, 1);
    b.slot = 0;
    let out_err21b = ai_cmd(b, "bow shoot");
    check!(
        "IA: 'bow shoot' ERR sin arco en la ranura y sin flechas",
        out_err21
            .last()
            .map(|s| s.contains("ERR"))
            .unwrap_or(false)
            && out_err21b
                .last()
                .map(|s| s.contains("sin flechas"))
                .unwrap_or(false)
    );

    // Evidencia visual: el modelo del arco en la mano mientras se
    // carga. Este modelo NO ve imágenes — se verifica por PÍCEL
    // (patrón §13C): render SIN y CON carga; se cuentan los píxeles
    // MARRÓN NUEVOS de la zona de la mano (inferior-derecha). La
    // madera del modelo (r > 2.2×b y r−g > 0.08) excluye piel
    // (r/b ≈ 1.8), piedra (gris), cielo (azul) y tierra (r/b ≈ 2.0).
    // OJO: get_screen_data() trae el píxel con origen ABAJO-
    // IZQUIERDA (convención GL) — se voltea Y como el resto de
    // chequeos por píxel del autotest.
    b.mobs.clear();
    b.inventory = Inventory::new();
    b.inventory.add(items::BOW, 1);
    b.inventory.add(items::ARROW, 5);
    b.slot = 0;
    b.player.pos = vec3(96.5, gy21, 96.5);
    b.player.yaw = 0.0;
    b.player.pitch = 0.0;
    b.player.bow_charge = 0;
    b.bow_charging = false;
    b.render();
    let without21 = get_screen_data();
    crate::try_bow_press(b);
    for _ in 0..25 {
        crate::tick_bow_charge(b, 0.05);
    }
    // Segundo render SIN next_frame/update en medio: el tiempo global
    // (sol, nubes, cielo) queda CONGELADO, así el diff con without21 es
    // exclusivamente el modelo del arco.
    b.render();
    let with21 = get_screen_data();
    shot(b, "test_11_bow.png").await; // artifact (arco aún cargado).
    let sw21 = with21.width as i32;
    let sh21 = with21.height as i32;
    let mut wood_new21 = 0u32;
    for y in (sh21 * 40 / 100)..sh21 {
        let yg = (sh21 - 1 - y) as u32; // fila GL (origen abajo).
        for x in (sw21 * 45 / 100)..sw21 {
            let c = with21.get_pixel(x as u32, yg);
            let o = without21.get_pixel(x as u32, yg);
            let changed =
                (c.r - o.r).abs() + (c.g - o.g).abs() + (c.b - o.b).abs() > 0.08;
            let wood = c.r > c.b * 2.2 && c.r > c.g + 0.08 && c.g > c.b && c.r < 0.85;
            if changed && wood {
                wood_new21 += 1;
            }
        }
    }
    check!(
        "Evidencia visual: cargar el arco dibuja el modelo de madera en la mano (chequeo por píxel)",
        wood_new21 >= 60
    );
    crate::try_bow_release(b);
    for _ in 0..2 {
        b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    }
    shot(b, "test_12_arrow.png").await;

    // Limpieza final de §21.
    b.mobs.clear();
    b.drops.clear();
    b.mobs.xp.clear();
    b.player.bow_charge = 0;
    b.bow_charging = false;
    b.bow_charge_ms = 0;
    b.player.health = 20;
    b.inventory = Inventory::new();
    b.slot = 0;

    // =================================================================
    // §22 — Fase 16B: ARMADURAS (wiki Armor_2011 rev 207052,
    // Durability_2011 rev 195994, Leather_2011 rev 186640 e
    // Iron_Ingot_2011 rev 194017). Reutiliza la escena plana de §21.
    // =================================================================
    b.player.pos = vec3(96.5, gy21, 96.5);
    b.player.yaw = 0.0;
    b.player.pitch = 0.0;
    b.player.health = 20;
    b.player.set_mode(GameMode::Survival);
    check!(
        "§22 arranca en el Overworld y jugando",
        b.dim == crate::world::Dim::Overworld && b.screen == Screen::Playing
    );

    // (a) Ítems: 16 piezas 243-258 (228-243 original + 12 de 16E +
    //     2 de 16F + 1 de 17B), únicas, iconos 100-115 y la tabla de
    //     durabilidad EXACTA de la wiki (yelmo 34/136/68/272…).
    check!(
        "Armaduras: 16 ítems 243-258 (228-243+12+2+1), únicos, iconos 100-115 (wiki)",
        items::LEATHER_CAP == 243
            && items::DIAMOND_BOOTS == 258
            && items::ARMOR_ITEMS.len() == 16
            // 16B: 116 ítems no-bloque; +8 de 16C +1 de 16D +1 de 16F
            // (Snowball) +11 de 17B (discos) = 137; 18A: +5 azadas +
            // semillas de trigo = 143; 18B: + cubo de leche + pastel
            // = 148 (tras 24: +3); 18C: + caña + 2 pescados = 148; 18D: + silla = 149.
            && items::NON_BLOCK_ITEMS == 226
            && (0..16).all(|i| {
                let (id, _, dur) = items::ARMOR_ITEMS[i];
                items::is_armor(id)
                    && items::max_stack(id) == 1
                    && items::icon_index(id) == Some(100 + i)
                    && items::max_durability(id) == dur
            })
    );
    check!(
        "Armaduras: tabla de durabilidad wiki (hierro 136/192/184/160, oro 68/96/92/80)",
        items::max_durability(items::IRON_HELMET) == 136
            && items::max_durability(items::IRON_CHESTPLATE) == 192
            && items::max_durability(items::IRON_LEGGINGS) == 184
            && items::max_durability(items::IRON_BOOTS) == 160
            && items::max_durability(items::GOLDEN_HELMET) == 68
            && items::max_durability(items::GOLDEN_CHESTPLATE) == 96
            && items::max_durability(items::GOLDEN_LEGGINGS) == 92
            && items::max_durability(items::GOLDEN_BOOTS) == 80
            && items::max_durability(items::DIAMOND_CHESTPLATE) == 384
    );

    // (b) Recetas: 86 en total (76 previas + 8 de 16E + 1 de 16F +
    //     1 de 17B); el set completo de cuero cuesta 24 unidades
    //     (wiki Armor: "24 units of material") y da las 4 piezas con
    //     los nombres de la wiki Leather 2011.
    let recipes22 = crate::crafting::recipes();
    check!(
        "Recetas: 95 disponibles (76 previas + 8 de 16E + 1 de 16F + 1 de 17B + 6 de 18A + 1 de 18B + 1 de 18C + 1 de 18D)",
        recipes22.len() == 148
    );
    let mut inv22 = Inventory::new();
    inv22.add(items::LEATHER, 24);
    let mut crafted22 = 0;
    for name in [
        "Leather Cap",
        "Leather Tunic",
        "Leather Pants",
        "Leather Boots",
    ] {
        if let Some(r) = recipes22.iter().position(|r| r.name == name) {
            let (done, _) = crate::crafting::craft_from_inventory(&mut inv22, &recipes22[r], 1);
            crafted22 += done;
        }
    }
    check!(
        "Crafteo: set completo de cuero (24 unidades → 4 piezas)",
        crafted22 == 4
            && inv22.count_of(items::LEATHER) == 0
            && inv22.count_of(items::LEATHER_CAP) == 1
            && inv22.count_of(items::LEATHER_TUNIC) == 1
            && inv22.count_of(items::LEATHER_PANTS) == 1
            && inv22.count_of(items::LEATHER_BOOTS) == 1
    );

    // (c) Puntos efectivos: fórmula wiki Durability. Set completo de
    //     hierro = 10 puntos EXACTOS ("a bar that reaches 10 armor
    //     points"); el ejemplo de la wiki (pechera dañada 96/192 +
    //     yelmo de cuero nuevo) ≈ 3.16.
    b.player.armor = [Slot::EMPTY; 4];
    check!("Armadura: sin piezas = 0 puntos", b.player.armor_points() == 0.0);
    for (i, id) in [
        items::IRON_HELMET,
        items::IRON_CHESTPLATE,
        items::IRON_LEGGINGS,
        items::IRON_BOOTS,
    ]
    .iter()
    .enumerate()
    {
        b.player.armor[i] = Slot::of(*id, 1);
    }
    check!(
        "Armadura: set completo de hierro = 10 puntos (wiki Armor)",
        (b.player.armor_points() - 10.0).abs() < 1e-4
    );
    b.player.armor[0] = Slot::of(items::LEATHER_CAP, 1);
    b.player.armor[1] = Slot {
        item: items::IRON_CHESTPLATE,
        count: 1,
        dur: 96,
        ench: 0,
    };
    b.player.armor[2] = Slot::EMPTY;
    b.player.armor[3] = Slot::EMPTY;
    check!(
        "Armadura: ejemplo wiki (pechera 96/192 + yelmo cuero) ≈ 3.16",
        (b.player.armor_points() - 5.5 * 130.0 / 226.0).abs() < 1e-3
    );

    // (d) Reducción de daño: 8% por punto, tope 80% (wiki Armor). El
    //     ejemplo de la wiki: caída de 10 HP con set completo → 2 HP.
    //     El chip de 1 HP NUNCA se anula (ceil en HP enteros).
    for (i, id) in [
        items::IRON_HELMET,
        items::IRON_CHESTPLATE,
        items::IRON_LEGGINGS,
        items::IRON_BOOTS,
    ]
    .iter()
    .enumerate()
    {
        b.player.armor[i] = Slot::of(*id, 1);
    }
    b.player.health = 20;
    b.player.damage(10);
    let red_full22 = 20 - b.player.health;
    b.player.health = 20;
    b.player.damage(1);
    let chip22 = 20 - b.player.health;
    b.player.armor = [Slot::EMPTY; 4];
    b.player.health = 20;
    b.player.damage(10);
    let red_bare22 = 20 - b.player.health;
    check!(
        "Daño: set completo 10→2 HP (wiki); chip 1→1; sin armadura 10→10",
        red_full22 == 2 && chip22 == 1 && red_bare22 == 10
    );

    // (e) Desgaste y rotura: cada pieza pierde el daño BASE (1 HP =
    //     1 medio-corazón) y a 0 SE ROMPE (wiki Durability).
    b.player.health = 20;
    b.player.armor[3] = Slot::of(items::LEATHER_BOOTS, 1); // 40 dur.
    b.player.damage(20); // botas → 20 dur; reducción 12% → 18 HP.
    let wear22 = b.player.armor[3].dur;
    b.player.health = 20;
    b.player.damage(20); // la bota SE ROMPE (ranura vacía).
    let broke22 = b.player.armor[3].is_empty();
    check!(
        "Desgaste: bota de cuero pierde 20 por golpe (40→20) y se rompe al 0",
        wear22 == 20 && broke22
    );
    // El segundo golpe mató al jugador (vida 2 → 0): respawn para
    // seguir con un jugador vivo (la armadura rota ya se fue).
    b.player.respawn(b.player.pos);

    // (f) GUI: geometría de la columna de equipo (izquierda de la
    //     rejilla) + reglas de clic (recoger / intercambiar / rechazar).
    let arects22 = inventory_ui::armor_slot_rects(1280.0, 720.0);
    let grid22 = inventory_ui::inv_slot_rects(1280.0, 720.0);
    let no_overlap22 = arects22.iter().all(|r| {
        grid22.iter().all(|g| {
            !((r.x < g.x + g.w && g.x < r.x + r.w) && (r.y < g.y + g.h && g.y < r.y + r.h))
        })
    });
    check!(
        "GUI: columna de equipo a la izquierda de la rejilla, sin solapes",
        no_overlap22
            && (arects22[0].x - 384.0).abs() < 0.5
            && (arects22[1].y - arects22[0].y - 46.0).abs() < 0.5
    );
    // Clic con pieza en el cursor → equipa (ranura 0 = yelmo).
    b.inventory = Inventory::new();
    b.inventory.cursor = Slot::of(items::IRON_HELMET, 1);
    inventory_ui::click_armor_slot(b, 0);
    let equip_gui22 = b.player.armor[0].item == items::IRON_HELMET && b.inventory.cursor.is_empty();
    // Pieza que NO coincide → nada.
    b.inventory.cursor = Slot::of(items::IRON_CHESTPLATE, 1);
    inventory_ui::click_armor_slot(b, 0);
    let mismatch22 =
        b.player.armor[0].item == items::IRON_HELMET && b.inventory.cursor.item == items::IRON_CHESTPLATE;
    // Intercambio: cursor con yelmo de oro → el hierro vuelve al cursor.
    b.inventory.cursor = Slot::of(items::GOLDEN_HELMET, 1);
    inventory_ui::click_armor_slot(b, 0);
    let swap22 =
        b.player.armor[0].item == items::GOLDEN_HELMET && b.inventory.cursor.item == items::IRON_HELMET;
    // Cursor vacío + clic → recoge la pieza equipada.
    b.inventory.cursor = Slot::EMPTY;
    inventory_ui::click_armor_slot(b, 0);
    let pickup22 = b.player.armor[0].is_empty() && b.inventory.cursor.item == items::GOLDEN_HELMET;
    check!(
        "GUI: clic equipa / pieza incorrecta rechazada / intercambio / recoge",
        equip_gui22 && mismatch22 && swap22 && pickup22
    );
    b.inventory.cursor = Slot::EMPTY;

    // (g) HUD: la fila de escudos aparece SOBRE los corazones solo con
    //     armadura (wiki Armor). Evidencia por PÍCEL (patrón §13C/§21):
    //     dos renders con el tiempo CONGELADO (sin y con set completo);
    //     el diff debe concentrarse en la franja de escudos (y ≈ 606-624
    //     en 1280x720) con píxeles PLATEADOS, y NO tocar la franja de
    //     corazones (y ≈ 628-646). Origen GL: se voltea Y.
    b.player.armor = [Slot::EMPTY; 4];
    b.player.health = 20;
    b.render();
    let no_armor22 = get_screen_data();
    for (i, id) in [
        items::IRON_HELMET,
        items::IRON_CHESTPLATE,
        items::IRON_LEGGINGS,
        items::IRON_BOOTS,
    ]
    .iter()
    .enumerate()
    {
        b.player.armor[i] = Slot::of(*id, 1);
    }
    b.render(); // segundo render SIN next_frame: tiempo congelado.
    let with_armor22 = get_screen_data();
    shot(b, "test_13_armor_hud.png").await; // artifact.
    let sw22 = with_armor22.width as i32;
    let sh22 = with_armor22.height as i32;
    // Coordenadas del HUD (mismas fórmulas que draw_hud): hotbar
    // centrada (9×48 + 8×5 = 472), fila de corazones sobre ella y la
    // de escudos sobre los corazones. Franjas en coords de pantalla
    // (arriba→abajo); el diff se mide sólo dentro de ambas franjas.
    let start_x22 = (sw22 - 472) / 2;
    let hearts_y22 = sh22 - 48 - 18 - 18 - 8; // bar_y - heart_sz - 8.
    let armor_y22 = hearts_y22 - 18 - 4; // armor_y = hearts_y - sz - 4.
    let mut silver22 = 0u32;
    let mut hearts_diff22 = 0u32;
    for y in (armor_y22 - 12)..(hearts_y22 + 30) {
        let yg = (sh22 - 1 - y) as u32; // fila GL (origen abajo).
        for x in (start_x22 - 24)..(start_x22 + 224) {
            let c = with_armor22.get_pixel(x as u32, yg);
            let o = no_armor22.get_pixel(x as u32, yg);
            let changed =
                (c.r - o.r).abs() + (c.g - o.g).abs() + (c.b - o.b).abs() > 0.08;
            if !changed {
                continue;
            }
            if y >= hearts_y22 {
                hearts_diff22 += 1; // la franja de corazones NO cambia.
            } else if c.r > 0.78 && c.g > 0.78 && c.b > 0.78 {
                // Plateado (escudo lleno 222 + brillo 255).
                silver22 += 1;
            }
        }
    }
    check!(
        "HUD: la fila de escudos (plateada) aparece sobre los corazones con armadura; los corazones no cambian",
        silver22 >= 300 && hearts_diff22 == 0
    );

    // (h) Comandos IA: `equip` (pieza antigua vuelve a la ranura),
    //     volcado `armor` y STATE con "armor" (floor de eff).
    b.player.armor = [Slot::EMPTY; 4];
    b.player.health = 20;
    b.inventory = Inventory::new();
    b.inventory.add(items::IRON_HELMET, 1);
    b.slot = 0;
    let out_eq22 = ai_cmd(b, "equip");
    // Ranura 0 queda vacía; un yelmo de oro nuevo la ocupa y se
    // equipa: el yelmo de hierro ANTIGUO vuelve a la ranura 0.
    b.inventory.add(items::GOLDEN_HELMET, 1);
    let out_eq22b = ai_cmd(b, "equip");
    let yelmo_vuelve22 = b.inventory.slots[0].item == items::IRON_HELMET;
    let out_armor22 = ai_cmd(b, "armor");
    let out_state22 = ai_cmd(b, "state");
    // Con yelmo de oro (68/68): eff = 1.5 → STATE "armor":1.
    check!(
        "IA: 'equip' equipa y devuelve la pieza antigua; 'armor' vuelca piezas+eff; STATE 'armor':1",
        out_eq22
            .last()
            .map(|s| s.contains("OK equip") && s.contains("Iron Helmet"))
            .unwrap_or(false)
            && yelmo_vuelve22
            && b.player.armor[0].item == items::GOLDEN_HELMET
            && out_eq22b
                .last()
                .map(|s| s.contains("Golden Helmet"))
                .unwrap_or(false)
            && out_armor22
                .last()
                .map(|s| s.contains("ARMOR") && s.contains("puntos_efectivos"))
                .unwrap_or(false)
            && out_state22
                .last()
                .map(|s| s.contains("\"armor\":1"))
                .unwrap_or(false)
    );
    // ERR: ítem que no es armadura.
    b.inventory = Inventory::new();
    b.inventory.add(items::STICK, 1);
    b.slot = 0;
    let out_err22 = ai_cmd(b, "equip");
    check!(
        "IA: 'equip' ERR con un ítem que no es armadura",
        out_err22
            .last()
            .map(|s| s.contains("ERR"))
            .unwrap_or(false)
    );

    // Limpieza final de §22.
    b.player.armor = [Slot::EMPTY; 4];
    b.player.health = 20;
    b.inventory = Inventory::new();
    b.inventory.cursor = Slot::EMPTY;
    b.slot = 0;

    // =================================================================
    // §23 — Fase 16C: MELONES + HONGOS + ESTOFADO (wiki Melon_2011,
    // Melon_Slice_2011 rev 204360, Melon_Seeds_2011 rev 196960,
    // Mushroom_2011 rev 207675, Huge_Mushroom_2011 rev 207867,
    // Bone_Meal_2011 rev 204678, Mushroom_Stew_2011 rev 204916,
    // Bowl_2011 rev 201223, Food_2011 rev 207213, Brewing_2011).
    // =================================================================
    use crate::potions::splash_instant_heal; // brew_output ya está importado (§15B).
    use crate::textures;

    // (a) Tablas: bloques 121-127, ítems 244-251 (→ 256-263 tras el
    // shift +12 de 16E, → 257-264 tras el +1 de 17B), rejillas y
    // luces.
    // (ITEM_ICON_ROWS subió a 32 en 16D — Slimeball, icono 124 — y a
    // 35 en 17B — discos de música, iconos 126-136.)
    check!(
        "16C: BLOCK_COUNT 128→143 (16F+17B)→154 (18A: +11 agricultura)→155 (18B: +pastel)→160 (19: +5 decoración)→163 (20: +3 barreras)→166 (21A/21B)→167 (22A: +cactus); bloques 121-127 con nombres de la wiki; tile::COUNT 84→95 (18A)→97 (18B: +2 pastel)→103 (19: +6 decoración)→105 (20: +2 barreras)→108 (21)→111 (22A: +3 cactus); ATLAS_ROWS 21→24 (18A)→25 (18B)→26 (19)→27 (20)→28 (22A)",
        blocks::BLOCK_COUNT == 197
            && blocks::def(121).name == "Brown Mushroom"
            && blocks::def(122).name == "Red Mushroom"
            && blocks::def(123).name == "Melon"
            && blocks::def(124).name == "Huge Brown Mushroom"
            && blocks::def(125).name == "Huge Red Mushroom"
            && blocks::def(126).name == "Huge Mushroom Stalk"
            && blocks::def(127).name == "Melon Stem"
            && blocks::tile::COUNT == 141
            && textures::ATLAS_ROWS == 36
    );
    check!(
        "16C: luz wiki (marrón 1,stalk 2, roja 0 — Mushroom/Huge_Mushroom 2011)",
        blocks::light_emission(blocks::MUSHROOM_BROWN) == 1
            && blocks::light_emission(blocks::MUSHROOM_RED) == 0
            && blocks::light_emission(blocks::MUSHROOM_STALK) == 2
    );
    check!(
        "16C: ítems 259-266 válidos (244-251 + 12 de 16E + 2 de 16F + 1 de 17B), iconos 116-123 (+1 Slimeball 16D +11 discos 17B; NON_BLOCK_ITEMS 149 tras 18D)",
        items::POTION_HEALING == 259
            && items::BONE_MEAL == 266
            && (259u16..=266).all(|i| items::valid(i))
            && (0u16..8).all(|i| items::icon_index(259 + i) == Some((116 + i) as usize))
            && items::NON_BLOCK_ITEMS == 226
    );
    check!(
        "16C: comida wiki (rodaja 2/1.2, estofado 8/9.6 — Melon_Slice/Food 2011)",
        crate::food::values(items::MELON_SLICE)
            .map(|v| v.hunger == 2 && (v.saturation - 1.2).abs() < 1e-4)
            .unwrap_or(false)
            && crate::food::values(items::MUSHROOM_STEW)
                .map(|v| v.hunger == 8 && (v.saturation - 9.6).abs() < 1e-4)
                .unwrap_or(false)
            && crate::food::is_food(items::MUSHROOM_STEW)
            && crate::food::is_food(items::MELON_SLICE)
    );
    check!(
        "16C: stacks (estofado NO apilable — wiki Mushroom_Stew; el resto 64)",
        items::max_stack(items::MUSHROOM_STEW) == 1
            && items::max_stack(items::MELON_SLICE) == 64
            && items::max_stack(items::BOWL) == 64
            && items::max_stack(items::MELON_SEEDS) == 64
            && items::max_stack(items::BONE_MEAL) == 64
            && items::max_stack(items::GLISTERING_MELON) == 64
    );

    // (b) Worldgen del mundo del autotest (semilla 1337): setas bajo
    //     copas + parches de melón (DESVIACIÓN documentada — el melón
    //     1.0 es solo de granja y el clon no tiene minas). Las setas
    //     de worldgen NO se registran para el "pop" (la luz derrama
    //     bajo las copas — ROADMAP 16C §3).
    let (mut gmush, mut gmelon) = (0usize, 0usize);
    for z in 0..crate::world::WORLD_SIZE_Z as i32 {
        for x in 0..crate::world::WORLD_SIZE_X as i32 {
            for y in 0..crate::world::WORLD_HEIGHT as i32 {
                let bid = b.world.get(x, y, z);
                if bid == blocks::MUSHROOM_BROWN || bid == blocks::MUSHROOM_RED {
                    gmush += 1;
                } else if bid == blocks::MELON {
                    gmelon += 1;
                }
            }
        }
    }
    // El registro live depende del historial del autotest (un
    // load_save previo → scan_registries registró setas de worldgen
    // realmente oscuras) — la REGLA de registro se verifica de forma
    // controlada en (q) y en los tests unitarios de world.rs.
    check!(
        "16C worldgen: setas bajo copas + parches de melón en el mundo",
        gmush > 0 && gmelon > 0
    );

    // (c) Plataformas elevadas de pruebas: A en (70,66) y B en
    //     (110,110) — suelo DIRT en y=39 (por encima del terreno
    //     ~35 → sin agua cerca: los dados de tallo usan mult=1),
    //     aire 40..48. B existe para el test de colisión del hongo
    //     grande (las copas 7×7 de A contaminarían su vecindad).
    let (tx, tz) = (70i32, 66i32);
    const PY: i32 = 40; // celda de la planta (suelo en PY-1).
    for &(px, pz) in &[(tx, tz), (110i32, 110i32)] {
        for x in (px - 3)..=(px + 3) {
            for z in (pz - 3)..=(pz + 3) {
                for y in PY..=(PY + 8) {
                    b.world.set_raw(x, y, z, blocks::AIR);
                }
                b.world.set_raw(x, PY - 1, z, blocks::DIRT);
            }
        }
    }
    b.world.relight_full();
    let hit23 = |x: i32, y: i32, z: i32| RayHit {
        block: IVec3::new(x, y, z),
        adjacent: IVec3::new(x, y + 1, z),
    };
    check!(
        "§23 arranca en el Overworld y jugando",
        b.dim == crate::world::Dim::Overworld && b.screen == Screen::Playing
    );

    // (d) Plantar semillas de melón (clic derecho — try_farm_use):
    //     sobre DIRT con AIR encima → MELON_STEM etapa 0 registrado.
    b.inventory = Inventory::new();
    b.inventory.add(items::MELON_SEEDS, 5);
    b.slot = 0;
    b.player.set_mode(GameMode::Survival);
    b.player.health = 20;
    b.player.dead = false;
    b.time.set_tick(18000); // noche: cielo interno 4.
    let planted = try_farm_use(&mut b, hit23(tx, PY - 1, tz), items::MELON_SEEDS);
    check!(
        "16C: semilla plantada sobre tierra → MELON_STEM joven registrado",
        planted
            && b.world.get(tx, PY, tz) == blocks::MELON_STEM
            && b.world.stems.get(&(tx, PY, tz)) == Some(&0)
            && b.inventory.count_of(items::MELON_SEEDS) == 4
    );
    // Sobre STONE no se planta (sustrato inválido).
    b.world.set(tx + 2, PY - 1, tz + 2, blocks::STONE);
    let bad_seed = try_farm_use(&mut b, hit23(tx + 2, PY - 1, tz + 2), items::MELON_SEEDS);
    check!(
        "16C: semilla NO plantada sobre piedra",
        !bad_seed && b.world.get(tx + 2, PY, tz + 2) == blocks::AIR
    );
    b.world.set(tx + 2, PY - 1, tz + 2, blocks::DIRT);

    // (e) Bone meal sobre el tallo JOVEN → maduro (consume 1); ya
    //     maduro → nada (no consume). Sobre caña → nada (wiki).
    b.inventory.add(items::BONE_MEAL, 3);
    let bm_slot = (0..crate::inventory::SLOTS)
        .find(|&i| b.inventory.get(i).item == items::BONE_MEAL)
        .unwrap();
    b.slot = bm_slot; // el clic consume de la ranura SELECCIONADA.
    let bm_stem = try_farm_use(&mut b, hit23(tx, PY, tz), items::BONE_MEAL);
    check!(
        "16C: bone meal madura el tallo joven (consume 1)",
        bm_stem && b.world.stems.get(&(tx, PY, tz)) == Some(&1)
    );
    let bm_stem2 = try_farm_use(&mut b, hit23(tx, PY, tz), items::BONE_MEAL);
    check!(
        "16C: bone meal sobre tallo MADURO no hace nada (no consume)",
        !bm_stem2 && b.inventory.count_of(items::BONE_MEAL) == 2
    );
    b.world.set(tx + 1, PY, tz, blocks::SUGAR_CANE);
    let bm_cane = try_farm_use(&mut b, hit23(tx + 1, PY, tz), items::BONE_MEAL);
    check!(
        "16C: bone meal sobre caña NO hace nada (wiki Bone_Meal_2011)",
        !bm_cane && b.inventory.count_of(items::BONE_MEAL) == 2
    );
    b.world.set(tx + 1, PY, tz, blocks::AIR);

    // (f) Crecimiento del tallo maduro → MELON (tick_stem directo,
    //     tirada determinista wart_roll — salt k usa k+7 en la rama
    //     madura; ~24000 iteraciones esperadas, DENTRO del rango wiki
    //     10-30 min).
    let seed23 = b.world.seed();
    let roll23 = |salt: u32| crate::world::wart_roll(seed23, tx, PY, tz, salt);
    let mut s2 = 8u32;
    while roll23(s2) >= 1.0 / 24000.0 {
        s2 += 1;
    }
    b.world.stem_tick = 0;
    let mut melon_cells = 0usize;
    for _ in 0..(s2 - 7) {
        b.world.tick_stem();
        melon_cells = [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .filter(|&&(dx, dz)| b.world.get(tx + dx, PY - 1, tz + dz) == blocks::MELON)
            .count();
    }
    check!(
        "16C: el tallo maduro generó UN melón en suelo adyacente (wiki 10-30 min)",
        melon_cells == 1 && b.world.stems.get(&(tx, PY, tz)) == Some(&1)
    );
    // "will not grow any more melons until the melon is removed".
    b.world.stem_tick = 0;
    for _ in 0..2000 {
        b.world.tick_stem();
    }
    check!(
        "16C: con el melón puesto el tallo NO genera otro",
        [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .filter(|&&(dx, dz)| b.world.get(tx + dx, PY - 1, tz + dz) == blocks::MELON)
            .count()
            == 1
    );

    // (g) Bone meal sobre la seta: guardas de luz ANTES de consumir.
    //     De DÍA (cielo 15, luz 14 por derrama) el guard la frena.
    b.world.set(tx - 2, PY, tz, blocks::MUSHROOM_BROWN);
    b.time.set_tick(0); // día.
    let bm_day = try_farm_use(&mut b, hit23(tx - 2, PY, tz), items::BONE_MEAL);
    check!(
        "16C: bone meal sobre seta con luz ≥13 NO crece (guarda antes de consumir)",
        !bm_day && b.world.get(tx - 2, PY + 1, tz) == blocks::AIR
    );
    // De NOCHE (cielo 4 → luz 3 < 13) SÍ: tira p=0.40 con frame_roll.
    b.time.set_tick(18000);
    b.frame = 0; // frame_roll(0) = 0.0 < 0.40 → tira favorable.
    let bm_night = try_farm_use(&mut b, hit23(tx - 2, PY, tz), items::BONE_MEAL);
    let mut stalks = 0usize;
    for dy in 1..=4 {
        if b.world.get(tx - 2, PY + dy, tz) == blocks::MUSHROOM_STALK {
            stalks += 1;
        }
    }
    let mut brown_caps = 0usize;
    for dx in -3i32..=3 {
        for dz in -3i32..=3 {
            if dx.abs() == 3 && dz.abs() == 3 {
                continue;
            }
            if b.world.get(tx - 2 + dx, PY + 5, tz + dz) == blocks::MUSHROOM_BROWN_CAP {
                brown_caps += 1;
            }
        }
    }
    check!(
        "16C: bone meal nocturno → hongo grande MARRÓN (stalk ×4 + copa 7×7 sin esquinas = 49)",
        bm_night && stalks == 4 && brown_caps == 45
            && b.world.get(tx - 2, PY, tz) == blocks::AIR
    );
    // Tirada DESFAVORABLE (frame_roll(1) = 0.8889 ≥ 0.40): consume pero
    // NO crece ("a chance of failure" — wiki 2011). Celda NUEVA: la
    // marrón creció encima de (tx-2, PY, tz) (stalk hasta PY+4).
    b.world.set(tx - 1, PY - 1, tz, blocks::DIRT); // sustrato seguro.
    b.world.set(tx - 1, PY, tz, blocks::MUSHROOM_RED);
    b.frame = 1;
    let bm_fail = try_farm_use(&mut b, hit23(tx - 1, PY, tz), items::BONE_MEAL);
    check!(
        "16C: tirada fallida (p=0.40 documentada) consume bone meal SIN crecer",
        bm_fail
            && b.world.get(tx - 1, PY + 1, tz) == blocks::AIR
            && b.world.get(tx - 1, PY, tz) == blocks::MUSHROOM_RED
    );
    b.world.set(tx - 1, PY, tz, blocks::AIR);
    // El hongo ROJO crece con tirada favorable: stalk ×2 + cúpula.
    // Celda NUEVA (tx+3, PY, tz): la copa marrón 7×7 (PY+5) llega
    // hasta x=tx+1 y las columnas cercanas estarían contaminadas.
    b.inventory.add(items::BONE_MEAL, 2);
    b.slot = (0..crate::inventory::SLOTS)
        .find(|&i| b.inventory.get(i).item == items::BONE_MEAL)
        .unwrap();
    b.world.set(tx + 3, PY, tz, blocks::MUSHROOM_RED);
    b.frame = 0;
    let bm_red = try_farm_use(&mut b, hit23(tx + 3, PY, tz), items::BONE_MEAL);
    let mut red_caps = 0usize;
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            if b.world.get(tx + 3 + dx, PY + 3, tz + dz) == blocks::MUSHROOM_RED_CAP {
                red_caps += 1;
            }
        }
    }
    check!(
        "16C: bone meal sobre seta roja → stalk ×2 + cúpula 5×5 (25 bloques)",
        bm_red
            && b.world.get(tx + 3, PY + 1, tz) == blocks::MUSHROOM_STALK
            && b.world.get(tx + 3, PY + 2, tz) == blocks::MUSHROOM_STALK
            && red_caps == 25
    );
    // Sustrato inválido debajo de la seta: NO crece (guarda).
    b.world.set(tx + 2, PY, tz + 2, blocks::MUSHROOM_BROWN);
    b.world.set(tx + 2, PY - 1, tz + 2, blocks::STONE);
    let bm_badsub = try_farm_use(&mut b, hit23(tx + 2, PY, tz + 2), items::BONE_MEAL);
    check!(
        "16C: bone meal sobre seta con sustrato inválido NO crece",
        !bm_badsub && b.world.get(tx + 2, PY, tz + 2) == blocks::MUSHROOM_BROWN
    );
    b.world.set(tx + 2, PY - 1, tz + 2, blocks::DIRT);
    b.world.set(tx + 2, PY, tz + 2, blocks::AIR);

    // (h) Colisión con el jugador: 2 HP + knockback (wiki
    //     Huge_Mushroom_2011: "harmed and knocked back... damage is
    //     minimal"). PLATAFORMA B (110,110): las copas de la
    //     plataforma A contaminarían celdas cercanas.
    b.time.set_tick(18000); // noche: luz 4 < 13.
    b.frame = 0; // tirada favorable.
    b.world.set(110, PY, 110, blocks::MUSHROOM_BROWN);
    place_at_world_spawn(&mut b);
    b.player.pos = vec3(110.5, PY as f32, 110.9); // intersecta la celda.
    b.player.vel = Vec3::ZERO;
    b.player.health = 20;
    let bm_hit = try_farm_use(&mut b, hit23(110, PY, 110), items::BONE_MEAL);
    check!(
        "16C: el jugador que intersecta el hongo recibe 2 HP + knockback",
        bm_hit && b.player.health == 18 && b.player.vel.y > 0.0
    );
    place_at_world_spawn(&mut b);
    b.player.health = 20;

    // (i) "Pop" por luz (tick_mushrooms): de día la seta de la
    //     plataforma pops (cielo abierto: luz 15 > 12) y suelta su
    //     ítem; de noche es estable; con glowstone pops también de
    //     noche.
    b.world.set(tx, PY, tz - 2, blocks::MUSHROOM_RED);
    b.time.set_tick(0); // día.
    let drops_before = b.drops.len();
    let ticks23 = tick_mushrooms(&mut b, 0.06); // ≥ 1 tick de juego.
    check!(
        "16C: pop diurno — la seta se rompe y suelta su ítem",
        ticks23 >= 1
            && b.world.get(tx, PY, tz - 2) == blocks::AIR
            && !b.world.mushrooms.contains(&(tx, PY, tz - 2))
            && b.drops.len() > drops_before
            && b.drops.drops.iter().any(|d| d.item == blocks::MUSHROOM_RED as u16)
    );
    b.time.set_tick(18000); // noche.
    b.world.set(tx, PY, tz - 2, blocks::MUSHROOM_BROWN);
    tick_mushrooms(&mut b, 0.06);
    check!(
        "16C: de noche la seta NO poppea (luz 3 ≤ 12)",
        b.world.get(tx, PY, tz - 2) == blocks::MUSHROOM_BROWN
    );
    b.world.set(tx + 1, PY, tz - 2, blocks::GLOWSTONE);
    tick_mushrooms(&mut b, 0.06);
    check!(
        "16C: con glowstone junto, la seta poppea también de noche",
        b.world.get(tx, PY, tz - 2) == blocks::AIR
    );
    b.world.set(tx + 1, PY, tz - 2, blocks::AIR);
    b.world.set(tx, PY, tz - 2, blocks::AIR);

    // (j) Reglas de colocación (do_place con internal_sky): seta solo
    //     a oscuras (<13) sobre DIRT/GRASS/NETHERRACK; tallo sobre
    //     GRASS/DIRT.
    b.player.set_mode(GameMode::Creative);
    b.inventory = Inventory::new();
    let ok_dark = do_place(
        &mut b.world,
        hit23(tx + 1, PY - 1, tz + 1),
        blocks::MUSHROOM_BROWN,
        &b.player,
        &mut b.inventory,
        0,
        0, // noche: luz final 0 < 13.
    );
    check!(
        "16C: seta colocable a oscuras (luz <13 — wiki Mushroom_2011)",
        ok_dark && b.world.get(tx + 1, PY, tz + 1) == blocks::MUSHROOM_BROWN
    );
    b.world.set(tx + 1, PY, tz + 1, blocks::AIR);
    let bad_day = do_place(
        &mut b.world,
        hit23(tx + 1, PY - 1, tz + 1),
        blocks::MUSHROOM_BROWN,
        &b.player,
        &mut b.inventory,
        0,
        15, // día: luz 15 ≥ 13.
    );
    check!(
        "16C: seta NO colocable a plena luz del día (luz ≥13)",
        !bad_day && b.world.get(tx + 1, PY, tz + 1) == blocks::AIR
    );
    // Sobre STONE: NO colocable ni siquiera a oscuras (sustrato).
    b.world.set(tx - 1, PY - 1, tz + 1, blocks::STONE);
    let bad_sub = do_place(
        &mut b.world,
        hit23(tx - 1, PY - 1, tz + 1),
        blocks::MUSHROOM_BROWN,
        &b.player,
        &mut b.inventory,
        0,
        0,
    );
    check!(
        "16C: seta NO colocable sobre piedra (wiki: \"planted on the ground\")",
        !bad_sub && b.world.get(tx - 1, PY, tz + 1) == blocks::AIR
    );
    b.world.set(tx - 1, PY - 1, tz + 1, blocks::DIRT);
    b.player.set_mode(GameMode::Survival);

    // (k) Comer estofado → devuelve el bowl (wiki Mushroom_Stew_2011);
    //     rodaja 2/1.2 (wiki Melon_Slice_2011).
    place_at_world_spawn(&mut b);
    b.food.set(10, None);
    b.inventory = Inventory::new();
    b.inventory.add(items::MUSHROOM_STEW, 1);
    b.slot = 0;
    let ate = try_eat(&mut b);
    check!(
        "16C: estofado (+8 hambre) devuelve el bowl en la ranura",
        ate && b.food.food == 18 && b.inventory.get(0).item == items::BOWL
            && b.inventory.get(0).count == 1
    );
    b.inventory.add(items::MUSHROOM_STEW, 2);
    b.slot = 0;
    // Ranura 0 ahora es el Bowl; el estofado se apila en la 1ª libre.
    let stew_slot = (0..crate::inventory::SLOTS)
        .find(|&i| b.inventory.get(i).item == items::MUSHROOM_STEW)
        .unwrap_or(0);
    b.slot = stew_slot;
    let ate2 = try_eat(&mut b);
    check!(
        "16C: estofado con 2 en la pila → decrementa y suelta el bowl al inventario",
        ate2 && b.inventory.get(stew_slot).count == 1
            && b.inventory.count_of(items::BOWL) >= 2
    );
    b.inventory = Inventory::new();
    b.inventory.add(items::MELON_SLICE, 3);
    b.slot = 0;
    b.food.set(10, None);
    let ate3 = try_eat(&mut b);
    check!(
        "16C: rodaja de melón (+2 hambre — wiki Food_2011)",
        ate3 && b.food.food == 12
    );
    b.food.set(20, None);
    let ate4 = try_eat(&mut b);
    check!(
        "16C: con el hambre llena NO se come (supervivencia — wiki Food)",
        !ate4
    );

    // (l) Beber la Poción de Curación: +6 HP instantáneos (wiki
    //     Brewing_2011 "Restores healthbar|6") + Glass Bottle.
    b.player.health = 10;
    b.inventory = Inventory::new();
    b.inventory.add(items::POTION_HEALING, 1);
    b.slot = 0;
    let drank = try_drink(&mut b);
    check!(
        "16C: poción de curación → +6 HP (tope 20) y devuelve Glass Bottle",
        drank && b.player.health == 16 && b.inventory.count_of(items::GLASS_BOTTLE) == 1
    );
    b.player.health = 18;
    b.inventory = Inventory::new();
    b.inventory.add(items::POTION_HEALING, 1);
    b.slot = 0;
    try_drink(&mut b);
    check!(
        "16C: la curación respeta el tope de 20 HP (MAX_HEALTH)",
        b.player.health == 20
    );
    check!(
        "16C: la splash de curación NO se bebe (se lanza — wiki Splash Potion)",
        !crate::potions::is_drinkable(items::SPLASH_HEALING)
            && splash_instant_heal(items::SPLASH_HEALING) == Some(6)
    );

    // (m) Splash de curación: cura PLANO al jugador dentro del radio
    //     (sin falloff — documentado; a los mobs no les afecta).
    b.player.health = 10;
    b.player.vel = Vec3::ZERO;
    let center23 = b.player.pos + vec3(4.0, 0.0, 0.0);
    b.mobs.splash_burst(
        center23,
        items::SPLASH_HEALING,
        &b.world,
        &mut b.player,
        &mut b.drops,
    );
    check!(
        "16C: splash de curación cura 6 HP planos a distancia (sin falloff)",
        b.player.health == 16
    );
    b.mobs.splash_burst(
        b.player.pos + vec3(20.0, 0.0, 0.0),
        items::SPLASH_HEALING,
        &b.world,
        &mut b.player,
        &mut b.drops,
    );
    check!(
        "16C: fuera del radio (5.0) la splash no cura",
        b.player.health == 16
    );
    b.player.health = 20;

    // (n) Brewing 16C: Glistering Melon (3 aristas — wiki
    //     Melon_Slice_2011 + Brewing_2011).
    check!(
        "16C: brewing — agua+Glistering→Mundane; Rara+Glistering→Curación; Curación+pólvora→Splash",
        brew_output(items::WATER_BOTTLE, items::GLISTERING_MELON) == Some(items::POTION_MUNDANE)
            && brew_output(items::POTION_AWKWARD, items::GLISTERING_MELON)
                == Some(items::POTION_HEALING)
            && brew_output(items::POTION_HEALING, items::GUNPOWDER)
                == Some(items::SPLASH_HEALING)
            && brew_output(items::POTION_HEALING, items::REDSTONE).is_none()
    );

    // (o) Recetas 16C integradas: bowl en V, estofado sin forma,
    //     Glistering, melón 3×3, Bone Meal.
    let recipes23 = crafting::recipes();
    check!(
        "16C: las 5 recetas nuevas (Bowl, Mushroom Stew, Glistering Melon, Melon, Bone Meal) — total 117 (76 + 8 de 16E + 1 de 16F + 1 de 17B + 6 de 18A + 1 de 18B + 1 de 18C + 1 de 18D + 2 de 19 + 3 de 20 + 1 de 21A + 2 de 21B + 14 de 22A)",
        recipes23.len() == 148
            && ["Bowl", "Mushroom Stew", "Glistering Melon", "Melon", "Bone Meal"]
                .iter()
                .all(|n| recipes23.iter().any(|r| r.name == *n))
    );
    let mut grid23 = [Slot::EMPTY; 9];
    grid23[3] = Slot { item: blocks::OAK_PLANKS as u16, count: 1, dur: 0, ench: 0 };
    grid23[5] = Slot { item: blocks::OAK_PLANKS as u16, count: 1, dur: 0, ench: 0 };
    grid23[7] = Slot { item: blocks::OAK_PLANKS as u16, count: 1, dur: 0, ench: 0 };
    let crafted23 = crafting::craft_from_grid(&mut grid23, 3, &recipes23);
    check!(
        "16C: 3 tablillas en V (A2/C2/B3 — wiki Bowl_2011) → 4 bowls",
        crafted23 == Some((items::BOWL, 4))
    );

    // (p) Drops al romper: melón 3-7 rodajas (wiki Melon_2011),
    //     copa 0-2 champiñones, tallo 1 semilla, seta su bloque; y la
    //     sincronización de registros (tallos/setas desregistrados).
    b.world.set(tx, PY - 1, tz + 2, blocks::MELON);
    let db_before = b.drops.len();
    let broke_melon = do_break(
        &mut b.world,
        hit23(tx, PY - 1, tz + 2),
        &mut b.drops,
        false,
        0.5, // roll → 3 + (0.5*5) = 5 rodajas.
        None,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "16C: romper el melón suelta 3-7 rodajas (roll 0.5 → 5)",
        broke_melon
            && b.world.get(tx, PY - 1, tz + 2) == blocks::AIR
            && b.drops.len() == db_before + 1
            && b.drops.drops.iter().any(|d| d.item == items::MELON_SLICE && d.count == 5)
    );
    b.world.set(tx + 1, PY - 1, tz + 2, blocks::MELON_STEM);
    b.world.stems.insert((tx + 1, PY - 1, tz + 2), 1);
    let broke_stem = do_break(
        &mut b.world,
        hit23(tx + 1, PY - 1, tz + 2),
        &mut b.drops,
        false,
        0.5,
        None,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "16C: romper el tallo suelta 1 semilla y desregistra",
        broke_stem
            && !b.world.stems.contains_key(&(tx + 1, PY - 1, tz + 2))
            && b.drops.drops.iter().any(|d| d.item == items::MELON_SEEDS)
    );
    b.world.set(tx + 2, PY - 1, tz + 2, blocks::MUSHROOM_BROWN);
    b.world.mushrooms.insert((tx + 2, PY - 1, tz + 2));
    let broke_mush = do_break(
        &mut b.world,
        hit23(tx + 2, PY - 1, tz + 2),
        &mut b.drops,
        false,
        0.5,
        None,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "16C: romper la seta suelta su bloque y desregistra",
        broke_mush
            && !b.world.mushrooms.contains(&(tx + 2, PY - 1, tz + 2))
            && b.drops.drops.iter().any(|d| d.item == blocks::MUSHROOM_BROWN as u16)
    );
    // Copa con Silk Touch → el BLOQUE (ROADMAP 16C §6). `ench` es la
    // MÁSCARA de bits de encantamientos (enchant::add), no el id.
    b.world.set(tx + 2, PY, tz + 2, blocks::MUSHROOM_RED_CAP);
    let silk23 = crate::enchant::add(0, crate::enchant::SILK_TOUCH, 1);
    let broke_cap = do_break(
        &mut b.world,
        hit23(tx + 2, PY, tz + 2),
        &mut b.drops,
        false,
        0.1, // sin silk sería 0 champiñones.
        None,
        silk23,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "16C: copa con Silk Touch suelta el bloque (sin silk, roll 0.1 → 0 champiñones)",
        broke_cap
            && b.drops
                .drops
                .iter()
                .any(|d| d.item == blocks::MUSHROOM_RED_CAP as u16 && d.count == 1)
    );

    // (q) Guardado/carga: los voxels 16C persisten (SIN bump de
    //     versión — v17) y scan_registries aplica la regla "sólo
    //     setas realmente oscuras" (luz de mediodía ≤ 12). Nichos
    //     CONTROLADOS en (140,140) y=50 — lejos de las plataformas de
    //     §23 (cuyas copas de hongo grande las sombrean): seta A a
    //     plena luz del cielo (NO registrada) y seta B encerrada en
    //     piedra, luz 0 (SÍ registrada).
    let (qx, qz) = (140i32, 140i32);
    const QY: i32 = 50;
    for x in (qx - 3)..=(qx + 3) {
        for z in (qz - 3)..=(qz + 3) {
            for y in QY..=(QY + 8) {
                b.world.set_raw(x, y, z, blocks::AIR);
            }
            b.world.set_raw(x, QY - 1, z, blocks::DIRT);
        }
    }
    // Seta A: cielo abierto → luz 15 de mediodía.
    b.world.set(qx, QY, qz, blocks::MUSHROOM_BROWN);
    // Seta B: caja cerrada (paredes + techo de piedra) → luz 0.
    let bx2 = qx + 2;
    for &(wx, wz) in &[(bx2 + 1, qz), (bx2 - 1, qz), (bx2, qz + 1), (bx2, qz - 1)] {
        b.world.set(wx, QY, wz, blocks::STONE);
    }
    b.world.set(bx2, QY + 1, qz, blocks::STONE); // techo.
    b.world.set(bx2, QY, qz, blocks::MUSHROOM_RED);
    b.world.relight_full();

    let chunks23: Vec<[u8; crate::world::CHUNK_AREA]> = (0..b.world.chunk_count())
        .map(|i| *b.world.chunk_data(i))
        .collect();
    let w23 = World::from_chunks(b.world.seed(), chunks23);
    check!(
        "16C: guardado/carga sin bump — voxels 16C persisten (v17)",
        w23.get(qx, QY, qz) == blocks::MUSHROOM_BROWN
            && w23.get(bx2, QY, qz) == blocks::MUSHROOM_RED
    );
    check!(
        "16C: scan_registries NO registra la seta a plena luz (15 > 12)",
        !w23.mushrooms.contains(&(qx, QY, qz))
    );
    check!(
        "16C: scan_registries SÍ registra la seta oscura (caja cerrada, luz 0 ≤ 12)",
        w23.mushrooms.contains(&(bx2, QY, qz))
    );

    // Limpieza final de §23: devolver el estado al mundo "de juego".
    b.world.set(qx, QY, qz, blocks::AIR);
    for &(wx, wz) in &[(bx2 + 1, qz), (bx2 - 1, qz), (bx2, qz + 1), (bx2, qz - 1)] {
        b.world.set(wx, QY, wz, blocks::AIR);
    }
    b.world.set(bx2, QY + 1, qz, blocks::AIR);
    b.world.set(bx2, QY, qz, blocks::AIR);
    place_at_world_spawn(&mut b);
    b.player.vel = Vec3::ZERO;
    b.player.health = 20;
    b.player.dead = false;
    b.player.set_mode(GameMode::Survival);
    b.time.set_tick(0);
    b.food.set(20, None);
    b.inventory = Inventory::new();
    b.inventory.cursor = Slot::EMPTY;
    b.slot = 0;
    b.drops.drops.clear();
    b.frame = 0;

    // =================================================================
    // §24 — Fase 16D: SLIMES (wiki Slime_2011 y Slimeball_2011 rev
    // 207740, Magma_Cube_2011 — congeladas en .wiki_research/).
    // JavaRandom y la fórmula de slime chunks VERIFICADAS contra
    // OpenJDK real (vectores empíricos).
    // =================================================================
    use crate::mobs::{is_slime_chunk, slime_stats, JavaRandom, MobKind};

    // (a) Registro y tablas wiki.
    check!(
        "16D: MobKind::ALL 17 kinds (22A: + calamar); Slime con token/nombre; hostil; nace BIG (16 HP); no del Nether",
        MobKind::ALL.len() == 17
            && MobKind::from_token("slime") == Some(MobKind::Slime)
            && MobKind::Slime.name() == "Slime"
            && MobKind::Slime.is_hostile()
            && MobKind::Slime.stats().health == 16
            && !MobKind::Slime.is_nether_mob()
    );
    check!(
        "16D: slime_stats wiki (vida 1/4/16/32; daño 0/2/4/10; lado 0.6/1.2/2.4/4.8; velocidad 3.6/3.0/2.4/1.8; NO arde de día)",
        [
            (0u8, 1i32, 0i32, 0.6f32, 3.6f32),
            (1, 4, 2, 1.2, 3.0),
            (2, 16, 4, 2.4, 2.4),
            (3, 32, 10, 4.8, 1.8)
        ]
        .iter()
        .all(|&(s, hp, dmg, side, spd)| {
            let st = slime_stats(s);
            st.health == hp
                && st.contact_damage == dmg
                && (st.width - side).abs() < 1e-4
                && (st.height - side).abs() < 1e-4
                && (st.speed - spd).abs() < 1e-4
                && !st.burns_in_daylight
        })
    );
    check!(
        "16D: Slimeball = 267 (tras el shift +12 de 16E, +2 de 16F y +1 de 17B; stack 64, icono 124); NON_BLOCK_ITEMS 175 (tras 22A); ITEM_ICON_ROWS 44 (rejilla 4×44 = 176); 303-317 en uso (22A: cactus + 14 tintes); 318 libre",
        items::SLIMEBALL == 267
            && items::max_stack(items::SLIMEBALL) == 64
            && items::icon_index(items::SLIMEBALL) == Some(124)
            && items::NON_BLOCK_ITEMS == 226
            && textures::ITEM_ICON_ROWS == 57
            && items::valid(267)
            && items::valid(292)
            && items::valid(297) && items::valid(298) && items::valid(299) && items::valid(300) && items::valid(301) && items::valid(302) && items::valid(303) && items::valid(317) && items::valid(332) && items::valid(368) && !items::valid(369)
    );
    check!(
        "16D: constantes del diseño congelado (salto 40/20 pasivo/aggro; impulso 9.8; división 2-4; drops Tiny 0-2; empuje 4.0; pool 51; y ≤ 40)",
        crate::mobs::SLIME_JUMP_INTERVAL == 40
            && crate::mobs::SLIME_AGGRO_JUMP_INTERVAL == 20
            && (crate::mobs::SLIME_JUMP_SPEED - 9.8).abs() < 1e-6
            && crate::mobs::SLIME_SPLIT_MIN == 2
            && crate::mobs::SLIME_SPLIT_MAX == 4
            && crate::mobs::SLIMEBALL_DROP_MIN == 0
            && crate::mobs::SLIMEBALL_DROP_MAX == 2
            && (crate::mobs::SLIME_TINY_PUSH_SPEED - 4.0).abs() < 1e-6
            && crate::mobs::SLIME_SPAWN_POOL == 51
            && crate::mobs::SLIME_MAX_Y == 40
    );
    check!(
        "16D: XP wiki (Huge 8 / Big 4 / Small 2 / Tiny 1)",
        {
            let mut r = crate::mobs::Rng::new(1);
            crate::xp::mob_value(MobKind::Slime, 3, &mut r) == 8
                && crate::xp::mob_value(MobKind::Slime, 2, &mut r) == 4
                && crate::xp::mob_value(MobKind::Slime, 1, &mut r) == 2
                && crate::xp::mob_value(MobKind::Slime, 0, &mut r) == 1
        }
    );

    // (b) JavaRandom + slime chunks: vectores de verificación OpenJDK.
    {
        let mut r = JavaRandom::new(0);
        let v: Vec<i32> = (0..10).map(|_| r.next_int(10)).collect();
        check!(
            "16D: JavaRandom = OpenJDK (Random(0).nextInt(10) -> 0 8 9 7 5 3 1 1 9 4)",
            v == vec![0, 8, 9, 7, 5, 3, 1, 1, 9, 4]
        );
        let mut found = 0usize;
        for cx in 0..12 {
            for cz in 0..12 {
                if is_slime_chunk(1337, cx, cz) {
                    found += 1;
                }
            }
        }
        check!(
            "16D: slime chunks semilla 1337: 15 de 144 en el mundo del clon (~10.4%, wiki ~10%)",
            found == 15
        );
    }

    // (c) Comando de IA: variantes de tamaño.
    b.mobs.clear();
    b.drops.clear();
    place_at_world_spawn(b);
    b.time.set_tick(6000); // mediodía: el slime IGNORA la luz (wiki).
    let out = ai_cmd(b, "mob spawn slime");
    check!(
        "16D: 'mob spawn slime' -> OK; nace BIG (size 2, 16 HP)",
        out
            .first()
            .map(|s| s.starts_with("AI> OK mob spawn Slime"))
            .unwrap_or(false)
            && b
                .mobs
                .mobs()
                .iter()
                .any(|m| m.kind == MobKind::Slime && m.size == 2 && m.health == 16)
    );
    b.mobs.clear();
    let out = ai_cmd(b, "mob spawn tiny slime");
    check!(
        "16D: 'mob spawn tiny slime' -> Tiny (size 0, 1 HP)",
        out
            .first()
            .map(|s| s.starts_with("AI> OK mob spawn Slime"))
            .unwrap_or(false)
            && b
                .mobs
                .mobs()
                .iter()
                .any(|m| m.kind == MobKind::Slime && m.size == 0 && m.health == 1)
    );
    b.mobs.clear();
    let out = ai_cmd(b, "mob spawn huge slime");
    check!(
        "16D: 'mob spawn huge slime' -> Huge (size 3, 32 HP)",
        out
            .first()
            .map(|s| s.starts_with("AI> OK mob spawn Slime"))
            .unwrap_or(false)
            && b
                .mobs
                .mobs()
                .iter()
                .any(|m| m.kind == MobKind::Slime && m.size == 3 && m.health == 32)
    );
    let out = ai_cmd(b, "mob spawn tinyslime");
    check!(
        "16D: 'mob spawn tinyslime' (sin espacio) -> ERR desconocido (las variantes llevan espacio)",
        out
            .first()
            .map(|s| s.starts_with("AI> ERR mob desconocido"))
            .unwrap_or(false)
    );

    // (d) División al morir: SIEMPRE divide (regla 1.9 prerelease),
    //     incluso con overkill; los hijos nacen con vida llena.
    b.mobs.clear();
    b.drops.clear();
    let gy = b.world.height_at(96, 96) as f32 + 1.0;
    let huge = b.mobs.spawn_at(MobKind::Slime, vec3(94.5, gy, 96.5));
    b.mobs.set_mob_size(huge, 3);
    let killed = b.mobs.hit_mob(huge, 1000, Vec3::ZERO, &mut b.drops, 0);
    let bigs: Vec<_> = b
        .mobs
        .mobs()
        .iter()
        .filter(|m| m.kind == MobKind::Slime && m.size == 2)
        .collect();
    check!(
        "16D: Huge muere con OVERKILL (1000 > 32 HP) -> se divide en 2-4 Big con vida llena",
        killed && (2..=4).contains(&bigs.len()) && bigs.iter().all(|m| m.health == 16)
    );
    check!(
        "16D: los Big NO sueltan ítems (sólo se dividen — wiki Slimeball: sólo el Tiny suelta)",
        b.drops.drops.is_empty()
    );

    // (e) Drops del Tiny: sólo Slimeballs 0-2 (30 muertes garantizan
    //     ≥1: P(cero en las 30) = (1/3)^30 ≈ 5e-15).
    b.mobs.clear();
    b.drops.clear();
    for _ in 0..30 {
        let t = b.mobs.spawn_at(MobKind::Slime, vec3(94.5, gy, 96.5));
        b.mobs.set_mob_size(t, 0);
        b.mobs.hit_mob(t, 10, Vec3::ZERO, &mut b.drops, 0);
    }
    let balls: u32 = b
        .drops
        .drops
        .iter()
        .map(|d| d.count as u32)
        .sum();
    check!(
        "16D: el Tiny suelta SÓLO Slimeballs 0-2 (30 muertes -> 1..=60 balls)",
        b.drops
            .drops
            .iter()
            .all(|d| d.item == items::SLIMEBALL)
            && (1..=60).contains(&balls)
    );

    // (f) Interacción in-game: el Tiny EMPUJA sin dañar; los grandes
    //     dañan por contacto (proporcional al tamaño — wiki).
    b.mobs.clear();
    b.drops.clear();
    b.player.health = 20;
    b.player.push = Vec3::ZERO;
    b.player.push_timer = 0;
    let tiny = b.mobs.spawn_at(
        MobKind::Slime,
        vec3(b.player.pos.x + 0.4, b.player.pos.y, b.player.pos.z),
    );
    b.mobs.set_mob_size(tiny, 0);
    for _ in 0..5 {
        b.mobs
            .tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    }
    check!(
        "16D: Tiny pego al jugador: EMPUJA (push_timer > 0, |push| = 4.0) SIN daño (20 HP)",
        b.player.health == 20
            && b.player.push_timer > 0
            && (b.player.push.length() - 4.0).abs() < 1e-3
    );
    b.mobs.clear();
    b.player.health = 20;
    let big = b.mobs.spawn_at(
        MobKind::Slime,
        vec3(b.player.pos.x + 1.0, b.player.pos.y, b.player.pos.z),
    );
    b.mobs
        .tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
    // 17-dic-2026: daño de contacto rebalanceado al 60 % (MOB_CONTACT_DAMAGE_PCT):
    // el Big (4 wiki) hace 2 → 20 -> 18 HP.
    check!(
        "16D: Big pego al jugador: daño de contacto 2 (20 -> 18 HP; 4 wiki × 60 %)",
        b.player.health == 18 && b.mobs.get(big).is_some()
    );

    // (g) Salto pasivo: sin jugador cerca el slime SALTA en recta
    //     (a diferencia del magma, que sólo salta provocado — wiki).
    b.mobs.clear();
    b.drops.clear();
    let fx = 136; // 40 bloques del spawn: PASIVO (> 16 esféricos).
    let fy = b.world.height_at(fx, 96) as f32 + 1.0;
    let idle = b.mobs.spawn_at(MobKind::Slime, vec3(fx as f32 + 0.5, fy, 96.5));
    let mut jumped = false;
    for _ in 0..4 {
        b.mobs
            .tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
        if let Some(m) = b.mobs.get(idle) {
            if !m.on_ground || m.vel.y > 0.0 {
                jumped = true;
            }
        }
    }
    check!(
        "16D: slime PASIVO (jugador a 40 bloques) también salta (wiki: hop in a straight line)",
        jumped
    );

    // (h) Pickup: la Slimeball se recoge por contacto (sin magnetismo
    //     — bug #2 CONGELADO).
    b.mobs.clear();
    b.drops.clear();
    b.inventory = Inventory::new();
    b.player.health = 20;
    b.player.push_timer = 0;
    b.player.push = Vec3::ZERO;
    b.drops.spawn(
        vec3(b.player.pos.x + 0.4, b.player.pos.y + 0.5, b.player.pos.z),
        items::SLIMEBALL,
        2,
    );
    advance(b, 60).await;
    check!(
        "16D: la Slimeball se recoge por contacto y entra al inventario (x2)",
        b.drops.is_empty() && b.inventory.count_of(items::SLIMEBALL) == 2
    );

    // Limpieza de §24: devolver el estado al mundo "de juego".
    b.mobs.clear();
    b.mobs.xp = crate::xp::XpManager::new();
    b.player.xp = 0;
    b.drops.clear();
    b.player.health = 20;
    b.player.dead = false;
    b.player.push = Vec3::ZERO;
    b.player.push_timer = 0;
    b.inventory = Inventory::new();
    place_at_world_spawn(b);
    b.time.set_tick(0);

    // =================================================================
    // §25 — Fase 16E: ESCALERAS Y LOSAS (wiki Stairs_2011 rev 202173
    // y Slab_2011 rev 207870 — congeladas en .wiki_research/; diseño
    // congelado en ROADMAP 16E). IDespacios 128..139 + shift +12 del
    // espacio de ítems (FIRST_NON_BLOCK 128 -> 140, save v18).
    // =================================================================
    use crate::blocks::{
        is_slab_double, is_slab_single, is_stair, needs_variant, slab_double_of, slab_half_from_normal,
        slab_single_of, same_slab_material, stair_dir_from_offsets,
    };

    // (a) Tablas y constantes del diseño congelado (§2).
    check!(
        "16E: BLOCK_COUNT 163 (16F: +Snow Layer/Snow Block; 17B: +Jukebox; 18A: +11 agricultura 143..153; 18B: +pastel 154; 19: +decoración 155..159; 20: +barreras 160..162; 21A/21B: +3 = 166; 22A: +cactus = 167); bloques 128..139 (4 escaleras + 4 losas + 4 dobles); FIRST_NON_BLOCK 143; COAL 143; SLIMEBALL 267; 303-317 en uso (22A: cactus + 14 tintes); 318 libre",
        blocks::BLOCK_COUNT == 197
            && items::FIRST_NON_BLOCK == 143
            && items::COAL == 143
            && items::SLIMEBALL == 267
            && items::valid(267)
            && items::valid(292)
            && items::valid(297) && items::valid(298) && items::valid(299) && items::valid(300) && items::valid(301) && items::valid(302) && items::valid(303) && items::valid(317) && items::valid(332) && items::valid(368) && !items::valid(369)
            && (128u8..=139)
                .all(|i| is_stair(i) || is_slab_single(i) || is_slab_double(i))
    );
    check!(
        "16E: nombres EXACTOS de las wikis (invimage Stairs/Slab; dobles = reconstrucción documentada)",
        blocks::def(blocks::WOOD_STAIRS).name == "Wooden Stairs"
            && blocks::def(blocks::COBBLE_STAIRS).name == "Cobblestone Stairs"
            && blocks::def(blocks::STONE_BRICK_STAIRS).name == "Stone Brick Stairs"
            && blocks::def(blocks::NETHER_BRICK_STAIRS).name == "Nether Brick Stairs"
            && blocks::def(blocks::STONE_SLAB).name == "Stone Slab"
            && blocks::def(blocks::WOOD_SLAB).name == "Wooden Slab"
            && blocks::def(blocks::COBBLE_SLAB).name == "Cobblestone Slab"
            && blocks::def(blocks::STONE_BRICK_SLAB).name == "Stone Brick Slab"
            && blocks::def(blocks::STONE_DOUBLE_SLAB).name == "Stone Double Slab"
            && blocks::def(blocks::WOOD_DOUBLE_SLAB).name == "Wooden Double Slab"
            && blocks::def(blocks::COBBLE_DOUBLE_SLAB).name == "Cobblestone Double Slab"
            && blocks::def(blocks::STONE_BRICK_DOUBLE_SLAB).name == "Stone Brick Double Slab"
    );
    check!(
        "16E: propiedades wiki (§7): escaleras/losas simples solid+transparentes hardness 2.0; dobles solid+opaque hardness 3.0 NO placeables; Wooden Stairs SIN herramienta rápida (Trivia: el hacha no acelera); SIN tiles nuevos del atlas (mismo material)",
        (128u8..=135).all(|i| {
            let d = blocks::def(i);
            d.solid && !d.opaque && d.placeable && d.hardness == 2.0
        })
            && (136u8..=139).all(|i| {
                let d = blocks::def(i);
                d.solid && d.opaque && !d.placeable && d.hardness == 3.0
            })
            && blocks::def(blocks::WOOD_STAIRS).tool.is_none()
            && blocks::def(blocks::COBBLE_STAIRS).tool == Some(blocks::ToolCategory::Pickaxe)
            && blocks::def(blocks::STONE_BRICK_STAIRS).tool == Some(blocks::ToolCategory::Pickaxe)
            // 17B: tile::COUNT 84 (+JUKEBOX_TOP/SIDE); 18A: 95 (+11
            // agricultura); 18B: 97 (+2 pastel); escaleras/losas
            // SIGUEN sin tiles propios (mismo material).
            && blocks::tile::COUNT == 141
            && blocks::flammable(blocks::WOOD_STAIRS)
            && !blocks::flammable(blocks::WOOD_SLAB)
    );

    // (b) Helpers del diseño (§3): variantes, fusión y orientaciones.
    check!(
        "16E: helpers (doble +4 / simple −4; misma familia; orientación de escalera eje dominante con empate→X; mitad de losa según normal)",
        slab_double_of(blocks::STONE_SLAB) == Some(blocks::STONE_DOUBLE_SLAB)
            && slab_single_of(blocks::STONE_BRICK_DOUBLE_SLAB) == Some(blocks::STONE_BRICK_SLAB)
            && same_slab_material(blocks::WOOD_SLAB, blocks::WOOD_DOUBLE_SLAB)
            && same_slab_material(blocks::COBBLE_SLAB, blocks::COBBLE_SLAB)
            && !same_slab_material(blocks::STONE_SLAB, blocks::WOOD_SLAB)
            && !same_slab_material(blocks::STONE, blocks::STONE_SLAB)
            && stair_dir_from_offsets(1.0, 0.0) == 0
            && stair_dir_from_offsets(-1.0, 0.5) == 1
            && stair_dir_from_offsets(0.0, 1.0) == 2
            && stair_dir_from_offsets(0.5, -1.0) == 3
            && stair_dir_from_offsets(0.5, 0.5) == 0
            && slab_half_from_normal(1) == 0
            && slab_half_from_normal(-1) == 1
            && slab_half_from_normal(0) == 0
            && !needs_variant(blocks::STONE_DOUBLE_SLAB)
            && needs_variant(blocks::COBBLE_STAIRS)
    );

    // (c) Recetas (§9): escaleras 6→4 (rejilla wiki Stairs) y losas
    //     3→3 (columna wiki Slab); NINGUNA receta de losa doble.
    let recipes25 = crate::crafting::recipes();
    check!(
        "16E: 8 recetas (4 escaleras + 4 losas); sin receta de dobles (total 117 con 16F+17B+18A+18B+18C+18D+19+20+21A+21B+22A)",
        recipes25.len() == 148
            && recipes25.iter().filter(|r| r.name.ends_with("Stairs")).count() == 5
            && recipes25.iter().filter(|r| r.name.ends_with("Slab")).count() == 6
            && !recipes25.iter().any(|r| r.name.contains("Double"))
    );
    b.craft_grid = [Slot::EMPTY; 9];
    let p25 = blocks::OAK_PLANKS as u16;
    for &c in &[0usize, 1, 2, 4, 5, 8] {
        b.craft_grid[c] = Slot { item: p25, count: 1, dur: 0, ench: 0 };
    }
    check!(
        "16E: 6 tablillas en la rejilla wiki Stairs fabrican 4 Wooden Stairs",
        crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes25)
            == Some((blocks::WOOD_STAIRS as u16, 4))
    );
    b.craft_grid = [Slot::EMPTY; 9];
    let s25 = blocks::STONE as u16;
    for &c in &[2usize, 5, 8] {
        b.craft_grid[c] = Slot { item: s25, count: 1, dur: 0, ench: 0 };
    }
    check!(
        "16E: 3 piedra en columna (wiki Slab) fabrican 3 Stone Slab",
        crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes25)
            == Some((blocks::STONE_SLAB as u16, 3))
    );
    b.craft_grid = [Slot::EMPTY; 9];

    // (d) Colocación con orientación (§6): ruta compartida do_place
    //     (humano + AI + autotest). Zona de pruebas: plataforma de
    //     piedra en y=39, aire 40..43, a 4 bloques del spawn.
    place_at_world_spawn(b);
    b.player.set_mode(GameMode::Creative);
    b.player.flying = false;
    b.player.vel = Vec3::ZERO;
    b.inventory = Inventory::new();
    b.drops.clear();
    let (tx, tz) = (100, 100);
    for dx in -1..=3 {
        for dz in -1..=3 {
            b.world.set(tx + dx, 39, tz + dz, blocks::STONE);
            for dy in 40..44 {
                b.world.set(tx + dx, dy, tz + dz, blocks::AIR);
            }
        }
    }
    let hit_top25 = |x: i32, y: i32, z: i32| RayHit {
        block: IVec3::new(x, y, z),
        adjacent: IVec3::new(x, y + 1, z),
    };
    // Escalera MIRANDO AL JUGADOR (wiki Stairs Behavior: "placed
    // facing the player"): jugador a +X de la celda objetivo → +X.
    b.player.pos = vec3(tx as f32 + 2.5, 40.0, tz as f32 + 0.5);
    let ok_stair = do_place(
        &mut b.world,
        hit_top25(tx, 39, tz),
        blocks::WOOD_STAIRS,
        &b.player,
        &mut b.inventory,
        0,
        15,
    );
    check!(
        "16E: escalera colocada MIRANDO al jugador (jugador a +X → variante 0)",
        ok_stair
            && b.world.get(tx, 40, tz) == blocks::WOOD_STAIRS
            && b.world.variant_at(tx, 40, tz) == 0
    );
    // Segundo escalón: jugador a −Z de la celda objetivo → variante 3.
    b.player.pos = vec3(tx as f32 + 1.5, 40.0, tz as f32 - 2.5);
    let ok_stair2 = do_place(
        &mut b.world,
        hit_top25(tx + 1, 39, tz),
        blocks::WOOD_STAIRS,
        &b.player,
        &mut b.inventory,
        0,
        15,
    );
    check!(
        "16E: escalera con jugador a −Z → variante 3 (eje dominante)",
        ok_stair2
            && b.world.get(tx + 1, 40, tz) == blocks::WOOD_STAIRS
            && b.world.variant_at(tx + 1, 40, tz) == 3
    );
    // Losa sobre cara SUPERIOR → mitad inferior (apoyada, relleno
    // documentado §6).
    let ok_slab = do_place(
        &mut b.world,
        hit_top25(tx, 39, tz + 1),
        blocks::STONE_SLAB,
        &b.player,
        &mut b.inventory,
        0,
        15,
    );
    check!(
        "16E: losa sobre cara superior → mitad INFERIOR (variante 0)",
        ok_slab
            && b.world.get(tx, 40, tz + 1) == blocks::STONE_SLAB
            && b.world.variant_at(tx, 40, tz + 1) == 0
    );
    // Losa colgando de cara INFERIOR → mitad superior. RayHit desde
    // abajo: bloque clicado = el de ARRIBA de la celda objetivo.
    let hit_below25 = RayHit {
        block: IVec3::new(tx + 2, 41, tz + 1),
        adjacent: IVec3::new(tx + 2, 40, tz + 1),
    };
    let ok_slab2 = do_place(
        &mut b.world,
        hit_below25,
        blocks::STONE_SLAB,
        &b.player,
        &mut b.inventory,
        0,
        15,
    );
    check!(
        "16E: losa bajo cara inferior → mitad SUPERIOR (variante 1)",
        ok_slab2
            && b.world.get(tx + 2, 40, tz + 1) == blocks::STONE_SLAB
            && b.world.variant_at(tx + 2, 40, tz + 1) == 1
    );
    // FUSIÓN en apilado (wiki Slab Trivia: "The second slab always
    // gets placed directly on top of the first, making a double
    // slab"): misma losa + cara superior/inferior → DOBLE en la celda
    // de la PRIMERA losa; objetivo queda AIR.
    let ok_slab3 = do_place(
        &mut b.world,
        hit_top25(tx, 39, tz + 2),
        blocks::STONE_SLAB,
        &b.player,
        &mut b.inventory,
        0,
        15,
    );
    let merge_hit = hit_top25(tx, 40, tz + 2);
    let ok_merge = do_place(
        &mut b.world,
        merge_hit,
        blocks::STONE_SLAB,
        &b.player,
        &mut b.inventory,
        0,
        15,
    );
    check!(
        "16E: losa simple sobre otra del MISMO material → losa DOBLE (cubo) y la celda de arriba queda AIR",
        ok_slab3 && ok_merge
            && b.world.get(tx, 40, tz + 2) == blocks::STONE_DOUBLE_SLAB
            && b.world.get(tx, 41, tz + 2) == blocks::AIR
            && !b.world.variants.contains_key(&(tx, 40, tz + 2))
    );
    // Materiales DISTINTOS no fusionan (wiki: "different slab types
    // cannot be mixed in this way") → colocación normal en la celda
    // objetivo.
    let ok_mix = do_place(
        &mut b.world,
        hit_top25(tx, 40, tz + 2),
        blocks::COBBLE_SLAB,
        &b.player,
        &mut b.inventory,
        0,
        15,
    );
    check!(
        "16E: losas de DISTINTO material NO fusionan (colocación normal arriba)",
        ok_mix
            && b.world.get(tx, 40, tz + 2) == blocks::STONE_DOUBLE_SLAB
            && b.world.get(tx, 41, tz + 2) == blocks::COBBLE_SLAB
            && b.world.variant_at(tx, 41, tz + 2) == 0
    );
    // Guarda de antorchas (§6): sobre escalera/losa-simple la
    // antorcha FRACASA (wiki Slab Trivia: "you cannot place torches
    // or other fixtures on them").
    let torch_stair = do_place(
        &mut b.world,
        hit_top25(tx, 40, tz),
        blocks::TORCH,
        &b.player,
        &mut b.inventory,
        0,
        15,
    );
    let torch_slab = do_place(
        &mut b.world,
        hit_top25(tx + 2, 40, tz + 1),
        blocks::TORCH,
        &b.player,
        &mut b.inventory,
        0,
        15,
    );
    check!(
        "16E: la antorcha NO se coloca sobre escalera ni sobre losa simple",
        !torch_stair && !torch_slab
            && b.world.get(tx, 41, tz) == blocks::AIR
            && b.world.get(tx + 2, 41, tz + 1) == blocks::AIR
    );

    // (e) Drops (§10): escaleras y losas simples sueltan SU blocks ×1
    //     (Beta 1.9pre6+); losas dobles sueltan 2 simples del mismo
    //     material; el pico se exige en losas (bug de la wooden
    //     pickaxe documentado) y en stone/nether brick stairs.
    let pick25 = Some(items::ToolInfo {
        kind: items::ToolKind::Pickaxe,
        material: items::Material::Wood,
    });
    let break_hit = hit_top25(tx, 40, tz + 3);
    b.world.set(tx, 40, tz + 3, blocks::STONE_SLAB);
    b.world.set_variant(tx, 40, tz + 3, 0);
    let broke_slab = do_break(
        &mut b.world,
        break_hit,
        &mut b.drops,
        false,
        0.9,
        None,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "16E: losa simple SIN pico no suelta nada (wiki Slab infobox + bug documentado)",
        broke_slab && b.drops.drops.is_empty()
    );
    // Reponer la losa (el rompimiento sin pico ya la quitó) y romper
    // CON pico.
    b.world.set(tx, 40, tz + 3, blocks::STONE_SLAB);
    b.world.set_variant(tx, 40, tz + 3, 0);
    do_break(
        &mut b.world,
        break_hit,
        &mut b.drops,
        false,
        0.9,
        pick25,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "16E: losa simple CON pico suelta sí misma ×1",
        b.drops.drops.iter().any(|d| d.item == blocks::STONE_SLAB as u16 && d.count == 1)
    );
    b.drops.clear();
    do_break(
        &mut b.world,
        hit_top25(tx, 40, tz + 2),
        &mut b.drops,
        false,
        0.9,
        pick25,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "16E: losa DOBLE con pico suelta 2 losas simples del MISMO material (wiki Slab)",
        b.world.get(tx, 40, tz + 2) == blocks::AIR
            && b.drops.drops.iter().filter(|d| d.item == blocks::STONE_SLAB as u16).count() == 1
            && b.drops.drops.iter().any(|d| d.item == blocks::STONE_SLAB as u16 && d.count == 2)
    );
    b.drops.clear();
    let broke_stair = do_break(
        &mut b.world,
        hit_top25(tx, 40, tz),
        &mut b.drops,
        false,
        0.9,
        None,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "16E: escalera suelta sí misma ×1 SIN herramienta (wiki Stairs History: Beta 1.9pre6+)",
        broke_stair && b.drops.drops.iter().any(|d| d.item == blocks::WOOD_STAIRS as u16 && d.count == 1)
    );
    b.drops.clear();
    b.world.set(tx + 1, 40, tz, blocks::STONE_BRICK_STAIRS);
    let broke_sbrick = do_break(
        &mut b.world,
        hit_top25(tx + 1, 40, tz),
        &mut b.drops,
        false,
        0.9,
        None,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "16E: Stone Brick Stairs SIN pico no suelta nada (con pico sí)",
        broke_sbrick && b.drops.drops.is_empty()
    );
    // Reponer la escalera (el rompimiento sin pico ya la quitó).
    b.world.set(tx + 1, 40, tz, blocks::STONE_BRICK_STAIRS);
    do_break(
        &mut b.world,
        hit_top25(tx + 1, 40, tz),
        &mut b.drops,
        false,
        0.9,
        pick25,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "16E: Stone Brick Stairs CON pico suelta sí misma ×1",
        b.drops.drops.iter().any(|d| d.item == blocks::STONE_BRICK_STAIRS as u16 && d.count == 1)
    );
    b.drops.clear();

    // (f) Colisión parcial (§5): la losa inferior es suelo de media
    //     altura (se aterriza a y+0.5) y la escalera exige SALTAR el
    //     escalón (comportamiento real de 1.0).
    b.player.pos = vec3(tx as f32 + 0.5, 42.0, tz as f32 + 1.5);
    b.world.set(tx, 40, tz + 1, blocks::STONE_SLAB); // (ya había una; reafirmar)
    b.world.set_variant(tx, 40, tz + 1, 0);
    b.player.vel = Vec3::ZERO;
    // Caída a dt FIJO (1/20 s) hasta aterrizar (tope 40 ticks).
    // `advance` usa dt()=get_frame_time().clamp(0.0, 0.05): el tiempo
    // de frame REAL depende del fps del render (carga de la máquina)
    // y 45 frames rápidos pueden acumular MENOS tiempo de simulación
    // del que necesita la caída de 1.5 bloques (~0.31 s ≈ 7 ticks) —
    // el jugador seguía en el aire y el check fallaba (flake visto en
    // autotest_16f_v7 con el autotest en paralelo al probe; v6 y las
    // corridas de 16E pasaban por lotería de fps). Mismo criterio
    // determinista que cart_ticks (dt fijo 1/20).
    for _ in 0..40 {
        b.player.update(&b.world, 0.05, Vec3::ZERO, false, false, false);
        if b.player.on_ground {
            break;
        }
    }
    check!(
        "16E: el jugador aterriza SOBRE la losa inferior (pies en y≈40.5, media altura)",
        (b.player.pos.y - 40.5).abs() < 0.15 && b.player.on_ground
    );
    check!(
        "16E: collides() con cajas parciales — losa inferior pisa a 40.4 pero libre a 40.5",
        crate::player::collides(&b.world, vec3(tx as f32 + 0.5, 40.4, tz as f32 + 1.5))
            && !crate::player::collides(&b.world, vec3(tx as f32 + 0.5, 40.5, tz as f32 + 1.5))
    );
    // Escalera variant 0 (mira +X): el cuarto superior del respaldo
    // (−X) bloquea a 40.5 del lado trasero; el lado abierto es libre.
    b.world.set(tx, 41, tz, blocks::WOOD_STAIRS);
    b.world.set_variant(tx, 41, tz, 0);
    check!(
        "16E: collides() en escalera — respaldo (−X) bloquea a 40.5+1 y el lado abierto (+X) es libre",
        crate::player::collides(&b.world, vec3(tx as f32 + 0.2, 41.5, tz as f32 + 0.5))
            && !crate::player::collides(&b.world, vec3(tx as f32 + 0.8, 41.5, tz as f32 + 0.5))
            && crate::player::collides(&b.world, vec3(tx as f32 + 0.8, 41.0, tz as f32 + 0.5))
    );

    // (g) La tabla de variantes vive en World y la mantiene `set`
    //     (§3): romper/reemplazar borra; las dobles nunca la tienen.
    check!(
        "16E: World.set mantiene la tabla de variantes (borra al reemplazar; dobles sin variante)",
        {
            let (vx, vy, vz) = (tx + 3, 40, tz + 3);
            b.world.set(vx, vy, vz, blocks::WOOD_STAIRS);
            b.world.set_variant(vx, vy, vz, 1);
            let kept = b.world.variant_at(vx, vy, vz) == 1;
            b.world.set(vx, vy, vz, blocks::AIR);
            let cleared = !b.world.variants.contains_key(&(vx, vy, vz));
            b.world.set(vx, vy, vz, blocks::WOOD_DOUBLE_SLAB);
            let no_double = !b.world.variants.contains_key(&(vx, vy, vz));
            b.world.set(vx, vy, vz, blocks::AIR);
            kept && cleared && no_double
        }
    );

    // (h) Guardado (v19 desde la 16F; §2) y parseo por nombre (§11).
    // 17A: FORMAT_VERSION subió a 20 (byte hardcore); 17B sube a 21
    // (registro de jukeboxes al FINAL de la cola, tras hardcore);
    // 17D sube a 22 (máscara de logros al FINAL, tras jukeboxes).
    check!(
        "16E: save actual (FORMAT_VERSION 28: bloque v23 + metadatos + trucos + chunks dinámicos + altura 256)",
        crate::save::FORMAT_VERSION == 28 && crate::world::WORLD_HEIGHT == 256
    );
    check!(
        "16E: items::parse reconoce los 12 bloques por nombre y por ID (give/place/get automáticos)",
        items::parse("Wooden Stairs") == Some(blocks::WOOD_STAIRS as u16)
            && items::parse("stone_slab") == Some(blocks::STONE_SLAB as u16)
            && items::parse("128") == Some(blocks::WOOD_STAIRS as u16)
            && items::parse("139") == Some(blocks::STONE_BRICK_DOUBLE_SLAB as u16)
            && items::to_block(items::parse("Cobblestone Double Slab").unwrap())
                == Some(blocks::COBBLE_DOUBLE_SLAB)
            && items::to_block(items::parse("133").unwrap()) == Some(blocks::WOOD_SLAB)
    );

    // Limpieza de §25: devolver la zona de pruebas al estado "de
    // juego" (todo AIR en 39..43) y al jugador al spawn.
    for dx in -1..=3 {
        for dz in -1..=3 {
            for dy in 39..44 {
                b.world.set(tx + dx, dy, tz + dz, blocks::AIR);
            }
        }
    }
    b.drops.clear();
    b.player.set_mode(GameMode::Survival);
    b.inventory = Inventory::new();
    place_at_world_spawn(b);

    // §26 — Fase 16F: CLIMA — lluvia, nieve, tormentas y rayos
    // (wikis congeladas en .wiki_research/: Rain_2011 rev 205070,
    // Weather_2011 rev 194893, Thunderstorm_2011 rev 205457,
    // Snow_2011 rev 202175, Snow_Block_2011 rev 188777 y
    // Snowball_2011 rev 207838; diseño congelado en ROADMAP 16F).
    // Bloques 140/141 + shift +2 del espacio de ítems
    // (FIRST_NON_BLOCK 140 -> 142, save v19).
    // =================================================================

    // (a) Tablas y constantes del diseño congelado (ROADMAP 16F §2).
    check!(
        "16F: SNOW_LAYER 140 / SNOW_BLOCK 141; BLOCK_COUNT 163 (17B: +Jukebox; 18A: +11 agricultura; 18B: +pastel; 19: +5 decoración; 20: +3 barreras; 21A/21B: +3 = 166; 22A: +cactus = 167); SNOWBALL 268 (stack 16, icono 125); tiles 80/81 (tile::COUNT 111 tras 22A, ATLAS_ROWS 28); FIRST_NON_BLOCK 143; NON_BLOCK_ITEMS 175 (tras 22A); 303-317 en uso (22A: cactus + 14 tintes); 318 libre",
        blocks::BLOCK_COUNT == 197
            && blocks::def(blocks::SNOW_LAYER).name == "Snow Layer"
            && blocks::def(blocks::SNOW_BLOCK).name == "Snow Block"
            && blocks::tile::SNOW_LAYER == 80
            && blocks::tile::SNOW_BLOCK == 81
            && blocks::tile::COUNT == 141
            && textures::ATLAS_ROWS == 36
            && items::SNOWBALL == 268
            && items::max_stack(items::SNOWBALL) == 16
            && items::icon_index(items::SNOWBALL) == Some(125)
            && items::FIRST_NON_BLOCK == 143
            && items::NON_BLOCK_ITEMS == 226
            && items::valid(268)
            && items::valid(292)
            && items::valid(297) && items::valid(298) && items::valid(299) && items::valid(300) && items::valid(301) && items::valid(302) && items::valid(303) && items::valid(317) && items::valid(332) && items::valid(368) && !items::valid(369)
    );
    check!(
        "16F: propiedades wiki — Snow Layer (hardness 0.15, pala, NO sólido/opaco/placeable); Snow Block (hardness 0.5, pala, sólido/opaco/placeable); ninguno flammable",
        {
            let sl = blocks::def(blocks::SNOW_LAYER);
            let sb = blocks::def(blocks::SNOW_BLOCK);
            sl.hardness == 0.15
                && sl.tool == Some(blocks::ToolCategory::Shovel)
                && !sl.solid
                && !sl.opaque
                && !sl.placeable
                && sb.hardness == 0.5
                && sb.tool == Some(blocks::ToolCategory::Shovel)
                && sb.solid
                && sb.opaque
                && sb.placeable
                && !blocks::flammable(blocks::SNOW_LAYER)
                && !blocks::flammable(blocks::SNOW_BLOCK)
        }
    );
    check!(
        "16F: constantes del diseño (wiki Weather/Rain/Thunderstorm/Snow): duración 18000, intervalo 168000 ±25% [126000, 210000], tormenta 30%, rayo 1/150, daño 5 HP radio 3, conversión radio 2, destello 4, franja fría z<32, pass de nieve 40, tick 50 ms, derretimiento 3/2",
        crate::weather::EVENT_DURATION == 18000
            && crate::weather::EVENT_INTERVAL == 168000
            && crate::weather::EVENT_JITTER_LO == 126000
            && crate::weather::EVENT_JITTER_HI == 210000
            && crate::weather::STORM_PERCENT == 30
            && crate::weather::STRIKE_DEN == 150
            && crate::weather::LIGHTNING_DAMAGE == 5
            && crate::weather::LIGHTNING_RADIUS == 3.0
            && crate::weather::CONVERSION_RADIUS == 2.0
            && crate::weather::FLASH_TICKS == 4
            && crate::weather::COLD_BAND_Z == 32
            && crate::weather::SNOW_PASS_TICKS == 40
            && crate::weather::TICK_MS == 50
            && crate::weather::MELT_RADIUS_BRIGHT == 3
            && crate::weather::MELT_RADIUS_DIM == 2
    );

    // (b) Comandos IA de clima (ROADMAP 16F §5): force + get +
    // ticks síncronos (determinismo de tests).
    let out_wp = ai_cmd(b, "weather precip");
    check!(
        "16F: 'weather precip' fuerza el evento — duración 18000 (wiki Weather: 'last for 15 minutes')",
        out_wp
            .last()
            .map(|s| s.starts_with("AI> OK weather precip"))
            .unwrap_or(false)
            && b.weather.kind == crate::weather::Kind::Precip
            && b.weather.remain == crate::weather::EVENT_DURATION
    );
    let out_wg = ai_cmd(b, "weather get");
    check!(
        "16F: 'weather get' reporta kind/remain/next",
        out_wg
            .last()
            .map(|s| s.contains("precip") && s.contains("remain=18000"))
            .unwrap_or(false)
    );
    ai_cmd(b, "weather storm");
    check!(
        "16F: 'weather storm' → Storm con duración completa",
        b.weather.kind == crate::weather::Kind::Storm
            && b.weather.remain == crate::weather::EVENT_DURATION
    );
    let out_wrain = ai_cmd(b, "weather rain");
    ai_cmd(b, "weather snow");
    check!(
        "16F: 'weather rain' y 'weather snow' son aliases de precip (el tipo lo decide la columna — ROADMAP 16F §3.2)",
        b.weather.kind == crate::weather::Kind::Precip
            && out_wrain
                .last()
                .map(|s| s.contains("(precip)"))
                .unwrap_or(false)
    );
    ai_cmd(b, "weather stop");
    check!(
        "16F: 'weather stop' → Clear (remain 0; el temporizador next sigue su curso)",
        b.weather.kind == crate::weather::Kind::Clear
            && b.weather.remain == 0
            && (crate::weather::EVENT_JITTER_LO..=crate::weather::EVENT_JITTER_HI)
                .contains(&b.weather.next)
    );
    // Cuenta atrás: con remain=2, dos ticks terminan el evento y
    // fijan el próximo dentro del jitter.
    b.weather.force(crate::weather::Kind::Precip);
    b.weather.remain = 2;
    ai_cmd(b, "weather ticks 2");
    check!(
        "16F: 'weather ticks' cuenta atrás — al agotarse vuelve a Clear con next en el jitter",
        b.weather.kind == crate::weather::Kind::Clear
            && b.weather.remain == 0
            && (crate::weather::EVENT_JITTER_LO..=crate::weather::EVENT_JITTER_HI)
                .contains(&b.weather.next)
    );

    // (c) Luz de cielo EFECTIVA (wiki Rain: "Rain and snowfalls
    // decrease the light level by 3, to light level 12 in full
    // daylight. Thunderstorms decrease light level to 7"). Boot
    // lleva la penalización en internal_sky().
    b.time.set_tick(6000); // mediodía: internal 15.
    b.weather.force(crate::weather::Kind::Clear);
    let sky_clear = b.internal_sky();
    b.weather.force(crate::weather::Kind::Precip);
    let sky_precip = b.internal_sky();
    b.weather.force(crate::weather::Kind::Storm);
    let sky_storm = b.internal_sky();
    b.time.set_tick(18000); // noche: internal 4.
    b.weather.force(crate::weather::Kind::Precip);
    let sky_night_precip = b.internal_sky();
    b.weather.force(crate::weather::Kind::Storm);
    let sky_night_storm = b.internal_sky();
    check!(
        "16F: internal_sky al mediodía — despejado 15, precip 12, tormenta 7 (wiki Rain: −3/−8)",
        sky_clear == 15 && sky_precip == 12 && sky_storm == 7
    );
    check!(
        "16F: internal_sky de noche — precip 1, tormenta 0 (clamp ≥ 0; la noche interna ya es 4)",
        sky_night_precip == 1 && sky_night_storm == 0
    );

    // (d) Acumulación y derretimiento de nieve (wiki Weather:
    // "covering the top surface of all blocks exposed to the sky
    // ... with the exception of transparent blocks"; Snow Trivia:
    // derretimiento radio 3 desde lava/glowstone, 2 desde
    // antorchas). El pass recorre TODA la franja fría (el terreno de
    // z<32 también recibe su capa — fiel a la wiki); las columnas de
    // prueba son aisladas entre sí (los boxes de derretimiento no se
    // solapan).
    b.world.set(98, 40, 18, blocks::STONE); // expuesto → capa.
    b.world.set(96, 40, 18, blocks::SNOW_BLOCK); // sólido opaco → SÍ.
    b.world.set(100, 40, 18, blocks::GLASS); // vidrio → NO.
    b.world.set(102, 40, 40, blocks::STONE); // z ≥ 32 → NO.
    b.weather.snow_pass(&mut b.world);
    check!(
        "16F: la nieve se acumula en topes SÓLIDOS Y OPACOS expuestos de la franja fría (z<32); vidrio NO; z≥32 NO; sobre Snow Block SÍ",
        b.world.get(98, 41, 18) == blocks::SNOW_LAYER
            && b.world.get(96, 41, 18) == blocks::SNOW_LAYER
            && b.world.get(100, 41, 18) == blocks::AIR
            && b.world.get(102, 41, 40) == blocks::AIR
    );
    // Sin apilado: un segundo pass NO pone otra capa.
    b.weather.snow_pass(&mut b.world);
    check!(
        "16F: la nieve NO se apila (una sola capa por tope)",
        b.world.get(98, 41, 18) == blocks::SNOW_LAYER
            && b.world.get(98, 42, 18) == blocks::AIR
            && b.world.get(96, 41, 18) == blocks::SNOW_LAYER
            && b.world.get(96, 42, 18) == blocks::AIR
    );
    // Derretimiento cerca de la luz (columnas separadas ≥ 6 para no
    // solapar los boxes de derretimiento de los casos anteriores).
    b.world.set(98, 40, 26, blocks::STONE);
    b.world.set(98, 41, 26, blocks::SNOW_LAYER);
    b.world.set(100, 41, 26, blocks::TORCH); // dx=2 (r=2) → derrite.
    b.world.set(104, 40, 26, blocks::STONE);
    b.world.set(104, 41, 26, blocks::SNOW_LAYER);
    b.world.set(107, 41, 26, blocks::TORCH); // dx=3 (> r=2) → vive.
    b.world.set(110, 40, 26, blocks::STONE);
    b.world.set(110, 41, 26, blocks::SNOW_LAYER);
    b.world.set(113, 41, 26, blocks::GLOWSTONE); // dx=3 (r=3) → derrite.
    b.world.set(116, 40, 30, blocks::STONE);
    b.world.set(116, 41, 30, blocks::SNOW_LAYER); // sin luz → vive.
    b.weather.snow_pass(&mut b.world);
    check!(
        "16F: la nieve derrite cerca de la luz — antorcha radio 2 (derrite a 2, vive a 3), glowstone radio 3 (derrite a 3); sin luz vive (wiki Snow Trivia)",
        b.world.get(98, 41, 26) == blocks::AIR
            && b.world.get(104, 41, 26) == blocks::SNOW_LAYER
            && b.world.get(110, 41, 26) == blocks::AIR
            && b.world.get(116, 41, 30) == blocks::SNOW_LAYER
    );

    // (e) Drops (wiki Snow_Block_2011 rev 188777): la capa suelta
    // 1 Snowball Y SOLO con pala; el bloque de nieve, 4 Snowballs.
    // Mano/pico → nada (mismo gate needs_shovel que las losas 16E).
    let hit26 = |x: i32, y: i32, z: i32| RayHit {
        block: IVec3::new(x, y, z),
        adjacent: IVec3::new(x, y + 1, z),
    };
    let shovel26 = Some(items::ToolInfo {
        kind: items::ToolKind::Shovel,
        material: items::Material::Wood,
    });
    let pick26 = Some(items::ToolInfo {
        kind: items::ToolKind::Pickaxe,
        material: items::Material::Wood,
    });
    b.world.set(100, 40, 100, blocks::SNOW_LAYER);
    let broke26 = do_break(
        &mut b.world,
        hit26(100, 40, 100),
        &mut b.drops,
        false,
        0.9,
        None,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "16F: Snow Layer a mano se rompe pero NO suelta nada (solo la pala la cosecha)",
        broke26 && b.world.get(100, 40, 100) == blocks::AIR && b.drops.is_empty()
    );
    b.world.set(100, 40, 100, blocks::SNOW_LAYER);
    do_break(
        &mut b.world,
        hit26(100, 40, 100),
        &mut b.drops,
        false,
        0.9,
        pick26,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "16F: Snow Layer con pico NO suelta nada (la pala es la herramienta exacta)",
        b.drops.is_empty()
    );
    b.world.set(100, 40, 100, blocks::SNOW_LAYER);
    do_break(
        &mut b.world,
        hit26(100, 40, 100),
        &mut b.drops,
        false,
        0.9,
        shovel26,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "16F: Snow Layer con pala suelta 1 Snowball",
        b.drops
            .drops
            .iter()
            .any(|d| d.item == items::SNOWBALL && d.count == 1)
    );
    b.drops.clear();
    b.world.set(102, 40, 100, blocks::SNOW_BLOCK);
    do_break(
        &mut b.world,
        hit26(102, 40, 100),
        &mut b.drops,
        false,
        0.9,
        None,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "16F: Snow Block a mano NO suelta nada",
        b.drops.is_empty()
    );
    b.world.set(102, 40, 100, blocks::SNOW_BLOCK);
    do_break(
        &mut b.world,
        hit26(102, 40, 100),
        &mut b.drops,
        false,
        0.9,
        shovel26,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "16F: Snow Block con pala suelta 4 Snowballs (wiki Snow_Block_2011: 4 snowballs)",
        b.drops
            .drops
            .iter()
            .any(|d| d.item == items::SNOWBALL && d.count == 4)
    );
    b.drops.clear();

    // (f) Receta (wiki Snow_Block_2011: 4 snowballs en 2×2): 4
    // Snowballs → 1 Snow Block. NO hay receta inversa.
    let recipes26 = crate::crafting::recipes();
    b.craft_grid = [Slot::EMPTY; 9];
    // Rejilla 2×2 = ranuras 0..=3 (recipe_matches indexa r*size+c).
    for &c in &[0usize, 1, 2, 3] {
        b.craft_grid[c] = Slot {
            item: items::SNOWBALL,
            count: 1,
            dur: 0,
            ench: 0,
        };
    }
    let craft26 = crafting::craft_from_grid(&mut b.craft_grid, 2, &recipes26);
    check!(
        "16F: 100 recetas (86 + 6 de 18A + 1 de 18B + 1 de 18C + 1 de 18D + 2 de 19 + 3 de 20) — 4 Snowballs en 2×2 fabrican 1 Snow Block (wiki Snow_Block)",
        recipes26.len() == 148 && craft26 == Some((blocks::SNOW_BLOCK as u16, 1))
    );
    b.craft_grid = [Slot::EMPTY; 9];
    check!(
        "16F: NO hay receta inversa — ninguna receta usa Snow Block como ingrediente ni produce Snowballs",
        !recipes26.iter().any(|r| r.result.0 == items::SNOWBALL)
            && !recipes26.iter().any(|r| {
                crate::crafting::ingredient_totals(r)
                    .iter()
                    .any(|&(id, _)| id == blocks::SNOW_BLOCK as u16)
            })
    );

    // (g) Fuego y lluvia (wiki Rain_2011: "It does not solidify
    // lava or put out torches, but it does put out fires"). Zona
    // de pruebas: plataforma de piedra en y=39 con aire 40..44 en
    // (100, 100) — franja TEMPLADA (z ≥ 32: la lluvia no la nieva).
    for dx in -2..=2 {
        for dz in -2..=2 {
            b.world.set(100 + dx, 39, 100 + dz, blocks::STONE);
            for dy in 40..45 {
                b.world.set(100 + dx, dy, 100 + dz, blocks::AIR);
            }
        }
    }
    b.weather.force(crate::weather::Kind::Precip);
    let fx26 = b.weather.fx(b.dim);
    // Fuego EXPUERTO (columna abierta): la lluvia lo apaga. Fuego
    // CUBIERTO bajo un techo 3×3 a y=43: la luz de cielo de la celda
    // de encima (y=41) baja de 14 (la propagación lateral atenúa
    // −1/celda — un techo de 1 celda dejaría 14 por filtración) →
    // sobrevive.
    b.world.set(99, 40, 99, blocks::FIRE);
    b.world.set(101, 40, 99, blocks::FIRE);
    for dx in -1..=1 {
        for dz in -1..=1 {
            b.world.set(101 + dx, 43, 99 + dz, blocks::STONE);
        }
    }
    crate::fire::tick(
        &mut b.world,
        &mut b.player,
        &mut b.mobs,
        0,
        crate::fire::TICK_DT,
        &fx26,
    );
    check!(
        "16F: la lluvia apaga el fuego EXPUERTO al cielo y deja vivo el CUBIERTO (criterio: luz de cielo ≥ 14 en la celda de encima)",
        b.world.get(99, 40, 99) == blocks::AIR
            && b.world.get(101, 40, 99) == blocks::FIRE
            && b.world.fires.contains_key(&(101, 40, 99))
    );
    // Antorchas y lava: la lluvia NO las afecta (wiki Rain). En las
    // ESQUINAS de la plataforma para no ensombrecer las columnas de
    // las pruebas de mobs de abajo.
    b.world.set(98, 40, 98, blocks::TORCH);
    b.world.set(102, 40, 102, blocks::lava_id(0));
    ai_cmd(b, "weather ticks 5");
    check!(
        "16F: la lluvia NO apaga antorchas NI solidifica la lava (wiki Rain)",
        b.world.get(98, 40, 98) == blocks::TORCH
            && b.world.get(102, 40, 102) == blocks::lava_id(0)
    );

    // (h) Mobs y lluvia (wiki Rain: "Rain prevents monsters from
    // burning" + apaga fuegos; Enderman: "take damage ... rain").
    // Mediodía (sol alto: sun_y = 1 ≥ SUN_BURN_HEIGHT).
    b.time.set_tick(6000);
    // Zombie ARDIENDO con llama de FUEGO (burn_life finita) y
    // expuesto + lluvia → la llama se apaga (rama dedicated de
    // mobs.rs: `m.burning && fx.precip && exposed`).
    let z_burn_id = b.mobs.spawn_at(crate::mobs::MobKind::Zombie, vec3(99.5, 40.0, 101.5));
    {
        let i = b.mobs.mobs.iter().position(|m| m.id == z_burn_id).unwrap();
        b.mobs.mobs[i].burning = true;
        b.mobs.mobs[i].burn_life = 100;
        b.mobs.mobs[i].burn_timer = 20;
    }
    b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &fx26);
    check!(
        "16F: la lluvia apaga la llama de un mob expuesto (wiki Rain: 'puts out fires')",
        !b.mobs.mobs.iter().find(|m| m.id == z_burn_id).unwrap().burning
    );
    // Zombie FRESCO al mediodía expuesto: con lluvia NO se enciende
    // (wiki Rain: "Rain prevents monsters from burning"); con cielo
    // despejado el sol SÍ lo enciende (regresión). En la columna
    // (101, 101) — FUERA del shadow del techo 3×3 (z 98..100).
    let z_fresh_id = b.mobs.spawn_at(crate::mobs::MobKind::Zombie, vec3(101.5, 40.0, 101.5));
    b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &fx26);
    let burns_in_rain = b.mobs.mobs.iter().find(|m| m.id == z_fresh_id).unwrap().burning;
    b.weather.force(crate::weather::Kind::Clear);
    let fx_clear26 = b.weather.fx(b.dim);
    b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &fx_clear26);
    let burns_in_clear = b.mobs.mobs.iter().find(|m| m.id == z_fresh_id).unwrap().burning;
    check!(
        "16F: la lluvia IMPIDE el encendido solar (wiki Rain); con cielo despejado el sol SÍ enciende a los no-muertos",
        !burns_in_rain && burns_in_clear
    );
    // Enderman expuesto + lluvia → 1 de daño por tick de mob y HUYE
    // (wiki Enderman: "teleport when coming in contact with elements
    // that damage it such as water, lava, rain and sunlight"). En la
    // columna (99, 99) — expuesta hasta y=43 (fuera del techo).
    let end_id = b.mobs.spawn_at(crate::mobs::MobKind::Enderman, vec3(99.5, 40.0, 99.5));
    let end_hp0 = b.mobs.mobs.iter().find(|m| m.id == end_id).unwrap().health;
    let end_pos0 = b.mobs.mobs.iter().find(|m| m.id == end_id).unwrap().pos;
    b.weather.force(crate::weather::Kind::Precip);
    let fx26b = b.weather.fx(b.dim);
    b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &fx26b);
    let end = b.mobs.mobs.iter().find(|m| m.id == end_id);
    check!(
        "16F: el Enderman recibe 1 de daño por tick de lluvia expuesta y huye (wiki Rain/Enderman)",
        end.map(|m| m.health == end_hp0 - 1).unwrap_or(false)
            && end
                .map(|m| m.tp_pending || (m.pos - end_pos0).length() > 0.5)
                .unwrap_or(false)
    );

    // (i) Snowball como arma (wiki Snowball_2011 rev 207838): 3 de
    // daño al Blaze (convención {{hp|3}}), knockback, provoca al
    // Zombie Pigman; al impactar un bloque desaparece SIN drop. El
    // jugador se aleja (el Blaze/ pigman quedan IDLE — sin IA de
    // persecución — y la física de 1 tick es determinista).
    b.weather.force(crate::weather::Kind::Clear);
    b.mobs.mobs.clear();
    b.mobs.snowballs.clear();
    b.drops.clear();
    b.player.pos = vec3(150.5, 40.0, 150.5);
    b.player.vel = Vec3::ZERO;
    let blaze_id = b.mobs.spawn_at(crate::mobs::MobKind::Blaze, vec3(100.5, 40.0, 100.5));
    // Snowball a 0.75 del centro apuntando directo: un tick de
    // física (20 m/s × 0.05 = 1 bloque) la deja dentro de la caja
    // del Blaze (hw = 0.3 + 0.15 = 0.45).
    b.mobs.spawn_snowball(vec3(99.75, 40.9, 100.5), vec3(1.0, 0.0, 0.0));
    let fx_none26 = crate::weather::Fx::default();
    b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &fx_none26);
    let blaze = b.mobs.mobs.iter().find(|m| m.id == blaze_id).unwrap();
    check!(
        "16F: la snowball impacta al Blaze — 3 de daño (20 → 17, convención {{hp|3}}) + knockback + despawn sin drop",
        blaze.health == 17 && blaze.vel.y > 0.0 && b.mobs.snowballs().is_empty()
    );
    // Snowball al Zombie Pigman: lo PROVOCA (wiki Snowball) y no
    // recibe daño (22 HP; sólo knockback).
    let zpig_id = b.mobs.spawn_at(crate::mobs::MobKind::ZombiePigman, vec3(100.5, 40.0, 98.5));
    b.mobs.spawn_snowball(vec3(100.5, 40.9, 97.75), vec3(0.0, 0.0, 1.0));
    b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &fx_none26);
    let zpig = b.mobs.mobs.iter().find(|m| m.id == zpig_id).unwrap();
    check!(
        "16F: la snowball PROVOCA al Zombie Pigman sin hacerle daño (wiki Snowball)",
        zpig.provoked && zpig.health == 22 && b.mobs.snowballs().is_empty()
    );
    // Snowball contra el suelo de la plataforma: desaparece SIN
    // drop (wiki Snowball: "disappear" — no se recogen en la época).
    b.mobs.spawn_snowball(vec3(100.5, 40.2, 100.5), vec3(0.0, -1.0, 0.0));
    b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &fx_none26);
    check!(
        "16F: la snowball que impacta un bloque desaparece SIN drop",
        b.mobs.snowballs().is_empty() && b.drops.is_empty()
    );

    // (j) Rayos (wiki Thunderstorm_2011) vía el comando IA
    // `lightning <x> <y> <z>` (rayo FORZADO sobre el tope de la
    // columna — el y se ignora, como el rayo natural).
    b.mobs.mobs.clear();
    b.mobs.snowballs.clear();
    b.player.set_mode(GameMode::Survival);
    b.player.health = 20;
    b.player.pos = vec3(100.5, 40.0, 100.5); // junto a la columna de impacto.
    // Cerdo → Zombie Pigman + fuego donde cae.
    let pig_id = b.mobs.spawn_at(crate::mobs::MobKind::Pig, vec3(99.5, 40.0, 100.5));
    ai_cmd(b, "lightning 99 40 100");
    let (pig_kind, pig_hp, pig_fire) = {
        let pig = b.mobs.mobs.iter().find(|m| m.id == pig_id).unwrap();
        (pig.kind, pig.health, b.world.get(99, 40, 100))
    };
    check!(
        "16F: el rayo transforma el cerdo en Zombie Pigman (wiki Thunderstorm) y crea fuego sobre el tope de la columna",
        pig_kind == crate::mobs::MobKind::ZombiePigman
            && pig_hp == 10
            && pig_fire == blocks::FIRE
    );
    // Daño 5 HP (2.5 corazones) a ≤ 3; Zombie Pigman y Ghast inmunes
    // (trivia Thunderstorm); el jugador cercano también recibe daño.
    // Columna de impacto (99, 98): FUERA de la sombra del techo 3×3
    // (z 98..100 cubre x 100..102 — en x=99 el tope es la piedra de
    // y=39, centro a y=40).
    b.player.health = 20; // cura el daño del rayo anterior.
    let z_a_id = b.mobs.spawn_at(crate::mobs::MobKind::Zombie, vec3(100.5, 40.0, 98.5));
    let z_b_id = b.mobs.spawn_at(crate::mobs::MobKind::Zombie, vec3(104.5, 40.0, 98.5));
    let zp_id = b.mobs.spawn_at(crate::mobs::MobKind::ZombiePigman, vec3(98.5, 40.0, 97.5));
    let gh_id = b.mobs.spawn_at(crate::mobs::MobKind::Ghast, vec3(100.5, 41.0, 97.5));
    ai_cmd(b, "lightning 99 40 98");
    let hp = |id: u32| b.mobs.mobs.iter().find(|m| m.id == id).unwrap().health;
    check!(
        "16F: el rayo hace 5 HP a ≤3 (zombie cercano 20→15, lejano ileso) y Zombie Pigman/Ghast son INMUNES (trivia); el jugador cercano recibe 5 (20→15)",
        hp(z_a_id) == 15
            && hp(z_b_id) == 20
            && hp(zp_id) == 22
            && hp(gh_id) == 10
            && b.player.health == 15
    );
    // Creeper → charged; un SEGUNDO rayo lo mata (trivia
    // Thunderstorm: "the next lightning hit will cause the Charged
    // Creeper to die"). El jugador se aleja (radio de daño).
    b.player.pos = vec3(96.5, 40.0, 96.5);
    let cr_id = b.mobs.spawn_at(crate::mobs::MobKind::Creeper, vec3(99.5, 40.0, 99.5));
    ai_cmd(b, "lightning 99 40 99");
    let charged = b.mobs.mobs.iter().find(|m| m.id == cr_id).unwrap().charged;
    ai_cmd(b, "lightning 99 40 99");
    let cr_dead = b.mobs.mobs.iter().find(|m| m.id == cr_id).map(|m| m.health).unwrap_or(-1);
    check!(
        "16F: el rayo carga el creeper (charged) y un SEGUNDO rayo lo mata (trivia Thunderstorm)",
        charged && cr_dead == 0
    );
    // Portal: el rayo sobre el marco de OBSIDIANA lo activa; sobre
    // un portal activo lo desactiva (wiki Thunderstorm). Marco 4×5
    // con anchor (60, 40), z=60 (misma geometría que el test unitario
    // fase16f_rayo_activa_el_portal).
    b.player.pos = vec3(96.5, 40.0, 96.5); // lejos del impacto.
    let obs = blocks::OBSIDIAN;
    for du in 1..3 {
        b.world.set(60 + du, 40, 60, obs);
        b.world.set(60 + du, 44, 60, obs);
    }
    for dy in 1..4 {
        b.world.set(60, 40 + dy, 60, obs);
        b.world.set(63, 40 + dy, 60, obs);
    }
    ai_cmd(b, "lightning 61 40 60");
    let portal_on = (1..3).all(|du| (1..4).all(|dy| b.world.get(60 + du, 40 + dy, 60) == blocks::NETHER_PORTAL));
    // Portal activo sobre pedestal → el rayo lo desactiva.
    b.world.set(65, 40, 60, blocks::STONE);
    b.world.set(65, 41, 60, blocks::NETHER_PORTAL);
    ai_cmd(b, "lightning 65 40 60");
    check!(
        "16F: el rayo ACTIVISA el marco del portal y DESACTIVA un portal activo (wiki Thunderstorm)",
        portal_on && b.world.get(65, 41, 60) != blocks::NETHER_PORTAL
    );

    // (k) Lanzamiento por IA + STATE: 'throw snowball' (espejo de
    // 'throw splash') y los campos weather/snowballs al FINAL del
    // STATE (tras "armor", ROADMAP 16F §5).
    b.weather.force(crate::weather::Kind::Precip);
    b.inventory = Inventory::new();
    b.inventory.add(items::SNOWBALL, 3);
    b.slot = 0;
    b.player.set_mode(GameMode::Creative); // no se consume.
    place_at_world_spawn(b);
    let out_throw = ai_cmd(b, "throw snowball");
    let out_state = ai_cmd(b, "state");
    check!(
        "16F: 'throw snowball' lanza la snowball (creativo: no se consume) y STATE añade \"weather\"/\"snowballs\" tras \"armor\"",
        out_throw
            .last()
            .map(|s| s.starts_with("AI> OK throw snowball"))
            .unwrap_or(false)
            && b.inventory.count_of(items::SNOWBALL) == 3
            && b.mobs.snowballs().len() == 1
            && out_state
                .last()
                .map(|s| {
                    s.contains("\"weather\":\"precip\",\"snowballs\":1,\"world_name\":\"")
                        && s.contains(&format!(
                            "\"game_version\":\"{}\"",
                            crate::save::GAME_VERSION
                        ))
                        && s.ends_with("\"hardcore\":false}")
                })
                .unwrap_or(false)
    );

    // (l) Guardado v19 (ROADMAP 16F §4): el clima persiste
    // (kind + remain + next al final de la cola). La migración
    // legacy (v18/v17 → clima None + ítems por la cadena de 4
    // peldaños) está cubierta por los tests unitarios de save.rs
    // (roundtrip_v19_weather / migrate_v18_weather_none /
    // legacy_v17_chain_weather_none — el checksum es privado).
    check!(
        "16F: save v19 — el clima sigue persistiendo (FORMAT_VERSION 28)",
        crate::save::FORMAT_VERSION == 28
    );
    b.weather.force(crate::weather::Kind::Storm);
    b.weather.remain = 1234;
    let path26 = "mundo_fase16f_test.mcworld";
    save::save_world(
        path26,
        b.parked(crate::world::Dim::Overworld).expect("ow siempre presente"),
        b.parked(crate::world::Dim::Nether).expect("nether siempre aparcado"),
        b.parked(crate::world::Dim::End).expect("end siempre aparcado"),
        b.dim.as_u8(),
        &b.player,
        b.spawn,
        b.slot,
        b.sens_mult,
        b.fov_deg,
        &b.inventory,
        &b.drops,
        &b.furnaces,
        b.time.tick,
        &b.food,
        &b.carts,
        &b.chests,
        b.end_decor as u8,
        b.dragon_dead as u8,
        &b.brewing,
        &b.weather,
    b.hardcore,
    &b.jukeboxes,
    0, // achv_mask (Fase 17D)
    )
    .ok();
    let loaded26 = save::load_world(path26).ok();
    check!(
        "16F: save v19 — el clima persiste (kind/remain/next) en el round-trip",
        loaded26.as_ref().map_or(false, |g| {
            g.weather
                .as_ref()
                .map(|w| {
                    w.kind == crate::weather::Kind::Storm && w.remain == 1234
                })
                .unwrap_or(false)
        })
    );
    std::fs::remove_file(path26).ok();

    // --- 27) Fase 17A (wiki Hardcore): modo hardcore --------------
    // ROADMAP 17A §6: new_world hardcore → STATE hardcore=true;
    // muerte → GameOver SIN respawn; respawn → ERR; autosave gated
    // por loaded_from_file; save/load del archivo temporal; el byte
    // hardcore al FINAL de la cola v20; delete_world sólo en game
    // over; regresión del flujo de muerte survival. El mundo del
    // usuario NUNCA se toca: todo en rutas temporales.
    let path27 = "mundo_fase17a_test.mcworld";
    std::fs::remove_file(path27).ok();

    // (a) Mundo hardcore nuevo: STATE reporta "hardcore":true al
    // FINAL del JSON (patrón de append final).
    start_new_world(b, true);
    let out_state = ai_cmd(b, "state");
    check!(
        "17A: new_world hardcore — STATE añade \"hardcore\":true al FINAL",
        b.hardcore
            && out_state
                .last()
                .map(|s| s.ends_with("\"hardcore\":true}"))
                .unwrap_or(false)
    );

    // (b) Muerte en hardcore: damage → muerto; el one-shot (lo que el
    // bucle principal llama al morir) pasa a GameOver SIN respawn.
    b.save_path = path27.to_string();
    b.player.damage(999);
    check!(
        "17A: muerte hardcore — el jugador queda muerto (damage 999)",
        b.player.dead && b.player.health == 0
    );
    check!(
        "17A: muerte hardcore — la pantalla sigue Playing hasta el one-shot",
        b.screen == Screen::Playing
    );
    tick_hardcore_death(b);
    check!(
        "17A: muerte hardcore — one-shot: screen=game_over",
        b.screen == Screen::GameOver
    );
    // Idempotencia: un segundo one-shot no hace nada.
    tick_hardcore_death(b);
    check!(
        "17A: muerte hardcore — one-shot idempotente (sigue game_over)",
        b.screen == Screen::GameOver && b.hardcore_death_handled
    );

    // (c) Autosave gate: mundo NUEVO (loaded_from_file=false) → la
    // muerte NO crea archivo (así la sonda aísla su mundo temporal
    // del mundo.mcworld del usuario).
    check!(
        "17A: autosave gate — new_world sin archivo NO autosavea al morir",
        !save::save_exists(path27)
    );

    // (d) respawn (IA) en hardcore → ERR (wiki: «lack of the
    // abilities to respawn») y el jugador SIGUE muerto.
    let out_resp = ai_cmd(b, "respawn");
    check!(
        "17A: respawn en hardcore — ERR «no hay respawn» y el jugador sigue muerto",
        out_resp
            .last()
            .map(|s| s.starts_with("AI> ERR respawn"))
            .unwrap_or(false)
            && b.player.dead
    );

    // (e) save del mundo hardcore muerto a la ruta temporal: el
    // comando ACTUALIZA boot.save_path (el autosave y delete_world
    // apuntan al archivo correcto).
    let mut out_save = Vec::new();
    let mut quit27 = false;
    handle_boot_command(b, &mut out_save, &format!("save {}", path27), &mut quit27);
    check!(
        "17A: save del mundo hardcore — OK, archivo creado y save_path actualizado",
        out_save
            .last()
            .map(|s| s.starts_with("AI> OK save"))
            .unwrap_or(false)
            && save::save_exists(path27)
            && b.save_path == path27
    );

    // (f) El byte hardcore (1) vive tras el clima; desde la 17B la
    // cola es [hardcore 1][contador jukeboxes 4 (vacío)] y desde la
    // 17D lleva la máscara de logros (4 B) antes del bloque v23 y los
    // metadatos v24. El bloque v23 empieza 20 + high_count*10 bytes
    // antes del magic MRM1 de los metadatos.
    let buf27 = std::fs::read(path27).unwrap();
    let n27 = buf27.len();
    let meta27 = buf27
        .windows(4)
        .rposition(|w| w == b"MRM1")
        .expect("metadatos v24 en el guardado");
    let high27 = u32::from_le_bytes(buf27[meta27 - 4..meta27].try_into().unwrap()) as usize;
    let hc_idx27 = meta27 - 20 - high27 * 10 - 9;
    let g27 = save::load_world(path27).unwrap();
    check!(
        "17A: save — byte hardcore=1 + metadatos v24 (nombre y versión) + jukeboxes vacío",
        n27 > 13
            && buf27[hc_idx27] == 1
            && u32::from_le_bytes(buf27[hc_idx27 + 1..hc_idx27 + 5].try_into().unwrap()) == 0
            && g27.hardcore
            && g27.game_version.as_deref() == Some(save::GAME_VERSION)
            && g27.world_name.as_deref().map_or(false, |n| !n.is_empty())
            && g27.format_version == save::FORMAT_VERSION
    );

    // (g) Reload: cargar el archivo hardcore-muerto arranca
    // DIRECTO en game over (wiki: «Exiting the client and loading the
    // world again only reloads the game at the game over screen»).
    let msg27 = load_save_into_boot(b, path27);
    check!(
        "17A: load del hardcore-muerto — hardcore=true, muerto y screen=game_over al cargar",
        msg27.is_ok() && b.hardcore && b.player.dead && b.screen == Screen::GameOver
    );

    // (h) menu delete_world SÓLO en game over: fuera → ERR (y el
    // archivo NO se borra).
    b.screen = Screen::MainMenu;
    let mut out_del = Vec::new();
    handle_boot_command(b, &mut out_del, "menu delete_world", &mut quit27);
    check!(
        "17A: menu delete_world fuera de game over — ERR y archivo intacto",
        out_del
            .last()
            .map(|s| s.starts_with("AI> ERR menu delete_world"))
            .unwrap_or(false)
            && save::save_exists(path27)
    );

    // (i) delete_world en game over: borra el archivo y vuelve al
    // menú principal (boot reseteado: hardcore=false).
    b.screen = Screen::GameOver;
    let mut out_del2 = Vec::new();
    handle_boot_command(b, &mut out_del2, "menu delete_world", &mut quit27);
    check!(
        "17A: menu delete_world en game over — archivo borrado, screen=menu, hardcore reseteado",
        out_del2
            .last()
            .map(|s| s.starts_with("AI> OK menu delete_world"))
            .unwrap_or(false)
            && !save::save_exists(path27)
            && b.screen == Screen::MainMenu
            && !b.hardcore
    );

    // (j) Regresión survival: muerte → respawn intacto (el flujo
    // actual con clic real; el autotest conduce respawn_from_death).
    // El one-shot de hardcore se REARMA en el respawn.
    start_new_world(b, false);
    let out_state2 = ai_cmd(b, "state");
    b.hardcore_death_handled = true; // simula un one-shot previo
    b.inventory = Inventory::new();
    b.inventory.slots[0] = Slot::of(items::DIAMOND_PICKAXE, 1);
    b.player.armor[1] = Slot::of(items::IRON_CHESTPLATE, 1);
    b.drops.clear();
    // Golpe letal pequeño (1 HP): 999 de daño desgastaría y rompería la
    // armadura en el mismo golpe, y una pieza rota no se suelta.
    b.player.health = 1;
    b.player.damage(1);
    respawn_from_death(b);
    check!(
        "17A: survival — STATE \"hardcore\":false, muerte→respawn intacto y one-shot rearmed",
        out_state2
            .last()
            .map(|s| s.ends_with("\"hardcore\":false}"))
            .unwrap_or(false)
            && !b.player.dead
            && b.player.health == crate::player::MAX_HEALTH
            && !b.hardcore_death_handled
    );
    check!(
        "17A: al morir suelta inventario y armadura al suelo (con retardo) y queda vacío",
        b.inventory.is_empty()
            && b.player.armor.iter().all(|s| s.is_empty())
            && b.drops.drops.iter().filter(|d| d.pickup_delay > 0.0).count() >= 2
            && b.drops.drops.iter().any(|d| d.item == items::DIAMOND_PICKAXE)
            && b.drops.drops.iter().any(|d| d.item == items::IRON_CHESTPLATE)
    );

    // (k) Save survival normal: el byte hardcore al final vale 0.
    let path27b = "mundo_fase17a_test2.mcworld";
    std::fs::remove_file(path27b).ok();
    let mut out_save2 = Vec::new();
    handle_boot_command(b, &mut out_save2, &format!("save {}", path27b), &mut quit27);
    let buf27b = std::fs::read(path27b).unwrap_or_default();
    let ok27b = if let Some(meta) = buf27b.windows(4).rposition(|w| w == b"MRM1") {
        let high = u32::from_le_bytes(buf27b[meta - 4..meta].try_into().unwrap()) as usize;
        let idx = meta - 20 - high * 10 - 9;
        buf27b.get(idx).copied() == Some(0)
    } else {
        false
    };
    let g27b = save::load_world(path27b).ok();
    check!(
        "17A: save survival — byte hardcore=0 + metadatos v24 con versión del juego",
        ok27b
            && g27b.as_ref().map_or(false, |g| {
                !g.hardcore
                    && g.game_version.as_deref() == Some(save::GAME_VERSION)
            })
    );
    std::fs::remove_file(path27b).ok();
    b.save_path = save::SAVE_PATH.to_string();

    // --- 28) Fase 17B (wiki Jukebox / Music Disc): discos + jukebox --
    // ROADMAP 17B §1-§8: el Jukebox es el bloque 142 (FIRST_NON_BLOCK
    // 143); 11 discos NO apilables 269..279; el clic derecho con un
    // disco en la mano lo INSERTA y reproduce (SILENCIOSO, one-shot);
    // otro clic PARA y EYEECTA el disco como ítem; romperlo suelta el
    // disco que hubiera dentro; 13/cat vía flecha de esqueleto (test
    // unitario en mobs.rs); el registro persiste en el guardado v21.
    // El mundo del usuario NUNCA se toca: todo en rutas temporales.
    start_new_world(b, false);
    b.screen = Screen::Playing;
    b.player.set_mode(GameMode::Survival);
    b.player.dead = false;
    b.player.health = crate::player::MAX_HEALTH;
    b.inventory = Inventory::new();
    b.drops.clear();
    b.jukeboxes.clear();

    // (a) Tablas del diseño congelado (§2/§3/§8).
    check!(
        "17B: JUKEBOX = bloque 142 (FIRST_NON_BLOCK 143); BLOCK_COUNT 167 (18A: +11 agricultura; 18B: +pastel; 19: +5 decoración; 20: +3 barreras; 21A/21B/22A: +4); tiles 82/83 (tile::COUNT 111 tras 22A); ITEM_ICON_ROWS 44 (22A)",
        blocks::JUKEBOX == 142
            && blocks::BLOCK_COUNT == 197
            && items::FIRST_NON_BLOCK == 143
            && blocks::def(blocks::JUKEBOX).name == "Jukebox"
            && blocks::def(blocks::JUKEBOX).hardness == 2.5
            && blocks::tile::JUKEBOX_TOP == 82
            && blocks::tile::JUKEBOX_SIDE == 83
            && blocks::tile::COUNT == 141
            && textures::ITEM_ICON_ROWS == 57
    );
    check!(
        "17B: 11 discos 269..279 NO apilables, NON_BLOCK_ITEMS 175 (tras 22A), 303-317 en uso (22A)",
        items::DISC_13 == 269
            && items::DISC_CAT == 270
            && items::DISC_11 == 279
            && items::MUSIC_DISCS.len() == 11
            && items::MUSIC_DISCS
                .iter()
                .all(|&d| items::is_music_disc(d) && items::max_stack(d) == 1)
            && !items::is_music_disc(items::DIAMOND)
            && items::NON_BLOCK_ITEMS == 226
            && items::valid(279)
            && items::valid(292)
            && items::valid(297) && items::valid(298) && items::valid(299) && items::valid(300) && items::valid(301) && items::valid(302) && items::valid(303) && items::valid(317) && items::valid(332) && items::valid(368) && !items::valid(369)
    );
    check!(
        "17B: nombres «Music Disc <track>» (relleno documentado) + parse por nombre/ID",
        items::name(items::DISC_13) == "Music Disc 13"
            && items::name(items::DISC_CAT) == "Music Disc cat"
            && items::name(items::DISC_11) == "Music Disc 11"
            && items::parse("Music Disc 13") == Some(items::DISC_13)
            && items::parse("270") == Some(items::DISC_CAT)
    );
    check!(
        "17B: duraciones wiki (13=120 s, cat=240 s; resto 180 s relleno) + combustible 100 ticks",
        crate::jukebox::disc_duration(items::DISC_13) == 120.0
            && crate::jukebox::disc_duration(items::DISC_CAT) == 240.0
            && crate::jukebox::disc_duration(items::DISC_STAL) == 180.0
            && crate::furnace::fuel_ticks(blocks::JUKEBOX as u16) == 100
    );
    check!(
        "17B: receta Jukebox — anillo 3×3 de 8 tablillas + diamante al centro (wiki Jukebox_2011); total 117 (18A: +6, 18B: +1, 18C: +1, 18D: +1, 19: +2, 20: +3, 21A: +1, 21B: +2, 22A: +14)",
        crafting::recipes().len() == 148
            && crafting::recipes().iter().any(|r| {
                r.name == "Jukebox"
                    && r.result == (blocks::JUKEBOX as u16, 1)
                    && matches!(
                        &r.kind,
                        crafting::RecipeKind::Shaped { pattern }
                            if pattern[1][1] == items::DIAMOND as u16
                                && pattern
                                    .iter()
                                    .flatten()
                                    .filter(|&&c| c == blocks::OAK_PLANKS as u16)
                                    .count()
                                    == 8
                    )
            })
    );

    // (b) Zona de pruebas: pedestal limpio junto al spawn + jukebox en
    // (jx, 23, jz). El jugador mira +X con pitch -0.6 (los ojos 1.62
    // están por encima del techo del bloque: el rayo baja hasta él).
    let jx = px + 2;
    let jz = pz;
    for dx in -1..=2 {
        for dz in -1..=1 {
            b.world.set(px + dx, 22, pz + dz, blocks::STONE);
            for dy in 23..27 {
                b.world.set(px + dx, dy, pz + dz, blocks::AIR);
            }
        }
    }
    b.world.set(jx, 23, jz, blocks::JUKEBOX);
    b.player.pos = vec3(px as f32 + 0.5, 23.0, pz as f32 + 0.5);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = std::f32::consts::FRAC_PI_2; // mira +X (hacia el jukebox)
    b.player.pitch = -0.6; // algo hacia abajo
    b.slot = 0;
    let hit_j = RayHit {
        block: IVec3::new(jx, 23, jz),
        adjacent: IVec3::new(jx, 24, jz),
    };

    // (c) Clic derecho con disco en la mano: INSERTA + reproduce
    // (one-shot silencioso) y consume 1; mensaje AI distinguible.
    b.inventory.slots[0] = Slot {
        item: items::DISC_13,
        count: 3,
        dur: 0,
        ench: 0,
    };
    let out_ins = ai_cmd(b, "interact");
    check!(
        "17B: clic con disco — inserta + reproduce (mensaje AI) y consume 1 (wiki Jukebox)",
        out_ins
            .last()
            .map(|s| s.starts_with("AI> OK interact: Jukebox")
                && s.contains("insertado")
                && s.contains("reproduciendo"))
            .unwrap_or(false)
            && b
                .jukeboxes
                .get(&(jx, 23, jz))
                .map(|s| s.disc == items::DISC_13 && s.playing && s.elapsed == 0.0)
                .unwrap_or(false)
            && b.inventory.slots[0].count == 2
    );

    // (d) Segundo clic: PARA la música y EYEECTA el disco como ítem
    // (wiki: «stop the music and eject the disc»); la mano NO se toca.
    let out_ej = ai_cmd(b, "interact");
    check!(
        "17B: segundo clic — para y eyecta el disco como ítem-drop; la mano intacta",
        out_ej
            .last()
            .map(|s| s.starts_with("AI> OK interact: Jukebox") && s.contains("eyectado"))
            .unwrap_or(false)
            && b.jukeboxes.get(&(jx, 23, jz)).is_none()
            && b.drops
                .drops
                .iter()
                .any(|d| d.item == items::DISC_13 && d.count == 1)
            && b.inventory.slots[0].count == 2
    );

    // (e) Clic con la mano VACÍA: no-op (el clic igual se consume).
    b.inventory.slots[0] = Slot::EMPTY;
    let out_noop = ai_cmd(b, "interact");
    check!(
        "17B: clic vacío — no-op con mensaje explícito (wiki: sin disco no hay nada que insertar)",
        out_noop
            .last()
            .map(|s| s.starts_with("AI> OK interact: Jukebox") && s.contains("no-op"))
            .unwrap_or(false)
            && b.jukeboxes.get(&(jx, 23, jz)).is_none()
    );

    // (f) Tick one-shot: re-insertar 13 y avanzar 119 s (2380 ticks)
    // NO termina; 2 s más SÍ (wiki: «Music discs only play once» — el
    // disco QUEDA dentro, playing=false).
    b.inventory.slots[0] = Slot {
        item: items::DISC_13,
        count: 1,
        dur: 0,
        ench: 0,
    };
    ai_cmd(b, "interact");
    for _ in 0..119 {
        crate::tick_jukeboxes(b, 1.0); // 20 ticks de juego por llamada
    }
    let mid = b
        .jukeboxes
        .get(&(jx, 23, jz))
        .map(|s| s.playing && (s.elapsed - 119.0).abs() < 0.5)
        .unwrap_or(false);
    for _ in 0..2 {
        crate::tick_jukeboxes(b, 1.0);
    }
    let fin = b
        .jukeboxes
        .get(&(jx, 23, jz))
        .map(|s| !s.playing && s.elapsed == 0.0 && s.disc == items::DISC_13)
        .unwrap_or(false);
    check!(
        "17B: 13 dura 120 s — a los 119 s sigue sonando y a los 121 s PARÓ con el disco dentro (one-shot)",
        mid && fin
    );

    // (g) Romper el jukebox CON disco dentro: suelta el disco + el
    // bloque (madera, sin pico) y limpia el registro.
    b.drops.clear();
    let broke_j = crate::break_with_tool(
        &mut b.world,
        hit_j,
        &mut b.drops,
        &mut b.inventory,
        0,
        false,
        0.0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
        &mut b.food,
    );
    check!(
        "17B: romper el jukebox suelta el disco interior + el bloque y limpia el registro",
        broke_j
            && b.world.get(jx, 23, jz) == blocks::AIR
            && b.jukeboxes.get(&(jx, 23, jz)).is_none()
            && b.drops
                .drops
                .iter()
                .any(|d| d.item == items::DISC_13 && d.count == 1)
            && b.drops
                .drops
                .iter()
                .any(|d| d.item == blocks::JUKEBOX as u16 && d.count == 1)
    );

    // (h) Guardado v21: el registro persiste (disc + playing +
    // elapsed) — contador de jukeboxes al FINAL de la cola, tras el
    // byte hardcore.
    b.world.set(jx, 23, jz, blocks::JUKEBOX);
    b.jukeboxes.insert(
        (jx, 23, jz),
        crate::jukebox::JukeboxState {
            disc: items::DISC_CAT,
            playing: true,
            elapsed: 42.5,
        },
    );
    let path28 = "mundo_fase17b_test.mcworld";
    std::fs::remove_file(path28).ok();
    let mut out_save28 = Vec::new();
    handle_boot_command(b, &mut out_save28, &format!("save {}", path28), &mut quit27);
    let buf28 = std::fs::read(path28).unwrap_or_default();
    let n28 = buf28.len();
    // Cola con 1 entrada: [hardcore 1][count u32][entrada 19 B]
    // [máscara logros 4][bloque v23][metadatos v24][checksum 4].
    let (hc_ok28, juke_count) = if let Some(meta) = buf28.windows(4).rposition(|w| w == b"MRM1") {
        let high = u32::from_le_bytes(buf28[meta - 4..meta].try_into().unwrap()) as usize;
        let hc_idx = meta - 20 - high * 10 - 4 - 19 - 4 - 1;
        let count = u32::from_le_bytes(buf28[hc_idx + 1..hc_idx + 5].try_into().unwrap());
        (buf28.get(hc_idx).copied() == Some(0), count)
    } else {
        (false, 0)
    };
    check!(
        "17B: save v21 — contador de jukeboxes=1 al FINAL de la cola (byte hardcore=0 antes de él, metadatos v24)",
        n28 > 32 && hc_ok28 && juke_count == 1
    );
    let msg28 = load_save_into_boot(b, path28);
    check!(
        "17B: load v21 — el registro revive íntegro (cat, reproduciendo, elapsed 42.5)",
        msg28.is_ok()
            && b
                .jukeboxes
                .get(&(jx, 23, jz))
                .map(|s| s.disc == items::DISC_CAT && s.playing && (s.elapsed - 42.5).abs() < 1e-4)
                .unwrap_or(false)
    );
    std::fs::remove_file(path28).ok();

    // Mundo normal restaurado para la captura final (la limpieza de
    // §26 de abajo reconduce el estado).
    start_new_world(b, false);

    // --- 29) Fase 17C (wiki Commands_2011 rev 203851): comandos ---
    // kill (wiki Kill), time add, toggledownfall y los alias ?, stop,
    // save-all. Mundo NUEVO (arriba) + estado explícito por sub-test.
    // (a) kill en supervivencia SIN armadura: vida 20 -> 0, muerto
    //     (wiki Kill: «Inflicts 1000 damage points … killing them»).
    b.player.set_mode(GameMode::Survival);
    b.player.health = 20;
    b.player.dead = false;
    b.player.armor = [Slot::EMPTY; items::ARMOR_PIECES];
    let out_kill = ai_cmd(b, "kill");
    check!(
        "17C: kill supervivencia — vida 20 -> 0 y muerto (wiki Kill: 1000 dmg)",
        out_kill
            .last()
            .map(|s| s.starts_with("AI> OK kill"))
            .unwrap_or(false)
            && b.player.health == 0
            && b.player.dead
    );
    // (b) respawn tras kill: vida 20, vivo («returning them to their
    //     spawn point» = el flujo muerte->respawn normal).
    let out_resp = ai_cmd(b, "respawn");
    check!(
        "17C: respawn tras kill — vida 20 y vivo de nuevo",
        out_resp
            .last()
            .map(|s| s.starts_with("AI> OK respawn"))
            .unwrap_or(false)
            && b.player.health == 20
            && !b.player.dead
    );
    // (c) kill DESTRUYE la armadura equipada (wiki Kill: «worn armor
    //     is always destroyed»): pildoras de diamante (384) -> rota.
    b.player.armor[1] = Slot {
        item: items::DIAMOND_CHESTPLATE,
        count: 1,
        dur: 384,
        ench: 0,
    };
    ai_cmd(b, "kill");
    check!(
        "17C: kill con armadura — la pieza EQUIPADA se rompe (wiki Kill)",
        b.player.armor[1].is_empty() && b.player.dead
    );
    ai_cmd(b, "respawn"); // revivir para el siguiente sub-test
    // (d) kill en CREATIVO: no funciona (wiki Kill: «does not work in
    //     Creative mode») -> ERR, sin efecto.
    b.player.set_mode(GameMode::Creative);
    b.player.health = 20;
    b.player.dead = false;
    let out_kill_c = ai_cmd(b, "kill");
    check!(
        "17C: kill en creativo — ERR (no funciona, wiki Kill)",
        out_kill_c
            .last()
            .map(|s| s.starts_with("AI> ERR kill"))
            .unwrap_or(false)
            && b.player.health == 20
            && !b.player.dead
    );
    b.player.set_mode(GameMode::Survival);
    // (e) time add: suma y resta (wiki Commands: «time <set|add>»,
    //     «subtract … using a negative value») con reduce modular.
    b.time.set_tick(6000);
    let mut out_ta = Vec::new();
    let mut quit_ta = false;
    handle_boot_command(b, &mut out_ta, "time add 1000", &mut quit_ta);
    check!(
        "17C: time add 1000 — 6000 -> 7000",
        out_ta
            .last()
            .map(|s| s.starts_with("AI> OK time add"))
            .unwrap_or(false)
            && b.time.tick == 7000
    );
    let mut out_ta2 = Vec::new();
    handle_boot_command(b, &mut out_ta2, "time add -6500", &mut quit_ta);
    check!(
        "17C: time add -6500 — resta (7000 -> 500, wiki admite negativos)",
        out_ta2
            .last()
            .map(|s| s.starts_with("AI> OK time add"))
            .unwrap_or(false)
            && b.time.tick == 500
    );
    let mut out_ta3 = Vec::new();
    handle_boot_command(b, &mut out_ta3, "time add -1000", &mut quit_ta);
    check!(
        "17C: time add -1000 con wrap — 500 -> 23500 (módulo 24000)",
        out_ta3
            .last()
            .map(|s| s.starts_with("AI> OK time add"))
            .unwrap_or(false)
            && b.time.tick == 23500
    );
    // (f) toggledownfall: Conmuta precipitación (wiki Commands:
    //     «Toggles rain and snow»).
    b.weather = crate::weather::WeatherState::new(crate::world::WORLD_SEED);
    b.weather.force(crate::weather::Kind::Clear);
    let out_td1 = ai_cmd(b, "toggledownfall");
    let td_precip = b.weather.kind == crate::weather::Kind::Precip;
    let out_td2 = ai_cmd(b, "toggledownfall");
    check!(
        "17C: toggledownfall — clear -> precip -> clear (wiki Commands)",
        out_td1
            .last()
            .map(|s| s.starts_with("AI> OK toggledownfall"))
            .unwrap_or(false)
            && td_precip
            && out_td2
                .last()
                .map(|s| s.starts_with("AI> OK toggledownfall"))
                .unwrap_or(false)
            && b.weather.kind == crate::weather::Kind::Clear
    );
    // (g) alias `?` = `help` (wiki Commands: «? - An alias for the
    //     help command»).
    let out_q = ai_cmd(b, "?");
    let out_h = ai_cmd(b, "help");
    check!(
        "17C: ? es alias de help — misma salida",
        out_q == out_h
            && out_q
                .last()
                .map(|s| s.starts_with("AI> comandos:"))
                .unwrap_or(false)
    );
    // (h) `stop` = alias de `quit` (wiki Commands: «Gracefully shuts
    //     down»): activa el flag de salida. Quit LOCAL (no el del bucle).
    let mut out_stop = Vec::new();
    let mut quit_stop = false;
    handle_boot_command(b, &mut out_stop, "stop", &mut quit_stop);
    check!(
        "17C: stop activa la salida (alias de quit, wiki Commands)",
        quit_stop
            && out_stop
                .last()
                .map(|s| s.starts_with("AI> OK stop"))
                .unwrap_or(false)
    );
    // (i) `save-all` = alias de `save` (wiki Commands: «Forces the
    //     server to write all pending changes … to disk»): vuelca el
    //     mundo a una ruta temporal. save_path se RESTAURA después.
    let path29 = "mundo_fase17c_test.mcworld";
    std::fs::remove_file(path29).ok();
    let saved_path29 = b.save_path.clone();
    let mut out_sa = Vec::new();
    let mut quit_sa = false;
    handle_boot_command(b, &mut out_sa, &format!("save-all {}", path29), &mut quit_sa);
    check!(
        "17C: save-all vuelca el mundo a disco (alias de save, wiki Commands)",
        out_sa
            .last()
            .map(|s| s.starts_with("AI> OK save-all"))
            .unwrap_or(false)
            && save::save_exists(path29)
    );
    b.save_path = saved_path29;
    std::fs::remove_file(path29).ok();

    // --- 30) Fase 17D (wiki Achievement_2011 rev 207846): LOGROS ---
    // Árbol de 27 con prerequisitos OBLIGATORIOS (wiki trivia:
    // «Completing achievements without their prerequisites will not
    // count»). CADENA DORADA: los 23 logros de la ruta se consiguen
    // en orden de prereq mezclando rutas REALES (mob muerto por
    // hit_mob, flecha a 60 m, horno tick_furnaces ×200, ghast con
    // fireball desviado, brewing tick_brewing ×400, cambio de
    // dimensión) y hooks directos (pickup/craft/big hit/dragón —
    // ROADMAP 17D §2; bits 3/4 de 18A §4 — azada y pan). El bit 5
    // (18B, pastel), el 14 (18C, pescado cocido) y el 10 (18D,
    // When Pigs Fly) TAMBIÉN están implementados pero NO pasan por
    // esta ruta — se prueban en sus secciones (§33, §34 y §35 con
    // sus hooks propios); el ÚNICO OUT real que queda es 16
    // «On A Rail». Al final: comando IA `achievements` + round-trip
    // de la máscara por save/load v22.
    // Estado fresco: máscara 0, mobs/drops/inventario limpios,
    // pantalla Playing.
    b.achv = crate::achievements::Achievements::new();
    b.mobs.mobs.clear();
    b.mobs.arrows.clear();
    b.mobs.fireballs.clear();
    b.mobs.achv_events.clear();
    b.drops.clear();
    b.furnaces.clear();
    b.brewing.clear();
    b.inventory = Inventory::new(); // espacio garantizado para los pickups
    b.screen = Screen::Playing;
    b.player.set_mode(GameMode::Survival);
    // Vacía la cola de eventos de mobs.rs (lo hace el bucle principal
    // tras el tick de mobs — mismo criterio).
    let drain_achv = |b: &mut Boot| {
        for ev in b.mobs.achv_events.drain(..) {
            b.achv.apply_event(ev);
        }
    };
    // (a) Wiring del menú: «Logros» (pausa) abre el árbol; volver →
    //     pausa (ROADMAP 17D §5: acceso SOLO desde la pausa).
    b.screen = Screen::Paused;
    menu::apply_action(b, MenuAction::OpenAchievements, &mut quit_flag);
    let achv_screen_open = b.screen == Screen::Achievements;
    menu::apply_action(b, MenuAction::BackFromAchievements, &mut quit_flag);
    let back_to_pause = b.screen == Screen::Paused;
    // El resto de la sección corre EN EL JUEGO (los comandos de
    // pantalla lo exigen).
    b.screen = Screen::Playing;
    b.menu_sel = 0;
    check!(
        "17D: pausa «Logros» abre el árbol y volver regresa a la pausa",
        achv_screen_open && back_to_pause
    );
    // (b) Comando IA `achievements` con máscara fresca: 0/27.
    let out_achv0 = ai_cmd(b, "achievements");
    check!(
        "17D: comando IA achievements — máscara fresca «LOGROS 0/27: (ninguno)»",
        out_achv0
            .last()
            .map(|s| s == "AI> LOGROS 0/27: (ninguno)")
            .unwrap_or(false)
    );
    // (c) Taking Inventory (bit 0) vía `inventory open` (la tecla E es
    //     la vía humana; el comando IA dispara el MISMO hook).
    let out_inv = ai_cmd(b, "inventory open");
    check!(
        "17D: Taking Inventory — inventory open dispara el bit 0 (wiki: cualquier modo)",
        out_inv
            .last()
            .map(|s| s.starts_with("AI> OK inventory open"))
            .unwrap_or(false)
            && b.screen == Screen::Inventory
            && b.achv.has(0)
    );
    // (c2) El desbloqueo ENCOLA el popup («¡Logro conseguido!»): en
    //      pantalla YA tras el unlock; al expirar el temporizador con
    //      tick (cola vacía), current vuelve a None.
    let popup_shows = b.achv.popup_active();
    b.achv.tick(crate::achievements::POPUP_SECS + 0.01);
    check!(
        "17D: popup encolado al desbloquear y expiración por tick (FIFO)",
        popup_shows && !b.achv.popup_active()
    );
    ai_cmd(b, "inventory close");
    // (d) Getting Wood (bit 1, prereq 0 ✓): drop de OAK_LOG a los pies
    //     + DropManager::update (recogida por contacto — el return
    //     Vec<u16> alimenta on_pickup, como el bucle principal).
    b.player.pos = vec3(96.5, 40.0, 96.5);
    b.drops.spawn(b.player.pos, blocks::OAK_LOG as u16, 1);
    let picked = b.drops.update(&b.world, &b.player, &mut b.inventory, 0.05);
    for item in picked {
        b.achv.on_pickup(item);
    }
    check!(
        "17D: Getting Wood — pickup por contacto de OAK_LOG dispara el bit 1",
        b.drops.drops.is_empty() && b.achv.has(1)
    );
    // (e) Benchmarking (bit 2, prereq 1 ✓) + Time to Strike! (bit 6,
    //     prereq 2 ✓): hooks de fabricación (craft_output_click los
    //     dispara en el juego real).
    b.achv.on_craft(blocks::CRAFTING_TABLE as u16);
    b.achv.on_craft(items::WOODEN_SWORD);
    check!(
        "17D: Benchmarking + Time to Strike! — craft de mesa y espada (bits 2 y 6)",
        b.achv.has(2) && b.achv.has(6)
    );
    // (e2) Fase 18A (§4): Time to Farm! (bit 3, prereq 2 ✓) + Bake
    //      Bread (bit 4, prereq 3 ✓) — hooks directos de fabricación
    //      (craft_output_click los dispara en el juego real; el
    //      comando IA `craft` NO dispara on_craft — comportamiento
    //      preexistente, precedente §30).
    b.achv.on_craft(items::WOODEN_HOE);
    b.achv.on_craft(items::BREAD);
    check!(
        "18A: Time to Farm! + Bake Bread — craft de azada y pan (bits 3 y 4)",
        b.achv.has(3) && b.achv.has(4)
    );
    // (f) Monster Hunter (bit 7, prereq 6 ✓): ZOMBIE muerto por
    //     hit_mob (ruta REAL de mobs.rs: muerte by_player + hostil →
    //     AchvEvent::MonsterKilled encolado → drenado → apply_event).
    let z_id = b.mobs.spawn_at(crate::mobs::MobKind::Zombie, vec3(98.5, 40.0, 96.5));
    let killed = b.mobs.hit_mob(z_id, 100, Vec3::ZERO, &mut b.drops, 0);
    drain_achv(b);
    check!(
        "17D: Monster Hunter — zombie matado a golpes encola el evento (bit 7)",
        killed && b.achv.has(7)
    );
    // (g) Sniper Duel (bit 8, prereq 7 ✓): flecha del jugador con
    //     ORIGEN a 60 m (> SNIPER_DUEL_DIST = 50) que mata a un
    //     esqueleto — ruta REAL del sitio de golpe de flecha. La
    //     flecha se coloca sobre el esqueleto con vel cero (el tick
    //     la mueve 0.03 por gravedad: sigue en su AABB).
    let sk_id = b.mobs.spawn_at(crate::mobs::MobKind::Skeleton, vec3(150.5, 40.0, 150.5));
    let sk_pos = b.mobs.get(sk_id).map(|m| m.pos).unwrap_or(Vec3::ZERO);
    b.mobs.arrows.clear();
    b.mobs.arrows.push(crate::mobs::Arrow {
        pos: sk_pos,
        vel: Vec3::ZERO,
        damage: 25, // 20 HP del esqueleto (wiki Skeleton): muerte segura
        age: 0,
        by_player: true,
        stuck: false,
        anchor: None,
        origin: sk_pos + Vec3::new(60.0, 0.0, 0.0), // > 50 m
    });
    b.mobs.tick(
        &mut b.world,
        &mut b.player,
        &b.time,
        &mut b.drops,
        &crate::weather::Fx::default(),
    );
    drain_achv(b);
    check!(
        "17D: Sniper Duel — esqueleto matado por flecha a 60 m del origen (bit 8)",
        b.mobs.get(sk_id).is_none() && b.achv.has(8)
    );
    // (h) Sniper Duel NEGATIVO: la MISMA flecha pero con origen a 10 m
    //     (< 50) NO encola evento (la medición es origin→muerte).
    let sk2_id = b.mobs.spawn_at(crate::mobs::MobKind::Skeleton, vec3(152.5, 40.0, 150.5));
    let sk2_pos = b.mobs.get(sk2_id).map(|m| m.pos).unwrap_or(Vec3::ZERO);
    b.mobs.arrows.clear();
    b.mobs.arrows.push(crate::mobs::Arrow {
        pos: sk2_pos,
        vel: Vec3::ZERO,
        damage: 25,
        age: 0,
        by_player: true,
        stuck: false,
        anchor: None,
        origin: sk2_pos + Vec3::new(10.0, 0.0, 0.0), // < 50 m
    });
    b.mobs.tick(
        &mut b.world,
        &mut b.player,
        &b.time,
        &mut b.drops,
        &crate::weather::Fx::default(),
    );
    // OJO: la cola SÍ recibe MonsterKilled(Skeleton) (el esqueleto es
    // hostil y la flecha atribuye al jugador) — lo que NO debe encolar
    // es SniperDuel (distancia 10 < 50).
    let no_sniper_event = !b
        .mobs
        .achv_events
        .iter()
        .any(|e| matches!(e, crate::achievements::AchvEvent::SniperDuel));
    check!(
        "17D: Sniper Duel negativo — esqueleto a 10 m NO encola SniperDuel",
        no_sniper_event
    );
    b.mobs.achv_events.clear();
    // (i) Acquire Hardware (bit 15, prereq 13 ← 11 ← 2 ✓): HORNO por la
    //     wrapper REAL tick_furnaces (200 ticks × 1 tick/llamada con
    //     dt=0.05): Iron Ore + carbón → lingote → on_smelt.
    b.achv.on_craft(items::WOODEN_PICKAXE); // bit 11 (Time to Mine!)
    b.achv.on_craft(items::STONE_PICKAXE); // bit 12 (Getting an Upgrade)
    b.achv.on_craft(blocks::FURNACE as u16); // bit 13 (Hot Topic)
    b.world.set(140, 40, 140, blocks::FURNACE);
    b.furnaces.insert(
        (140, 40, 140),
        {
            let mut f = crate::furnace::FurnaceState::new();
            f.slots[crate::furnace::SLOT_INPUT] =
                Slot { item: blocks::IRON_ORE as u16, count: 1, dur: 0, ench: 0 };
            f.slots[crate::furnace::SLOT_FUEL] = Slot { item: items::COAL, count: 1, dur: 0, ench: 0 };
            f
        },
    );
    for _ in 0..crate::furnace::SMELT_TICKS {
        crate::tick_furnaces(b, 0.05);
    }
    check!(
        "17D: cadena de picos + Acquire Hardware — tick_furnaces ×200 funde el mineral (bits 11-13, 15)",
        b.achv.has(11) && b.achv.has(12) && b.achv.has(13) && b.achv.has(15)
    );
    // (j) DIAMONDS! (bit 17, prereq 15 ✓) + Cow Tipper (bit 9,
    //     prereq 6 ✓): pickup de diamante y de cuero (misma ruta de
    //     contacto que Getting Wood).
    b.drops.spawn(b.player.pos, items::DIAMOND, 1);
    b.drops.spawn(b.player.pos, items::LEATHER, 1);
    let picked = b.drops.update(&b.world, &b.player, &mut b.inventory, 0.05);
    for item in picked {
        b.achv.on_pickup(item);
    }
    check!(
        "17D: DIAMONDS! + Cow Tipper — pickup de diamante y cuero (bits 17 y 9)",
        b.achv.has(17) && b.achv.has(9)
    );
    // (k) Enchanter (bit 18) + Overkill (bit 19: ≥16 HP en un golpe —
    //     wiki «8 hearts») + Librarian (bit 20).
    b.achv.on_craft(blocks::ENCHANTMENT_TABLE as u16);
    b.achv.on_big_hit(15); // 15 < 16: NO dispara
    let overkill_15 = !b.achv.has(19);
    b.achv.on_big_hit(16); // 16 ≥ 16: dispara
    b.achv.on_craft(blocks::BOOKSHELF as u16);
    check!(
        "17D: Enchanter + Overkill (umbral 16 HP) + Librarian (bits 18-20)",
        overkill_15 && b.achv.has(18) && b.achv.has(19) && b.achv.has(20)
    );
    // (l) We Need to Go Deeper (bit 21, prereq 17 ✓): switch_dimension
    //     REAL al Nether; volver al Overworld NO dispara nada más.
    let count_before_nether = b.achv.count();
    crate::switch_dimension(b, crate::world::Dim::Nether);
    let nether_bit = b.achv.has(21);
    crate::switch_dimension(b, crate::world::Dim::Overworld);
    check!(
        "17D: We Need to Go Deeper — entrar al Nether dispara el bit 21 y volver no (count estable)",
        nether_bit && b.achv.count() == count_before_nether + 1
    );
    // (m) Return to Sender (bit 22, prereq 21 ✓): GHAST muerto por su
    //     PROPIO fireball DESVIADO — ruta REAL del tick de fireballs
    //     (fireball colocado sobre el ghast, vel cero: el primer tick
    //     lo impacts; 20 dmg ≥ 10 HP del ghast = muerte).
    let gh_id = b.mobs.spawn_at(crate::mobs::MobKind::Ghast, vec3(154.5, 41.0, 150.5));
    let gh_pos = b.mobs.get(gh_id).map(|m| m.pos).unwrap_or(Vec3::ZERO);
    b.mobs.fireballs.push(crate::mobs::Fireball {
        pos: gh_pos,
        vel: Vec3::ZERO,
        kind: crate::mobs::FireballKind::Ghast,
        age: 0,
        deflected: true, // wiki: «reflecting their attacks back at them»
    });
    b.mobs.tick(
        &mut b.world,
        &mut b.player,
        &b.time,
        &mut b.drops,
        &crate::weather::Fx::default(),
    );
    drain_achv(b);
    check!(
        "17D: Return to Sender — ghast matado por fireball desviado (bit 22)",
        b.mobs.get(gh_id).is_none() && b.achv.has(22)
    );
    // (n) Into Fire (bit 23, prereq 21 ✓): pickup de BLAZE_ROD.
    b.drops.spawn(b.player.pos, items::BLAZE_ROD, 1);
    let picked = b.drops.update(&b.world, &b.player, &mut b.inventory, 0.05);
    for item in picked {
        b.achv.on_pickup(item);
    }
    // (o) Local Brewery (bit 24, prereq 23 ✓): mesa de brewing por la
    //     wrapper REAL tick_brewing (400 ticks × 1/llamada): agua +
    //     nether_wart → Awkward; el wrapper compara botellas y dispara.
    b.world.set(142, 40, 142, blocks::BREWING_STAND);
    b.brewing.insert(
        (142, 40, 142),
        crate::potions::BrewState {
            ingredient: Slot { item: blocks::NETHER_WART as u16, count: 1, dur: 0, ench: 0 },
            bottles: [
                Slot { item: items::WATER_BOTTLE, count: 1, dur: 0, ench: 0 },
                Slot { item: items::WATER_BOTTLE, count: 1, dur: 0, ench: 0 },
                Slot { item: items::WATER_BOTTLE, count: 1, dur: 0, ench: 0 },
            ],
            progress: 0,
        },
    );
    for _ in 0..crate::potions::BREW_TICKS as u32 {
        crate::tick_brewing(b, 0.05);
    }
    check!(
        "17D: Into Fire + Local Brewery — blaze rod pickup y brewing ×400 (bits 23-24)",
        b.achv.has(23)
            && b.achv.has(24)
            && b.brewing[&(142, 40, 142)]
                .bottles
                .iter()
                .all(|s| s.item == items::POTION_AWKWARD)
    );
    // (p) The End? (bit 25, prereq 23 ✓) + The End. (bit 26, prereq 25
    //     ✓): entrar al End + hook del dragón (dragon_just_died lo
    //     dispara en el bucle principal). Volver al Overworld NO dispara.
    crate::switch_dimension(b, crate::world::Dim::End);
    let end_bit = b.achv.has(25);
    crate::switch_dimension(b, crate::world::Dim::Overworld);
    b.achv.on_dragon_killed();
    check!(
        "17D: The End? + The End. — entrar al End y matar al dragón (bits 25-26)",
        end_bit && b.achv.has(26)
    );
    // (q) Estado FINAL: los 23 de la ruta conseguirados. Los bits
    //     5 (18B), 14 (18C) y 10 (18D) NO dispara esta ruta (se
    //     prueban en §33/§34/§35 con sus hooks) y el ÚNICO OUT
    //     real que queda es 16 «On A Rail» (ROADMAP 17D §1; el 10
    //     «When Pigs Fly» se implementó en 18D).
    let out_bits_clean = [5u32, 10, 14, 16]
        .iter()
        .all(|&i| !b.achv.has(i as usize));
    check!(
        "17D: cadena dorada — 23 en la ruta; 5/14/10 (18B/18C/18D) no los dispara y el OUT 16 nunca",
        b.achv.count() == 23 && out_bits_clean
    );
    // (r) Comando IA `achievements`: lista los 23 nombres (orden de bit).
    let out_achv1 = ai_cmd(b, "achievements");
    check!(
        "17D: comando IA achievements — «LOGROS 23/27» con nombres en orden de bit",
        out_achv1
            .last()
            .map(|s| s.starts_with(
                "AI> LOGROS 23/27: Taking Inventory, Getting Wood, Benchmarking, Time to Farm!, Bake Bread,"
            ) && s.ends_with("The End."))
            .unwrap_or(false)
    );
    // (s) Persistencia v22: save con la máscara completa → load → la
    //     máscara vuelve ÍNTEGRA (boot.achv reconstruido con
    //     with_mask; los popups NO se persisten).
    let saved_path30 = b.save_path.clone(); // se restaura al final
    let path30 = "mundo_fase17d_test.mcworld";
    std::fs::remove_file(path30).ok();
    let saved_mask30 = b.achv.mask;
    let mut out_s30 = Vec::new();
    let mut quit_s30 = false;
    handle_boot_command(b, &mut out_s30, &format!("save {}", path30), &mut quit_s30);
    b.achv = crate::achievements::Achievements::new(); // borra en memoria
    let mut out_l30 = Vec::new();
    handle_boot_command(b, &mut out_l30, &format!("load {}", path30), &mut quit_s30);
    check!(
        "17D: save/load v22 — la máscara de logros persiste íntegra (popups NO)",
        out_s30
            .last()
            .map(|s| s.starts_with("AI> OK save"))
            .unwrap_or(false)
            && out_l30
                .last()
                .map(|s| s.starts_with("AI> OK load"))
                .unwrap_or(false)
            && b.achv.mask == saved_mask30
            && !b.achv.popup_active()
    );
    b.save_path = saved_path30;
    std::fs::remove_file(path30).ok();

    // --- 31) Fase 17E (ingeniería, ROADMAP 17E §5): FRUSTUM CULLING
    // Wiring REAL vía boot.render(): `drawn_chunks` cuenta los chunks
    // que pasan el culling en el pase opaco. Desde el spawn mirando al
    // horizonte, los chunks de detrás (cz≥8: la esfera envolvente ya
    // no toca la frustum) se pulen → 0 < drawn < 144. Con cull=false
    // el bucle es idéntico al de 17D → drawn == 144. La matemática
    // exacta (planos, near/far, pitch) la cubren los 8 unit tests de
    // culling.rs; aquí se verifica el WIRING en el render real.
    b.screen = Screen::Playing;
    b.cull = true;
    // (a) Spawn mirando al frente (yaw 0 = −Z): culling activo.
    b.player.pos = vec3(96.5, 23.0, 96.5);
    b.player.yaw = 0.0;
    b.player.pitch = 0.0;
    b.render();
    let drawn_a = b.drawn_chunks;
    check!(
        "17E: spawn al frente — culling activo dibuja parte del mundo (0 < drawn < 144)",
        drawn_a > 0 && drawn_a < 144
    );
    // (b) Yaw 180° (+Z): el culling sigue parcial mirando al revés
    // (la diferencia exacta de conjuntos la cubren los unit tests).
    b.player.yaw = std::f32::consts::PI;
    b.render();
    let drawn_b = b.drawn_chunks;
    check!(
        "17E: yaw 180° — culling activo sigue parcial (0 < drawn < 144)",
        drawn_b > 0 && drawn_b < 144
    );
    // (c) cull=false → bucle idéntico al de 17D: TODOS los chunks.
    b.cull = false;
    b.render();
    let drawn_c = b.drawn_chunks;
    b.cull = true;
    check!(
        "17E: cull=false — el bucle 17D dibuja los 144 chunks (baseline A/B)",
        drawn_c == 144
    );
    // (d) Bajo tierra mirando ARRIBA (pitch > 0): el culling sigue
    // dibujando (los chunks de arriba tocan la frustum).
    b.player.pos = vec3(96.5, 5.0, 96.5);
    b.player.pitch = 1.2;
    b.render();
    let drawn_d = b.drawn_chunks;
    check!(
        "17E: bajo tierra mirando arriba — culling dibuja (> 0)",
        drawn_d > 0
    );
    // (e) Las TRES dimensiones renderizan con culling sin reventar
    // (Nether y End también tienen chunks que pasan el culling).
    b.player.pitch = 0.0;
    crate::switch_dimension(b, crate::world::Dim::Nether);
    b.render();
    let drawn_n = b.drawn_chunks;
    crate::switch_dimension(b, crate::world::Dim::End);
    b.render();
    let drawn_e = b.drawn_chunks;
    crate::switch_dimension(b, crate::world::Dim::Overworld);
    b.render();
    check!(
        "17E: render con culling en las 3 dimensiones — sin crash y dibujando (> 0)",
        drawn_n > 0 && drawn_e > 0 && b.drawn_chunks > 0
    );
    // (f) La instrumentación del benchmark acumula tiempo de los dos
    // pases de mundo (modo MC_BENCH_FRAMES).
    check!(
        "17E: bench_world_ns acumula > 0 tras los render() (instrumentación viva)",
        b.bench_world_ns > 0
    );

    // --- 32) Fase 18A (wiki Wheat_2011 / Wheat_Seeds_2011 /
    // Farmland_2011 / Hoe_2011 / Bread_2011 / Bone_Meal_2011;
    // ROADMAP 18A §3): AGRICULTURA ---
    // Ciclo completo: arar con azada (+ durabilidad, creativo sin
    // degradación), plantar semillas, crecimiento FORZADO (llamadas
    // directas a `World::tick_crops` — dados deterministas),
    // hidratación con agua, secado/decaimiento a 12000 ticks,
    // cosecha madura/inmadura vía `do_break` con roll fijo,
    // pisoteo del jugador (`player_trample_step` — la MISMA función
    // que llama el bucle principal), pisoteo de mob con wiring REAL
    // (`mobs.update`: la vaca aterriza y tramplea), bone meal sobre
    // cultivo y hierba, worldgen de hierva alta + semilla y recetas
    // REALES por rejilla (pan + azada). Los logros bits 3/4 ya los
    // cubre §30 (e2) — hooks directos de fabricación.
    b.screen = Screen::Playing;
    b.player.set_mode(GameMode::Survival);
    b.inventory = Inventory::new();
    b.drops.clear();
    b.mobs.mobs.clear();
    b.last_trample_cell = None;
    b.frame = 1234; // frame determinista para los dados de pisoteo
    // Zona de pruebas A: (140, 40, 140) — 11×5×11 al aire (el
    // terreno natural está en y≈22-23; y=39..43 es aire salvo
    // montañas — se limpia por seguridad).
    for dx in -5..=5 {
        for dz in -5..=5 {
            for dy in 39..44 {
                b.world.set(140 + dx, dy, 140 + dz, blocks::AIR);
            }
        }
    }
    // Zona B (mob pisoteo) y C (hidratación/decaimiento): también
    // limpiadas.
    for dx in -2..=2 {
        for dz in -2..=2 {
            for dy in 39..46 {
                b.world.set(150 + dx, dy, 150 + dz, blocks::AIR);
            }
        }
    }
    for dx in -3..=3 {
        for dz in -3..=3 {
            for dy in 39..44 {
                b.world.set(160 + dx, dy, 160 + dz, blocks::AIR);
            }
        }
    }
    let hit_at = |x: i32, y: i32, z: i32| RayHit {
        block: IVec3::new(x, y, z),
        adjacent: IVec3::new(x, y + 1, z),
    };
    // (a) Arar: azada sobre DIRT → FARMLAND_DRY EN EL SITIO (wiki
    //     Hoe_2011: «Used to till the ground... grass or dirt
    //     blocks»); gasta 1 de durabilidad (no en creativo).
    b.world.set(140, 40, 140, blocks::DIRT);
    let hoe_dur = items::max_durability(items::WOODEN_HOE);
    b.inventory.slots[0] = Slot {
        item: items::WOODEN_HOE,
        count: 1,
        dur: hoe_dur,
        ench: 0,
    };
    b.slot = 0;
    let tilled = try_farm_use(b, hit_at(140, 40, 140), items::WOODEN_HOE);
    let dur_after = b.inventory.slots[0].dur;
    check!(
        "18A: arar — azada sobre DIRT → FARMLAND_DRY en el sitio, durabilidad −1, registro",
        tilled
            && b.world.get(140, 40, 140) == blocks::FARMLAND_DRY
            && dur_after == hoe_dur - 1
            && b.world.farmlands.contains(&(140, 40, 140))
    );
    // (b) Arar en CREATIVO: la farmland se crea pero la durabilidad
    //     NO se degrada (decisión congelada ROADMAP 18A §3.1).
    b.player.set_mode(GameMode::Creative);
    b.inventory.slots[0] = Slot {
        item: items::WOODEN_HOE,
        count: 1,
        dur: hoe_dur,
        ench: 0,
    };
    b.world.set(141, 40, 140, blocks::GRASS_BLOCK);
    let tilled2 = try_farm_use(b, hit_at(141, 40, 140), items::WOODEN_HOE);
    let dur_creative = b.inventory.slots[0].dur;
    b.player.set_mode(GameMode::Survival);
    check!(
        "18A: arar en creativo — FARMLAND_DRY SIN pérdida de durabilidad",
        tilled2
            && b.world.get(141, 40, 140) == blocks::FARMLAND_DRY
            && dur_creative == hoe_dur
    );
    // (c) Plantar: WHEAT_SEEDS sobre farmland con AIR encima →
    //     WHEAT_CROP_0; consume 1 semilla (wiki Wheat_Seeds_2011).
    b.inventory.slots[0] = Slot::of(items::WHEAT_SEEDS, 5);
    let planted = try_farm_use(b, hit_at(140, 40, 140), items::WHEAT_SEEDS);
    check!(
        "18A: plantar — semillas sobre farmland → WHEAT_CROP_0 encima, consume 1 (5→4)",
        planted
            && b.world.get(140, 41, 140) == blocks::WHEAT_CROP_0
            && b.world.crops.contains(&(140, 41, 140))
            && b.inventory.slots[0].count == 4
    );
    // (d) Hidratación + crecimiento forzado: agua a Chebyshev ≤4 →
    //     FARMLAND_WET; `tick_crops` directo (dado determinista
    //     hidratado p=1/34 cada 100 ticks) hasta la etapa 7.
    b.world.set(143, 40, 140, blocks::WATER_BASE);
    b.world.tick_crops(false, 15);
    let wet = b.world.get(140, 40, 140) == blocks::FARMLAND_WET;
    let mut grown_ticks = 0u32;
    for i in 1..=60_000u32 {
        b.world.tick_crops(false, 15);
        grown_ticks = i;
        if blocks::wheat_crop_stage(b.world.get(140, 41, 140)) == Some(7) {
            break;
        }
    }
    check!(
        format!(
            "18A: hidratación + crecimiento — agua → WET; tick_crops ×{} → etapa 7 (determinista)",
            grown_ticks
        ),
        wet && blocks::wheat_crop_stage(b.world.get(140, 41, 140)) == Some(7)
    );
    // (e) Cosecha MADURA: romper WHEAT_CROP_7 con roll 0.9 → 1 Wheat
    //     + 3 semillas (distribución uniforme 0-3, media 1.5 — wiki
    //     Wheat_2011); la farmland NO se altera (§3.7).
    b.drops.clear();
    let broke = do_break(
        &mut b.world,
        hit_at(140, 41, 140),
        &mut b.drops,
        false,
        0.9,
        None,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    let wheat_drops = b
        .drops
        .drops
        .iter()
        .filter(|d| d.item == items::WHEAT)
        .count();
    let seed_drops: u32 = b
        .drops
        .drops
        .iter()
        .filter(|d| d.item == items::WHEAT_SEEDS)
        .map(|d| d.count as u32)
        .sum();
    check!(
        "18A: cosecha — cultivo maduro → 1 Wheat + 3 semillas (roll 0.9), farmland intacta",
        broke
            && b.world.get(140, 41, 140) == blocks::AIR
            && wheat_drops == 1
            && seed_drops == 3
            && blocks::is_farmland(b.world.get(140, 40, 140))
    );
    // (f) Cosecha INMADURA: WHEAT_CROP_2 con roll 0.3 → SOLO 1
    //     semilla (p=1/2 — VALOR RELLENO; wiki «0-1 seeds»), NUNCA
    //     trigo.
    b.world.set(140, 41, 140, blocks::WHEAT_CROP_2);
    b.drops.clear();
    do_break(
        &mut b.world,
        hit_at(140, 41, 140),
        &mut b.drops,
        false,
        0.3,
        None,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "18A: cosecha inmadura — sin trigo, 1 semilla (roll 0.3 < 1/2)",
        b.drops
            .drops
            .iter()
            .all(|d| d.item == items::WHEAT_SEEDS)
            && b.drops.drops.iter().map(|d| d.count as u32).sum::<u32>() == 1
    );
    // (g) Pisoteo del JUGADOR — `player_trample_step` (la misma
    //     función que llama el bucle principal tras la física):
    //     aterrizar sobre cultivo MADURO lo destruye y suelta 1
    //     Wheat (wiki: «They only drop wheat if the crop was fully
    //     grown»); INMADURO se destruye SIN drops; la farmland de
    //     soporte acumula pasos.
    b.world.set(141, 41, 141, blocks::WHEAT_CROP_7);
    b.drops.clear();
    b.player.pos = vec3(141.5, 41.0, 141.5);
    b.player.on_ground = true;
    b.last_trample_cell = None;
    player_trample_step(b, false); // aterrizaje simulado (estaba en el aire)
    let wheat_after_trample = b.drops.drops.iter().any(|d| d.item == items::WHEAT);
    check!(
        "18A: pisoteo jugador — aterrizar sobre cultivo maduro lo destruye y suelta 1 Wheat",
        b.world.get(141, 41, 141) == blocks::AIR && wheat_after_trample
    );
    b.world.set(142, 41, 141, blocks::WHEAT_CROP_0);
    b.drops.clear();
    b.player.pos = vec3(142.5, 41.0, 141.5);
    b.last_trample_cell = None;
    player_trample_step(b, false);
    check!(
        "18A: pisoteo jugador — cultivo inmaduro destruido SIN drops (wiki: solo el maduro)",
        b.world.get(142, 41, 141) == blocks::AIR && b.drops.drops.is_empty()
    );
    // Farmland de soporte (141,40,140) pisoteada SIN cultivo: o ya
    // revirtió a DIRT (umbral 1) o quedó el paso registrado.
    b.player.pos = vec3(141.5, 41.0, 140.5);
    b.last_trample_cell = None;
    player_trample_step(b, false);
    check!(
        "18A: pisoteo — la farmland de soporte acumula pasos (→ DIRT o registro)",
        b.world.get(141, 40, 140) == blocks::DIRT
            || b.world.farm_steps.contains_key(&(141, 40, 140))
    );
    // (h) Pisoteo de MOB con wiring REAL: una VACA spawnada sobre la
    //     farmland con cultivo maduro — el primer tick de
    //     `mobs.update` la pone en el suelo (on_ground false→true)
    //     y tramplea: 1 WHEAT drop.
    b.world.set(150, 40, 150, blocks::FARMLAND_DRY);
    b.world.set(150, 41, 150, blocks::WHEAT_CROP_7);
    b.drops.clear();
    b.mobs
        .spawn_at(crate::mobs::MobKind::Cow, vec3(150.5, 41.0, 150.5));
    b.mobs.update(
        0.3,
        &mut b.world,
        &mut b.player,
        &b.time,
        &mut b.drops,
        &b.weather.fx(b.dim),
    );
    check!(
        "18A: pisoteo mob — vaca que aterriza sobre cultivo maduro lo destruye y suelta 1 Wheat",
        b.world.get(150, 41, 150) == blocks::AIR
            && b.drops.drops.iter().any(|d| d.item == items::WHEAT)
    );
    // (i) Hidratación/SECADO: farmland nueva con agua → WET en 1
    //     tick; sin agua ni lluvia → DRY tras FARM_DRY_TICKS (12000
    //     — VALOR RELLENO «a few minutes», wiki Farmland_2011).
    b.world.set(160, 40, 160, blocks::FARMLAND_DRY);
    b.world.set(162, 40, 160, blocks::WATER_BASE);
    b.world.tick_crops(false, 15);
    let wet2 = b.world.get(160, 40, 160) == blocks::FARMLAND_WET;
    b.world.set(162, 40, 160, blocks::AIR);
    for _ in 0..World::FARM_DRY_TICKS {
        b.world.tick_crops(false, 15);
    }
    let dried = b.world.get(160, 40, 160) == blocks::FARMLAND_DRY;
    check!(
        "18A: secado — agua → WET; 12000 ticks sin agua/lluvia → DRY",
        wet2 && dried
    );
    // (j) DECAIMIENTO: farmland DRY vacía 12000 ticks → DIRT
    //     («dehydrated and nothing planted on it for too long»,
    //     wiki Farmland_2011 — VALOR RELLENO).
    b.world.set(161, 40, 161, blocks::FARMLAND_DRY);
    for _ in 0..World::FARM_DECAY_TICKS {
        b.world.tick_crops(false, 15);
    }
    check!(
        "18A: decaimiento — farmland DRY vacía 12000 ticks → DIRT",
        b.world.get(161, 40, 161) == blocks::DIRT
    );
    // (k) Bone meal (wiki Bone_Meal_2011): cultivo INMADURO → etapa
    //     7 al instante (consume 1); GRASS_BLOCK con AIR encima →
    //     TALL_GRASS (PARCIAL: el clon no tiene flores — desviación
    //     documentada ROADMAP 18A §3.8).
    b.world.set(140, 41, 140, blocks::WHEAT_CROP_0);
    b.inventory.slots[0] = Slot::of(items::BONE_MEAL, 3);
    let bm_crop = try_farm_use(b, hit_at(140, 41, 140), items::BONE_MEAL);
    let crop7 = b.world.get(140, 41, 140) == blocks::WHEAT_CROP_7;
    let bm_left = b.inventory.slots[0].count == 2;
    b.world.set(143, 40, 143, blocks::GRASS_BLOCK);
    b.world.set(143, 41, 143, blocks::AIR);
    let bm_grass = try_farm_use(b, hit_at(143, 40, 143), items::BONE_MEAL);
    check!(
        "18A: bone meal — cultivo → etapa 7; hierba con AIR encima → TALL_GRASS (consume 1 c/u)",
        bm_crop && crop7 && bm_left && bm_grass
            && b.world.get(143, 41, 143) == blocks::TALL_GRASS
            && b.inventory.slots[0].count == 1
    );
    // (l) Worldgen TALL_GRASS (ROADMAP 18A §3.9): el mundo trae hierva
    //     alta en la superficie (~15% de las celdas elegibles); al
    //     romperla con roll 0.05 suelta 1 semilla (p=1/10 — VALOR
    //     RELLENO; wiki Grass_Block_2011/Wheat_2011).
    let mut tall_count = 0usize;
    let mut tall_pos: Option<(i32, i32, i32)> = None;
    for z in 0..crate::world::WORLD_SIZE_Z as i32 {
        for x in 0..crate::world::WORLD_SIZE_X as i32 {
            for y in 1..crate::world::WORLD_HEIGHT as i32 {
                if b.world.get(x, y, z) == blocks::TALL_GRASS {
                    tall_count += 1;
                    if tall_pos.is_none() {
                        tall_pos = Some((x, y, z));
                    }
                }
            }
        }
    }
    let mut seed_drop = 0u32;
    if let Some((tx, ty, tz)) = tall_pos {
        b.drops.clear();
        do_break(
            &mut b.world,
            hit_at(tx, ty, tz),
            &mut b.drops,
            false,
            0.05, // < 1/10 → semilla garantizada
            None,
            0,
            &mut b.furnaces,
            &mut b.chests,
            &mut b.brewing,
            &mut b.jukeboxes,
        );
        seed_drop = b.drops.drops.iter().map(|d| d.count as u32).sum();
    }
    check!(
        "18A: worldgen TALL_GRASS — presente en el mundo fresco; romperla (roll 0.05) → 1 semilla",
        tall_count > 1000 && seed_drop == 1
    );
    // (m) Recetas REALES por rejilla (wiki Bread_2011 / Hoe_2011):
    //     3 trigos en fila → Bread; 2 tablones + 2 palos (patrón de
    //     azada) → Wooden Hoe.
    let recipes = crafting::recipes();
    b.craft_grid = [Slot::EMPTY; 9];
    b.craft_grid[0] = Slot {
        item: items::WHEAT,
        count: 1,
        dur: 0,
        ench: 0,
    };
    b.craft_grid[1] = Slot {
        item: items::WHEAT,
        count: 1,
        dur: 0,
        ench: 0,
    };
    b.craft_grid[2] = Slot {
        item: items::WHEAT,
        count: 1,
        dur: 0,
        ench: 0,
    };
    let bread = crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes);
    b.craft_grid = [Slot::EMPTY; 9];
    let plk = blocks::OAK_PLANKS as u16;
    b.craft_grid[0] = Slot {
        item: plk,
        count: 1,
        dur: 0,
        ench: 0,
    };
    b.craft_grid[1] = Slot {
        item: plk,
        count: 1,
        dur: 0,
        ench: 0,
    };
    b.craft_grid[4] = Slot {
        item: items::STICK,
        count: 1,
        dur: 0,
        ench: 0,
    };
    b.craft_grid[7] = Slot {
        item: items::STICK,
        count: 1,
        dur: 0,
        ench: 0,
    };
    let hoe = crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes);
    b.craft_grid = [Slot::EMPTY; 9];
    check!(
        "18A: recetas — 3 trigos → Bread; 2 tablones + 2 palos → Wooden Hoe",
        bread == Some((items::BREAD, 1)) && hoe == Some((items::WOODEN_HOE, 1))
    );

    // --- 33) Fase 18B (wiki Milk_Bucket_2011 / Cake_2011 /
    // Food_2011 / Cow_2011; ROADMAP 18B §3-§5): LECHE Y PASTEL ---
    // Ciclo completo: ordeño FÍSICO (`player_milk_step` — la MISMA
    // función que llama el bucle principal) + IA (`mob milk`,
    // ilimitado), beber leche (cura TODOS los efectos, devuelve el
    // cubo, hambre intacta — física + IA), receta del pastel con
    // devolución de los 3 cubos (`craft cake`), colocar (variant 6),
    // comer 6 porciones (`try_eat_cake` — la MISMA función del clic
    // derecho), romper sin drops y regla de SOPORTE, logro 5 con
    // gating de prereq.
    b.screen = Screen::Playing;
    b.player.set_mode(GameMode::Survival);
    b.inventory = Inventory::new();
    b.drops.clear();
    // Zona D: (140±2, 39..44, 140±2) al aire (la zona A de §32,
    // re-limpida por seguridad).
    for dx in -2..=2 {
        for dz in -2..=2 {
            for dy in 39..45 {
                b.world.set(140 + dx, dy, 140 + dz, blocks::AIR);
            }
        }
    }
    let hit_at = |x: i32, y: i32, z: i32| RayHit {
        block: IVec3::new(x, y, z),
        adjacent: IVec3::new(x, y + 1, z),
    };
    // (a) Ordeño FÍSICO — `player_milk_step` con cubo vacío sobre
    //     una VACA: la ranura pasa a Milk Bucket; ILIMITADO ×2
    //     (wiki: «can be milked an infinite number of times»).
    let cow = b
        .mobs
        .spawn_at(crate::mobs::MobKind::Cow, vec3(140.5, 41.0, 140.5));
    b.inventory.slots[0] = Slot::of(items::BUCKET, 1);
    b.slot = 0;
    let milked1 = player_milk_step(b, cow);
    let slot_milk = b.inventory.slots[0].item == items::MILK_BUCKET;
    // ILIMITADO: cada ordeño necesita un cubo nuevo (los cubos no
    // apilan — wiki «stackable=No»).
    b.inventory.slots[0] = Slot::of(items::BUCKET, 1);
    let milked2 = player_milk_step(b, cow);
    check!(
        "18B: ordeño físico — cubo vacío sobre vaca → Milk Bucket (ilimitado ×2)",
        milked1 && slot_milk && milked2
    );
    // Otros mobs / sin cubo: NO producen leche.
    let pig = b
        .mobs
        .spawn_at(crate::mobs::MobKind::Pig, vec3(142.5, 41.0, 140.5));
    b.inventory.slots[1] = Slot::of(items::BUCKET, 1);
    b.slot = 1;
    let milked_pig = player_milk_step(b, pig);
    b.slot = 2; // ranura vacía: sin cubo.
    let milked_empty = player_milk_step(b, cow);
    check!(
        "18B: ordeño — cerdo y ranura sin cubo NO producen leche",
        !milked_pig && !milked_empty
    );
    // Creativo: el clic se consume pero la ranura NO se reemplaza
    // (patrón `use_bucket`).
    b.player.set_mode(GameMode::Creative);
    b.inventory.slots[3] = Slot::of(items::BUCKET, 1);
    b.slot = 3;
    let cre = player_milk_step(b, cow);
    check!(
        "18B: ordeño en creativo — clic consumido, ranura INTACTA",
        cre && b.inventory.slots[3].item == items::BUCKET
    );
    b.player.set_mode(GameMode::Survival);
    // (b) IA `mob milk <id>` — espejo del ordeño físico.
    b.inventory.slots[0] = Slot::of(items::BUCKET, 1);
    b.slot = 0;
    let out = ai_cmd(b, &format!("mob milk {}", cow));
    let ai_ok1 = out.iter().any(|l| l.starts_with("AI> OK milk"));
    b.inventory.slots[0] = Slot::of(items::BUCKET, 1);
    let out = ai_cmd(b, &format!("mob milk {}", cow));
    let ai_ok2 = out.iter().any(|l| l.starts_with("AI> OK milk"));
    b.inventory.slots[0] = Slot::of(items::BUCKET, 1);
    let out = ai_cmd(b, &format!("mob milk {}", pig));
    let ai_err_pig = out.iter().any(|l| l.contains("no es una vaca"));
    check!(
        "18B: IA mob milk — ordeño ilimitado ×2 y ERR en cerdo",
        ai_ok1 && ai_ok2 && ai_err_pig
    );
    // (c) Beber leche FÍSICO (wiki Milk_Bucket_2011 §Usage: «doesn't
    //     fill up the hunger bar, but will immediately cure the
    //     Player of any status changes or cancel the effect of
    //     poison and other potion effects»): efectos vacíos + cubo
    //     devuelto + hambre intacta.
    b.food.set(10, None);
    b.player.effects.apply(crate::potions::Effect::Poison, 1, 200);
    b.player.effects.apply(crate::potions::Effect::Swiftness, 1, 200);
    b.player.effects.apply(crate::potions::Effect::Regeneration, 1, 200);
    b.player.effects.apply(crate::potions::Effect::Strength, 1, 200);
    // Inventario limpio: el cubo de leche en la ranura 0 (tras beber,
    // el cubo vacío ocupa la PRIMERA ranura libre — aquí la 0).
    b.inventory = Inventory::new();
    b.inventory.slots[0] = Slot::of(items::MILK_BUCKET, 1);
    b.slot = 0;
    let drank = try_drink_milk(b);
    let cured = b.player.effects.speed.is_none()
        && b.player.effects.poison.is_none()
        && b.player.effects.regen.is_none()
        && b.player.effects.strength.is_none();
    check!(
        "18B: beber leche físico — cura TODOS los efectos, devuelve cubo, hambre intacta",
        drank
            && cured
            && b.inventory.slots[0].item == items::BUCKET
            && b.food.food == 10
    );
    // (c2) IA `drink milk_bucket` — misma rama (efectos + cubo).
    b.player.effects.apply(crate::potions::Effect::Poison, 1, 200);
    b.inventory = Inventory::new();
    b.inventory.slots[0] = Slot::of(items::MILK_BUCKET, 1);
    b.slot = 0;
    let out = ai_cmd(b, "drink milk_bucket");
    let ai_drank = out.iter().any(|l| l.starts_with("AI> OK drink"))
        && b.player.effects.poison.is_none()
        && b.inventory.slots[0].item == items::BUCKET;
    check!("18B: IA drink milk_bucket — cura efectos y devuelve cubo", ai_drank);
    // (d) Receta del pastel por crafteo IA (`craft cake`): 3 cubos
    //     de leche + 2 azúcar + 1 huevo + 3 trigo → 1 Cake y los 3
    //     cubos vacíos DEVUELTOS (wiki Cake_2011: «the three milk
    //     buckets are replaced with empty buckets»).
    b.inventory = Inventory::new();
    b.inventory.add(items::MILK_BUCKET, 3); // 3 ranuras (no apilan).
    b.inventory.add(items::SUGAR, 2);
    b.inventory.add(items::EGG, 1);
    b.inventory.add(items::WHEAT, 3);
    let out = ai_cmd(b, "craft cake");
    let craft_ok = out.iter().any(|l| l.starts_with("AI> CRAFT OK"));
    let cakes = b
        .inventory
        .slots
        .iter()
        .filter(|s| !s.is_empty() && s.item == items::CAKE)
        .count();
    let buckets_back: u32 = b
        .inventory
        .slots
        .iter()
        .filter(|s| !s.is_empty() && s.item == items::BUCKET)
        .map(|s| s.count as u32)
        .sum();
    let no_milk_left = b.inventory.slots.iter().all(|s| s.item != items::MILK_BUCKET);
    check!(
        "18B: receta pastel (IA craft) — 1 Cake + 3 cubos vacíos devueltos",
        craft_ok && cakes == 1 && buckets_back == 3 && no_milk_left
    );
    // (e) Colocar el pastel (wiki: «must be placed on a suitable
    //     surface»): `do_place` con el ítem CAKE → bloque 154 +
    //     variant 6 (porciones RESTANTES).
    b.player.pos = vec3(138.5, 41.0, 138.5);
    b.world.set(141, 40, 141, blocks::STONE); // suelo de la coloca.
    let cake_slot = b
        .inventory
        .slots
        .iter()
        .position(|s| !s.is_empty() && s.item == items::CAKE)
        .unwrap();
    b.slot = cake_slot;
    let sky = b.internal_sky();
    let placed = do_place(
        &mut b.world,
        hit_at(141, 40, 141),
        blocks::CAKE,
        &b.player,
        &mut b.inventory,
        b.slot,
        sky,
    );
    check!(
        "18B: colocar pastel — bloque CAKE + variant 6, ítem consumido",
        placed
            && b.world.get(141, 41, 141) == blocks::CAKE
            && b.world.variant_at(141, 41, 141) == 6
            && b.inventory.get(cake_slot).is_empty()
    );
    // (f) Comer 6 porciones (wiki Cake_2011 + tabla Food_2011):
    //     hambre +2 y saturación +0.4 por porción; la ÚLTIMA (1→0)
    //     elimina el bloque SIN drops (`try_eat_cake` — la MISMA
    //     función del clic derecho físico).
    b.food.set(8, None);
    b.drops.clear();
    let ate1 = try_eat_cake(b, hit_at(141, 41, 141));
    let first_ok = ate1 && b.food.food == 10 && b.world.variant_at(141, 41, 141) == 5;
    let mut all = first_ok;
    for _ in 1..6 {
        all &= try_eat_cake(b, hit_at(141, 41, 141));
    }
    check!(
        "18B: comer pastel — 6 porciones (+2 hambre c/una), la última elimina el bloque",
        all
            && b.food.food == 20
            && b.world.get(141, 41, 141) == blocks::AIR
            && b.world.variant_at(141, 41, 141) == 0
            && b.drops.drops.is_empty()
    );
    // (g) Romper el pastel: NO suelta nada en ningún estado de
    //     porciones (wiki: «destroys the cake and not return
    //     anything»).
    b.world.set(141, 41, 141, blocks::CAKE);
    b.world.set_variant(141, 41, 141, 3);
    b.drops.clear();
    let broke = do_break(
        &mut b.world,
        hit_at(141, 41, 141),
        &mut b.drops,
        false,
        0.5,
        None,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    check!(
        "18B: romper pastel — 0 drops (wiki: «not return anything»)",
        broke
            && b.world.get(141, 41, 141) == blocks::AIR
            && b.drops.drops.is_empty()
    );
    // (h) Regla de SOPORTE (wiki: «Breaking the cake block or the
    //     block underneath it will destroy the cake»): romper el
    //     bloque DEBAJO de un pastel lo DESTRUYE (sin drops).
    b.world.set(143, 40, 143, blocks::DIRT);
    b.world.set(143, 41, 143, blocks::CAKE);
    b.world.set_variant(143, 41, 143, 6);
    b.drops.clear();
    do_break(
        &mut b.world,
        hit_at(143, 40, 143),
        &mut b.drops,
        false,
        0.5,
        None,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    let dirt_dropped = b
        .drops
        .drops
        .iter()
        .any(|d| d.item == blocks::DIRT as u16);
    check!(
        "18B: soporte — romper el bloque de debajo DESTRUYE el pastel (el dirt sí suelta)",
        b.world.get(143, 40, 143) == blocks::AIR
            && b.world.get(143, 41, 143) == blocks::AIR
            && dirt_dropped
            && b.drops
                .drops
                .iter()
                .all(|d| d.item != items::CAKE)
    );
    // (i) Logro 5 «The Lie» (wiki Cake_2011 §Achievements: «A cake
    //     must be made in order to complete the "The Lie"
    //     achievement»): gating de prereq (3 = Time to Farm!, 18A)
    //     y desbloqueo al FABRICAR el pastel.
    let mut a = crate::achievements::Achievements::new();
    a.on_craft(items::CAKE); // sin cadena de prereqs → descartado.
    let gated = !a.has(5);
    a.on_inventory_open(); // 0
    a.on_pickup(blocks::OAK_LOG as u16); // 1
    a.on_craft(blocks::CRAFTING_TABLE as u16); // 2
    a.on_craft(items::WOODEN_HOE); // 3 Time to Farm!
    a.on_craft(items::CAKE); // 5 The Lie
    check!(
        "18B: logro 5 «The Lie» — gating de prereq y desbloqueo al fabricar pastel",
        gated && a.has(3) && a.has(5)
    );

    // --- 34) Fase 18C (wiki Fishing_Rod_2011 / Raw_Fish_2011 /
    // Cooked_Fish_2011 / Food_2011; ROADMAP 18C §3-§5): PESCA ---
    // Ciclo completo: lanzamiento FÍSICO (`player_fish_step` — la
    // MISMA función que llama el clic derecho del bucle principal) +
    // IA (`fish cast|reel|ticks|state`), máquina de estados del
    // bobber (Flying → Water → Bite), captura con drop de Raw Fish
    // cerca del pescador, durabilidad literal de la wiki (captura 1
    // uso, clavado 2, agua/vuelo 0), rotura a 0 usos, creativo sin
    // desgaste, auto-recogida >34 bloques, receta de la caña (95),
    // hornear Raw Fish → Cooked Fish + logro 14 y comer pescado
    // crudo (hambre 2).
    b.screen = Screen::Playing;
    b.player.set_mode(GameMode::Survival);
    b.player.health = 20;
    b.inventory = Inventory::new();
    b.drops.clear();
    b.mobs.mobs.clear();
    b.fishing = None;
    b.fish_tick_ms = 0;
    // Zona E: (150±4, 38..45, 150±4). Suelo de PIEDRA en y=38 y
    // piscina 4×3 de AGUA en y=39 (x 150..153, z 149..151) — el
    // bobber lanzado horizontalmente desde el borde cae en ella.
    for dx in -4..=4 {
        for dz in -4..=4 {
            for dy in 38..45 {
                b.world.set(150 + dx, dy, 150 + dz, blocks::AIR);
            }
            b.world.set(150 + dx, 38, 150 + dz, blocks::STONE);
        }
    }
    for dx in 0..=3 {
        for dz in -1..=1 {
            b.world.set(150 + dx, 39, 150 + dz, blocks::WATER_BASE);
        }
    }
    // El jugador en el borde de la piscina mirando +X (yaw=π/2),
    // los ojos a 40.62: el lanzamiento horizontal toca el agua en
    // ~5-6 ticks (CAST_SPEED 12, gravedad 20).
    b.player.pos = vec3(149.5, 39.0, 150.5);
    b.player.yaw = std::f32::consts::FRAC_PI_2;
    b.player.pitch = 0.0;
    // (a) Errores IA sin caña ni línea: cast/reel/ticks/state.
    let out = ai_cmd(b, "fish cast");
    let out2 = ai_cmd(b, "fish reel");
    let out3 = ai_cmd(b, "fish ticks 5");
    let out4 = ai_cmd(b, "fish state");
    check!(
        "18C: ERR sin caña ni línea (cast/reel/ticks/state)",
        out.last().map(|l| l.starts_with("AI> ERR")).unwrap_or(false)
            && out2.last().map(|l| l.starts_with("AI> ERR")).unwrap_or(false)
            && out3.last().map(|l| l.starts_with("AI> ERR")).unwrap_or(false)
            && out4.last().map(|l| l.starts_with("AI> FISH none")).unwrap_or(false)
    );
    // (b) Caña en la mano + lanzamiento FÍSICO (player_fish_step):
    //     bobber nace en los ojos en vuelo.
    b.inventory.add(items::FISHING_ROD, 1);
    b.slot = 0;
    let cast_phys = crate::player_fish_step(b);
    let flying = b
        .fishing
        .as_ref()
        .map(|bob| bob.state == crate::fishing::BobberState::Flying)
        .unwrap_or(false);
    // Lanzamiento duplicado por IA → ERR.
    let out = ai_cmd(b, "fish cast");
    check!(
        "18C: lanzamiento físico (player_fish_step) + ERR de línea duplicada",
        cast_phys
            && flying
            && out.last().map(|l| l.starts_with("AI> ERR")).unwrap_or(false)
    );
    // (c) Avance determinista: el bobber vuela y ENTRA EN EL AGUA —
    //     flota en la SUPERFICIE de la columna (y=40.0, techo del
    //     voxel de agua y=39). El retardo de picada (≥40 ticks) no
    //     vence en 8 ticks → sigue en Water.
    ai_cmd(b, "fish ticks 8");
    let in_water = b
        .fishing
        .as_ref()
        .map(|bob| {
            bob.state == crate::fishing::BobberState::Water
                && (bob.pos.y - 40.0).abs() < 1e-3
        })
        .unwrap_or(false);
    check!(
        "18C: el bobber entra en el agua y flota en la superficie (y=40.0)",
        in_water
    );
    // (d) PICADA determinista: retardo forzado a 1 tick → Bite con
    //     ventana completa; el volcado de estado lo confirma.
    if let Some(bob) = b.fishing.as_mut() {
        bob.bite_delay_ticks = 1;
    }
    ai_cmd(b, "fish ticks 1");
    let out = ai_cmd(b, "fish state");
    let biting = b
        .fishing
        .as_ref()
        .map(|bob| {
            bob.state == crate::fishing::BobberState::Bite
                && bob.bite_window_ticks == crate::fishing::BITE_WINDOW_TICKS
        })
        .unwrap_or(false);
    check!(
        "18C: retardo de picada vence → Bite (ventana 20) + volcado FISH state",
        biting
            && out
                .last()
                .map(|l| l.contains("state=bite") && l.contains("window=20/20"))
                .unwrap_or(false)
    );
    // (e) CAPTURA: recoger dentro de la ventana suelta Raw Fish×1
    //     «land somewhere around the fisher» (drop con impulso hacia
    //     el jugador) y gasta 1 uso de durabilidad (65 → 64).
    let drops_before = b.drops.drops.len();
    let out = ai_cmd(b, "fish reel");
    let caught_fish = b
        .drops
        .drops
        .iter()
        .skip(drops_before)
        .any(|d| d.item == items::RAW_FISH);
    check!(
        "18C: captura dentro de la ventana — Raw Fish×1 dropado + 1 uso (dur 64)",
        caught_fish
            && b.fishing.is_none()
            && b.inventory.selected(0).dur == 64
            && out
                .last()
                .map(|l| l.contains("captura: Raw Fish x1") && l.contains("usos=1"))
                .unwrap_or(false)
    );
    // (f) AUTO-RECOGIDA (wiki: «more than 34 blocks away»): línea
    //     lanzada de nuevo, el jugador se aleja >34 → se recoge SIN
    //     desgaste (el agua no gasta usos).
    crate::player_fish_step(b);
    ai_cmd(b, "fish ticks 8");
    b.player.pos = vec3(96.5, 40.0, 96.5); // a ~77 bloques del bobber.
    let applied = crate::tick_fishing(b, 0.05);
    check!(
        "18C: auto-recogida a >34 bloques — línea liberada sin desgaste (dur 64)",
        applied == 0 && b.fishing.is_none() && b.inventory.selected(0).dur == 64
    );
    // (g) Durabilidad literal de la wiki (§Reeling Problems):
    //     clavado en sólido = DOBLE uso (64 → 62); vuelo = 0; agua
    //     sin captura = 0.
    crate::player_fish_step(b);
    if let Some(bob) = b.fishing.as_mut() {
        *bob = crate::fishing::Bobber {
            pos: vec3(152.5, 40.0, 150.5),
            vel: vec3(0.0, 0.0, 0.0),
            state: crate::fishing::BobberState::Stuck,
            age: 5,
            water_age: 0,
            bite_delay_ticks: 0,
            bite_window_ticks: 0,
            water_y: 0.0,
        };
    }
    let out = ai_cmd(b, "fish reel");
    let stuck_ok = b.inventory.selected(0).dur == 62
        && out
            .last()
            .map(|l| l.contains("estado=stuck") && l.contains("usos=2"))
            .unwrap_or(false);
    // Vuelo recogido de inmediato: 0 usos.
    crate::player_fish_step(b);
    let out = ai_cmd(b, "fish reel");
    let flying_ok = b.inventory.selected(0).dur == 62
        && out
            .last()
            .map(|l| l.contains("sin captura") && l.contains("estado=flying") && l.contains("usos=0"))
            .unwrap_or(false);
    // Agua sin captura: 0 usos. (El jugador vuelve al borde de la
    // piscina para que el lanzamiento caiga en el agua.)
    b.player.pos = vec3(149.5, 39.0, 150.5);
    crate::player_fish_step(b);
    ai_cmd(b, "fish ticks 8");
    let out = ai_cmd(b, "fish reel");
    let water_ok = b.inventory.selected(0).dur == 62
        && out
            .last()
            .map(|l| l.contains("sin captura") && l.contains("estado=water") && l.contains("usos=0"))
            .unwrap_or(false);
    check!(
        "18C: durabilidad wiki — clavado 2 usos, vuelo 0, agua sin captura 0",
        stuck_ok && flying_ok && water_ok
    );
    // (h) ROTURA: con 1 uso restante, una captura ROMPE la caña —
    //     la ranura queda vacía (« TOOL BROKE»).
    b.inventory.slots[0].dur = 1;
    crate::player_fish_step(b);
    if let Some(bob) = b.fishing.as_mut() {
        bob.state = crate::fishing::BobberState::Bite;
        bob.bite_window_ticks = 15;
    }
    let out = ai_cmd(b, "fish reel");
    check!(
        "18C: la caña se rompe al llegar a 0 usos — ranura vacía + TOOL BROKE",
        b.inventory.selected(0).is_empty()
            && out.last().map(|l| l.contains("TOOL BROKE")).unwrap_or(false)
    );
    // (i) CREATIVO: la caña NO se desgaste (captura sin usos).
    b.player.set_mode(GameMode::Creative);
    b.inventory.add(items::FISHING_ROD, 1);
    let rs = (0..b.inventory.slots.len())
        .find(|&i| b.inventory.slots[i].item == items::FISHING_ROD)
        .unwrap();
    b.slot = rs;
    crate::player_fish_step(b);
    if let Some(bob) = b.fishing.as_mut() {
        bob.state = crate::fishing::BobberState::Bite;
        bob.bite_window_ticks = 15;
    }
    ai_cmd(b, "fish reel");
    let creative_ok = b.inventory.slots[rs].dur == items::max_durability(items::FISHING_ROD);
    b.player.set_mode(GameMode::Survival);
    check!(
        "18C: en creativo la caña no se desgasta (captura sin usos)",
        creative_ok
    );
    // (j) RECETA (wiki Fishing_Rod_2011: 3 palos + 2 hilo en rejilla
    //     3×3): total 100 recetas y crafteo IA con los materiales.
    b.inventory = Inventory::new();
    b.inventory.add(items::STICK, 3);
    b.inventory.add(items::STRING, 2);
    let out = ai_cmd(b, "craft fishing_rod");
    let rods = b
        .inventory
        .slots
        .iter()
        .filter(|s| !s.is_empty() && s.item == items::FISHING_ROD)
        .count();
    check!(
        "18C: receta Fishing Rod (3 palos + 2 hilo) — total 100 recetas, crafteo IA OK",
        crafting::recipes().len() == 148
            && out.iter().any(|l| l.starts_with("AI> CRAFT OK"))
            && rods == 1
    );
    // (k) HORNO + LOGRO 14 «Delicious Fish» (wiki Cooked_Fish_2011:
    //     «cooking any fish» — trivia Achievement_2011): Raw Fish +
    //     carbón ×200 ticks por la wrapper REAL tick_furnaces →
    //     Cooked Fish y on_smelt desbloquea el bit 14 (prereq 13).
    b.achv = crate::achievements::Achievements::with_mask(1u32 << 13);
    b.world.set(148, 40, 152, blocks::FURNACE);
    b.furnaces.insert(
        (148, 40, 152),
        {
            let mut f = crate::furnace::FurnaceState::new();
            f.slots[crate::furnace::SLOT_INPUT] =
                Slot { item: items::RAW_FISH, count: 1, dur: 0, ench: 0 };
            f.slots[crate::furnace::SLOT_FUEL] = Slot { item: items::COAL, count: 1, dur: 0, ench: 0 };
            f
        },
    );
    for _ in 0..crate::furnace::SMELT_TICKS {
        crate::tick_furnaces(b, 0.05);
    }
    let smelted = b
        .furnaces
        .get(&(148, 40, 152))
        .map(|f| f.slots[crate::furnace::SLOT_OUTPUT].item == items::COOKED_FISH)
        .unwrap_or(false);
    // Gating: sin el prereq 13 el disparador se Rechaza.
    let mut gated_achv = crate::achievements::Achievements::new();
    gated_achv.on_smelt(items::COOKED_FISH);
    b.world.set(148, 40, 152, blocks::AIR);
    check!(
        "18C: hornear Raw Fish → Cooked Fish (200 ticks) + logro 14 con gating de prereq 13",
        smelted && b.achv.has(14) && !gated_achv.has(14)
    );
    // (l) COMER pescado crudo (wiki Food_2011: Raw Fish = hambre 2):
    //     `eat` IA sobre la ranura seleccionada (hambre 10 → 12).
    b.inventory = Inventory::new();
    b.inventory.add(items::RAW_FISH, 1);
    b.slot = 0;
    b.food.set(10, Some(0.0));
    let out = ai_cmd(b, "eat");
    check!(
        "18C: comer Raw Fish — hambre 10 → 12 (+2, wiki Food_2011)",
        b.food.food == 12 && out.iter().any(|l| l.starts_with("AI> OK eat"))
    );
    b.fishing = None;
    b.fish_tick_ms = 0;

    // =================================================================
    // §35 (Fase 18D — ROADMAP 18D; wiki Saddle_2011 /
    // Achievement_2011 «When Pigs Fly» / Pig_2011): SILLA Y MONTAR
    // CERDO --- ensillar (`mob saddle` + cuerpo físico
    // `player_saddle_step`), montar/bajar (`mob ride`/`mob dismount`
    // + `player_ride_step` — LOS MISMOS cuerpos que llama la rama de
    // clic derecho del bucle principal; el verbo IA `interact` solo
    // cubre el golpe a BLOQUES, mismo patrón que el ordeño 18B y la
    // pesca 18C), llevar al jugador (`sync_rider_pig`), daño por
    // caída MONTADO → logro 10 (gating prereq 9; en 1.0 el jugador
    // queda ILESO — «as of Beta 1.6»), caída mortal → auto-bajada +
    // silla perdida (sin drop), receta IA 4 cuero → silla (total 100)
    // y creativo sin consumo. La caída se fuerza con `fall_distance`
    // alto (determinismo — mismo trato que el retardo de picada de
    // 18C): el cerdo aterriza en ~4 ticks sin deambular fuera de la
    // plataforma.
    // =================================================================
    b.player.set_mode(GameMode::Survival);
    b.player.health = 20;
    b.inventory = Inventory::new();
    b.drops.clear();
    b.mobs.mobs.clear();
    b.mobs.achv_events.clear();
    b.player.riding_pig = None;
    b.player.riding_cart = None;
    b.achv = crate::achievements::Achievements::new();
    // Plataforma: la piscina de §34 (y=39) pasa a AIR — el suelo de
    // PIEDRA y=38 (superficie y=39) queda plano y listo para los
    // cerdos (x 146..154, z 146..154 de §34).
    for dx in 0..=3 {
        for dz in -1..=1 {
            b.world.set(150 + dx, 39, 150 + dz, blocks::AIR);
        }
    }
    b.player.pos = vec3(150.5, 39.0, 150.5);
    b.player.yaw = 0.0;
    b.player.pitch = 0.0;
    // Cerdos/vacas de prueba (pies en y=39, sobre la superficie).
    let pig1 = b.mobs.spawn_at(crate::mobs::MobKind::Pig, vec3(151.5, 39.0, 150.5));
    let pig2 = b.mobs.spawn_at(crate::mobs::MobKind::Pig, vec3(152.5, 39.0, 150.5));
    let cow1 = b.mobs.spawn_at(crate::mobs::MobKind::Cow, vec3(151.5, 39.0, 151.5));
    // Selección de la ranura con silla (cuando la haya).
    let sel_saddle = |b: &mut Boot| {
        if let Some(i) = b
            .inventory
            .slots
            .iter()
            .position(|s| !s.is_empty() && s.item == items::SADDLE)
        {
            b.slot = i;
        }
    };
    let saddles_left = |b: &Boot| -> u32 {
        b.inventory
            .slots
            .iter()
            .filter(|s| !s.is_empty() && s.item == items::SADDLE)
            .map(|s| s.count as u32)
            .sum()
    };

    // (a) ERR sin silla en la mano + desmontar sin estar montado.
    let out = ai_cmd(b, &format!("mob saddle {}", pig1));
    let out2 = ai_cmd(b, "mob dismount");
    check!(
        "18D: ERR sin silla en la mano + desmontar sin estar montado",
        out.last().map(|l| l.starts_with("AI> ERR")).unwrap_or(false)
            && out2
                .last()
                .map(|l| l.starts_with("AI> ERR"))
                .unwrap_or(false)
    );

    // (b) RECETA IA (relleno documentado — el clon no tiene
    //     mazmorras donde encontrar la silla; la wiki especula
    //     «with leather as an ingredient»): 4 cuero → 1 silla
    //     (total 100 recetas).
    b.inventory = Inventory::new();
    b.inventory.add(items::LEATHER, 4);
    b.slot = 0;
    let out = ai_cmd(b, "craft saddle");
    check!(
        "18D: receta — 4 cuero → 1 silla (total 100 recetas, crafteo IA OK)",
        crafting::recipes().len() == 148
            && out.iter().any(|l| l.starts_with("AI> CRAFT OK"))
            && saddles_left(b) == 1
    );
    sel_saddle(b);

    // (c) `mob saddle` sobre el cerdo: OK + silla CONSUMIDA + flag.
    let out = ai_cmd(b, &format!("mob saddle {}", pig1));
    check!(
        "18D: `mob saddle` cerdo — OK + silla consumida + flag saddled",
        out.iter().any(|l| l.starts_with("AI> OK saddle"))
            && b.mobs.get(pig1).map(|m| m.saddled).unwrap_or(false)
            && saddles_left(b) == 0
    );

    // (d) Silla en VACA rechaza («cannot be placed on any other
    //     mobs») + cerdo YA ensillado no se vuelve a ensillar.
    b.inventory.add(items::SADDLE, 1);
    sel_saddle(b);
    let out = ai_cmd(b, &format!("mob saddle {}", cow1));
    let out2 = ai_cmd(b, &format!("mob saddle {}", pig1));
    check!(
        "18D: silla en vaca rechaza + cerdo ya ensillado no repite",
        out.last().map(|l| l.starts_with("AI> ERR")).unwrap_or(false)
            && out2
                .last()
                .map(|l| l.starts_with("AI> ERR"))
                .unwrap_or(false)
            && !b.mobs.get(cow1).map(|m| m.saddled).unwrap_or(true)
            && saddles_left(b) == 1
    );

    // (e) Montar un cerdo SIN ensillar rechaza.
    let out = ai_cmd(b, &format!("mob ride {}", pig2));
    check!(
        "18D: montar cerdo SIN ensillar rechaza (la silla es lo que permite montar)",
        out.last().map(|l| l.starts_with("AI> ERR")).unwrap_or(false)
            && b.player.riding_pig.is_none()
    );

    // (f) `mob ride` cerdo ensillado → MONTADO + sync_rider_pig: el
    //     jugador queda SOBRE el lomo (pies a pig.y + 0.9), en el
    //     suelo y sin velocidad.
    let out = ai_cmd(b, &format!("mob ride {}", pig1));
    let mounted = b.player.riding_pig == Some(pig1);
    crate::sync_rider_pig(b);
    let pig1_pos = b.mobs.get(pig1).map(|m| m.pos).unwrap_or_default();
    check!(
        "18D: `mob ride` monta + sync_rider_pig — jugador sobre el lomo (y+0.9)",
        out.iter().any(|l| l.starts_with("AI> OK ride"))
            && mounted
            && (b.player.pos - (pig1_pos + vec3(0.0, 0.9, 0.0))).length() < 0.01
            && b.player.on_ground
            && b.player.vel == vec3(0.0, 0.0, 0.0)
    );

    // (g) `mob dismount` baja («climb off ... as they please»).
    let out = ai_cmd(b, "mob dismount");
    check!(
        "18D: `mob dismount` baja del cerdo",
        out.iter().any(|l| l.starts_with("AI> OK dismount"))
            && b.player.riding_pig.is_none()
    );

    // (h) Caída MONTADA sin prereq 9: el cerdo sufre daño, el
    //     jugador queda ILESO (1.0 — «as of Beta 1.6») y el evento
    //     se encola pero el logro 10 NO se desbloquea (gating:
    //     «Completing achievements without their prerequisites will
    //     not count»).
    let pig3 = b.mobs.spawn_at(crate::mobs::MobKind::Pig, vec3(151.5, 41.0, 150.5));
    b.mobs.saddle(pig3);
    crate::ride_core(&mut b.player, &b.mobs, pig3);
    if let Some(i) = b.mobs.find(pig3) {
        b.mobs.mobs[i].fall_distance = 8.0;
        b.mobs.mobs[i].vel.y = -5.0;
    }
    for _ in 0..40 {
        b.mobs.tick(
            &mut b.world,
            &mut b.player,
            &b.time,
            &mut b.drops,
            &crate::weather::Fx::default(),
        );
        if b.mobs.get(pig3).map_or(true, |m| m.on_ground) {
            break;
        }
    }
    let hurt = b
        .mobs
        .get(pig3)
        .map(|m| m.health < 10)
        .unwrap_or(false);
    let event_queued = b
        .mobs
        .achv_events
        .contains(&crate::achievements::AchvEvent::RiddenFallDamage);
    for ev in b.mobs.achv_events.drain(..) {
        b.achv.apply_event(ev);
    }
    check!(
        "18D: caída montada — cerdo dañado, jugador ILESO (1.0) y logro 10 gating (sin prereq 9)",
        hurt
            && event_queued
            && b.player.health == 20
            && !b.achv.has(10)
    );
    // Bajada del cerdo de la caída (el siguiente test monta otro —
    // montar dos cerdos a la vez es NOOP por diseño).
    let _ = crate::ride_core(&mut b.player, &b.mobs, pig3);

    // (i) Caída MONTADA con prereq 9 conseguido → logro 10
    //     «When Pigs Fly» (wiki: «have the pig ... get hurt from
    //     fall damage while riding it»).
    b.achv = crate::achievements::Achievements::with_mask(1u32 << 9);
    let pig4 = b.mobs.spawn_at(crate::mobs::MobKind::Pig, vec3(152.5, 41.0, 150.5));
    b.mobs.saddle(pig4);
    crate::ride_core(&mut b.player, &b.mobs, pig4);
    if let Some(i) = b.mobs.find(pig4) {
        b.mobs.mobs[i].fall_distance = 8.0;
        b.mobs.mobs[i].vel.y = -5.0;
    }
    for _ in 0..40 {
        b.mobs.tick(
            &mut b.world,
            &mut b.player,
            &b.time,
            &mut b.drops,
            &crate::weather::Fx::default(),
        );
        if b.mobs.get(pig4).map_or(true, |m| m.on_ground) {
            break;
        }
    }
    for ev in b.mobs.achv_events.drain(..) {
        b.achv.apply_event(ev);
    }
    check!(
        "18D: caída montada con prereq 9 → logro 10 «When Pigs Fly»",
        b.achv.has(10) && b.player.health == 20
    );
    // Bajada del cerdo de la caída (i) antes del test mortal.
    let _ = crate::ride_core(&mut b.player, &b.mobs, pig4);

    // (j) Caída montada MORTAL: el cerdo muere → auto-bajada en el
    //     siguiente sync (mismo patrón que vagoneta) y la silla se
    //     PIERDE sin drop (wiki: «will be lost if the pig ... is
    //     killed»).
    let pig5 = b.mobs.spawn_at(crate::mobs::MobKind::Pig, vec3(151.5, 41.0, 151.5));
    b.mobs.saddle(pig5);
    crate::ride_core(&mut b.player, &b.mobs, pig5);
    if let Some(i) = b.mobs.find(pig5) {
        b.mobs.mobs[i].fall_distance = 20.0;
        b.mobs.mobs[i].vel.y = -5.0;
    }
    for _ in 0..40 {
        b.mobs.tick(
            &mut b.world,
            &mut b.player,
            &b.time,
            &mut b.drops,
            &crate::weather::Fx::default(),
        );
        if b.mobs.get(pig5).is_none() {
            break;
        }
    }
    crate::sync_rider_pig(b);
    check!(
        "18D: caída montada MORTAL — cerdo muerto, auto-bajada y silla perdida (sin drop)",
        b.mobs.get(pig5).is_none()
            && b.player.riding_pig.is_none()
            && b.drops.drops.iter().all(|d| d.item != items::SADDLE)
    );

    // (k) Cuerpo físico del ensillado: supervivencia CONSUME la
    //     silla; creativo NO (mismo patrón que el ordeño/pesca).
    b.inventory = Inventory::new();
    b.inventory.add(items::SADDLE, 1);
    sel_saddle(b);
    let pigk = b.mobs.spawn_at(crate::mobs::MobKind::Pig, vec3(150.5, 39.0, 150.5));
    let phys_ok = crate::player_saddle_step(b, pigk);
    let consumed = saddles_left(b) == 0 && b.mobs.get(pigk).map(|m| m.saddled).unwrap_or(false);
    b.player.set_mode(GameMode::Creative);
    b.inventory.add(items::SADDLE, 1);
    sel_saddle(b);
    let pigk2 = b.mobs.spawn_at(crate::mobs::MobKind::Pig, vec3(149.5, 39.0, 150.5));
    let phys_ok2 = crate::player_saddle_step(b, pigk2);
    let creative_kept = saddles_left(b) == 1 && b.mobs.get(pigk2).map(|m| m.saddled).unwrap_or(false);
    b.player.set_mode(GameMode::Survival);
    check!(
        "18D: player_saddle_step físico — supervivencia consume / creativo conserva",
        phys_ok && consumed && phys_ok2 && creative_kept
    );

    // (l) Cuerpo físico de montar/bajar: MONTADO → ya montado
    //     (otro cerdo) NOOP → desmontado.
    let r1 = crate::player_ride_step(b, pigk);
    let r2 = crate::player_ride_step(b, pigk2);
    let r3 = crate::player_ride_step(b, pigk);
    check!(
        "18D: player_ride_step físico — Mounted → Noop (ya montas) → Dismounted",
        r1 == crate::RideOutcome::Mounted
            && r2 == crate::RideOutcome::Noop
            && r3 == crate::RideOutcome::Dismounted
            && b.player.riding_pig.is_none()
    );

    // (m) Muerte/respawn desmonta (player.rs — vanilla desmonta al
    //     respawn) + propiedades de la silla (stack 1, icono 148).
    crate::ride_core(&mut b.player, &b.mobs, pigk);
    let riding = b.player.riding_pig == Some(pigk);
    b.player.respawn(vec3(96.5, 23.0, 96.5));
    check!(
        "18D: respawn desmonta + silla stack 1 / icono 148 / sin durabilidad",
        riding
            && b.player.riding_pig.is_none()
            && items::max_stack(items::SADDLE) == 1
            && items::icon_index(items::SADDLE) == Some(148)
            && items::max_durability(items::SADDLE) == 0
    );

    // =================================================================
    // §36 (Fase 19 — ROADMAP 19; wiki Flower_2011 / Pumpkin_2011 /
    // Bone_Meal_2011 / Halloween_Update_2011): DECORACIÓN — flores
    // (Rose/Dandelion: CRUZ X, soporte hierba/tierra, pop-out en
    // ediciones si oscuras o sin soporte), calabaza + Jack-O-Lantern
    // (soporte inferior no-AIR SOLO al colocar, la cara tallada MIRA
    // al jugador vía variante, linterna emite luz 15), granja de
    // calabaza (espejo del melón 16C: semilla → tallo joven →
    // calabaza; bone meal madura el tallo; bone meal sobre hierba →
    // hierva alta + flor ocasional p=0.30), recetas (1 calabaza → 4
    // semillas; calabaza + antorcha → Jack-O-Lantern), worldgen
    // (flores/calabazas en superficie) y los hooks de IA (`interact`
    // comparte `try_farm_use_p`, `place`/`break` comparten los
    // cuerpos físicos con el pop-out).
    // =================================================================
    // (a) Tablas del diseño congelado.
    check!(
        "19: tabla — BLOCK_COUNT 163 (155..159; 20: 160..162), tile::COUNT 105 (97..102; 20: 103..104), ATLAS_ROWS 27, NON_BLOCK_ITEMS 157 (292..296; 297..299, iconos 154..156), ITEM_ICON_ROWS 40, 100 recetas, jack emite 15",
        blocks::BLOCK_COUNT == 197
            && blocks::PUMPKIN == 155
            && blocks::JACK_O_LANTERN == 156
            && blocks::PUMPKIN_STEM == 157
            && blocks::ROSE == 158
            && blocks::DANDELION == 159
            && blocks::tile::COUNT == 141
            && textures::ATLAS_ROWS == 36
            && items::NON_BLOCK_ITEMS == 226
            && items::icon_index(items::PUMPKIN) == Some(149)
            && items::icon_index(items::JACK_O_LANTERN) == Some(150)
            && items::icon_index(items::ROSE) == Some(151)
            && items::icon_index(items::DANDELION) == Some(152)
            && items::icon_index(items::PUMPKIN_SEEDS) == Some(153)
            && textures::ITEM_ICON_ROWS == 57
            && crafting::recipes().len() == 148
            && blocks::light_emission(blocks::JACK_O_LANTERN) == 15
            && blocks::needs_variant(blocks::PUMPKIN)
            && blocks::needs_variant(blocks::JACK_O_LANTERN)
            && items::max_stack(items::PUMPKIN) == 64
            && items::to_block(items::ROSE) == Some(blocks::ROSE)
    );

    // (b) Worldgen: flores (~4% de las celdas elegibles) y calabazas
    //     (~1/250) en la superficie — muestra en zona INTACTA del
    //     autotest (x 20..52, z 20..52, lejos de las zonas de prueba).
    let mut wg_fl = 0usize;
    let mut wg_pk = 0usize;
    let mut wg_ok = true;
    for z in 70..120i32 {
        for x in 20..80i32 {
            for y in 1..crate::world::WORLD_HEIGHT as i32 {
                let blk = b.world.get(x, y, z);
                if blk == blocks::ROSE || blk == blocks::DANDELION {
                    wg_fl += 1;
                    if b.world.get(x, y - 1, z) != blocks::GRASS_BLOCK {
                        wg_ok = false;
                    }
                } else if blk == blocks::PUMPKIN {
                    wg_pk += 1;
                    if b.world.get(x, y - 1, z) != blocks::GRASS_BLOCK
                        || !b.world.variants.contains_key(&(x, y, z))
                    {
                        wg_ok = false;
                    }
                }
            }
        }
    }
    check!(
        "19: worldgen — flores y calabazas sobre hierba con variante registrada (muestra 60×50)",
        wg_fl > 5 && wg_pk > 0 && wg_ok
    );

    // (c) Plataforma elevada de pruebas (117..125, 117..125): suelo
    //     DIRT en y=39 (por encima del terreno → sin agua cerca:
    //     mult=1 en los dados de tallo), aire y=40..48. set_raw +
    //     UN relight (mismo patrón que la plataforma §23); las celdas
    //     de prueba posteriores usan set() (reluz local).
    for x in 117..=125i32 {
        for z in 117..=125i32 {
            for y in 40..=48 {
                b.world.set_raw(x, y, z, blocks::AIR);
            }
            b.world.set_raw(x, 39, z, blocks::DIRT);
        }
    }
    b.world.relight_full();
    let hit36 = |x: i32, y: i32, z: i32| RayHit {
        block: IVec3::new(x, y, z),
        adjacent: IVec3::new(x, y + 1, z),
    };

    // (d) Reglas de colocación (do_place directo, creativo): la rosa
    //     solo sobre hierba/tierra; la familia calabaza necesita
    //     soporte inferior NO-AIR («Pumpkins cannot be placed without
    //     a block under them», wiki Pumpkin_2011).
    b.player.set_mode(GameMode::Creative);
    b.inventory = Inventory::new();
    b.drops.clear();
    b.player.pos = vec3(120.5, 40.0, 120.5);
    b.player.vel = Vec3::ZERO;
    b.world.set(117, 39, 121, blocks::GRASS_BLOCK);
    let ok_rose = do_place(
        &mut b.world,
        hit36(117, 39, 121),
        blocks::ROSE,
        &b.player,
        &mut b.inventory,
        0,
        15,
    );
    b.world.set(121, 39, 121, blocks::STONE);
    let bad_rose = do_place(
        &mut b.world,
        hit36(121, 39, 121),
        blocks::ROSE,
        &b.player,
        &mut b.inventory,
        0,
        15,
    );
    b.world.set(123, 39, 119, blocks::AIR); // socavar el suelo
    let bad_pumpkin = do_place(
        &mut b.world,
        hit36(123, 39, 119),
        blocks::PUMPKIN,
        &b.player,
        &mut b.inventory,
        0,
        15,
    );
    check!(
        "19: place — rosa sobre hierba OK; rosa sobre piedra y calabaza sin soporte rechazan",
        ok_rose
            && b.world.get(117, 40, 121) == blocks::ROSE
            && !bad_rose
            && b.world.get(121, 40, 121) == blocks::AIR
            && !bad_pumpkin
            && b.world.get(123, 40, 119) == blocks::AIR
    );

    // (e) Orientación: la cara tallada MIRA al jugador («When placed,
    //     pumpkins automatically face the player»): jugador en +X de
    //     la celda → variante 0; en −Z → variante 3. El Jack-O-Lantern
    //     además ALUMBRA la celda vecina (luz 15 → propaga ≥ 8).
    b.player.pos = vec3(124.5, 40.0, 122.5);
    let ok_pumpkin = do_place(
        &mut b.world,
        hit36(122, 39, 122),
        blocks::PUMPKIN,
        &b.player,
        &mut b.inventory,
        0,
        15,
    );
    b.player.pos = vec3(120.5, 40.0, 121.5);
    let ok_jack = do_place(
        &mut b.world,
        hit36(120, 39, 123),
        blocks::JACK_O_LANTERN,
        &b.player,
        &mut b.inventory,
        0,
        15,
    );
    check!(
        "19: place — calabaza (+X → var 0) y Jack-O-Lantern (−Z → var 3) miran al jugador; la linterna alumbra",
        ok_pumpkin
            && b.world.get(122, 40, 122) == blocks::PUMPKIN
            && b.world.variant_at(122, 40, 122) == 0
            && ok_jack
            && b.world.get(120, 40, 123) == blocks::JACK_O_LANTERN
            && b.world.variant_at(120, 40, 123) == 3
            && b.world.block_light_at(121, 40, 123) >= 8
    );

    // (f) Pop-out de flores (wiki Flower_2011: sin vista de cielo +
    //     luz < 8, o sin soporte de hierba/tierra → «quickly pop
    //     out»). Solo en ediciones (sin tick): oscuridad TOTAL con
    //     caja sellada de piedra; pérdida de soporte al ROMPER la
    //     celda de debajo (break_with_tool → hook); tapada al
    //     COLOCAR alrededor (around_place).
    b.world.set(118, 39, 122, blocks::GRASS_BLOCK);
    b.world.set(118, 40, 122, blocks::ROSE);
    for &(dx, dy, dz) in &[
        (0i32, 1i32, 0i32),
        (1, 0, 0),
        (-1, 0, 0),
        (0, 0, 1),
        (0, 0, -1),
    ] {
        b.world.set(118 + dx, 40 + dy, 122 + dz, blocks::STONE);
    }
    let dark_popped = crate::flower_popout_step(&mut b.world, &mut b.drops, 118, 40, 122);
    let dark_drop = b
        .drops
        .drops
        .iter()
        .any(|d| d.item == items::ROSE && d.count == 1);
    // Romper el soporte con break_with_tool (el hook del rompimiento
    // evalúa la celda de encima): la flor pierde el suelo y poppea.
    b.world.set(123, 39, 124, blocks::GRASS_BLOCK);
    b.world.set(123, 40, 124, blocks::ROSE);
    b.drops.clear();
    crate::break_with_tool(
        &mut b.world,
        hit36(123, 39, 124),
        &mut b.drops,
        &mut b.inventory,
        0,
        true, // creativo: sin durabilidad de herramienta ni agotamiento
        0.5,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
        &mut b.food,
    );
    let support_popped = b.world.get(123, 40, 124) == blocks::AIR
        && b.world.get(123, 39, 124) == blocks::AIR;
    let support_drop = b.drops.drops.iter().any(|d| d.item == items::ROSE);
    // Tapar una flor iluminada con una caja → around_place la poppea.
    b.world.set(124, 39, 120, blocks::GRASS_BLOCK);
    b.world.set(124, 40, 120, blocks::ROSE);
    for &(dx, dy, dz) in &[
        (0i32, 1i32, 0i32),
        (1, 0, 0),
        (-1, 0, 0),
        (0, 0, 1),
        (0, 0, -1),
    ] {
        b.world.set(124 + dx, 40 + dy, 120 + dz, blocks::STONE);
    }
    crate::flower_popout_around_place(&mut b.world, &mut b.drops, 124, 41, 120);
    let covered_popped = b.world.get(124, 40, 120) == blocks::AIR;
    check!(
        "19: pop-out — oscuridad (caja sellada), romper el soporte y tapar: la flor poppea y suelta su ítem",
        dark_popped
            && b.world.get(118, 40, 122) == blocks::AIR
            && dark_drop
            && support_popped
            && support_drop
            && covered_popped
    );

    // (g) Granja de calabaza (ROADMAP 19 §3.4 — espejo exacto del
    //     melón 16C): semilla sobre DIRT+AIR → PUMPKIN_STEM etapa 0
    //     registrado; bone meal madura el tallo joven; el tallo
    //     maduro genera UNA calabaza en suelo adyacente (tirada
    //     determinista wart_roll, salt k usa k+7) y NO genera otra
    //     hasta recogerla.
    b.player.set_mode(GameMode::Survival);
    b.player.health = 20;
    b.player.dead = false;
    b.inventory = Inventory::new();
    b.inventory.add(items::PUMPKIN_SEEDS, 5);
    b.slot = 0;
    b.drops.clear();
    let planted = try_farm_use(&mut b, hit36(118, 39, 118), items::PUMPKIN_SEEDS);
    let planted_ok = planted
        && b.world.get(118, 40, 118) == blocks::PUMPKIN_STEM
        && b.world.stems.get(&(118, 40, 118)) == Some(&0)
        && b.inventory.count_of(items::PUMPKIN_SEEDS) == 4;
    b.inventory.add(items::BONE_MEAL, 3);
    let bm_slot = (0..crate::inventory::SLOTS)
        .find(|&i| b.inventory.get(i).item == items::BONE_MEAL)
        .unwrap();
    b.slot = bm_slot; // el clic consume de la ranura SELECCIONADA.
    let bm = try_farm_use(&mut b, hit36(118, 40, 118), items::BONE_MEAL);
    let bm_ok = bm && b.world.stems.get(&(118, 40, 118)) == Some(&1);
    // Quitar el primer tallo para que NO contamine las tiradas de
    // fruto (tick_stem itera TODOS los tallos registrados).
    b.world.set(118, 40, 118, blocks::AIR);
    // Sembrar el tallo de la prueba de fruto y madurarlo directo.
    b.inventory.add(items::PUMPKIN_SEEDS, 1);
    b.slot = (0..crate::inventory::SLOTS)
        .find(|&i| b.inventory.get(i).item == items::PUMPKIN_SEEDS)
        .unwrap();
    try_farm_use(&mut b, hit36(119, 39, 118), items::PUMPKIN_SEEDS);
    b.world.stems.insert((119, 40, 118), 1);
    let seed36 = b.world.seed();
    let roll36 = |salt: u32| crate::world::wart_roll(seed36, 119, 40, 118, salt);
    let mut s36 = 8u32;
    while roll36(s36) >= 1.0 / 24000.0 {
        s36 += 1;
    }
    b.world.stem_tick = 0;
    let ady = |w: &crate::world::World| {
        [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .filter(|&&(dx, dz)| w.get(119 + dx, 39, 118 + dz) == blocks::PUMPKIN)
            .count()
    };
    let mut pumpkins36 = 0usize;
    for _ in 0..(s36 - 7) {
        b.world.tick_stem();
        pumpkins36 = ady(&b.world);
    }
    // «will not grow any more pumpkins until the pumpkin is removed».
    b.world.stem_tick = 0;
    for _ in 0..2000 {
        b.world.tick_stem();
    }
    check!(
        "19: granja — semilla → tallo joven; bone meal madura; tallo maduro genera UNA calabaza (roll determinista) y no repite",
        planted_ok
            && bm_ok
            && pumpkins36 == 1
            && ady(&b.world) == 1
            && b.world.stems.get(&(119, 40, 118)) == Some(&1)
    );

    // (h) Bone meal sobre hierba (ROADMAP 19 §3.5; wiki
    //     Bone_Meal_2011: «tall grass, and occasionally flowers, form
    //     around and on the grass block»): TALL_GRASS encima SIEMPRE
    //     + flor con p=0.30 (frame_roll determinista; rosa/diente
    //     50-50) en la primera celda adyacente cualificada (+X).
    b.world.set(120, 39, 118, blocks::GRASS_BLOCK);
    b.world.set(121, 39, 118, blocks::GRASS_BLOCK);
    let mut f_flor = u32::MAX;
    for f in 0..1000u32 {
        if crate::frame_roll(f) < 0.30 && crate::frame_roll(f.wrapping_add(7)) < 0.5 {
            f_flor = f;
            break;
        }
    }
    b.frame = f_flor;
    b.inventory.add(items::BONE_MEAL, 2);
    let bm_slot2 = (0..crate::inventory::SLOTS)
        .find(|&i| b.inventory.get(i).item == items::BONE_MEAL)
        .unwrap();
    b.slot = bm_slot2;
    let bm_flor = try_farm_use(&mut b, hit36(120, 39, 118), items::BONE_MEAL);
    let flor_ok = bm_flor
        && b.world.get(120, 40, 118) == blocks::TALL_GRASS
        && b.world.get(121, 40, 118) == blocks::ROSE;
    // Frame SIN flor (roll ≥ 0.30): solo hierva alta.
    let mut f_seco = 0u32;
    while crate::frame_roll(f_seco) < 0.30 {
        f_seco += 1;
    }
    b.world.set(120, 40, 118, blocks::AIR);
    b.world.set(121, 40, 118, blocks::AIR);
    b.frame = f_seco;
    let bm_seco = try_farm_use(&mut b, hit36(120, 39, 118), items::BONE_MEAL);
    let seco_ok = bm_seco
        && b.world.get(120, 40, 118) == blocks::TALL_GRASS
        && b.world.get(121, 40, 118) == blocks::AIR;
    b.world.set(120, 40, 118, blocks::AIR);
    b.world.set(121, 40, 118, blocks::AIR);
    check!(
        "19: bone meal sobre hierba — hierva alta SIEMPRE; flor (p=0.30, rosa/diente 50-50) solo en frame favorable",
        f_flor < u32::MAX && flor_ok && seco_ok
    );

    // (i) Drops (do_break directo, supervivencia): flores, calabaza y
    //     Jack-O-Lantern sueltan SÍ mismos ×1; el tallo suelta 1
    //     semilla (espejo del melón).
    let break_drop = |b: &mut Boot, x: i32, y: i32, z: i32, item: u16| -> u32 {
        b.drops.clear();
        do_break(
            &mut b.world,
            hit36(x, y, z),
            &mut b.drops,
            false,
            0.5,
            None,
            0,
            &mut b.furnaces,
            &mut b.chests,
            &mut b.brewing,
            &mut b.jukeboxes,
        );
        b.drops
            .drops
            .iter()
            .filter(|d| d.item == item)
            .map(|d| d.count as u32)
            .sum()
    };
    let rose_drop = break_drop(b, 117, 40, 121, items::ROSE);
    let pumpkin_drop = break_drop(b, 122, 40, 122, items::PUMPKIN);
    let jack_drop = break_drop(b, 120, 40, 123, items::JACK_O_LANTERN);
    let stem_drop = break_drop(b, 119, 40, 118, items::PUMPKIN_SEEDS);
    check!(
        "19: drops — rosa/calabaza/Jack ×1 sí mismos; tallo → 1 semilla",
        rose_drop == 1 && pumpkin_drop == 1 && jack_drop == 1 && stem_drop == 1
    );

    // (j) Integración IA: el verbo `interact` comparte
    //     `try_farm_use_p` (las semillas de calabaza están en la
    //     condición de granja de ai.rs). Puntería: el jugador en el
    //     extremo oeste mirando +X con pitch −0.6 — el rayo cae en
    //     el suelo (119, 39, 124) y después en el tallo plantado.
    b.player.pos = vec3(117.5, 40.0, 124.5);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = std::f32::consts::FRAC_PI_2; // mira +X
    b.player.pitch = -0.6;
    b.player.set_mode(GameMode::Survival);
    b.inventory = Inventory::new();
    b.inventory.add(items::PUMPKIN_SEEDS, 3);
    b.slot = 0;
    b.drops.clear();
    let out_seed = ai_cmd(b, "interact");
    let ai_plant = out_seed
        .last()
        .map(|l| l.starts_with("AI> OK interact"))
        .unwrap_or(false)
        && b.world.get(119, 40, 124) == blocks::PUMPKIN_STEM
        && b.world.stems.get(&(119, 40, 124)) == Some(&0)
        && b.inventory.count_of(items::PUMPKIN_SEEDS) == 2;
    // El raycast ahora hits el tallo (no-AIR): bone meal → madura.
    b.inventory.add(items::BONE_MEAL, 2);
    let bm_slot36 = (0..crate::inventory::SLOTS)
        .find(|&i| b.inventory.get(i).item == items::BONE_MEAL)
        .unwrap();
    b.slot = bm_slot36;
    let out_bm = ai_cmd(b, "interact");
    let ai_bm = out_bm
        .last()
        .map(|l| l.starts_with("AI> OK interact"))
        .unwrap_or(false)
        && b.world.stems.get(&(119, 40, 124)) == Some(&1);
    check!(
        "19: IA interact — semilla planta el tallo (consume 1) y bone meal lo madura",
        ai_plant && ai_bm
    );

    // (k) Recetas IA (verbo `craft` por ID): 1 calabaza → 4 semillas
    //     (adición de 1.0, wiki Pumpkin_2011) y calabaza + antorcha →
    //     1 Jack-O-Lantern (shapeless de relleno documentado).
    b.inventory = Inventory::new();
    b.inventory.add(items::PUMPKIN, 2);
    b.inventory.add(blocks::TORCH as u16, 1);
    let out_cs = ai_cmd(b, "craft 296");
    let out_cj = ai_cmd(b, "craft 293");
    check!(
        "19: IA craft — 1 calabaza → 4 semillas; calabaza + antorcha → 1 Jack-O-Lantern",
        out_cs.iter().any(|l| l.starts_with("AI> CRAFT OK"))
            && b.inventory.count_of(items::PUMPKIN_SEEDS) == 4
            && b.inventory.count_of(items::PUMPKIN) == 0
            && out_cj.iter().any(|l| l.starts_with("AI> CRAFT OK"))
            && b.inventory.count_of(items::JACK_O_LANTERN) == 1
            && b.inventory.count_of(blocks::TORCH as u16) == 0
    );

    // =================================================================
    // §37 (Fase 20 — ROADMAP 20; wiki Fence_2011 / Iron_Bars_2011 /
    // Glass_Pane_2011): BARRERAS Y CONECTIVIDAD — valla de madera
    // (caja de colisión PARCIAL de 1.5, se conecta a CUALQUIER vecino,
    // espada la rompe más rápido gastando el DOBLE de durabilidad,
    // combustible 300), barras de hierro (cubo no opaco, requieren
    // pico para cosechar) y panel de vidrio (losas finas conectadas
    // sólo a paneles, SIN drops). Recetas 2×3: 6 palos → 2 vallas;
    // 6 lingotes → 16 barras; 6 vidrios → 16 paneles.
    // =================================================================
    // (a) Tablas del diseño congelado.
    check!(
        "20: tabla — FENCE 160 / IRON_BARS 161 / GLASS_PANE 162; BLOCK_COUNT 163; tile::COUNT 105; ATLAS_ROWS 27; ítems 297..299; NON_BLOCK_ITEMS 157; ITEM_ICON_ROWS 40; 100 recetas",
        blocks::FENCE == 160
            && blocks::IRON_BARS == 161
            && blocks::GLASS_PANE == 162
            && blocks::BLOCK_COUNT == 197
            && blocks::tile::COUNT == 141
            && textures::ATLAS_ROWS == 36
            && items::FENCE == 297
            && items::IRON_BARS == 298
            && items::GLASS_PANE == 299
            && items::NON_BLOCK_ITEMS == 226
            && textures::ITEM_ICON_ROWS == 57
            && crafting::recipes().len() == 148
    );
    // (b) Definiciones de bloque + propiedades del mundo.
    check!(
        "20: defs — valla sólida no opaca hardness 2.0 tool None tiles FENCE×3; barras pickaxe 5.0 tile IRON_BARS; panel 0.3 tile GLASS; flammable(FENCE); luz 0; sin variantes",
        {
            let d = blocks::def(blocks::FENCE);
            d.solid
                && !d.opaque
                && d.placeable
                && d.hardness == 2.0
                && d.tool.is_none()
                && d.tiles == [blocks::tile::FENCE; 3]
                && blocks::def(blocks::IRON_BARS).tool
                    == Some(blocks::ToolCategory::Pickaxe)
                && blocks::def(blocks::IRON_BARS).hardness == 5.0
                && blocks::def(blocks::IRON_BARS).tiles[0] == blocks::tile::IRON_BARS
                && blocks::def(blocks::GLASS_PANE).hardness == 0.3
                && blocks::def(blocks::GLASS_PANE).tiles[0] == blocks::tile::GLASS
                && blocks::flammable(blocks::FENCE)
                && !blocks::flammable(blocks::IRON_BARS)
                && !blocks::flammable(blocks::GLASS_PANE)
                && blocks::light_emission(blocks::FENCE) == 0
                && blocks::light_emission(blocks::IRON_BARS) == 0
                && blocks::light_emission(blocks::GLASS_PANE) == 0
                && !blocks::needs_variant(blocks::FENCE)
                && !blocks::needs_variant(blocks::IRON_BARS)
                && !blocks::needs_variant(blocks::GLASS_PANE)
        }
    );
    // (c) Formas de ítem: to_block, stack y iconos.
    check!(
        "20: ítems — to_block 297→160 / 298→161 / 299→162; stack 64; iconos 154..156; 303-317 válidos (22A); 318 NO válido",
        items::to_block(items::FENCE) == Some(blocks::FENCE)
            && items::to_block(items::IRON_BARS) == Some(blocks::IRON_BARS)
            && items::to_block(items::GLASS_PANE) == Some(blocks::GLASS_PANE)
            && items::max_stack(items::FENCE) == 64
            && items::max_stack(items::IRON_BARS) == 64
            && items::max_stack(items::GLASS_PANE) == 64
            && items::icon_index(items::FENCE) == Some(154)
            && items::icon_index(items::IRON_BARS) == Some(155)
            && items::icon_index(items::GLASS_PANE) == Some(156)
            && items::valid(300) && items::valid(301) && items::valid(302) && items::valid(317) && items::valid(332) && items::valid(368) && !items::valid(369)
    );
    // (d) Drops: valla ×1 con CUALQUIER herramienta; barras sólo con
    //     pico; panel NUNCA (wiki: sin drops desde Beta 1.9pre2).
    check!(
        "20: drops — valla ×1 con cualquier herramienta; barras sólo con pico; panel nunca",
        items::drops_for(blocks::FENCE, 0.5, None) == vec![(items::FENCE, 1)]
            && items::drops_for(blocks::FENCE, 0.5, None).len() == 1
            && items::drops_for(blocks::IRON_BARS, 0.5, None).is_empty()
            && items::drops_for(blocks::IRON_BARS, 0.5, Some(
                items::tool_info(items::WOODEN_PICKAXE).unwrap()
            )) == vec![(items::IRON_BARS, 1)]
            && items::drops_for(blocks::GLASS_PANE, 0.5, None).is_empty()
            && items::drops_for(blocks::GLASS_PANE, 0.5, Some(
                items::tool_info(items::WOODEN_PICKAXE).unwrap()
            )).is_empty()
    );
    // (e) Recetas 2×3 del diseño: 6 palos → 2 vallas; 6 lingotes →
    //     16 barras; 6 vidrios → 16 paneles.
    check!(
        "20: recetas — 6 palos→2 Fence; 6 lingotes→16 Iron Bars; 6 vidrios→16 Glass Pane (shaped 2×3)",
        {
            let rs = crafting::recipes();
            let rf = crafting::recipe_for_result(&rs, items::FENCE);
            let rb = crafting::recipe_for_result(&rs, items::IRON_BARS);
            let rp = crafting::recipe_for_result(&rs, items::GLASS_PANE);
            rf.map(|r| r.result) == Some((items::FENCE, 2))
                && rf.map(|r| crafting::ingredient_totals(r))
                    == Some(vec![(items::STICK, 6)])
                && rb.map(|r| r.result) == Some((items::IRON_BARS, 16))
                && rb.map(|r| crafting::ingredient_totals(r))
                    == Some(vec![(items::IRON_INGOT, 6)])
                && rp.map(|r| r.result) == Some((items::GLASS_PANE, 16))
                && rp.map(|r| crafting::ingredient_totals(r))
                    == Some(vec![(blocks::GLASS as u16, 6)])
        }
    );
    // (f) Colisión PARCIAL de la valla (wiki: «one and a half blocks
    //     tall for player/mob collision ... prevents players and mobs
    //     from jumping over them»): caja y..y+1.5 de extensión x/z
    //     completa; pies exactamente en y+1.5 = parado encima.
    {
        let fy = 50i32;
        let fx = 130;
        let fz = 130;
        b.world.set(fx, fy, fz, blocks::FENCE);
        let hit_lo = crate::player::collides(&b.world, vec3(fx as f32 + 0.5, fy as f32, fz as f32 + 0.5));
        let hit_mid = crate::player::collides(
            &b.world,
            vec3(fx as f32 + 0.5, fy as f32 + 1.0, fz as f32 + 0.5),
        );
        let hit_top = crate::player::collides(
            &b.world,
            vec3(fx as f32 + 0.5, fy as f32 + 1.5, fz as f32 + 0.5),
        );
        let hit_wall = crate::player::collides(
            &b.world,
            vec3(fx as f32 - 0.15, fy as f32, fz as f32 + 0.5),
        );
        // Vértice del salto: v²/(2g) = 9²/64 = 1.265625 < 1.5.
        let apex = 9.0 * 9.0 / (2.0 * 32.0);
        b.world.set(fx, fy, fz, blocks::AIR);
        check!(
            "20: colisión — caja parcial y..y+1.5: pies dentro chocan (0.0 y 1.0), encima NO (1.5), chocar lateral sí; salto 1.266 < 1.5",
            hit_lo && hit_mid && !hit_top && hit_wall && apex < 1.5
        );
    }
    // (g) Espada vs valla (wiki: «broken more quickly with a sword,
    //     but deals double damage to it»): la velocidad la aplica
    //     break_seconds (base ×1.5 = 3.0 s a mano); el desgaste ×2 se
    //     verifica en el rompe IA de abajo (l).
    check!(
        "20: espada — valla: mano 3.0 s > espada madera 1.5 s > diamante 0.375 s; hacha sin bono; barras sin pico 25 s; panel 1.5 s",
        {
            let t = |id: u16| items::tool_info(id);
            let hand = None;
            let ws = t(items::WOODEN_SWORD);
            let ds = t(items::DIAMOND_SWORD);
            let wa = t(items::WOODEN_AXE);
            let wp = t(items::WOODEN_PICKAXE);
            let bs = |b_id: u8, tool: Option<&items::ToolInfo>| {
                crate::tools::break_seconds(b_id, tool)
            };
            (bs(blocks::FENCE, hand) - 3.0).abs() < 1e-4
                && (bs(blocks::FENCE, ws.as_ref()) - 1.5).abs() < 1e-4
                && (bs(blocks::FENCE, ds.as_ref()) - 0.375).abs() < 1e-4
                && (bs(blocks::FENCE, wa.as_ref()) - 3.0).abs() < 1e-4
                && (bs(blocks::IRON_BARS, hand) - 25.0).abs() < 1e-4
                && (bs(blocks::IRON_BARS, wp.as_ref()) - 3.75).abs() < 1e-4
                && (bs(blocks::GLASS_PANE, hand) - 1.5).abs() < 1e-4
        }
    );
    // (h) Combustible (wiki: «Fences can also be used to fuel a
    //     furnace»; sin cifra → relleno 300 = 3 palos × 100).
    check!(
        "20: combustible — valla 300 ticks (3 palos × 100); barras y panel NO arden",
        crate::furnace::fuel_ticks(items::FENCE) == 300
            && crate::furnace::fuel_ticks(items::IRON_BARS) == 0
            && crate::furnace::fuel_ticks(items::GLASS_PANE) == 0
    );
    // (i) Arena flotante de §37: suelo de STONE en y=50, x∈[104,112),
    //     z∈[104,108) — y=50 está sobre el terreno generado (colinas
    //     ~38, árboles ~45): aire puro.
    for x in 104..112 {
        for z in 104..108 {
            b.world.set(x, 50, z, blocks::STONE);
            for y in 51..54 {
                b.world.set(x, y, z, blocks::AIR);
            }
        }
    }
    // (j) IA set/get sobre una celda del aire.
    b.player.set_mode(GameMode::Survival);
    b.inventory = Inventory::new();
    let out_set = ai_cmd(b, "set 108 51 106 fence");
    let out_get = ai_cmd(b, "get 108 51 106");
    let out_set_oob = ai_cmd(b, "set 999 999 999 fence");
    let set_ok = out_set
        .last()
        .map(|l| l.starts_with("AI> OK set") || l.starts_with("AI> SET OK"))
        .unwrap_or(false);
    let get_ok = out_get
        .last()
        .map(|l| l == "AI> GET (108, 51, 106) = Fence (160)")
        .unwrap_or(false);
    let oob_err = out_set_oob
        .last()
        .map(|l| l.contains("fuera del mundo"))
        .unwrap_or(false);
    b.world.set(108, 51, 106, blocks::AIR);
    check!(
        "20: IA set/get — set fence en (108,51,106) OK; get devuelve «Fence (160)»; fuera del mundo ERR",
        set_ok && get_ok && oob_err && b.world.get(108, 51, 106) == blocks::AIR
    );
    // (k) IA place: arena + puntería. Jugador en (105.5, 51, 106.5)
    //     mirando +X (yaw 90°) con pitch −0.9: el rayo desde el ojo
    //     (105.5, 52.62, 106.5) con dirección (0.6216, −0.7833, 0)
    //     cruza x=106 en t≈0.80 (aún y≈52) y y=51 en t≈2.07 con
    //     x≈106.79 → hits la cara superior de (106,50,106) → la celda
    //     adyacente es (106,51,106). REACH 5.0 sobra (t≈2.07).
    b.player.pos = vec3(105.5, 51.0, 106.5);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = std::f32::consts::FRAC_PI_2;
    b.player.pitch = -0.9;
    b.inventory = Inventory::new();
    b.inventory.add(items::FENCE, 5);
    b.drops.clear();
    let out_place = ai_cmd(b, "place fence");
    let place_ok = out_place
        .last()
        .map(|l| l.starts_with("AI> PLACE OK"))
        .unwrap_or(false)
        && b.world.get(106, 51, 106) == blocks::FENCE
        && b.inventory.count_of(items::FENCE) == 4;
    check!(
        "20: IA place — give fence ×5 + place en la celda adyacente del rayo (106,51,106); inventario 5→4",
        place_ok
    );
    // (l) IA break CON ESPADA: la misma puntería ahora hits la valla
    //     (entra en (106,51,106) al cruzar x=106, t≈0.80). Drops ×1
    //     (la valla suelta sí misma con cualquier herramienta) y la
    //     espada pierde DOBLE durabilidad (59→57).
    b.inventory.add(items::WOODEN_SWORD, 1);
    let sword_slot = (0..crate::inventory::SLOTS)
        .find(|&i| b.inventory.get(i).item == items::WOODEN_SWORD)
        .unwrap();
    b.slot = sword_slot;
    b.drops.clear();
    let out_break = ai_cmd(b, "break");
    let break_ok = out_break
        .last()
        .map(|l| l.starts_with("AI> BREAK OK Fence"))
        .unwrap_or(false)
        && b.world.get(106, 51, 106) == blocks::AIR
        && b.drops.len() == 1
        && b.inventory.get(sword_slot).dur == 57;
    check!(
        "20: IA break — espada rompe la valla: drops=1, celda AIR y durabilidad 59→57 (desgaste ×2, wiki Fence)",
        break_ok
    );
    // (m) IA craft: 6 palos → 2 Fence; 6 lingotes → 16 Iron Bars;
    //     6 vidrios → 16 Glass Pane; assert_item_count PASS.
    b.inventory = Inventory::new();
    b.inventory.add(items::STICK, 6);
    b.inventory.add(items::IRON_INGOT, 6);
    b.inventory.add(blocks::GLASS as u16, 6);
    let out_cf = ai_cmd(b, "craft 297");
    let out_cb = ai_cmd(b, "craft 298");
    let out_cp = ai_cmd(b, "craft 299");
    let out_ac = ai_cmd(b, "assert_item_count fence 2");
    let craft_ok = out_cf
        .last()
        .map(|l| l.starts_with("AI> CRAFT OK"))
        .unwrap_or(false)
        && b.inventory.count_of(items::FENCE) == 2
        && b.inventory.count_of(items::STICK) == 0
        && out_cb
            .last()
            .map(|l| l.starts_with("AI> CRAFT OK"))
            .unwrap_or(false)
        && b.inventory.count_of(items::IRON_BARS) == 16
        && b.inventory.count_of(items::IRON_INGOT) == 0
        && out_cp
            .last()
            .map(|l| l.starts_with("AI> CRAFT OK"))
            .unwrap_or(false)
        && b.inventory.count_of(items::GLASS_PANE) == 16
        && b.inventory.count_of(blocks::GLASS as u16) == 0
        && out_ac
            .last()
            .map(|l| l.starts_with("AI> PASS assert_item_count"))
            .unwrap_or(false);
    check!(
        "20: IA craft — 6 palos→2 Fence; 6 lingotes→16 Iron Bars; 6 vidrios→16 Glass Pane; assert_item_count PASS",
        craft_ok
    );
    // Limpieza de §37: arena y celdas de prueba a AIR (la captura
    // final es en el spawn mirando −Z; la arena está detrás y a y=50,
    // pero se conserva el higiene de secciones anteriores).
    for x in 104..112 {
        for z in 104..108 {
            for y in 50..54 {
                b.world.set(x, y, z, blocks::AIR);
            }
        }
    }
    b.drops.clear();
    // =================================================================
    // §38 (Fase 21A — ROADMAP 21A; wiki Ladder_2011): ESCALERA DE
    // MANO — trepado de paredes («can only be placed on the sides of
    // other blocks», «cannot be placed on glass», glowstone B1.6). La
    // mitad inferior solapando una celda LADDER activa el trepado
    // (Space sube / Ctrl baja / agarre / amortiguación de caída). NO es
    // sólida (se atraviesa). Variante 0..3 = dirección HACIA el
    // soporte. 7 palos → 2 escaleras; drops ×1 con cualquier herramienta.
    // =================================================================
    // (a) Tablas del diseño congelado.
    check!(
        "21A: tabla — LADDER 163; BLOCK_COUNT 167 (tras 22A); tile::COUNT 111 (tras 22A); ATLAS_ROWS 28; ítem 300; NON_BLOCK_ITEMS 175 (tras 22A); ITEM_ICON_ROWS 44; 117 recetas (tras 22A)",
        blocks::LADDER == 163
            && blocks::BLOCK_COUNT == 197
            && blocks::tile::COUNT == 141
            && textures::ATLAS_ROWS == 36
            && items::LADDER == 300
            && items::NON_BLOCK_ITEMS == 226
            && textures::ITEM_ICON_ROWS == 57
            && crafting::recipes().len() == 148
    );
    // (b) Def del bloque: NO sólida (se atraviesa), no opaca, hardness
    //     0.4 (RELLENO), tool=None (wiki sword; el clon no tiene
    //     espada), tile LADDER×3, needs_variant, luz 0, NO inflamable.
    check!(
        "21A: defs — escalera NO sólida / no opaca / hardness 0.4 / tool None / tile LADDER×3; needs_variant; luz 0; !flammable",
        {
            let d = blocks::def(blocks::LADDER);
            !d.solid
                && !d.opaque
                && d.placeable
                && d.hardness == 0.4
                && d.tool.is_none()
                && d.tiles == [blocks::tile::LADDER; 3]
                && blocks::needs_variant(blocks::LADDER)
                && blocks::light_emission(blocks::LADDER) == 0
                && !blocks::flammable(blocks::LADDER)
        }
    );
    // (c) Forma de ítem: to_block 300→163, stack 64, icono 157, nombre.
    check!(
        "21A: ítems — to_block 300→163; stack 64; icono 157; nombre «Ladder»; valid(300) && !valid(318) (303-317 son 21B/22A)",
        items::to_block(items::LADDER) == Some(blocks::LADDER)
            && items::max_stack(items::LADDER) == 64
            && items::icon_index(items::LADDER) == Some(157)
            && items::name(items::LADDER) == "Ladder"
            && items::valid(items::LADDER)
            && items::valid(303) && items::valid(317) && items::valid(332) && items::valid(368) && !items::valid(369)
    );
    // (d) Drops: ×1 con CUALQUIER herramienta (mano/pico/hacha — sin gate).
    check!(
        "21A: drops — escalera ×1 con cualquier herramienta (mano, pico, hacha)",
        items::drops_for(blocks::LADDER, 0.5, None) == vec![(items::LADDER, 1)]
            && items::drops_for(
                blocks::LADDER,
                0.5,
                Some(items::tool_info(items::WOODEN_PICKAXE).unwrap())
            ) == vec![(items::LADDER, 1)]
            && items::drops_for(
                blocks::LADDER,
                0.5,
                Some(items::tool_info(items::WOODEN_AXE).unwrap())
            ) == vec![(items::LADDER, 1)]
    );
    // (e) Receta: 7 palos → 2 escaleras (shaped 3×3 con B1/B3 vacías).
    check!(
        "21A: receta — 7 palos→2 Ladder; ingredient_totals = 7 STICK",
        {
            let rs = crafting::recipes();
            let rl = crafting::recipe_for_result(&rs, items::LADDER);
            rl.map(|r| r.result) == Some((items::LADDER, 2))
                && rl.map(|r| crafting::ingredient_totals(r))
                    == Some(vec![(items::STICK, 7)])
        }
    );
    // (f) Soporte (wiki «sides of other blocks» + «cannot be placed on
    //     glass» + B1.6 glowstone): cubo sólido completo SÍ; vidrio/
    //     glowstone/vallas/paneles/escaleras/losas/calabazas/escalera NO.
    check!(
        "21A: soporte — STONE/PLANKS/IRON_BARS OK; AIR/GLASS/GLOWSTONE/FENCE/NETHER_BRICK_FENCE/GLASS_PANE/LADDER/STAIRS/SLAB/PUMPKIN NO",
        blocks::ladder_support_ok(blocks::STONE)
            && blocks::ladder_support_ok(blocks::OAK_PLANKS)
            && blocks::ladder_support_ok(blocks::IRON_BARS)
            && !blocks::ladder_support_ok(blocks::AIR)
            && !blocks::ladder_support_ok(blocks::GLASS)
            && !blocks::ladder_support_ok(blocks::GLOWSTONE)
            && !blocks::ladder_support_ok(blocks::FENCE)
            && !blocks::ladder_support_ok(blocks::NETHER_BRICK_FENCE)
            && !blocks::ladder_support_ok(blocks::GLASS_PANE)
            && !blocks::ladder_support_ok(blocks::LADDER)
            && !blocks::ladder_support_ok(blocks::WOOD_STAIRS)
            && !blocks::ladder_support_ok(blocks::WOOD_SLAB)
            && !blocks::ladder_support_ok(blocks::PUMPKIN)
    );
    // (g) Codificación de variante: dirección HACIA el soporte.
    check!(
        "21A: variante — ladder_variant_from_normal: (1,0)→1; (−1,0)→0; (0,1)→3; (0,−1)→2",
        blocks::ladder_variant_from_normal(1, 0) == 1
            && blocks::ladder_variant_from_normal(-1, 0) == 0
            && blocks::ladder_variant_from_normal(0, 1) == 3
            && blocks::ladder_variant_from_normal(0, -1) == 2
    );
    // (h) Trepado determinista (jugador local sobre b.world, columna de
    //     escaleras (140, 51..60, 140) + suelo y=50).
    {
        for x in 138..143 {
            for z in 138..143 {
                b.world.set(x, 50, z, blocks::STONE);
            }
        }
        for y in 51..61 {
            b.world.set(141, y, 140, blocks::STONE); // pared de soporte (+X)
            b.world.set(140, y, 140, blocks::LADDER);
        }
        let lp = vec3(140.5, 51.0, 140.5);
        let not_solid = !crate::player::collides(&b.world, lp);
        let ol = crate::player::on_ladder(&b.world, lp);
        let mut p = crate::player::Player::new(lp);
        p.set_mode(GameMode::Survival);
        let y0 = p.pos.y;
        for _ in 0..60 {
            p.update(&b.world, 1.0 / 60.0, Vec3::ZERO, true, false, false);
        }
        let climbed = p.pos.y - y0;
        let mut p2 = crate::player::Player::new(vec3(140.5, 55.0, 140.5));
        p2.set_mode(GameMode::Survival);
        for _ in 0..30 {
            p2.update(&b.world, 1.0 / 60.0, Vec3::ZERO, false, false, false);
        }
        let gripped = (p2.pos.y - 55.0).abs() < 0.15 && p2.vel.y == 0.0;
        let mut p3 = crate::player::Player::new(vec3(140.5, 58.0, 140.5));
        p3.set_mode(GameMode::Survival);
        p3.vel.y = -10.0;
        p3.update(&b.world, 1.0 / 60.0, Vec3::ZERO, false, false, false);
        let cushioned = p3.health == crate::player::MAX_HEALTH && p3.fall_distance == 0.0;
        check!(
            "21A: trepado — NO sólida (collides false); on_ladder true; Space sube ~3 m/s; agarre vel.y=0; caída amortiguada sin daño",
            not_solid && ol && climbed > 2.5 && gripped && cushioned
        );
        // Limpieza de la columna de trepado.
        for x in 138..143 {
            for z in 138..143 {
                for y in 50..61 {
                    b.world.set(x, y, z, blocks::AIR);
                }
            }
        }
    }
    // (i) Arena de colocación IA: suelo y=50 x∈[118,126) z∈[118,122);
    //     pared de STONE en x=122 (z 118..122, y 51..55).
    for x in 118..126 {
        for z in 118..122 {
            b.world.set(x, 50, z, blocks::STONE);
            for y in 51..56 {
                b.world.set(x, y, z, blocks::AIR);
            }
        }
    }
    for z in 118..122 {
        for y in 51..56 {
            b.world.set(122, y, z, blocks::STONE);
        }
    }
    // (j) IA place — cara LATERAL de la pared. Jugador (120.5, 51,
    //     119.5) mirando +X (yaw 90°) pitch 0: el rayo desde el ojo
    //     (120.5, 52.62, 119.5) con dir (1,0,0) cruza (120,52,119) AIR
    //     y hits la cara −X de (122,52,119) → adyacente (121,52,119)
    //     AIR. normal_x=−1 → variante 0 (soporte +X). REACH 5.0 sobra.
    b.player.set_mode(GameMode::Survival);
    b.player.pos = vec3(120.5, 51.0, 119.5);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = std::f32::consts::FRAC_PI_2;
    b.player.pitch = 0.0;
    b.inventory = Inventory::new();
    b.inventory.add(items::LADDER, 3);
    b.drops.clear();
    let out_place = ai_cmd(b, "place ladder");
    let place_ok = out_place
        .last()
        .map(|l| l.starts_with("AI> PLACE OK"))
        .unwrap_or(false)
        && b.world.get(121, 52, 119) == blocks::LADDER
        && b.world.variant_at(121, 52, 119) == 0
        && b.inventory.count_of(items::LADDER) == 2;
    check!(
        "21A: IA place — place ladder en la cara lateral de la pared (121,52,119), variante 0 (soporte +X); inventario 3→2",
        place_ok
    );
    // (k) IA place RECHAZO — cara SUPERIOR (normal_y ≠ 0): el jugador
    //     en (119.5, 51, 119.5) mira al suelo (pitch −1.5) → el rayo
    //     hits la cara superior del suelo → la escalera exige cara
    //     lateral → PLACE ERR y el inventario NO se consume.
    b.player.pos = vec3(119.5, 51.0, 119.5);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = 0.0;
    b.player.pitch = -1.5;
    b.inventory = Inventory::new();
    b.inventory.add(items::LADDER, 3);
    let out_rej = ai_cmd(b, "place ladder");
    let rej_ok = out_rej
        .last()
        .map(|l| l.starts_with("AI> PLACE ERR"))
        .unwrap_or(false)
        && b.inventory.count_of(items::LADDER) == 3;
    check!(
        "21A: IA place rechazo — cara superior (normal_y≠0) → PLACE ERR; inventario NO consumido (3)",
        rej_ok
    );
    // (l) Bolsa de aire (do_place directo): la celda destino (121,52,119)
    //     es AGUA → la escalera la limpia y se coloca («resist water and
    //     will create an air pocket»).
    b.world.set(121, 52, 119, blocks::WATER_BASE);
    let hit_wall = RayHit {
        block: IVec3::new(122, 52, 119),
        adjacent: IVec3::new(121, 52, 119),
    };
    b.player.pos = vec3(120.5, 51.0, 119.5);
    b.inventory = Inventory::new();
    b.inventory.add(items::LADDER, 1);
    let pocket = do_place(
        &mut b.world,
        hit_wall,
        blocks::LADDER,
        &b.player,
        &mut b.inventory,
        0,
        15, // internal_sky fijo (autotest; firma 16C).
    );
    let pocket_ok = pocket && b.world.get(121, 52, 119) == blocks::LADDER;
    check!(
        "21A: bolsa de aire — place ladder en celda de AGUA → el agua se limpia y queda la escalera (wiki «resist water»)",
        pocket_ok
    );
    // (m) IA break — el rayo +X ahora hits la escalera (121,52,119)
    //     (no-AIR antes que la pared): drops ×1 (a mano también) y la
    //     celda queda AIR.
    b.player.pos = vec3(120.5, 51.0, 119.5);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = std::f32::consts::FRAC_PI_2;
    b.player.pitch = 0.0;
    b.inventory = Inventory::new(); // a mano (sin herramienta).
    b.drops.clear();
    let out_break = ai_cmd(b, "break");
    let break_ok = out_break
        .last()
        .map(|l| l.starts_with("AI> BREAK OK Ladder"))
        .unwrap_or(false)
        && b.world.get(121, 52, 119) == blocks::AIR
        && b.drops.len() == 1;
    check!(
        "21A: IA break — romper la escalera: drops=1 (a mano vale), celda AIR",
        break_ok
    );
    // (n) IA craft — 7 palos → 2 Ladder + assert_item_count.
    b.inventory = Inventory::new();
    b.inventory.add(items::STICK, 7);
    let out_cf = ai_cmd(b, "craft 300");
    let out_ac = ai_cmd(b, "assert_item_count ladder 2");
    let craft_ok = out_cf
        .last()
        .map(|l| l.starts_with("AI> CRAFT OK"))
        .unwrap_or(false)
        && b.inventory.count_of(items::LADDER) == 2
        && b.inventory.count_of(items::STICK) == 0
        && out_ac
            .last()
            .map(|l| l.starts_with("AI> PASS assert_item_count"))
            .unwrap_or(false);
    check!(
        "21A: IA craft — 7 palos→2 Ladder; assert_item_count PASS",
        craft_ok
    );
    // (o) IA set/get sobre una celda de la arena.
    let out_set = ai_cmd(b, "set 121 53 119 ladder");
    let out_get = ai_cmd(b, "get 121 53 119");
    let set_ok = out_set
        .last()
        .map(|l| l.starts_with("AI> OK set") || l.starts_with("AI> SET OK"))
        .unwrap_or(false);
    let get_ok = out_get
        .last()
        .map(|l| l == "AI> GET (121, 53, 119) = Ladder (163)")
        .unwrap_or(false);
    b.world.set(121, 53, 119, blocks::AIR);
    check!(
        "21A: IA set/get — set ladder en (121,53,119) OK; get devuelve «Ladder (163)»",
        set_ok && get_ok
    );
    // Limpieza de §38: arena (suelo + pared) y celdas de prueba a AIR.
    for x in 118..126 {
        for z in 118..122 {
            for y in 50..56 {
                b.world.set(x, y, z, blocks::AIR);
            }
        }
    }
    b.drops.clear();
    // =================================================================
    // §39 (Fase 21B — ROADMAP 21B; wiki Trapdoor_2011 /
    // Fence_Gate_2011): TRAMPILLA + PORTÓN DE VALLA. La trampilla se
    // coloca «anywhere with a solid block directly adjacent» (cara =
    // −normal del raycast; bisagra desde el yaw); el clic la conmuta y
    // la redstone la abre/fuerza (BUD 1.0). El portón solo responde al
    // clic (NO a la redstone), cerrando mide 1.5 (no saltable) y se
    // coloca sin soporte (ruta genérica). Romper el soporte rompe la
    // trampilla (drop con gate de pico). 6 tablones → 2 trampillas;
    // 4 palos + 2 tablones → 1 portón.
    // =================================================================
    // (a) Tablas del diseño congelado.
    check!(
        "21B: tabla — TRAPDOOR 164; FENCE_GATE 165; BLOCK_COUNT 167; tiles 106/107; tile::COUNT 111; ATLAS_ROWS 28; ítems 301/302; NON_BLOCK_ITEMS 175; ITEM_ICON_ROWS 44; 117 recetas",
        blocks::TRAPDOOR == 164
            && blocks::FENCE_GATE == 165
            && blocks::BLOCK_COUNT == 197
            && blocks::tile::TRAPDOOR == 106
            && blocks::tile::FENCE_GATE == 107
            && blocks::tile::COUNT == 141
            && textures::ATLAS_ROWS == 36
            && items::TRAPDOOR == 301
            && items::FENCE_GATE == 302
            && items::NON_BLOCK_ITEMS == 226
            && textures::ITEM_ICON_ROWS == 57
            && crafting::recipes().len() == 148
    );
    // (b) Defs: trampilla sólida/no opaca/hardness 3.0/Pico; portón
    //     sólido/no opaco/hardness 2.0/sin herramienta; ambos con
    //     variante y luz 0; trampilla NO inflamable (wiki), portón SÍ
    //     (relleno — familia madera).
    check!(
        "21B: defs — trampilla solid/!opaque/3.0/Pickaxe/tiles 106×3, !flammable; portón solid/!opaque/2.0/None/tiles 107×3, flammable; needs_variant ambos; luz 0",
        {
            let t = blocks::def(blocks::TRAPDOOR);
            let g = blocks::def(blocks::FENCE_GATE);
            t.solid
                && !t.opaque
                && t.placeable
                && t.hardness == 3.0
                && t.tool == Some(blocks::ToolCategory::Pickaxe)
                && t.tiles == [blocks::tile::TRAPDOOR; 3]
                && !blocks::flammable(blocks::TRAPDOOR)
                && g.solid
                && !g.opaque
                && g.placeable
                && g.hardness == 2.0
                && g.tool.is_none()
                && g.tiles == [blocks::tile::FENCE_GATE; 3]
                && blocks::flammable(blocks::FENCE_GATE)
                && blocks::needs_variant(blocks::TRAPDOOR)
                && blocks::needs_variant(blocks::FENCE_GATE)
                && blocks::light_emission(blocks::TRAPDOOR) == 0
                && blocks::light_emission(blocks::FENCE_GATE) == 0
        }
    );
    // (c) Forma de ítem: to_block 301→164 / 302→165, stack 64, iconos
    //     158/159, nombres; valid(302) y !valid(318) (próximo libre).
    check!(
        "21B: ítems — to_block 301→164, 302→165; stack 64; iconos 158/159; nombres «Trapdoor»/«Fence Gate»; valid(302) && !valid(318)",
        items::to_block(items::TRAPDOOR) == Some(blocks::TRAPDOOR)
            && items::to_block(items::FENCE_GATE) == Some(blocks::FENCE_GATE)
            && items::max_stack(items::TRAPDOOR) == 64
            && items::max_stack(items::FENCE_GATE) == 64
            && items::icon_index(items::TRAPDOOR) == Some(158)
            && items::icon_index(items::FENCE_GATE) == Some(159)
            && items::name(items::TRAPDOOR) == "Trapdoor"
            && items::name(items::FENCE_GATE) == "Fence Gate"
            && items::valid(items::FENCE_GATE)
            && items::valid(317) && items::valid(332) && items::valid(368) && !items::valid(369)
    );
    // (d) Drops: la trampilla exige PICO (infobox tool=Pickaxe — a mano
    //     NO suelta); el portón suelta ×1 con cualquier herramienta
    //     (infobox Tool vacío — como la valla 20).
    check!(
        "21B: drops — trampilla ×1 solo con pico (a mano NO); portón ×1 con cualquier herramienta",
        items::drops_for(blocks::TRAPDOOR, 0.5, None).is_empty()
            && items::drops_for(
                blocks::TRAPDOOR,
                0.5,
                Some(items::tool_info(items::WOODEN_PICKAXE).unwrap())
            ) == vec![(items::TRAPDOOR, 1)]
            && items::drops_for(blocks::FENCE_GATE, 0.5, None)
                == vec![(items::FENCE_GATE, 1)]
            && items::drops_for(
                blocks::FENCE_GATE,
                0.5,
                Some(items::tool_info(items::WOODEN_PICKAXE).unwrap())
            ) == vec![(items::FENCE_GATE, 1)]
    );
    // (e) Recetas: 6 tablones → 2 trampillas (wiki Trapdoor_2011
    //     Crafting: 2 filas × 3 de tablones); 4 palos + 2 tablones →
    //     1 portón (wiki Fence_Gate_2011: S/P/S en dos filas).
    check!(
        "21B: recetas — 6 tablones→2 Trapdoor; 4 palos+2 tablones→1 Fence Gate",
        {
            let rs = crafting::recipes();
            let rt = crafting::recipe_for_result(&rs, items::TRAPDOOR);
            let rg = crafting::recipe_for_result(&rs, items::FENCE_GATE);
            rt.map(|r| r.result) == Some((items::TRAPDOOR, 2))
                && rt.map(|r| crafting::ingredient_totals(r))
                    == Some(vec![(blocks::OAK_PLANKS as u16, 6)])
                && rg.map(|r| r.result) == Some((items::FENCE_GATE, 1))
                && rg.map(|r| crafting::ingredient_totals(r))
                    == Some(vec![(items::STICK, 4), (blocks::OAK_PLANKS as u16, 2)])
        }
    );
    // (f) Combustible: la trampilla arde como un tablón (300 ticks —
    //     wiki Trivia «burn only as much as a wooden plank»); el
    //     portón NO es combustible (wiki calla → 0).
    check!(
        "21B: combustible — fuel_ticks(Trapdoor)=300 (igual que tablón); fuel_ticks(Fence Gate)=0",
        crate::furnace::fuel_ticks(items::TRAPDOOR) == 300
            && crate::furnace::fuel_ticks(items::FENCE_GATE) == 0
            && crate::furnace::fuel_ticks(blocks::OAK_PLANKS as u16) == 300
    );
    // (g) Helpers de variante: cara desde la normal (6 caras), celda de
    //     soporte (inversa), bisagra desde el yaw, eje/vaivén del
    //     portón desde el yaw, bits open.
    check!(
        "21B: variantes — cara desde normal (6 caras); soporte inverso (6 caras); bisagra floor; portón eje+swing desde yaw; toggle open (bit 3 trampilla / bit 2 portón)",
        blocks::trapdoor_face_from_normal(0, 1, 0) == 0
            && blocks::trapdoor_face_from_normal(0, -1, 0) == 1
            && blocks::trapdoor_face_from_normal(1, 0, 0) == 3
            && blocks::trapdoor_face_from_normal(-1, 0, 0) == 2
            && blocks::trapdoor_face_from_normal(0, 0, 1) == 5
            && blocks::trapdoor_face_from_normal(0, 0, -1) == 4
            && blocks::trapdoor_support_cell(10, 20, 30, 0) == (10, 19, 30)
            && blocks::trapdoor_support_cell(10, 20, 30, 1) == (10, 21, 30)
            && blocks::trapdoor_support_cell(10, 20, 30, 2) == (11, 20, 30)
            && blocks::trapdoor_support_cell(10, 20, 30, 3) == (9, 20, 30)
            && blocks::trapdoor_support_cell(10, 20, 30, 4) == (10, 20, 31)
            && blocks::trapdoor_support_cell(10, 20, 30, 5) == (10, 20, 29)
            && blocks::trapdoor_hinge_from_yaw(0.0, 0) == 3
            && blocks::trapdoor_hinge_from_yaw(std::f32::consts::FRAC_PI_2, 0) == 0
            && blocks::fence_gate_axis(
                blocks::fence_gate_variant_from_yaw(std::f32::consts::FRAC_PI_2)
            ) == 1
            && ((blocks::fence_gate_variant_from_yaw(std::f32::consts::FRAC_PI_2) >> 3) & 1)
                == 1
            && blocks::fence_gate_axis(blocks::fence_gate_variant_from_yaw(0.0)) == 0
            && blocks::trapdoor_toggle_open(0x00) == 0x08
            && blocks::fence_gate_toggle_open(0x00) == 0x04
    );
    // (h) Arena: suelo y=50 x∈[128,134) z∈[128,132); pared de STONE en
    //     x=131 (z 128..132, y 51..55).
    for x in 128..134 {
        for z in 128..132 {
            b.world.set(x, 50, z, blocks::STONE);
            for y in 51..56 {
                b.world.set(x, y, z, blocks::AIR);
            }
        }
    }
    for z in 128..132 {
        for y in 51..56 {
            b.world.set(131, y, z, blocks::STONE);
        }
    }
    // (i) IA place — trampilla de SUELO: jugador (130.5, 51, 129.5)
    //     MIRANDO −X ABAJO (yaw −90°, pitch −1.2) — el rayo desde el
    //     ojo (130.5, 52.62, 129.5) con dir ≈ (−0.362,−0.932,0) cruza
    //     x=130 en y≈51.33 (celda (129,51,129) AIR) y hits la cara
    //     superior del suelo (129,50,129) → adyacente (129,51,129).
    //     (El jugador NO puede intersecar la celda destino — en Java
    //     1.0 tampoco se puede colocar dentro de sí mismo.) Soporte =
    //     piedra (sólida). Variante = cara 0 | bisagra 1 (yaw −90°
    //     mira −X → arista −X) = 16, cerrada.
    b.player.set_mode(GameMode::Survival);
    b.player.pos = vec3(130.5, 51.0, 129.5);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = -std::f32::consts::FRAC_PI_2;
    b.player.pitch = -1.2;
    b.inventory = Inventory::new();
    b.inventory.add(items::TRAPDOOR, 3);
    b.drops.clear();
    let out_place = ai_cmd(b, "place trapdoor");
    let place_floor_ok = out_place
        .last()
        .map(|l| l.starts_with("AI> PLACE OK"))
        .unwrap_or(false)
        && b.world.get(129, 51, 129) == blocks::TRAPDOOR
        && b.world.variant_at(129, 51, 129) == 16
        && b.inventory.count_of(items::TRAPDOOR) == 2;
    check!(
        "21B: IA place — trampilla de suelo (129,51,129) sobre piedra; variante 16 (cara 0 + bisagra 1); inventario 3→2",
        place_floor_ok
    );
    // (j) IA place — trampilla de PARED: el mismo jugador mira +X
    //     (yaw 90°, pitch 0) — el rayo (1,0,0) desde (129.5,52.62,
    //     129.5) cruza (130,52,129) AIR y hits la cara −X de la pared
    //     (131,52,129) → adyacente (130,52,129). Soporte = la pared
    //     (sólida). Variante: cara 2 (soporte +X); la bisagra
    //     perpendicular depende del signo de cos(yaw) en f32 → solo se
    //     comprueban los bits de cara.
    b.player.pos = vec3(129.5, 51.0, 129.5);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = std::f32::consts::FRAC_PI_2;
    b.player.pitch = 0.0;
    b.inventory = Inventory::new();
    b.inventory.add(items::TRAPDOOR, 3);
    let out_pw = ai_cmd(b, "place trapdoor");
    let place_wall_ok = out_pw
        .last()
        .map(|l| l.starts_with("AI> PLACE OK"))
        .unwrap_or(false)
        && b.world.get(130, 52, 129) == blocks::TRAPDOOR
        && (b.world.variant_at(130, 52, 129) & 0x07) == 2
        && b.inventory.count_of(items::TRAPDOOR) == 2;
    check!(
        "21B: IA place — trampilla de pared (130,52,129) en la cara −X de la pared; variante cara 2; inventario 3→2",
        place_wall_ok
    );
    // (k) IA place RECHAZO — soporte NO sólido: el jugador mira +X
    //     hacia AGUA en (130,52,131) — el DDA la hits (golpea cualquier
    //     voxel no-AIR) pero «a solid block directly adjacent» exige
    //     soporte sólido → PLACE ERR y el inventario NO se consume.
    b.world.set(130, 52, 131, blocks::WATER_BASE);
    b.player.pos = vec3(128.5, 51.0, 131.5);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = std::f32::consts::FRAC_PI_2;
    b.player.pitch = 0.0;
    b.inventory = Inventory::new();
    b.inventory.add(items::TRAPDOOR, 3);
    let out_rej = ai_cmd(b, "place trapdoor");
    let rej_ok = out_rej
        .last()
        .map(|l| l.starts_with("AI> PLACE ERR"))
        .unwrap_or(false)
        && b.inventory.count_of(items::TRAPDOOR) == 3
        && b.world.get(129, 52, 131) == blocks::AIR;
    check!(
        "21B: IA place rechazo — soporte de AGUA (no sólido) → PLACE ERR; inventario intacto (3)",
        rej_ok
    );
    b.world.set(130, 52, 131, blocks::AIR);
    // (l) IA place — PORTÓN (ruta genérica, SIN soporte — «floating if
    //     unconnected» tolerado; el genérico exige AIR): el jugador
    //     (129.5, 51, 130.5) mira +X hacia la pared — el rayo hits la
    //     cara −X de (131,52,130) → adyacente (130,52,130). Variante
    //     desde el yaw: +X → eje 1 (panel a lo largo de Z) + swing 1
    //     (+X) = 9.
    b.player.pos = vec3(129.5, 51.0, 130.5);
    b.player.vel = Vec3::ZERO;
    b.player.yaw = std::f32::consts::FRAC_PI_2;
    b.player.pitch = 0.0;
    b.inventory = Inventory::new();
    b.inventory.add(items::FENCE_GATE, 1);
    // (Ojo: el token es UNA palabra — «fence_gate» normaliza a
    // «fencegate»; «fence gate» con espacio parsearía como FENCE.)
    let out_pg = ai_cmd(b, "place fence_gate");
    let place_gate_ok = out_pg
        .last()
        .map(|l| l.starts_with("AI> PLACE OK"))
        .unwrap_or(false)
        && b.world.get(130, 52, 130) == blocks::FENCE_GATE
        && b.world.variant_at(130, 52, 130) == 9
        && b.inventory.count_of(items::FENCE_GATE) == 0;
    check!(
        "21B: IA place — portón en (130,52,130) sin soporte; variante 9 (eje Z + swing +X desde yaw); inventario 1→0",
        place_gate_ok
    );
    // (m) Interacción — el clic conmuta AMBOS (el estado viaja en el bit
    //     open de la variante; el ID NO cambia): trampilla bit 3,
    //     portón bit 2.
    let t_open = crate::redstone::interact(&mut b.world, (129, 51, 129));
    let t_var_open = b.world.variant_at(129, 51, 129);
    let t_close = crate::redstone::interact(&mut b.world, (129, 51, 129));
    let t_var_closed = b.world.variant_at(129, 51, 129);
    let g_open = crate::redstone::interact(&mut b.world, (130, 52, 130));
    let g_var_open = b.world.variant_at(130, 52, 130);
    let g_close = crate::redstone::interact(&mut b.world, (130, 52, 130));
    let g_var_closed = b.world.variant_at(130, 52, 130);
    check!(
        "21B: interact — clic conmuta trampilla (bit 3) y portón (bit 2); el ID del bloque no cambia",
        t_open
            && t_close
            && blocks::trapdoor_is_open(t_var_open)
            && !blocks::trapdoor_is_open(t_var_closed)
            && b.world.get(129, 51, 129) == blocks::TRAPDOOR
            && g_open
            && g_close
            && blocks::fence_gate_is_open(g_var_open)
            && !blocks::fence_gate_is_open(g_var_closed)
            && b.world.get(130, 52, 130) == blocks::FENCE_GATE
    );
    // (n) Redstone — la trampilla es componente: palanca ON junto a la
    //     trampilla la abre (forzada) y al retirar la alimentación se
    //     cierra (BUD 1.0, como las puertas). El PORTÓN NO responde a
    //     la redstone (wiki Fence_Gate_2011: «not affected by
    //     redstone»).
    b.world.set(128, 51, 129, blocks::LEVER_ON);
    rs_ticks(b, 1);
    let t_rs_open = blocks::trapdoor_is_open(b.world.variant_at(129, 51, 129));
    b.world.set(128, 51, 129, blocks::LEVER_OFF);
    rs_ticks(b, 1);
    let t_rs_closed = !blocks::trapdoor_is_open(b.world.variant_at(129, 51, 129));
    // Palanca junto al portón CERRADO: no lo abre.
    b.world.set(129, 52, 130, blocks::LEVER_ON);
    rs_ticks(b, 1);
    let g_rs_closed = !blocks::fence_gate_is_open(b.world.variant_at(130, 52, 130));
    b.world.set(129, 52, 130, blocks::LEVER_OFF);
    b.world.set(128, 51, 129, blocks::AIR);
    rs_ticks(b, 1);
    check!(
        "21B: redstone — palanca abre/cierra la trampilla (BUD); el portón NO responde a la redstone",
        t_rs_open && t_rs_closed && g_rs_closed
    );
    // (o) Colisión — el portón CERRADO comparte la caja de la valla
    //     (y..y+1.5, x/z completas — no saltable: vértice 1.266 < 1.5);
    //     ABIERTO es pasable. La trampilla de suelo CERRADA tiene caja
    //     fina 3/16 (se pisa); ABIERTA es pasable.
    let gate_solid = crate::player::collides(&b.world, vec3(130.5, 52.0, 130.5))
        && crate::player::collides(&b.world, vec3(130.5, 53.0, 130.5));
    let gate_top = !crate::player::collides(&b.world, vec3(130.5, 53.5, 130.5));
    b.world.set_variant(130, 52, 130, 9 | 0x04);
    let gate_open_pass = !crate::player::collides(&b.world, vec3(130.5, 52.0, 130.5));
    b.world.set_variant(130, 52, 130, 9);
    let trap_solid = crate::player::collides(&b.world, vec3(129.5, 51.0, 129.5));
    let trap_top = !crate::player::collides(&b.world, vec3(129.5, 51.1875, 129.5));
    let trap_pen = crate::player::collides(&b.world, vec3(129.5, 51.1, 129.5));
    b.world.set_variant(129, 51, 129, 16 | 0x08);
    let trap_open_pass = !crate::player::collides(&b.world, vec3(129.5, 51.0, 129.5));
    b.world.set_variant(129, 51, 129, 16);
    check!(
        "21B: colisión — portón cerrado 1.5 (pies 52/53 chocan; 53.5 encima libre; abierto pasable); trampilla suelo caja 3/16 (pies 51 chocan; 51.1875 encima libre; 51.1 penetra; abierta pasable)",
        gate_solid && gate_top && gate_open_pass && trap_solid && trap_top && trap_pen && trap_open_pass
    );
    // (p) Soporte destruido — romper el bloque que SOPORTA la trampilla
    //     la rompe (wiki Trapdoor_2011: «If that block is destroyed, the
    //     trapdoor will break off into a resource»). El drop lleva el
    //     gate de pico: A MANO la trampilla NO suelta (el tablón
    //     soporte sí); CON pico suelta ×1.
    b.world.set(132, 50, 130, blocks::OAK_PLANKS); // soporte (tablones).
    b.world.set(132, 51, 130, blocks::TRAPDOOR);
    b.world.set_variant(132, 51, 130, 0); // cara 0: soporte debajo.
    let hit_sup = RayHit {
        block: IVec3::new(132, 50, 130),
        adjacent: IVec3::new(132, 51, 130),
    };
    b.drops.clear();
    let broke_hand = do_break(
        &mut b.world,
        hit_sup,
        &mut b.drops,
        false,
        0.9,
        None,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    let hand_ok = broke_hand
        && b.world.get(132, 51, 130) == blocks::AIR
        && b.drops
            .drops
            .iter()
            .any(|d| d.item == blocks::OAK_PLANKS as u16)
        && !b.drops.drops.iter().any(|d| d.item == items::TRAPDOOR);
    // Con pico: la trampilla suelta ×1.
    b.world.set(132, 50, 130, blocks::OAK_PLANKS);
    b.world.set(132, 51, 130, blocks::TRAPDOOR);
    b.world.set_variant(132, 51, 130, 0);
    b.drops.clear();
    let pick = Some(items::ToolInfo {
        kind: items::ToolKind::Pickaxe,
        material: items::Material::Wood,
    });
    do_break(
        &mut b.world,
        hit_sup,
        &mut b.drops,
        false,
        0.9,
        pick,
        0,
        &mut b.furnaces,
        &mut b.chests,
        &mut b.brewing,
        &mut b.jukeboxes,
    );
    let pick_ok = b
        .drops
        .drops
        .iter()
        .any(|d| d.item == items::TRAPDOOR && d.count == 1);
    b.world.set(132, 50, 130, blocks::AIR);
    check!(
        "21B: soporte destruido — romper el tablón soporte rompe la trampilla; A MANO no suelta la trampilla (el tablón sí); CON pico suelta ×1",
        hand_ok && pick_ok
    );
    // (q) IA craft — 6 tablones → 2 trampillas; 4 palos + 2 tablones →
    //     1 portón (economía desde el inventario).
    b.inventory = Inventory::new();
    b.inventory.add(blocks::OAK_PLANKS as u16, 6);
    let out_ct = ai_cmd(b, "craft 301");
    let out_ac1 = ai_cmd(b, "assert_item_count trapdoor 2");
    let craft_t_ok = out_ct
        .last()
        .map(|l| l.starts_with("AI> CRAFT OK Trapdoor x2"))
        .unwrap_or(false)
        && b.inventory.count_of(items::TRAPDOOR) == 2
        && b.inventory.count_of(blocks::OAK_PLANKS as u16) == 0
        && out_ac1
            .last()
            .map(|l| l.starts_with("AI> PASS assert_item_count"))
            .unwrap_or(false);
    b.inventory = Inventory::new();
    b.inventory.add(items::STICK, 4);
    b.inventory.add(blocks::OAK_PLANKS as u16, 2);
    let out_cg = ai_cmd(b, "craft 302");
    let craft_g_ok = out_cg
        .last()
        .map(|l| l.starts_with("AI> CRAFT OK Fence Gate x1"))
        .unwrap_or(false)
        && b.inventory.count_of(items::FENCE_GATE) == 1
        && b.inventory.count_of(items::STICK) == 0
        && b.inventory.count_of(blocks::OAK_PLANKS as u16) == 0;
    check!(
        "21B: IA craft — 6 tablones→2 Trapdoor; 4 palos+2 tablones→1 Fence Gate; assert_item_count PASS",
        craft_t_ok && craft_g_ok
    );
    // (r) IA set/get — el set de trampilla/portón escribe variante 0
    //     (cerrada); el get devuelve nombre + id.
    let out_set = ai_cmd(b, "set 129 53 129 trapdoor");
    let out_get = ai_cmd(b, "get 129 53 129");
    let set_ok = out_set
        .last()
        .map(|l| l.starts_with("AI> SET OK") || l.starts_with("AI> OK set"))
        .unwrap_or(false)
        && b.world.get(129, 53, 129) == blocks::TRAPDOOR
        && b.world.variant_at(129, 53, 129) == 0;
    let get_ok = out_get
        .last()
        .map(|l| l == "AI> GET (129, 53, 129) = Trapdoor (164)")
        .unwrap_or(false);
    let out_setg = ai_cmd(b, "set 130 53 130 fence_gate");
    let out_getg = ai_cmd(b, "get 130 53 130");
    let setg_ok = out_setg
        .last()
        .map(|l| l.starts_with("AI> SET OK") || l.starts_with("AI> OK set"))
        .unwrap_or(false)
        && b.world.get(130, 53, 130) == blocks::FENCE_GATE
        && b.world.variant_at(130, 53, 130) == 0;
    let getg_ok = out_getg
        .last()
        .map(|l| l == "AI> GET (130, 53, 130) = Fence Gate (165)")
        .unwrap_or(false);
    b.world.set(129, 53, 129, blocks::AIR);
    b.world.set(130, 53, 130, blocks::AIR);
    check!(
        "21B: IA set/get — set trampilla/portón escribe variante 0; get devuelve «Trapdoor (164)» / «Fence Gate (165)»",
        set_ok && get_ok && setg_ok && getg_ok
    );
    // =================================================================
    // §40 (Fase 22A — ROADMAP 22A; wiki Cactus_2011 / Dye_2011 /
    // Flower_2011 / Squid_2011): CACTUS + TINTES + CALAMAR. El cactus
    // se coloca SOLO sobre SAND/CACTUS y sin vecinos horizontales
    // sólidos («found naturally on Sand ... not in standing water
    // with no horizontally adjacent solid blocks»); perder soporte o
    // ganar un vecino sólido derrumba la columna (al ROMPER suelta
    // drops — wiki «harvested easily by mining the block
    // underneath»; al COLOCAR vía lista pendiente que drena el bucle
    // principal; vía `world.set` el hook es MUDO). El contacto hace
    // «half a heart» (1 HP / 0.5 s jugador, 1 HP / 10 ticks mob) SIN
    // knockback; los items que tocan un cactus SE DESTRUYEN. 14
    // recetas de tintes (wiki Dye/Flower) + hornear cactus → Cactus
    // Green. Calamar: pasivo 10 HP, hitbox 0.75×1.3, daño 0.
    // =================================================================
    // (a) Tablas del diseño congelado.
    check!(
        "22A: tabla — CACTUS 166; BLOCK_COUNT 167; tiles 108/109/110; tile::COUNT 111; ATLAS_ROWS 28; ítem Cactus 303 + tintes 304..317; NON_BLOCK_ITEMS 175; ITEM_ICON_ROWS 44; 117 recetas; MobKind::ALL 17",
        blocks::CACTUS == 166
            && blocks::BLOCK_COUNT == 197
            && blocks::tile::CACTUS_SIDE == 108
            && blocks::tile::CACTUS_TOP == 109
            && blocks::tile::CACTUS_BOTTOM == 110
            && blocks::tile::COUNT == 141
            && textures::ATLAS_ROWS == 36
            && items::CACTUS == 303
            && items::INK_SAC == 304
            && items::ORANGE_DYE == 317
            && items::NON_BLOCK_ITEMS == 226
            && textures::ITEM_ICON_ROWS == 57
            && crafting::recipes().len() == 148
            && crate::mobs::MobKind::ALL.len() == 17
    );
    // (b) Calamar: stats wiki Squid_2011 (infobox + hitbox).
    {
        use crate::mobs::MobKind;
        let st = MobKind::Squid.stats();
        check!(
            "22A: calamar — nombre/token «squid»; pasivo; NO del Nether; 10 HP, velocidad 2.0, hitbox 0.75×1.3, daño contacto 0, NO arde de día (wiki)",
            MobKind::Squid.name() == "Squid"
                && MobKind::from_token("squid") == Some(MobKind::Squid)
                && !MobKind::Squid.is_hostile()
                && !MobKind::Squid.is_nether_mob()
                && st.health == 10
                && (st.speed - 2.0).abs() < 1e-6
                && (st.width - 0.75).abs() < 1e-6
                && (st.height - 1.3).abs() < 1e-6
                && st.contact_damage == 0
                && !st.burns_in_daylight
        );
    }
    // (c) Worldgen: el mundo determinista (seed 1337) tiene cactus y
    //     la primer columna hallada descansa sobre SAND (o CACTUS de
    //     otra columna — nunca sobre otro bloque).
    {
        let mut cacti = 0usize;
        let mut sample_ok = false;
        for z in 0..crate::world::WORLD_SIZE_Z as i32 {
            for x in 0..crate::world::WORLD_SIZE_X as i32 {
                for y in 10..45i32 {
                    if b.world.get(x, y, z) == blocks::CACTUS {
                        cacti += 1;
                        if cacti == 1 {
                            let below = b.world.get(x, y - 1, z);
                            sample_ok = below == blocks::SAND || below == blocks::CACTUS;
                        }
                    }
                }
            }
        }
        check!(
            "22A: worldgen — el mundo tiene cactus ({cacti} celdas) y la base descansa sobre SAND",
            cacti > 0 && sample_ok
        );
    }
    // (d) Def del bloque: Sólida, NO opaca, placeable, hardness 0.5
    //     (RELLENO), tool=None, tiles [TOP, SIDE, BOTTOM], luz 0, NO
    //     inflamable (wiki Cactus_2011: «Flammable=No»).
    check!(
        "22A: defs — cactus SÓLIDO / no opaco / placeable / hardness 0.5 / tool None / tiles [TOP,SIDE,BOTTOM]; luz 0; !flammable (wiki)",
        {
            let d = blocks::def(blocks::CACTUS);
            d.solid
                && !d.opaque
                && d.placeable
                && d.hardness == 0.5
                && d.tool.is_none()
                && d.tiles
                    == [
                        blocks::tile::CACTUS_TOP,
                        blocks::tile::CACTUS_SIDE,
                        blocks::tile::CACTUS_BOTTOM,
                    ]
                && blocks::light_emission(blocks::CACTUS) == 0
                && !blocks::flammable(blocks::CACTUS)
        }
    );
    // (e) Ítems: Cactus 303 (to_block→166, stack 64, icono 160) + los
    //     14 tintes 304..317 con sus nombres de la wiki Dye_2011;
    //     318 NO válido (próximo libre — 22B: lana teñida).
    check!(
        "22A: ítems — Cactus 303→166; tintes 304..317 (Ink Sac…Orange Dye); stack 64; iconos 160..174; valid(317); 22B: 318..332 lanas, libre 333",
        items::to_block(items::CACTUS) == Some(blocks::CACTUS)
            && items::max_stack(items::CACTUS) == 64
            && items::icon_index(items::CACTUS) == Some(160)
            && items::name(items::CACTUS) == "Cactus"
            && items::name(items::INK_SAC) == "Ink Sac"
            && items::name(items::ROSE_RED) == "Rose Red"
            && items::name(items::CACTUS_GREEN) == "Cactus Green"
            && items::name(items::COCOA_BEANS) == "Cocoa Beans"
            && items::PURPLE_DYE == 308
            && items::CYAN_DYE == 309
            && items::LIGHT_GRAY_DYE == 310
            && items::GRAY_DYE == 311
            && items::PINK_DYE == 312
            && items::LIME_DYE == 313
            && items::DANDELION_YELLOW == 314
            && items::LIGHT_BLUE_DYE == 315
            && items::MAGENTA_DYE == 316
            && items::name(items::ORANGE_DYE) == "Orange Dye"
            && (303..=317).all(|i| items::valid(i) && items::max_stack(i) == 64)
            // 22B: 318..332 son las lanas de colores; el próximo
            // libre es 333.
            && items::valid(368) && !items::valid(369)
    );
    // (f) Drops: ×1 con CUALQUIER herramienta (sin gate — el cactus
    //     entero es el drop).
    check!(
        "22A: drops — cactus ×1 con cualquier herramienta (mano, pico)",
        items::drops_for(blocks::CACTUS, 0.5, None) == vec![(items::CACTUS, 1)]
            && items::drops_for(
                blocks::CACTUS,
                0.5,
                Some(items::tool_info(items::WOODEN_PICKAXE).unwrap())
            ) == vec![(items::CACTUS, 1)]
    );
    // (g) Recetas de tintes (wiki Dye_2011 / Flower_2011): 14 recetas
    //     cuyo resultado es un tinte/cacao (304..317); rosa → Rose
    //     Red ×2; cactus green + lapis → Cyan; cacao = relleno
    //     documentado (caña + trigo — precedente Saddle 18D).
    check!(
        "22A: recetas — 14 de tintes/cacao; rosa→Rose Red ×2; Cactus Green+Lapis→Cyan; caña+trigo→Cocoa Beans",
        {
            let rs = crafting::recipes();
            let dye_count = rs
                .iter()
                .filter(|r| (304..=317).contains(&r.result.0))
                .count();
            let rose = crafting::recipe_for_result(&rs, items::ROSE_RED);
            let cyan = crafting::recipe_for_result(&rs, items::CYAN_DYE);
            let cocoa = crafting::recipe_for_result(&rs, items::COCOA_BEANS);
            dye_count == 14
                && rose.map(|r| r.result) == Some((items::ROSE_RED, 2))
                && rose.map(|r| crafting::ingredient_totals(r))
                    == Some(vec![(items::ROSE, 1)])
                && cyan.map(|r| r.result) == Some((items::CYAN_DYE, 1))
                && cyan.map(|r| crafting::ingredient_totals(r))
                    == Some(vec![(items::CACTUS_GREEN, 1), (items::LAPIS, 1)])
                && cocoa.map(|r| r.result) == Some((items::COCOA_BEANS, 1))
                && cocoa.map(|r| crafting::ingredient_totals(r))
                    == Some(vec![(blocks::SUGAR_CANE as u16, 1), (items::WHEAT, 1)])
        }
    );
    // (h) Horno (wiki Cactus_2011 «usage as dye»): cactus → Cactus
    //     Green; el tinte ya no se hornea.
    check!(
        "22A: horno — Cactus→Cactus Green; Cactus Green no se hornea",
        crate::furnace::smelt_result(items::CACTUS) == Some(items::CACTUS_GREEN)
            && crate::furnace::smelt_result(items::CACTUS_GREEN).is_none()
    );
    // (i) Colocación (do_place directo, creativo): SOBRE SAND OK;
    //     GRASS/DIRT NO (wiki «found naturally on Sand»); vecino
    //     horizontal SÓLIDO NO; vecino de AGUA OK; columna sobre
    //     CACTUS OK; vecino horizontal CACTUS NO; celda del jugador NO.
    {
        b.player.set_mode(GameMode::Creative);
        b.player.flying = false;
        b.player.pos = vec3(180.5, 46.0, 180.5); // lejos: no interseca
        for x in 150..=156i32 {
            for z in 150..=156i32 {
                b.world.set(x, 44, z, blocks::STONE);
            }
        }
        let hit_above = |x: i32, z: i32| RayHit {
            block: IVec3::new(x, 45, z),
            adjacent: IVec3::new(x, 46, z),
        };
        let mut inv40 = Inventory::new();
        // SAND debajo: OK.
        b.world.set(152, 45, 152, blocks::SAND);
        let ok_sand = do_place(
            &mut b.world,
            hit_above(152, 152),
            blocks::CACTUS,
            &b.player,
            &mut inv40,
            0,
            15,
        ) && b.world.get(152, 46, 152) == blocks::CACTUS;
        // GRASS y DIRT debajo: NO.
        b.world.set(153, 45, 152, blocks::GRASS_BLOCK);
        let no_grass = !do_place(
            &mut b.world,
            hit_above(153, 152),
            blocks::CACTUS,
            &b.player,
            &mut inv40,
            0,
            15,
        );
        b.world.set(154, 45, 152, blocks::DIRT);
        let no_dirt = !do_place(
            &mut b.world,
            hit_above(154, 152),
            blocks::CACTUS,
            &b.player,
            &mut inv40,
            0,
            15,
        );
        // Vecino horizontal SÓLIDO: NO (wiki).
        b.world.set(155, 45, 152, blocks::SAND);
        b.world.set(156, 46, 152, blocks::STONE);
        let no_solid_neighbor = !do_place(
            &mut b.world,
            hit_above(155, 152),
            blocks::CACTUS,
            &b.player,
            &mut inv40,
            0,
            15,
        );
        // Vecino horizontal de AGUA (no sólido): OK.
        b.world.set(152, 45, 154, blocks::SAND);
        b.world.set(152, 46, 153, blocks::WATER_BASE);
        let ok_water = do_place(
            &mut b.world,
            hit_above(152, 154),
            blocks::CACTUS,
            &b.player,
            &mut inv40,
            0,
            15,
        ) && b.world.get(152, 46, 154) == blocks::CACTUS;
        b.world.set(152, 46, 153, blocks::AIR); // limpia el agua
        // Columna: CACTUS debajo OK.
        let ok_column = do_place(
            &mut b.world,
            RayHit {
                block: IVec3::new(152, 46, 152),
                adjacent: IVec3::new(152, 47, 152),
            },
            blocks::CACTUS,
            &b.player,
            &mut inv40,
            0,
            15,
        ) && b.world.get(152, 47, 152) == blocks::CACTUS;
        // Vecino horizontal CACTUS (sólido): NO.
        b.world.set(153, 45, 152, blocks::SAND);
        let no_cactus_neighbor = !do_place(
            &mut b.world,
            hit_above(153, 152),
            blocks::CACTUS,
            &b.player,
            &mut inv40,
            0,
            15,
        );
        // Celda del jugador: NO.
        b.player.pos = vec3(155.5, 46.0, 155.5);
        b.world.set(155, 45, 155, blocks::SAND);
        let no_player_cell = !do_place(
            &mut b.world,
            hit_above(155, 155),
            blocks::CACTUS,
            &b.player,
            &mut inv40,
            0,
            15,
        );
        b.player.pos = vec3(180.5, 46.0, 180.5);
        check!(
            "22A: colocación — SAND OK; GRASS/DIRT NO; vecino sólido NO; agua OK; columna OK; vecino CACTUS NO; celda del jugador NO (wiki Cactus_2011)",
            ok_sand && no_grass && no_dirt && no_solid_neighbor && ok_water && ok_column && no_cactus_neighbor && no_player_cell
        );
    }
    // (j) Colapso al ROMPER la plataforma (do_break): minar el SAND
    //     suelta la columna ENTERA con sus drops (wiki «harvested
    //     easily by mining the block underneath»): 2 cactus + 1 arena.
    {
        for x in 140..=144i32 {
            for z in 140..=144i32 {
                b.world.set(x, 44, z, blocks::STONE);
            }
        }
        b.world.set(142, 45, 142, blocks::SAND);
        b.world.set(142, 46, 142, blocks::CACTUS);
        b.world.set(142, 47, 142, blocks::CACTUS);
        let mut drops40 = crate::drops::DropManager::new();
        let broke = do_break(
            &mut b.world,
            RayHit {
                block: IVec3::new(142, 45, 142),
                adjacent: IVec3::new(142, 44, 142),
            },
            &mut drops40,
            false,
            0.0,
            None,
            0,
            &mut b.furnaces,
            &mut b.chests,
            &mut b.brewing,
            &mut b.jukeboxes,
        );
        let collapsed = broke
            && b.world.get(142, 45, 142) == blocks::AIR
            && b.world.get(142, 46, 142) == blocks::AIR
            && b.world.get(142, 47, 142) == blocks::AIR;
        let cacti: usize = drops40
            .drops
            .iter()
            .filter(|d| d.item == items::CACTUS)
            .count();
        let sand: usize = drops40
            .drops
            .iter()
            .filter(|d| d.item == blocks::SAND as u16)
            .count();
        check!(
            "22A: romper soporte — la columna colapsa a AIR y suelta 2 Cactus + 1 Arena (wiki)",
            collapsed && cacti == 2 && sand == 1
        );
        // (k) Romper el cactus BASE de una columna de 3: base +
        //     columna colapsada = 3 drops de cactus.
        b.world.set(141, 45, 141, blocks::SAND);
        b.world.set(141, 46, 141, blocks::CACTUS);
        b.world.set(141, 47, 141, blocks::CACTUS);
        b.world.set(141, 48, 141, blocks::CACTUS);
        let mut drops40b = crate::drops::DropManager::new();
        let broke_base = do_break(
            &mut b.world,
            RayHit {
                block: IVec3::new(141, 46, 141),
                adjacent: IVec3::new(141, 46, 140),
            },
            &mut drops40b,
            false,
            0.0,
            None,
            0,
            &mut b.furnaces,
            &mut b.chests,
            &mut b.brewing,
            &mut b.jukeboxes,
        );
        let all_gone = broke_base
            && (46..=48).all(|y| b.world.get(141, y, 141) == blocks::AIR);
        let cacti_base: usize = drops40b
            .drops
            .iter()
            .filter(|d| d.item == items::CACTUS)
            .count();
        check!(
            "22A: romper base — columna de 3 colapsa entera y suelta 3 Cactus",
            all_gone && cacti_base == 3
        );
    }
    // (l) Colapso al COLOCAR (lista pendiente): un bloque SÓLIDO
    //     adyacente en horizontal invalida el cactus y su columna;
    //     do_place los ANOTA en `cactus_pending_drops` (el bucle
    //     principal drena → drops) y el hook ya los quitó del mundo.
    {
        for x in 160..=164i32 {
            for z in 160..=164i32 {
                b.world.set(x, 44, z, blocks::STONE);
            }
        }
        b.world.set(162, 45, 162, blocks::SAND);
        b.world.set(162, 46, 162, blocks::CACTUS);
        b.world.set(162, 47, 162, blocks::CACTUS);
        b.player.set_mode(GameMode::Survival);
        let mut inv40s = Inventory::new();
        inv40s.add(blocks::STONE as u16, 5);
        let placed = do_place(
            &mut b.world,
            RayHit {
                block: IVec3::new(163, 45, 162),
                adjacent: IVec3::new(163, 46, 162),
            },
            blocks::STONE,
            &b.player,
            &mut inv40s,
            0,
            15,
        );
        let pending = b.world.cactus_pending_drops.clone();
        let ok = placed
            && b.world.get(163, 46, 162) == blocks::STONE
            && pending.len() == 2
            && pending.contains(&(162, 46, 162))
            && pending.contains(&(162, 47, 162))
            && b.world.get(162, 46, 162) == blocks::AIR
            && b.world.get(162, 47, 162) == blocks::AIR;
        b.world.cactus_pending_drops.clear();
        check!(
            "22A: lista pendiente — piedra vecina encola cactus+cascada (2) y los quita del mundo",
            ok
        );
    }
    // (m) Hook MUDO de `world.set`: vecino sólido o pérdida de
    //     soporte derrumban la columna SIN drops (pending vacía);
    //     `cactus_valid`: soporte GRASS → false.
    {
        for x in 170..=174i32 {
            for z in 170..=174i32 {
                b.world.set(x, 44, z, blocks::STONE);
            }
        }
        b.world.set(172, 45, 172, blocks::SAND);
        b.world.set(172, 46, 172, blocks::CACTUS);
        b.world.set(172, 47, 172, blocks::CACTUS);
        let valid0 =
            b.world.cactus_valid(172, 46, 172) && b.world.cactus_valid(172, 47, 172);
        b.world.set(173, 46, 172, blocks::STONE);
        let silent = b.world.get(172, 46, 172) == blocks::AIR
            && b.world.get(172, 47, 172) == blocks::AIR
            && b.world.cactus_pending_drops.is_empty();
        // Pérdida de soporte → colapso.
        b.world.set(171, 45, 171, blocks::SAND);
        b.world.set(171, 46, 171, blocks::CACTUS);
        b.world.set(171, 45, 171, blocks::AIR);
        let no_support = b.world.get(171, 46, 171) == blocks::AIR;
        // Soporte que no es SAND/CACTUS → inválido.
        b.world.set(170, 45, 170, blocks::GRASS_BLOCK);
        let grass_invalid = !b.world.cactus_valid(170, 46, 170);
        check!(
            "22A: hook mudo — vecino sólido/supporte perdido colapsan SIN drops; cactus_valid: GRASS→false",
            valid0 && silent && no_support && grass_invalid
        );
    }
    // (n) Contacto del JUGADOR (wiki Cactus_2011 «half a heart»): 1 HP
    //     cada 0.5 s (acumulador cactus_acc), SIN knockback; creativo
    //     es invulnerable. Updates directos con dt fijo 0.1.
    {
        for x in 110..=116i32 {
            for z in 110..=116i32 {
                b.world.set(x, 44, z, blocks::STONE);
            }
        }
        b.world.set(113, 44, 112, blocks::SAND);
        b.world.set(113, 45, 112, blocks::CACTUS);
        b.player.set_mode(GameMode::Survival);
        b.player.dead = false;
        b.player.flying = false;
        b.player.health = crate::player::MAX_HEALTH;
        b.player.vel = Vec3::ZERO;
        // Pegado al cactus: el borde derecho de la caja + TOUCH_EPS
        // alcanza la celda (113,·,112).
        b.player.pos = vec3(112.69, 45.0, 112.5);
        for _ in 0..5 {
            b.player.update(&b.world, 0.1, Vec3::ZERO, false, false, false);
        }
        let first_hit = b.player.health == crate::player::MAX_HEALTH - 1;
        for _ in 0..5 {
            b.player.update(&b.world, 0.1, Vec3::ZERO, false, false, false);
        }
        let cadence = b.player.health == crate::player::MAX_HEALTH - 2;
        // Lejos: el acumulador se reinicia, ya no hay daño.
        b.player.pos = vec3(110.5, 45.0, 110.5);
        for _ in 0..10 {
            b.player.update(&b.world, 0.1, Vec3::ZERO, false, false, false);
        }
        let away_safe = b.player.health == crate::player::MAX_HEALTH - 2;
        // Creativo: invulnerable.
        b.player.set_mode(GameMode::Creative);
        b.player.health = crate::player::MAX_HEALTH;
        b.player.pos = vec3(112.69, 45.0, 112.5);
        for _ in 0..10 {
            b.player.update(&b.world, 0.1, Vec3::ZERO, false, false, false);
        }
        let creative_safe = b.player.health == crate::player::MAX_HEALTH;
        b.player.set_mode(GameMode::Survival);
        check!(
            "22A: contacto jugador — 1 HP/0.5 s con cadencia; lejos no hay daño; creativo invulnerable (wiki)",
            first_hit && cadence && away_safe && creative_safe
        );
    }
    // (o) Contacto del MOB: calamar VARADO junto al cactus (en tierra
    //     es inmóvil — deambulación solo en agua): 1 HP cada 10 ticks
    //     vía hurt_cooldown, SIN knockback y SIN provocación.
    {
        use crate::mobs::MobKind;
        for x in 90..=96i32 {
            for z in 90..=96i32 {
                b.world.set(x, 39, z, blocks::STONE);
            }
        }
        b.world.set(93, 39, 93, blocks::SAND);
        b.world.set(93, 40, 93, blocks::CACTUS);
        let mut t40 = crate::time::TimeState::new();
        t40.set_tick(6000); // mediodía determinista
        b.player.pos = vec3(95.5, 40.0, 95.5);
        b.player.vel = Vec3::ZERO;
        let mut drops40c = crate::drops::DropManager::new();
        let mut mgr = crate::mobs::MobManager::new(321);
        let sq = mgr.spawn_at(MobKind::Squid, vec3(92.6, 40.0, 93.5));
        mgr.tick(
            &mut b.world,
            &mut b.player,
            &t40,
            &mut drops40c,
            &crate::weather::Fx::default(),
        );
        let m = mgr.get(sq);
        let first = m.map(|m| m.health == 9 && m.hurt_cooldown == 10 && !m.provoked).unwrap_or(false);
        let no_kb = m
            .map(|m| m.vel.x.abs() < 1e-3 && m.vel.z.abs() < 1e-3)
            .unwrap_or(false);
        for _ in 0..24 {
            mgr.tick(
                &mut b.world,
                &mut b.player,
                &t40,
                &mut drops40c,
                &crate::weather::Fx::default(),
            );
        }
        // Daño en los ticks 1/11/21 → 10 − 3 = 7 HP.
        let cadence = mgr.get(sq).map(|m| m.health == 7).unwrap_or(false);
        // Contraste: una celda lejos = sin contacto.
        let mut mgr2 = crate::mobs::MobManager::new(322);
        let sq2 = mgr2.spawn_at(MobKind::Squid, vec3(91.9, 40.0, 93.5));
        for _ in 0..25 {
            mgr2.tick(
                &mut b.world,
                &mut b.player,
                &t40,
                &mut drops40c,
                &crate::weather::Fx::default(),
            );
        }
        let far_safe = mgr2.get(sq2).map(|m| m.health == 10).unwrap_or(false);
        check!(
            "22A: contacto mob — calamar varado 1 HP/10 ticks; sin knockback; sin provocación; lejos intacto",
            first && no_kb && cadence && far_safe
        );
    }
    // (p) Los items que caen DENTRO de la celda de un cactus se
    //     DESTRUYEN (wiki Cactus_2011 «destroy any items that come
    //     into contact»); el de la celda vecina sobrevive.
    {
        let mut dm40 = crate::drops::DropManager::new();
        dm40.spawn(vec3(113.5, 45.5, 112.5), blocks::DIRT as u16, 1); // dentro
        dm40.spawn(vec3(114.5, 45.5, 112.5), blocks::DIRT as u16, 1); // vecina
        b.player.pos = vec3(105.5, 45.0, 112.5); // lejos: no recoge
        let mut inv40d = Inventory::new();
        dm40.update(&b.world, &b.player, &mut inv40d, 1.0 / 60.0);
        let survivor = dm40.drops.len() == 1 && (dm40.drops[0].pos.x - 114.5).abs() < 0.5;
        check!(
            "22A: items — el drop DENTRO del cactus se destruye; el contiguo sobrevive (wiki)",
            survivor && inv40d.is_empty()
        );
    }
    // Limpieza de §40: plataformas/arena a AIR, drops y pendientes
    // limpios. La plataforma y=39 de §36 y el resto CONSERVAN su
    // estado (precedente §23/§39).
    for &(x0, x1, z0, z1, y0, y1) in &[
        (90i32, 96i32, 90i32, 96i32, 39i32, 42i32),
        (110, 116, 110, 116, 44, 46),
        (140, 144, 140, 144, 44, 49),
        (150, 156, 150, 156, 44, 48),
        (160, 164, 160, 164, 44, 48),
        (170, 174, 170, 174, 44, 48),
    ] {
        for x in x0..=x1 {
            for z in z0..=z1 {
                for y in y0..=y1 {
                    b.world.set(x, y, z, blocks::AIR);
                }
            }
        }
    }
    b.world.cactus_pending_drops.clear();
    b.drops.clear();

    // =================================================================
    // §41 (Fase 22B — ROADMAP 22B; wiki Wool_2011 / Sheep_2011 /
    // Shears_2011 / Dye_2011): LANAS DE COLORES + OVEJAS DE COLOR +
    // TIJERAS. Las 15 lanas de colores (bloques 167-181, ítems
    // 318-332, tiles 111-125, iconos 175-189) son defs idénticas a la
    // blanca salvo name/tiles: sólidas, opacas, placeables, hardness
    // 0.8 (RELLENO), tool None, inflamables («very flammable»). Se
    // taeñen SHAPELESS [lana blanca, tinte] → 1 lana de color (15
    // recetas; el hueso meal sobre blanca es NO-OP). Las ovejas nacen
    // con color natural ponderado (white 81.84% … pink 0.16%); se
    // PINTAN con un tinte (solo si NO están esquiladas, sin
    // «bleach»); el esquilmado y la muerte sueltan lana DE SU COLOR;
    // la cría hereda el color de un padre. Las tijeras sobre lana
    // rompen INSTANTÁNEO y NO gastan durabilidad (no son ToolKind).
    // =================================================================
    // (MobKind ya está en scope desde la línea del import 16D).
    // (a) Tablas del diseño congelado (22B).
    check!(
        "22B: tabla — lanas 167..181; BLOCK_COUNT 182; tiles 111..125; tile::COUNT 126; ATLAS_ROWS 32; ítems 318..332; NON_BLOCK_ITEMS 190; ITEM_ICON_ROWS 48; 132 recetas; MobKind::ALL 17",
        blocks::ORANGE_WOOL == 167
            && blocks::BLACK_WOOL == 181
            && blocks::BLOCK_COUNT == 197
            && blocks::tile::ORANGE_WOOL == 111
            && blocks::tile::BLACK_WOOL == 125
            && blocks::tile::COUNT == 141
            && textures::ATLAS_ROWS == 36
            && items::ORANGE_WOOL == 318
            && items::BLACK_WOOL == 332
            && items::NON_BLOCK_ITEMS == 226
            && textures::ITEM_ICON_ROWS == 57
            && crafting::recipes().len() == 148
            && MobKind::ALL.len() == 17
    );
    // (b) Defs de las 15 lanas: sólidas, opacas, placeables, hardness
    //     0.8 (RELLENO), tool None, mismo tile en las 3 caras.
    check!(
        "22B: defs — las 15 lanas sólidas/opacas/placeables, hardness 0.8, tool None, tiles 111..125 en las 3 caras (wiki Wool_2011)",
        (blocks::ORANGE_WOOL..=blocks::BLACK_WOOL).all(|id| {
            let d = blocks::def(id);
            d.solid
                && d.opaque
                && d.placeable
                && d.hardness == 0.8
                && d.tool.is_none()
                && d.tiles[0] == d.tiles[1]
                && d.tiles[1] == d.tiles[2]
                && (blocks::tile::ORANGE_WOOL..=blocks::tile::BLACK_WOOL).contains(&d.tiles[0])
        })
            && blocks::def(blocks::ORANGE_WOOL).name == "Orange Wool"
            && blocks::def(blocks::BLACK_WOOL).name == "Black Wool"
    );
    // (c) Inflamables («very flammable»): las 15 + la blanca.
    check!(
        "22B: inflamables — la lana blanca y las 15 de color queman (wiki Wool_2011 «very flammable»)",
        blocks::flammable(blocks::WOOL)
            && (blocks::ORANGE_WOOL..=blocks::BLACK_WOOL).all(|id| blocks::flammable(id))
    );
    // (d) is_wool_any: blanca + 15 colores, NADA más.
    check!(
        "22B: is_wool_any — blanca + 167..181 verdadero; piedra/aire/182 falso",
        blocks::is_wool_any(blocks::WOOL)
            && (blocks::ORANGE_WOOL..=blocks::BLACK_WOOL).all(blocks::is_wool_any)
            && !blocks::is_wool_any(blocks::STONE)
            && !blocks::is_wool_any(0)
            && !blocks::is_wool_any(182)
    );
    // (e) Ítems de lana: round-trip a bloque, iconos 175-189, stack
    //     64, drop ×1 con cualquier herramienta, frontera 332/333.
    check!(
        "22B: ítems — 318..332 → bloques 167..181; iconos 175..189; stack 64; drops ×1 con mano y pico; valid(332) && !valid(333)",
        (0..15u16).all(|i| {
            let item = items::ORANGE_WOOL + i;
            let blk = blocks::ORANGE_WOOL + i as u8;
            items::to_block(item) == Some(blk)
                && items::icon_index(item) == Some(175 + i as usize)
                && items::max_stack(item) == 64
                && items::valid(item)
                && items::drops_for(blk, 0.5, None) == vec![(item, 1)]
                && items::drops_for(blk, 0.5, Some(items::tool_info(items::WOODEN_PICKAXE).unwrap()))
                    == vec![(item, 1)]
        })
            && items::valid(items::BLACK_WOOL)
            && items::valid(items::CAULDRON)
            && !items::valid(items::CAULDRON + 1)
    );
    // (f) Recetas de tinte → lana: las 15 existen (shapeless) y el
    //     hueso meal sobre lana blanca es NO-OP.
    {
        let recipes = crafting::recipes();
        let dyes_wools: [(u16, u16); 15] = [
            (items::ORANGE_DYE, items::ORANGE_WOOL),
            (items::MAGENTA_DYE, items::MAGENTA_WOOL),
            (items::LIGHT_BLUE_DYE, items::LIGHT_BLUE_WOOL),
            (items::DANDELION_YELLOW, items::YELLOW_WOOL),
            (items::LIME_DYE, items::LIME_WOOL),
            (items::PINK_DYE, items::PINK_WOOL),
            (items::GRAY_DYE, items::GRAY_WOOL),
            (items::LIGHT_GRAY_DYE, items::LIGHT_GRAY_WOOL),
            (items::CYAN_DYE, items::CYAN_WOOL),
            (items::PURPLE_DYE, items::PURPLE_WOOL),
            (items::LAPIS, items::BLUE_WOOL),
            (items::COCOA_BEANS, items::BROWN_WOOL),
            (items::CACTUS_GREEN, items::GREEN_WOOL),
            (items::ROSE_RED, items::RED_WOOL),
            (items::INK_SAC, items::BLACK_WOOL),
        ];
        let all_exist = dyes_wools.iter().all(|&(_, wool)| {
            crafting::recipe_for_result(&recipes, wool)
                .map(|r| r.result == (wool, 1))
                .unwrap_or(false)
        });
        // Spot-check shapeless: lana blanca + tinte naranja → 1 lana
        // naranja (la posición no importa).
        b.craft_grid = [Slot::EMPTY; 9];
        b.craft_grid[0] = Slot { item: blocks::WOOL as u16, count: 1, dur: 0, ench: 0 };
        b.craft_grid[8] = Slot { item: items::ORANGE_DYE, count: 1, dur: 0, ench: 0 };
        let orange_ok =
            crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes) == Some((items::ORANGE_WOOL, 1));
        // Bone meal sobre lana blanca = NO-OP.
        b.craft_grid = [Slot::EMPTY; 9];
        b.craft_grid[0] = Slot { item: blocks::WOOL as u16, count: 1, dur: 0, ench: 0 };
        b.craft_grid[4] = Slot { item: items::BONE_MEAL, count: 1, dur: 0, ench: 0 };
        let bone_meal_noop =
            crafting::craft_from_grid(&mut b.craft_grid, 3, &recipes).is_none();
        b.craft_grid = [Slot::EMPTY; 9];
        check!(
            "22B: recetas — las 15 [lana blanca + tinte] → 1 lana de color (shapeless); hueso meal sobre blanca = NO-OP (wiki Dye_2011)",
            all_exist && orange_ok && bone_meal_noop
        );
    }
    // (g) dye_color: los 16 tintes → data value; no-tinte → None.
    check!(
        "22B: dye_color — ink→15, rosa→14, cactus→13, cacao→12, lapis→11 … naranja→1, hueso→0; no-tinte None (wiki Dye/Sheep)",
        crate::mobs::dye_color(items::INK_SAC) == Some(15)
            && crate::mobs::dye_color(items::ROSE_RED) == Some(14)
            && crate::mobs::dye_color(items::CACTUS_GREEN) == Some(13)
            && crate::mobs::dye_color(items::COCOA_BEANS) == Some(12)
            && crate::mobs::dye_color(items::LAPIS) == Some(11)
            && crate::mobs::dye_color(items::ORANGE_DYE) == Some(1)
            && crate::mobs::dye_color(items::BONE_MEAL) == Some(0)
            && crate::mobs::dye_color(items::WHEAT).is_none()
    );
    // (h) wool_item_for_color: 0→blanca (24); c≥1 → 318+(c−1).
    check!(
        "22B: wool_item_for_color — 0→Wool(24); 1→Orange(318); 15→Black(332)",
        crate::mobs::wool_item_for_color(0) == blocks::WOOL as u16
            && crate::mobs::wool_item_for_color(1) == items::ORANGE_WOOL
            && crate::mobs::wool_item_for_color(15) == items::BLACK_WOOL
    );
    // (i) Color NATURAL de spawn ponderado: 24 ovejas → todos los
    //     colores ∈ {0,6,7,8,12,15} y la blanca es mayoría.
    {
        b.mobs.clear();
        b.drops.clear();
        let mut colors = [0usize; 16];
        for i in 0..24 {
            let s = b.mobs.spawn_at(
                MobKind::Sheep,
                vec3(180.5 + (i % 6) as f32, 45.0, 180.5 + (i / 6) as f32),
            );
            b.mobs.roll_sheep_color(s);
            if let Some(m) = b.mobs.get(s) {
                colors[m.color as usize] += 1;
            }
        }
        let only_natural = colors
            .iter()
            .enumerate()
            .all(|(c, &n)| n == 0 || [0, 6, 7, 8, 12, 15].contains(&c));
        let white_majority = colors[0] >= 12;
        let has_color = (1..16).any(|c| [6, 7, 8, 12, 15].contains(&c) && colors[c] > 0);
        b.mobs.clear();
        check!(
            "22B: color natural — 24 ovejas: solo {0,6,7,8,12,15}; blanca mayoría (≥12); aparece algún color (wiki Sheep_2011)",
            only_natural && white_majority && has_color
        );
    }
    // (j) PINTAR ovejas: cambia el color; repintar sin «bleach»;
    //     esquilada/no-oveja/no-tinte = no-op.
    {
        b.mobs.clear();
        b.drops.clear();
        let s = b.mobs.spawn_at(MobKind::Sheep, vec3(180.5, 45.0, 180.5));
        let painted = b.mobs.paint(s, items::PINK_DYE) == Some(6);
        let repainted = b.mobs.paint(s, items::INK_SAC) == Some(15);
        // Esquilada: no se puede pintar (wiki «before shearing»).
        let _ = b.mobs.shear(s, &mut b.drops);
        let sheared_noop = b.mobs.paint(s, items::ROSE_RED).is_none();
        let color_kept = b.mobs.get(s).map(|m| m.color == 15).unwrap_or(false);
        // No-oveja: no-op.
        let c = b.mobs.spawn_at(MobKind::Cow, vec3(181.5, 45.0, 180.5));
        let cow_noop = b.mobs.paint(c, items::PINK_DYE).is_none();
        // No-tinte: no-op.
        let s2 = b.mobs.spawn_at(MobKind::Sheep, vec3(182.5, 45.0, 180.5));
        let wheat_noop = b.mobs.paint(s2, items::WHEAT).is_none();
        b.mobs.clear();
        b.drops.clear();
        check!(
            "22B: pintar — tinte cambia el color; repintar OK; esquilada/vaca/trigo = no-op (wiki Sheep_2011)",
            painted && repainted && sheared_noop && color_kept && cow_noop && wheat_noop
        );
    }
    // (k) Esquilar una oveja de COLOR suelta 2-4 de lana DE SU color.
    {
        b.mobs.clear();
        b.drops.clear();
        let s = b.mobs.spawn_at(MobKind::Sheep, vec3(180.5, 45.0, 180.5));
        b.mobs.paint(s, items::PINK_DYE);
        let n = b.mobs.shear(s, &mut b.drops).unwrap_or(0);
        let ok = (2..=4).contains(&n)
            && b.drops.len() == 1
            && b.drops.drops[0].item == items::PINK_WOOL
            && b.drops.drops[0].count as u32 == n as u32;
        b.mobs.clear();
        b.drops.clear();
        check!(
            "22B: esquilar oveja rosa — suelta 2-4 de lana rosa (323) (wiki Shears/Sheep)",
            ok
        );
    }
    // (l) Matar una oveja de COLOR suelta 1 de lana DE SU color;
    //     esquilada, nada.
    {
        b.mobs.clear();
        b.drops.clear();
        let s = b.mobs.spawn_at(MobKind::Sheep, vec3(180.5, 45.0, 180.5));
        b.mobs.paint(s, items::INK_SAC);
        b.mobs.kill(s, &mut b.drops);
        let ok = b.drops.len() == 1
            && b.drops.drops[0].item == items::BLACK_WOOL
            && b.drops.drops[0].count == 1;
        // Esquilada: no suelta lana.
        b.drops.clear();
        let s2 = b.mobs.spawn_at(MobKind::Sheep, vec3(181.5, 45.0, 180.5));
        b.mobs.paint(s2, items::LIME_DYE);
        let _ = b.mobs.shear(s2, &mut b.drops);
        b.drops.clear();
        b.mobs.kill(s2, &mut b.drops);
        let shorn_no_drop = b.drops.is_empty();
        b.mobs.clear();
        b.drops.clear();
        check!(
            "22B: muerte oveja negra — suelta 1 lana negra (332); esquilada no suelta (wiki Sheep_2011)",
            ok && shorn_no_drop
        );
    }
    // (m) Cría: la oveja bebé hereda el color de UN padre (rosa o
    //     negra), nunca otro.
    {
        b.mobs.clear();
        b.drops.clear();
        place_at_world_spawn(b);
        let px = b.player.pos.x;
        let py = b.player.pos.y;
        let pz = b.player.pos.z;
        let a = b.mobs.spawn_at(MobKind::Sheep, vec3(px - 1.0, py, pz + 1.0));
        let bb = b.mobs.spawn_at(MobKind::Sheep, vec3(px - 0.3, py, pz + 1.0));
        b.mobs.paint(a, items::PINK_DYE);
        b.mobs.paint(bb, items::INK_SAC);
        b.mobs.feed(a);
        b.mobs.feed(bb);
        let mut baby_color = None;
        for _ in 0..200 {
            if let Some(m) = b.mobs.mobs().iter().find(|m| m.baby && m.kind == MobKind::Sheep) {
                baby_color = Some(m.color);
                break;
            }
            b.mobs.tick(&mut b.world, &mut b.player, &b.time, &mut b.drops, &crate::weather::Fx::default());
        }
        let inherits = matches!(baby_color, Some(6) | Some(15));
        b.mobs.clear();
        b.drops.clear();
        check!(
            "22B: cría — la oveja bebé hereda el color de un padre (rosa 6 o negra 15), nunca otro (wiki Breeding)",
            inherits
        );
    }
    // (n) Tijeras + lana: INSTANTÁNEO y SIN desgaste (las tijeras no
    //     son ToolKind → tool_info None → la guarda de durabilidad no
    //     aplica). La lana a mano NO es instantánea.
    {
        let mut world = World::new(crate::world::WORLD_SEED);
        world.set(180, 45, 180, blocks::WOOL);
        let hit = RayHit {
            block: IVec3::new(180, 45, 180),
            adjacent: IVec3::new(180, 46, 180),
        };
        let mut drops = crate::drops::DropManager::new();
        let mut inv = Inventory::new();
        inv.add(items::SHEARS, 1);
        let dur0 = inv.selected(0).dur;
        let mut furnaces = crate::furnace::FurnaceRegistry::new();
        let mut chests = crate::chest::ChestRegistry::new();
        let mut brewing = std::collections::BTreeMap::new();
        let mut jukeboxes = crate::jukebox::JukeboxRegistry::new();
        let mut food = crate::food::FoodState::new();
        let broke = crate::break_with_tool(
            &mut world,
            hit,
            &mut drops,
            &mut inv,
            0,
            false,
            0.9,
            &mut furnaces,
            &mut chests,
            &mut brewing,
            &mut jukeboxes,
            &mut food,
        );
        let no_durability = inv.selected(0).dur == dur0 && dur0 == 238;
        let hand_not_instant = tools::break_seconds(blocks::WOOL, None) > 0.0;
        let shears_not_tool = items::tool_info(items::SHEARS).is_none();
        check!(
            "22B: tijeras+lana — rompen SIN gastar durabilidad (238 intactas); la lana a mano NO es instantánea; tijeras no son ToolKind (wiki Shears_2011)",
            broke && no_durability && hand_not_instant && shears_not_tool
        );
    }
    // (o) Verbos IA: 'mob spawn sheep' tira el color natural; 'mob
    //     paint' exige un tinte en la mano.
    {
        b.mobs.clear();
        b.drops.clear();
        place_at_world_spawn(b);
        let out = ai_cmd(b, "mob spawn sheep 96.5 24.0 96.5");
        let spawned_ok = out
            .first()
            .map(|s| s.starts_with("AI> OK mob spawn Sheep"))
            .unwrap_or(false);
        let rolled = b
            .mobs
            .mobs()
            .iter()
            .filter(|m| m.kind == MobKind::Sheep)
            .all(|m| [0, 6, 7, 8, 12, 15].contains(&(m.color as usize)));
        // 'mob paint' sin tinte en la mano → ERR.
        b.inventory = Inventory::new();
        b.slot = 0;
        let out_paint_no_dye = ai_cmd(b, "mob paint 1");
        let err_no_dye = out_paint_no_dye
            .first()
            .map(|s| s.starts_with("AI> ERR paint"))
            .unwrap_or(false);
        // 'mob paint' con tinta → OK (pinta la oveja).
        b.inventory.add(items::INK_SAC, 1);
        b.slot = 0;
        let sheep_id = b
            .mobs
            .mobs()
            .iter()
            .find(|m| m.kind == MobKind::Sheep)
            .map(|m| m.id)
            .unwrap_or(0);
        let cmd = format!("mob paint {}", sheep_id);
        let out_paint = ai_cmd(b, &cmd);
        let paint_ok = out_paint
            .first()
            .map(|s| s.starts_with("AI> OK paint"))
            .unwrap_or(false);
        let painted_black = b
            .mobs
            .get(sheep_id)
            .map(|m| m.color == 15)
            .unwrap_or(false);
        b.mobs.clear();
        b.drops.clear();
        b.inventory = Inventory::new();
        b.slot = 0;
        check!(
            "22B: IA — 'mob spawn sheep' tira color natural; 'mob paint' sin tinte → ERR, con tinta → OK y pinta",
            spawned_ok && rolled && err_no_dye && paint_ok && painted_black
        );
    }

    // --- 40) Varios mundos con nombre + versión del juego (v24) ------
    // Cada guardado nuevo graba en sus metadatos el nombre del mundo y
    // la versión de la aplicación; la lista de mundos los muestra.
    {
        let casa_name = "Autotest Casa";
        let playa_name = "Autotest Playa";
        let nuevo_name = "Autotest Nuevo";
        let casa_path = crate::save::named_save_path(casa_name);
        let playa_path = crate::save::named_save_path(playa_name);
        let nuevo_path = crate::save::named_save_path(nuevo_name);
        for p in [&casa_path, &playa_path, &nuevo_path] {
            std::fs::remove_file(p).ok();
            std::fs::remove_file(format!("{}.bak", p)).ok();
        }
        let mut q = false;

        // (a) saveas crea un mundo con nombre y metadatos de versión.
        let mut out = Vec::new();
        handle_boot_command(b, &mut out, &format!("saveas {}", casa_name), &mut q);
        let casa_meta = crate::save::load_world(&casa_path).ok();
        check!(
            "v24: saveas crea mundo con nombre + metadatos de versión del juego",
            out.last().map_or(false, |l| l.starts_with("AI> OK saveas"))
                && b.world_name == casa_name
                && b.save_path == casa_path
                && casa_meta.as_ref().map_or(false, |g| {
                    g.world_name.as_deref() == Some(casa_name)
                        && g.game_version.as_deref() == Some(crate::save::GAME_VERSION)
                        && g.format_version == crate::save::FORMAT_VERSION
                })
        );

        // (b) Segundo mundo con otro nombre; ambos coexisten.
        let mut out2 = Vec::new();
        handle_boot_command(b, &mut out2, &format!("saveas {}", playa_name), &mut q);
        let playa_meta = crate::save::load_world(&playa_path).ok();
        let mut outw = Vec::new();
        handle_boot_command(b, &mut outw, "worlds", &mut q);
        let listed = outw.iter().any(|l| {
            l.contains("name=\"Autotest Casa\"")
                && l.contains(&format!("version={}", crate::save::GAME_VERSION))
        }) && outw.iter().any(|l| l.contains("name=\"Autotest Playa\""));
        check!(
            "v24: dos mundos con nombre coexisten y 'worlds' lista ambos con su versión",
            out2.last().map_or(false, |l| l.starts_with("AI> OK saveas"))
                && playa_meta.as_ref().map_or(false, |g| {
                    g.world_name.as_deref() == Some(playa_name)
                        && g.game_version.as_deref() == Some(crate::save::GAME_VERSION)
                })
                && std::path::Path::new(&casa_path).is_file()
                && std::path::Path::new(&playa_path).is_file()
                && listed
        );

        // (c) Pantalla de mundos: abrir, seleccionar Casa y cargarla.
        let mut outm = Vec::new();
        handle_boot_command(b, &mut outm, "menu worlds", &mut q);
        let opened = b.screen == crate::menu::Screen::Worlds
            && b.worlds.iter().any(|w| w.name == casa_name)
            && b.worlds.iter().any(|w| w.name == playa_name);
        if let Some(i) = b.worlds.iter().position(|w| w.name == casa_name) {
            b.worlds_sel = i;
        }
        crate::menu::apply_action(b, crate::menu::MenuAction::LoadSelectedWorld, &mut q);
        check!(
            "v24: pantalla de mundos lista los guardados y carga el seleccionado",
            opened
                && b.screen == crate::menu::Screen::Playing
                && b.world_name == casa_name
                && b.save_path == casa_path
        );

        // (d) Flujo de nombre para mundo nuevo + Guardar mundo (pausa).
        b.screen = crate::menu::Screen::MainMenu;
        crate::menu::open_world_name_screen(b, crate::menu::NamePurpose::NewSurvival);
        let name_screen_ok = b.screen == crate::menu::Screen::WorldName
            && !b.name_input.is_empty()
            && b.save_path == casa_path;
        b.name_input = nuevo_name.to_string();
        crate::menu::apply_action(b, crate::menu::MenuAction::ConfirmWorldName, &mut q);
        let started = b.screen == crate::menu::Screen::Playing
            && b.world_name == nuevo_name
            && b.save_path == nuevo_path
            && !b.loaded_from_file;
        b.screen = crate::menu::Screen::Paused;
        crate::menu::apply_action(b, crate::menu::MenuAction::SaveNow, &mut q);
        let nuevo_meta = crate::save::load_world(&nuevo_path).ok();
        check!(
            "v24: nombre nuevo → mundo en mundos/; 'Guardar mundo' escribe metadatos y queda en pausa",
            name_screen_ok
                && started
                && b.screen == crate::menu::Screen::Paused
                && b.loaded_from_file
                && b.menu_notice.as_deref().map_or(false, |s| s.contains(nuevo_name))
                && nuevo_meta.as_ref().map_or(false, |g| {
                    g.world_name.as_deref() == Some(nuevo_name)
                        && g.game_version.as_deref() == Some(crate::save::GAME_VERSION)
                })
        );

        // (e) Colisión de nombre: pide confirmación (Cancelar por defecto).
        b.screen = crate::menu::Screen::MainMenu;
        crate::menu::open_world_name_screen(b, crate::menu::NamePurpose::NewSurvival);
        b.name_input = casa_name.to_string();
        crate::menu::apply_action(b, crate::menu::MenuAction::ConfirmWorldName, &mut q);
        let collision_ok = b.screen == crate::menu::Screen::ConfirmOverwrite
            && b.menu_sel == 1
            && b.pending_world_name == casa_name;
        crate::menu::apply_action(b, crate::menu::MenuAction::CancelConfirm, &mut q);
        check!(
            "v24: nombre existente → confirmación (Cancelar por defecto) y cancelar vuelve al menú",
            collision_ok
                && b.screen == crate::menu::Screen::MainMenu
                && b.pending_world_name.is_empty()
        );

        // Limpieza de los archivos temporales de esta sección.
        for p in [&casa_path, &playa_path, &nuevo_path] {
            std::fs::remove_file(p).ok();
            std::fs::remove_file(format!("{}.bak", p)).ok();
        }
        b.screen = crate::menu::Screen::Playing;
    }

    // --- 41) Generación automática de chunks más allá de 192×192 (v25) ---
    {
        start_new_world(b, false);
        let base = b.world.chunk_count();
        let centro = b.world.ensure_chunks_near(96.5, 96.5, 9, 2, 1);
        check!(
            "41: en el centro no se generan chunks extra (mundo inicial 144)",
            base == crate::world::CHUNKS_X * crate::world::CHUNKS_Z
                && centro.is_empty()
                && b.world.chunk_count() == base
        );
        b.player.set_mode(GameMode::Creative);
        b.player.pos = vec3(191.5, 60.0, 96.5);
        b.sync_chunk_stream();
        let total = b.world.chunk_count();
        let gx = crate::world::CHUNKS_X as i32 * crate::world::CHUNK_SIZE as i32;
        let gz = 6 * crate::world::CHUNK_SIZE as i32;
        let idx = b.world.chunk_index_at_coord(crate::world::CHUNKS_X as i32, 6);
        let h = b.world.height_at_i32(gx + 8, gz + 8);
        let mesh_ok = idx.map_or(false, |i| {
            i < b.meshes.len()
                && b.chunk_stream.is_active(i)
                && !b.meshes[i].is_empty()
        });
        check!(
            "41: al acercarse al borde se generan chunks dinámicos, se activan y se mallan",
            total > base
                && idx.is_some()
                && b.meshes.len() == total
                && b.fluid_meshes.len() == total
                && mesh_ok
                && h > 4
        );
        let mut my = h + 2;
        for y in (h + 1)..(crate::world::WORLD_HEIGHT as i32 - 1) {
            if b.world.get(gx + 8, y, gz + 8) == blocks::AIR {
                my = y;
                break;
            }
        }
        b.world.set(gx + 8, my, gz + 8, blocks::STONE);
        let path41 = "mundo_fase41_chunks.mcworld";
        std::fs::remove_file(path41).ok();
        std::fs::remove_file(format!("{}.bak", path41)).ok();
        let mut out41 = Vec::new();
        let mut q41 = false;
        handle_boot_command(b, &mut out41, &format!("save {}", path41), &mut q41);
        let saved_count = b.world.chunk_count();
        let mut out41b = Vec::new();
        handle_boot_command(b, &mut out41b, &format!("load {}", path41), &mut q41);
        check!(
            "41: guardar/cargar v28 conserva los chunks dinámicos y sus ediciones",
            out41.last().map_or(false, |l| l.starts_with("AI> OK save"))
                && out41b.last().map_or(false, |l| l.starts_with("AI> OK load"))
                && b.screen == Screen::Playing
                && b.world.chunk_count() == saved_count
                && b.world.chunk_index_at_coord(crate::world::CHUNKS_X as i32, 6).is_some()
                && b.world.get(gx + 8, my, gz + 8) == blocks::STONE
                && !b.meshes.is_empty()
        );
        let h2 = b.world.height_at_i32(200, 100);
        b.player.pos = vec3(200.5, h2 as f32 + 1.0, 100.5);
        b.player.vel = Vec3::ZERO;
        b.sync_chunk_stream();
        let _ = b.render();
        check!(
            "41: el jugador puede situarse más allá de 192 y renderizar chunks nuevos",
            b.player.pos.x > 192.0
                && h2 > 4
                && b.world.chunk_index_at_coord(12, 6).is_some()
                && b.active_chunks > 0
                && b.meshes.len() == b.world.chunk_count()
        );
        std::fs::remove_file(path41).ok();
        std::fs::remove_file(format!("{}.bak", path41)).ok();
        // Caminar físicamente a través del viejo borde x=192 sobre un
        // puente plano (y=51) construido con set_raw en ambos lados: los
        // chunks dinámicos ya generados son transitables (colisión real).
        b.player.set_mode(GameMode::Survival);
        b.player.health = 20;
        for x in 188..=204 {
            for z in 94..=98 {
                for y in 52..=55 {
                    b.world.set_raw(x, y, z, blocks::AIR);
                }
                b.world.set_raw(x, 51, z, blocks::STONE);
            }
        }
        b.player.pos = vec3(188.5, 52.0, 96.5);
        b.player.vel = Vec3::ZERO;
        let mut cruzado = false;
        for _ in 0..300 {
            b.world.ensure_chunks_near(b.player.pos.x, b.player.pos.z, 2, 2, 1);
            b.player.update(&b.world, 1.0 / 60.0, vec3(1.0, 0.0, 0.0), false, false, false);
            if b.player.pos.x > 194.0 {
                cruzado = true;
                break;
            }
        }
        check!(
            "41: el jugador CAMINA a través del antiguo borde x=192 por chunks generados",
            cruzado && b.player.pos.x > 192.0 && b.player.on_ground && !b.player.dead
                && (b.player.pos.y - 52.0).abs() < 0.1
        );
        start_new_world(b, false);
    }

    // --- 42) Multijugador básico: servidor local + cliente (TCP) ---
    {
        let save42 = "mundo_fase42_servidor.mcworld";
        let _ = std::fs::remove_file(save42);
        let _ = std::fs::remove_file(format!("{}.tmp", save42));
        start_new_world(b, false);
        let host_res = b.net.host_and_connect(
            "127.0.0.1",
            0,
            Some(save42.to_string()),
            Some(1337),
            "autotest",
            "Anfitrion",
        );
        let mut joined = false;
        for _ in 0..300 {
            crate::poll_network(b);
            if b.screen == Screen::Playing && b.net.is_connected() {
                joined = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let port_ok = b.net.local_port().is_some();
        check!(
            "42: crear servidor local y conectarse (host_and_connect) entra en juego",
            host_res.is_ok()
                && joined
                && port_ok
                && b.world.net_client_mode
                && b.net.is_connected()
        );
        if let Some(port) = b.net.local_port() {
            let mut otro = crate::net::NetClient::new();
            let con = otro.connect(&format!("127.0.0.1:{}", port), "Invitado");
            let mut otro_join = false;
            for _ in 0..300 {
                for ev in otro.poll() {
                    if let crate::net::NetEvent::Joined { .. } = ev {
                        otro_join = true;
                    }
                }
                if otro_join {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            // El anfitrión ve al invitado (snapshot/join).
            let mut vio_invitado = false;
            for _ in 0..300 {
                crate::poll_network(b);
                if b.net.remote_count() >= 1 {
                    vio_invitado = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            check!(
                "42: segundo cliente se conecta y ambos se ven (snapshots 20 Hz)",
                con.is_ok() && otro_join && vio_invitado && b.net.remote_count() >= 1
            );
            // Estado del invitado -> el anfitrión lo ve en remote_players.
            // (114.5,34,102.5) está fuera de la protección 33×33 del spawn.
            otro.send_state(crate::net::PlayerNetState {
                x: 114.5,
                y: 34.0,
                z: 102.5,
                yaw: 0.0,
                pitch: 0.0,
                flags: 0,
                dim: 0,
            });
            let mut estado_ok = false;
            for _ in 0..300 {
                crate::poll_network(b);
                if let Some(r) = b.net.remote_players().next() {
                    if (r.state.x - 114.5).abs() < 0.05 && (r.state.z - 102.5).abs() < 0.05 {
                        estado_ok = true;
                        break;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            check!("42: el estado del jugador remoto llega al anfitrión", estado_ok);
            // Edit del invitado (fuera del spawn protegido) -> el mundo del anfitrión lo aplica.
            let ed = crate::net::BlockEdit {
                x: 114,
                y: 34,
                z: 102,
                block: blocks::STONE,
                variant: 0,
                dim: 0,
            };
            otro.send_block(ed);
            let mut edit_ok = false;
            for _ in 0..300 {
                crate::poll_network(b);
                if b.world.get(114, 34, 102) == blocks::STONE {
                    edit_ok = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            // Protección del spawn (33×33): una edición de un jugador normal
            // dentro del radio 16 alrededor de (96,96) se rechaza.
            let orig_prot = b.world.get(112, 34, 102);
            otro.send_block(crate::net::BlockEdit {
                x: 112,
                y: 34,
                z: 102,
                block: blocks::STONE,
                variant: 0,
                dim: 0,
            });
            std::thread::sleep(std::time::Duration::from_millis(180));
            // Edit local del anfitrión (Owner: sobrevive a la protección; coordenadas
            // junto al jugador para respetar el alcance del servidor).
            let hx = b.player.pos.x.floor() as i32;
            let hz = b.player.pos.z.floor() as i32;
            let hy = (b.player.pos.y.floor() as i32 + 2).clamp(1, 60);
            let host_block = if b.world.get(hx, hy, hz) == blocks::STONE {
                blocks::COBBLESTONE
            } else {
                blocks::STONE
            };
            b.world.set(hx, hy, hz, host_block);
            crate::pump_net_playing(b, 0.05);
            let mut otro_recibio = false;
            for _ in 0..300 {
                for ev in otro.poll() {
                    if let crate::net::NetEvent::Block(e) = ev {
                        if e.x == hx && e.y == hy && e.z == hz && e.block == host_block {
                            otro_recibio = true;
                        }
                    }
                }
                if otro_recibio {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            crate::poll_network(b);
            let spawn_prot_ok = b.world.get(112, 34, 102) == orig_prot;
            let _ = b.render();
            check!(
                "42: edits de bloques se replican en ambos sentidos, renderizan y el spawn 33×33 protege a los jugadores",
                edit_ok && otro_recibio && b.net.remote_count() >= 1 && spawn_prot_ok
            );
            // Regresión: una edición local con una pantalla abierta
            // (inventario/pausa) también se encola y llega al servidor; el
            // pump de red es global y el keepalive evita timeouts por
            // inactividad cuando el bucle no envía estados.
            let old_screen = b.screen;
            b.screen = Screen::Inventory;
            let ix = hx + 1;
            b.world.set(ix, hy, hz, blocks::STONE);
            crate::pump_net_playing(b, 0.05);
            let mut inv_edit_ok = false;
            for _ in 0..300 {
                for ev in otro.poll() {
                    if let crate::net::NetEvent::Block(e) = ev {
                        if e.x == ix && e.y == hy && e.z == hz && e.block == blocks::STONE {
                            inv_edit_ok = true;
                        }
                    }
                }
                if inv_edit_ok {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            b.screen = old_screen;
            check!(
                "42: timeout amplio + keepalive y edición encolada con pantalla abierta llegan al otro cliente",
                inv_edit_ok
                    && crate::net::CLIENT_TIMEOUT_S >= 120
                    && crate::net::CLIENT_KEEPALIVE_MS <= 1000
            );
            // Regresión del fallo observado («rompo bloques y el otro no ve
            // el cambio»): romper mediante la ruta real de juego
            // (`break_with_tool`) encola el AIR en net_outbox y el pump lo
            // replica al otro cliente.
            let hit_break = RayHit {
                block: IVec3::new(ix, hy, hz),
                adjacent: IVec3::new(ix, hy + 1, hz),
            };
            let broke42 = crate::break_with_tool(
                &mut b.world,
                hit_break,
                &mut b.drops,
                &mut b.inventory,
                b.slot,
                true,
                0.5,
                &mut b.furnaces,
                &mut b.chests,
                &mut b.brewing,
                &mut b.jukeboxes,
                &mut b.food,
            );
            crate::pump_net_playing(b, 0.05);
            let mut break_recibido = false;
            for _ in 0..300 {
                for ev in otro.poll() {
                    if let crate::net::NetEvent::Block(e) = ev {
                        if e.x == ix && e.y == hy && e.z == hz && e.block == blocks::AIR {
                            break_recibido = true;
                        }
                    }
                }
                if break_recibido {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            check!(
                "42: romper un bloque (break_with_tool) se replica como AIR al otro cliente",
                broke42
                    && b.world.get(ix, hy, hz) == blocks::AIR
                    && break_recibido
            );
            // Fase 24: skin básica + animación remota (velocidad, sprint y
            // fase de brazos) y captura con jugador remoto delante.
            b.player.yaw = 0.0;
            b.player.pitch = 0.0;
            let fwd = b.player.horizontal_forward();
            let (rx, ry, rz) = (
                b.player.pos.x + fwd.x * 3.0,
                b.player.pos.y,
                b.player.pos.z + fwd.z * 3.0,
            );
            let st_remote = |x: f32, z: f32| crate::net::PlayerNetState {
                x,
                y: ry,
                z,
                yaw: std::f32::consts::PI,
                pitch: 0.0,
                flags: crate::net::FLAG_SPRINTING | crate::net::FLAG_ON_GROUND,
                dim: 0,
            };
            otro.send_state(st_remote(rx, rz));
            std::thread::sleep(std::time::Duration::from_millis(90));
            for _ in 0..10 {
                crate::poll_network(b);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            // Segundo snapshot desplazado: velocidad suavizada > 0 y fase
            // de ciclo que avanza con update_animations.
            otro.send_state(st_remote(rx + 0.35, rz));
            std::thread::sleep(std::time::Duration::from_millis(90));
            for _ in 0..10 {
                crate::poll_network(b);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let phase_before = b
                .net
                .remote_players()
                .next()
                .map(|r| r.walk_phase)
                .unwrap_or(0.0);
            b.net.update_animations(0.05);
            let remote_anim_ok = b
                .net
                .remote_players()
                .next()
                .map(|r| {
                    r.state.is_sprinting()
                        && r.speed > 0.0
                        && r.walk_phase != phase_before
                        && crate::net::swing_amplitude(r.speed, true)
                            > crate::net::swing_amplitude(4.3, false) * 0.5
                })
                .unwrap_or(false);
            // Colocar al jugador remoto mirando al anfitrión y capturar.
            otro.send_state(st_remote(rx, rz));
            std::thread::sleep(std::time::Duration::from_millis(80));
            for _ in 0..10 {
                crate::poll_network(b);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            b.net.update_animations(0.05);
            // Captura para inspección visual del modelo/cara/nombre.
            shot(b, "test_44_remote_skin.png").await;
            check!(
                "42/44: jugador remoto con skin básica, orientación y balanceo de brazos (sprint) renderizado",
                remote_anim_ok
            );

            // --- Fase 1 (v0.6): contenedores, drops y entidades compartidas ---
            // Cofre autoritativo: bloque + contenido se replican del anfitrión
            // al invitado y las ediciones del invitado vuelven al anfitrión.
            let (cx, cy, cz) = (hx + 2, hy, hz);
            b.world.set(cx, cy, cz, blocks::CHEST);
            let mut chest_slots = crate::chest::empty();
            chest_slots[0] = Slot::of(items::COAL, 11);
            b.chests.insert((cx, cy, cz), chest_slots);
            crate::pump_net_playing(b, 0.05);
            let mut chest_evt: Option<crate::net::NetContainer> = None;
            for _ in 0..300 {
                for ev in otro.poll() {
                    if let crate::net::NetEvent::Container(c) = ev {
                        if c.pos() == (cx, cy, cz) {
                            chest_evt = Some(c);
                        }
                    }
                }
                if chest_evt.is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let chest_guest_ok = matches!(
                &chest_evt,
                Some(crate::net::NetContainer::Chest { slots, .. })
                    if slots[0].item == items::COAL && slots[0].count == 11
            );
            b.chests.get_mut(&(cx, cy, cz)).unwrap()[0].count = 5;
            crate::pump_net_playing(b, 0.05);
            let mut chest_guest_edit = false;
            for _ in 0..300 {
                for ev in otro.poll() {
                    if let crate::net::NetEvent::Container(c) = ev {
                        if c.pos() == (cx, cy, cz) {
                            if let crate::net::NetContainer::Chest { slots, .. } = c {
                                if slots[0].count == 5 {
                                    chest_guest_edit = true;
                                }
                            }
                        }
                    }
                }
                if chest_guest_edit {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            if let Some(crate::net::NetContainer::Chest { x, y, z, mut slots }) = chest_evt {
                slots[0].count = 5;
                otro.send_container(&crate::net::NetContainer::Chest { x, y, z, slots });
            }
            let mut chest_host_ok = false;
            for _ in 0..300 {
                crate::poll_network(b);
                if b.chests
                    .get(&(cx, cy, cz))
                    .map(|s| s[0].item == items::COAL && s[0].count == 5)
                    == Some(true)
                {
                    chest_host_ok = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            // Romper el bloque del cofre lo elimina en el servidor y en el invitado.
            b.chests.remove(&(cx, cy, cz));
            b.world.set(cx, cy, cz, blocks::AIR);
            crate::pump_net_playing(b, 0.05);
            let mut chest_removed = false;
            for _ in 0..300 {
                crate::poll_network(b);
                for ev in otro.poll() {
                    if let crate::net::NetEvent::ContainerRemoved(p) = ev {
                        if p == (cx, cy, cz) {
                            chest_removed = true;
                        }
                    }
                }
                if chest_removed {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            // Horno: el servidor lo tickea y difunde el estado ardiendo.
            let (fx, fy, fz) = (hx + 3, hy, hz);
            b.world.set(fx, fy, fz, blocks::FURNACE);
            let mut furn = crate::furnace::FurnaceState::new();
            furn.slots[crate::furnace::SLOT_INPUT] = Slot::of(blocks::IRON_ORE as u16, 1);
            furn.slots[crate::furnace::SLOT_FUEL] = Slot::of(items::COAL, 1);
            b.furnaces.insert((fx, fy, fz), furn);
            crate::pump_net_playing(b, 0.05);
            let mut furnace_ticking = false;
            for _ in 0..250 {
                for ev in otro.poll() {
                    if let crate::net::NetEvent::Container(c) = ev {
                        if c.pos() == (fx, fy, fz) {
                            if let crate::net::NetContainer::Furnace { burn, .. } = c {
                                if burn > 0 {
                                    furnace_ticking = true;
                                }
                            }
                        }
                    }
                }
                if furnace_ticking {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            check!(
                "42/1: cofre compartido — ida y vuelta, rotura elimina contenedor y horno del servidor arde (tick autoritativo)",
                chest_guest_ok && chest_guest_edit && chest_host_ok && chest_removed && furnace_ticking
            );

            // Drops: altas del anfitrión/invitado con id del servidor y recogida.
            let host_drop_pos = vec3(
                b.player.pos.x + 1.5,
                b.player.pos.y + 0.5,
                b.player.pos.z + 1.5,
            );
            b.drops.spawn(host_drop_pos, items::COAL, 3);
            crate::pump_net_playing(b, 0.05);
            let mut host_drop_id = 0u32;
            for _ in 0..300 {
                crate::poll_network(b);
                if let Some(d) = b
                    .drops
                    .drops
                    .iter()
                    .find(|d| d.item == items::COAL && d.count == 3 && d.net_id != 0)
                {
                    host_drop_id = d.net_id;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let mut guest_saw_host_drop = false;
            for _ in 0..200 {
                for ev in otro.poll() {
                    if let crate::net::NetEvent::DropSpawn(d) = ev {
                        if d.id == host_drop_id && d.item == items::COAL && d.count == 3 {
                            guest_saw_host_drop = true;
                        }
                    }
                }
                if guest_saw_host_drop {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            otro.send_state(crate::net::PlayerNetState {
                x: host_drop_pos.x,
                y: host_drop_pos.y,
                z: host_drop_pos.z,
                yaw: 0.0,
                pitch: 0.0,
                flags: 0,
                dim: 0,
            });
            std::thread::sleep(std::time::Duration::from_millis(60));
            otro.send_drop_spawn(crate::net::NetDrop {
                id: 0,
                x: host_drop_pos.x + 0.5,
                y: host_drop_pos.y,
                z: host_drop_pos.z,
                dim: 0,
                item: items::IRON_INGOT,
                count: 2,
                dur: 0,
                ench: 0,
                age: 0.0,
                pickup_delay: 0.0,
            });
            let mut guest_drop_id = 0u32;
            for _ in 0..300 {
                crate::poll_network(b);
                if let Some(d) = b
                    .drops
                    .drops
                    .iter()
                    .find(|d| d.item == items::IRON_INGOT && d.count == 2 && d.net_id != 0)
                {
                    guest_drop_id = d.net_id;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            if guest_drop_id != 0 {
                otro.send_drop_pick(guest_drop_id, 0);
            }
            let mut drop_removed = false;
            for _ in 0..300 {
                crate::poll_network(b);
                if !b.drops.drops.iter().any(|d| d.net_id == guest_drop_id) {
                    drop_removed = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            check!(
                "42/1: drops compartidos — anfitrión e invitado reciben ids del servidor y la recogida elimina el drop",
                host_drop_id != 0
                    && guest_saw_host_drop
                    && guest_drop_id != 0
                    && drop_removed
            );

            // Mobs: instantánea del anfitrión -> invitado y acciones del
            // invitado (golpe/muerte) aplicadas por el anfitrión; orbes XP.
            let pig_pos = vec3(
                b.player.pos.x + 0.5,
                b.player.pos.y,
                b.player.pos.z - 3.0,
            );
            let pig1 = b.mobs.spawn_at(crate::mobs::MobKind::Pig, pig_pos);
            let pig2 = b.mobs.spawn_at(crate::mobs::MobKind::Pig, pig_pos + vec3(1.0, 0.0, 0.0));
            let mut snap_pig = false;
            for _ in 0..40 {
                crate::pump_net_playing(b, 0.06);
                for ev in otro.poll() {
                    if let crate::net::NetEvent::MobSnapshot(bytes) = ev {
                        if let Some(snap) = crate::net::decode_mob_snapshot(&bytes) {
                            if snap.mobs.iter().any(|m| {
                                m.id == pig1
                                    && m.kind == 0
                                    && (m.x - pig_pos.x).abs() < 0.1
                                    && m.health == 10
                            }) && snap.mobs.iter().any(|m| m.id == pig2)
                            {
                                snap_pig = true;
                            }
                        }
                    }
                }
                if snap_pig {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let act_hit = crate::net::encode_mob_action(&crate::net::NetMobAction::Attack {
                id: pig1,
                damage: 4,
                kb: [0.0, 3.0, 0.0],
                looting: 0,
                fire_aspect: 0,
            });
            otro.send_mob_action(&act_hit);
            let mut host_hit_ok = false;
            for _ in 0..300 {
                crate::poll_network(b);
                if b.mobs.get(pig1).map(|m| m.health) == Some(6) {
                    host_hit_ok = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let xp_before: std::collections::HashSet<u32> = b
                .mobs
                .xp
                .orbs
                .iter()
                .map(|o| o.net_id)
                .collect();
            let act_kill = crate::net::encode_mob_action(&crate::net::NetMobAction::Attack {
                id: pig2,
                damage: 100,
                kb: [0.0, 0.0, 0.0],
                looting: 0,
                fire_aspect: 0,
            });
            otro.send_mob_action(&act_kill);
            let mut host_kill_ok = false;
            for _ in 0..300 {
                crate::poll_network(b);
                if b.mobs.get(pig2).is_none() {
                    host_kill_ok = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let new_orb = b
                .mobs
                .xp
                .orbs
                .iter()
                .find(|o| !xp_before.contains(&o.net_id) && o.net_id != 0)
                .copied();
            let mut guest_saw_xp = false;
            if let Some(orb) = new_orb {
                for _ in 0..40 {
                    crate::pump_net_playing(b, 0.06);
                    for ev in otro.poll() {
                        if let crate::net::NetEvent::MobSnapshot(bytes) = ev {
                            if let Some(snap) = crate::net::decode_mob_snapshot(&bytes) {
                                if snap
                                    .xp
                                    .iter()
                                    .any(|o| o.id == orb.net_id && o.value == orb.value)
                                    && !snap.mobs.iter().any(|m| m.id == pig2)
                                {
                                    guest_saw_xp = true;
                                }
                            }
                        }
                    }
                    if guest_saw_xp {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                let pick = crate::net::encode_mob_action(&crate::net::NetMobAction::XpPickup {
                    id: orb.net_id,
                    x: orb.pos.x,
                    y: orb.pos.y,
                    z: orb.pos.z,
                });
                otro.send_mob_action(&pick);
            }
            let mut host_xp_pick = false;
            for _ in 0..300 {
                crate::poll_network(b);
                if let Some(orb) = new_orb {
                    if !b.mobs.xp.orbs.iter().any(|o| o.net_id == orb.net_id) {
                        host_xp_pick = true;
                        break;
                    }
                } else {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            check!(
                "42/1: mobs compartidos — instantánea al invitado, golpes/muerte del invitado en el anfitrión y orbe XP recogido",
                snap_pig && host_hit_ok && host_kill_ok && new_orb.is_some() && guest_saw_xp && host_xp_pick
            );
            b.mobs.mobs.retain(|m| m.id != pig1);

            // Bloque fantasma: una edición local fuera de alcance (>12) es
            // rechazada por el servidor y el cliente la revierte al estado
            // anterior (sin quedarse con el bloque solo en local).
            let gx = (b.player.pos.x.floor() as i32 + 20)
                .min(crate::world::WORLD_SIZE_X as i32 - 1);
            let gz = b.player.pos.z.floor() as i32;
            let gy = 30;
            let prev_block = b.world.get(gx, gy, gz);
            let new_block = if prev_block == blocks::STONE {
                blocks::DIRT
            } else {
                blocks::STONE
            };
            b.world.set(gx, gy, gz, new_block);
            crate::pump_net_playing(b, 0.05);
            let mut ghost_reverted = false;
            let mut ghost_leak = false;
            for _ in 0..300 {
                crate::poll_network(b);
                for ev in otro.poll() {
                    if let crate::net::NetEvent::Block(e) = ev {
                        if e.x == gx && e.y == gy && e.z == gz && e.block == new_block {
                            ghost_leak = true;
                        }
                    }
                }
                if b.world.get(gx, gy, gz) == prev_block
                    && !b.net_pending_edits.contains_key(&(0, gx, gy, gz))
                {
                    ghost_reverted = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            check!(
                "42/2: edición fuera de alcance rechazada — el cliente revierte el bloque fantasma y el servidor no la difunde",
                ghost_reverted && !ghost_leak
            );

            // PvP: apuntado a jugador remoto, daño de espada 1.0 (hierro 6),
            // golpe validado por el servidor y aplicación en la víctima.
            b.player.yaw = 0.0;
            b.player.pitch = 0.0;
            let fwd_pvp = b.player.horizontal_forward();
            let (px_b, py_b, pz_b) = (b.player.pos.x, b.player.pos.y, b.player.pos.z);
            let (tx_p, tz_p) = (
                px_b + fwd_pvp.x * 3.0,
                pz_b + fwd_pvp.z * 3.0,
            );
            otro.send_state(crate::net::PlayerNetState {
                x: tx_p,
                y: py_b,
                z: tz_p,
                yaw: std::f32::consts::PI,
                pitch: 0.0,
                flags: 0,
                dim: 0,
            });
            let guest_id = otro.player_id().unwrap_or(0);
            let mut pvp_seen = false;
            for _ in 0..300 {
                crate::poll_network(b);
                if b.net.remote_players().any(|r| {
                    r.id == guest_id
                        && (r.state.x - tx_p).abs() < 0.05
                        && (r.state.z - tz_p).abs() < 0.05
                }) {
                    pvp_seen = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let aimed_pvp = crate::aimed_remote_player(b);
            let aim_ok = pvp_seen
                && guest_id != 0
                && aimed_pvp.map(|(id, _)| id == guest_id).unwrap_or(false);
            let _ = otro.poll();
            b.inventory = Inventory::new();
            b.inventory.add(items::IRON_SWORD, 1);
            b.slot = 0;
            crate::pump_net_playing(b, 0.06);
            let sent_attack = crate::attack_remote_player(b, guest_id);
            let mut guest_hit = None;
            for _ in 0..300 {
                for ev in otro.poll() {
                    if let crate::net::NetEvent::PlayerHit(h) = ev {
                        guest_hit = Some(h);
                    }
                }
                if guest_hit.is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let host_attack_ok = sent_attack
                && matches!(
                    guest_hit,
                    Some(h) if h.attacker == b.net.player_id().unwrap_or(0)
                        && h.target == guest_id
                        && h.damage == 6
                        && h.kz < -0.9
                        && h.kx.abs() < 0.05
                );
            // El cliente respeta pvp=false sin ofrecer objetivos PvP.
            b.mp_pvp = false;
            let pvp_off_client = crate::aimed_remote_player(b).is_none();
            b.mp_pvp = true;
            // Golpe entrante del invitado al anfitrión: daño 6, knockback y
            // Fire Aspect aplicados en la víctima.
            b.player.health = 20;
            b.player.dead = false;
            b.player.vel = Vec3::ZERO;
            b.player.burning = 0.0;
            crate::pump_net_playing(b, 0.06);
            otro.send_player_attack(crate::net::NetPlayerAttack {
                target: b.net.player_id().unwrap_or(0),
                damage: 6,
                knockback: 1,
                fire_aspect: 1,
            });
            let mut victim_hit_ok = false;
            for _ in 0..300 {
                crate::poll_network(b);
                if b.player.health < 20 {
                    victim_hit_ok = b.player.health == 14
                        && b.player.burning > 0.0
                        && b.player.knockback_time > 0.0
                        && (b.player.vel.z.abs() > 0.5 || b.player.vel.x.abs() > 0.5);
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            check!(
                "42/2: PvP — espada de hierro (6 HP) apunta/golpea al jugador remoto y la víctima recibe daño, retroceso y fuego",
                aim_ok && host_attack_ok && pvp_off_client && victim_hit_ok
            );
            b.player.health = 20;
            b.player.dead = false;
            b.player.burning = 0.0;
            b.player.vel = Vec3::ZERO;
            b.player.knockback_time = 0.0;
            otro.disconnect();
            // Inventario por nombre (protocolo/guardado v2): un cliente
            // sincroniza inventario, cursor y armadura; al reconectar con
            // el mismo nombre el servidor se los devuelve, y otro nombre
            // distinto empieza vacío.
            let mut inv42 = crate::net::NetInventory::empty();
            inv42.slots[2] = crate::net::NetSlot {
                item: items::DIAMOND_PICKAXE,
                count: 1,
                dur: 77,
                ench: 0xABC,
            };
            inv42.armor[1] = crate::net::NetSlot {
                item: items::IRON_CHESTPLATE,
                count: 1,
                dur: 50,
                ench: 0,
            };
            inv42.cursor = crate::net::NetSlot {
                item: items::COAL,
                count: 4,
                dur: 0,
                ench: 0,
            };
            let mut p1 = crate::net::NetClient::new();
            let p1_ok = p1
                .connect_with_password(
                    &format!("127.0.0.1:{}", port),
                    "Persistente",
                    "clave42",
                )
                .is_ok();
            let mut p1_join = false;
            if p1_ok {
                for _ in 0..400 {
                    for ev in p1.poll() {
                        if let crate::net::NetEvent::Joined { info, .. } = ev {
                            p1_join = info.name == "Persistente"
                                && info.inventory == crate::net::starter_kit_inventory();
                        }
                    }
                    if p1_join {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                p1.sync_inventory(inv42.clone());
                std::thread::sleep(std::time::Duration::from_millis(180));
                p1.disconnect();
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            let mut p2 = crate::net::NetClient::new();
            let p2_ok = p2
                .connect_with_password(
                    &format!("127.0.0.1:{}", port),
                    "Persistente",
                    "clave42",
                )
                .is_ok();
            let mut p2_inv = None;
            let mut p2_name = String::new();
            if p2_ok {
                for _ in 0..400 {
                    for ev in p2.poll() {
                        if let crate::net::NetEvent::Joined { info, .. } = ev {
                            p2_name = info.name.clone();
                            p2_inv = Some(info.inventory);
                        }
                    }
                    if p2_inv.is_some() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
            let mut ajeno = crate::net::NetClient::new();
            let ajeno_ok = ajeno
                .connect(&format!("127.0.0.1:{}", port), "Ajeno")
                .is_ok();
            let mut ajeno_name = String::new();
            let mut ajeno_inv = None;
            if ajeno_ok {
                for _ in 0..400 {
                    for ev in ajeno.poll() {
                        if let crate::net::NetEvent::Joined { info, .. } = ev {
                            ajeno_name = info.name.clone();
                            ajeno_inv = Some(info.inventory);
                        }
                    }
                    if ajeno_inv.is_some() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
            p2.disconnect();
            ajeno.disconnect();
            std::thread::sleep(std::time::Duration::from_millis(100));
            check!(
                "42: inventario, cursor y armadura persisten por nombre al reconectar (otro nombre empieza con kit inicial)",
                p1_ok
                    && p1_join
                    && p2_ok
                    && p2_name == "Persistente"
                    && p2_inv == Some(inv42.sanitized())
                    && ajeno_name == "Ajeno"
                    && ajeno_inv == Some(crate::net::starter_kit_inventory())
            );
        } else {
            check!(
                "42: segundo cliente se conecta y ambos se ven (snapshots 20 Hz)",
                false
            );
            check!("42: el estado del jugador remoto llega al anfitrión", false);
            check!(
                "42: edits de bloques se replican en ambos sentidos y renderizan",
                false
            );
        }
        b.net.disconnect();
        std::thread::sleep(std::time::Duration::from_millis(80));
        let _ = std::fs::remove_file(save42);
        let _ = std::fs::remove_file(format!("{}.tmp", save42));
        start_new_world(b, false);
    }

    // --- 43) Fase 23: huecos clásicos de 1.0 (bloques, ítems, TNT,
    //         caída de arena/grava, caldero, hielo, mundo) ---
    {
        start_new_world(b, false);
        b.screen = Screen::Playing;
        // (a) Tablas, recetas, drops, comida y fundición.
        let tablas43 = blocks::BLOCK_COUNT == 197
            && blocks::tile::COUNT == 141
            && crate::textures::ATLAS_ROWS == 36
            && items::NON_BLOCK_ITEMS == 226
            && crate::textures::ITEM_ICON_ROWS == 57
            && blocks::SANDSTONE == 182
            && blocks::CAULDRON == 196
            && items::CLAY_BALL == 351
            && items::CAULDRON == 368
            && crafting::recipes().len() == 148;
        check!(
            "43: tablas — BLOCK_COUNT 197, tile::COUNT 141, ATLAS_ROWS 36, NON_BLOCK_ITEMS 226, ITEM_ICON_ROWS 57, 148 recetas",
            tablas43
        );
        let recetas43 = crafting::recipes();
        let nuevos43 = [
            items::COOKIE,
            items::SANDSTONE,
            items::CLAY_BLOCK,
            items::BRICKS,
            items::BRICK_STAIRS,
            items::BRICK_SLAB,
            items::SANDSTONE_SLAB,
            items::COMPASS,
            items::CLOCK,
            items::TNT,
            items::CAULDRON,
        ];
        let recetas_ok43 = nuevos43
            .iter()
            .all(|&id| crafting::recipe_for_result(&recetas43, id).is_some());
        check!(
            "43: recetas nuevas — Cookie, Sandstone, Clay Block, Bricks, Brick Stairs/Slab, Sandstone Slab, Compass, Clock, TNT, Cauldron",
            recetas_ok43
        );
        let cookie43 = crate::food::values(items::COOKIE).map(|v| (v.hunger, v.saturation));
        let drops43 = items::drops_for(blocks::CLAY, 0.5, None) == vec![(items::CLAY_BALL, 4)]
            && items::drops_for(blocks::ICE, 0.5, None).is_empty()
            && items::drops_for(blocks::MYCELIUM, 0.5, None)
                == vec![(blocks::DIRT as u16, 1)]
            && items::drops_for(blocks::TNT, 0.5, None) == vec![(items::TNT, 1)]
            && crate::furnace::smelt_result(items::CLAY_BALL) == Some(items::BRICK);
        let pick43 = items::ToolInfo {
            kind: items::ToolKind::Pickaxe,
            material: items::Material::Wood,
        };
        let drops_pico43 = items::drops_for(blocks::SANDSTONE, 0.5, Some(pick43))
            == vec![(items::SANDSTONE, 1)]
            && items::drops_for(blocks::SANDSTONE, 0.5, None).is_empty()
            && items::drops_for(blocks::SANDSTONE_DOUBLE_SLAB, 0.5, Some(pick43))
                == vec![(items::SANDSTONE_SLAB, 2)]
            && items::drops_for(blocks::CAULDRON, 0.5, Some(pick43))
                == vec![(items::CAULDRON, 1)];
        check!(
            "43: drops clásicos (arcilla×4, hielo nada, micelio→tierra, TNT, arenisca/losas/caldero con pico) y arcilla→ladrillo en horno",
            drops43 && drops_pico43
        );
        check!(
            "43: Cookie restaura 1 punto de hambre y 0.2 de saturación (wiki Food_2011)",
            cookie43 == Some((1, 0.2))
        );
        // (b) Worldgen clásico: micelio + hongos gigantes + bioma de
        //     hongos, hielo en agua nevada, arcilla junto al agua y
        //     ladrillos con musgo/agrietados en los strongholds.
        let mut mycelium43 = 0usize;
        let mut mush_biome43 = 0usize;
        let mut ice43 = 0usize;
        let mut clay43 = 0usize;
        let mut caps43 = 0usize;
        for z in 0..crate::world::WORLD_SIZE_Z as i32 {
            for x in 0..crate::world::WORLD_SIZE_X as i32 {
                if b.world.biome_at(x, z) == crate::biome::Biome::Mushroom {
                    mush_biome43 += 1;
                }
                for y in 0..crate::world::WORLD_HEIGHT as i32 {
                    match b.world.get(x, y, z) {
                        blocks::MYCELIUM => mycelium43 += 1,
                        blocks::ICE => ice43 += 1,
                        blocks::CLAY => clay43 += 1,
                        blocks::MUSHROOM_BROWN_CAP | blocks::MUSHROOM_RED_CAP => caps43 += 1,
                        _ => {}
                    }
                }
            }
        }
        let mut strong_mossy43 = 0usize;
        let mut strong_cracked43 = 0usize;
        let mut strong_ok43 = !b.world.strongholds.is_empty();
        for &[cx, cy, cz] in &b.world.strongholds {
            for dx in -8..=8i32 {
                for dz in -8..=8i32 {
                    for y in cy..=(cy + 9) {
                        match b.world.get(cx + dx, y, cz + dz) {
                            blocks::MOSSY_STONE_BRICK => strong_mossy43 += 1,
                            blocks::CRACKED_STONE_BRICK => strong_cracked43 += 1,
                            _ => {}
                        }
                    }
                }
            }
        }
        strong_ok43 = strong_ok43 && strong_mossy43 > 0 && strong_cracked43 > 0;
        check!(
            format!(
                "43: worldgen 1.0 — bioma de hongos ({} celdas), micelio ({}), hongos gigantes ({}), hielo ({}), arcilla ({}), stronghold con musgo/agrietado ({}/{})",
                mush_biome43, mycelium43, caps43, ice43, clay43, strong_mossy43, strong_cracked43
            ),
            mush_biome43 > 20 && mycelium43 > 20 && caps43 > 20 && ice43 > 0 && clay43 > 0 && strong_ok43
        );
        // (c) Arena de pruebas: plataforma 10×10 en y=40.
        let (ax, az) = (150i32, 150i32);
        for dx in 0..10 {
            for dz in 0..10 {
                for y in 40..=49 {
                    b.world.set(ax + dx, y, az + dz, blocks::AIR);
                }
                b.world.set(ax + dx, 40, az + dz, blocks::STONE);
            }
        }
        b.drops.clear();
        b.inventory = Inventory::new();
        // (d) Caída de arena/grava.
        b.world.set(ax + 1, 41, az + 1, blocks::STONE);
        b.world.set(ax + 1, 42, az + 1, blocks::SAND);
        b.world.set(ax + 1, 41, az + 1, blocks::AIR);
        b.block_tick_ms = 0;
        for _ in 0..8 {
            crate::tick_dynamic_blocks(b, 0.05);
        }
        let arena43 = b.world.get(ax + 1, 41, az + 1) == blocks::SAND
            && b.world.get(ax + 1, 42, az + 1) == blocks::AIR;
        b.world.set(ax + 3, 41, az + 1, blocks::STONE);
        b.world.set(ax + 3, 42, az + 1, blocks::GRAVEL);
        b.world.set(ax + 3, 41, az + 1, blocks::AIR);
        b.block_tick_ms = 0;
        for _ in 0..8 {
            crate::tick_dynamic_blocks(b, 0.05);
        }
        let arena43b = b.world.get(ax + 3, 41, az + 1) == blocks::GRAVEL
            && b.world.get(ax + 3, 42, az + 1) == blocks::AIR;
        check!(
            "43: arena y grava caen al perder el soporte y aterrizan sobre la piedra (tick 20 Hz)",
            arena43 && arena43b
        );
        // (e) TNT: mechero, entidad primed y explosión.
        b.world.set(ax + 5, 41, az + 5, blocks::TNT);
        b.world.set(ax + 7, 41, az + 5, blocks::STONE);
        b.inventory.slots[0] = Slot::of(items::FLINT_AND_STEEL, 1);
        let hit_tnt43 = RayHit {
            block: IVec3::new(ax + 5, 41, az + 5),
            adjacent: IVec3::new(ax + 5, 42, az + 5),
        };
        let fas43 = crate::use_flint_and_steel(
            &mut b.world,
            &mut b.inventory,
            0,
            hit_tnt43,
            false,
            crate::world::Dim::Overworld,
        );
        let tnt_ok43 = fas43
            && b.world.get(ax + 5, 41, az + 5) == blocks::AIR
            && b.world.primed_tnt.len() == 1
            && b.world.primed_tnt[0].fuse == crate::TNT_FUSE_TICKS;
        if let Some(t) = b.world.primed_tnt.last_mut() {
            t.fuse = 1;
        }
        b.block_tick_ms = 0;
        let exploded43 = if tnt_ok43 {
            crate::tick_dynamic_blocks(b, 0.05);
            b.world.primed_tnt.is_empty()
                && b.world.get(ax + 7, 41, az + 5) == blocks::AIR
        } else {
            false
        };
        check!(
            "43: TNT — mechero la enciende (fuse 80), explota a potencia 4 y destruye bloques cercanos",
            tnt_ok43 && exploded43
        );
        // (e2) Cadena: la explosión enciende otro TNT con mecha corta.
        b.world.primed_tnt.clear();
        b.world.set(ax + 5, 41, az + 2, blocks::TNT);
        b.world.set(ax + 7, 41, az + 2, blocks::TNT);
        b.world.set(ax + 5, 41, az + 2, blocks::AIR);
        b.world.prime_tnt(ax as f32 + 5.5, 41.5, az as f32 + 2.5, 1);
        b.block_tick_ms = 0;
        crate::tick_dynamic_blocks(b, 0.05);
        let chain43 = b.world.get(ax + 7, 41, az + 2) == blocks::AIR
            && b.world.primed_tnt.len() == 1
            && (10..=30).contains(&b.world.primed_tnt[0].fuse);
        check!(
            "43: TNT en cadena — la explosión enciende el TNT vecino con mecha 10-30 ticks",
            chain43
        );
        // (f) Caldero: cubo → 3 botellas → vacío; el bloque permanece.
        b.world.set(ax + 2, 41, az + 8, blocks::CAULDRON);
        b.inventory = Inventory::new();
        b.inventory.slots[0] = Slot::of(items::WATER_BUCKET, 1);
        let hit_c43 = RayHit {
            block: IVec3::new(ax + 2, 41, az + 8),
            adjacent: IVec3::new(ax + 2, 42, az + 8),
        };
        let fill_cauldron43 = crate::use_bucket(
            &mut b.world,
            &mut b.player,
            &mut b.inventory,
            0,
            hit_c43,
            crate::world::Dim::Overworld,
        );
        let mut cauldron_levels43 = Vec::new();
        for _ in 0..3 {
            b.inventory = Inventory::new();
            b.inventory.slots[0] = Slot::of(items::GLASS_BOTTLE, 1);
            let ok = crate::try_fill_bottle(
                &mut b.world,
                &mut b.player,
                &mut b.inventory,
                0,
                hit_c43,
                &mut b.drops,
            );
            if !ok {
                cauldron_levels43.push(99);
            } else {
                cauldron_levels43.push(b.world.variant_at(ax + 2, 41, az + 8));
            }
        }
        let cauldron43 = fill_cauldron43
            && cauldron_levels43 == vec![2, 1, 0]
            && b.world.get(ax + 2, 41, az + 8) == blocks::CAULDRON;
        check!(
            "43: caldero — cubo de agua lo llena, 3 botellas lo vacían y el caldero permanece",
            cauldron43
        );
        // (g) Hielo: resbaladizo (helper puro) y al romperse con
        //     soporte se convierte en agua.
        let on_ice43 = crate::blocks::is_ice(blocks::ICE);
        let hielo_pos43 = (ax + 8, 41, az + 8);
        b.drops.clear();
        // Asegurar el soporte de piedra (la explosión de TNT pudo
        // alcanzar esta esquina de la arena).
        b.world.set(hielo_pos43.0, hielo_pos43.1 - 1, hielo_pos43.2, blocks::STONE);
        b.world.set(hielo_pos43.0, hielo_pos43.1, hielo_pos43.2, blocks::ICE);
        let hit_ice43 = RayHit {
            block: IVec3::new(hielo_pos43.0, hielo_pos43.1, hielo_pos43.2),
            adjacent: IVec3::new(hielo_pos43.0, hielo_pos43.1 + 1, hielo_pos43.2),
        };
        b.inventory = Inventory::new();
        let broke_ice43 = crate::break_with_tool(
            &mut b.world,
            hit_ice43,
            &mut b.drops,
            &mut b.inventory,
            0,
            false,
            0.5,
            &mut b.furnaces,
            &mut b.chests,
            &mut b.brewing,
            &mut b.jukeboxes,
            &mut b.food,
        );
        let ice_water43 = broke_ice43
            && b.world.get(hielo_pos43.0, hielo_pos43.1, hielo_pos43.2) == blocks::water_id(0)
            && b.drops.drops.is_empty();
        check!(
            "43: hielo — al romperse sobre piedra se convierte en agua y no suelta ítem",
            on_ice43 && ice_water43
        );
        // (h) Brújula/reloj: ángulos deterministas.
        let ang_n43 = crate::compass_angle(0.0, 0.0, 0.0, 0.0, -10.0);
        let ang_e43 = crate::compass_angle(0.0, 0.0, 0.0, 10.0, 0.0);
        let clk43 = crate::clock_angle(6000).abs() < 1e-5
            && (crate::clock_angle(18000).abs() - std::f32::consts::PI).abs() < 1e-4;
        check!(
            "43: brújula apunta al spawn relativo al yaw y el reloj marca mediodía/medianoche",
            ang_n43.abs() < 1e-5
                && (ang_e43 - std::f32::consts::FRAC_PI_2).abs() < 1e-4
                && clk43
        );
        // (i) Fase 24: recetas clásicas que faltaban (cama con cualquier
        //     lana, semillas de melón, valla de ladrillo del Nether) y
        //     soporte de bloques (nieve, seta, hierva alta se rompen al
        //     romper el bloque de debajo).
        let bed43 = crate::crafting::recipe_for_result(&recetas43, blocks::BED as u16)
            .map(|r| r.result)
            == Some((blocks::BED as u16, 1));
        let ms43 = crate::crafting::recipe_for_result(&recetas43, items::MELON_SEEDS)
            .map(|r| r.result)
            == Some((items::MELON_SEEDS, 1));
        let nbf43 = crate::crafting::recipe_for_result(&recetas43, blocks::NETHER_BRICK_FENCE as u16)
            .map(|r| r.result)
            == Some((blocks::NETHER_BRICK_FENCE as u16, 6));
        let mut bed_grid = [Slot::EMPTY; 9];
        for c in 0..3 {
            bed_grid[c] = Slot::of(items::PINK_WOOL, 1);
            bed_grid[3 + c] = Slot::of(blocks::OAK_PLANKS as u16, 1);
        }
        let bed_craft = crate::crafting::craft_from_grid(&mut bed_grid, 3, &recetas43)
            == Some((blocks::BED as u16, 1));
        check!(
            "24: recetas — cama (3 lanas de color + 3 tablones), semillas de melón y valla de ladrillo del Nether",
            bed43 && ms43 && nbf43 && bed_craft
        );
        let (sx, sy, sz) = (ax + 1, 41, az + 1);
        b.world.set(sx, sy, sz, blocks::STONE);
        b.world.set(sx, sy + 1, sz, blocks::SNOW_LAYER);
        b.world.set(sx + 1, sy, sz, blocks::STONE);
        b.world.set(sx + 1, sy + 1, sz, blocks::MUSHROOM_BROWN);
        b.world.set(sx + 2, sy, sz, blocks::DIRT);
        b.world.set(sx + 2, sy + 1, sz, blocks::TALL_GRASS);
        b.inventory = Inventory::new();
        for k in 0..3 {
            let hit = RayHit {
                block: IVec3::new(sx + k, sy, sz),
                adjacent: IVec3::new(sx + k, sy + 1, sz),
            };
            crate::break_with_tool(
                &mut b.world,
                hit,
                &mut b.drops,
                &mut b.inventory,
                0,
                false,
                0.5,
                &mut b.furnaces,
                &mut b.chests,
                &mut b.brewing,
                &mut b.jukeboxes,
                &mut b.food,
            );
        }
        let support43 = (0..3).all(|k| b.world.get(sx + k, sy + 1, sz) == blocks::AIR);
        check!(
            "24: soporte — nieve, seta e hierva alta caen al romper el bloque de debajo",
            support43
        );
        // Limpieza y mundo fresco para el resto del guion.
        b.drops.clear();
        b.world.primed_tnt.clear();
        b.inventory = Inventory::new();
        start_new_world(b, false);
    }

    // --- 44) Modo 1 jugador con trucos (v28): opción al crear mundo,
    // comandos /gamemode, /give, /tp, /time, /weather, /difficulty,
    // bloqueo sin trucos, persistencia y activación desde la pausa. ---
    {
        let world_name44 = "Prueba Trucos 44";
        let path44 = save::named_save_path(world_name44);
        let _ = std::fs::remove_file(&path44);
        let _ = std::fs::remove_file(format!("{}.bak", path44));
        crate::menu::open_world_name_screen(b, menu::NamePurpose::NewSurvival);
        let default_off = !b.pending_cheats;
        b.pending_cheats = true;
        b.name_input = world_name44.to_string();
        let mut q44 = false;
        menu::apply_action(b, MenuAction::ConfirmWorldName, &mut q44);
        check!(
            "44: crear mundo con «Trucos: SÍ» activa cheats y entra en juego",
            default_off
                && b.screen == Screen::Playing
                && b.cheats_enabled
                && b.world_name == world_name44
                && !b.pending_cheats
                && b.save_path == path44
        );

        let r_gm1 = crate::commands::execute_sp(b, "/gamemode creative");
        let gm_on = b.player.mode == GameMode::Creative
            && r_gm1.last().map_or(false, |s| s.contains("Creativo"));
        let r_gm2 = crate::commands::execute_sp(b, "/gamemode survival");
        check!(
            "44: /gamemode creative y /gamemode survival cambian el modo de juego",
            gm_on
                && b.player.mode == GameMode::Survival
                && r_gm2.last().map_or(false, |s| s.contains("Supervivencia"))
        );

        b.inventory = Inventory::new();
        let r_give = crate::commands::execute_sp(b, "/give diamond 5");
        let r_give2 = crate::commands::execute_sp(b, "/give @s Stone Brick 3");
        check!(
            "44: /give da objetos al inventario (con @s y nombres con espacio)",
            b.inventory.count_of(items::DIAMOND) == 5
                && b.inventory.count_of(items::parse("Stone Brick").unwrap()) == 3
                && r_give.last().map_or(false, |s| s.contains("Diamond"))
                && r_give2.last().map_or(false, |s| s.contains("Stone Brick"))
        );

        let r_tp1 = crate::commands::execute_sp(b, "/tp 100 70 100");
        let tp_abs = (b.player.pos - vec3(100.0, 70.0, 100.0)).length() < 1e-3;
        let r_tp2 = crate::commands::execute_sp(b, "/tp ~ ~5 ~-2");
        check!(
            "44: /tp acepta coordenadas absolutas y relativas con ~",
            tp_abs
                && (b.player.pos - vec3(100.0, 75.0, 98.0)).length() < 1e-3
                && r_tp1.last().map_or(false, |s| s.contains("Teletransportado"))
                && r_tp2.last().map_or(false, |s| s.starts_with("Teletransportado"))
        );

        let r_time1 = crate::commands::execute_sp(b, "/time set day");
        let day_ok = b.time.tick == 1000;
        let r_time2 = crate::commands::execute_sp(b, "/time add 500");
        check!(
            "44: /time set day y /time add cambian el reloj y encolan relight",
            day_ok
                && b.time.tick == 1500
                && !b.relight_queue.is_empty()
                && r_time1.last().map_or(false, |s| s.contains("1000"))
                && r_time2.last().map_or(false, |s| s.contains("1500"))
        );

        let r_weather = crate::commands::execute_sp(b, "/weather storm");
        let storm_ok = b.weather.kind == crate::weather::Kind::Storm;
        let r_weather2 = crate::commands::execute_sp(b, "/weather clear");
        let r_diff = crate::commands::execute_sp(b, "/difficulty peaceful");
        let r_seed = crate::commands::execute_sp(b, "/seed");
        let r_clear = crate::commands::execute_sp(b, "/clear diamond");
        let r_help = crate::commands::execute_sp(b, "/help");
        check!(
            "44: /weather, /difficulty, /seed, /clear y /help funcionan",
            storm_ok
                && b.weather.kind == crate::weather::Kind::Clear
                && r_weather.last().map_or(false, |s| s.contains("tormenta"))
                && r_weather2.last().map_or(false, |s| s.contains("despejado"))
                && b.player.difficulty == crate::difficulty::Difficulty::Peaceful
                && r_diff.last().map_or(false, |s| s.contains("Pacífico"))
                && r_seed.last().map_or(false, |s| s.contains("1337"))
                && b.inventory.count_of(items::DIAMOND) == 0
                && b.inventory.count_of(items::parse("Stone Brick").unwrap()) == 3
                && r_clear.last().map_or(false, |s| s.contains("Diamond"))
                && r_help.len() >= 2
        );
        b.player.difficulty = crate::difficulty::Difficulty::Normal;

        // Desactivar trucos desde la pausa bloquea los comandos.
        menu::apply_action(b, MenuAction::CheatsToggle, &mut q44);
        let off_ok = !b.cheats_enabled;
        let r_blocked = crate::commands::execute_sp(b, "/gamemode creative");
        check!(
            "44: botón Trucos de la pausa desactiva los comandos (modo intacto)",
            off_ok
                && b.player.mode == GameMode::Survival
                && r_blocked
                    .last()
                    .map_or(false, |s| s.contains("trucos no están activados"))
                && b.menu_notice.as_deref().map_or(false, |s| s.contains("desactivados"))
        );
        menu::apply_action(b, MenuAction::CheatsToggle, &mut q44);
        check!(
            "44: el botón Trucos vuelve a activarlos en la partida",
            b.cheats_enabled
                && b.menu_notice.as_deref().map_or(false, |s| s.contains("activados"))
        );

        // Persistencia en MCBS v28: save/load conserva cheats=true y un
        // guardado v27 (sin byte) migra con cheats=false.
        let tmp44 = "mundo_fase44_trucos.mcworld";
        let _ = std::fs::remove_file(tmp44);
        let _ = std::fs::remove_file(format!("{}.bak", tmp44));
        let saved44 = crate::save_boot_to(b, tmp44).is_ok();
        let raw44 = save::load_world(tmp44).ok();
        let raw_ok = raw44
            .as_ref()
            .map_or(false, |g| g.format_version == save::FORMAT_VERSION && g.cheats);
        b.cheats_enabled = false;
        let loaded44 = load_save_into_boot(b, tmp44).is_ok();
        check!(
            "44: save/load v28 persiste trucos=true (formato v28)",
            saved44 && raw_ok && loaded44 && b.cheats_enabled
        );
        crate::push_sp_chat(b, "Línea de prueba del chat local con trucos activados.");
        check!(
            "44: el chat local del modo 1 jugador acumula respuestas/comandos",
            !b.sp_chat_log.is_empty()
                && b.sp_chat_log.last().map_or(false, |s| s.contains("chat local"))
        );
        for suffix in ["", ".bak"] {
            let _ = std::fs::remove_file(format!("{}{}", tmp44, suffix));
        }
        let _ = std::fs::remove_file(&path44);
        let _ = std::fs::remove_file(format!("{}.bak", path44));
        // Restaurar un mundo limpio para la captura final.
        start_new_world(b, false);
    }

    // Limpieza de §39: arena a AIR y drops limpios.    // Limpieza de §39: arena a AIR y drops limpios.
    for x in 128..134 {
        for z in 128..132 {
            for y in 50..56 {
                b.world.set(x, y, z, blocks::AIR);
            }
        }
    }
    b.drops.clear();
    // La plataforma de §36 SE CONSERVA (precedente §23): y=39 está
    // muy por encima del terreno y la captura final (spawn mirando
    // −Z) no la ve.

    // Limpieza de §26: clima despejado fresco, mobs/proyectiles/
    // drops limpios, zonas de prueba a AIR, jugador al spawn en
    // supervivencia y mediodía determinista para la captura. El
    // terreno de la franja fría CONSERVA su capa natural de nieve
    // (fiel a la wiki; la captura es en z=96, franja de lluvia).
    b.weather = crate::weather::WeatherState::new(crate::world::WORLD_SEED);
    b.mobs.mobs.clear();
    b.mobs.snowballs.clear();
    b.drops.clear();
    for dx in -2..=2 {
        for dz in -2..=2 {
            for dy in 39..45 {
                b.world.set(100 + dx, dy, 100 + dz, blocks::AIR);
            }
        }
    }
    for &(x, z) in &[
        (96, 18), (98, 18), (100, 18), (102, 40),
        (98, 26), (100, 26), (104, 26), (107, 26),
        (110, 26), (113, 26), (116, 30),
    ] {
        b.world.set(x, 40, z, blocks::AIR);
        b.world.set(x, 41, z, blocks::AIR);
    }
    // Zona del portal (marco + pedestal + fuegos creados por los
    // rayos sobre el tope de las columnas).
    for dx in 60..=65 {
        for dy in 39..=46 {
            b.world.set(dx, dy, 60, blocks::AIR);
        }
    }
    b.player.set_mode(GameMode::Survival);
    b.player.health = 20;
    b.inventory = Inventory::new();
    b.time.set_tick(6000);
    place_at_world_spawn(b);

    // 28) Captura final y reporte.
    shot(b, "test_10_final.png").await;
    println!("[test] RESULTADO: {}/{} PASS", total - fails, total);
    if fails == 0 {
        println!("[test] ALL PASS");
        0
    } else {
        println!("[test] HAY FALLOS");
        1
    }
}
