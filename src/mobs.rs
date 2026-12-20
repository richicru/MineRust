//! Fase 10 del roadmap — MOBS (wiki Mob / Pig / Sheep / Cow / Chicken /
//! Zombie / Skeleton / Creeper / Spider / Breeding / Explosion / Shears).
//!
//! Lógica PURA y testeable sin OpenGL (la física, la IA, el spawn, la
//! cría, el esquilado y las explosiones son funciones deterministas con un
//! PRNG propio). El dibujo de los modelos se hace en `main.rs` con cubos
//! originales (no se copian las skins de Mojang).
//!
//! Fidelidad 1.0 (valores de la wiki de noviembre de 2011):
//! - 8 mobs: 4 pasivos (Pig, Sheep, Cow, Chicken) y 4 hostiles (Zombie,
//!   Skeleton, Creeper, Spider).
//! - Drops de la época 1.0 (p.ej. la Araña SOLO suelta Hilos; el Spider
//!   Eye es de 1.9pre2 y NO existe aquí).
//! - Daño de espadas 1.0 (madera 4, piedra 5, hierro 6, diamante 7).
//! - Creeper: mecha de 30 ticks (1.5 s), potencia 3, daño máximo Normal 49.
//! - Cría con Trigo (Beta 1.9pr2), esquilar con Tijeras (2–4 de lana).
//! - Los no-muertos (zombie/esqueleto) arden con sol ≥15° y cielo abierto.
//!
//! Simplificaciones documentadas (ver ROADMAP): los mobs NO se persisten en
//! la partida (reaparecen de forma natural); no hay golpes críticos; la
//! detección rastrea al jugador a través de bloques una vez adquirido el
//! objetivo (wiki Mob); los tamaños de grupo de skeleton/creeper/spider se
//! simplifican; las flechas no se recogen; no hay colisión mob-mob ni
//! mob-jugador (los hostiles se detienen a ~1.5 bloques y dañan por
//! contacto con enfriamiento).

use macroquad::math::{vec3, Vec3};

use crate::blocks;
use crate::drops::DropManager;
use crate::items;
use crate::player::Player;
use crate::time::TimeState;
use crate::world::World;

// ---------------------------------------------------------------------------
// Constantes de simulación (época 1.0; wiki verificada)
// ---------------------------------------------------------------------------

/// Ticks de juego por segundo real (Minecraft corre a 20 ticks/s).
pub const TICKS_PER_SEC: f32 = 20.0;
/// Segundos de mundo por tick de juego.
pub const TICK_DT: f32 = 1.0 / TICKS_PER_SEC;

/// Gravedad de los mobs (bloques/s²; la misma del jugador).
pub const GRAVITY: f32 = 32.0;
/// Impulso de salto (auto-salto sobre obstáculos de 1 bloque).
pub const JUMP_SPEED: f32 = 9.0;
/// Tope de velocidad de caída.
pub const MAX_FALL_SPEED: f32 = 50.0;
/// Caída segura en bloques (el resto hace daño; wiki Falling).
pub const SAFE_FALL: f32 = 3.0;

/// Rango de detección de los mobs agresivos: 16 bloques (wiki Mob:
/// "mobs will chase a player within 16 blocks").
pub const DETECT_RANGE: f32 = 16.0;
/// Luz máxima a la que aparecen hostiles en la superficie (wiki Mob
/// spawning: "hostile mobs spawn at light level 7 or less").
pub const HOSTILE_SPAWN_LIGHT: u8 = 7;
/// La Araña se vuelve hostil con luz ≤ 9 alrededor o si la provocas
/// (wiki Spider 2011); de día con luz alta es neutral.
pub const SPIDER_AGGRO_LIGHT: u8 = 9;
/// Los hostiles desaparecen instantáneamente a >128 bloques del jugador
/// (wiki Mob despawn). Los pasivos persisten (limitados por el tope).
pub const DESPAWN_DIST: f32 = 128.0;

/// Tope de hostiles vivos: 70 (wiki Mob spawning).
pub const MAX_HOSTILES: usize = 70;
/// Tope de criaturas (pasivos) vivos: 10 (wiki Mob spawning).
pub const MAX_CREATURES: usize = 10;
/// Fase 22A (wiki Squid_2011): tope PROPIO de calamares vivos: 10 —
/// VALOR RELLENO (la wiki no da tope; el calamar NO cuenta para
/// MAX_CREATURES — spawn independiente en el mismo ciclo 30-40
/// ticks; ROADMAP 22A §3.1).
pub const SQUID_CAP: usize = 10;

/// Anillo de spawn natural: 24–48 bloques alrededor del jugador
/// (simplificación del radio de spawn de la wiki).
pub const SPAWN_MIN_DIST: f32 = 24.0;
pub const SPAWN_MAX_DIST: f32 = 48.0;
/// Intentos de spawn natural: cada 30–40 ticks.
pub const SPAWN_TRY_MIN: i32 = 30;
pub const SPAWN_TRY_MAX: i32 = 41;

// --- Creeper (wiki Creeper / Explosion) ---
/// Potencia de explosión de un Creeper (wiki: Power 3).
pub const CREEPER_POWER: f32 = 3.0;
/// Mecha: 30 ticks = 1.5 s (wiki Creeper: fuse 30 ticks).
pub const CREEPER_FUSE: u32 = 30;
/// La mecha se enciende a ≤2 bloques (centro a centro; wiki 2011: "within
/// one block", la wiki actual dice 3 — se elige 2.0–2.5 por fiabilidad).
pub const CREEPER_TRIGGER_DIST: f32 = 2.0;
/// La mecha se cancela si el jugador se aleja a >5 bloques o no hay línea
/// de visión (wiki Creeper: "cancels if the player moves away").
pub const CREEPER_CANCEL_DIST: f32 = 5.0;

// --- Enfriamientos y temporizadores (ticks de juego) ---
/// Invulnerabilidad tras recibir daño: 10 ticks (wiki Damage/Hurt).
pub const HURT_COOLDOWN: u32 = 10;
/// Duración de la animación de daño de un mob (tinte rojo + inclinación +
/// squash): 12 ticks = 0,6 s. Independiente de la inmunidad de 10 ticks para
/// que el golpe se vea aunque el siguiente llegue pronto.
pub const HURT_ANIM_TICKS: u32 = 12;
/// Inclinación máxima (radianes) del modelo al recibir un golpe: el mob se
/// echa hacia atrás en la dirección del empuje (efecto visual de impacto).
pub const HURT_TILT_RAD: f32 = 0.24;
/// Distancia máxima (bloques) entre `prev_pos` y `pos` que se interpola al
/// renderizar. Saltos mayores (teleport de Enderman, dragón, comandos IA)
/// se dibujan directamente en `pos` para no atravesar el mundo.
pub const INTERP_SNAP_DIST: f32 = 4.0;
/// Enfriamiento del daño por contacto: 20 ticks (1 golpe/s).
pub const ATTACK_COOLDOWN: u32 = 20;
/// Rebalanceo pedido por el usuario (17-dic-2026): «los animales y mobs
/// deberían ser algo más lentos». Factor sobre la velocidad horizontal de
/// TODOS los mobs (0.75 = 25 % más lentos que la cifra wiki de `speed`);
/// las estadísticas wiki de `MobStats` se conservan tal cual.
pub const MOB_SPEED_MULT: f32 = 0.75;
/// Rebalanceo pedido por el usuario: «revisa el daño que hacen porque
/// parece mucho». Porcentaje del daño de CONTACTO de los mobs al jugador
/// (60 % del valor Normal wiki, redondeado: zombi/pigman/enderman 5→3,
/// araña 2→1, blaze 3→2, slime grande 4→2, magma grande 6→4, dragón
/// 10→6). Los proyectiles/explosiones conservan sus valores wiki.
pub const MOB_CONTACT_DAMAGE_PCT: i32 = 60;
/// Fricción del retroceso horizontal de los mobs por tick (×0.72): el
/// empujón inicial se ve como un retroceso corto (~0.5–0.9 bloques) que
/// se detiene solo. Antes `vel.x/z` se sumaban al recibir daño pero la
/// física de mobs solo integraba `vel.y` (el empujón no se veía).
pub const MOB_KNOCKBACK_DECAY: f32 = 0.72;

/// Daño de contacto efectivo de un mob tras el rebalanceo:
/// `base + bonus` × [`MOB_CONTACT_DAMAGE_PCT`] %, redondeado y mínimo 1
/// si había daño positivo (0 sigue siendo 0 — Tiny slime no daña).
pub fn scaled_contact_damage(base: i32, bonus: i32) -> i32 {
    let total = base + bonus;
    if total <= 0 {
        0
    } else {
        ((total * MOB_CONTACT_DAMAGE_PCT + 50) / 100).max(1)
    }
}
/// Enfriamiento del disparo del Esqueleto: 30 ticks (1.5 s).
pub const SHOOT_COOLDOWN: u32 = 30;
/// Modo amor: 600 ticks = 30 s (wiki Breeding: el amor caduca ~30 s).
pub const LOVE_TICKS: u32 = 600;
/// Enfriamiento de cría de los padres: 5 min = 6000 ticks (wiki Breeding).
pub const BREED_COOLDOWN: u32 = 6000;
/// Un bebé crece en 24000 ticks = 20 min (wiki Breeding).
pub const GROW_UP_TICKS: u32 = 24000;
/// La lana de la oveja esquilada rebrota a los 4800 ticks = 4 min
/// (simplificación temporal; la wiki no fija valor exacto en la época).
pub const WOOL_REGROW_TICKS: u32 = 4800;

// --- Fase 22B (lanas de colores y ovejas de colores;
// ROADMAP 22B §3) ---------------------------------------------------

/// Color de lana de una oveja de SPAWN NATURAL (wiki Sheep_2011,
/// galería de spawn): tirada 0-9999 POR OVEJA (no por grupo):
/// white 81.84% / light gray 5% / gray 5% / black 5% / brown 3% /
/// pink 0.16%. Devuelve el data value 0-15 (mismo orden que la
/// página Wool: 0=white … 15=black).
pub fn sheep_color_roll(rng: &mut Rng) -> u8 {
    // range(0, 10000) = [0, 10000) = 0..9999 → 10000 valores, para
    // que los porcentajes de la wiki salgan EXACTOS (pink 16/10000 =
    // 0.16%; total 8184+500+500+500+300+16 = 10000).
    let r = rng.range(0, 10000);
    if r < 8184 {
        0 // white (81.84%)
    } else if r < 8684 {
        8 // light gray (5%)
    } else if r < 9184 {
        7 // gray (5%)
    } else if r < 9684 {
        15 // black (5%)
    } else if r < 9984 {
        12 // brown (3%)
    } else {
        6 // pink (0.16%)
    }
}

/// Tinte → color de lana (data values; wiki Dye_2011/Sheep_2011):
/// ink sac→negra (15), rosa→roja (14), cactus→verde (13), cacao→
/// marrón (12), lapis→azul (11), purple→10, cyan→9, light gray→8,
/// gray→7, pink→6, lime→5, diente de león→amarilla (4), light blue
/// →3, magenta→2, orange→1, bone meal→blanca (0 — no-op sobre lana
/// blanca). `None` si el ítem NO es un tinte.
pub fn dye_color(item: u16) -> Option<u8> {
    Some(match item {
        items::INK_SAC => 15,
        items::ROSE_RED => 14,
        items::CACTUS_GREEN => 13,
        items::COCOA_BEANS => 12,
        items::LAPIS => 11,
        items::PURPLE_DYE => 10,
        items::CYAN_DYE => 9,
        items::LIGHT_GRAY_DYE => 8,
        items::GRAY_DYE => 7,
        items::PINK_DYE => 6,
        items::LIME_DYE => 5,
        items::DANDELION_YELLOW => 4,
        items::LIGHT_BLUE_DYE => 3,
        items::MAGENTA_DYE => 2,
        items::ORANGE_DYE => 1,
        items::BONE_MEAL => 0,
        _ => return None,
    })
}

/// Color de lana (data value 0-15) → ÍTEM de lana: 0 → Wool blanca
/// (24); c ≥ 1 → 318 + (c − 1) (ORANGE_WOOL..BLACK_WOOL). Lo usan
/// el esquilmado y la muerte de ovejas de color (ROADMAP 22B §3.2).
pub fn wool_item_for_color(color: u8) -> u16 {
    if color == 0 {
        blocks::WOOL as u16
    } else {
        items::ORANGE_WOOL + color as u16 - 1
    }
}
/// La gallina pone un huevo cada 6000–12000 ticks (wiki Chicken:
/// "every 6000-12000 ticks").
pub const EGG_MIN: i32 = 6000;
pub const EGG_MAX: i32 = 12000;

// --- Flecha del Esqueleto (wiki Skeleton / Arrow) ---
/// Daño de la flecha en Normal: 4 (wiki Arrow 2011).
pub const ARROW_DAMAGE: i32 = 4;
/// Velocidad inicial de la flecha (bloques/s).
pub const ARROW_SPEED: f32 = 28.0;
/// Gravedad de la flecha (más suave que la de los mobs para que el arco
/// sea plausible a distancia de combate; simplificación documentada).
pub const ARROW_GRAVITY: f32 = 12.0;
/// Vida máxima de una flecha suelta en el aire: 200 ticks (10 s).
pub const ARROW_MAX_AGE: u32 = 200;

// --- Fase 16A: Arco y flechas del jugador (wiki Bow 2011, rev 207868) ---
/// Carga máxima del arco en ticks (1 s). La wiki no da cifra ("Holding
/// right-click will pull back the string and send the arrow flying
/// faster/farther when released"); aproximación documentada en ROADMAP
/// 16A §3.
pub const BOW_CHARGE_MAX: u32 = 20;
/// Vida de una flecha CLAVADA: wiki Arrow — "remain there for exactly
/// a minute" = 1200 ticks.
pub const ARROW_STUCK_AGE: u32 = 1200;
/// Ticks de inmunidad a flechas de un mob tras ser impactado (wiki
/// Arrow: "Immediately after hitting the target, there is a cooldown
/// during which the target will be immune to further arrow damage").
/// La wiki no da cifra; ~0.5 s documentado en ROADMAP 16A §4.
pub const ARROW_CD_TICKS: u32 = 10;
/// Radio de RECOGIDA de una flecha clavada del jugador (horizontal en
/// XZ + ventana vertical que cubre la altura del jugador; ROADMAP 16A
/// §4: "You are able to re-collect these arrows").
pub const ARROW_PICKUP_RADIUS: f32 = 0.9;
/// Velocidad de la flecha del jugador (bloques/s): lineal en la carga,
/// `MIN + (MAX-MIN)·ratio` → 6/26/46 para ratio 0/0.5/1. Da los
/// alcances de la wiki disparando en paralelo (~3 sin cargar / ~15
/// medio / ~24 máximo) desde la altura del ojo.
pub const PLAYER_ARROW_SPEED_MIN: f32 = 6.0;
pub const PLAYER_ARROW_SPEED_MAX: f32 = 46.0;
/// Daño de la flecha del jugador a carga completa (wiki Bow#Using: "a
/// fully charged arrow CONSISTENTLY deals 9 damage" — la "rare chance
/// of 10" se OMITE por determinismo de tests, documentado).
pub const PLAYER_ARROW_DAMAGE_MAX: i32 = 9;

/// Daño de la flecha del jugador según la ratio de carga (0..=1):
/// interpolación LINEAL POR TRAMOS que pasa por los tres valores de
/// la wiki — (0, 1) "1 if not charged at all", (0.5, 6) "6 if charged
/// to medium", (1, 9) "CONSISTENTLY deals 9 damage". Redondeo al
/// entero más cercano.
pub fn player_arrow_damage(ratio: f32) -> i32 {
    if ratio >= 1.0 {
        PLAYER_ARROW_DAMAGE_MAX
    } else if ratio >= 0.5 {
        6 + ((ratio - 0.5) * 6.0).round() as i32
    } else {
        1 + (ratio * 10.0).round() as i32
    }
}

/// Velocidad de la flecha del jugador según la ratio de carga (linear
/// 6 → 46 bloques/s).
pub fn player_arrow_speed(ratio: f32) -> f32 {
    PLAYER_ARROW_SPEED_MIN + (PLAYER_ARROW_SPEED_MAX - PLAYER_ARROW_SPEED_MIN) * ratio
}

// ---------------------------------------------------------------------------
// Fase 13D — Mobs del Nether (wiki Ghast / Blaze / Zombie Pigman /
// Magma Cube / Monster Spawner, revisiones congeladas 2011-11-19/20).
// ---------------------------------------------------------------------------

/// Ghast: alcance de objetivo de 100 bloques (wiki Ghast: "can target
/// a player up to 100 blocks away").
pub const GHAST_TARGET_RANGE: f32 = 100.0;
/// Ghast: "When the player comes within about sixteen blocks, the
/// Ghast will open range and attempt to gain altitude".
pub const GHAST_KEEP_DISTANCE: f32 = 16.0;
/// Ghast: cadencia de disparo (la wiki no da cifra; 2 s es una
/// aproximación coherente con "fairly slow" proyectil y ráfagas
/// espaciadas — simplificación documentada).
pub const GHAST_SHOOT_COOLDOWN: u32 = 40;
/// Velocidad del fireball de Ghast: rectilíneo, SIN gravedad (wiki
/// Ghast: "straight trajectory unaffected by gravity"). La cifra
/// ("fairly slow") se calibra a 8 bloques/s — aproximación documentada.
pub const GHAST_FIREBALL_SPEED: f32 = 8.0;
/// Daño de impacto DIRECTO de un fireball de Ghast: 10 corazones = 20
/// (wiki Ghast: "A direct hit from point blank range will deal a full
/// 10 hearts of damage"; 1.9pre3+).
pub const GHAST_DIRECT_DAMAGE: i32 = 20;
/// Potencia de la EXPLOSIÓN del fireball de Ghast para la curva de
/// daño: con [`explosion_damage`] da máx. 17 a bocadillo (wiki Ghast
/// infobox: "Maximum explosion damage: 17").
pub const GHAST_BLAST_POWER: f32 = 1.0;
/// Potencia de DESTRUCCIÓN de bloques de la explosión: la wiki dice
/// "fences and other less resistant blocks will be destroyed" — con
/// resistencia = dureza×2 (convención de este clon) una potencia de
/// creeper (3) sería desproporcionada; 1.5 abre cráteres moderados.
/// Calibración documentada. El Nether Brick es inmune (wiki Nether
/// Fortress: "materials that Ghast fireballs can't destroy").
pub const GHAST_BLOCK_BLAST: f32 = 1.5;
/// Blaze: ráfaga de 3 fireballs (wiki Blaze: "three round burst of
/// fireballs").
pub const BLAZE_BURST_SHOTS: u32 = 3;
/// Blaze: "they catch fire for a short while before making their
/// attack" — carga de 1.5 s (aproximación documentada).
pub const BLAZE_CHARGE_TICKS: u32 = 30;
/// Blaze: separación entre fireballs de la ráfaga (0.25 s —
/// aproximación documentada).
pub const BLAZE_BURST_INTERVAL: u32 = 5;
/// Blaze: "After the attack they have a short cool down" (2 s —
/// aproximación documentada).
pub const BLAZE_COOLDOWN: u32 = 40;
/// Velocidad del fireball de Blaze: NO explosivo y NO desviable (wiki
/// Blaze: "Blaze Fireballs are not explosive, and cannot be
/// deflected"). Calibrada a 10 bloques/s — aproximación documentada.
pub const BLAZE_FIREBALL_SPEED: f32 = 10.0;
/// Daño del fireball de Blaze + ignición: la wiki solo fija el daño
/// cuerpo a cuerpo Normal (3); se reutiliza para el proyectil
/// (aproximación documentada).
pub const BLAZE_FIREBALL_DAMAGE: i32 = 3;
/// Vida de la llama que inicia el fireball de Blaze en el jugador: 10 s
/// (mismo valor que [`crate::fire`] y el jugador).
pub const BLAZE_IGNITE_LIFE: u32 = 200;
/// Zombie Pigman: radio de agregación "about a dozen blocks" CENTRADO
/// en el pigman atacado (wiki Zombified Piglin: "all zombie pigmen
/// within a certain radius (about a dozen blocks) become hostile ...
/// The hostility radius is centered around the zombie pigmen that is
/// attacked").
pub const PIGMAN_AGGRO_RADIUS: f32 = 12.0;
/// Zombie Pigman: "revert to a neutral state after a certain amount
/// of time (if left alone)" (wiki Zombified Piglin, update del 10 Nov
/// 2010). La wiki no da cifra: 60 s — aproximación documentada.
pub const PIGMAN_FORGIVE_TICKS: u32 = 1200;
/// Zombie Pigman: "roam the Nether in packs of 4-10" (wiki
/// Zombified Piglin).
pub const PIGMAN_GROUP_MIN: i32 = 4;
pub const PIGMAN_GROUP_MAX: i32 = 10;
/// Magma Cube: "move slowly, jumping forward every two seconds or
/// so" en estado pasivo (wiki Magma Cube) — 40 ticks.
pub const MAGMA_JUMP_INTERVAL: u32 = 40;
/// Magma Cube provocado: "jump towards them more quickly" — la mitad
/// del intervalo (aproximación documentada).
pub const MAGMA_AGGRO_JUMP_INTERVAL: u32 = 20;
/// Impulso vertical de salto del magma cube (bloques/s; calibrado para
/// saltos de ~1.5 bloques con GRAVITY=32 — aproximación documentada).
pub const MAGMA_JUMP_SPEED: f32 = 9.8;
/// Magma Cube: al morir se divide — "Large ones split into 2-4 and
/// medium ones always split into 4" (wiki Magma Cube, comentario de
/// la época; el infobox fija 3 tamaños Big/Small/Tiny). Tiny no se
/// divide.
pub const MAGMA_SPLIT_MIN: i32 = 2;
pub const MAGMA_SPLIT_MAX: i32 = 4;
// --- Fase 16D (wiki Slime 2011 + Slimeball_2011 rev 207740) ---
/// Slime: intervalo de salto en pasivo. La wiki 2011 de slime NO da
/// cifra; se usa el precedente Magma Cube ("every two seconds or
/// so" = 40 ticks) — relleno documentado en ROADMAP 16D.
pub const SLIME_JUMP_INTERVAL: u32 = 40;
/// Slime provocado: "Slimes hop faster when pursuing a player"
/// (trivia wiki Slime) — la mitad del intervalo (precedente magma).
pub const SLIME_AGGRO_JUMP_INTERVAL: u32 = 20;
/// Impulso vertical del salto del slime (precedente Magma Cube:
/// calibrado para ~1.5 bloques con GRAVITY=32).
pub const SLIME_JUMP_SPEED: f32 = 9.8;
/// Slime: al morir SIEMPRE se divide (aunque haya overkill —
/// "Since 1.9 prerelease, slimes always split upon death even if
/// they take overkill damage") en 2-4 menores ("As of Beta 1.9
/// Pre-release 6, slimes can split into 2-4 smaller slimes"). El
/// Tiny NO se divide.
pub const SLIME_SPLIT_MIN: i32 = 2;
pub const SLIME_SPLIT_MAX: i32 = 4;
/// Tiny slime: "A tiny slime will yield 0-2 slimeballs upon death"
/// (wiki Slime). Los tamaños grandes NO sueltan ítems (sólo se
/// dividen).
pub const SLIMEBALL_DROP_MIN: i32 = 0;
pub const SLIMEBALL_DROP_MAX: i32 = 2;
/// Tiny slime: "Tiny slimes deal no direct damage to the player or
/// other entities, but can push them" — impulso horizontal hacia
/// afuera del slime (b/s; relleno documentado: el clon no tiene
/// knockback — el empuje SOBRESCRIBE la velocidad por tick).
pub const SLIME_TINY_PUSH_SPEED: f32 = 4.0;
/// Pool hostil ponderado: "slimes have 90% less chances of being
/// picked for spawning compared to the other 4 hostile mobs"
/// (wiki Slime) — comparación POR especie: slime 1/51 y cada
/// especie del clon 10/51 (5 especies × 10 + 1 = 51).
pub const SLIME_SPAWN_POOL: i32 = 51;
/// Slime: "spawn=Up to level 40 in specific chunks, any light
/// level" (wiki Slime) — y ≤ 40 e IGNORA la luz.
pub const SLIME_MAX_Y: i32 = 40;

/// Vida máxima de un fireball en el aire: 200 ticks (10 s). Los de
/// Ghast tienen "unlimited or very long range" en la práctica (wiki
/// Ghast) — el tope evita fireballs eternos en cavernas grandes.
pub const FIREBALL_MAX_AGE: u32 = 200;

/// Altura solar (sin(15°) ≈ 0.2588) a partir de la cual los no-muertos
/// arden con cielo abierto (wiki Zombie/Skeleton 2011: "when the sun is
/// 15 degrees or greater above the ground").
pub const SUN_BURN_HEIGHT: f32 = 0.2588;

// ---------------------------------------------------------------------------
// Fase 14B (wiki Enderman / Ender Pearl / Eye of Ender / Bed, rev
// 18-nov-2011 congelada en .wiki_research/). Todas las cifras citadas
// en el ROADMAP §Fase 14B.
// ---------------------------------------------------------------------------

/// Alcance de la MIRADA que provoca al Enderman ("Endermen are not
/// hostile until the player looks at them", wiki Enderman). La wiki no
/// fija distancia; 64 bloques es el alcance de mira vanilla de la
/// época (aproximación documentada).
pub const STARE_RANGE: f32 = 64.0;
/// El Enderman hostil teletransporta "when the player closes in on
/// them to strike" (wiki Enderman): a < 3 bloques con un 25% de
/// probabilidad por tick (aproximación documentada; el teleport
/// constante impediría combatirlo).
pub const ENDERMAN_TP_DIST: f32 = 3.0;
/// Radio del destino de teleport: 4–16 bloques (aproximación
/// documentada; "Hostile Endermen will teleport away ... may teleport
/// into inaccessible caves or to the surface", wiki Enderman).
pub const ENDERMAN_TP_MIN: f32 = 4.0;
pub const ENDERMAN_TP_MAX: f32 = 16.0;
/// Enfriamiento entre teleports: 20 ticks (1 s).
pub const ENDERMAN_TP_CD: u32 = 20;
/// Daño por contacto con agua/lava: 1 HP por tick ("Endermen take
/// damage from coming in contact with water ... and sunlight", wiki
/// Enderman; el valor por tick es la aproximación vanilla documentada).
pub const ENDERMAN_WATER_DAMAGE: i32 = 1;
/// Velocidad/gravedad de la perla lanzada: 24 bloques/s y gravedad 12
/// (la misma de las flechas; aproximación documentada — la wiki no da
/// cifras de trayectoria).
pub const PEARL_SPEED: f32 = 24.0;
pub const PEARL_GRAVITY: f32 = 12.0;
pub const PEARL_MAX_AGE: u32 = 100;
/// "Teleporting causes 5 points of damage" (wiki Ender Pearl: el daño
/// del teleport es "falling damage").
pub const PEARL_DAMAGE: i32 = 5;
// --- Fase 15C (wiki Splash Potion 2011) ----------------------------
/// Velocidad/gravedad/despawn de la splash lanzada: 20 bloques/s
/// (1 bloque/tick), gravedad 12 (la de las perlas) y 100 ticks de
/// vida (aproximación documentada — la wiki no da cifras de
/// trayectoria).
pub const SPLASH_SPEED: f32 = 20.0;
pub const SPLASH_GRAVITY: f32 = 12.0;
pub const SPLASH_MAX_AGE: u32 = 100;
// --- Fase 16F (wiki Snowball_2011 rev 207838) ---
/// Física de la Snowball lanzada: espeja la de la Splash Potion
/// (aproximación documentada — la wiki no da cifras de trayectoria;
/// ROADMAP 16F §3.5).
pub const SNOWBALL_SPEED: f32 = 20.0;
pub const SNOWBALL_GRAVITY: f32 = 12.0;
pub const SNOWBALL_MAX_AGE: u32 = 100;
/// Daño al impactar: la wiki sólo lista Blazes y Ender Dragons —
/// "deals 3 damage points" al Blaze (convención {{hp|N}}: el
/// fireball de Blaze hace 3 HP) y 1 HP al Ender Dragon (wiki
/// Ender Dragon: 1 HP por snowball, convención {{hp|1}} de
/// Ghast/Blaze). El resto de mobs NO recibe daño (sólo knockback).
pub const SNOWBALL_DAMAGE_BLAZE: i32 = 3;
pub const SNOWBALL_DAMAGE_DRAGON: i32 = 1;
/// Knockback al impactar en un mob (wiki Snowball: "knockback";
/// relleno documentado ROADMAP 16F §3.5: dirección del vuelo ×6.0
/// + 4.0 hacia arriba).
pub const SNOWBALL_KNOCKBACK: f32 = 6.0;
pub const SNOWBALL_KNOCK_UP: f32 = 4.0;
/// "The effects of Splash potions travel roughly five blocks from the
/// place it lands" (wiki Trivia).
pub const SPLASH_RADIUS: f32 = 5.0;
/// Caída de duración con la distancia: mult = 1 − 0.75·(d/R)
/// (interpretación documentada de "the duration shortening the
/// further away an entity is from the center"): 100% en el centro,
/// 25% en el borde.
pub const SPLASH_FALLOFF: f32 = 0.75;
/// "Splash potions can do minor explosive pushing damage" SIN daño
/// ("this does not seem to harm Creepers and Skeletons in Creative
/// Mode") → impulso de velocidad alejándose del impacto
/// (interpretación documentada de "minor"): 5.0 horizontal + 3.5
/// vertical en el centro, escalado por (1 − d/R).
pub const SPLASH_KB_H: f32 = 5.0;
pub const SPLASH_KB_V: f32 = 3.5;
/// El ojo flota "three seconds" (60 ticks) "in the direction of the
/// nearest Stronghold" cubriendo "about fifteen blocks" (wiki Eye of
/// Ender): 5 bloques/s horizontal + 3 vertical (aproximación
/// documentada).
pub const EYE_FLOAT_TICKS: u32 = 60;
pub const EYE_H_SPEED: f32 = 5.0;
pub const EYE_V_SPEED: f32 = 3.0;
/// "When the player throws it within twenty blocks of the Stronghold's
/// portal, it will float toward the ground directly above the portal"
/// (wiki Eye of Ender).
pub const EYE_HOME_RANGE: f32 = 20.0;
pub const EYE_DESCENT_SPEED: f32 = 6.0;
pub const EYE_GRAVITY: f32 = 12.0;
pub const EYE_MAX_AGE: u32 = 200;
/// Potencia de la explosión de cama en el Nether/End ("Beds placed in
/// the Nether will explode ... Placing a bed in The End and sleeping in
/// it will explode as well", wiki Bed). La wiki no da cifra; "the
/// explosion may very likely be enough to kill you, even with armor
/// on" → 5 (aproximación documentada; el creeper es 3).
pub const BED_EXPLOSION_POWER: f32 = 5.0;

// ---------------------------------------------------------------------------
// Fase 14C — Ender Dragon + End Crystal (wiki Ender Dragon / End Crystal)
// ---------------------------------------------------------------------------

/// HP máximo del dragón (wiki Ender Dragon infobox: `health=200`). Se
/// usa para topar la curación de los cristales.
pub const DRAGON_MAX_HEALTH: i32 = 200;
/// Velocidad de vuelo del dragón (bloques/s). La wiki no da cifra →
/// 8.0 (aproximación documentada; "fly directly at the player").
pub const DRAGON_SPEED: f32 = 8.0;
/// Alcance de la MIRADA que hace huir al dragón ("The Enderdragon will
/// flee when looked at", wiki Ender Dragon). Mismo alcance de mira que
/// el Enderman (STARE_RANGE = 64; aproximación documentada).
pub const DRAGON_FLEE_RANGE: f32 = STARE_RANGE;
/// Distancia (3D, entre centros) a la que el dragón ataca al jugador
/// con su golpe "flying" (daño 10 + empuje grande). La wiki no da
/// cifra → 4.0 (aproximación documentada; la caja es 5×3×5).
pub const DRAGON_ATTACK_RANGE: f32 = 4.0;
/// Potencia de la explosión de MUERTE del dragón ("will detonate",
/// wiki Ender Dragon). La wiki no da cifra → 3.0 (aproximación de
/// creeper, documentada). NO daña al jugador (simplificación: la
/// "detonación" es el efecto de muerte; el santuario aparece intacto).
pub const DRAGON_DEATH_POWER: f32 = 3.0;
/// Rango de curación del cristal: "periodically charged by nearby End
/// Crystals" (wiki Ender Dragon) / "their primary purpose is to
/// recharge the health of Enderdragons" (wiki End Crystal). "Nearby"
/// no se cuantifica → 48 bloques (aproximación documentada). El haz NO
/// exige línea de visión ("The healing beam is not obstructed by
/// entities or blocks", trivia End Crystal).
pub const CRYSTAL_HEAL_RANGE: f32 = 48.0;
/// Curación por cristal: 1 HP por segundo (cada 20 ticks). La wiki no
/// da cifra (aproximación documentada — "almost impossible to kill the
/// enderdragon with them active" implica una curación lenta pero
/// constante).
pub const CRYSTAL_HEAL_AMOUNT: i32 = 1;
pub const CRYSTAL_HEAL_TICKS: u32 = 20;
/// Potencia de la explosión del cristal al morir ("When attacked, they
/// explode, leaving a block of Bedrock in their place", wiki End
/// Crystal). La wiki no da cifra → 3.0 (aproximación documentada). SÍ
/// daña al jugador ("the resulting explosion might not only hurt the
/// player, but throw them off the tower").
pub const CRYSTAL_EXPLOSION_POWER: f32 = 3.0;
/// Daño al dragón cuando un cristal que lo estaba curando muere ("If
/// the Enderdragon is regenerating from a crystal when it is
/// destroyed, then the Enderdragon will take about a small amount of
/// damage", wiki End Crystal). "A small amount" → 5 (aproximación
/// documentada).
pub const CRYSTAL_DEATH_DRAGON_DAMAGE: i32 = 5;
/// Altura mínima de vuelo del dragón (sobre la isla; evita que caiga
/// al vacío bajo la elipsoide). La isla vive en y≈26..46; 30 deja al
/// dragón banda segura (aproximación documentada).
pub const DRAGON_MIN_Y: f32 = 30.0;

// ---------------------------------------------------------------------------
// PRNG propio (splitmix64; el de textures.rs es privado)
// ---------------------------------------------------------------------------

/// PRNG determinista splitmix64 (mismo algoritmo que el resto del clon).
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Entero en `[lo, hi)` (hi > lo).
    pub fn range(&mut self, lo: i32, hi: i32) -> i32 {
        lo + (self.next_u64() % (hi - lo) as u64) as i32
    }

    /// Flotante en `[0, 1)`.
    pub fn f01(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
}

// ---------------------------------------------------------------------------
// Tipos de mob y sus estadísticas (wikiMob + páginas de cada mob, 2011)
// ---------------------------------------------------------------------------

/// Los 8 mobs del clon en la época 1.0.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MobKind {
    Pig,
    Sheep,
    Cow,
    Chicken,
    Zombie,
    Skeleton,
    Creeper,
    Spider,
    // Fase 16D (wiki Slime): mob que SE DIVIDE al morir (4 tamaños:
    // Tiny/Small/Big/Huge); spawn en slime chunks y ≤ 40.
    Slime,
    // Fase 13D (wiki The Nether: "The Nether is home to four Mobs"):
    Ghast,
    Blaze,
    ZombiePigman,
    MagmaCube,
    // Fase 14B (wiki Enderman): neutral hasta que lo miras; teleporta.
    Enderman,
    // Fase 14C (wiki Ender Dragon / End Crystal): el JEFE del End y
    // los cristales que lo curan sobre los pilares.
    EnderDragon,
    EndCrystal,
    // Fase 22A (wiki Squid_2011): calamar — mob PASIVO del AGUA
    // («spawn in water»; «always passive towards the player ... even
    // if attacked»); suelta sacos de tinta (0-3). El 17º del clon.
    Squid,
}

impl MobKind {
    pub const ALL: [MobKind; 17] = [
        MobKind::Pig,
        MobKind::Sheep,
        MobKind::Cow,
        MobKind::Chicken,
        MobKind::Zombie,
        MobKind::Skeleton,
        MobKind::Creeper,
        MobKind::Spider,
        MobKind::Slime,
        MobKind::Ghast,
        MobKind::Blaze,
        MobKind::ZombiePigman,
        MobKind::MagmaCube,
        MobKind::Enderman,
        MobKind::EnderDragon,
        MobKind::EndCrystal,
        // Fase 22A (wiki Squid_2011): el calamar — 17º mob del clon.
        MobKind::Squid,
    ];

    /// Nombre original (wiki).
    pub fn name(self) -> &'static str {
        match self {
            MobKind::Pig => "Pig",
            MobKind::Sheep => "Sheep",
            MobKind::Cow => "Cow",
            MobKind::Chicken => "Chicken",
            MobKind::Zombie => "Zombie",
            MobKind::Skeleton => "Skeleton",
            MobKind::Creeper => "Creeper",
            MobKind::Spider => "Spider",
            MobKind::Slime => "Slime",
            MobKind::Ghast => "Ghast",
            MobKind::Blaze => "Blaze",
            MobKind::ZombiePigman => "Zombie Pigman",
            MobKind::MagmaCube => "Magma Cube",
            MobKind::Enderman => "Enderman",
            MobKind::EnderDragon => "Ender Dragon",
            MobKind::EndCrystal => "End Crystal",
            MobKind::Squid => "Squid",
        }
    }

    /// Resuelve un token ("Pig", "pig", "zombie"...) a MobKind.
    pub fn from_token(tok: &str) -> Option<MobKind> {
        let n: String = tok
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .flat_map(|c| c.to_lowercase())
            .collect();
        MobKind::ALL.into_iter().find(|k| {
            k.name()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .flat_map(|c| c.to_lowercase())
                .eq(n.chars())
        })
    }

    /// ¿Hostil? (wiki Mob: hostile vs passive). Los cuatro mobs del
    /// Nether cuentan como hostiles para los topes de spawn; el Zombie
    /// Pigman es NEUTRAL hasta que se le provoca (wiki Zombified
    /// Piglin: "not initially hostile ... if a single member is
    /// attacked") — mismo patrón que la Araña (neutral de día) y que
    /// el Enderman (Fase 14B; wiki Enderman: "Endermen are not hostile
    /// until the player looks at them"): cuentan para el tope de
    /// hostiles pero su agresividad vive en `provoked`.
    pub fn is_hostile(self) -> bool {
        matches!(
            self,
            MobKind::Zombie
                | MobKind::Skeleton
                | MobKind::Creeper
                | MobKind::Spider
                // Fase 16D (wiki Slime): hostil (cuenta para el tope
                // de spawn; "They do NOT spawn in peaceful mode" — el
                // clon es SIEMPRE Normal, decisión documentada).
                | MobKind::Slime
                | MobKind::Ghast
                | MobKind::Blaze
                | MobKind::ZombiePigman
                | MobKind::MagmaCube
                | MobKind::Enderman
                // Fase 14C: el dragón es hostil (el jefe). El cristal
                // NO es hostil (es una estructura curativa; no ataca y
                // no cuenta para el tope de hostiles).
                | MobKind::EnderDragon
        )
    }

    /// ¿Es un mob del Nether (Fase 13D)? Los cuatro son INMUNES al
    /// fuego y a la lava: Ghast ("immune to fire and lava"), Blaze
    /// (su elemento es el fuego), Zombie Pigman ("mostly immune to
    /// lava and fire" — la combustión espontánea del Overworld es
    /// COSMÉTICA, "without appearing to cause them any harm") y Magma
    /// Cube (habita la lava). tampoco arden con sol.
    pub fn is_nether_mob(self) -> bool {
        matches!(
            self,
            MobKind::Ghast | MobKind::Blaze | MobKind::ZombiePigman | MobKind::MagmaCube
        )
    }

    pub fn is_passive(self) -> bool {
        !self.is_hostile()
    }

    /// ¿Se cura del veneno en vez de dañarse? (Fase 15C; wiki Splash
    /// Potion 2011, tabla "Mob Effects": "Healed by Poison: Slime,
    /// Spiders" + "Healed by Poison & Instant Harm: Skeletons, Zombie
    /// Pigmen, Zombies"). El Slime no existe en el clon.
    pub fn poison_resistant(self) -> bool {
        matches!(
            self,
            MobKind::Spider | MobKind::Zombie | MobKind::Skeleton | MobKind::ZombiePigman
        )
    }

    /// Estadísticas de la especie (wiki: HP, velocidad, daño).
    pub fn stats(self) -> MobStats {
        match self {
            // Wiki Pig: 10 HP, velocidad 0.25 (×20 = 5.0 bloques/s).
            MobKind::Pig => MobStats {
                health: 10,
                speed: 5.0,
                width: 0.9,
                height: 0.9,
                contact_damage: 0,
                burns_in_daylight: false,
            },
            // Wiki Sheep: 8 HP, velocidad 0.23 (→ 4.6).
            MobKind::Sheep => MobStats {
                health: 8,
                speed: 4.6,
                width: 0.9,
                height: 1.3,
                contact_damage: 0,
                burns_in_daylight: false,
            },
            // Wiki Cow: 10 HP, velocidad 0.2 (→ 4.0).
            MobKind::Cow => MobStats {
                health: 10,
                speed: 4.0,
                width: 0.9,
                height: 1.3,
                contact_damage: 0,
                burns_in_daylight: false,
            },
            // Wiki Chicken: 4 HP, velocidad 0.25 (→ 5.0).
            MobKind::Chicken => MobStats {
                health: 4,
                speed: 5.0,
                width: 0.4,
                height: 0.7,
                contact_damage: 0,
                burns_in_daylight: false,
            },
            // Wiki Zombie: 20 HP, velocidad 0.23 (→ 4.6), daño Normal 5.
            MobKind::Zombie => MobStats {
                health: 20,
                speed: 4.6,
                width: 0.6,
                height: 1.8,
                contact_damage: 5,
                burns_in_daylight: true,
            },
            // Wiki Skeleton: 20 HP, velocidad 0.25 (→ 5.0); ataca con
            // flechas (daño Normal 4), sin daño por contacto.
            MobKind::Skeleton => MobStats {
                health: 20,
                speed: 5.0,
                width: 0.6,
                height: 1.8,
                contact_damage: 0,
                burns_in_daylight: true,
            },
            // Wiki Creeper: 20 HP, velocidad 0.25 (→ 5.0); su daño es la
            // explosión (potencia 3), no el contacto. NO arde de día.
            MobKind::Creeper => MobStats {
                health: 20,
                speed: 5.0,
                width: 0.6,
                height: 1.7,
                contact_damage: 0,
                burns_in_daylight: false,
            },
            // Wiki Spider: 16 HP, velocidad 0.3 (→ 6.0), daño Normal 2.
            // NO arde de día (no es no-muerto).
            MobKind::Spider => MobStats {
                health: 16,
                speed: 6.0,
                width: 1.4,
                height: 0.9,
                contact_damage: 2,
                burns_in_daylight: false,
            },
            // Wiki Ghast: 10 HP; flota (sin gravedad propia); SIN daño
            // por contacto (su ataque son los fireballs explosivos). La
            // velocidad de vuelo se calibra a 2.5 bloques/s ("ghasts
            // are agile and can move quite quickly" — aproximación
            // documentada). Caja 4×4×4 (wiki: "4 by 4 by 4 block
            // cubes").
            MobKind::Ghast => MobStats {
                health: 10,
                speed: 2.5,
                width: 4.0,
                height: 4.0,
                contact_damage: 0,
                burns_in_daylight: false,
            },
            // Wiki Blaze: 20 HP, daño Normal 3; vuela AL DETECTAR al
            // jugador ("They will not start flying unless they spot
            // the player"). Velocidad de vuelo 3.0 (aproximación
            // documentada).
            MobKind::Blaze => MobStats {
                health: 20,
                speed: 3.0,
                width: 0.6,
                height: 1.8,
                contact_damage: 3,
                burns_in_daylight: false,
            },
            // Wiki Zombie Pigman: 22 HP (post-1.9pre3), daño Normal 5
            // ("each member will deal 5 of damage to the player per
            // sword hit"), velocidad 0.23 (→ 4.6, "a player cannot
            // outrun zombie pigmen without sprinting"). NEUTRAL: solo
            // persigue si está provocado.
            MobKind::ZombiePigman => MobStats {
                health: 22,
                speed: 4.6,
                width: 0.6,
                height: 1.8,
                contact_damage: 5,
                burns_in_daylight: false,
            },
            // Wiki Magma Cube: estadísticas del tamaño GRANDE (las de
            // los demás tamaños viven en [`magma_stats`]).
            MobKind::MagmaCube => magma_stats(2),
            // Fase 16D: el Slime varía por tamaño (0-3); el valor por
            // defecto es BIG (paralelo del precedente "Magma Cubes nacen
            // GRANDES" de spawn_at).
            MobKind::Slime => slime_stats(2),
            // Wiki Enderman (rev 18-nov-2011): infobox "before 1.9pre3:
            // 20 HP" — EN 1.0 SON 20 HP (los 40 HP llegaron en 1.9pre3).
            // Daño Normal 5 ("Normal: 5"). "Their exact size is
            // 0.6x0.6x2.9". Arde con sol como zombie/esqueleto ("take
            // damage from ... sunlight (like zombies and skeletons)";
            // "they burned in sunlight before 1.9"). Velocidad 0.3 →
            // 6.0 (la wiki no la lista; valor vanilla de la época,
            // aproximación documentada en el ROADMAP 14B).
            MobKind::Enderman => MobStats {
                health: 20,
                speed: 6.0,
                width: 0.6,
                height: 2.9,
                contact_damage: 5,
                burns_in_daylight: true,
            },
            // Wiki Ender Dragon (infobox): 200 HP, daño 10. Vuela (sin
            // gravedad); la velocidad de vuelo no la da la wiki → 8.0
            // bloques/s (aproximación documentada). Caja 5×3×5
            // (aproximación documentada — la wiki no da cifras; grande
            // para flechas/cuerpo a cuerpo). NO arde ("No longer catch
            // fire", trivia B1.9pre5).
            MobKind::EnderDragon => MobStats {
                health: 200,
                speed: 8.0,
                width: 5.0,
                height: 3.0,
                contact_damage: 10,
                burns_in_daylight: false,
            },
            // Wiki End Crystal: HP no especificado en la wiki congelada
            // → 10 HP (aproximación documentada). Estacionario (velocidad
            // 0), sin daño por contacto (su "ataque" es la explosión al
            // morir). Caja 0.8×0.8 (aproximación).
            MobKind::EndCrystal => MobStats {
                health: 10,
                speed: 0.0,
                width: 0.8,
                height: 0.8,
                contact_damage: 0,
                burns_in_daylight: false,
            },
            // Wiki Squid (infobox congelada): health=10 ({{hp|10}}
            // literal), «spawn=Any depth water, any light level».
            // Velocidad 0.10 b/tick = 2.0 bloques/s — VALOR RELLENO
            // (la wiki calla la cifra; referencia: pig 0.25 → 5.0).
            // Daño por contacto 0 (pasivo: «do not deliberately
            // interact with the player, even if attacked»). NO arde
            // al sol (el clon limita el ardor solar a no-muertos —
            // la wiki es ambigua «burn like any land mob»,
            // documentado en ROADMAP 22A §3.1). Caja: el manto mide
            // ~0.75×0.85×0.75 + tentáculos 0.45 bajo el manto
            // (diseño de cajas original — ROADMAP 22A §3.1).
            MobKind::Squid => MobStats {
                health: 10,
                speed: 2.0,
                width: 0.75,
                height: 1.3,
                contact_damage: 0,
                burns_in_daylight: false,
            },
        }
    }
}

/// Estadísticas de un Magma Cube por tamaño (wiki Magma Cube
/// infobox): Big 20 HP/6 daño, Small 6/4, Tiny 2/2. `size`: 0 = Tiny,
/// 1 = Small, 2 = Big. Saltarines: la velocidad horizontal solo se
/// aplica en el impulso de salto (calibraciones documentadas).
pub fn magma_stats(size: u8) -> MobStats {
    match size {
        0 => MobStats {
            health: 2,
            speed: 3.6,
            width: 0.4,
            height: 0.4,
            contact_damage: 2,
            burns_in_daylight: false,
        },
        1 => MobStats {
            health: 6,
            speed: 3.0,
            width: 0.8,
            height: 0.8,
            contact_damage: 4,
            burns_in_daylight: false,
        },
        _ => MobStats {
            health: 20,
            speed: 2.4,
            width: 2.0,
            height: 2.0,
            contact_damage: 6,
            burns_in_daylight: false,
        },
    }
}

/// Estadísticas de un Slime por tamaño (wiki Slime infobox + galería
/// de tamaños): Tiny 0.6 / Small 1.2 / Big 2.4 (galería 2011) y Huge
/// 4.8 (patrón de duplicación — relleno documentado). HP 1/4/16/32 y
/// daño 0/2/4/10 (infobox: "Tiny: 0 (pushing only)"). `size`: 0 =
/// Tiny, 1 = Small, 2 = Big, 3 = Huge. Las velocidades de salto son
/// relleno documentado siguiendo el precedente Magma Cube (la wiki
/// 2011 de slime no da cifras).
pub fn slime_stats(size: u8) -> MobStats {
    match size {
        0 => MobStats {
            health: 1,
            speed: 3.6,
            width: 0.6,
            height: 0.6,
            contact_damage: 0, // Tiny: empuja, NO daña (wiki).
            burns_in_daylight: false,
        },
        1 => MobStats {
            health: 4,
            speed: 3.0,
            width: 1.2,
            height: 1.2,
            contact_damage: 2,
            burns_in_daylight: false,
        },
        2 => MobStats {
            health: 16,
            speed: 2.4,
            width: 2.4,
            height: 2.4,
            contact_damage: 4,
            burns_in_daylight: false,
        },
        _ => MobStats {
            health: 32,
            speed: 1.8,
            width: 4.8,
            height: 4.8,
            contact_damage: 10,
            burns_in_daylight: false,
        },
    }
}

/// Estadísticas con tamaño (los Magma Cubes varían por `size`; el
/// resto ignoran el campo).
#[inline]
pub fn mob_stats(kind: MobKind, size: u8) -> MobStats {
    if kind == MobKind::MagmaCube {
        magma_stats(size)
    } else if kind == MobKind::Slime {
        // Fase 16D: clamp defensivo (spawns y división ya clampean).
        slime_stats(size.min(3))
    } else {
        kind.stats()
    }
}

/// Estadísticas derivadas de [`MobKind::stats`].
#[derive(Clone, Copy, Debug)]
pub struct MobStats {
    /// Vida máxima en HP.
    pub health: i32,
    /// Velocidad de movimiento en bloques/s (valor wiki × 20).
    pub speed: f32,
    /// Anchura de la caja de colisión (bloques).
    pub width: f32,
    /// Altura de la caja de colisión (bloques).
    pub height: f32,
    /// Daño por contacto en Normal (0 = no hace por contacto).
    pub contact_damage: i32,
    /// ¿Arde con sol ≥15° y cielo abierto? (no-muertos).
    pub burns_in_daylight: bool,
}
// ---------------------------------------------------------------------------
// Fase 16D: JavaRandom (LCG de 48 bits) + slime chunks
// ---------------------------------------------------------------------------

/// Port fiel del LCG de 48 bits de `java.util.Random` (la fórmula de
/// slime chunks de la wiki Slime 2011 lo exige literal: "Random rnd =
/// new Random(...)"). Verificado contra OpenJDK (el LCG es idéntico
/// en todos los JDK: semilla ^ 0x5DEECE66D, multiplicador
/// 0x5DEECE66D, incremento 0xB, máscara 2^48-1; `next(bits)` =
/// `(int)(seed >>> (48 - bits))` con extensión de signo).
#[derive(Clone, Debug)]
pub struct JavaRandom {
    seed: i64,
}

impl JavaRandom {
    pub fn new(seed: i64) -> JavaRandom {
        JavaRandom {
            seed: (seed ^ 0x5DEECE66D) & ((1i64 << 48) - 1),
        }
    }

    /// `next(bits)`: un paso del LCG y los `bits` altos con extensión
    /// de signo a 32 bits (como el cast `(int)` de Java).
    fn next(&mut self, bits: u32) -> i32 {
        self.seed = self
            .seed
            .wrapping_mul(0x5DEECE66D)
            .wrapping_add(0xB)
            & ((1i64 << 48) - 1);
        (self.seed >> (48 - bits)) as i32
    }

    /// `nextInt(bound)` uniforme [0, bound) — port del bucle de
    /// rechazo de OpenJDK: `for (u = r; u - (r = u % bound) + m < 0;
    /// u = next(31));` con aritmética int CON DESBORDAMIENTO (el
    /// rechazo salta cuando `u - r + m` desborda, es decir u ≥
    /// 2^31 − 2^31 % bound). La rama de potencia de 2 es idéntica
    /// (el clon sólo usa bound=10, pero se porta fiel).
    pub fn next_int(&mut self, bound: i32) -> i32 {
        let m = bound - 1;
        let mut r = self.next(31);
        if bound & m == 0 {
            // Potencia de 2: bits altos por multiplicación.
            r = ((bound as i64 * r as i64) >> 31) as i32;
        } else {
            let mut u = r;
            loop {
                r = u % bound; // resto truncado (igual que Java).
                if (u.wrapping_sub(r)).wrapping_add(m) >= 0 {
                    break;
                }
                u = self.next(31);
            }
        }
        r
    }
}

/// ¿El chunk (cx, cz) es un SLIME CHUNK? Fórmula EXACTA de la wiki
/// Slime 2011 (código Java 1.0):
///
/// ```text
/// Random rnd = new Random(seed + (long)(x*x*0x4c1906) + (long)(x*0x5ac0db)
///     + (long)(z*z)*0x4307a7L + (long)(z*0x5f24f) ^ 0x3ad8025f);
/// rnd.nextInt(10) == 0    →  chunk de slimes (~10%)
/// ```
///
/// Fidelidad Java: `x*x*0x4c1906` y `x*0x5ac0db` se calculan en int
/// (con desbordamiento envolvente) y DESPUÉS se amplían a long; el
/// término `z*z` se amplía ANTES de multiplicar por 0x4307a7L (long).
/// El `^` de Java tiene MENOR precedencia que `+`: la XOR aplica al
/// TOTAL de la suma. `seed` = semilla del mundo como long.
pub fn is_slime_chunk(world_seed: i64, cx: i32, cz: i32) -> bool {
    let t1 = (cx.wrapping_mul(cx).wrapping_mul(0x4C1906)) as i64;
    let t2 = (cx.wrapping_mul(0x5AC0DB)) as i64;
    let t3 = (cz.wrapping_mul(cz) as i64).wrapping_mul(0x4307A7);
    let t4 = (cz.wrapping_mul(0x5F24F)) as i64;
    let s = world_seed
        .wrapping_add(t1)
        .wrapping_add(t2)
        .wrapping_add(t3)
        .wrapping_add(t4)
        ^ 0x3AD8025F;
    let mut rnd = JavaRandom::new(s);
    rnd.next_int(10) == 0
}

// ---------------------------------------------------------------------------
// Entidades
// ---------------------------------------------------------------------------

/// ¿La caja del mob (pies en `pos`, ancho completo `w`, alto `h`)
/// toca una celda de CACTUS? (Fase 22A; mismo criterio de contacto
/// que el jugador — margen [`crate::player::TOUCH_EPS`]; el cactus
/// del clon es sólido, la colisión impide solapar la caja).
fn mob_touches_cactus(world: &World, pos: Vec3, w: f32, h: f32) -> bool {
    let hw = w * 0.5 + crate::player::TOUCH_EPS;
    let x0 = (pos.x - hw).floor() as i32;
    let x1 = (pos.x + hw).floor() as i32;
    let z0 = (pos.z - hw).floor() as i32;
    let z1 = (pos.z + hw).floor() as i32;
    let y0 = pos.y.floor() as i32;
    let y1 = (pos.y + h).floor() as i32;
    for ix in x0..=x1 {
        for iy in y0..=y1 {
            for iz in z0..=z1 {
                if world.get(ix, iy, iz) == crate::blocks::CACTUS {
                    return true;
                }
            }
        }
    }
    false
}

/// Un mob vivo en el mundo. `pos` es el CENTRO DE LOS PIES (como el
/// jugador); `yaw` sigue la convención del motor (0 = mira −Z, crece hacia
/// la derecha): la dirección frontal es `(sin yaw, 0, −cos yaw)`.
#[derive(Clone, Debug)]
pub struct Mob {
    /// Identificador único creciente (para los comandos de IA).
    pub id: u32,
    pub kind: MobKind,
    /// Posición de los pies (centro de la base de la caja).
    pub pos: Vec3,
    pub vel: Vec3,
    /// Posición al inicio del último tick: el render interpola
    /// `prev_pos → pos` con el acumulador de ticks para que el movimiento a
    /// 20 Hz se vea fluido a 60 FPS (sin tirones). Runtime, no persiste.
    pub prev_pos: Vec3,
    /// Orientación horizontal (radianes).
    pub yaw: f32,
    /// Yaw al inicio del último tick (interpolación angular con arco corto).
    pub prev_yaw: f32,
    /// Ticks restantes de la animación visual de daño (0 = normal).
    pub hurt_anim: u32,
    /// Dirección horizontal normalizada del empujón recibido (usada para
    /// inclinar el modelo en la animación de daño; ZERO si no hubo).
    pub hurt_dir: Vec3,
    pub health: i32,
    pub on_ground: bool,
    /// Celda de los pies pisoteada en el tick anterior (Fase 18A;
    /// ROADMAP 18A §3.6): permite distinguir «pisar una celda NUEVA»
    /// (caminar) de «aterrizar en la misma» (salto/caída). Runtime —
    /// no persiste.
    pub trample_cell: Option<(i32, i32, i32)>,
    /// Bebé (wiki Breeding): escala 0.5, NO se cría, crece en 24000 ticks.
    pub baby: bool,
    /// Edad en ticks desde el spawn.
    pub age: u32,
    /// Ticks de invulnerabilidad restantes tras recibir daño (10).
    pub hurt_cooldown: u32,
    /// Fase 16A (wiki Arrow 2011): ticks de inmunidad a flechas tras
    /// ser impactada por una ([`ARROW_CD_TICKS`]). Una flecha que
    /// impacta a un mob con `arrow_cd > 0` NO hace daño y "lose all
    /// speed and drop to the ground".
    pub arrow_cd: u32,
    /// Ticks hasta el próximo daño por contacto (20).
    pub attack_cooldown: u32,
    /// Creeper: ticks restantes de mecha (Some(30..=0)); None = sin mecha.
    pub fuse: Option<u32>,
    /// Ardiendo (no-muertos al sol; el daño es 1 HP/s).
    pub burning: bool,
    /// Ticks hasta el próximo daño por fuego.
    pub burn_timer: u32,
    /// Ticks de vida de la llama (Fase 13A): FINITOS para el fuego
    /// (200 = 10 s, como el jugador; se renuevan al contacto con fuego),
    /// `u32::MAX` para el sol (ardiendo mientras hay exposición) y 0 sin
    /// fuego. Al llegar a 0, `burning` pasa a false.
    pub burn_life: u32,
    /// Ticks de modo amor restantes (cría con trigo; wiki Breeding).
    pub love: u32,
    /// Ticks hasta poder criar de nuevo (6000 tras criar).
    pub breed_cooldown: u32,
    /// Gallina: ticks hasta el próximo huevo (6000–12000).
    pub egg_timer: u32,
    /// Oveja esquilada (las tijeras dan 2–4 de lana; wiki Shears 1.0).
    pub sheared: bool,
    /// Ticks hasta que la lana rebrota.
    pub wool_timer: u32,
    /// Fase 22B (ROADMAP 22B §3.1; wiki Sheep_2011/Wool_2011): color
    /// de la lana de la OVEJA — data value 0-15 (0=white … 15=black;
    /// el orden es el de los data values de la página Wool, mismo que
    /// los IDs de bloque ORANGE_WOOL..BLACK_WOOL − 166). Solo lo usa
    /// Sheep; el resto de especies lo ignoran (0). RUNTIME: los mobs
    /// NO se persisten (v22) — sin migración.
    pub color: u8,
    /// Fase 18D (wiki Saddle_2011): el cerdo lleva silla — permite
    /// montarlo («allows the player to ride them»). RUNTIME: los mobs
    /// NO se persisten (v22) y la silla NO se recupera («cannot be
    /// recovered from the pig and will be lost if the pig ... is
    /// killed»). Solo cerdos («cannot be placed on any other mobs»).
    pub saddled: bool,
    /// Esqueleto: ticks hasta el próximo disparo.
    pub shoot_cooldown: u32,
    /// Deambulación: ticks hasta elegir nueva dirección.
    pub wander_timer: u32,
    /// Dirección de deambulación elegida.
    pub wander_yaw: f32,
    /// ¿Deambulando activamente ahora mismo? (a veces se queda quieto).
    pub wander_active: bool,
    /// Araña/hostil provocado al recibir daño (la arña de día deja de ser
    /// neutral si la provocas; wiki Spider).
    pub provoked: bool,
    /// Bloques caídos acumulados desde el último despegue (daño por caída,
    /// igual que el jugador).
    pub fall_distance: f32,
    // --- Fase 13D (mobs del Nether) ---
    /// Magma Cube: tamaño (0 = Tiny, 1 = Small, 2 = Big). Los demás
    /// mobs ignoran este campo (siempre 2).
    pub size: u8,
    /// Zombie Pigman provocado: ticks hasta perdonar al jugador de
    /// nuevo (wiki Zombified Piglin: "revert to a neutral state after
    /// a certain amount of time (if left alone)"); 0 = neutral.
    pub forgive_timer: u32,
    /// Blaze: ticks restantes de CARGA antes de la ráfaga (se "enciende"
    /// — wiki Blaze: "they catch fire for a short while before making
    /// their attack").
    pub charge: u32,
    /// Blaze: fireballs restantes de la ráfaga actual (wiki: "three
    /// round burst").
    pub burst: u8,
    // --- Fase 14B (Enderman) ---
    /// Ticks hasta poder teletransportarse de nuevo (enfriamiento de
    /// [`ENDERMAN_TP_CD`]); los demás mobs lo ignoran.
    pub tp_cd: u32,
    /// Teleport pendiente: lo marca el daño recibido, el agua/lava, el
    /// sol o el jugador acercándose; se resuelve en el siguiente tick
    /// (necesita el mundo para buscar destino seguro). Wiki Enderman:
    /// "endermen will teleport when coming in contact with elements
    /// that damage it such as water, lava, rain and sunlight".
    pub tp_pending: bool,
    // --- Fase 15A (wiki Experience) ---
    /// ¿El mob fue dañado por el jugador (hit_mob/flechas/fireballs)?
    /// GOBIERNA los orbes de experiencia al morir (wiki: Jeb — "orbes
    /// solo si el mob fue matado por un jugador"; el fuego ambiental
    /// NO lo pone). Lo gobierna también los Spider Eyes en 15B.
    pub by_player: bool,
    /// Nivel de Fire Aspect que encendió al mob por última vez (0 =
    /// no). Si el mob MUERE ardiendo con fa_lvl > 0 suelta carne
    /// COCIDA (wiki Fire Aspect: "Will cook meat if mob is killed
    /// while it is on fire").
    pub fa_lvl: u8,
    // --- Fase 15C (wiki Splash Potion) ---
    /// Efectos de poción activos (los aplica el estallido de una
    /// Splash Potion; el tick los procesa con la MISMA clase que el
    /// jugador). Resitencias de la wiki 2011: araña y no-muertos se
    /// CURAN del veneno; la regeneración cura a todos (el daño a
    /// no-muertos era un bug de 1.0 — Jeb: "Totally failed at writing
    /// an if-statement" — y NO se implementa, fiel al bug).
    pub effects: crate::potions::PotionEffects,
    // --- Fase 16F (wiki Thunderstorm_2011 rev 205457) ---
    /// Creeper CARGADO: un rayo lo convierte en "supercharged ...
    /// much more powerful explosion" (power ×1.5 — relleno
    /// documentado ROADMAP 16F §3.6) y un SEGUNDO rayo lo mata
    /// (Trivia: "the next lightning hit will cause the Charged
    /// Creeper to die"). Los mobs NO se persisten (save.rs) → campo
    /// transitorio. Los demás kinds lo ignoran (siempre false).
    pub charged: bool,
}

impl Mob {
    /// Mob base para reconstruir una instantánea del anfitrión en un
    /// invitado: rellena los campos de simulación con valores neutros; la
    /// capa de red sobrescribe los campos replicados (pose, vida, flags).
    pub fn net_placeholder(id: u32, kind: MobKind, pos: Vec3) -> Mob {
        Mob {
            id,
            kind,
            pos,
            vel: Vec3::ZERO,
            prev_pos: pos,
            yaw: 0.0,
            prev_yaw: 0.0,
            hurt_anim: 0,
            hurt_dir: Vec3::ZERO,
            health: kind.stats().health,
            on_ground: false,
            trample_cell: None,
            baby: false,
            age: 0,
            hurt_cooldown: 0,
            arrow_cd: 0,
            attack_cooldown: 0,
            fuse: None,
            burning: false,
            burn_life: 0,
            burn_timer: 0,
            love: 0,
            breed_cooldown: 0,
            egg_timer: 0,
            sheared: false,
            wool_timer: 0,
            color: 0,
            saddled: false,
            shoot_cooldown: 0,
            wander_timer: 0,
            wander_yaw: 0.0,
            wander_active: false,
            provoked: false,
            fall_distance: 0.0,
            size: 2,
            forgive_timer: 0,
            charge: 0,
            burst: 0,
            tp_cd: 0,
            tp_pending: false,
            by_player: false,
            fa_lvl: 0,
            effects: crate::potions::PotionEffects::default(),
            charged: false,
        }
    }

    /// Pose visual interpolada para el render. `alpha` = fracción del tick
    /// actual ([`MobManager::interp_alpha`]). Un salto mayor que
    /// [`INTERP_SNAP_DIST`] (teleport/IA) se dibuja directo en `pos`.
    /// El yaw interpola por el arco angular más corto (evita el salto
    /// 179° ↔ −179°).
    pub fn pose_at(&self, alpha: f32) -> (Vec3, f32) {
        let a = alpha.clamp(0.0, 1.0);
        let delta = self.pos - self.prev_pos;
        if delta.length_squared() > INTERP_SNAP_DIST * INTERP_SNAP_DIST {
            return (self.pos, self.yaw);
        }
        let pos = self.prev_pos + delta * a;
        let tau = std::f32::consts::TAU;
        let pi = std::f32::consts::PI;
        let mut dyaw = (self.yaw - self.prev_yaw + pi).rem_euclid(tau) - pi;
        if !dyaw.is_finite() {
            dyaw = 0.0;
        }
        (pos, self.prev_yaw + dyaw * a)
    }

    /// Intensidad 0..1 de la animación de daño interpolada (para el tinte
    /// rojo y la inclinación/squash de `draw_mob_model`).
    pub fn hurt_amount(&self, alpha: f32) -> f32 {
        if self.hurt_anim == 0 {
            return 0.0;
        }
        ((self.hurt_anim as f32 - alpha.clamp(0.0, 1.0)) / HURT_ANIM_TICKS as f32)
            .clamp(0.0, 1.0)
    }
}

/// Una flecha en el aire (wiki Arrow 2011 / Bow 2011 — la página Arrow
/// de 2011 es un redirect a Bow#Arrows). Las de ESQUELETO mueren al
/// tocar un bloque (comportamiento del clon desde la Fase 13D); las del
/// JUGADOR (Fase 16A) se clavan en el bloque ("Arrows that cause no
/// damage to targets (i.e.: when you miss) will become stuck in the
/// block they hit") y son RECUPERABLES.
#[derive(Clone, Debug)]
pub struct Arrow {
    pub pos: Vec3,
    pub vel: Vec3,
    pub damage: i32,
    /// Ticks en el aire (despawn a los [`ARROW_MAX_AGE`]); clavada,
    /// cuenta hacia [`ARROW_STUCK_AGE`].
    pub age: u32,
    /// Fase 16A (wiki Bow 2011): disparada por el jugador con un arco.
    /// Golpean a TODOS los mobs y se clavan en los bloques; las de
    /// esqueleto conservan el alcance acotado de las fases 14B/14C.
    pub by_player: bool,
    /// Fase 16A: clavada en un bloque (vel = ZERO, age reiniciado).
    pub stuck: bool,
    /// Fase 16A: celda ancla de la flecha clavada — si deja de ser
    /// sólida la flecha CAE ("the arrow will fall and can injure the
    /// player or a mob"; wiki Arrow).
    pub anchor: Option<(i32, i32, i32)>,
    /// Fase 17D (wiki Achievement): punto de DISPARO de la flecha
    /// (posición del jugador/esqueleto al lanzarla). La consume el
    /// disparo de Sniper Duel («Kill a skeleton with an arrow from
    /// more than 50 meters» — ROADMAP 17D §2/§6): distancia
    /// origin→muerte del esqueleto > [`SNIPER_DUEL_DIST`].
    pub origin: Vec3,
}

/// Fase 17D (wiki Achievement, Sniper Duel): distancia MÍNIMA (en
/// metros) de disparo para el logro — «more than 50 meters».
pub const SNIPER_DUEL_DIST: f32 = 50.0;

/// Tipo de fireball (Fase 13D).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FireballKind {
    /// Ghast: EXPLOSIVO al impactar y DESVIABLE a golpes (wiki Ghast:
    /// "The player can reflect fireballs by hitting them with anything
    /// before they impact, even bare hands").
    Ghast,
    /// Blaze: NO explosivo y NO desviable (wiki Blaze: "Blaze
    /// Fireballs are not explosive, and cannot be deflected"); prenda
    /// a lo que impacte.
    Blaze,
}

/// Un fireball en el aire (Fase 13D; wiki Ghast/Blaze). Traectoria
/// RECTILÍNEA sin gravedad ("straight trajectory unaffected by
/// gravity", wiki Ghast). `pos` es el centro de la esfera.
#[derive(Clone, Debug)]
pub struct Fireball {
    pub pos: Vec3,
    pub vel: Vec3,
    pub kind: FireballKind,
    /// Ticks en el aire (despawn a los [`FIREBALL_MAX_AGE`]).
    pub age: u32,
    /// Fireball de Ghast desviado por el jugador: ya NO daña al
    /// jugador y puede matar a su lanzador ("It is possible to kill
    /// Ghasts by reflecting their attacks back at them", wiki Ghast).
    /// Los de Blaze nunca se desvían (wiki Blaze).
    pub deflected: bool,
}

/// Una Perla de Ender lanzada (Fase 14B; wiki Ender Pearl: "right
/// clicking will throw it"). Al impactar un bloque teletransporta al
/// jugador a la posición segura más cercana y le inflige [`PEARL_DAMAGE`]
/// de daño ("falling damage"). Traectoria con gravedad (aproximación
/// documentada: velocidad [`PEARL_SPEED`], gravedad [`PEARL_GRAVITY`]).
#[derive(Clone, Debug)]
pub struct Pearl {
    pub pos: Vec3,
    pub vel: Vec3,
    /// Ticks en el aire (despawn a los [`PEARL_MAX_AGE`]).
    pub age: u32,
}

/// Un Ojo de Ender lanzado (Fase 14B; wiki Eye of Ender). Dos fases:
/// FLOTACIÓN ([`EYE_FLOAT_TICKS`] = 3 s) hacia el stronghold más
/// cercano —solo en el Overworld: "The Eye of Ender's right-click
/// function only works in the Overworld"— y CAÍDA con gravedad hasta
/// aterrizar como ítem recogible. `floating` marca la fase.
#[derive(Clone, Debug)]
pub struct ThrownEye {
    pub pos: Vec3,
    pub vel: Vec3,
    pub age: u32,
    pub floating: bool,
}

/// Una Splash Potion lanzada (Fase 15C; wiki Splash Potion: "a variant
/// of Potion which may be thrown as a weapon"). Traectoria con gravedad
/// (aproximación documentada: [`SPLASH_SPEED`]/[`SPLASH_GRAVITY`],
/// misma física que las perlas). Al impactar un bloque ESTALLA:
/// [`MobManager::splash_burst`] aplica los efectos en radio
/// [`SPLASH_RADIUS`]. `item` = la splash lanzada (su líquido tiñe el
/// proyectil y su grafo decide los efectos).
#[derive(Clone, Debug)]
pub struct SplashProjectile {
    pub pos: Vec3,
    pub vel: Vec3,
    /// Ticks en el aire (despawn a los [`SPLASH_MAX_AGE`]).
    pub age: u32,
    pub item: u16,
}

/// Bola de nieve lanzada por el jugador (Fase 16F; wiki
/// Snowball_2011). TRANSITORIA: no se persiste (mismo trato que
/// perlas/splashes).
#[derive(Clone, Debug)]
pub struct Snowball {
    pub pos: Vec3,
    pub vel: Vec3,
    /// Ticks en el aire (despawn a los [`SNOWBALL_MAX_AGE`]).
    pub age: u32,
}

/// Gestor de mobs del mundo: simulación a ticks fijos de 20 Hz (el
/// Minecraft nativo), spawn natural, combate, cría y explosiones.
#[derive(Clone, Debug)]
pub struct MobManager {
    rng: Rng,
    pub mobs: Vec<Mob>,
    pub arrows: Vec<Arrow>,
    /// Fireballs de Ghast/Blaze en el aire (Fase 13D).
    pub fireballs: Vec<Fireball>,
    /// Perlas de Ender lanzadas por el jugador (Fase 14B).
    pub pearls: Vec<Pearl>,
    /// Ojos de Ender lanzados por el jugador (Fase 14B).
    pub eyes: Vec<ThrownEye>,
    /// Splash Potions lanzadas por el jugador (Fase 15C). TRANSITORIAS:
    /// no se persisten (mismo trato que perlas/flechas/fireballs).
    pub splashes: Vec<SplashProjectile>,
    /// Snowballs lanzadas por el jugador (Fase 16F). TRANSITORIAS:
    /// no se persisten.
    pub snowballs: Vec<Snowball>,
    next_id: u32,
    /// Ticks hasta el próximo intento de spawn natural (30–40).
    spawn_timer: u32,
    /// Acumulador de segundos hacia el próximo tick de juego.
    tick_acc: f32,
    /// Ticks de juego simulados en total (evidencia para tests/logs).
    pub ticks: u64,
    /// Fase 14C: el dragón murió en este tick (la explosión + el
    /// santuario ya se construyeron en [`MobManager::tick`]). El
    /// llamador (main.rs) lo consulta para fijar el flag persistido
    /// `dragon_dead` y lo reinicia.
    pub dragon_just_died: bool,
    /// Orbes de experiencia soltados por los mobs muertos (Fase 15A;
    /// wiki Experience). VIVE AQUÍ (no en Boot) porque las rutas de
    /// muerte (apply_damage/kill) necesitan soltarlos sin cambiar de
    /// firma; main.rs sincroniza `xp.dim` al cambiar de dimensión y
    /// los tickea/renderiza como cualquier entidad. NO se persisten
    /// (mismo trato que los mobs, decisión ROADMAP 15A).
    pub xp: crate::xp::XpManager,
    /// Fase 17D (wiki Achievement): eventos de logro ENCOLADOS por
    /// las rutas de muerte (Monster Hunter, Sniper Duel, Return to
    /// Sender). MobManager no conoce al Boot; main.rs VACÍA la cola
    /// cada tick y los aplica a `Boot.achv` (mismo patrón que
    /// `dragon_just_died`). NO se persisten.
    pub achv_events: Vec<crate::achievements::AchvEvent>,
}

impl MobManager {
    pub fn new(seed: u64) -> MobManager {
        MobManager {
            rng: Rng::new(seed),
            mobs: Vec::new(),
            arrows: Vec::new(),
            fireballs: Vec::new(),
            pearls: Vec::new(),
            eyes: Vec::new(),
            splashes: Vec::new(),
            snowballs: Vec::new(),
            next_id: 1,
            spawn_timer: 40,
            tick_acc: 0.0,
            ticks: 0,
            dragon_just_died: false,
            xp: crate::xp::XpManager::new(),
            achv_events: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.mobs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.mobs.is_empty()
    }

    pub fn clear(&mut self) {
        self.mobs.clear();
        self.arrows.clear();
        self.fireballs.clear();
        self.pearls.clear();
        self.eyes.clear();
        self.splashes.clear();
        self.snowballs.clear();
        self.dragon_just_died = false;
        self.achv_events.clear();
    }

    /// Índice del mob con `id` (para los comandos de IA).
    pub fn find(&self, id: u32) -> Option<usize> {
        self.mobs.iter().position(|m| m.id == id)
    }

    pub fn get(&self, id: u32) -> Option<&Mob> {
        self.mobs.iter().find(|m| m.id == id)
    }

    pub fn mobs(&self) -> &[Mob] {
        &self.mobs
    }

    /// Fracción 0..1 del tick de simulación ya transcurrida: la usa el
    /// render para interpolar posiciones/yaw de mobs entre ticks de 20 Hz.
    /// Fija el alpha de interpolación para clientes invitados que reciben
    /// instantáneas del anfitrión (mismo acumulador que el tick local).
    pub fn set_net_interp_alpha(&mut self, alpha: f32) {
        self.tick_acc = alpha.clamp(0.0, 1.0) * TICK_DT;
    }

    pub fn interp_alpha(&self) -> f32 {
        if TICK_DT <= 0.0 {
            0.0
        } else {
            (self.tick_acc / TICK_DT).clamp(0.0, 1.0)
        }
    }

    /// Avanza el acumulador de interpolación visual en invitados (que no
    /// ejecutan `update`/`tick` locales): entre instantáneas a 20 Hz el
    /// render sigue mezclando `prev_pos -> pos` a la frecuencia del frame.
    pub fn advance_net_interp(&mut self, dt: f32) {
        self.tick_acc = (self.tick_acc + dt.max(0.0)).min(TICK_DT);
    }

    /// Sustituye todas las entidades replicadas por las de la última
    /// instantánea del anfitrión autoritativo (clientes invitados).
    #[allow(clippy::too_many_arguments)]
    pub fn apply_net_snapshot(
        &mut self,
        mobs: Vec<Mob>,
        arrows: Vec<Arrow>,
        fireballs: Vec<Fireball>,
        pearls: Vec<Pearl>,
        eyes: Vec<ThrownEye>,
        splashes: Vec<SplashProjectile>,
        snowballs: Vec<Snowball>,
        xp_orbs: Vec<crate::xp::XpOrb>,
        ticks: u64,
    ) {
        if let Some(max_id) = mobs.iter().map(|m| m.id).max() {
            self.next_id = self.next_id.max(max_id.saturating_add(1)).max(1);
        }
        self.ticks = ticks;
        self.mobs = mobs;
        self.arrows = arrows;
        self.fireballs = fireballs;
        self.pearls = pearls;
        self.eyes = eyes;
        self.splashes = splashes;
        self.snowballs = snowballs;
        self.xp.net_set_orbs(xp_orbs);
        // La nueva instantánea trae `prev_pos -> pos` del último tick del
        // anfitrión: reiniciar el acumulador hace que el invitado interpole
        // ese tramo durante los próximos 50 ms en vez de saltar a 20 Hz.
        self.tick_acc = 0.0;
    }

    pub fn arrows(&self) -> &[Arrow] {
        &self.arrows
    }

    /// Fireballs en el aire (Fase 13D).
    pub fn fireballs(&self) -> &[Fireball] {
        &self.fireballs
    }

    /// Perlas de Ender en el aire (Fase 14B).
    pub fn pearls(&self) -> &[Pearl] {
        &self.pearls
    }

    /// Ojos de Ender en el aire (Fase 14B).
    pub fn eyes(&self) -> &[ThrownEye] {
        &self.eyes
    }

    /// Splash Potions en el aire (Fase 15C).
    pub fn splashes(&self) -> &[SplashProjectile] {
        &self.splashes
    }

    /// Snowballs en el aire (Fase 16F).
    pub fn snowballs(&self) -> &[Snowball] {
        &self.snowballs
    }

    /// Lanza una Perla de Ender (Fase 14B; wiki Ender Pearl: el clic
    /// derecho la lanza) desde `from` hacia `dir` (normalizada
    /// internamente). La física vive en el tick de proyectiles.
    pub fn spawn_pearl(&mut self, from: Vec3, dir: Vec3) -> Option<usize> {
        let len = dir.length();
        if len < 1e-4 {
            return None;
        }
        self.pearls.push(Pearl {
            pos: from,
            vel: dir / len * PEARL_SPEED,
            age: 0,
        });
        Some(self.pearls.len() - 1)
    }

    /// Lanza un Ojo de Ender (Fase 14B; wiki Eye of Ender) desde `from`
    /// hacia `dir` (normalizada internamente). La homeización hacia el
    /// stronghold más cercano solo ocurre en el Overworld (lo decide el
    /// tick con `world.dim`).
    pub fn spawn_eye(&mut self, from: Vec3, dir: Vec3) -> Option<usize> {
        let len = dir.length();
        if len < 1e-4 {
            return None;
        }
        self.eyes.push(ThrownEye {
            pos: from,
            vel: dir / len * EYE_H_SPEED,
            age: 0,
            floating: true,
        });
        Some(self.eyes.len() - 1)
    }

    /// Lanza una Splash Potion (Fase 15C; wiki Splash Potion: "may be
    /// thrown as a weapon") desde `from` hacia `dir` (normalizada
    /// internamente). `item` = la splash lanzada (efectos + color del
    /// proyectil). Devuelve el índice asignado.
    pub fn spawn_splash(&mut self, from: Vec3, dir: Vec3, item: u16) -> Option<usize> {
        let len = dir.length();
        if len < 1e-4 {
            return None;
        }
        self.splashes.push(SplashProjectile {
            pos: from,
            vel: dir / len * SPLASH_SPEED,
            age: 0,
            item,
        });
        Some(self.splashes.len() - 1)
    }

    /// Fase 16F (wiki Snowball_2011): lanza una Snowball del jugador
    /// desde `from` hacia `dir` (normalizada). Física espejo de la
    /// splash ([`SNOWBALL_SPEED`]/[`SNOWBALL_GRAVITY`]).
    pub fn spawn_snowball(&mut self, from: Vec3, dir: Vec3) -> Option<usize> {
        let len = dir.length();
        if len < 1e-4 {
            return None;
        }
        self.snowballs.push(Snowball {
            pos: from,
            vel: dir / len * SNOWBALL_SPEED,
            age: 0,
        });
        Some(self.snowballs.len() - 1)
    }

    /// Fase 16A (wiki Bow 2011): lanza una flecha del JUGADOR desde
    /// `from` hacia `dir` (normalizado) con la ratio de carga 0..=1.
    /// Velocidad y daño siguen las fórmulas de la wiki
    /// ([`player_arrow_speed`] / [`player_arrow_damage`]).
    pub fn spawn_player_arrow(&mut self, from: Vec3, dir: Vec3, ratio: f32) -> Option<usize> {
        let len = dir.length();
        if len < 1e-4 {
            return None;
        }
        let ratio = ratio.clamp(0.0, 1.0);
        self.arrows.push(Arrow {
            pos: from,
            vel: dir / len * player_arrow_speed(ratio),
            damage: player_arrow_damage(ratio),
            age: 0,
            by_player: true,
            stuck: false,
            anchor: None,
            // Fase 17D: el punto de disparo es la posición de salida
            // (Sniper Duel lo mide contra la muerte del esqueleto).
            origin: from,
        });
        Some(self.arrows.len() - 1)
    }

    /// Fase 16A (wiki Arrow: "You are able to re-collect these
    /// arrows"): el jugador CERCA de una flecha SUYA clavada (≤
    /// [`ARROW_PICKUP_RADIUS`] en XZ y dentro de la ventana vertical
    /// de su caja) la RECOGE: la flecha desaparece y +1 Arrow va al
    /// inventario. Las flechas de esqueleto NO son recuperables
    /// (comportamiento de la época). Devuelve cuántas recogió.
    pub fn collect_stuck_arrows(
        &mut self,
        player: &Player,
        inv: &mut crate::inventory::Inventory,
    ) -> u32 {
        let pp = player.pos;
        let r2 = ARROW_PICKUP_RADIUS * ARROW_PICKUP_RADIUS;
        let mut collected = 0u32;
        let mut k = 0;
        while k < self.arrows.len() {
            let a = &self.arrows[k];
            let dxz2 = (a.pos.x - pp.x).powi(2) + (a.pos.z - pp.z).powi(2);
            let near = a.stuck
                && a.by_player
                && dxz2 <= r2
                // Ventana vertical: de 0.3 por debajo de los pies a
                // 2.1 por encima (cubre flechas clavadas a la altura
                // de los pies, del cuerpo o de la cabeza).
                && a.pos.y >= pp.y - 0.3
                && a.pos.y <= pp.y + 2.1;
            if near {
                // `add` devuelve las unidades que NO caben: 0 = toda
                // la flecha entró → se recoge. Si el inventario está
                // lleno (devuelve 1), la flecha se queda clavada.
                let left = inv.add(items::ARROW, 1);
                if left == 0 {
                    collected += 1;
                    self.arrows.remove(k);
                    continue;
                }
            }
            k += 1;
        }
        collected
    }

    /// Lanza un fireball (Fase 13D) desde `from` hacia `dir` (normalizada
    /// internamente). Devuelve el índice asignado.
    pub fn spawn_fireball(&mut self, kind: FireballKind, from: Vec3, dir: Vec3) -> Option<usize> {
        let len = dir.length();
        if len < 1e-4 {
            return None;
        }
        let speed = match kind {
            FireballKind::Ghast => GHAST_FIREBALL_SPEED,
            FireballKind::Blaze => BLAZE_FIREBALL_SPEED,
        };
        self.fireballs.push(Fireball {
            pos: from,
            vel: dir / len * speed,
            kind,
            age: 0,
            deflected: false,
        });
        Some(self.fireballs.len() - 1)
    }

    /// Raycast del jugador contra fireballs (Fase 13D; wiki Ghast: se
    /// pueden desviar "hitting them with anything ... even bare
    /// hands"). Solo los de GHAST son desviables (wiki Blaze: "cannot
    /// be deflected"): los de Blaze se IGNORAN (el golpe no hace nada).
    /// Devuelve (índice, distancia) del fireball desviable MÁS CERCANO.
    pub fn raycast_fireballs(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<(usize, f32)> {
        let mut best: Option<(usize, f32)> = None;
        for (i, f) in self.fireballs.iter().enumerate() {
            if f.kind != FireballKind::Ghast {
                continue; // los de Blaze no se desvían.
            }
            // Esfera de 0.5 de radio alrededor del fireball.
            if let Some(t) = ray_aabb(
                origin,
                dir,
                f.pos - vec3(0.5, 0.5, 0.5),
                f.pos + vec3(0.5, 0.5, 0.5),
            ) {
                if t <= max_dist && best.map_or(true, |(_, bd)| t < bd) {
                    best = Some((i, t));
                }
            }
        }
        best
    }

    /// Desvía el fireball `i` (Fase 13D; wiki Ghast: "The player can
    /// reflect fireballs by hitting them with anything before they
    /// impact, even bare hands"). Simplificación documentada: la
    /// velocidad se INVIETE (el fireball vuelve hacia su lanzador —
    /// "It is possible to kill Ghasts by reflecting their attacks back
    /// at them"); el original depende del punto de impacto. Un
    /// fireball desviado ya NO daña al jugador pero sí puede matar a
    /// su ghast. Devuelve false si el índice no existe o no es de
    /// Ghast (los de Blaze no son desviables, wiki Blaze).
    pub fn deflect_fireball(&mut self, i: usize) -> bool {
        let Some(f) = self.fireballs.get_mut(i) else {
            return false;
        };
        if f.kind != FireballKind::Ghast || f.deflected {
            return false;
        }
        f.deflected = true;
        let speed = f.vel.length().max(1e-4);
        f.vel = -f.vel / speed * GHAST_FIREBALL_SPEED;
        true
    }

    pub fn count_hostile(&self) -> usize {
        self.mobs
            .iter()
            .filter(|m| m.kind.is_hostile())
            .count()
    }

    pub fn count_passive(&self) -> usize {
        self.mobs.iter().filter(|m| m.kind.is_passive()).count()
    }

    pub fn count_kind(&self, kind: MobKind) -> usize {
        self.mobs.iter().filter(|m| m.kind == kind).count()
    }

    /// Spawn forzado (comandos de IA / autotest). `pos` = pies. Devuelve el
    /// id del mob creado.
    pub fn spawn_at(&mut self, kind: MobKind, pos: Vec3) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let st = kind.stats();
        let egg_timer = if kind == MobKind::Chicken {
            self.rng.range(EGG_MIN, EGG_MAX + 1) as u32
        } else {
            0
        };
        let yaw = self.rng.f01() * std::f32::consts::TAU - std::f32::consts::PI;
        self.mobs.push(Mob {
            id,
            kind,
            pos,
            vel: Vec3::ZERO,
            prev_pos: pos,
            yaw,
            prev_yaw: yaw,
            hurt_anim: 0,
            hurt_dir: Vec3::ZERO,
            health: st.health,
            on_ground: false,
            trample_cell: None,
            baby: false,
            age: 0,
            hurt_cooldown: 0,
            arrow_cd: 0,
            attack_cooldown: 0,
            fuse: None,
            burning: false,
            burn_life: 0,
            burn_timer: 0,
            love: 0,
            breed_cooldown: 0,
            egg_timer,
            sheared: false,
            wool_timer: 0,
            // Fase 22B: blanco por defecto; el spawn natural y el
            // verbo IA tiran el color ponderado (roll_sheep_color).
            color: 0,
            saddled: false,
            shoot_cooldown: 0,
            wander_timer: 0,
            wander_yaw: 0.0,
            wander_active: false,
            provoked: false,
            fall_distance: 0.0,
            // Fase 13D: los Magma Cubes nacen GRANDES (se dividen al
            // morir; wiki Magma Cube). El resto ignoran el tamaño.
            size: 2,
            forgive_timer: 0,
            charge: 0,
            burst: 0,
            tp_cd: 0,
            tp_pending: false,
            // Fase 15A: sin atribución a jugador ni fire aspect al nacer.
            by_player: false,
            fa_lvl: 0,
            // Fase 15C: sin efectos de poción al nacer.
            effects: crate::potions::PotionEffects::default(),
            charged: false,
        });
        id
    }

    /// Cambia el tamaño de un Magma Cube (0-2) o de un Slime (0-3)
    /// (comando de IA + división al morir; wiki Magma Cube / Slime).
    /// Reposiciona la vida a las estadísticas del tamaño (los hijos
    /// nacen con vida llena). El resto de especies: false.
    pub fn set_mob_size(&mut self, id: u32, size: u8) -> bool {
        let Some(i) = self.find(id) else {
            return false;
        };
        let kind = self.mobs[i].kind;
        let max = match kind {
            MobKind::MagmaCube => 2,
            MobKind::Slime => 3,
            _ => return false,
        };
        let size = size.min(max);
        let st = mob_stats(kind, size);
        self.mobs[i].size = size;
        self.mobs[i].health = st.health;
        true
    }

    /// Raycast del jugador contra las cajas de los mobs (ataque cuerpo a
    /// cuerpo; wiki Sword). Devuelve (id, distancia) del mob MÁS CERCANO
    /// dentro de `max_dist`, o None.
    pub fn raycast_mobs(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<(u32, f32)> {
        let mut best: Option<(u32, f32)> = None;
        for m in &self.mobs {
            let s = if m.baby { 0.5 } else { 1.0 };
            // Fase 13D: los Magma Cubes varían por tamaño.
            let st = mob_stats(m.kind, m.size);
            let hw = st.width / 2.0 * s;
            let h = st.height * s;
            let min = vec3(m.pos.x - hw, m.pos.y, m.pos.z - hw);
            let max = vec3(m.pos.x + hw, m.pos.y + h, m.pos.z + hw);
            if let Some(t) = ray_aabb(origin, dir, min, max) {
                if t <= max_dist && best.map_or(true, |(_, bt)| t < bt) {
                    best = Some((m.id, t));
                }
            }
        }
        best
    }

    /// Golpe cuerpo a cuerpo sobre un mob (wiki Damage/Sword). Si está en
    /// enfriamiento de daño (10 ticks) el golpe no hace nada. Aplica daño,
    /// knockback y provoca al mob. Devuelve true si MURIÓ (suelta drops).
    pub fn hit_mob(
        &mut self,
        id: u32,
        damage: i32,
        knockback: Vec3,
        drops: &mut DropManager,
        looting: u8,
    ) -> bool {
        let Some(i) = self.find(id) else {
            return false;
        };
        if self.mobs[i].hurt_cooldown > 0 {
            return false;
        }
        // Fase 15A (wiki Experience): el golpe cuerpo a cuerpo SIEMPRE
        // es del jugador — atribuye la muerte para los orbes de XP.
        self.mobs[i].by_player = true;
        // Fase 17B: el golpe cuerpo a cuerpo no es flecha de esqueleto.
        self.apply_damage(i, damage, knockback, drops, looting, false)
    }

    /// Fase 15A (wiki Fire Aspect): el golpe con arma encendida PRENDE
    /// al mob ("Will also light the target on fire"). El burn_life es
    /// FINITO — se reutiliza [`BLAZE_IGNITE_LIFE`] (200 ticks = 10 s,
    /// la misma ignición de los fireballs de Blaze; decisión
    /// documentada, la wiki no da cifra) — y `fa_lvl` queda grabado
    /// para cocinar la carne si el mob muere ardiendo.
    pub fn set_fire_aspect(&mut self, id: u32, lvl: u8) {
        if lvl == 0 {
            return;
        }
        let Some(i) = self.find(id) else {
            return;
        };
        if self.mobs[i].kind == MobKind::EndCrystal {
            return; // estacionario, sin fuego.
        }
        self.mobs[i].fa_lvl = lvl;
        self.mobs[i].burning = true;
        self.mobs[i].burn_timer = 20; // próximo daño en 1 s.
        self.mobs[i].burn_life = BLAZE_IGNITE_LIFE;
    }

    /// Daño por ÍNDICE (Fase 13D: lo comparten el golpe del jugador y
    /// los fireballs). Aggro de grupo del pigman + división del magma
    /// cube al morir. `looting` = nivel de Looting del arma que mató
    /// (Fase 15A; 0 en fuego ambiental/flechas/fireballs). Devuelve
    /// true si el mob murió.
    fn apply_damage(
        &mut self,
        i: usize,
        damage: i32,
        knockback: Vec3,
        drops: &mut DropManager,
        looting: u8,
        // Fase 17B (wiki Music_Disc_2011): el golpe que se aplica es una
        // FLECHA DE ESQUELETO — gobierna el drop del disco de música en
        // el creeper. Sólo lo pone el sitio de flecha (`!by_player`); el
        // resto de fuentes (melee, snowball, ghast, fireball) pasan
        // false.
        by_skeleton_arrow: bool,
    ) -> bool {
        let kind = self.mobs[i].kind;
        self.mobs[i].health -= damage;
        self.mobs[i].hurt_cooldown = HURT_COOLDOWN;
        // Animación de golpe: tinte rojo + inclinación/squash en el render
        // (12 ticks). La dirección del empuje se guarda para inclinar el
        // modelo hacia atrás; si el golpe no trae knockback (cactus/efectos)
        // solo se aplica el flash/squash.
        self.mobs[i].hurt_anim = HURT_ANIM_TICKS;
        let hk = vec3(knockback.x, 0.0, knockback.z);
        self.mobs[i].hurt_dir = if hk.length_squared() > 1e-5 {
            hk.normalize()
        } else {
            Vec3::ZERO
        };
        // Fase 14C: el End Crystal es estacionario — el knockback no lo
        // mueve (el resto de mobs, incluido el dragón, sí).
        if kind != MobKind::EndCrystal {
            self.mobs[i].vel += knockback;
        }
        self.mobs[i].provoked = true;
        // Fase 14B (wiki Enderman): recibir daño provoca el
        // teletransporte ("endermen will teleport when coming in
        // contact with elements that damage it"; el golpe cuerpo a
        // cuerpo también los esquivaba). La resolución necesita el
        // mundo: el paso especial del siguiente tick la aplica.
        if self.mobs[i].kind == MobKind::Enderman {
            self.mobs[i].tp_pending = true;
        }
        // Fase 13D (wiki Zombified Piglin): "Attacking one zombie
        // pigman will cause the entire group to turn hostile and swarm
        // the player" — el radio de hostilidad ("about a dozen blocks")
        // está CENTRADO en el pigman atacado, no en el jugador ("The
        // hostility radius is centered around the zombie pigmen that
        // is attacked, not the player").
        if self.mobs[i].kind == MobKind::ZombiePigman {
            let center = self.mobs[i].pos;
            for m in self.mobs.iter_mut() {
                if m.kind == MobKind::ZombiePigman
                    && horizontal_dist(m.pos, center) <= PIGMAN_AGGRO_RADIUS
                {
                    m.provoked = true;
                    m.forgive_timer = PIGMAN_FORGIVE_TICKS;
                }
            }
        }
        if self.mobs[i].health <= 0 {
            // Fase 14C: dragón/cristal NO se retiran aquí — su muerte
            // (explosión + santuario + huevo / bedrock + daño al
            // dragón) necesita el mundo y la resuelve el paso especial
            // del siguiente tick ([`MobManager::tick_end_bosses`]).
            if kind == MobKind::EnderDragon || kind == MobKind::EndCrystal {
                return false;
            }
            let (kind, sheared, color, pos, size, by_player, cook) = {
                let m = &self.mobs[i];
                (
                    m.kind,
                    m.sheared,
                    // Fase 22B: la lana de la oveja muerta es de su
                    // color (el resto de especies ignoran el campo).
                    m.color,
                    m.pos,
                    m.size,
                    m.by_player,
                    // Fase 15A (wiki Fire Aspect): "Will cook meat if
                    // mob is killed while it is on fire" — con Fire
                    // Aspect encendiéndolo (fa_lvl > 0).
                    m.burning && m.fa_lvl > 0,
                )
            };
            self.mobs.remove(i);
            Self::drop_loot(
                kind,
                size,
                sheared,
                color,
                pos,
                &mut self.rng,
                drops,
                looting,
                cook,
                by_player,
                by_skeleton_arrow,
            );
            // Fase 15A (wiki Experience): orbes SOLO si la muerte se
            // atribuye al jugador (flag by_player).
            if by_player {
                let v = crate::xp::mob_value(kind, size, &mut self.rng);
                self.xp.spawn_value(pos, v);
            }
            // Fase 17D (wiki Monster Hunter): «Attack and destroy a
            // monster» — muerte de un HOSTIL atribuida al jugador →
            // evento para Boot.achv (el filtro is_monster vive en
            // achievements.rs; ROADMAP 17D §2).
            if by_player && crate::achievements::is_monster(kind) {
                self.achv_events
                    .push(crate::achievements::AchvEvent::MonsterKilled(kind));
            }
            self.split_on_death(kind, size, pos);
            return true;
        }
        false
    }

    /// ¿El punto `np` (centro de un fireball) impacta la caja de algún
    /// mob? (Fase 13D; wiki Ghast: los fireballs impactan mobs — un
    /// fireball desviado puede matar a su lanzador).
    fn fireball_hit_mob(&self, np: Vec3) -> Option<usize> {
        for (i, m) in self.mobs.iter().enumerate() {
            let st = mob_stats(m.kind, m.size);
            let scale = if m.baby { 0.5 } else { 1.0 };
            let hw = st.width * 0.5 * scale + 0.15;
            let hh = st.height * scale + 0.3;
            if np.x >= m.pos.x - hw
                && np.x <= m.pos.x + hw
                && np.z >= m.pos.z - hw
                && np.z <= m.pos.z + hw
                && np.y >= m.pos.y - 0.15
                && np.y <= m.pos.y + hh
            {
                return Some(i);
            }
        }
        None
    }

    /// ¿Algún mob contiene el punto `np`? Fase 16F: mismo esquema
    /// tolerante que [`MobManager::fireball_hit_mob`], para las
    /// Snowballs del jugador.
    fn snowball_hit_mob(&self, np: Vec3) -> Option<usize> {
        for (i, m) in self.mobs.iter().enumerate() {
            if m.health <= 0 {
                continue;
            }
            let st = mob_stats(m.kind, m.size);
            let scale = if m.baby { 0.5 } else { 1.0 };
            let hw = st.width * 0.5 * scale + 0.15;
            let hh = st.height * scale + 0.3;
            if np.x >= m.pos.x - hw
                && np.x <= m.pos.x + hw
                && np.z >= m.pos.z - hw
                && np.z <= m.pos.z + hw
                && np.y >= m.pos.y - 0.15
                && np.y <= m.pos.y + hh
            {
                return Some(i);
            }
        }
        None
    }

    /// ¿Algún mob de la lista contiene el punto `np`? Fase 14B:
    /// ENDERMAN ("pre-1.9 las flechas DAÑABAN al Enderman"). Fase
    /// 14C: también el ENDER DRAGON ("las flechas impactan al dragón")
    /// y los END CRYSTALS (son atacables). Fase 16A: las flechas del
    /// JUGADOR (`by_player=true`) golpean a TODOS los mobs; las de
    /// esqueleto conservan el alcance acotado (el combate
    /// esqueleto-jugador NO cambia — decisión documentada). Fase 17B
    /// (wiki Music_Disc_2011): las flechas de esqueleto golpean TAMBIÉN
    /// al CREEPER — la mecánica del disco lo EXIGE («dropped when a
    /// Creeper is killed by a Skeleton's arrow»); extensión MÍNIMA del
    /// alcance de 16A (sólo se añade Creeper). Mismo esquema tolerante
    /// que [`MobManager::fireball_hit_mob`].
    fn arrow_hit_mob(mobs: &[Mob], np: Vec3, by_player: bool) -> Option<usize> {
        for (i, m) in mobs.iter().enumerate() {
            if !by_player
                && !matches!(
                    m.kind,
                    MobKind::Enderman | MobKind::EnderDragon | MobKind::EndCrystal
                        | MobKind::Creeper
                )
            {
                continue;
            }
            let st = mob_stats(m.kind, m.size);
            let hw = st.width * 0.5 + 0.1;
            if np.x >= m.pos.x - hw
                && np.x <= m.pos.x + hw
                && np.z >= m.pos.z - hw
                && np.z <= m.pos.z + hw
                && np.y >= m.pos.y - 0.1
                && np.y <= m.pos.y + st.height + 0.1
            {
                return Some(i);
            }
        }
        None
    }

    /// Mata un mob soltando sus drops (comando de IA `mob kill`).
    pub fn kill(&mut self, id: u32, drops: &mut DropManager) -> bool {
        let Some(i) = self.find(id) else {
            return false;
        };
        let (kind, sheared, color, pos, size, cook) = {
            let m = &self.mobs[i];
            (
                m.kind,
                m.sheared,
                m.color,
                m.pos,
                m.size,
                m.burning && m.fa_lvl > 0,
            )
        };
        // Fase 14C: dragón/cristal — su muerte (explosión + santuario /
        // bedrock) la resuelve el paso especial con acceso al mundo; se
        // marcan con vida <= 0 y el siguiente tick los procesa.
        if kind == MobKind::EnderDragon || kind == MobKind::EndCrystal {
            self.mobs[i].health = 0;
            return true;
        }
        self.mobs.remove(i);
        // Fase 15B: el comando de IA cuenta como muerte por el jugador
        // (mismo criterio que los orbes de XP) — la araña suelta su
        // Spider Eye.
        Self::drop_loot(kind, size, sheared, color, pos, &mut self.rng, drops, 0, cook, true, false);
        // Fase 15A: el comando de IA cuenta como muerte por el jugador
        // (soporte de test, documentado) — suelta orbes de XP.
        let v = crate::xp::mob_value(kind, size, &mut self.rng);
        self.xp.spawn_value(pos, v);
        self.split_on_death(kind, size, pos);
        true
    }

    /// Fase 13D (wiki Magma Cube): "When killed, they release 2-4
    /// smaller versions of themselves in addition to Experience Orbs,
    /// slightly unlike Slimes, which split into 4" — y el comentario
    /// de la época: "Large ones split into 2-4 and medium ones always
    /// split into 4". Big -> 2-4 Small; Small -> 4 Tiny; Tiny -> nada.
    /// En 1.0 NO sueltan ítems ("drops: None", wiki Magma Cube).
    fn split_magma(&mut self, size: u8, pos: Vec3) {
        match size {
            2 => {
                let n = self.rng.range(MAGMA_SPLIT_MIN, MAGMA_SPLIT_MAX + 1) as u32;
                for _ in 0..n {
                    let id = self.spawn_at(MobKind::MagmaCube, pos);
                    if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                        m.size = 1;
                        m.health = magma_stats(1).health;
                    }
                }
            }
            1 => {
                for _ in 0..MAGMA_SPLIT_MAX {
                    let id = self.spawn_at(MobKind::MagmaCube, pos);
                    if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                        m.size = 0;
                        m.health = magma_stats(0).health;
                    }
                }
            }
            _ => {} // Tiny: no se divide.
        }
    }

    /// Fase 16D (wiki Slime, sección Splitting): división al morir.
    /// Prevalecen las reglas vigentes en 2011-11-20 sobre la antigua
    /// ("split into 4 ... if and only if the killing blow causes no
    /// overkill damage"): "Since 1.9 prerelease, slimes always split
    /// upon death even if they take overkill damage" + "As of Beta
    /// 1.9 Pre-release 6, slimes can split into 2 - 4 smaller
    /// slimes". Huge -> 2-4 Big; Big -> 2-4 Small; Small -> 2-4 Tiny;
    /// Tiny -> NO ("Tiny slimes do not split and drop 0-2 slimeballs
    /// on death" — los drops viven en [`MobManager::drop_loot`]). Los
    /// hijos nacen con vida llena (paralelo exacto de
    /// [`MobManager::split_magma`]).
    fn split_slime(&mut self, size: u8, pos: Vec3) {
        if size == 0 {
            return; // Tiny: no se divide.
        }
        let n = self.rng.range(SLIME_SPLIT_MIN, SLIME_SPLIT_MAX + 1) as u32;
        let child = size - 1;
        for _ in 0..n {
            let id = self.spawn_at(MobKind::Slime, pos);
            if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                m.size = child;
                m.health = slime_stats(child).health;
            }
        }
    }

    /// Fase 16D: división al morir según la especie — MISMA ruta que
    /// [`MobManager::split_magma`] (magma 13D / slime 16D); el resto de
    /// especies no se divide.
    fn split_on_death(&mut self, kind: MobKind, size: u8, pos: Vec3) {
        match kind {
            MobKind::MagmaCube => self.split_magma(size, pos),
            MobKind::Slime => self.split_slime(size, pos),
            _ => {}
        }
    }

    /// Fase 13D (wiki Zombified Piglin): "If the player distances
    /// themselves from the hostile group, waits in a safe location, or
    /// enters a portal and returns, the zombie pigmen will eventually
    /// 'forgive' the player and become neutral again". Al cambiar de
    /// dimensión se resetea la agresividad de TODOS los pigmen.
    pub fn clear_pigman_aggro(&mut self) {
        for m in self.mobs.iter_mut() {
            if m.kind == MobKind::ZombiePigman {
                m.provoked = false;
                m.forgive_timer = 0;
            }
        }
    }

    /// Fase 13D/14A/14B: retira los mobs que NO pertenecen a la
    /// dimensión `dim` (los mobs no cruzan portales: el Overworld tiene
    /// sus criaturas y el Nether las suyas — wiki The Nether; el End
    /// conserva SOLO Endermen — wiki Enderman: el End es "their
    /// homeworld"). Los fireballs y los proyectiles del jugador (perlas
    /// y ojos, Fase 14B) también se limpian.
    pub fn remove_foreign(&mut self, dim: crate::world::Dim) {
        use crate::world::Dim;
        self.mobs.retain(|m| match dim {
            // Fase 14B (wiki Enderman: el End es "their homeworld"):
            // el End CONSERVA Endermen y retira el resto de mobs.
            // Fase 14C: también el Ender Dragon y los End Crystals
            // (son del End — wiki Ender Dragon / End Crystal).
            Dim::End => matches!(
                m.kind,
                MobKind::Enderman | MobKind::EnderDragon | MobKind::EndCrystal
            ),
            Dim::Nether => m.kind.is_nether_mob(),
            // Fase 14C: el dragón y los cristales SON del End — no
            // cruzan al Overworld (aunque no sean del Nether).
            Dim::Overworld => {
                !m.kind.is_nether_mob()
                    && m.kind != MobKind::EnderDragon
                    && m.kind != MobKind::EndCrystal
            }
        });
        self.fireballs.clear();
        // Los proyectiles del jugador tampoco cruzan dimensiones.
        self.pearls.clear();
        self.eyes.clear();
        self.splashes.clear();
        self.snowballs.clear();
    }

    /// Fase 13D (wiki Monster Spawner): ciclo de spawn de los
    /// generadores del mundo activo. Los generadores de fortaleza
    /// sueltan BLAZE ("all spawners found in Nether Fortresses will
    /// spawn Blaze"). Reglas congeladas de la wiki:
    /// - el ciclo solo corre con el jugador a ≤16 bloques ("The
    ///   spawner will only spawn mobs if the player is within 16
    ///   blocks of it");
    /// - espera 200 + rand(0..599) ticks entre ciclos ("wait 200 + x
    ///   ticks between spawns where x is a random number selected
    ///   between 0 and 599");
    /// - si hay ≥6 mobs del tipo en el área 17×9×17 centrada en el
    ///   generador, se salta el ciclo ("poofs");
    /// - si no, intenta 4 veces en un área 8×8×3 centrada en la
    ///   esquina inferior del generador: x/z = base + (r−r)·4,
    ///   y = base + rand(−1..1) (algoritmo pseudocódigo de la wiki);
    /// - la celda debe ser aire (sin agua/lava) con espacio libre y
    ///   sin mobs cerca ("must not collide with any other entities /
    ///   blocks / water or lava").
    pub fn tick_spawners(&mut self, world: &mut World, player: &Player) {
        if world.spawners.is_empty() || !player.difficulty.hostile_mobs() {
            return;
        }
        let positions: Vec<(i32, i32, i32)> = world.spawners.keys().copied().collect();
        for pos in positions {
            let Some(timer) = world.spawners.get_mut(&pos) else {
                continue;
            };
            // ¿Jugador a ≤16 bloques del generador?
            let sc = vec3(pos.0 as f32 + 0.5, pos.1 as f32 + 0.5, pos.2 as f32 + 0.5);
            if (player.pos + vec3(0.0, 0.9, 0.0) - sc).length() > 16.0 {
                continue; // el ciclo no corre fuera de rango.
            }
            if *timer > 0 {
                *timer -= 1;
                continue;
            }
            // Fin de ciclo: temporizador 200 + rand(0..599).
            *timer = 200 + self.rng.range(0, 600) as u32;
            // Tope de 6 blazes en 17×9×17 -> se salta el ciclo.
            if self.count_kind_in_area(MobKind::Blaze, pos, 8, 4, 8) >= 6 {
                continue;
            }
            // 4 intentos en el área 8×8×3.
            for _ in 0..4 {
                let rx = pos.0 as f32 + (self.rng.f01() - self.rng.f01()) * 4.0;
                let ry = pos.1 as f32 + self.rng.range(-1, 2) as f32;
                let rz = pos.2 as f32 + (self.rng.f01() - self.rng.f01()) * 4.0;
                if self.spawner_spot_ok(world, rx, ry, rz) {
                    self.spawn_at(MobKind::Blaze, vec3(rx, ry, rz));
                    break;
                }
            }
        }
    }

    /// ¿Cuántos mobs de `kind` hay en el área rectangular
    /// (2·rx+1)×(2·ry+1)×(2·rz+1) centrada en la celda `center`?
    /// (wiki Monster Spawner: tope de 6 en 17×9×17.)
    fn count_kind_in_area(
        &self,
        kind: MobKind,
        center: (i32, i32, i32),
        rx: i32,
        ry: i32,
        rz: i32,
    ) -> usize {
        self.mobs
            .iter()
            .filter(|m| {
                m.kind == kind
                    && (m.pos.x.floor() as i32 - center.0).abs() <= rx
                    && (m.pos.y.floor() as i32 - center.1).abs() <= ry
                    && (m.pos.z.floor() as i32 - center.2).abs() <= rz
            })
            .count()
    }

    /// ¿Puede spawnar un Blaze en (x, y, z)? (wiki Monster Spawner:
    /// la celda debe ser aire —sin agua/lava— y no colisionar con
    /// bloques ni mobs; el Blaze mide 1.8 de alto -> 2 celdas libres.)
    fn spawner_spot_ok(&self, world: &World, x: f32, y: f32, z: f32) -> bool {
        let bx = x.floor() as i32;
        let by = y.floor() as i32;
        let bz = z.floor() as i32;
        if world.get(bx, by, bz) != blocks::AIR || world.get(bx, by + 1, bz) != blocks::AIR {
            return false;
        }
        let p = vec3(x, y, z);
        !self
            .mobs
            .iter()
            .any(|m| (m.pos - p).length() < 0.8)
    }

    /// Esquilar una oveja con tijeras (wiki Shears, época 1.0: 2–4 de
    /// lana). La lana rebrota con el tiempo. Devuelve cuánta lana cayó
    /// (None si no es oveja o ya está esquilada). Los drops se sueltan en
    /// `drops`.
    pub fn shear(&mut self, id: u32, drops: &mut DropManager) -> Option<u8> {
        let i = self.find(id)?;
        if self.mobs[i].kind != MobKind::Sheep || self.mobs[i].sheared {
            return None;
        }
        self.mobs[i].sheared = true;
        self.mobs[i].wool_timer = WOOL_REGROW_TICKS;
        let n = self.rng.range(2, 5) as u8; // 2..=4 (wiki Shears 1.0)
        // Fase 22B (ROADMAP 22B §3.2; wiki Sheep_2011): la oveja
        // suelta 2-4 de lana DE SU COLOR (color 0 → blanca; c ≥ 1 →
        // ORANGE_WOOL..BLACK_WOOL).
        let color = self.mobs[i].color;
        let pos = self.mobs[i].pos + vec3(0.0, 0.5, 0.0);
        drops.spawn(pos, wool_item_for_color(color), n);
        Some(n)
    }

    /// Fase 22B (ROADMAP 22B §3.2; wiki Sheep_2011/Dye_2011): PINTAR
    /// una oveja con un tinte — SOLO si NO está esquilada («The
    /// colour can be changed by right-clicking the sheep with a dye
    /// ... before shearing»); las ovejas NO blancas se REPINTAN sin
    /// «bleach» («there is no need to ... bleach»). Devuelve el
    /// nuevo color o `None` (no es oveja / esquilada / el ítem no es
    /// un tinte). El consumo del tinte (1) lo hace el llamante.
    pub fn paint(&mut self, id: u32, dye: u16) -> Option<u8> {
        let i = self.find(id)?;
        if self.mobs[i].kind != MobKind::Sheep || self.mobs[i].sheared {
            return None;
        }
        let color = dye_color(dye)?;
        self.mobs[i].color = color;
        Some(color)
    }

    /// Fase 22B: aplica el color NATURAL ponderado a la oveja `id`
    /// (lo usan el spawn natural de `spawn_group` y el verbo IA
    /// `mob spawn`). No-op si el mob no existe o NO es una oveja
    /// (el campo color solo tiene sentido en Sheep).
    pub fn roll_sheep_color(&mut self, id: u32) {
        if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
            if m.kind == MobKind::Sheep {
                m.color = sheep_color_roll(&mut self.rng);
            }
        }
    }

    /// Ordeñar una VACA con un cubo vacío (ROADMAP 18B §3; wiki
    /// Milk_Bucket_2011: «obtained from cows by right-clicking on
    /// their udders with an empty Bucket»; «Cows can be milked an
    /// infinite number of times and will always produce milk»).
    /// Sin estado ni enfriamiento — siempre produce. Devuelve true si
    /// el mob es una vaca (el llamador cambia el cubo por Milk
    /// Bucket). Simplificación documentada: no hay puntería de ubre
    /// (cualquier clic sobre la vaca sirve).
    pub fn milk(&mut self, id: u32) -> bool {
        match self.find(id) {
            Some(i) => self.mobs[i].kind == MobKind::Cow,
            None => false,
        }
    }

    /// Fase 18D (ROADMAP 18D §3.1; wiki Saddle_2011): ensillar —
    /// «Saddles are items that can be placed on pigs» y «Saddles
    /// cannot be placed on any other mobs». Solo CERDOS y no ya
    /// ensillados (no hay «des-ensillar»: «cannot be recovered»).
    /// Devuelve true si el cerdo queda ensillado (el llamador consume
    /// la silla del inventario).
    pub fn saddle(&mut self, id: u32) -> bool {
        match self.find(id) {
            Some(i) if self.mobs[i].kind == MobKind::Pig && !self.mobs[i].saddled => {
                self.mobs[i].saddled = true;
                true
            }
            _ => false,
        }
    }

    /// Alimentar con Trigo entra en modo amor (wiki Breeding, Beta
    /// 1.9pr2: todos los pasivos se crían con trigo). Solo pasivos
    /// adultos sin amor activo ni enfriamiento de cría.
    pub fn feed(&mut self, id: u32) -> bool {
        let Some(i) = self.find(id) else {
            return false;
        };
        let m = &mut self.mobs[i];
        // Fase 22A (wiki Squid_2011 trivia): «Squid are the only
        // Passive mobs that will not breed; squid can't enter "love
        // mode"» — el calamar NO entra en modo amor (el comando feed
        // responde ERR).
        if !m.kind.is_passive()
            || m.baby
            || m.love > 0
            || m.breed_cooldown > 0
            || m.kind == MobKind::Squid
        {
            return false;
        }
        m.love = LOVE_TICKS;
        true
    }
}
// ---------------------------------------------------------------------------
// Helpers de física y geometría (puros, testeables)
// ---------------------------------------------------------------------------

/// ¿Colisiona la caja de un mob (pies en `pos`, semi-ancho `hw`, alto `h`)
/// con algún voxel sólido? Mismo esquema que [`crate::player::collides`].
pub fn mob_collides(world: &World, pos: Vec3, hw: f32, h: f32) -> bool {
    let x0 = (pos.x - hw).floor() as i32;
    let x1 = (pos.x + hw - 1e-4).floor() as i32;
    let y0 = pos.y.floor() as i32;
    let y1 = (pos.y + h - 1e-4).floor() as i32;
    let z0 = (pos.z - hw).floor() as i32;
    let z1 = (pos.z + hw - 1e-4).floor() as i32;
    for ix in x0..=x1 {
        for iy in y0..=y1 {
            for iz in z0..=z1 {
                if world.solid_at(ix, iy, iz) {
                    return true;
                }
            }
        }
    }
    false
}

/// Intersección rayo-caja (método de los planos ejes): devuelve el
/// parámetro `t` del primer impacto (≥ 0) o None si el rayo no toca la caja.
pub fn ray_aabb(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let o = [origin.x, origin.y, origin.z];
    let d = [dir.x, dir.y, dir.z];
    let lo = [min.x, min.y, min.z];
    let hi = [max.x, max.y, max.z];
    let mut tmin = 0.0_f32;
    let mut tmax = f32::INFINITY;
    for axis in 0..3 {
        if d[axis].abs() < 1e-8 {
            if o[axis] < lo[axis] || o[axis] > hi[axis] {
                return None;
            }
            continue;
        }
        let mut t1 = (lo[axis] - o[axis]) / d[axis];
        let mut t2 = (hi[axis] - o[axis]) / d[axis];
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
        }
        tmin = tmin.max(t1);
        tmax = tmax.min(t2);
        if tmin > tmax {
            return None;
        }
    }
    if tmax < 0.0 {
        return None;
    }
    Some(tmin.max(0.0))
}

/// ¿Hay línea de visión limpia entre `a` y `b`? (se muestrea cada 0.25
/// bloques; cualquier voxel sólido la bloquea). Uso: mecha del Creeper y
/// disparo del Esqueleto.
pub fn line_of_sight(world: &World, a: Vec3, b: Vec3) -> bool {
    let d = b - a;
    let dist = d.length();
    if dist < 0.5 {
        return true;
    }
    let steps = (dist / 0.25).ceil() as i32;
    let dir = d / dist;
    for i in 1..steps {
        let p = a + dir * (i as f32 * 0.25);
        if world.solid_at(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32) {
            return false;
        }
    }
    true
}

/// Interpolación angular por el camino corto.
pub fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let mut d = (b - a).rem_euclid(TAU);
    if d > PI {
        d -= TAU;
    }
    a + d * t
}

///Yaw para mirar de `from` hacia `to` (convención del motor: 0 = −Z).
pub fn yaw_toward(from: Vec3, to: Vec3) -> f32 {
    (to.x - from.x).atan2(-(to.z - from.z))
}

/// Distancia horizontal entre dos posiciones.
pub fn horizontal_dist(a: Vec3, b: Vec3) -> f32 {
    let dx = a.x - b.x;
    let dz = a.z - b.z;
    (dx * dx + dz * dz).sqrt()
}

/// Dirección horizontal unitaria de `from` hacia `to` (o ZERO si coinciden).
pub fn toward(from: Vec3, to: Vec3) -> Vec3 {
    let dx = to.x - from.x;
    let dz = to.z - from.z;
    let d2 = dx * dx + dz * dz;
    if d2 < 1e-8 {
        return Vec3::ZERO;
    }
    let d = d2.sqrt();
    vec3(dx / d, 0.0, dz / d)
}

/// Daño de una explosión de creeper a distancia `dist` (wiki Explosion,
/// calibrado 2011): `impact = max(0, 1 − dist/(2·power))` y
/// `damage = round(8·power·(impact² + impact) + 1)`. El coeficiente 8 (no
/// el 7 de la wiki) da el máximo Normal de 49 a bocadillo con power 3.
/// Rango: 2·power bloques (6 con power 3); dentro del rango el daño
/// mínimo es 1, fuera es 0.
pub fn explosion_damage(dist: f32, power: f32) -> i32 {
    let impact = (1.0 - dist / (2.0 * power)).max(0.0);
    if impact <= 0.0 {
        return 0;
    }
    (8.0 * power * (impact * impact + impact) + 1.0).round() as i32
}
impl MobManager {
    /// Avanza la simulación `dt` segundos de mundo REAL en ticks fijos de
    /// juego (20 Hz, el ritmo nativo de Minecraft). Tope de 20 ticks por
    /// llamada (una pausa larga no puede generar un bucle infinito).
    pub fn update(
        &mut self,
        dt: f32,
        world: &mut World,
        player: &mut Player,
        time: &TimeState,
        drops: &mut DropManager,
        fx: &crate::weather::Fx,
    ) {
        self.tick_acc += dt.max(0.0);
        let mut n = 0;
        while self.tick_acc >= TICK_DT && n < 20 {
            self.tick_acc -= TICK_DT;
            self.tick(world, player, time, drops, fx);
            n += 1;
        }
        if n == 20 {
            self.tick_acc = 0.0;
        }
    }

    /// Un tick de juego (1/20 s): temporizadores, IA, física, eventos
    /// (explosiones, cría, huevos, disparos, muertes), despawn de lejanía
    /// y spawn natural. Determinista dado el estado + el PRNG interno.
    /// `fx` = snapshot del clima (Fase 16F): la lluvia apaga mobs
    /// expuestos, impide el encendido por sol y daña a los Enderman;
    /// la penalización de luz de cielo gobierna el gate de spawn.
    pub fn tick(
        &mut self,
        world: &mut World,
        player: &mut Player,
        time: &TimeState,
        drops: &mut DropManager,
        fx: &crate::weather::Fx,
    ) {
        self.ticks += 1;

        // Interpolación de render: guardar la pose del inicio del tick. El
        // dibujo mezcla prev→pos con `tick_acc / TICK_DT` (20 Hz → 60 FPS).
        for m in self.mobs.iter_mut() {
            m.prev_pos = m.pos;
            m.prev_yaw = m.yaw;
        }

        // Eventos acumulados durante el recorrido de mobs.
        let mut deaths: Vec<usize> = Vec::new();
        let mut eggs: Vec<Vec3> = Vec::new();
        let mut breeds: Vec<(usize, usize)> = Vec::new();
        let mut shots: Vec<usize> = Vec::new();
        let mut explode_idx: Vec<usize> = Vec::new();

        // ---- Fase 14B: paso especial de ENDERMEN (wiki Enderman) ----
        if self.mobs.iter().any(|m| m.kind == MobKind::Enderman) {
            // (0) Enfriamiento de teleports.
            for m in self.mobs.iter_mut() {
                if m.kind == MobKind::Enderman && m.tp_cd > 0 {
                    m.tp_cd -= 1;
                }
            }
            // (1) LA MIRADA: "Endermen are not hostile until the player
            // looks at them. When sighted, an enderman will froth at
            // the mouth and become hostile" — raycast del ojo + línea
            // de visión. (El daño también provoca: apply_damage.)
            if self.mobs.iter().any(|m| m.kind == MobKind::Enderman && !m.provoked) {
                let eye = player.eye_pos();
                let dir = player.forward();
                if let Some((mid, _)) = self.raycast_mobs(eye, dir, STARE_RANGE) {
                    if let Some(i) = self.find(mid) {
                        if self.mobs[i].kind == MobKind::Enderman {
                            let hh = mob_stats(MobKind::Enderman, 2).height;
                            let mc = self.mobs[i].pos + vec3(0.0, hh * 0.6, 0.0);
                            if line_of_sight(world, eye, mc) {
                                self.mobs[i].provoked = true;
                            }
                        }
                    }
                }
            }
            // (2)-(4) por Enderman (en reverso: las muertes retiran
            // índices): agua/lava → daño + teleport; hostil y el
            // jugador se acerca → 25%/tick; resolver teleports
            // pendientes.
            for i in (0..self.mobs.len()).rev() {
                if self.mobs[i].kind != MobKind::Enderman {
                    continue;
                }
                // (2) "Endermen take damage from coming in contact with
                // water (including water blocks and rain)" + lava; el
                // teleport es la respuesta al daño (wiki: "endermen
                // will teleport when coming in contact with elements
                // that damage it such as water, lava, rain and
                // sunlight").
                let cell = world.get(
                    self.mobs[i].pos.x.floor() as i32,
                    self.mobs[i].pos.y.floor() as i32,
                    self.mobs[i].pos.z.floor() as i32,
                );
                if blocks::is_water(cell) || blocks::is_lava(cell) {
                    self.mobs[i].health -= ENDERMAN_WATER_DAMAGE;
                    self.mobs[i].tp_pending = true;
                } else if fx.precip
                    && world.sky_light_at(
                        self.mobs[i].pos.x.floor() as i32,
                        (self.mobs[i].pos.y
                            + mob_stats(MobKind::Enderman, 2).height
                            + 0.5) as i32,
                        self.mobs[i].pos.z.floor() as i32,
                    ) >= 14
                {
                    // Fase 16F (wiki Rain_2011 rev 205070: los
                    // Enderman "take damage ... rain"): 1 HP por tick
                    // de mob (mismo valor que el agua) + teletransporte
                    // (ROADMAP 16F §3.4). Sólo si la lluvia les llega
                    // (cielo descubierto).
                    self.mobs[i].health -= ENDERMAN_WATER_DAMAGE;
                    self.mobs[i].tp_pending = true;
                }
                if self.mobs[i].health <= 0 {
                    let (kind, sheared, color, pos, size, by_player, cook) = {
                        let m = &self.mobs[i];
                        (
                            m.kind,
                            m.sheared,
                            m.color,
                            m.pos,
                            m.size,
                            m.by_player,
                            m.burning && m.fa_lvl > 0,
                        )
                    };
                    self.mobs.remove(i);
                    // Fase 17B: muerte ambiental (agua/lava) — el golpe
                    // que mató no es una flecha de esqueleto, sin disco.
                    Self::drop_loot(kind, size, sheared, color, pos, &mut self.rng, drops, 0, cook, by_player, false);
                    // Fase 15A: orbes si la muerte se atribuye al
                    // jugador (el agua/lava NO pone el flag).
                    if by_player {
                        let v = crate::xp::mob_value(kind, size, &mut self.rng);
                        self.xp.spawn_value(pos, v);
                    }
                    // Fase 17D (wiki Monster Hunter): misma atribución
                    // que apply_damage — muerte ambiental de un hostil
                    // con flag by_player (p.ej. Fire Aspect) cuenta.
                    if by_player && crate::achievements::is_monster(kind) {
                        self.achv_events
                            .push(crate::achievements::AchvEvent::MonsterKilled(kind));
                    }
                    self.split_on_death(kind, size, pos);
                    continue;
                }
                // (3) "Hostile Endermen will teleport away when the
                // player closes in on them to strike" (wiki): con el
                // jugador a < ENDERMAN_TP_DIST, 25% por tick.
                if self.mobs[i].provoked {
                    let hdist = horizontal_dist(self.mobs[i].pos, player.pos);
                    if hdist <= ENDERMAN_TP_DIST && self.rng.range(0, 4) == 0 {
                        self.mobs[i].tp_pending = true;
                    }
                }
                // (4) Resolver el teleport pendiente (sin enfriamiento).
                if self.mobs[i].tp_pending && self.mobs[i].tp_cd == 0 {
                    if self.enderman_teleport(i, world, player) {
                        self.mobs[i].tp_pending = false;
                    }
                    // Sin destino seguro: queda pendiente (reintenta).
                }
            }
        }

        // ---- Fase 14C: paso especial de ENDER DRAGON + END CRYSTALS
        // (wiki Ender Dragon / End Crystal): muertes del dragón (santuario
        // + huevo) y del cristal (bedrock + daño al dragón), IA de vuelo
        // del dragón y curación de los cristales. VA antes del recorrido
        // general (que salta estos mobs).
        if self
            .mobs
            .iter()
            .any(|m| matches!(m.kind, MobKind::EnderDragon | MobKind::EndCrystal))
        {
            self.tick_end_bosses(world, player, drops);
        }

        // ---- Recorrido de mobs: timers + IA + física por mob ----
        for i in 0..self.mobs.len() {
            // Fase 14C: dragón y cristales se simulan en el paso
            // especial (vuelo sin gravedad / estacionarios + curación);
            // el recorrido general los salta.
            if matches!(
                self.mobs[i].kind,
                MobKind::EnderDragon | MobKind::EndCrystal
            ) {
                continue;
            }
            // Fase 16F: RETIRO GENERAL de mobs con vida <= 0. Ciertas
            // muertes NO pasan por los registros de veneno (más abajo),
            // fuego ni caída — p.ej. un creeper CARGADO que recibe el
            // SEGUNDO rayo: `WeatherState::do_strike` pone `health = 0`
            // directamente ( trivia Thunderstorm: "the next lightning hit
            // will cause the Charged Creeper to die"). Sin este chequeo el
            // mob muerto quedaría en la lista con vida <= 0 indefinitely
            // (y `mob effects <id>` no daría ERR "no existe"). Se registra
            // en `deaths` (mismo mecanismo que las muertes ambientales)
            // para que el retire final suelte drops + orbes. El
            // `continue` evita que un mob muerto entre en `explode_idx`
            // (doble retiro explosión+muerte) y que siga con IA/física.
            // Dragón/cristal NO entran aquí (skip arriba): su muerte la
            // resuelve el paso especial con acceso al mundo.
            if self.mobs[i].health <= 0 {
                if !deaths.contains(&i) {
                    deaths.push(i);
                }
                continue;
            }
            // Fase 13D: los Magma Cubes varían por tamaño (size).
            let st = mob_stats(self.mobs[i].kind, self.mobs[i].size);
            let scale = if self.mobs[i].baby { 0.5 } else { 1.0 };
            let hh = st.height * scale;

            // Fase 22A (wiki Cactus_2011: «When any entity, including
            // players and mobs, touches a cactus, half a heart of
            // damage is taken»): el mob que TOCA un cactus recibe 1 HP.
            // La cadencia de 10 ticks la da `hurt_cooldown` (reutilizado
            // como la inmunidad estándar — SIN knockback ni
            // provocación: el cactus no es un agresor). El retiro
            // general de vida <= 0 suelta el botín — que el propio
            // cactus puede destruir (drops.rs).
            let touching_cactus =
                mob_touches_cactus(world, self.mobs[i].pos, st.width * scale, hh);

            // (1) Temporizadores y estados (mutación corta).
            {
                let m = &mut self.mobs[i];
                if m.hurt_cooldown > 0 {
                    m.hurt_cooldown -= 1;
                }
                if m.hurt_anim > 0 {
                    m.hurt_anim -= 1;
                }
                // Fase 22A: daño de contacto con cactus (1 HP cada 10
                // ticks — la inmunidad `hurt_cooldown` hace de
                // cadencia; se comprueba DESPUÉS de decrementar para
                // que el intervalo exacto sea 10).
                if touching_cactus && m.hurt_cooldown == 0 {
                    m.health -= 1;
                    m.hurt_cooldown = HURT_COOLDOWN;
                }
                // Fase 16A (wiki Arrow): decae la inmunidad a flechas.
                if m.arrow_cd > 0 {
                    m.arrow_cd -= 1;
                }
                if m.attack_cooldown > 0 {
                    m.attack_cooldown -= 1;
                }
                if m.shoot_cooldown > 0 {
                    m.shoot_cooldown -= 1;
                }
                if m.breed_cooldown > 0 {
                    m.breed_cooldown -= 1;
                }
                m.age = m.age.saturating_add(1);
                if m.baby && m.age >= GROW_UP_TICKS {
                    m.baby = false;
                }
                if m.love > 0 {
                    m.love -= 1;
                }
                // La lana esquilara rebrota con el tiempo (wiki Sheep).
                if m.kind == MobKind::Sheep && m.sheared && m.wool_timer > 0 {
                    m.wool_timer -= 1;
                    if m.wool_timer == 0 {
                        m.sheared = false;
                    }
                }
                // Fase 13D (wiki Zombified Piglin): el pigman
                // provocado PERDONA con el tiempo ("revert to a
                // neutral state after a certain amount of time (if
                // left alone)", update del 10 Nov 2010).
                if m.kind == MobKind::ZombiePigman && m.forgive_timer > 0 {
                    m.forgive_timer -= 1;
                    if m.forgive_timer == 0 {
                        m.provoked = false;
                    }
                }
                // La gallina pone un huevo cada 6000–12000 ticks.
                if m.kind == MobKind::Chicken {
                    if m.egg_timer > 0 {
                        m.egg_timer -= 1;
                    }
                    if m.egg_timer == 0 {
                        m.egg_timer = self.rng.range(EGG_MIN, EGG_MAX + 1) as u32;
                        eggs.push(m.pos + vec3(0.0, 0.3, 0.0));
                    }
                }
                // Fase 15C (wiki Splash Potion): efectos de poción del
                // mob (los aplica el estallido de una splash lanzada
                // por el jugador; `by_player` se pone al aplicarlos,
                // así que la muerte por veneno suelta drops + orbes).
                // El veneno DAÑA 1 HP/20 ticks y el mob PUEDE morir,
                // salvo las resistentes (araña/no-muertos: wiki tabla
                // "Mob Effects" — "Healed by Poison"), que se CURAN.
                // La regeneración cura a todos; el daño de regen a
                // no-muertos era un bug de 1.0 (Jeb: "Totally failed
                // at writing an if-statement") y NO se implementa
                // (fiel al bug; ROADMAP 15C §5).
                if !m.effects.is_empty() {
                    let (dmg, heal) = m.effects.tick();
                    if dmg > 0 {
                        if m.kind.poison_resistant() {
                            m.health = (m.health + dmg).min(st.health);
                        } else {
                            m.health -= dmg;
                            if m.health <= 0 && !deaths.contains(&i) {
                                deaths.push(i);
                            }
                        }
                    }
                    if heal > 0 {
                        m.health = (m.health + heal).min(st.health);
                    }
                }
                // Fuego: los no-muertos arden 1 HP/s con sol ≥15° y cielo
                // abierto (wiki Zombie/Skeleton 2011). Se apagan a la
                // sombra o de noche (simplificación: sin lluvia). Fase
                // 13A: el agua TAMBIÉN apaga la llama (wiki Fire) y el
                // fuego de Fase 13A renueva `burn_life` (finita) al
                // contacto — la rama del sol NO la borra si hay vida de
                // fuego restante.
                if st.burns_in_daylight {
                    let (_sun_x, sun_y, _sun_z) = crate::time::sun_dir(time.tick);
                    let exposed = world.sky_light_at(
                        m.pos.x.floor() as i32,
                        (m.pos.y + hh + 0.5) as i32,
                        m.pos.z.floor() as i32,
                    ) >= 14;
                    // Fase 16F (wiki Rain: "Rain prevents monsters
                    // from burning"): la lluvia IMPIDE el encendido
                    // por sol.
                    if sun_y >= SUN_BURN_HEIGHT && exposed && !fx.precip {
                        if !m.burning {
                            m.burning = true;
                            m.burn_timer = 20;
                            m.burn_life = u32::MAX;
                            // Fase 14B (wiki Enderman, línea 19:
                            // "endermen will teleport when coming in
                            // contact with elements that damage it
                            // such as water, lava, rain and
                            // sunlight"): el sol también los hace
                            // teletransportar (a la sombra).
                            if m.kind == MobKind::Enderman {
                                m.tp_pending = true;
                            }
                        }
                    } else if m.burning && m.burn_life == u32::MAX {
                        // La llama era del SOL y ya no hay exposición:
                        // se apaga. La llama de FUEGO (burn_life finita)
                        // sobrevive a la sombra y decae sola más abajo.
                        m.burning = false;
                    } else if m.burning && fx.precip && exposed {
                        // Fase 16F (wiki Rain: "Rain puts out fires"):
                        // la lluvia apaga la llama de CUALQUIER origen
                        // si el mob está expuesto al cielo (ROADMAP
                        // 16F §3.4).
                        m.burning = false;
                        m.burn_life = 0;
                        m.burn_timer = 0;
                    }
                }
                if m.burning {
                    // Fase 13D: los mobs del Nether son INMUNES al
                    // fuego — su llama es COSMÉTICA (la carga del
                    // Blaze; el parpadeo espontáneo del Zombie Pigman
                    // en el Overworld, "without appearing to cause
                    // them any harm", wiki Zombified Piglin). No reciben
                    // daño por burning ni decae su llama.
                    if !m.kind.is_nether_mob() {
                        m.burn_timer = m.burn_timer.saturating_sub(1);
                        if m.burn_timer == 0 {
                            m.health -= 1;
                            m.burn_timer = 20;
                            if m.health <= 0 && !deaths.contains(&i) {
                                deaths.push(i);
                            }
                        }
                        // Fase 13A: la vida de la llama decae (fuego); el sol
                        // (u32::MAX) arde mientras dure la exposición.
                        if m.burn_life > 0 && m.burn_life != u32::MAX {
                            m.burn_life -= 1;
                            if m.burn_life == 0 {
                                m.burning = false;
                            }
                        }
                    }
                    // Fase 13A (wiki Fire): el agua apaga la llama.
                    let cell = world.get(
                        m.pos.x.floor() as i32,
                        m.pos.y.floor() as i32,
                        m.pos.z.floor() as i32,
                    );
                    if blocks::is_water(cell) {
                        m.burning = false;
                        m.burn_life = 0;
                    }
                }
                // Deambulación: cada 40–100 ticks se elige dirección
                // (25% de quedarse quieto).
                if m.wander_timer > 0 {
                    m.wander_timer -= 1;
                }
                if m.wander_timer == 0 {
                    m.wander_timer = self.rng.range(40, 100) as u32;
                    if self.rng.range(0, 4) == 0 {
                        m.wander_active = false;
                    } else {
                        m.wander_active = true;
                        m.wander_yaw = m.yaw + self.rng.range(-40, 40) as f32 * 0.05;
                    }
                }
            }

            // (2) Decisión de IA (solo lectura).
            // Fase 22A (wiki Squid_2011): el calamar necesita saber
            // si está en AGUA — flotabilidad neutra + deambulación 3D
            // en agua; en tierra («beached») es IMÓVIL (la deambulación
            // no se aplica) pero cae con gravedad y recibe daño por
            // caída (existentes). La celda de los pies manda.
            let squid_water = self.mobs[i].kind == MobKind::Squid
                && blocks::is_water(world.get(
                    self.mobs[i].pos.x.floor() as i32,
                    self.mobs[i].pos.y.floor() as i32,
                    self.mobs[i].pos.z.floor() as i32,
                ));
            let pcenter = player.pos + vec3(0.0, 0.9, 0.0);
            let mcenter = vec3(
                self.mobs[i].pos.x,
                self.mobs[i].pos.y + hh * 0.5,
                self.mobs[i].pos.z,
            );
            let dist3 = (pcenter - mcenter).length();
            let hdist = horizontal_dist(self.mobs[i].pos, player.pos);
            let mut move_dir = Vec3::ZERO;
            let mut face: Option<Vec3> = None;
            let mut contact = false;
            // Fase 16D (wiki Slime): el Tiny EMPUJA al jugador en vez
            // de dañar ("can push them").
            let mut push = false;
            let mut shoot = false;
            // Fase 13D: estado de vuelo/ataque de los mobs del Nether.
            let mut climb = false; // Ghast: gana altitud (wiki Ghast).
            let mut blaze_fly = false; // Blaze: estado volador.
            let mut blaze_cycle = false; // Blaze: ciclo carga→ráfaga.
            let mut magma_hop: Option<Vec3> = None; // Magma: salto de este tick.
            // Fase 16D: salto del slime (también en pasivo) + aggro
            // capturado para el intervalo (20/40) y la deriva.
            let mut slime_hop: Option<Vec3> = None;
            let mut slime_aggro = false;
            #[derive(Clone, Copy, PartialEq)]
            enum FuseAct {
                Lit,
                Cancel,
                TickDown,
                Explode,
            }
            let mut fuse_act: Option<FuseAct> = None;

            if self.mobs[i].kind.is_hostile() {
                // Agresividad: hostiles normales detectan a 16 bloques;
                // la araña es neutral de día salvo luz ≤9 o provocación
                // (wiki Spider 2011).
                let aggro = match self.mobs[i].kind {
                    MobKind::Spider => {
                        self.mobs[i].provoked
                            || world.light_at(
                                self.mobs[i].pos.x.floor() as i32,
                                self.mobs[i].pos.y.floor() as i32,
                                self.mobs[i].pos.z.floor() as i32,
                                time.internal_sky(),
                            ) <= SPIDER_AGGRO_LIGHT
                    }
                    // Fase 13D (wiki Zombified Piglin): NEUTRAL hasta
                    // que se le provoca ("not initially hostile ...
                    // they will converge ... if a single member is
                    // attacked").
                    MobKind::ZombiePigman => self.mobs[i].provoked,
                    // Fase 14B (wiki Enderman): "Endermen are not
                    // hostile until the player looks at them. When
                    // sighted, an enderman will froth at the mouth and
                    // become hostile" — la mirada se resuelve en el
                    // paso especial de tick (raycast + LOS) que marca
                    // `provoked`; el daño también provoca (apply_damage).
                    MobKind::Enderman => self.mobs[i].provoked,
                    // Fase 13D (wiki Ghast): objetivo a 100 bloques
                    // ("can target a player up to 100 blocks away").
                    MobKind::Ghast => dist3 <= GHAST_TARGET_RANGE,
                    // Fase 13D (wiki Blaze): "They will not start
                    // flying unless they spot the player" — exige
                    // línea de visión.
                    MobKind::Blaze => {
                        dist3 <= DETECT_RANGE
                            && line_of_sight(
                                world,
                                self.mobs[i].pos + vec3(0.0, hh * 0.7, 0.0),
                                pcenter,
                            )
                    }
                    _ => dist3 <= DETECT_RANGE,
                };
                if aggro {
                    // Fase 16D: el slime NO usa el giro suave hacia el
                    // jugador — orienta su yaw con la dirección del
                    // salto (fase de aplicación, como el magma). El
                    // giro genérico lo HARÍA orbitar al jugador
                    // cuando está pegado (con hdist <= 1.0 el salto
                    // sigue el yaw actual).
                    if self.mobs[i].kind != MobKind::Slime {
                        face = Some(pcenter);
                    }
                    match self.mobs[i].kind {
                        MobKind::Creeper => {
                            let los = line_of_sight(
                                world,
                                self.mobs[i].pos + vec3(0.0, hh * 0.7, 0.0),
                                pcenter,
                            );
                            match self.mobs[i].fuse {
                                None => {
                                    if hdist <= CREEPER_TRIGGER_DIST && los {
                                        fuse_act = Some(FuseAct::Lit);
                                    }
                                }
                                Some(f) => {
                                    if hdist > CREEPER_CANCEL_DIST || !los {
                                        fuse_act = Some(FuseAct::Cancel);
                                    } else if f <= 1 {
                                        fuse_act = Some(FuseAct::Explode);
                                    } else {
                                        fuse_act = Some(FuseAct::TickDown);
                                    }
                                }
                            }
                            // Persigue hasta la distancia de mecha y se
                            // queda quieto siseando (clásico).
                            if hdist > CREEPER_TRIGGER_DIST {
                                move_dir = toward(self.mobs[i].pos, player.pos);
                            }
                        }
                        MobKind::Skeleton => {
                            // Persigue hasta 8 bloques y se detiene a
                            // disparar (wiki Skeleton 2011).
                            if hdist > 8.0 {
                                move_dir = toward(self.mobs[i].pos, player.pos);
                            }
                            let los = line_of_sight(
                                world,
                                self.mobs[i].pos + vec3(0.0, hh * 0.85, 0.0),
                                pcenter,
                            );
                            if hdist <= DETECT_RANGE && los && self.mobs[i].shoot_cooldown == 0
                            {
                                shoot = true;
                            }
                        }
                        // Fase 13D (wiki Ghast): NO persigue ("it does
                        // not attempt to draw closer the player"); si
                        // el jugador llega a ~16 bloques abre distancia
                        // y sube ("open range and attempt to gain
                        // altitude"). Dispara fireballs rectilíneos SIN
                        // exigir visión ("Their explosions can often be
                        // heard without the impact being seen").
                        MobKind::Ghast => {
                            if hdist < GHAST_KEEP_DISTANCE {
                                move_dir = toward(player.pos, self.mobs[i].pos);
                                climb = true;
                            }
                            if self.mobs[i].shoot_cooldown == 0 {
                                shoot = true;
                            }
                        }
                        // Fase 13D (wiki Blaze): estado volador — se
                        // acerca hasta ~6 bloques y ejecuta el ciclo de
                        // ataque (carga -> ráfaga de 3 -> enfriamiento)
                        // en la fase de aplicación.
                        MobKind::Blaze => {
                            blaze_fly = true;
                            blaze_cycle = true;
                            if hdist > 6.0 {
                                move_dir = toward(self.mobs[i].pos, player.pos);
                            }
                        }
                        // Fase 13D (wiki Magma Cube): movimiento
                        // saltarín — "jumping forward every two seconds
                        // or so"; provocado salta HACIA el jugador
                        // "more quickly". El impulso se aplica en la
                        // fase de física.
                        MobKind::MagmaCube => {
                            if self.mobs[i].on_ground && self.mobs[i].shoot_cooldown == 0 {
                                let dir = if hdist > 1.0 {
                                    toward(self.mobs[i].pos, player.pos)
                                } else {
                                    vec3(
                                        self.mobs[i].wander_yaw.sin(),
                                        0.0,
                                        -self.mobs[i].wander_yaw.cos(),
                                    )
                                };
                                magma_hop = Some(dir);
                            }
                        }
                        // Fase 16D (wiki Slime): el slime SALTA (no
                        // camina — el salto se aplica más abajo,
                        // también en pasivo). El contacto con el
                        // jugador daña a los tamaños 1-3 ("The larger
                        // slimes cause damage on contact proportional
                        // to their size") o EMPUJA al Tiny ("Tiny
                        // slimes deal no direct damage to the player
                        // or other entities, but can push them").
                        // Solape AABB (las cajas miden 0.6-4.8).
                        MobKind::Slime => {
                            let sp = self.mobs[i].pos;
                            let hw = st.width * 0.5 + 0.3; // + mitad del jugador (0.6).
                            let v_over = sp.y < player.pos.y + 1.8
                                && player.pos.y < sp.y + st.height;
                            let overlapping = (sp.x - player.pos.x).abs() < hw
                                && (sp.z - player.pos.z).abs() < hw
                                && v_over;
                            if overlapping {
                                if st.contact_damage > 0 {
                                    if self.mobs[i].attack_cooldown == 0 {
                                        contact = true;
                                    }
                                } else {
                                    push = true; // Tiny: empuja SIN daño.
                                }
                            }
                        }
                        _ => {
                            // Zombie/Araña/Pigman provocado: persigue y
                            // golpea por contacto.
                            if hdist > 1.4 {
                                move_dir = toward(self.mobs[i].pos, player.pos);
                            }
                            if hdist <= 1.6
                                && (mcenter.y - pcenter.y).abs() < 2.2
                                && self.mobs[i].attack_cooldown == 0
                                && st.contact_damage > 0
                            {
                                contact = true;
                            }
                        }
                    }
                }
                // Fase 16D (wiki Slime): hopping — "Slimes move by
                // hopping. They will always hop toward the closest
                // player within 16 blocks (spherical) distance, even
                // if they can't see that player. If no player is in
                // range, they will simply hop in a straight line in
                // whatever direction they were left facing." La
                // detección hostil del clon es 16 esféricos SIN línea
                // de visión ✓. Intervalo: 20 provocado ("Slimes hop
                // faster when pursuing a player") / 40 pasivo. En
                // pasivo saltan hacia su yaw actual (al nacer mira a
                // una dirección aleatoria — spawn_at).
                if self.mobs[i].kind == MobKind::Slime {
                    // El aggro se captura SIEMPRE (la deriva horizontal
                    // del salto lo necesita también en el aire).
                    slime_aggro = aggro;
                    if self.mobs[i].on_ground && self.mobs[i].shoot_cooldown == 0 {
                        slime_hop = Some(if aggro && hdist > 1.0 {
                            toward(self.mobs[i].pos, player.pos)
                        } else {
                            vec3(
                                self.mobs[i].yaw.sin(),
                                0.0,
                                -self.mobs[i].yaw.cos(),
                            )
                        });
                    }
                }
            } else {
                // Pasivo: modo amor (cría con trigo; wiki Breeding).
                // Fase 22A (wiki Squid_2011 trivia): «Squid are the
                // only Passive mobs that will not breed; squid can't
                // enter "love mode"» — el calamar NUNCA cría (gate
                // defensivo: el comando feed tampoco lo acepta).
                if self.mobs[i].kind != MobKind::Squid
                    && self.mobs[i].love > 0
                    && !self.mobs[i].baby
                {
                    let mut best: Option<(usize, f32)> = None;
                    for (j, o) in self.mobs.iter().enumerate() {
                        if j == i || o.kind != self.mobs[i].kind || o.baby || o.love == 0 {
                            continue;
                        }
                        let d = horizontal_dist(self.mobs[i].pos, o.pos);
                        if d <= 8.0 && best.map_or(true, |(_, bd)| d < bd) {
                            best = Some((j, d));
                        }
                    }
                    if let Some((j, d)) = best {
                        face = Some(self.mobs[j].pos + vec3(0.0, 0.5, 0.0));
                        if d > 1.0 {
                            move_dir = toward(self.mobs[i].pos, self.mobs[j].pos);
                        }
                        if d <= 1.2 && i < j {
                            breeds.push((i, j));
                        }
                    }
                }
                // Deambulación aleatoria. Fase 22A (wiki Squid_2011):
                // el calamar SOLO deambula EN AGUA («Squid stay alive
                // but become immobile when beached on the land»); en
                // tierra se queda quieto (la gravedad y el daño por
                // caída sí se aplican más abajo).
                if move_dir.length_squared() < 1e-6
                    && self.mobs[i].wander_active
                    && (self.mobs[i].kind != MobKind::Squid || squid_water)
                {
                    move_dir = vec3(
                        self.mobs[i].wander_yaw.sin(),
                        0.0,
                        -self.mobs[i].wander_yaw.cos(),
                    );
                    face = Some(self.mobs[i].pos + move_dir);
                }
            }

            // (3) Aplicación: orientación, mecha, contacto, disparo y
            // física (mutación corta + gravedad + colisión por ejes).
            // Fase 13D: `kind` se captura ANTES del borrow mutable de
            // `m` (el tipo se necesita en la física de vuelo/salto).
            let kind = self.mobs[i].kind;
            {
                let m = &mut self.mobs[i];
                if let Some(f) = face {
                    m.yaw = lerp_angle(m.yaw, yaw_toward(m.pos, f), 0.35);
                }
                match fuse_act {
                    Some(FuseAct::Lit) => m.fuse = Some(CREEPER_FUSE),
                    Some(FuseAct::Cancel) => m.fuse = None,
                    Some(FuseAct::TickDown) => {
                        if let Some(f) = m.fuse {
                            m.fuse = Some(f - 1);
                        }
                    }
                    Some(FuseAct::Explode) => explode_idx.push(i),
                    None => {}
                }
                if contact {
                    m.attack_cooldown = ATTACK_COOLDOWN;
                    // Fase 15C (wiki Splash Potion): la Fuerza de una
                    // splash también potentia el melee del mob
                    // ("increases melee damage ... with or without
                    // weapons"; mismas cifras que el jugador: +3/nivel).
                    // 17-dic-2026: daño de contacto rebalanceado al 60 %
                    // (MOB_CONTACT_DAMAGE_PCT) — «parece mucho».
                    player.damage_from_mob(scaled_contact_damage(
                        st.contact_damage,
                        m.effects.melee_bonus(),
                    ));
                }
                // Fase 16D (wiki Slime): el Tiny EMPUJA al jugador sin
                // dañarlo ("can push them, occasionally into lava or
                // other hazards"): impulso horizontal HACIA AFUERA del
                // slime (SLIME_TINY_PUSH_SPEED) que SOBRESCRIBE la
                // velocidad horizontal mientras dure el solape (no
                // acumulativa; el clon no tiene knockback — decisión
                // documentada). El jugador lo integra en su update
                // (push/push_timer).
                if push {
                    let mut d =
                        vec3(player.pos.x - m.pos.x, 0.0, player.pos.z - m.pos.z);
                    if d.length_squared() < 1e-6 {
                        // Degenerado (centros coincidentes): empuja
                        // hacia donde mira el slime.
                        d = vec3(m.yaw.sin(), 0.0, -m.yaw.cos());
                    }
                    player.push = d.normalize() * SLIME_TINY_PUSH_SPEED;
                    player.push_timer = 2;
                }
                if shoot {
                    // Fase 13D: el Ghast dispara con su propia cadencia
                    // (GHAST_SHOOT_COOLDOWN); el esqueleto usa la
                    // clásica (SHOOT_COOLDOWN).
                    m.shoot_cooldown = if m.kind == MobKind::Ghast {
                        GHAST_SHOOT_COOLDOWN
                    } else {
                        SHOOT_COOLDOWN
                    };
                    shots.push(i);
                }
                // Fase 13D (wiki Magma Cube): impulso de salto —
                // vertical + orientación hacia la dirección del salto.
                // El desplazamiento horizontal ocurre en la fase de
                // movimiento (deriva slime durante los primeros ticks
                // del salto; simplificación documentada: el motor no
                // integra velocidad horizontal).
                if let Some(dir) = magma_hop {
                    let dn = if dir.length_squared() > 1e-6 {
                        dir.normalize()
                    } else {
                        dir
                    };
                    m.vel.y = MAGMA_JUMP_SPEED;
                    m.on_ground = false;
                    m.yaw = dn.x.atan2(-dn.z);
                    let interval = if hdist <= DETECT_RANGE {
                        MAGMA_AGGRO_JUMP_INTERVAL
                    } else {
                        MAGMA_JUMP_INTERVAL
                    };
                    m.shoot_cooldown = interval;
                }
                // Fase 16D (wiki Slime): impulso de salto — paralelo
                // del magma (vertical + orientación hacia la
                // dirección del salto; la deriva horizontal ocurre en
                // la fase de movimiento). Intervalo: 20 provocado /
                // 40 pasivo.
                if let Some(dir) = slime_hop {
                    let dn = if dir.length_squared() > 1e-6 {
                        dir.normalize()
                    } else {
                        dir
                    };
                    m.vel.y = SLIME_JUMP_SPEED;
                    m.on_ground = false;
                    m.yaw = dn.x.atan2(-dn.z);
                    m.shoot_cooldown = if slime_aggro {
                        SLIME_AGGRO_JUMP_INTERVAL
                    } else {
                        SLIME_JUMP_INTERVAL
                    };
                }
                // Fase 13D (wiki Blaze): ciclo de ataque — CARGA (se
                // "enciende": "they catch fire for a short while before
                // making their attack") -> RÁFAGA de 3 fireballs ->
                // ENFRIAMIENTO ("after the attack they have a short
                // cool down"). La llama de carga es COSMÉTICA (el Blaze
                // es inmune al fuego; burn_timer/burn_life a tope).
                if blaze_cycle {
                    if m.charge > 0 {
                        m.charge -= 1;
                        if m.charge == 0 {
                            m.burst = BLAZE_BURST_SHOTS as u8;
                            m.burning = false;
                            m.burn_life = 0;
                            m.burn_timer = 0;
                        }
                    } else if m.burst > 0 {
                        if m.shoot_cooldown == 0 {
                            m.burst -= 1;
                            m.shoot_cooldown = if m.burst == 0 {
                                BLAZE_COOLDOWN
                            } else {
                                BLAZE_BURST_INTERVAL
                            };
                            shots.push(i);
                        }
                    } else if m.shoot_cooldown == 0 {
                        m.charge = BLAZE_CHARGE_TICKS;
                        m.burning = true;
                        m.burn_life = u32::MAX;
                        m.burn_timer = u32::MAX;
                    }
                }

                // Gravedad (Fase 13D: el Ghast SIEMPRE flota y el
                // Blaze vuela cuando está agresivo — wiki Blaze: "They
                // will not start flying unless they spot the player").
                let floats = kind == MobKind::Ghast || blaze_fly;
                // Fase 22A (wiki Squid_2011; Beta 1.3+ «move in three
                // dimensions»): el calamar EN AGUA tiene flotabilidad
                // NEUTRA (sin gravedad) + cabeceo lento de deriva
                // (animación «jittery» con ganancia neta de altitud
                // cero — wiki Beta 1.5). EN tierra («beached») cae con
                // gravedad normal y recibe daño por caída (existentes
                // más abajo).
                if floats {
                    if climb {
                        // Ghast: "attempt to gain altitude" cuando el
                        // jugador se acerca.
                        m.vel.y = 2.0;
                    } else if kind == MobKind::Ghast {
                        // Vaivén suave de crucero + ascenso si queda
                        // muy por debajo del jugador.
                        m.vel.y = (m.age as f32 * 0.1).sin() * 0.5;
                        if m.pos.y < player.pos.y - 6.0 {
                            m.vel.y = 1.0;
                        }
                    } else {
                        // Blaze: planea a la altura del jugador + 1.
                        let target = player.pos.y + 1.0;
                        m.vel.y = ((target - m.pos.y) * 2.0).clamp(-3.0, 3.0);
                    }
                    m.on_ground = false;
                    m.fall_distance = 0.0;
                } else if squid_water {
                    // Flotabilidad neutra: sin gravedad; cabeceo lento
                    // de deriva vertical (ganancia neta cero).
                    m.vel.y = (m.age as f32 * 0.1).sin() * 0.35;
                    m.on_ground = false;
                    m.fall_distance = 0.0;
                } else {
                    m.vel.y -= GRAVITY * TICK_DT;
                    if m.vel.y < -MAX_FALL_SPEED {
                        m.vel.y = -MAX_FALL_SPEED;
                    }
                }
                // Fase 13D (Magma Cube): deriva horizontal durante los
                // primeros 12 ticks del salto (salto estilo slime —
                // "jumping forward"; el motor no integra velocidad
                // horizontal, simplificación documentada).
                if kind == MobKind::MagmaCube
                    && move_dir.length_squared() < 1e-6
                {
                    let interval = if hdist <= DETECT_RANGE {
                        MAGMA_AGGRO_JUMP_INTERVAL
                    } else {
                        MAGMA_JUMP_INTERVAL
                    };
                    if m.shoot_cooldown > interval.saturating_sub(12) {
                        move_dir = if hdist > 1.0 {
                            toward(m.pos, player.pos)
                        } else {
                            vec3(m.wander_yaw.sin(), 0.0, -m.wander_yaw.cos())
                        };
                    }
                }
                // Fase 16D (wiki Slime): la MISMA deriva horizontal
                // durante los primeros 12 ticks del salto. En pasivo,
                // hacia la dirección en la que quedó mirando ("hop in
                // a straight line in whatever direction they were
                // left facing"); provocado, hacia el jugador.
                if kind == MobKind::Slime && move_dir.length_squared() < 1e-6 {
                    let interval = if slime_aggro {
                        SLIME_AGGRO_JUMP_INTERVAL
                    } else {
                        SLIME_JUMP_INTERVAL
                    };
                    if m.shoot_cooldown > interval.saturating_sub(12) {
                        move_dir = if slime_aggro && hdist > 1.0 {
                            toward(m.pos, player.pos)
                        } else {
                            vec3(m.yaw.sin(), 0.0, -m.yaw.cos())
                        };
                    }
                }
                // Movimiento horizontal con colisión por ejes + auto-salto.
                // El retroceso activo (vel.x/z > umbral) tiene PRIORIDAD:
                // mientras dura el empujón el mob no avanza con su IA. Sin
                // esto, un zombi persiguiendo cancelaba el empujón en el
                // mismo tick (avanzaba ~0.17 hacia el jugador frente a
                // ~0.20 de knockback) y apenas se veía 0.03 bloques de
                // retroceso total.
                let knockback_active = m.vel.x.abs() >= 0.05 || m.vel.z.abs() >= 0.05;
                if move_dir.length_squared() > 1e-6 && !knockback_active {
                    let dir = move_dir.normalize();
                    // Fase 13C (wiki Soul Sand): "It slows the movement
                    // of any player or mob" — los mobs sobre arena de
                    // almas se mueven a 0.4x (misma aproximación que el
                    // jugador; la wiki 2011 no da cifra).
                    let soul_mul = if world.get(
                        m.pos.x.floor() as i32,
                        (m.pos.y - 0.05).floor() as i32,
                        m.pos.z.floor() as i32,
                    ) == blocks::SOUL_SAND
                    {
                        0.4
                    } else {
                        1.0
                    };
                    // Fase 15C (wiki Splash Potion): la Velocidad
                    // también acelera a los mobs (misma fórmula que
                    // el jugador: ×(1 + 0.2×nivel)).
                    let step = st.speed
                        * TICK_DT
                        * soul_mul
                        * m.effects.speed_mult()
                        * MOB_SPEED_MULT;
                    let hw = st.width * 0.5 * scale;
                    let nx = m.pos.x + dir.x * step;
                    if !mob_collides(world, vec3(nx, m.pos.y, m.pos.z), hw, hh) {
                        m.pos.x = nx;
                    } else if m.on_ground {
                        m.vel.y = JUMP_SPEED;
                        m.on_ground = false;
                    }
                    let nz = m.pos.z + dir.z * step;
                    if !mob_collides(world, vec3(m.pos.x, m.pos.y, nz), hw, hh) {
                        m.pos.z = nz;
                    } else if m.on_ground {
                        m.vel.y = JUMP_SPEED;
                        m.on_ground = false;
                    }
                }
                // 17-dic-2026 (pedido del usuario «al pegarles
                // retrocedan levemente»): el retroceso/empuje horizontal
                // (`vel.x/z`, que apply_damage/snowballs/etc. suman) se
                // integra con colisión y decae cada tick (MOB_KNOCKBACK_DECAY).
                // Antes solo se integraba vel.y y el golpe no movía al mob.
                {
                    let hw = st.width * 0.5 * scale;
                    let kx = m.vel.x;
                    let kz = m.vel.z;
                    if kx.abs() > 0.05 {
                        let nx = m.pos.x + kx * TICK_DT;
                        if !mob_collides(world, vec3(nx, m.pos.y, m.pos.z), hw, hh) {
                            m.pos.x = nx;
                        } else {
                            m.vel.x = 0.0;
                        }
                    }
                    if kz.abs() > 0.05 {
                        let nz = m.pos.z + kz * TICK_DT;
                        if !mob_collides(world, vec3(m.pos.x, m.pos.y, nz), hw, hh) {
                            m.pos.z = nz;
                        } else {
                            m.vel.z = 0.0;
                        }
                    }
                    m.vel.x *= MOB_KNOCKBACK_DECAY;
                    m.vel.z *= MOB_KNOCKBACK_DECAY;
                    if m.vel.x.abs() < 0.05 {
                        m.vel.x = 0.0;
                    }
                    if m.vel.z.abs() < 0.05 {
                        m.vel.z = 0.0;
                    }
                }
                // Movimiento vertical + daño por caída (wiki Falling).
                // `was_on`: estado del tick anterior — lo usa el
                // pisoteo de 18A (más abajo) para detectar aterrizajes.
                let was_on = m.on_ground;
                let ny = m.pos.y + m.vel.y * TICK_DT;
                let hw = st.width * 0.5 * scale;
                if mob_collides(world, vec3(m.pos.x, ny, m.pos.z), hw, hh) {
                    if m.vel.y < 0.0 {
                        m.on_ground = true;
                        if m.fall_distance > SAFE_FALL {
                            let dmg = (m.fall_distance - SAFE_FALL).floor() as i32;
                            if dmg > 0 {
                                m.health -= dmg;
                                if m.health <= 0 && !deaths.contains(&i) {
                                    deaths.push(i);
                                }
                                // Fase 18D (ROADMAP 18D §3.5; wiki
                                // Achievement_2011 «When Pigs Fly»): el
                                // mob MONTADO por el jugador sufre daño
                                // por caída al aterrizar → se encola el
                                // evento del logro (mismo canal que
                                // SniperDuel). En 1.0 el jugador NO
                                // recibe daño montado («as of Beta
                                // 1.6» — desviación documentada).
                                if player.riding_pig == Some(m.id) {
                                    self.achv_events.push(
                                        crate::achievements::AchvEvent::RiddenFallDamage,
                                    );
                                }
                            }
                        }
                        m.fall_distance = 0.0;
                    }
                    m.vel.y = 0.0;
                } else {
                    m.pos.y = ny;
                    m.on_ground = false;
                    if m.vel.y < 0.0 {
                        m.fall_distance += -m.vel.y * TICK_DT;
                    }
                }
                // Sondeo de suelo en reposo (estabilidad). Los mobs que
                // flotan (Ghast/Blaze volador) nunca se apoyan.
                if !floats && !m.on_ground && m.vel.y <= 0.0 {
                    if mob_collides(world, vec3(m.pos.x, m.pos.y - 0.05, m.pos.z), hw, hh) {
                        m.on_ground = true;
                        m.fall_distance = 0.0;
                    }
                }
                // Fase 18A (ROADMAP 18A §3.6; pisoteo de Wheat_2011 /
                // Farmland_2011): el mob pisotea al ATERRIZAR o al
                // pisar una celda NUEVA (mismo criterio que el jugador
                // en main.rs). El cultivo de la celda de los pies se
                // destruye — maduro suelta 1 WHEAT (wiki: «They only
                // drop wheat if the crop was fully grown»); la
                // farmland de soporte acumula pasos (umbral 1..10
                // runtime vía `wart_roll`). El clon NO tiene sneaking
                // (decisión congelada): desviación documentada.
                if m.on_ground {
                    let cell = (
                        m.pos.x.floor() as i32,
                        m.pos.y.floor() as i32,
                        m.pos.z.floor() as i32,
                    );
                    let salt = world.crop_tick as u32;
                    if !was_on || m.trample_cell != Some(cell) {
                        let (crop, _rev) = world.trample(cell, salt);
                        if crop == Some(7) {
                            drops.spawn(vec3(m.pos.x, m.pos.y + 0.3, m.pos.z), items::WHEAT, 1);
                        }
                    }
                    m.trample_cell = Some(cell);
                } else {
                    m.trample_cell = None;
                }
            }
        }
        // ---- Procesamiento de eventos ----

        // Huevos de gallina (wiki Chicken: suelta un ítem Huevo).
        for p in eggs {
            drops.spawn(p, items::EGG, 1);
        }

        // Cría (wiki Breeding): los padres se acercan, se encuentran y nace
        // un bebé; ambos ponen 5 min de enfriamiento.
        for &(i, j) in &breeds {
            let ok = self
                .mobs
                .get(i)
                .map_or(false, |a| a.kind.is_passive() && a.love > 0)
                && self.mobs.get(j).map_or(false, |b| b.love > 0);
            if !ok {
                continue;
            }
            let kind = self.mobs[i].kind;
            // Fase 22B (ROADMAP 22B §3.1; wiki Sheep/Breeding Pre6+ =
            // 1.0): la cría OVEJA hereda el color de UN padre al azar.
            // La tirada sólo ocurre con ovejas (el stream rng del
            // resto de crías NO cambia).
            let (color_a, color_b) = (self.mobs[i].color, self.mobs[j].color);
            let mid = (self.mobs[i].pos + self.mobs[j].pos) * 0.5 + vec3(0.0, 0.05, 0.0);
            self.mobs[i].love = 0;
            self.mobs[i].breed_cooldown = BREED_COOLDOWN;
            self.mobs[j].love = 0;
            self.mobs[j].breed_cooldown = BREED_COOLDOWN;
            let baby_color = if kind == MobKind::Sheep {
                Some(if self.rng.range(0, 2) == 0 {
                    color_a
                } else {
                    color_b
                })
            } else {
                None
            };
            let id = self.spawn_at(kind, mid);
            if let Some(baby) = self.mobs.iter_mut().find(|m| m.id == id) {
                baby.baby = true;
                baby.age = 0;
                if let Some(c) = baby_color {
                    baby.color = c;
                }
            }
        }

        // Disparos (Fase 13D: esqueleto -> flecha; Ghast/Blaze ->
        // fireball). Wiki Skeleton/Arrow 2011 y wiki Ghast/Blaze.
        for i in shots {
            // Copia corta para no solapar borrowing con spawn_fireball.
            let spec = self.mobs.get(i).map(|m| (m.kind, m.pos));
            let Some((kind, pos)) = spec else {
                continue;
            };
            match kind {
                MobKind::Skeleton => {
                    let from = pos + vec3(0.0, kind.stats().height * 0.85, 0.0);
                    let to = player.pos + vec3(0.0, 1.0, 0.0);
                    let d = to - from;
                    let dist = d.length();
                    if dist > 0.5 {
                        let dir = d / dist;
                        // Compensación de gravedad: el tiempo de vuelo es
                        // dist/velocidad; se sube g·t/2 para que la flecha
                        // caiga sobre el objetivo.
                        let t = dist / ARROW_SPEED;
                        let vel = dir * ARROW_SPEED + vec3(0.0, ARROW_GRAVITY * t * 0.5, 0.0);
                        self.arrows.push(Arrow {
                            pos: from,
                            vel,
                            damage: ARROW_DAMAGE,
                            age: 0,
                            by_player: false,
                            stuck: false,
                            anchor: None,
                            // Fase 17D: origen = la boca del esqueleto
                            // (las flechas de esqueleto no disparan
                            // Sniper Duel — `by_player` lo impide).
                            origin: from,
                        });
                    }
                }
                MobKind::Ghast => {
                    // Fireball desde la BOCA del Ghast: el borde de su
                    // caja 4×4×4 hacia el objetivo, "slightly above
                    // the player's head" (wiki Ghast). Si naciera en
                    // el centro impactaría a su propio lanzador.
                    let center = pos + vec3(0.0, 2.0, 0.0);
                    let to = player.pos + vec3(0.0, 1.9, 0.0);
                    let d = to - center;
                    let len = d.length();
                    if len > 0.5 {
                        // Offset 3.2: para CUALQUIER dirección, el
                        // mayor componente horizontal es ≥ 3.2/√2 =
                        // 2.26 > 2.15 (semiancho de la caja con
                        // margen) -> el fireball nace FUERA de la caja
                        // del propio ghast.
                        let from = center + d / len * 3.2;
                        self.spawn_fireball(FireballKind::Ghast, from, d);
                    }
                }
                MobKind::Blaze => {
                    // Fireball desde la cabeza (el Blaze flota a la
                    // altura del jugador + 1).
                    let from = pos + vec3(0.0, 1.5, 0.0);
                    let to = player.pos + vec3(0.0, 1.0, 0.0);
                    self.spawn_fireball(FireballKind::Blaze, from, to - from);
                }
                _ => {}
            }
        }

        // Explosiones de creepers (en orden inverso: los índices no se
        // desplazan entre sí). El creeper que explota NO suelta drops
        // (wiki Creeper 2011: la pólvora solo cae si muere sin explotar).
        explode_idx.sort_unstable();
        for &i in explode_idx.iter().rev() {
            let center =
                self.mobs[i].pos + vec3(0.0, self.mobs[i].kind.stats().height * 0.5, 0.0);
            if self.mobs[i].charged {
                // Fase 16F (wiki Thunderstorm_2011: el creeper rayado
                // es "supercharged ... much more powerful explosion" —
                // ×1.5, relleno documentado ROADMAP 16F §3.6).
                self.explode_with_power(
                    center,
                    world,
                    player,
                    drops,
                    CREEPER_POWER * 1.5,
                );
            } else {
                self.explode_at(center, world, player, drops);
            }
            self.mobs.remove(i);
        }

        // Muertes por daño (fuego/caída): sueltan drops y se retiran.
        deaths.sort_unstable();
        for &i in deaths.iter().rev() {
            let (kind, sheared, color, pos, size, by_player, cook) = {
                let m = &self.mobs[i];
                (
                    m.kind,
                    m.sheared,
                    m.color,
                    m.pos,
                    m.size,
                    m.by_player,
                    // Fase 15A (wiki Fire Aspect): muerto ardiendo con
                    // Fire Aspect -> carne cocida.
                    m.burning && m.fa_lvl > 0,
                )
            };
            self.mobs.remove(i);
            // Fase 17B: muerte ambiental (fuego/caída) — el golpe que
            // mató no es una flecha de esqueleto, sin disco.
            Self::drop_loot(kind, size, sheared, color, pos, &mut self.rng, drops, 0, cook, by_player, false);
            // Fase 15A: orbes si la muerte se atribuye al jugador (el
            // fuego/suelo ambientales NO ponen el flag, pero un mob ya
            // herido por el jugador y luego ardido SÍ los suelta).
            if by_player {
                let v = crate::xp::mob_value(kind, size, &mut self.rng);
                self.xp.spawn_value(pos, v);
            }
        }

        // Despawn: los hostiles a >128 bloques del jugador desaparecen al
        // instante (wiki Mob); también se retiran los caídos fuera del
        // mundo. Los pasivos persisten (wiki).
        self.mobs.retain(|m| {
            if m.kind.is_hostile() && horizontal_dist(m.pos, player.pos) > DESPAWN_DIST {
                return false;
            }
            m.pos.y > -2.0
        });

        // Flechas: gravedad, choque con bloques, con el jugador y con
        // mobs. Fase 16A: las del jugador (by_player) golpean a TODOS
        // los mobs, se CLAVAN en los bloques donde fallan y son
        // recuperables; las de esqueleto mueren al tocar un bloque
        // (comportamiento anterior, simplificación documentada).
        let mut k = 0;
        while k < self.arrows.len() {
            let mut gone = false;
            if self.arrows[k].stuck {
                // Fase 16A (wiki Arrow): clavada, vive "exactly a
                // minute" (1200 ticks) y desaparece; si su celda ancla
                // deja de ser sólida, CAE ("the arrow will fall and
                // can injure the player or a mob").
                self.arrows[k].age += 1;
                if self.arrows[k].age >= ARROW_STUCK_AGE {
                    gone = true;
                } else if let Some((ax, ay, az)) = self.arrows[k].anchor {
                    if !world.solid_at(ax, ay, az) {
                        self.arrows[k].stuck = false;
                        self.arrows[k].anchor = None;
                        self.arrows[k].vel = Vec3::ZERO;
                        self.arrows[k].age = 0;
                    }
                }
            } else {
                self.arrows[k].age += 1;
                if self.arrows[k].age >= ARROW_MAX_AGE {
                    gone = true;
                } else {
                    self.arrows[k].vel.y -= ARROW_GRAVITY * TICK_DT;
                    let np = self.arrows[k].pos + self.arrows[k].vel * TICK_DT;
                    let by_player = self.arrows[k].by_player;
                    let bx = np.x.floor() as i32;
                    let by = np.y.floor() as i32;
                    let bz = np.z.floor() as i32;
                    if world.solid_at(bx, by, bz) {
                        if by_player {
                            // Fase 16A (wiki Arrow): "Arrows that
                            // cause no damage to targets (i.e.: when
                            // you miss) will become stuck in the
                            // block they hit".
                            self.arrows[k].pos = np;
                            self.arrows[k].vel = Vec3::ZERO;
                            self.arrows[k].age = 0;
                            self.arrows[k].stuck = true;
                            self.arrows[k].anchor = Some((bx, by, bz));
                        } else {
                            // Flecha de esqueleto: muere al tocar el
                            // bloque (no se clava — simplificación
                            // documentada en ROADMAP 16A).
                            gone = true;
                        }
                    } else {
                        let pc = player.pos + vec3(0.0, 0.9, 0.0);
                        if (np - pc).length() < 0.7 {
                            player.damage_from_projectile(self.arrows[k].damage);
                            gone = true;
                        } else if let Some(mi) = Self::arrow_hit_mob(&self.mobs, np, by_player) {
                            // Fase 16A (wiki Arrow): "Immediately
                            // after hitting the target, there is a
                            // cooldown during which the target will
                            // be immune to further arrow damage.
                            // Arrows hitting the mob in this state
                            // will lose all speed and drop to the
                            // ground."
                            if self.mobs[mi].arrow_cd > 0 {
                                // Inmunidad: sin daño y TODA la
                                // velocidad perdida (cae al suelo).
                                self.arrows[k].vel = Vec3::ZERO;
                            } else {
                                self.mobs[mi].arrow_cd = ARROW_CD_TICKS;
                                let mid = self.mobs[mi].id;
                                let dmg = self.arrows[k].damage;
                                let kb = self.arrows[k].vel * 0.04;
                                // Fase 15A: las flechas atribuyen la
                                // muerte al jugador (orbes de XP).
                                // Fase 16A: las del jugador SIEMPRE
                                // atribuyen al jugador (el arco ya
                                // existe; las de esqueleto conservan
                                // la atribución de 15A).
                                if by_player {
                                    self.mobs[mi].by_player = true;
                                }
                                // Fase 17D (wiki Sniper Duel): kind +
                                // posición ANTES de apply_damage (que
                                // RETIRA al mob si muere).
                                let (was_skeleton, mpos) = match self.mobs.get(mi) {
                                    Some(m) => (m.kind == MobKind::Skeleton, m.pos),
                                    None => (false, Vec3::ZERO),
                                };
                                // Fase 17B (wiki Music_Disc_2011): el
                                // golpe que mata es una flecha — si NO
                                // es del jugador (flecha de esqueleto)
                                // gobierna el drop del disco de música
                                // en el creeper.
                                let died =
                                    self.apply_damage(mi, dmg, kb, drops, 0, !by_player);
                                // Fase 17D (wiki Achievement, Sniper
                                // Duel): «Kill a skeleton with an arrow
                                // from more than 50 meters» — flecha del
                                // jugador + esqueleto muerto + distancia
                                // del punto de disparo > 50 m (ROADMAP
                                // 17D §2/§6; la wiki documenta el bug
                                // vanilla «unachievable» — el clon
                                // implementa la INTENCIÓN).
                                if died && by_player && was_skeleton {
                                    if (self.arrows[k].origin - mpos).length()
                                        > SNIPER_DUEL_DIST
                                    {
                                        self.achv_events
                                            .push(crate::achievements::AchvEvent::SniperDuel);
                                    }
                                }
                                if !died {
                                    if let Some(j) = self.find(mid) {
                                        if self.mobs[j].kind == MobKind::Enderman {
                                            self.mobs[j].tp_pending = true;
                                        }
                                    }
                                }
                                // Simplificación documentada: la
                                // flecha que impacta a un mob se
                                // CONSUME (en vanilla se clavaba en
                                // el mob y NO era recuperable).
                                gone = true;
                            }
                        } else {
                            self.arrows[k].pos = np;
                        }
                    }
                }
            }
            if gone {
                self.arrows.remove(k);
            } else {
                k += 1;
            }
        }

        // Perlas de Ender (Fase 14B; wiki Ender Pearl): gravedad +
        // choque con bloques. Al impactar, el jugador se
        // teletransporta a la posición segura más cercana y recibe
        // PEARL_DAMAGE de daño ("Teleporting causes 5 points of
        // damage" — falling damage).
        let mut p = 0;
        while p < self.pearls.len() {
            let mut gone = false;
            self.pearls[p].age += 1;
            if self.pearls[p].age >= PEARL_MAX_AGE {
                gone = true;
            } else {
                self.pearls[p].vel.y -= PEARL_GRAVITY * TICK_DT;
                let np = self.pearls[p].pos + self.pearls[p].vel * TICK_DT;
                if world.solid_at(np.x.floor() as i32, np.y.floor() as i32, np.z.floor() as i32)
                {
                    if let Some(spot) = Self::safe_teleport_spot(np, world) {
                        player.pos = spot;
                        player.vel = Vec3::ZERO;
                        player.damage(PEARL_DAMAGE);
                    }
                    gone = true;
                } else {
                    self.pearls[p].pos = np;
                }
            }
            if gone {
                self.pearls.remove(p);
            } else {
                p += 1;
            }
        }

        // Bolas de nieve (Fase 16F; wiki Snowball_2011): gravedad +
        // choque con mobs/bloques. Daño SÓLO a Blaze (3 HP) y Ender
        // Dragon (1 HP); el resto recibe knockback. El impacto
        // provoca al Zombie Pigman y teletransporta al Enderman.
        // Al impactar en un bloque: despawn SIN drop ("snowballs ...
        // disappear" — no se recogen del suelo en la época).
        let mut s = 0;
        while s < self.snowballs.len() {
            let mut gone = false;
            self.snowballs[s].age += 1;
            if self.snowballs[s].age >= SNOWBALL_MAX_AGE {
                gone = true;
            } else {
                self.snowballs[s].vel.y -= SNOWBALL_GRAVITY * TICK_DT;
                let np = self.snowballs[s].pos + self.snowballs[s].vel * TICK_DT;
                if let Some(mi) = self.snowball_hit_mob(np) {
                    let kind = self.mobs[mi].kind;
                    let kb = {
                        let v = self.snowballs[s].vel;
                        let l = v.length().max(1e-4);
                        v / l * SNOWBALL_KNOCKBACK + vec3(0.0, SNOWBALL_KNOCK_UP, 0.0)
                    };
                    // "If a snowball hits a Zombie Pigman, it will
                    // become hostile" (wiki Snowball) + el Enderman
                    // teletransporta ante proyectiles (wiki Enderman).
                    if kind == MobKind::ZombiePigman {
                        self.mobs[mi].provoked = true;
                    }
                    if kind == MobKind::Enderman {
                        self.mobs[mi].tp_pending = true;
                    }
                    let dmg = match kind {
                        MobKind::Blaze => SNOWBALL_DAMAGE_BLAZE,
                        MobKind::EnderDragon => SNOWBALL_DAMAGE_DRAGON,
                        _ => 0,
                    };
                    if dmg > 0 {
                        // Fase 15A: la snowball la lanza el jugador →
                        // atribución de muerte (orbes/drops).
                        self.mobs[mi].by_player = true;
                        // Fase 17B: la snowball no es flecha de
                        // esqueleto (sin drop de disco).
                        self.apply_damage(mi, dmg, kb, drops, 0, false);
                    } else if kind != MobKind::EndCrystal {
                        // Knockback sin daño (el End Crystal es
                        // estacionario, igual que en apply_damage).
                        self.mobs[mi].vel += kb;
                    }
                    gone = true;
                } else if world.solid_at(np.x.floor() as i32, np.y.floor() as i32, np.z.floor() as i32)
                {
                    gone = true; // bloque: despawn sin drop.
                } else {
                    self.snowballs[s].pos = np;
                }
            }
            if gone {
                self.snowballs.remove(s);
            } else {
                s += 1;
            }
        }

        // Ojos de Ender (Fase 14B; wiki Eye of Ender): fase de FLOTACIÓN
        // de 3 s hacia el stronghold más cercano —solo en el Overworld:
        // "The Eye of Ender's right-click function only works in the
        // Overworld"— y después CAÍDA hasta aterrizar como ítem
        // recogible (decisión: siempre recogible; el "shattering into
        // particles" de la wiki es flavour de partículas, fuera de
        // alcance). A < EYE_HOME_RANGE del portal: baja hacia el suelo
        // SOBRE el portal ("float toward the ground directly above the
        // portal").
        let mut e = 0;
        while e < self.eyes.len() {
            let mut gone = false;
            self.eyes[e].age += 1;
            if self.eyes[e].floating {
                if self.eyes[e].age >= EYE_FLOAT_TICKS {
                    // "float in the air for three seconds before
                    // either falling back to the ground": acaba la
                    // flotación → gravedad.
                    self.eyes[e].floating = false;
                } else if world.dim == crate::world::Dim::Overworld {
                    if let Some(near) = world.nearest_stronghold(
                        self.eyes[e].pos.x.floor() as i32,
                        self.eyes[e].pos.z.floor() as i32,
                    ) {
                        let target = vec3(
                            near[0] as f32 + 0.5,
                            near[1] as f32 + 1.0, // el anillo del portal vive en cy+1
                            near[2] as f32 + 0.5,
                        );
                        let to = target - self.eyes[e].pos;
                        let hdist = (to.x * to.x + to.z * to.z).sqrt();
                        let (ux, uz) = if hdist > 1e-4 {
                            (to.x / hdist, to.z / hdist)
                        } else {
                            (0.0, 0.0)
                        };
                        self.eyes[e].vel = if hdist < EYE_HOME_RANGE {
                            vec3(ux * EYE_H_SPEED * 0.5, -EYE_DESCENT_SPEED, uz * EYE_H_SPEED * 0.5)
                        } else {
                            // "float diagonally upwards for about
                            // fifteen blocks in the direction of the
                            // nearest Stronghold"
                            vec3(ux * EYE_H_SPEED, EYE_V_SPEED, uz * EYE_H_SPEED)
                        };
                    }
                }
                // Integración con choque (la flotación ignora la
                // gravedad: velocidad constante hacia el objetivo).
                let np = self.eyes[e].pos + self.eyes[e].vel * TICK_DT;
                if world.solid_at(np.x.floor() as i32, np.y.floor() as i32, np.z.floor() as i32) {
                    self.eyes[e].floating = false; // choca: pasa a caída
                } else {
                    self.eyes[e].pos = np;
                }
            } else {
                self.eyes[e].vel.y -= EYE_GRAVITY * TICK_DT;
                let np = self.eyes[e].pos + self.eyes[e].vel * TICK_DT;
                let nx = np.x.floor() as i32;
                let ny = np.y.floor() as i32;
                let nz = np.z.floor() as i32;
                if world.solid_at(nx, ny, nz) {
                    // Impacta un bloque: aterriza donde estaba.
                    drops.spawn(self.eyes[e].pos, items::EYE_OF_ENDER, 1);
                    gone = true;
                } else if world.solid_at(nx, ny - 1, nz) {
                    // Apoyado en el suelo: ítem recogible.
                    drops.spawn(np, items::EYE_OF_ENDER, 1);
                    gone = true;
                } else if np.y < -8.0 || self.eyes[e].age >= EYE_MAX_AGE {
                    gone = true; // vacío/caducidad: desaparece.
                } else {
                    self.eyes[e].pos = np;
                }
            }
            if gone {
                self.eyes.remove(e);
            } else {
                e += 1;
            }
        }

        // Splash Potions (Fase 15C; wiki Splash Potion: "may be thrown
        // as a weapon"): gravedad + choque con bloques. Al impactar
        // ESTALLA (`splash_burst`: efectos en área + empujón); fuera
        // del mundo (y < -8) desaparece SIN estallar.
        let mut sp = 0;
        while sp < self.splashes.len() {
            self.splashes[sp].age += 1;
            let mut gone = false;
            let mut burst: Option<(Vec3, u16)> = None;
            if self.splashes[sp].age >= SPLASH_MAX_AGE {
                gone = true;
            } else {
                self.splashes[sp].vel.y -= SPLASH_GRAVITY * TICK_DT;
                let np = self.splashes[sp].pos + self.splashes[sp].vel * TICK_DT;
                if world.solid_at(np.x.floor() as i32, np.y.floor() as i32, np.z.floor() as i32)
                {
                    // Estalla en la última posición válida.
                    burst = Some((self.splashes[sp].pos, self.splashes[sp].item));
                    gone = true;
                } else if np.y < -8.0 {
                    gone = true;
                } else {
                    self.splashes[sp].pos = np;
                }
            }
            if gone {
                self.splashes.remove(sp);
            } else {
                sp += 1;
            }
            // El estallido se procesa TRAS retirar el proyectil
            // (los borrow checks lo piden así).
            if let Some((bpos, bitem)) = burst {
                self.splash_burst(bpos, bitem, world, player, drops);
            }
        }

        // Fase 13D (wiki Ghast): las FLECHAS también desvían fireballs
        // ("deflected by shooting arrows at them"): la flecha se
        // consume y el fireball vuelve hacia su lanzador (un par
        // flecha/fireball por tick; simplificación documentada).
        let mut pair: Option<(usize, usize)> = None;
        'fb: for fi in 0..self.fireballs.len() {
            if self.fireballs[fi].kind != FireballKind::Ghast
                || self.fireballs[fi].deflected
            {
                continue;
            }
            for (ai, a) in self.arrows.iter().enumerate() {
                if (a.pos - self.fireballs[fi].pos).length() < 0.55 {
                    pair = Some((fi, ai));
                    break 'fb;
                }
            }
        }
        if let Some((fi, ai)) = pair {
            self.deflect_fireball(fi);
            self.arrows.remove(ai);
        }

        // Fireballs (Fase 13D): trayectoria RECTILÍNEA sin gravedad
        // (wiki Ghast: "straight trajectory unaffected by gravity").
        // Orden de impactos: jugador -> mob -> bloque. Los de Ghast
        // SON explosivos y DESVIABLES (wiki Ghast: "The player can
        // reflect fireballs by hitting them with anything before they
        // impact, even bare hands"); los de Blaze NO son explosivos,
        // NO son desviables y PRENDEN a lo que impactan (wiki Blaze:
        // "set players and mobs alike on fire").
        let mut k = 0;
        while k < self.fireballs.len() {
            let mut gone = false;
            let mut boom: Option<(Vec3, bool)> = None; // (centro, splash)
            self.fireballs[k].age += 1;
            if self.fireballs[k].age >= FIREBALL_MAX_AGE {
                gone = true;
            } else {
                let (kind, deflected, np) = {
                    let fb = &self.fireballs[k];
                    (fb.kind, fb.deflected, fb.pos + fb.vel * TICK_DT)
                };
                let pc = player.pos + vec3(0.0, 0.9, 0.0);
                if !deflected && (np - pc).length() < 0.8 {
                    // Impacto DIRECTO en el jugador.
                    match kind {
                        FireballKind::Ghast => {
                            // "A direct hit from point blank range will
                            // deal a full 10 hearts of damage" (20).
                            player.damage_from_explosion(GHAST_DIRECT_DAMAGE);
                            let away = pc - np;
                            let alen = away.length().max(1e-4);
                            player.vel += away / alen * 6.0 + vec3(0.0, 3.0, 0.0);
                            // Explota al impactar (destruye bloques); el
                            // daño directo YA se aplicó (sin splash).
                            boom = Some((np, false));
                        }
                        FireballKind::Blaze => {
                            player.damage_from_mob_fire(BLAZE_FIREBALL_DAMAGE);
                            player.burning = crate::player::BURN_SECONDS;
                        }
                    }
                    gone = true;
                } else if let Some(mi) = self.fireball_hit_mob(np) {
                    // Impacto en un mob (los fireballs desviados pueden
                    // matar a su lanzador — wiki Ghast: "It is possible
                    // to kill Ghasts by reflecting their attacks back
                    // at them").
                    match kind {
                        FireballKind::Ghast => {
                            let kb = self
                                .mobs
                                .get(mi)
                                .map_or(vec3(0.0, 4.0, 0.0), |m| {
                                    let d = m.pos + vec3(0.0, 0.5, 0.0) - np;
                                    let l = d.length().max(1e-4);
                                    d / l * 4.0 + vec3(0.0, 2.0, 0.0)
                                });
                            // Fase 15A: los fireballs (desviados o no)
                            // atribuyen la muerte — decisión ROADMAP 15A.
                            self.mobs[mi].by_player = true;
                            // Fase 17D (wiki Return to Sender): kind
                            // ANTES de apply_damage (retira al mob si
                            // muere).
                            let was_ghast = self
                                .mobs
                                .get(mi)
                                .map_or(false, |m| m.kind == MobKind::Ghast);
                            let died = self.apply_damage(mi, GHAST_DIRECT_DAMAGE, kb, drops, 0, false);
                            // «Destroy a Ghast with a fireball» — vale
                            // cualquier fireball de ghast que mate a un
                            // ghast (desviado o no; la wiki describe el
                            // caso reflectido — ROADMAP 17D §2).
                            if died && was_ghast {
                                self.achv_events.push(
                                    crate::achievements::AchvEvent::GhastFireballKill,
                                );
                            }
                            boom = Some((np, false));
                        }
                        FireballKind::Blaze => {
                            // Fase 15A: atribución al jugador (ROADMAP).
                            self.mobs[mi].by_player = true;
                            let died =
                                self.apply_damage(mi, BLAZE_FIREBALL_DAMAGE, Vec3::ZERO, drops, 0, false);
                            if !died {
                                if let Some(m) = self.mobs.get_mut(mi) {
                                    if !m.kind.is_nether_mob() {
                                        m.burning = true;
                                        m.burn_timer = 20;
                                        m.burn_life = BLAZE_IGNITE_LIFE;
                                    }
                                }
                            }
                        }
                    }
                    gone = true;
                } else if world.solid_at(
                    np.x.floor() as i32,
                    np.y.floor() as i32,
                    np.z.floor() as i32,
                ) {
                    // Impacto en un bloque.
                    match kind {
                        FireballKind::Ghast => boom = Some((np, true)),
                        // Los fireballs de Blaze NO destruyen bloques
                        // (wiki Blaze: "not explosive") y no prenden
                        // bloques (sólo "players and mobs").
                        FireballKind::Blaze => {}
                    }
                    gone = true;
                } else {
                    self.fireballs[k].pos = np;
                }
            }
            if let Some((center, splash)) = boom {
                self.fireball_explode(center, world, player, drops, splash);
            }
            if gone {
                self.fireballs.remove(k);
            } else {
                k += 1;
            }
        }

        // Colisión entre DOS fireballs de Ghast (Fase 13D; wiki Ghast:
        // "When two Ghast fireballs collide, one is deflected to a
        // random direction while the other explodes upon impact").
        let mut exploded: Vec<usize> = Vec::new();
        'pair: for a in 0..self.fireballs.len() {
            for b in (a + 1)..self.fireballs.len() {
                if self.fireballs[a].kind != FireballKind::Ghast
                    || self.fireballs[b].kind != FireballKind::Ghast
                {
                    continue;
                }
                if (self.fireballs[a].pos - self.fireballs[b].pos).length() < 0.6 {
                    exploded.push(a);
                    // Wiki Ghast: "one is deflected to a random
                    // direction while the other explodes upon impact".
                    let ang = self.rng.f01() * std::f32::consts::TAU;
                    self.fireballs[b].vel =
                        vec3(ang.cos(), 0.15, ang.sin()).normalize() * GHAST_FIREBALL_SPEED;
                    self.fireballs[b].deflected = true;
                    continue 'pair;
                }
            }
        }
        for &a in exploded.iter().rev() {
            let center = self.fireballs[a].pos;
            self.fireball_explode(center, world, player, drops, true);
            self.fireballs.remove(a);
        }

        // Spawn natural (anillo 24–48 bloques; luz ≤7 para hostiles).
        self.try_natural_spawn(world, player, time, fx);
    }
}
impl MobManager {
    /// Drops de muerte de la época 1.0 (verificado por mob en la wiki de
    /// noviembre de 2011). La oveja suelta 1 de lana solo si NO está
    /// esquilada; el creeper explota sin drops (quien muere sin explotar
    /// suelta pólvora); la arña SOLO hilos (el Spider Eye es de 1.9pre2).
    /// Drops de un mob al morir (wiki 2011 por mob). `looting` =
    /// nivel de Looting del arma (Fase 15A; wiki: "+1 to max loot
    /// drop" — se sube el MÁXIMO de cada drop con rango; los fijos
    /// como la lana no cambian). `cook` = el mob murió ardiendo con
    /// Fire Aspect (wiki Fire Aspect: "Will cook meat if mob is
    /// killed while it is on fire") — la carne cruda suelta su versión
    /// cocida.
    fn drop_loot(
        kind: MobKind,
        // Fase 16D: el tamaño importa para el Slime (sólo el Tiny
        // suelta slimeballs — wiki Slimeball 2011). El resto de
        // especies lo ignoran.
        size: u8,
        sheared: bool,
        // Fase 22B (ROADMAP 22B §3.2): color de lana de la OVEJA
        // (data value 0-15). Sólo lo usa el caso Sheep; el resto de
        // especies pasan 0.
        color: u8,
        pos: Vec3,
        rng: &mut Rng,
        drops: &mut DropManager,
        looting: u8,
        cook: bool,
        // Fase 15B (wiki Spider 2011): el Spider Eye SOLO se suelta si
        // la araña murió directamente por el jugador ("they will only
        // drop spider eyes when directly killed by the player").
        by_player: bool,
        // Fase 17B (wiki Music_Disc_2011): el golpe QUE MATÓ fue una
        // FLECHA DE ESQUELETO. GOBIERNA el drop del disco de música en
        // el creeper («dropped when a Creeper is killed by a
        // Skeleton's arrow»). sólo lo pone el sitio de flecha
        // (apply_damage ← arrow-hit); el resto de muertes pasan false.
        by_skeleton_arrow: bool,
    ) {
        let p = pos + vec3(0.0, 0.3, 0.0);
        // Rango con máximo elevado por Looting (0 = sin bono).
        let loot = looting as i32;
        match kind {
            MobKind::Pig => {
                // Chuleta cruda 0–2 (wiki Pig 2011); COCIDA si murió
                // ardiendo con Fire Aspect.
                let n = rng.range(0, 3 + loot);
                if n > 0 {
                    let meat = if cook {
                        items::COOKED_PORKCHOP
                    } else {
                        items::RAW_PORKCHOP
                    };
                    drops.spawn(p, meat, n as u8);
                }
            }
            MobKind::Sheep => {
                // 1 de lana si no está esquilada (wiki Sheep 2011).
                // La lana NO crece con Looting (drop fijo). Fase
                // 22B: la lana es DE SU COLOR (ROADMAP 22B §3.2).
                if !sheared {
                    drops.spawn(p, wool_item_for_color(color), 1);
                }
            }
            MobKind::Cow => {
                // Cuero 0–2 + carne cruda 1–3 (wiki Cow 2011); la
                // carne suelta STEAK si murió ardiendo con Fire Aspect.
                let leather = rng.range(0, 3 + loot);
                if leather > 0 {
                    drops.spawn(p, items::LEATHER, leather as u8);
                }
                let beef = rng.range(1, 4 + loot);
                let meat = if cook { items::STEAK } else { items::RAW_BEEF };
                drops.spawn(p, meat, beef as u8);
            }
            MobKind::Chicken => {
                // Plumas 0–2 + pollo crudo 1 (wiki Chicken, Beta 1.8+);
                // el pollo suelta COOKED_CHICKEN si murió ardiendo.
                let feathers = rng.range(0, 3 + loot);
                if feathers > 0 {
                    drops.spawn(p, items::FEATHER, feathers as u8);
                }
                let chicken = if cook {
                    items::COOKED_CHICKEN
                } else {
                    items::RAW_CHICKEN
                };
                drops.spawn(p, chicken, 1);
            }
            MobKind::Zombie => {
                // Carne podrida 0–2 (wiki Zombie 2011).
                let n = rng.range(0, 3 + loot);
                if n > 0 {
                    drops.spawn(p, items::ROTTEN_FLESH, n as u8);
                }
            }
            MobKind::Skeleton => {
                // Hueso 0–2 + flecha 0–2 (wiki Skeleton 2011).
                let bone = rng.range(0, 3 + loot);
                if bone > 0 {
                    drops.spawn(p, items::BONE, bone as u8);
                }
                let arrow = rng.range(0, 3 + loot);
                if arrow > 0 {
                    drops.spawn(p, items::ARROW, arrow as u8);
                }
            }
            MobKind::Creeper => {
                // Pólvora 0–2 SOLO si no explotó (wiki Creeper 2011): esta
                // ruta es muerte por daño, nunca explosión.
                let n = rng.range(0, 3 + loot);
                if n > 0 {
                    drops.spawn(p, items::GUNPOWDER, n as u8);
                }
                // Fase 17B (wiki Music_Disc_2011): muerto por FLECHA DE
                // ESQUELETO suelta un disco de música — 13 o cat, 50/50
                // (relleno documentado: la wiki no dice cuál; trivia —
                // el dorado 13 fue más común hasta Beta 1.2_02 y el
                // verde cat desde Beta 1.3). NO afectado por Looting
                // (drop único). Un creeper que EXPLOTA no llega aquí.
                if by_skeleton_arrow {
                    let disc = if rng.range(0, 2) == 0 {
                        items::DISC_13
                    } else {
                        items::DISC_CAT
                    };
                    drops.spawn(p, disc, 1);
                }
            }
            MobKind::Spider => {
                // Hilos 0–2 (wiki Spider 2011: "String (0-2) on death").
                // Fase 15B: + Spider Eye 0–1 SOLO si murió por el
                // jugador — wiki Spider 2011: "after 1.9pre2: Spider
                // Eye (0-1) on death" + "they will only drop spider
                // eyes when directly killed by the player". (El
                // comentario 13D que decía que 1.9pre2 era POSTERIOR a
                // 1.0 era incorrecto: 1.9pre2 es ANTERIOR a 1.0.)
                let n = rng.range(0, 3 + loot);
                if n > 0 {
                    drops.spawn(p, items::STRING, n as u8);
                }
                if by_player {
                    let eye = rng.range(0, 2 + loot);
                    if eye > 0 {
                        drops.spawn(p, items::SPIDER_EYE, eye as u8);
                    }
                }
            }
            // --- Fase 13D (mobs del Nether, wiki 2011) ---
            MobKind::Ghast => {
                // Pólvora 0–2 + Lágrima de Ghast 0–1 (wiki Ghast:
                // "Gunpowder (0-2) on death. Ghast Tear (0-1) on
                // death").
                let powder = rng.range(0, 3 + loot);
                if powder > 0 {
                    drops.spawn(p, items::GUNPOWDER, powder as u8);
                }
                let tear = rng.range(0, 2 + loot);
                if tear > 0 {
                    drops.spawn(p, items::GHAST_TEAR, tear as u8);
                }
            }
            MobKind::Blaze => {
                // Vara de Blaze 0–1 (wiki Blaze: "0-1 Blaze Rod").
                let rod = rng.range(0, 2 + loot);
                if rod > 0 {
                    drops.spawn(p, items::BLAZE_ROD, rod as u8);
                }
            }
            MobKind::ZombiePigman => {
                // Carne podrida 0–1 + pepita de oro 0–1 (wiki
                // Zombified Piglin: "Rotten Flesh (0-1), Gold Nugget
                // (0-1)").
                let flesh = rng.range(0, 2 + loot);
                if flesh > 0 {
                    drops.spawn(p, items::ROTTEN_FLESH, flesh as u8);
                }
                let nugget = rng.range(0, 2 + loot);
                if nugget > 0 {
                    drops.spawn(p, items::GOLD_NUGGET, nugget as u8);
                }
            }
            MobKind::MagmaCube => {
                // SIN drops en 1.0 (wiki Magma Cube: "drops: None");
                // la división al morir vive en [`MobManager::split_magma`].
            }
            MobKind::Slime => {
                // Fase 16D (wiki Slime infobox: "Slimeballs (0-2) when
                // tiny slime dies" + "Tiny slimes do not split and drop
                // 0-2 slimeballs on death"): SÓLO el Tiny suelta
                // slimeballs; los tamaños grandes sólo se DIVIDEN
                // ([`MobManager::split_slime`], sin ítems).
                if size == 0 {
                    let n = rng.range(SLIMEBALL_DROP_MIN, SLIMEBALL_DROP_MAX + 1);
                    if n > 0 {
                        drops.spawn(p, items::SLIMEBALL, n as u8);
                    }
                }
            }
            // --- Fase 14B (wiki Enderman) ---
            MobKind::Enderman => {
                // "Ender Pearl 0-1 on death" (infobox wiki Enderman).
                let n = rng.range(0, 2 + loot);
                if n > 0 {
                    drops.spawn(p, items::ENDER_PEARL, n as u8);
                }
            }
            // --- Fase 14C (wiki Ender Dragon / End Crystal) ---
            MobKind::EnderDragon => {
                // SIN drops de ítems: el trofeo (Dragon Egg) se COLOCA
                // como bloque en el santuario al morir (no se suelta);
                // el "massive amount of experience" se omite (el clon
                // no tiene XP — simplificación documentada).
            }
            MobKind::EndCrystal => {
                // SIN drops: al morir EXPLOTA y deja un bloque de
                // bedrock en su lugar (wiki End Crystal); no suelta
                // ítems.
            }
            MobKind::Squid => {
                // Fase 22A (wiki Squid_2011 infobox): «drops=Ink
                // Sacs (0-3) upon death». Looting sube el MÁXIMO
                // (precedente Pig 0-2 → 0-2+loot).
                let n = rng.range(0, 4 + loot);
                if n > 0 {
                    drops.spawn(p, items::INK_SAC, n as u8);
                }
            }
        }
    }

    /// Teletransporta al Enderman `i` a una superficie aleatoria a
    /// radio [`ENDERMAN_TP_MIN`]–[`ENDERMAN_TP_MAX`] con 3 celdas de
    /// cabezada libres (su hitbox mide 2.9; wiki Enderman: "Their exact
    /// size is 0.6x0.6x2.9") y sin fluido. Tras el teleport mira al
    /// jugador. Devuelve false si no hay destino seguro (el mob se
    /// queda; el disparador sigue pendiente — wiki: "They will not
    /// teleport back to the player unless he/she moves to an area that
    /// has enough space").
    fn enderman_teleport(&mut self, i: usize, world: &World, player: &Player) -> bool {
        use crate::world::{WORLD_HEIGHT, WORLD_SIZE_X, WORLD_SIZE_Z};
        let ang = self.rng.f01() * std::f32::consts::TAU;
        let dist =
            ENDERMAN_TP_MIN + self.rng.f01() * (ENDERMAN_TP_MAX - ENDERMAN_TP_MIN);
        let tx = (self.mobs[i].pos.x + ang.cos() * dist).floor() as i32;
        let tz = (self.mobs[i].pos.z + ang.sin() * dist).floor() as i32;
        if tx < 1 || tz < 1 || tx >= WORLD_SIZE_X as i32 - 1 || tz >= WORLD_SIZE_Z as i32 - 1 {
            return false;
        }
        let gy = world.height_at(tx as usize, tz as usize);
        let fy = gy + 1; // pies sobre el bloque de suelo
        if fy < 1 || fy + 2 >= WORLD_HEIGHT as i32 {
            return false;
        }
        // El destino debe tener SUELO sólido bajo los pies: en el End
        // las columnas fuera de la isla son vacío (height_at bajo) y
        // un Enderman perseguido no debe teletransportarse al void.
        if !world.solid_at(tx, fy - 1, tz) {
            return false;
        }
        for dy in 0..3 {
            if world.solid_at(tx, fy + dy, tz) {
                return false;
            }
        }
        let cell = world.get(tx, fy, tz);
        if blocks::is_water(cell) || blocks::is_lava(cell) {
            return false;
        }
        self.mobs[i].pos = vec3(tx as f32 + 0.5, fy as f32, tz as f32 + 0.5);
        self.mobs[i].vel = Vec3::ZERO;
        self.mobs[i].fall_distance = 0.0;
        self.mobs[i].tp_cd = ENDERMAN_TP_CD;
        // Mira al jugador tras el teleport (convención del motor:
        // frontal = (sin yaw, 0, −cos yaw)).
        let dx = player.pos.x - self.mobs[i].pos.x;
        let dz = player.pos.z - self.mobs[i].pos.z;
        self.mobs[i].yaw = dx.atan2(-dz);
        true
    }

    /// Posición DE PIE más segura cerca del impacto de una perla
    /// (Fase 14B): la celda del impacto, hasta 3 hacia arriba y las 4
    /// adyacentes a cada altura. Válida = celdas de pies+cabeza no
    /// sólidas, suelo sólido debajo y sin agua/lava en los pies.
    fn safe_teleport_spot(impact: Vec3, world: &World) -> Option<Vec3> {
        let ix = impact.x.floor() as i32;
        let iy = impact.y.floor() as i32;
        let iz = impact.z.floor() as i32;
        for dy in 0..=3i32 {
            for &(dx, dz) in &[(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (x, y, z) = (ix + dx, iy + dy, iz + dz);
                if y < 1 || y + 1 >= crate::world::WORLD_HEIGHT as i32 {
                    continue;
                }
                if world.solid_at(x, y, z) || world.solid_at(x, y + 1, z) {
                    continue;
                }
                if !world.solid_at(x, y - 1, z) {
                    continue;
                }
                let cell = world.get(x, y, z);
                if blocks::is_water(cell) || blocks::is_lava(cell) {
                    continue;
                }
                return Some(vec3(x as f32 + 0.5, y as f32, z as f32 + 0.5));
            }
        }
        None
    }

    /// Explosión de creeper (wiki Explosion / Creeper 2011, calibración
    /// congelada en la investigación de la fase):
    /// - Daño al jugador: [`explosion_damage`] (máx. Normal 49 a bocadillo,
    ///   rango 2·power = 6 bloques, caída cuadrática) + knockback.
    /// - Destrucción de bloques: modelo por bloque con
    ///   `intensity = power·jitter(0.7–1.3) − 0.75·dist − (resist+0.3)·0.3`
    ///   donde `resist = dureza·2.0`; se destruye si intensity > 0 y el
    ///   bloque es rompible (Bedrock nunca). Radio ≈ ceil(power·4/3) = 4.
    /// - Cada bloque destruido suelta su ítem con probabilidad 1/power.
    /// Estallido de una Splash Potion al impactar (Fase 15C; wiki
    /// Splash Potion 2011):
    /// - Radio [`SPLASH_RADIUS`]: "The effects of Splash potions
    ///   travel roughly five blocks from the place it lands".
    /// - Caída de duración con la distancia (mult = 1 − 0.75·d/R;
    ///   "the duration shortening the further away an entity is from
    ///   the center"), mínimo 1 tick.
    /// - Afecta a mobs Y AL JUGADOR ("Splash Effect Potions will
    ///   affect the player if they are within its radius ... can be
    ///   dangerous with harmful potions"): el lanzador se salpica a
    ///   sí mismo si cae cerca (fiel). El veneno del jugador respeta
    ///   el suelo de 1 HP del tick existente.
    /// - Empujón: "Splash potions can do minor explosive pushing
    ///   damage" SIN daño ("does not seem to harm ... in Creative
    ///   Mode") → impulso alejándose del impacto (interpretación
    ///   documentada de "minor"). El dragón y el cristal son
    ///   INMUNES (simplificación documentada); el EndCrystal tampoco
    ///   se mueve (como `apply_damage`).
    /// - `by_player = true` al aplicar efectos: la splash SIEMPRE la
    ///   lanza el jugador (es un arma) → la muerte por veneno suelta
    ///   drops y orbes como cualquier muerte por jugador. Las
    ///   resistentes (araña/no-muertos) se CURAN del veneno en el
    ///   tick per-mob (no aquí: el efecto se aplica y el tick lo
    ///   procesa).
    pub fn splash_burst(
        &mut self,
        center: Vec3,
        item: u16,
        world: &World,
        player: &mut Player,
        drops: &mut DropManager,
    ) {
        let info = crate::potions::splash_info(item);
        let instant_dmg = crate::potions::splash_instant_damage(item);
        let mut harm_ids: Vec<u32> = Vec::new();

        // (1) EL JUGADOR dentro del radio: empujón + efectos.
        let pcenter = player.pos + vec3(0.0, 0.9, 0.0);
        let dp = (pcenter - center).length();
        if dp <= SPLASH_RADIUS {
            let kb = 1.0 - dp / SPLASH_RADIUS; // 0..1 (borde..centro).
            // Empujón horizontal alejándose del impacto.
            let dir = pcenter - center;
            let hlen = vec3(dir.x, 0.0, dir.z).length();
            if hlen > 1e-4 {
                player.vel.x += dir.x / hlen * SPLASH_KB_H * kb;
                player.vel.z += dir.z / hlen * SPLASH_KB_H * kb;
            }
            player.vel.y += SPLASH_KB_V * kb;
            // Efectos con caída de duración (mínimo 1 tick).
            if let Some((effect, lvl, ticks)) = info {
                let mult = 1.0 - SPLASH_FALLOFF * (dp / SPLASH_RADIUS);
                let eff = ((ticks as f32) * mult).max(1.0) as u32;
                player.effects.apply(effect, lvl, eff);
            }
            // Fase 16C (wiki Brewing_2011: la pólvora solo cambia la
            // APLICACIÓN — lanzada vs bebida): la splash de Curación
            // cura al jugador PLANO dentro del radio (el heal es
            // INSTANTÁNEO, sin caída de duración; A LOS MOBS NO les
            // afecta — la mecánica vanilla de curar/dañar a
            // no-muertos-vivos queda fuera, ROADMAP 16C §9).
            if let Some(hp) = crate::potions::splash_instant_heal(item) {
                player.heal(hp);
            }
            // Mejora 2 (Harming/Instant Damage): daña al jugador dentro
            // del radio (el daño de poción no se escala por dificultad).
            if let Some(dmg) = instant_dmg {
                player.damage(dmg);
            }
        }

        // (2) LOS MOBS dentro del radio.
        for i in 0..self.mobs.len() {
            // Dragón y cristal: inmunes a los efectos y al empujón
            // (simplificación documentada; el EndCrystal tampoco se
            // mueve, como en apply_damage).
            if matches!(
                self.mobs[i].kind,
                MobKind::EnderDragon | MobKind::EndCrystal
            ) {
                continue;
            }
            let st = mob_stats(self.mobs[i].kind, self.mobs[i].size);
            let scale = if self.mobs[i].baby { 0.5 } else { 1.0 };
            let mcenter = self.mobs[i].pos + vec3(0.0, st.height * scale * 0.5, 0.0);
            let d = (mcenter - center).length();
            if d > SPLASH_RADIUS {
                continue;
            }
            let kb = 1.0 - d / SPLASH_RADIUS;
            // Empujón vertical: la física de mobs integra vel.y.
            self.mobs[i].vel.y += SPLASH_KB_V * kb;
            // Empujón horizontal: desplazamiento directo con
            // chequeo de solidez (la física horizontal de mobs es
            // por posición, un tick de empujón ≈ 0.25 bloques en el
            // centro).
            let dir = mcenter - center;
            let hlen = vec3(dir.x, 0.0, dir.z).length();
            if hlen > 1e-4 {
                let off = vec3(dir.x, 0.0, dir.z) / hlen * (SPLASH_KB_H * kb * TICK_DT);
                let np = self.mobs[i].pos + off;
                if !world.solid_at(
                    np.x.floor() as i32,
                    np.y.floor() as i32,
                    np.z.floor() as i32,
                ) && !world.solid_at(
                    np.x.floor() as i32,
                    (np.y + st.height * scale).floor() as i32,
                    np.z.floor() as i32,
                ) {
                    self.mobs[i].pos = np;
                }
            }
            // Efectos con caída de duración + atribución al jugador.
            if let Some((effect, lvl, ticks)) = info {
                let mult = 1.0 - SPLASH_FALLOFF * (d / SPLASH_RADIUS);
                let eff = ((ticks as f32) * mult).max(1.0) as u32;
                self.mobs[i].effects.apply(effect, lvl, eff);
                self.mobs[i].by_player = true;
            }
            if instant_dmg.is_some() {
                harm_ids.push(self.mobs[i].id);
            }
        }
        // Mejora 2 (Harming/Instant Damage): daño instantáneo a los mobs
        // del radio (después del bucle para no invalidar índices al
        // retirar los muertos).
        if let Some(dmg) = instant_dmg {
            for id in harm_ids {
                if let Some(idx) = self.find(id) {
                    self.mobs[idx].by_player = true;
                    self.apply_damage(idx, dmg, Vec3::ZERO, drops, 0, false);
                }
            }
        }
    }

    pub fn explode_at(
        &mut self,
        center: Vec3,
        world: &mut World,
        player: &mut Player,
        drops: &mut DropManager,
    ) {
        self.explode_with_power(center, world, player, drops, CREEPER_POWER);
    }

    /// Explosión de CAMA en el Nether/End (Fase 14B; wiki Bed: "Beds
    /// placed in the Nether will explode when the player tries to
    /// sleep" ... "Placing a bed in The End and sleeping in it will
    /// explode as well"). La cama se retira a mano y se suelta SIEMPRE
    /// como ítem ("The bed will drop as a resource, and may be picked
    /// up and placed again"), y la explosión usa [`BED_EXPLOSION_POWER`]
    /// sobre el mismo motor que el creeper. El fuego que la wiki
    /// menciona se omite (decisión de diseño documentada en el
    /// ROADMAP 14B).
    pub fn bed_explode(
        &mut self,
        bed: (i32, i32, i32),
        world: &mut World,
        player: &mut Player,
        drops: &mut DropManager,
    ) {
        let center = vec3(bed.0 as f32 + 0.5, bed.1 as f32 + 0.5, bed.2 as f32 + 0.5);
        // La celda de la cama se retira ANTES de explotar para que el
        // motor de destrucción no la suelte dos veces.
        world.set(bed.0, bed.1, bed.2, blocks::AIR);
        drops.spawn(center, blocks::BED as u16, 1);
        self.explode_with_power(center, world, player, drops, BED_EXPLOSION_POWER);
    }

    /// Motor de explosión con potencia arbitraria (extraído de
    /// [`MobManager::explode_at`] en la Fase 14B para reutilizarlo con
    /// la cama explosiva).
    pub fn explode_with_power(
        &mut self,
        center: Vec3,
        world: &mut World,
        player: &mut Player,
        drops: &mut DropManager,
        power: f32,
    ) {
        // (1) Destrucción de bloques (Fase 14C: extraída a
        // [`MobManager::blast_blocks`] para que la explosión de muerte
        // del dragón la reutilice SIN dañar al jugador).
        self.blast_blocks(center, world, drops, power);
        // (2) Daño + knockback al jugador (en creativo es invulnerable:
        // player.damage() ya lo ignora).
        let pcenter = player.pos + vec3(0.0, 0.9, 0.0);
        let to_p = pcenter - center;
        let dist = to_p.length();
        let damage = explosion_damage(dist, power);
        if damage > 0 {
            player.damage_from_explosion(damage);
            let impact = (1.0 - dist / (2.0 * power)).max(0.0);
            if dist > 1e-4 {
                let dir = to_p / dist;
                player.vel += dir * (impact * 8.0) + vec3(0.0, impact * 4.0, 0.0);
            } else {
                player.vel += vec3(0.0, impact * 6.0, 0.0);
            }
        }
    }

    /// Fase 14C: SOLO destrucción de bloques (SIN daño al jugador) —
    /// extraída de [`MobManager::explode_with_power`]. La usa la
    /// explosión de MUERTE del Ender Dragon ("will detonate", wiki
    /// Ender Dragon), que no debe matar al jugador vencedor. Mecánica
    /// idéntica: radio `power·4/3`, jitter determinista, resistencia al
    /// explosivo = dureza·2 e intensidad `power·jitter − 0.75·dist −
    /// (resistencia+0.3)·0.3`; drop con probabilidad 1/power.
    fn blast_blocks(
        &mut self,
        center: Vec3,
        world: &mut World,
        drops: &mut DropManager,
        power: f32,
    ) {
        let radius = (power * 4.0 / 3.0).ceil() as i32; // 4 con power 3
        let cx = center.x.floor() as i32;
        let cy = center.y.floor() as i32;
        let cz = center.z.floor() as i32;
        for dx in -radius..=radius {
            for dy in -radius..=radius {
                for dz in -radius..=radius {
                    let (bx, by, bz) = (cx + dx, cy + dy, cz + dz);
                    let id = world.get(bx, by, bz);
                    if id == blocks::AIR || !blocks::breakable(id) {
                        continue;
                    }
                    let block_center = vec3(bx as f32 + 0.5, by as f32 + 0.5, bz as f32 + 0.5);
                    let dist = (block_center - center).length();
                    let jitter = 0.7 + self.rng.f01() * 0.6;
                    let hardness = blocks::def(id).hardness;
                    let blast_resistance = hardness * 2.0;
                    let intensity = power * jitter
                        - 0.75 * dist
                        - (blast_resistance + 0.3) * 0.3;
                    if intensity > 0.0 {
                        world.set(bx, by, bz, blocks::AIR);
                        // Fase 23 (wiki TNT): una explosión enciende el
                        // TNT atrapado en el radio con mecha corta
                        // (10-30 ticks) en vez de soltarlo como drop.
                        if id == blocks::TNT {
                            let fuse = 10 + (self.rng.f01() * 21.0) as u32;
                            world.prime_tnt(
                                bx as f32 + 0.5,
                                by as f32 + 0.5,
                                bz as f32 + 0.5,
                                fuse,
                            );
                            continue;
                        }
                        // Probabilidad de drop 1/power (wiki Explosion).
                        if self.rng.f01() < 1.0 / power {
                            let item = crate::items::item_for_block(id)
                                .unwrap_or(id as u16);
                            drops.spawn(block_center, item, 1);
                        }
                    }
                }
            }
        }
    }

    // -------------------------------------------------------------------------
    // Fase 14C — Ender Dragon + End Crystal (wiki Ender Dragon / End
    // Crystal / Dragon Egg / The End). Simulación en un paso especial
    // (el recorrido general los salta): el dragón vuela SIN gravedad,
    // los cristales son estacionarios y curan al dragón.
    // -------------------------------------------------------------------------

    /// ¿Hay un Ender Dragon VIVO? (guarda de "only one Enderdragon",
    /// wiki Ender Dragon).
    pub fn dragon_alive(&self) -> bool {
        self.mobs
            .iter()
            .any(|m| m.kind == MobKind::EnderDragon && m.health > 0)
    }

    /// Vida del Ender Dragon vivo (para la barra del jefe y el STATE
    /// de IA), o None si no hay dragón.
    pub fn dragon_health(&self) -> Option<i32> {
        self.mobs
            .iter()
            .find(|m| m.kind == MobKind::EnderDragon && m.health > 0)
            .map(|m| m.health)
    }

    /// Fase 14C: (re)construye los cristales del End al entrar. La vida
    /// del cristal viaja en el MUNDO: la celda sobre el remate de
    /// bedrock de un pilar NO es bedrock ⟺ cristal vivo. Idempotente:
    /// retira los cristales existentes y enraiza uno por cada celda de
    /// pilar no-bedrock. Lo llama main.rs en cada entrada al End.
    pub fn sync_end_crystals(&mut self, world: &World) {
        self.mobs.retain(|m| m.kind != MobKind::EndCrystal);
        let seed = world.seed();
        for (x, y, z) in world.end_pillar_crystal_cells(seed) {
            if world.get(x, y, z) != blocks::BEDROCK {
                self.spawn_at(
                    MobKind::EndCrystal,
                    vec3(x as f32 + 0.5, y as f32, z as f32 + 0.5),
                );
            }
        }
    }

    /// Paso especial de dragón + cristales (lo llama [`MobManager::tick`]).
    fn tick_end_bosses(
        &mut self,
        world: &mut World,
        player: &mut Player,
        drops: &mut DropManager,
    ) {
        // (0) Enfriamientos + edad de cristales (para la curación).
        for m in self.mobs.iter_mut() {
            if m.kind == MobKind::EnderDragon && m.attack_cooldown > 0 {
                m.attack_cooldown -= 1;
            }
            if m.kind == MobKind::EndCrystal {
                m.age = m.age.saturating_add(1);
            }
        }
        // (1) MUERTES (en reverso: las retiradas desplazan índices).
        //     dragón → explosión (sin daño al jugador) + santuario +
        //     huevo; cristal → explosión (daña al jugador) + bedrock en
        //     su celda + daño al dragón si lo estaba curando.
        let mut died_dragon = false;
        for i in (0..self.mobs.len()).rev() {
            if self.mobs[i].health > 0 {
                continue;
            }
            match self.mobs[i].kind {
                MobKind::EnderDragon => {
                    let pos = self.mobs[i].pos;
                    self.mobs.remove(i);
                    let center = pos + vec3(0.0, 1.5, 0.0);
                    self.blast_blocks(center, world, drops, DRAGON_DEATH_POWER);
                    Self::build_dragon_shrine(pos, world);
                    self.dragon_just_died = true;
                    died_dragon = true;
                    // Fase 15A (wiki Experience): el dragón suelta sus
                    // 20000 puntos (8 orbes × 2500 — el split vive en
                    // [`crate::xp::XpManager::split_value`]). La muerte
                    // del dragón SIEMPRE es del jugador (no hay otra
                    // fuente de daño), así que no se gatea por
                    // `by_player`.
                    self.xp.spawn_value(pos, 20_000);
                }
                MobKind::EndCrystal => {
                    let pos = self.mobs[i].pos;
                    self.mobs.remove(i);
                    let center = pos + vec3(0.0, 0.4, 0.0);
                    self.explode_with_power(center, world, player, drops, CRYSTAL_EXPLOSION_POWER);
                    // "leaving a block of Bedrock in their place".
                    let c = (
                        pos.x.floor() as i32,
                        pos.y.floor() as i32,
                        pos.z.floor() as i32,
                    );
                    world.set(c.0, c.1, c.2, blocks::BEDROCK);
                    // "If the Enderdragon is regenerating from a crystal
                    // when it is destroyed, then the Enderdragon will
                    // take about a small amount of damage".
                    for d in self.mobs.iter_mut() {
                        if d.kind == MobKind::EnderDragon && d.health > 0 {
                            let dc = d.pos + vec3(0.0, 1.5, 0.0);
                            if (dc - center).length() <= CRYSTAL_HEAL_RANGE {
                                d.health -= CRYSTAL_DEATH_DRAGON_DAMAGE;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let _ = died_dragon;
        // (2) IA de los supervivientes: dragón (vuelo) y cristales
        //     (curación). Se recogen primero los índices para no robar
        //     `self` durante las llamadas.
        let dragons: Vec<usize> = self
            .mobs
            .iter()
            .enumerate()
            .filter(|(_, m)| m.kind == MobKind::EnderDragon && m.health > 0)
            .map(|(i, _)| i)
            .collect();
        let crystals: Vec<usize> = self
            .mobs
            .iter()
            .enumerate()
            .filter(|(_, m)| m.kind == MobKind::EndCrystal && m.health > 0)
            .map(|(i, _)| i)
            .collect();
        for i in dragons {
            self.tick_dragon(i, world, player);
        }
        for i in crystals {
            self.tick_crystal(i);
        }
    }

    /// IA del dragón (wiki Ender Dragon): "will flee when looked at,
    /// but will otherwise fly directly at the player". Vuela en 3D SIN
    /// gravedad ni colisión (atraviesa el terreno y DESTRUYE lo que
    /// toca salvo obsidiana/End Stone/bedrock). Ataque de contacto
    /// "flying" (daño 10 + empuje grande).
    fn tick_dragon(&mut self, i: usize, world: &mut World, player: &mut Player) {
        let dcenter0 = self.mobs[i].pos + vec3(0.0, 1.5, 0.0);
        let pcenter = player.pos + vec3(0.0, 0.9, 0.0);
        // ¿MIRADO? (raycast de la mirada; huye si lo ven los ojos).
        let looked_at = {
            let eye = player.eye_pos();
            let dir = player.forward();
            match self.raycast_mobs(eye, dir, DRAGON_FLEE_RANGE) {
                Some((mid, _)) => mid == self.mobs[i].id,
                None => false,
            }
        };
        let to_player = pcenter - dcenter0;
        let dist = to_player.length();
        let move_dir = if looked_at {
            // HUYE: se aleja del jugador.
            if dist > 1e-4 {
                -to_player / dist
            } else {
                vec3(0.0, 1.0, 0.0)
            }
        } else if dist > 1e-4 {
            to_player / dist
        } else {
            Vec3::ZERO
        };
        // Movimiento 3D (sin gravedad, sin colisión).
        let step = DRAGON_SPEED * TICK_DT;
        let mut np = self.mobs[i].pos + move_dir * step;
        if np.y < DRAGON_MIN_Y {
            np.y = DRAGON_MIN_Y;
        }
        np.x = np.x.clamp(2.0, (crate::world::WORLD_SIZE_X - 2) as f32);
        np.z = np.z.clamp(2.0, (crate::world::WORLD_SIZE_Z - 2) as f32);
        np.y = np.y.min((crate::world::WORLD_HEIGHT - 5) as f32);
        self.mobs[i].pos = np;
        if move_dir.length_squared() > 1e-6 {
            // Convención del motor: frente = (sin yaw, 0, −cos yaw).
            self.mobs[i].yaw = move_dir.x.atan2(-move_dir.z);
        }
        // Destrucción de bloques de contacto.
        Self::dragon_destroy_blocks(np, world);
        // Ataque de contacto "flying" (daño + empuje grande).
        let dcenter = np + vec3(0.0, 1.5, 0.0);
        let ndist = (pcenter - dcenter).length();
        if ndist <= DRAGON_ATTACK_RANGE && self.mobs[i].attack_cooldown == 0 {
            let dmg = scaled_contact_damage(
                mob_stats(MobKind::EnderDragon, 2).contact_damage,
                0,
            );
            player.damage_from_mob(dmg);
            let kb = pcenter - dcenter;
            if kb.length_squared() > 1e-6 {
                let kb_dir = kb.normalize();
                player.vel += kb_dir * 12.0 + vec3(0.0, 8.0, 0.0);
            } else {
                player.vel += vec3(0.0, 8.0, 0.0);
            }
            self.mobs[i].attack_cooldown = 20;
        }
    }

    /// Curación del cristal (wiki End Crystal): "their primary purpose
    /// is to recharge the health of Enderdragons" / "periodically
    /// charged by nearby End Crystals" (wiki Ender Dragon). 1 HP por
    /// segundo por cristal a ≤ [`CRYSTAL_HEAL_RANGE`], SIN línea de
    /// visión ("The healing beam is not obstructed by entities or
    /// blocks"). Además gira (visual).
    fn tick_crystal(&mut self, i: usize) {
        self.mobs[i].yaw += 0.1;
        if self.mobs[i].yaw > std::f32::consts::TAU {
            self.mobs[i].yaw -= std::f32::consts::TAU;
        }
        if self.mobs[i].age % CRYSTAL_HEAL_TICKS == 0 {
            let ccenter = self.mobs[i].pos + vec3(0.0, 0.4, 0.0);
            for d in self.mobs.iter_mut() {
                if d.kind == MobKind::EnderDragon && d.health > 0 {
                    let dc = d.pos + vec3(0.0, 1.5, 0.0);
                    if (dc - ccenter).length() <= CRYSTAL_HEAL_RANGE {
                        d.health = (d.health + CRYSTAL_HEAL_AMOUNT).min(DRAGON_MAX_HEALTH);
                    }
                }
            }
        }
    }

    /// El dragón "will destroy any block it comes into contact with
    /// excepting Obsidian, End Stone and Ender Crystals" y "phase
    /// through obsidian" (wiki Ender Dragon). Su AABB 5×3×5 destruye
    /// (SIN drops) todo bloque rompiente salvo obsidiana/End
    /// Stone/bedrock. El Dragon Egg NO está en la lista de excluidos →
    /// lo destruye ("Enderdragons destroy Dragon Eggs when passing
    /// through them", wiki Dragon Egg).
    fn dragon_destroy_blocks(pos: Vec3, world: &mut World) {
        let hw = 2.5; // mitad de la anchura 5.
        let x0 = (pos.x - hw).floor() as i32;
        let x1 = (pos.x + hw).floor() as i32;
        let z0 = (pos.z - hw).floor() as i32;
        let z1 = (pos.z + hw).floor() as i32;
        let y0 = pos.y.floor() as i32;
        let y1 = (pos.y + 3.0).floor() as i32;
        for y in y0..=y1 {
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let id = world.get(x, y, z);
                    if id == blocks::AIR || !blocks::breakable(id) {
                        continue;
                    }
                    if id == blocks::OBSIDIAN || id == blocks::END_STONE || id == blocks::BEDROCK
                    {
                        continue;
                    }
                    world.set(x, y, z, blocks::AIR);
                }
            }
        }
    }

    /// Santuario de la muerte del dragón (wiki The End: "create a
    /// shrine of bedrock below it, on top of it there is an enderdragon
    /// egg. Below the egg are four torches and a 'pool' of what appears
    /// to be the End portal"; wiki Ender Dragon: "spawn a Dragon Egg on
    /// top of an End Portal made of Bedrock"). Sobre el primer sólido
    /// bajo el punto de muerte:
    /// - y+1: 5×5 — anillo exterior BEDROCK; interiores 3×3: 8
    ///   END_PORTAL ("pool") + centro BEDROCK (base del pedestal).
    /// - y+2: pedestal BEDROCK central + 4 TORCH en las celdas-media
    ///   del anillo ("below the egg are four torches").
    /// - y+3: DRAGON_EGG central ("on top of it").
    fn build_dragon_shrine(pos: Vec3, world: &mut World) {
        let px = pos.x.floor() as i32;
        let pz = pos.z.floor() as i32;
        // Primer sólido bajo el punto de muerte.
        let start_y = pos.y.floor() as i32;
        let mut gy = -1i32;
        for y in (0..=start_y).rev() {
            if blocks::is_solid(world.get(px, y, pz)) {
                gy = y;
                break;
            }
        }
        if gy < 0 {
            gy = crate::world::END_PLATFORM_Y; // fallback: plataforma.
        }
        let base = gy + 1;
        for dz in -2..=2i32 {
            for dx in -2..=2 {
                let x = px + dx;
                let z = pz + dz;
                let ring = dx.abs() == 2 || dz.abs() == 2;
                let center = dx == 0 && dz == 0;
                let block = if ring || center {
                    blocks::BEDROCK
                } else {
                    blocks::END_PORTAL
                };
                world.set(x, base, z, block);
            }
        }
        // Pedestal central (y+2) + Dragon Egg (y+3).
        world.set(px, base + 1, pz, blocks::BEDROCK);
        world.set(px, base + 2, pz, blocks::DRAGON_EGG);
        // 4 antorchas (y+2) sobre las celdas-media del anillo exterior.
        for &(dx, dz) in &[(0i32, -2i32), (2, 0), (0, 2), (-2, 0)] {
            world.set(px + dx, base + 1, pz + dz, blocks::TORCH);
        }
    }

    /// Explosión de un fireball de Ghast (Fase 13D; wiki Ghast):
    /// destruye bloques rompibles con potencia [`GHAST_BLOCK_BLAST`] —
    /// el Nether Brick es INMUNE (wiki Nether Fortress: "made out of
    /// materials that Ghast fireballs can't destroy") — y, si
    /// `splash`, daña al jugador con la curva [`explosion_damage`]
    /// (máx. 17 a bocadillo con [`GHAST_BLAST_POWER`] = 1, wiki Ghast
    /// infobox: "Maximum explosion damage: 17"). El impacto DIRECTO en
    /// el jugador pasa `splash = false` (el daño fijo de 20 ya lo
    /// aplicó el llamador).
    pub fn fireball_explode(
        &mut self,
        center: Vec3,
        world: &mut World,
        player: &mut Player,
        drops: &mut DropManager,
        splash: bool,
    ) {
        // (1) Destrucción de bloques (mismo esquema que
        // [`MobManager::explode_at`] con su propia potencia).
        let radius = (GHAST_BLOCK_BLAST * 4.0 / 3.0).ceil() as i32; // 2
        let cx = center.x.floor() as i32;
        let cy = center.y.floor() as i32;
        let cz = center.z.floor() as i32;
        for dx in -radius..=radius {
            for dy in -radius..=radius {
                for dz in -radius..=radius {
                    let (bx, by, bz) = (cx + dx, cy + dy, cz + dz);
                    let id = world.get(bx, by, bz);
                    if id == blocks::AIR || !blocks::breakable(id) {
                        continue;
                    }
                    // Wiki Nether Fortress: las fireballs de Ghast NO
                    // destruyen Nether Brick ("Nether Fortresses are
                    // fairly safe from Ghasts, because ... they are
                    // made out of materials that Ghast fireballs
                    // can't destroy").
                    if blocks::is_nether_brick(id) {
                        continue;
                    }
                    let block_center = vec3(bx as f32 + 0.5, by as f32 + 0.5, bz as f32 + 0.5);
                    let dist = (block_center - center).length();
                    let jitter = 0.7 + self.rng.f01() * 0.6;
                    let hardness = blocks::def(id).hardness;
                    let blast_resistance = hardness * 2.0;
                    let intensity = GHAST_BLOCK_BLAST * jitter
                        - 0.75 * dist
                        - (blast_resistance + 0.3) * 0.3;
                    if intensity > 0.0 {
                        world.set(bx, by, bz, blocks::AIR);
                        // Probabilidad de drop 1/potencia (misma
                        // convención que el creeper).
                        if self.rng.f01() < 1.0 / GHAST_BLOCK_BLAST {
                            drops.spawn(block_center, id as u16, 1);
                        }
                    }
                }
            }
        }
        // (2) Splash de daño + knockback al jugador (en creativo es
        // invulnerable: player.damage() ya lo ignora).
        if !splash {
            return;
        }
        let pcenter = player.pos + vec3(0.0, 0.9, 0.0);
        let to_p = pcenter - center;
        let dist = to_p.length();
        let damage = explosion_damage(dist, GHAST_BLAST_POWER);
        if damage > 0 {
            player.damage_from_explosion(damage);
            let impact = (1.0 - dist / (2.0 * GHAST_BLAST_POWER)).max(0.0);
            if dist > 1e-4 {
                let dir = to_p / dist;
                player.vel += dir * (impact * 6.0) + vec3(0.0, impact * 3.0, 0.0);
            } else {
                player.vel += vec3(0.0, impact * 4.0, 0.0);
            }
        }
    }

    /// ¿La columna (bx, bz) tiene suelo natural con 2 bloques de aire
    /// encima? (evita spawnar en copas de árboles; wiki Mob spawning).
    fn spawn_column_ok(world: &World, bx: i32, bz: i32, grass_only: bool) -> Option<i32> {
        use crate::world::{WORLD_SIZE_X, WORLD_SIZE_Z};
        if bx < 1 || bz < 1 || bx >= WORLD_SIZE_X as i32 - 1 || bz >= WORLD_SIZE_Z as i32 - 1 {
            return None;
        }
        let gy = world.height_at(bx as usize, bz as usize);
        if gy < 1 || gy + 2 >= crate::world::WORLD_HEIGHT as i32 {
            return None;
        }
        let floor_id = world.get(bx, gy, bz);
        let natural = matches!(
            floor_id,
            blocks::GRASS_BLOCK | blocks::DIRT | blocks::STONE | blocks::COBBLESTONE
                | blocks::SAND | blocks::GRAVEL
        );
        if !natural {
            return None; // copa de árbol u otro suelo no natural.
        }
        if grass_only && floor_id != blocks::GRASS_BLOCK {
            return None; // los pasivos aparecen sobre hierba (wiki).
        }
        if !blocks::is_air(world.get(bx, gy + 1, bz)) || !blocks::is_air(world.get(bx, gy + 2, bz))
        {
            return None;
        }
        Some(gy + 1) // y de los pies.
    }

    /// Spawn natural cada 30–40 ticks: intento en un anillo de 24–48
    /// bloques alrededor del jugador. Hostiles: luz final ≤ 7 (wiki Mob
    /// spawning); pasivos: sobre hierba. Tamaños de grupo de la wiki 2011
    /// (pig 3–4, oveja 2–8, vaca 4–8, gallina 2–6, zombie 2–6; el resto
    /// simplificados). Topes: 70 hostiles / 10 criaturas.
    fn try_natural_spawn(
        &mut self,
        world: &mut World,
        player: &Player,
        time: &TimeState,
        fx: &crate::weather::Fx,
    ) {
        // Fase 14B (wiki Enderman: "Endermen frequently spawn in the
        // End, which is currently believed to be their homeworld"): el
        // End tiene spawn propio de Endermen sobre la isla de End Stone
        // (14A lo dejó vacío a la espera de esta fase).
        if world.dim == crate::world::Dim::End {
            if player.difficulty.hostile_mobs() {
                self.try_end_spawn(world, player);
            }
            return;
        }
        // Fase 13D (wiki The Nether: "Normal World Mobs like Pigs and
        // Zombies will not spawn in the Nether"): en el Nether no hay
        // spawn de mobs del Overworld; el Nether tiene sus cuatro mobs
        // propios (wiki The Nether: "The Nether is home to four Mobs:
        // Ghasts, Magma Cubes, Blazes, and Zombie Pigmen") — ver
        // [`MobManager::try_nether_spawn`].
        if world.dim == crate::world::Dim::Nether {
            if player.difficulty.hostile_mobs() {
                self.try_nether_spawn(world, player, time);
            }
            return;
        }
        if self.spawn_timer > 0 {
            self.spawn_timer -= 1;
            return;
        }
        self.spawn_timer = self.rng.range(SPAWN_TRY_MIN, SPAWN_TRY_MAX) as u32;

        let room_hostile =
            player.difficulty.hostile_mobs() && self.count_hostile() < MAX_HOSTILES;
        let room_passive = self.count_passive() < MAX_CREATURES;
        if !room_hostile && !room_passive {
            return;
        }
        // 50/50 entre hostiles y pasivos si ambos tienen hueco.
        let want_hostile = if room_hostile && room_passive {
            self.rng.range(0, 2) == 0
        } else {
            room_hostile
        };

        // Punto del anillo 24–48 bloques.
        let ang = self.rng.f01() * std::f32::consts::TAU;
        let dist = SPAWN_MIN_DIST
            + self.rng.f01() * (SPAWN_MAX_DIST - SPAWN_MIN_DIST);
        let bx = (player.pos.x + ang.cos() * dist).floor() as i32;
        let bz = (player.pos.z + ang.sin() * dist).floor() as i32;

        // Fase 22A (wiki Squid_2011: «spawn=Any depth water, any
        // light level»): intento INDEPENDIENTE de calamar sobre el
        // MISMO punto del anillo. El escaneo de agua es
        // determinista (0 draws) y el grupo es n=1 fijo (la wiki no
        // da datos de grupos — relleno documentado): el flujo de rng
        // aguas abajo NO cambia salvo cuando el calamar aparece de
        // verdad (precedente de cuidado 16D slime).
        self.try_spawn_squid(world, bx, bz);

        if want_hostile {
            // Fase 16D (wiki Slime): pool PONDERADO — "slimes have
            // 90% less chances of being picked for spawning compared
            // to the other 4 hostile mobs" (comparación POR especie):
            // slime 1/51; cada especie del clon 10/51 (5×10+1=51).
            // Rng::range consume SIEMPRE un draw → el flujo aguas
            // abajo no cambia en la ruta no-slime.
            let pick = self.rng.range(0, SLIME_SPAWN_POOL);
            if pick == SLIME_SPAWN_POOL - 1 {
                // El slime IGNORA la luz ("any light level") y solo
                // necesita slime chunk + y ≤ 40: va ANTES de la
                // columna y la puerta ≤7.
                self.try_spawn_slime(world, bx, bz);
                return;
            }
            let Some(fy) = Self::spawn_column_ok(world, bx, bz, false) else {
                return;
            };
            let light = world
                .light_at(bx, fy, bz, time.internal_sky())
                // Fase 16F (wiki Rain: la precipitación baja la luz de
                // cielo): el gate ≤7 usa la luz EFECTIVA — con tormenta
                // los hostiles pueden aparecer en la superficie de día.
                .saturating_sub(fx.sky_penalty);
            if light > HOSTILE_SPAWN_LIGHT {
                return; // de día la superficie está clara: no aparecen.
            }
            // Fase 14B: el pool hostil tiene 5 especies — el Enderman
            // es "rare in comparison to other mobs" pero "can still be
            // seen regularly at night on the Overworld in groups of up
            // to five" (wiki Enderman). pick ∈ [0,50) → 10/51 cada una.
            let kind = match pick / 10 {
                0 => MobKind::Zombie,
                1 => MobKind::Skeleton,
                2 => MobKind::Creeper,
                3 => MobKind::Spider,
                _ => MobKind::Enderman,
            };
            // La araña necesita espacio 2x2x2 (wiki Spider).
            if kind == MobKind::Spider {
                for dx in 0..2 {
                    for dz in 0..2 {
                        if Self::spawn_column_ok(world, bx + dx, bz + dz, false).is_none() {
                            return;
                        }
                    }
                }
            }
            // El Enderman mide 2.9: necesita 3 celdas de aire sobre el
            // suelo (spawn_column_ok solo garantiza 2).
            if kind == MobKind::Enderman && !blocks::is_air(world.get(bx, fy + 2, bz)) {
                return;
            }
            let n = match kind {
                MobKind::Zombie => self.rng.range(2, 7),   // wiki: 2–6
                MobKind::Skeleton => self.rng.range(1, 4), // simplificado
                MobKind::Creeper => self.rng.range(1, 3),  // simplificado
                MobKind::Enderman => self.rng.range(1, 6), // wiki: "groups of up to five"
                _ => 1,
            };
            self.spawn_group(kind, bx, bz, n, world, false);
        } else {
            let Some(fy) = Self::spawn_column_ok(world, bx, bz, true) else {
                return;
            };
            let _ = fy;
            let kind = match self.rng.range(0, 4) {
                0 => MobKind::Pig,
                1 => MobKind::Sheep,
                2 => MobKind::Cow,
                _ => MobKind::Chicken,
            };
            let n = match kind {
                MobKind::Pig => self.rng.range(3, 5),   // wiki: 3–4
                MobKind::Sheep => self.rng.range(2, 9), // wiki: 2–8
                MobKind::Cow => self.rng.range(4, 9),   // wiki: 4–8
                _ => self.rng.range(2, 7),              // wiki: 2–6
            };
            self.spawn_group(kind, bx, bz, n, world, true);
        }
    }

    /// Spawn natural de un Slime (Fase 16D; wiki Slime): SÓLO en
    /// SLIME CHUNKS (~10%, fórmula Java exacta [`is_slime_chunk`]) y
    /// a y ≤ 40 ("spawn=Up to level 40 in specific chunks, any light
    /// level") — la luz se IGNORA (se salta la puerta ≤7 del ciclo
    /// hostil). El clon no tiene cuevas: el spawn efectivo es en
    /// superficie a cualquier hora del día (decisión documentada).
    /// Tamaño uniforme ("All slimes have an equal chance of
    /// spawning" / "Slimes have equal chances to spawn at any size");
    /// grupo n=1 (la wiki no da datos de grupos — relleno
    /// documentado). Espacio vertical por tamaño (Tiny/Small 2
    /// celdas — las garantiza spawn_column_ok; Big 3; Huge 5):
    /// desviación documentada del "suffocate and split" de vanilla
    /// (el clon no tiene ahogamiento).
    fn try_spawn_slime(&mut self, world: &World, bx: i32, bz: i32) {
        if self.count_hostile() >= MAX_HOSTILES {
            return;
        }
        // Slime chunk (x, z = coordenadas de CHUNK; el mundo es
        // 192×192 → chunks 0..11, sin coordenadas negativas).
        let cx = bx.div_euclid(16);
        let cz = bz.div_euclid(16);
        if !is_slime_chunk(world.seed() as i64, cx, cz) {
            return;
        }
        let Some(fy) = Self::spawn_column_ok(world, bx, bz, false) else {
            return;
        };
        // "Up to level 40" (y de los pies ≤ 40).
        if fy > SLIME_MAX_Y {
            return;
        }
        // "All slimes have an equal chance of spawning": tamaño
        // uniforme 0-3 (Tiny/Small/Big/Huge).
        let size = self.rng.range(0, 4) as u8;
        // Espacio vertical por tamaño (spawn_column_ok garantiza las
        // celdas fy y fy+1).
        let need: i32 = match size {
            2 => 3,
            3 => 5,
            _ => 2,
        };
        for dy in 2..need {
            if !blocks::is_air(world.get(bx, fy + dy, bz)) {
                return;
            }
        }
        let id =
            self.spawn_at(MobKind::Slime, vec3(bx as f32 + 0.5, fy as f32, bz as f32 + 0.5));
        if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
            m.size = size;
            m.health = slime_stats(size).health;
        }
    }

    /// Fase 22A (wiki Squid_2011): spawn natural de calamar —
    /// «spawn=Any depth water, any light level». Escaneo
    /// DETERMINISTA de la columna (bx, bz) desde la superficie
    /// (SEA_LEVEL) hacia el fondo: la primera celda de AGUA con agua
    /// encima (el calamar mide 1.3 → necesita dos celdas de agua).
    /// Grupo n=1 (la wiki no da datos de grupos — relleno
    /// documentado; la galería muestra pares pero el ciclo es 1 por
    /// intento). Tope propio [`SQUID_CAP`] (relleno; NO cuenta para
    /// MAX_CREATURES). Sin consumo de luz (cualquier nivel).
    fn try_spawn_squid(&mut self, world: &World, bx: i32, bz: i32) {
        if self.count_kind(MobKind::Squid) >= SQUID_CAP {
            return;
        }
        use crate::world::{SEA_LEVEL, WORLD_SIZE_X, WORLD_SIZE_Z};
        if bx < 1 || bz < 1 || bx >= WORLD_SIZE_X as i32 - 1 || bz >= WORLD_SIZE_Z as i32 - 1 {
            return;
        }
        for y in (1..=SEA_LEVEL).rev() {
            if !blocks::is_water(world.get(bx, y, bz)) {
                continue;
            }
            if !blocks::is_water(world.get(bx, y + 1, bz)) {
                continue;
            }
            self.spawn_at(
                MobKind::Squid,
                vec3(bx as f32 + 0.5, y as f32, bz as f32 + 0.5),
            );
            return;
        }
    }

    /// Suelta hasta `n` mobs de `kind` alrededor de la columna (bx, bz)
    /// (las ovejas en un área 2x2; el resto en radio 1), respetando el
    /// tope de criaturas/hostiles.
    fn spawn_group(
        &mut self,
        kind: MobKind,
        bx: i32,
        bz: i32,
        n: i32,
        world: &World,
        grass_only: bool,
    ) {
        let cap = if kind.is_hostile() {
            MAX_HOSTILES.saturating_sub(self.count_hostile())
        } else {
            MAX_CREATURES.saturating_sub(self.count_passive())
        };
        for k in 0..n.min(cap as i32) {
            let (ox, oz) = if kind == MobKind::Sheep {
                // Ovejas: área 2x2 (wiki Sheep spawning).
                (if k % 2 != 0 { 1 } else { 0 }, if k < 2 { 0 } else { 1 })
            } else if k == 0 {
                (0, 0)
            } else {
                (self.rng.range(-1, 2), self.rng.range(-1, 2))
            };
            let (x, z) = (bx + ox, bz + oz);
            if let Some(fy) = Self::spawn_column_ok(world, x, z, grass_only) {
                // Fase 14B: el Enderman (2.9 de alto) exige la tercera
                // celda de aire.
                if kind == MobKind::Enderman && !blocks::is_air(world.get(x, fy + 2, z)) {
                    continue;
                }
                let id = self.spawn_at(kind, vec3(x as f32 + 0.5, fy as f32, z as f32 + 0.5));
                // Fase 22B (wiki Sheep_2011 galería de spawn): color
                // de lana NATURAL POR OVEJA (tirada ponderada
                // 0-9999; la roll se consume sólo cuando la oveja
                // REALMENTE spawna — stream rng estable).
                if kind == MobKind::Sheep {
                    self.roll_sheep_color(id);
                }
            }
        }
    }

    /// Spawn natural del END (Fase 14B; wiki Enderman: "Endermen
    /// frequently spawn in the End, which is currently believed to be
    /// their homeworld"). La isla de End Stone tiene radio 22 alrededor
    /// de (96, 96): se elige un punto aleatorio a radio ≤ 18, la columna
    /// debe ser END_STONE con 3 celdas de aire (altura 2.9) y sueltan
    /// grupos de 1–4. El intervalo de intento (15–25 ticks) es más
    /// rápido que el del Overworld (30–41) para reflejar el "frequently"
    /// de la wiki (aproximación documentada). La luz del End es la
    /// constante tenue [`crate::END_AMBIENT_SKY`] ≤ 7, así que no hay
    /// comprobación de luz.
    fn try_end_spawn(&mut self, world: &mut World, _player: &Player) {
        use crate::world::{WORLD_HEIGHT, WORLD_SIZE_X, WORLD_SIZE_Z};
        if self.count_hostile() >= MAX_HOSTILES {
            return;
        }
        if self.spawn_timer > 0 {
            self.spawn_timer -= 1;
            return;
        }
        self.spawn_timer = self.rng.range(15, 26) as u32;
        let ang = self.rng.f01() * std::f32::consts::TAU;
        let dist = self.rng.f01() * 18.0;
        let bx = (96.0 + ang.cos() * dist).floor() as i32;
        let bz = (96.0 + ang.sin() * dist).floor() as i32;
        if bx < 1 || bz < 1 || bx >= WORLD_SIZE_X as i32 - 1 || bz >= WORLD_SIZE_Z as i32 - 1 {
            return;
        }
        let gy = world.height_at(bx as usize, bz as usize);
        if gy < 1 || gy + 3 >= WORLD_HEIGHT as i32 {
            return;
        }
        // Solo la superficie de la isla (End Stone); el resto es vacío.
        if world.get(bx, gy, bz) != blocks::END_STONE {
            return;
        }
        for dy in 1..=3 {
            if !blocks::is_air(world.get(bx, gy + dy, bz)) {
                return;
            }
        }
        // Grupo 1–4 limitado al hueco de hostiles restante (mismo
        // criterio que spawn_group: el tope nunca se excede).
        let cap = MAX_HOSTILES.saturating_sub(self.count_hostile()) as i32;
        let n = self.rng.range(1, 5).min(cap);
        if n <= 0 {
            return;
        }
        for k in 0..n {
            let (ox, oz) = if k == 0 {
                (0, 0)
            } else {
                (self.rng.range(-1, 2), self.rng.range(-1, 2))
            };
            let (x, z) = (bx + ox, bz + oz);
            let gyy = world.height_at(x as usize, z as usize);
            if gyy < 1 || gyy + 3 >= WORLD_HEIGHT as i32 {
                continue;
            }
            if world.get(x, gyy, z) != blocks::END_STONE {
                continue;
            }
            let mut ok = true;
            for dy in 1..=3 {
                if !blocks::is_air(world.get(x, gyy + dy, z)) {
                    ok = false;
                    break;
                }
            }
            if ok {
                self.spawn_at(MobKind::Enderman, vec3(x as f32 + 0.5, (gyy + 1) as f32, z as f32 + 0.5));
            }
        }
    }

    /// Spawn natural del Nether (Fase 13D; wiki The Nether: "The
    /// Nether is home to four Mobs"). Mismo anillo 24–48 que el
    /// Overworld, con las condiciones de cada wiki:
    /// - Ghast: CUALQUIER nivel de luz ("spawn=The Nether, any light
    ///   level", wiki Ghast) y bolsa de aire 5×5×5 ("5*5*5 space is
    ///   required to spawn").
    /// - Blaze: SOLO fortalezas ("can only spawn in Nether
    ///   fortresses", wiki Blaze) con luz ≤12 ("light level of 12 or
    ///   less") sobre suelo de Nether Brick.
    /// - Zombie Pigman: cualquier luz ("Any light level in the Nether",
    ///   wiki Zombified Piglin) en el suelo, en MANADA de 4–10 ("roam
    ///   the Nether in packs of 4-10").
    /// - Magma Cube: cualquier luz, en el suelo.
    /// Los cuatro cuentan como hostiles para el tope de 70.
    fn try_nether_spawn(&mut self, world: &mut World, player: &Player, time: &TimeState) {
        use crate::world::{NETHER_LAVA_LEVEL, WORLD_HEIGHT, WORLD_SIZE_X, WORLD_SIZE_Z};
        if self.count_hostile() >= MAX_HOSTILES {
            return;
        }
        if self.spawn_timer > 0 {
            self.spawn_timer -= 1;
            return;
        }
        self.spawn_timer = self.rng.range(SPAWN_TRY_MIN, SPAWN_TRY_MAX) as u32;

        // Punto del anillo 24–48 bloques (misma convención que el
        // Overworld).
        let ang = self.rng.f01() * std::f32::consts::TAU;
        let dist = SPAWN_MIN_DIST
            + self.rng.f01() * (SPAWN_MAX_DIST - SPAWN_MIN_DIST);
        let bx = (player.pos.x + ang.cos() * dist).floor() as i32;
        let bz = (player.pos.z + ang.sin() * dist).floor() as i32;
        if bx < 3
            || bz < 3
            || bx >= WORLD_SIZE_X as i32 - 3
            || bz >= WORLD_SIZE_Z as i32 - 3
        {
            return;
        }

        // Elección de kind: ghast 25%, magma 30%, pigman 30%, blaze
        // 15% (pesos calibrados — la wiki 2011 no da probabilidades;
        // simplificación documentada). El blaze solo aparece si la
        // columna cae dentro de una fortaleza.
        let kind = match self.rng.range(0, 100) {
            0..=24 => MobKind::Ghast,
            25..=54 => MobKind::MagmaCube,
            55..=84 => MobKind::ZombiePigman,
            _ => MobKind::Blaze,
        };

        match kind {
            MobKind::Ghast => {
                // Bolsa de aire 5×5×5 a cualquier altura sobre el lava.
                let y_lo = NETHER_LAVA_LEVEL + 3;
                let y_hi = WORLD_HEIGHT as i32 - 8;
                for _ in 0..8 {
                    let y = self.rng.range(y_lo, y_hi);
                    if Self::ghast_space_ok(world, bx, y, bz) {
                        self.spawn_at(
                            MobKind::Ghast,
                            vec3(bx as f32 + 0.5, y as f32, bz as f32 + 0.5),
                        );
                        return;
                    }
                }
            }
            MobKind::Blaze => {
                let y_lo = NETHER_LAVA_LEVEL + 3;
                let y_hi = WORLD_HEIGHT as i32 - 4;
                for _ in 0..8 {
                    let y = self.rng.range(y_lo, y_hi);
                    if world.get(bx, y - 1, bz) != blocks::NETHER_BRICK {
                        continue;
                    }
                    if world.get(bx, y, bz) != blocks::AIR
                        || world.get(bx, y + 1, bz) != blocks::AIR
                    {
                        continue;
                    }
                    if !world.in_fortress(bx, y, bz) {
                        continue; // fuera de fortaleza: no aparece.
                    }
                    let light = world.light_at(bx, y, bz, time.internal_sky());
                    if light > 12 {
                        continue; // wiki Blaze: "light level of 12 or less".
                    }
                    self.spawn_at(
                        MobKind::Blaze,
                        vec3(bx as f32 + 0.5, y as f32, bz as f32 + 0.5),
                    );
                    return;
                }
            }
            MobKind::ZombiePigman => {
                // Manada de 4–10 (wiki Zombified Piglin) en radio 2.
                let Some(fy) = Self::nether_floor_ok(world, bx, bz) else {
                    return;
                };
                let _ = fy;
                let n = self.rng.range(PIGMAN_GROUP_MIN, PIGMAN_GROUP_MAX + 1);
                for _ in 0..n {
                    let ox = self.rng.range(-2, 3);
                    let oz = self.rng.range(-2, 3);
                    if let Some(f) = Self::nether_floor_ok(world, bx + ox, bz + oz) {
                        self.spawn_at(
                            MobKind::ZombiePigman,
                            vec3((bx + ox) as f32 + 0.5, f as f32, (bz + oz) as f32 + 0.5),
                        );
                    }
                }
            }
            MobKind::MagmaCube => {
                if let Some(fy) = Self::nether_floor_ok(world, bx, bz) {
                    self.spawn_at(
                        MobKind::MagmaCube,
                        vec3(bx as f32 + 0.5, fy as f32, bz as f32 + 0.5),
                    );
                }
            }
            _ => {}
        }
    }

    /// ¿Cabe un Ghast (caja 4×4×4) en la bolsa 5×5×5? (wiki Ghast:
    /// "5*5*5 space is required to spawn"). Los bloques NO sólidos
    /// (fire, plantas, fluidos) no estorban.
    fn ghast_space_ok(world: &World, bx: i32, by: i32, bz: i32) -> bool {
        for dy in 0..5 {
            for dx in -2..=2 {
                for dz in -2..=2 {
                    let id = world.get(bx + dx, by + dy, bz + dz);
                    if blocks::def(id).solid {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Suelo del Nether para mobs terrestres (pigman/magma): primera
    /// celda de netherrack/arena de almas/grava con 2 de aire encima,
    /// buscando de arriba abajo (el Nether es cuevas, wiki The Nether:
    /// "basically a huge cave"). Devuelve la y de los PIES.
    fn nether_floor_ok(world: &World, bx: i32, bz: i32) -> Option<i32> {
        use crate::world::{NETHER_LAVA_LEVEL, WORLD_HEIGHT};
        for y in (NETHER_LAVA_LEVEL + 2)..(WORLD_HEIGHT as i32 - 3) {
            let floor = world.get(bx, y, bz);
            if !matches!(
                floor,
                blocks::NETHERRACK | blocks::SOUL_SAND | blocks::GRAVEL
            ) {
                continue;
            }
            if world.get(bx, y + 1, bz) == blocks::AIR
                && world.get(bx, y + 2, bz) == blocks::AIR
            {
                return Some(y + 1);
            }
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::WORLD_SEED;

    /// Mundo de prueba: el mismo del juego con el área de spawn limpiada
    /// (suelo plano en (96, 96), como hace Boot::new).
    fn test_world() -> World {
        let mut w = World::new(WORLD_SEED);
        w.clear_spawn_area(96, 96);
        w
    }

    /// Jugador de prueba de pie en el spawn (pies en y = altura + 1).
    fn test_player(world: &World) -> Player {
        let gy = world.height_at(96, 96);
        Player::new(vec3(96.5, gy as f32 + 1.0, 96.5))
    }

    fn noon() -> TimeState {
        let mut t = TimeState::new();
        t.set_tick(6000); // cénit solar (wiki Daytime).
        t
    }

    fn night() -> TimeState {
        let mut t = TimeState::new();
        t.set_tick(18000); // medianoche: luz interna 4 (wiki Light).
        t
    }

    #[test]
    fn rng_splitmix64_determinista() {
        // Dos instancias con la misma semilla dan la misma secuencia.
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..100 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        // range y f01 dentro de sus límites.
        let mut c = Rng::new(42);
        for _ in 0..100 {
            let r = c.range(-5, 5);
            assert!((-5..5).contains(&r), "fuera de rango: {}", r);
            let f = c.f01();
            assert!((0.0..1.0).contains(&f), "fuera de [0,1): {}", f);
        }
    }

    #[test]
    fn kind_stats_fieles_a_la_wiki_2011() {
        // HP y velocidades (valor wiki × 20) verificados en la investigación.
        let pig = MobKind::Pig.stats();
        assert_eq!(pig.health, 10);
        assert!((pig.speed - 5.0).abs() < 1e-6);
        let sheep = MobKind::Sheep.stats();
        assert_eq!(sheep.health, 8);
        assert!((sheep.speed - 4.6).abs() < 1e-6);
        let cow = MobKind::Cow.stats();
        assert_eq!(cow.health, 10);
        assert!((cow.speed - 4.0).abs() < 1e-6);
        let chick = MobKind::Chicken.stats();
        assert_eq!(chick.health, 4);
        let zom = MobKind::Zombie.stats();
        assert_eq!(zom.health, 20);
        assert_eq!(zom.contact_damage, 5, "daño Normal del zombie");
        assert!(zom.burns_in_daylight, "no-muerto arde al sol");
        let skel = MobKind::Skeleton.stats();
        assert_eq!(skel.health, 20);
        assert_eq!(skel.contact_damage, 0, "el esqueleto dispara, no contacta");
        assert!(skel.burns_in_daylight);
        let creeper = MobKind::Creeper.stats();
        assert_eq!(creeper.health, 20);
        assert!(!creeper.burns_in_daylight, "el creeper NO arde (wiki)");
        let spider = MobKind::Spider.stats();
        assert_eq!(spider.health, 16);
        assert!((spider.speed - 6.0).abs() < 1e-6);
        assert_eq!(spider.contact_damage, 2, "daño Normal de la araña");
        assert!(!spider.burns_in_daylight);
        // Fase 13D (wiki Ghast / Blaze / Zombified Piglin / Magma
        // Cube): HP, daño de contacto e inmunidad al fuego.
        let ghast = MobKind::Ghast.stats();
        assert_eq!(ghast.health, 10, "Ghast: 10 HP (wiki Ghast)");
        assert_eq!(ghast.contact_damage, 0, "el ghast dispara, no contacta");
        let blaze = MobKind::Blaze.stats();
        assert_eq!(blaze.health, 20, "Blaze: 20 HP (wiki Blaze)");
        assert_eq!(blaze.contact_damage, 3, "daño Normal del blaze");
        let pigman = MobKind::ZombiePigman.stats();
        assert_eq!(pigman.health, 22, "Zombie Pigman: 22 HP (wiki)");
        assert_eq!(pigman.contact_damage, 5, "daño Normal del pigman");
        // Magma Cubes por tamaño (wiki Magma Cube: Big 20/6, Small
        // 6/4, Tiny 2/2).
        assert_eq!(magma_stats(2).health, 20);
        assert_eq!(magma_stats(2).contact_damage, 6);
        assert_eq!(magma_stats(1).health, 6);
        assert_eq!(magma_stats(1).contact_damage, 4);
        assert_eq!(magma_stats(0).health, 2);
        assert_eq!(magma_stats(0).contact_damage, 2);
        assert_eq!(
            mob_stats(MobKind::MagmaCube, 1).health,
            6,
            "mob_stats enruta al tamaño"
        );
        // Los 4 del Nether: hostiles (tope de spawn) e INMUNES al
        // fuego ("immune to fire and lava", wiki Ghast; el parpadeo
        // del pigman es cosmético, wiki Zombified Piglin).
        for k in [
            MobKind::Ghast,
            MobKind::Blaze,
            MobKind::ZombiePigman,
            MobKind::MagmaCube,
        ] {
            assert!(k.is_hostile(), "{}", k.name());
            assert!(k.is_nether_mob(), "{}", k.name());
            assert!(!k.stats().burns_in_daylight, "{}", k.name());
        }
        // Hostiles vs pasivos.
        for k in [
            MobKind::Zombie,
            MobKind::Skeleton,
            MobKind::Creeper,
            MobKind::Spider,
        ] {
            assert!(k.is_hostile(), "{}", k.name());
        }
        for k in [
            MobKind::Pig,
            MobKind::Sheep,
            MobKind::Cow,
            MobKind::Chicken,
        ] {
            assert!(k.is_passive(), "{}", k.name());
        }
        // Tokens.
        assert_eq!(MobKind::from_token("pig"), Some(MobKind::Pig));
        assert_eq!(MobKind::from_token("ZOMBIE"), Some(MobKind::Zombie));
        assert_eq!(MobKind::from_token("creeper"), Some(MobKind::Creeper));
        assert_eq!(MobKind::from_token("spider_eye"), None);
        assert_eq!(MobKind::from_token("mystery"), None);
        // Fase 13D: tokens de los mobs del Nether.
        assert_eq!(MobKind::from_token("ghast"), Some(MobKind::Ghast));
        assert_eq!(MobKind::from_token("blaze"), Some(MobKind::Blaze));
        assert_eq!(
            MobKind::from_token("zombie pigman"),
            Some(MobKind::ZombiePigman)
        );
        assert_eq!(MobKind::from_token("magma cube"), Some(MobKind::MagmaCube));
        // Fase 14B: token del Enderman.
        assert_eq!(MobKind::from_token("enderman"), Some(MobKind::Enderman));
        assert_eq!(MobKind::Enderman.name(), "Enderman");
        // Fase 14C: + Ender Dragon y End Crystal. (16D: + Slime = 16;
        // 22A: + Squid = 17.)
        assert_eq!(MobKind::ALL.len(), 17);
        // Wiki Enderman (rev 18-nov-2011): "before 1.9pre3: 20 HP" —
        // en 1.0 SON 20; daño Normal 5; hitbox 0.6×2.9; arde con sol
        // ("they burned in sunlight before 1.9"); cuenta como hostil
        // para el tope de spawn pero es NEUTRAL hasta que lo miras
        // (provoked).
        let em = MobKind::Enderman.stats();
        assert_eq!(em.health, 20, "Enderman 1.0: 20 HP (wiki)");
        assert_eq!(em.contact_damage, 5, "daño Normal del Enderman");
        assert!((em.width - 0.6).abs() < 1e-6);
        assert!((em.height - 2.9).abs() < 1e-6, "hitbox 0.6×0.6×2.9");
        assert!(em.burns_in_daylight, "en 1.0 SÍ arde con sol");
        assert!(MobKind::Enderman.is_hostile());
        assert!(!MobKind::Enderman.is_nether_mob());
    }

    #[test]
    fn explosion_damage_curva_2011() {
        // Máximo Normal a bocadillo con power 3: 49 (wiki Explosion 2011).
        assert_eq!(explosion_damage(0.0, CREEPER_POWER), 49);
        // Rango 2·power = 6: fuera es 0.
        assert_eq!(explosion_damage(6.0, CREEPER_POWER), 0);
        assert_eq!(explosion_damage(6.5, CREEPER_POWER), 0);
        // A dist 3: impact 0.5 -> round(24·0.75 + 1) = 19.
        assert_eq!(explosion_damage(3.0, CREEPER_POWER), 19);
        // Caída monótona y mínimo 1 dentro del rango.
        let mut prev = i32::MAX;
        for d in &[0.5f32, 1.0, 2.0, 3.0, 4.0, 5.0, 5.9] {
            let dmg = explosion_damage(*d, CREEPER_POWER);
            assert!(dmg >= 1, "daño mínimo 1 dentro del rango (d={})", d);
            assert!(dmg < prev, "debe decaer con la distancia (d={})", d);
            prev = dmg;
        }
    }

    #[test]
    fn ray_aabb_aciertos_y_fallos() {
        let min = vec3(2.0, -1.0, -1.0);
        let max = vec3(3.0, 1.0, 1.0);
        // Rayo en +X hacia la caja: impacto en t=2.
        assert!((ray_aabb(vec3(0.0, 0.0, 0.0), vec3(1.0, 0.0, 0.0), min, max).unwrap() - 2.0).abs() < 1e-4);
        // Paralelo y fuera: none.
        assert!(ray_aabb(vec3(0.0, 0.0, 0.0), vec3(0.0, 1.0, 0.0), min, max).is_none());
        // Detrás del origen: none.
        assert!(ray_aabb(vec3(0.0, 0.0, 0.0), vec3(-1.0, 0.0, 0.0), min, max).is_none());
        // Origen dentro de la caja: t=0.
        assert_eq!(ray_aabb(vec3(2.5, 0.0, 0.0), vec3(1.0, 0.0, 0.0), min, max), Some(0.0));
    }

    #[test]
    fn line_of_sight_bloqueada_por_muro() {
        let mut w = test_world();
        let gy = w.height_at(100, 100);
        // Muro de piedra en la columna (100, 100).
        for dy in 1..=3 {
            w.set(100, gy + dy, 100, blocks::STONE);
        }
        let a = vec3(98.5, gy as f32 + 2.0, 100.5);
        let b = vec3(102.5, gy as f32 + 2.0, 100.5);
        assert!(!line_of_sight(&w, a, b), "el muro bloquea la visión");
        // Por encima del muro: visión limpia.
        let a2 = vec3(98.5, gy as f32 + 5.0, 100.5);
        let b2 = vec3(102.5, gy as f32 + 5.0, 100.5);
        assert!(line_of_sight(&w, a2, b2));
    }

    #[test]
    fn fisica_caer_y_aterrar_sin_daño() {
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(7);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96);
        // Cerdo 2 bloques sobre el suelo: caída segura (< 3, wiki Falling).
        let id = mgr.spawn_at(MobKind::Pig, vec3(94.5, gy as f32 + 3.0, 96.5));
        for _ in 0..60 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        let m = mgr.get(id).expect("el cerdo sigue vivo");
        assert!(m.on_ground, "el cerdo aterriza");
        assert_eq!(m.vel.y, 0.0);
        assert_eq!(m.health, 10, "caída de 2 bloques no hace daño");
    }

    #[test]
    fn esquilado_dando_lana_y_rebrote() {
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(11);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96);
        let id = mgr.spawn_at(MobKind::Sheep, vec3(94.5, gy as f32 + 1.0, 96.5));
        // Esquilar: 2–4 de lana (wiki Shears época 1.0) como drops.
        let n = mgr.shear(id, &mut drops).expect("oveja esquilable");
        assert!((2..=4).contains(&n), "lana 2–4: {}", n);
        assert_eq!(drops.len(), 1);
        assert_eq!(drops.drops[0].item, blocks::WOOL as u16);
        assert_eq!(drops.drops[0].count, n);
        // Ya no se puede esquilar hasta que rebrote.
        assert!(mgr.shear(id, &mut drops).is_none());
        assert!(mgr.get(id).unwrap().sheared);
        // Rebrote: con el temporizador a 0, la lana vuelve.
        let i = mgr.find(id).unwrap();
        mgr.mobs[i].wool_timer = 1;
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert!(!mgr.get(id).unwrap().sheared, "la lana rebrota");
    }

    #[test]
    fn alimentacion_y_cria_con_bebe() {
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(13);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96);
        let y = gy as f32 + 1.0;
        // Dos cerdos a 0.7 bloques (dentro del encuentro ≤1.2).
        let a = mgr.spawn_at(MobKind::Pig, vec3(94.5, y, 96.5));
        let b = mgr.spawn_at(MobKind::Pig, vec3(95.2, y, 96.5));
        // Sin trigo (feed) no hay amor... feed() no comprueba el ítem (lo
        // hace el llamador); comprobamos que SÍ entra en amor.
        assert!(mgr.feed(a) && mgr.feed(b));
        assert_eq!(mgr.get(a).unwrap().love, LOVE_TICKS);
        // Un tick: se encuentran y nace el bebé.
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert_eq!(mgr.count_kind(MobKind::Pig), 3, "nace un bebé cerdo");
        let baby = mgr
            .mobs
            .iter()
            .find(|m| m.baby)
            .expect("hay un bebé");
        assert_eq!(baby.kind, MobKind::Pig);
        // Los padres: amor a 0 y 5 min de enfriamiento (wiki Breeding).
        assert_eq!(mgr.get(a).unwrap().love, 0);
        assert_eq!(mgr.get(a).unwrap().breed_cooldown, BREED_COOLDOWN);
        assert_eq!(mgr.get(b).unwrap().breed_cooldown, BREED_COOLDOWN);
        // El bebé NO puede criarse (wiki Breeding).
        assert!(!mgr.feed(baby.id));
    }

    #[test]
    fn golpe_enfriamiento_y_drops_de_muerte() {
        let w = test_world();
        let mut mgr = MobManager::new(17);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96);
        let y = gy as f32 + 1.0;
        // Zombie: 20 HP; dos golpes de prueba de 10 HP (enfriamiento).
        let z = mgr.spawn_at(MobKind::Zombie, vec3(94.5, y, 98.5));
        assert!(!mgr.hit_mob(z, 10, Vec3::ZERO, &mut drops, 0));
        assert_eq!(mgr.get(z).unwrap().health, 10);
        // Dentro del enfriamiento de 10 ticks el 2º golpe no hace nada.
        assert!(!mgr.hit_mob(z, 10, Vec3::ZERO, &mut drops, 0));
        assert_eq!(mgr.get(z).unwrap().health, 10, "invulnerabilidad 10 ticks");
        // Tras el enfriamiento, el 2º golpe mata.
        let iz = mgr.find(z).unwrap();
        mgr.mobs[iz].hurt_cooldown = 0;
        assert!(mgr.hit_mob(z, 10, Vec3::ZERO, &mut drops, 0));
        assert!(mgr.get(z).is_none(), "el zombie muere");
        // La carne podrida sale 0–2: como máximo 1 entidad de drop.
        assert!(drops.len() <= 1);
        // Oveja MUERTA sin esquiluar suelta 1 lana garantizada.
        drops.clear();
        let s = mgr.spawn_at(MobKind::Sheep, vec3(94.5, y, 96.5));
        mgr.kill(s, &mut drops);
        assert_eq!(drops.len(), 1);
        assert_eq!(drops.drops[0].item, blocks::WOOL as u16);
        // Araña (Fase 15B; wiki Spider): muerta por el jugador suelta
        // hilos (0-2) + Spider Eye (0-1); `kill()` cuenta como muerte
        // por el jugador (soporte de test de IA, documentado). El ojo
        // es 0-1 aleatorio: se matan arañas hasta que cae (flujo RNG
        // fijo → determinista). Pre-16D el guard usaba UNA sola mata
        // porque el flujo RNG incluía los MAGMA FANTASMA del bug de
        // división sin gate de especie (split_magma incondicional con
        // size=2 de spawn_at) — corregido en 16D con split_on_death.
        drops.clear();
        let mut has_eye = false;
        for _ in 0..20 {
            let sp = mgr.spawn_at(MobKind::Spider, vec3(94.5, y, 94.5));
            mgr.kill(sp, &mut drops);
        }
        for d in &drops.drops {
            assert!(
                d.item == items::STRING || d.item == items::SPIDER_EYE,
                "la araña solo suelta hilos y Spider Eye"
            );
            if d.item == items::SPIDER_EYE {
                has_eye = true;
            }
        }
        assert!(has_eye, "muerta por el jugador: suelta el Spider Eye");
    }

    #[test]
    fn spider_eye_solo_si_muere_por_el_jugador() {
        // Wiki Spider 2011: "Spider Eyes are only dropped when directly
        // killed by a player" (añadido en 1.9pre2, ANTERIOR a 1.0).
        // Muerte por el entorno (by_player = false): NUNCA ojo.
        let mut drops = DropManager::new();
        for seed in 0..40u64 {
            drops.clear();
            let mut rng = Rng::new(seed);
            MobManager::drop_loot(
                MobKind::Spider,
                0, // size: irrelevante para la araña (Fase 16D).
                false,
                0, // color: irrelevante (no es oveja — Fase 22B).
                vec3(96.5, 24.0, 96.5),
                &mut rng,
                &mut drops,
                0,
                false,
                false, // muerte por el entorno
                false, // golpe no fue flecha de esqueleto (17B).
            );
            for d in &drops.drops {
                assert_eq!(
                    d.item,
                    items::STRING,
                    "muerte por el entorno (semilla {seed}): solo hilos"
                );
            }
        }
        // Muerte por el jugador: el ojo (0-1) sale en alguna semilla —
        // con 40 semillas la probabilidad de no verlo es ~10^-12.
        let mut saw_eye = false;
        for seed in 0..40u64 {
            drops.clear();
            let mut rng = Rng::new(seed);
            MobManager::drop_loot(
                MobKind::Spider,
                0, // size: irrelevante para la araña (Fase 16D).
                false,
                0, // color: irrelevante (no es oveja — Fase 22B).
                vec3(96.5, 24.0, 96.5),
                &mut rng,
                &mut drops,
                0,
                false,
                true, // muerte por el jugador
                false, // golpe no fue flecha de esqueleto (17B).
            );
            if drops.drops.iter().any(|d| d.item == items::SPIDER_EYE) {
                saw_eye = true;
                break;
            }
        }
        assert!(saw_eye, "muerte por el jugador: aparece el Spider Eye");
    }

    #[test]
    fn creeper_mecha_y_explosion() {
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(19);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96);
        let y = gy as f32 + 1.0;
        // Creeper a 1.5 bloques del jugador (≤ trigger 2.0).
        let c = mgr.spawn_at(MobKind::Creeper, vec3(p.pos.x + 1.5, y, p.pos.z));
        // La mecha se enciende el tick 1 (30 ticks) y explota en el 32.
        for _ in 0..20 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
            assert!(mgr.get(c).unwrap().fuse.is_some(), "mecha encendida");
        }
        for _ in 0..15 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
            if mgr.get(c).is_none() {
                break;
            }
        }
        assert!(mgr.get(c).is_none(), "el creeper explotó (desaparece)");
        // Daño ~33 a 1.5 bloques (curve 2011): el jugador de 20 HP muere.
        assert!(p.dead || p.health < 20, "daño de explosión: hp={}", p.health);
        // El bloque del suelo bajo el creeper fue destruido.
        let cx = (p.pos.x + 1.5) as i32;
        assert_eq!(
            w.get(cx, gy, p.pos.z as i32),
            blocks::AIR,
            "suelo destruido por la explosión"
        );
    }
    #[test]
    fn no_muertos_arden_al_sol_y_se_apagan_de_noche() {
        // MEDIODÍA (tick 6000): sol en el cénit + cielo abierto -> fuego.
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(23);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96);
        let z = mgr.spawn_at(
            MobKind::Zombie,
            vec3(91.5, gy as f32 + 1.0, 96.5),
        );
        for _ in 0..25 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        let m = mgr.get(z).unwrap();
        assert!(m.burning, "el zombie arde al mediodía (wiki Zombie 2011)");
        // 1 HP/s: tras 25 ticks encendió en el 1 y dañó en el 21.
        assert_eq!(m.health, 19, "1 HP por segundo de fuego");
        // MEDIANOCHE con el MISMO zombie que ardía al sol: la llama
        // solar (burn_life = u32::MAX) se apaga al perder la exposición.
        let t2 = night();
        for _ in 0..3 {
            mgr.tick(&mut w, &mut p, &t2, &mut drops, &crate::weather::Fx::default());
        }
        let m = mgr.get(z).unwrap();
        assert!(!m.burning, "de noche el zombie deja de arder (wiki Light)");
        // Un zombie NUEVO de noche tampoco enciende (sin sol).
        let mut w2 = test_world();
        let mut p2 = test_player(&w2);
        let mut mgr2 = MobManager::new(23);
        let z2 = mgr2.spawn_at(MobKind::Zombie, vec3(91.5, gy as f32 + 1.0, 96.5));
        for _ in 0..40 {
            mgr2.tick(&mut w2, &mut p2, &t2, &mut drops, &crate::weather::Fx::default());
        }
        let m2 = mgr2.get(z2).unwrap();
        assert!(!m2.burning, "de noche no arde");
        assert_eq!(m2.health, 20);
    }

    #[test]
    fn esqueleto_dispara_flechas() {
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(29);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96);
        // Esqueleto a 6 bloques: deja de perseguir (≤8) y dispara.
        let s = mgr.spawn_at(MobKind::Skeleton, vec3(p.pos.x + 6.0, gy as f32 + 1.0, p.pos.z));
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert_eq!(mgr.arrows().len(), 1, "el esqueleto disparó");
        let ax0 = mgr.arrows()[0].pos.x;
        assert!(ax0 < p.pos.x + 6.0, "la flecha viaja hacia el jugador");
        // Enfriamiento de 30 ticks: un solo disparo por ventana.
        for _ in 0..10 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        assert_eq!(mgr.get(s).unwrap().shoot_cooldown > 0, true);
    }

    #[test]
    fn bebes_crecen_y_gallinas_ponen_huevos() {
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(31);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96);
        let y = gy as f32 + 1.0;
        // Bebé a 1 tick de crecer: crece (wiki Breeding: 24000 ticks).
        let pig = mgr.spawn_at(MobKind::Pig, vec3(94.5, y, 96.5));
        let ip = mgr.find(pig).unwrap();
        mgr.mobs[ip].baby = true;
        mgr.mobs[ip].age = GROW_UP_TICKS - 1;
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert!(!mgr.get(pig).unwrap().baby, "el bebé crece a los 24000 ticks");
        // Gallina con huevo a punto: suelta un ítem Egg y repone el timer.
        drops.clear();
        let chick = mgr.spawn_at(MobKind::Chicken, vec3(98.5, y, 96.5));
        let ic = mgr.find(chick).unwrap();
        mgr.mobs[ic].egg_timer = 1;
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert_eq!(drops.len(), 1, "la gallina puso un huevo");
        assert_eq!(drops.drops[0].item, items::EGG);
        let timer = mgr.get(chick).unwrap().egg_timer;
        assert!(
            (EGG_MIN as u32..=EGG_MAX as u32).contains(&timer),
            "timer 6000–12000: {}",
            timer
        );
    }

    #[test]
    fn despawn_de_hostiles_lejanos_y_pasivos_persistentes() {
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(37);
        let mut drops = DropManager::new();
        // Zombie a 200 bloques (> 128, wiki despawn): desaparece al instante.
        let z = mgr.spawn_at(MobKind::Zombie, vec3(p.pos.x + 200.0, p.pos.y, p.pos.z));
        // Cerdo a 200 bloques: los pasivos PERSISTEN (wiki).
        let pig = mgr.spawn_at(MobKind::Pig, vec3(p.pos.x + 200.0, p.pos.y, p.pos.z));
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert!(mgr.get(z).is_none(), "hostil > 128 bloques: despawn");
        assert!(mgr.get(pig).is_some(), "pasivo: persiste");
    }

    #[test]
    fn arana_provocada_y_constantes_de_luz() {
        // La araña queda provoked al recibirla daño (deja de ser neutral).
        let w = test_world();
        let mut mgr = MobManager::new(41);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96);
        let s = mgr.spawn_at(MobKind::Spider, vec3(94.5, gy as f32 + 1.0, 96.5));
        assert!(!mgr.get(s).unwrap().provoked);
        mgr.hit_mob(s, 1, Vec3::ZERO, &mut drops, 0);
        assert!(mgr.get(s).unwrap().provoked, "provocada al dañarla");
        // Constantes de la wiki congeladas.
        assert_eq!(SPIDER_AGGRO_LIGHT, 9);
        assert_eq!(HOSTILE_SPAWN_LIGHT, 7);
        assert_eq!(DETECT_RANGE, 16.0);
        assert_eq!(MAX_HOSTILES, 70);
        assert_eq!(MAX_CREATURES, 10);
        assert_eq!(CREEPER_FUSE, 30);
        assert_eq!(ARROW_DAMAGE, 4);
    }

    #[test]
    fn spawn_natural_nocturno_de_hostiles() {
        // De noche (luz interna 4 ≤ 7) el anillo 24–48 genera hostiles.
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = night();
        let mut mgr = MobManager::new(43);
        let mut drops = DropManager::new();
        for _ in 0..1200 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        assert!(
            mgr.count_hostile() > 0,
            "deben aparecer hostiles de noche (ticks={})",
            mgr.ticks
        );
        // Topes respetados (wiki Mob spawning).
        assert!(mgr.count_hostile() <= MAX_HOSTILES);
        assert!(mgr.count_passive() <= MAX_CREATURES);
    }

    #[test]
    fn de_dia_no_aparecen_hostiles_en_superficie() {
        // De día la superficie está clara (luz 15 > 7): ningún hostile
        // natural en el anillo (los pasivos sí aparecen sobre hierba).
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(47);
        let mut drops = DropManager::new();
        for _ in 0..800 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        assert_eq!(mgr.count_hostile(), 0, "de día no aparecen hostiles");
    }

    // ------------------------------------------------------------------
    // Fase 13D — Mobs del Nether (wiki Ghast / Blaze / Zombified
    // Piglin / Magma Cube / Monster Spawner).
    // ------------------------------------------------------------------

    #[test]
    fn ghast_dispara_fireball_rectilneo() {
        // Wiki Ghast: "straight trajectory unaffected by gravity". El
        // ghast detecta a 100 bloques y dispara en el primer tick.
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(51);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96) as f32;
        let g = mgr.spawn_at(MobKind::Ghast, vec3(p.pos.x + 8.0, gy + 6.0, p.pos.z));
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert_eq!(mgr.fireballs().len(), 1, "el ghast disparó");
        assert_eq!(mgr.fireballs()[0].kind, FireballKind::Ghast);
        // Sin gravedad: la componente Y de la velocidad es CONSTANTE.
        let vy0 = mgr.fireballs()[0].vel.y;
        let pos0 = mgr.fireballs()[0].pos;
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        let fb2 = mgr.fireballs().get(0).expect("sigue en vuelo");
        assert!((fb2.vel.y - vy0).abs() < 1e-4, "trayectoria rectilínea");
        // Viaja hacia el jugador (x decreciente desde +8).
        assert!(fb2.pos.distance(pos0) > 0.3, "el fireball se mueve");
        let _ = g;
    }

    #[test]
    fn ghast_hit_directo_20_de_dano() {
        // Wiki Ghast: "A direct hit from point blank range will deal
        // a full 10 hearts of damage" (20) + knockback + explosión al
        // impactar (sin splash extra: el daño fijo ya se aplicó).
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(53);
        let mut drops = DropManager::new();
        assert_eq!(p.health, 20);
        let pc = p.pos + vec3(0.0, 0.9, 0.0);
        // Fireball a 0.5 del centro del jugador, viajando hacia él.
        mgr.spawn_fireball(FireballKind::Ghast, pc + vec3(0.5, 0.0, 0.0), vec3(-1.0, 0.0, 0.0));
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert_eq!(p.health, 0, "20 de daño dejan 0 HP");
        assert!(p.dead, "10 corazones de golpe matan");
        assert!(p.vel.length_squared() > 1.0, "knockback aplicado");
        assert!(mgr.fireballs().is_empty(), "el fireball impactó");
    }

    #[test]
    fn fireball_desviable_vuelve_contra_su_lanzador() {
        // Wiki Ghast: "The player can reflect fireballs by hitting
        // them with anything ... even bare hands" + "It is possible
        // to kill Ghasts by reflecting their attacks back at them".
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(59);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96) as f32;
        // Limpia troncos/hojas en la zona de la pelea: el fireball
        // desviado explota al matar al ghast y esa explosión no debe
        // soltar drops de bloques ajenos. El ghast deriva hacia el
        // jugador y trepa, así que la caja cubre su trayectoria.
        for bx in 93..=103 {
            for bz in 92..=100 {
                for by in (gy as i32 + 1)..=(gy as i32 + 14) {
                    let id = w.get(bx, by, bz);
                    if id == blocks::OAK_LOG || id == blocks::OAK_LEAVES {
                        w.set(bx, by, bz, blocks::AIR);
                    }
                }
            }
        }
        let g = mgr.spawn_at(MobKind::Ghast, vec3(p.pos.x + 3.0, gy + 4.0, p.pos.z));
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert_eq!(mgr.fireballs().len(), 1);
        // Golpe del jugador: el fireball se invierte.
        assert!(mgr.deflect_fireball(0), "índice válido");
        assert!(mgr.fireballs()[0].deflected, "marcado como desviado");
        // Un fireball desviado YA NO daña al jugador aunque pase junto
        // a él (la inversión lo aleja). Se desvía hacia ARRIBA (zona
        // segura, sin bloques) para no detonar contra nada.
        let hp = p.health;
        mgr.spawn_fireball(FireballKind::Ghast, p.pos + vec3(0.0, 1.5, 0.0), vec3(0.0, -1.0, 0.0));
        assert!(mgr.deflect_fireball(1), "el nuevo fireball se desvía");
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert_eq!(p.health, hp, "el desviado no daña al jugador");
        // El fireball ORIGINAL (desviado) viaja hacia el ghast y lo
        // mata (20 ≥ 10 HP) soltando sus drops.
        for _ in 0..20 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
            if mgr.get(g).is_none() {
                break;
            }
        }
        assert!(mgr.get(g).is_none(), "el ghast muerto por su fireball");
        for d in &drops.drops {
            assert!(
                d.item == items::GUNPOWDER || d.item == items::GHAST_TEAR,
                "drop inesperado: {}",
                d.item
            );
        }
    }

    #[test]
    fn dos_fireballs_de_ghast_colisionan() {
        // Wiki Ghast: "When two Ghast fireballs collide, one is
        // deflected to a random direction while the other explodes
        // upon impact".
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(61);
        let mut drops = DropManager::new();
        let c = p.pos + vec3(6.0, 1.0, 0.0);
        mgr.spawn_fireball(FireballKind::Ghast, c + vec3(-0.2, 0.0, 0.0), vec3(1.0, 0.0, 0.0));
        mgr.spawn_fireball(FireballKind::Ghast, c + vec3(0.2, 0.0, 0.0), vec3(-1.0, 0.0, 0.0));
        assert_eq!(mgr.fireballs().len(), 2);
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert_eq!(mgr.fireballs().len(), 1, "uno explotó, el otro sigue");
        assert!(mgr.fireballs()[0].deflected, "el superviviente se desvía");
    }

    #[test]
    fn blaze_fireball_prende_mobs_sin_explotar() {
        // Wiki Blaze: los fireballs "set players and mobs alike on
        // fire" y NO son explosivos ("not explosive").
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(67);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96);
        let y = gy as f32 + 1.0;
        // Zombie a 2 bloques (persigue al jugador en +x): el fireball
        // (velocidad 10 = 0.5/tick) lo alcanza en ~1-2 ticks y lo
        // PRENDE (3 de daño + llama). Nace a 1.0 del centro del
        // jugador (> 0.8: sin impacto propio).
        let z = mgr.spawn_at(MobKind::Zombie, vec3(94.5, y, 96.5));
        mgr.spawn_fireball(
            FireballKind::Blaze,
            vec3(95.5, y + 0.9, 96.5),
            vec3(-1.0, 0.0, 0.0),
        );
        for _ in 0..6 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
            if mgr.fireballs().is_empty() {
                break;
            }
        }
        assert!(mgr.fireballs().is_empty(), "impactó y desapareció");
        let zm = mgr.get(z).expect("el zombie sigue vivo (17 HP)");
        assert_eq!(zm.health, 17, "3 de daño de fireball de blaze");
        assert!(zm.burning, "prende a lo que impacta");
        assert_eq!(zm.burn_life, crate::mobs::BLAZE_IGNITE_LIFE);
        // Los mobs del Nether NO se prenden (inmunes al fuego).
        let pg = mgr.spawn_at(MobKind::ZombiePigman, vec3(94.5, y, 94.5));
        mgr.spawn_fireball(
            FireballKind::Blaze,
            vec3(95.5, y + 0.5, 94.5),
            vec3(-1.0, 0.0, 0.0),
        );
        for _ in 0..8 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
            if mgr.fireballs().is_empty() {
                break;
            }
        }
        let pm = mgr.get(pg).expect("pigman vivo");
        assert!(!pm.burning, "los mobs del Nether son inmunes al fuego");
        // Un fireball de blaze contra un bloque NO lo destruye (lejos
        // de mobs y del jugador: columna limpia hasta el suelo).
        let ground = w.get(92, gy, 96);
        mgr.spawn_fireball(
            FireballKind::Blaze,
            vec3(92.5, gy as f32 + 2.0, 96.5),
            vec3(0.0, -1.0, 0.0),
        );
        for _ in 0..8 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
            if mgr.fireballs().is_empty() {
                break;
            }
        }
        assert_eq!(
            w.get(92, gy, 96),
            ground,
            "blaze no destructivo (wiki Blaze: not explosive)"
        );
    }

    #[test]
    fn pigman_manada_aggro_y_perdon() {
        // Wiki Zombified Piglin: NEUTRAL hasta que se le provoca; al
        // atacar a uno, "the entire group to turn hostile" en ~12
        // bloques CENTRADOS en el pigman atacado; perdonan con el
        // tiempo ("forgive" / update 10 Nov 2010).
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(71);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96) as f32 + 1.0;
        let a = mgr.spawn_at(MobKind::ZombiePigman, vec3(94.5, gy, 96.5));
        let b = mgr.spawn_at(MobKind::ZombiePigman, vec3(95.5, gy, 96.5)); // a 1
        let c = mgr.spawn_at(MobKind::ZombiePigman, vec3(94.5, gy, 130.5)); // a 34
        // Pigman NO provocado junto al jugador: NO ataca.
        let d = mgr.spawn_at(MobKind::ZombiePigman, vec3(96.5, gy, 94.5));
        let hp = p.health;
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert_eq!(p.health, hp, "neutral: no ataca sin provocación");
        let _ = d;
        // Se golpea a A (1 de daño: sobrevive).
        assert!(!mgr.hit_mob(a, 1, Vec3::ZERO, &mut drops, 0));
        assert!(mgr.get(a).unwrap().provoked, "A provocado");
        assert_eq!(
            mgr.get(a).unwrap().forgive_timer,
            PIGMAN_FORGIVE_TICKS
        );
        assert!(mgr.get(b).unwrap().provoked, "B (a 1 bloque) se suma");
        assert!(!mgr.get(c).unwrap().provoked, "C (a 34) NO se suma");
        // El perdon: con el temporizador a 0 vuelve a ser neutral.
        let ia = mgr.find(a).unwrap();
        mgr.mobs[ia].forgive_timer = 2;
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert!(!mgr.get(a).unwrap().provoked, "perdona con el tiempo");
        // clear_pigman_aggro (cambio de dimensión) resetea todo.
        mgr.mobs[ia].provoked = true;
        mgr.clear_pigman_aggro();
        assert!(!mgr.get(a).unwrap().provoked);
        assert_eq!(mgr.get(a).unwrap().forgive_timer, 0);
    }

    #[test]
    fn magma_cube_se_divide_al_morir() {
        // Wiki Magma Cube: Big se divide en 2–4 Small; Small en 4
        // Tiny; Tiny NO se divide. Los hijos nacen con vida llena.
        let w = test_world();
        let mut mgr = MobManager::new(73);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96) as f32 + 1.0;
        let big = mgr.spawn_at(MobKind::MagmaCube, vec3(94.5, gy, 96.5));
        assert_eq!(mgr.get(big).unwrap().size, 2);
        assert_eq!(mgr.get(big).unwrap().health, 20);
        // Big muere -> 2–4 Small.
        assert!(mgr.hit_mob(big, 100, Vec3::ZERO, &mut drops, 0));
        let smalls: Vec<_> = mgr
            .mobs()
            .iter()
            .filter(|m| m.kind == MobKind::MagmaCube && m.size == 1)
            .collect();
        assert!((2..=4).contains(&smalls.len()), "Big -> 2-4 Small");
        for s in &smalls {
            assert_eq!(s.health, 6, "hijo con vida llena");
        }
        // Los magma cube NO sueltan nada (wiki Magma Cube: drops None).
        assert!(drops.is_empty(), "magma cube no suelta drops");
        // Un Small muere -> 4 Tiny.
        let sid = smalls[0].id;
        assert!(mgr.hit_mob(sid, 100, Vec3::ZERO, &mut drops, 0));
        let tinies = mgr
            .mobs()
            .iter()
            .filter(|m| m.kind == MobKind::MagmaCube && m.size == 0)
            .count();
        assert_eq!(tinies, 4, "Small -> 4 Tiny");
        // Un Tiny muere -> no se divide.
        let tid = mgr
            .mobs()
            .iter()
            .find(|m| m.kind == MobKind::MagmaCube && m.size == 0)
            .unwrap()
            .id;
        assert!(mgr.hit_mob(tid, 100, Vec3::ZERO, &mut drops, 0));
        let tinies2 = mgr
            .mobs()
            .iter()
            .filter(|m| m.kind == MobKind::MagmaCube && m.size == 0)
            .count();
        assert_eq!(tinies2, 3, "Tiny no se divide");
    }

    #[test]
    fn drops_de_mobs_del_nether() {
        // Wiki Ghast: pólvora 0-2 + lágrima 0-1. Wiki Blaze: vara
        // 0-1. Wiki Zombified Piglin: carne podrida 0-1 + pepita
        // 0-1. (Los counts 0 son válidos: se comprueban los ítems.)
        let w = test_world();
        let mut mgr = MobManager::new(79);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96) as f32 + 1.0;
        let g = mgr.spawn_at(MobKind::Ghast, vec3(94.5, gy + 4.0, 96.5));
        mgr.kill(g, &mut drops);
        for d in &drops.drops {
            assert!(d.item == items::GUNPOWDER || d.item == items::GHAST_TEAR);
        }
        drops.clear();
        let b = mgr.spawn_at(MobKind::Blaze, vec3(94.5, gy, 98.5));
        mgr.kill(b, &mut drops);
        for d in &drops.drops {
            assert_eq!(d.item, items::BLAZE_ROD);
        }
        drops.clear();
        let pm = mgr.spawn_at(MobKind::ZombiePigman, vec3(98.5, gy, 94.5));
        mgr.kill(pm, &mut drops);
        for d in &drops.drops {
            assert!(d.item == items::ROTTEN_FLESH || d.item == items::GOLD_NUGGET);
        }
    }

    // -------------------------------------------------------------------
    // Fase 14B (wiki Enderman / Ender Pearl / Eye of Ender / Bed, rev
    // 18-nov-2011 congelada en .wiki_research/).
    // -------------------------------------------------------------------

    #[test]
    fn enderman_neutral_hasta_que_lo_miras() {
        // Wiki Enderman: "Endermen are not hostile until the player
        // looks at them. When sighted ... become hostile".
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(101);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96) as f32 + 1.0;
        // Enderman a 3 bloques hacia +X del jugador.
        let id = mgr.spawn_at(MobKind::Enderman, vec3(99.5, gy, 96.5));
        // Mirando a −X (yaw −90°): NEUTRAL.
        p.yaw = -std::f32::consts::FRAC_PI_2;
        p.pitch = 0.0;
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert!(!mgr.get(id).unwrap().provoked, "sin mirarlo: neutral");
        // Mirándolo (+X, yaw +90°; frontal = (sin yaw, 0, −cos yaw)):
        // raycast + línea de visión → provocado.
        p.yaw = std::f32::consts::FRAC_PI_2;
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert!(mgr.get(id).unwrap().provoked, "al mirarlo: hostil");
    }

    #[test]
    fn enderman_teleport_al_recibir_daño() {
        // Wiki Enderman (ROADMAP 14B): el daño hace teletransportar.
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(103);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96) as f32 + 1.0;
        // A 4 bloques del jugador (> ENDERMAN_TP_DIST): el disparador
        // puro es el daño.
        let id = mgr.spawn_at(MobKind::Enderman, vec3(100.5, gy, 96.5));
        let pos0 = mgr.get(id).unwrap().pos;
        // 5 de daño no lo mata (20 HP en 1.0) pero lo provoca.
        assert!(!mgr.hit_mob(id, 5, Vec3::ZERO, &mut drops, 0));
        assert_eq!(mgr.get(id).unwrap().health, 15);
        assert!(mgr.get(id).unwrap().tp_pending);
        // El tick resuelve el teleport (destino a radio 4–16).
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        let m = mgr.get(id).expect("sigue vivo");
        let moved = (m.pos - pos0).length();
        assert!(moved > 0.5, "teletransportó al dañarlo (movió {:.2})", moved);
        assert!(moved < 20.0, "destino a radio 4–16 (movió {:.2})", moved);
    }

    #[test]
    fn enderman_agua_hiere_y_huye() {
        // Wiki Enderman: "take damage from coming in contact with
        // water" + "teleport when coming in contact with elements
        // that damage it such as water, lava ...".
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(107);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96) as f32 + 1.0;
        let id = mgr.spawn_at(MobKind::Enderman, vec3(94.5, gy, 96.5));
        let pos0 = mgr.get(id).unwrap().pos;
        // Agua en la celda de los pies (cualquier nivel cuenta:
        // `is_water` cubre 21..=28).
        w.set(94, gy as i32, 96, blocks::WATER_BASE);
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        let m = mgr.get(id).expect("el agua no lo mata de un tick");
        assert_eq!(m.health, 19, "1 de daño por contacto (wiki)");
        assert!(
            (m.pos - pos0).length() > 0.5,
            "huye del agua (movió {:.2})",
            (m.pos - pos0).length()
        );
    }

    #[test]
    fn enderman_arde_al_sol_y_huye() {
        // Wiki Enderman (1.0): "take damage from ... sunlight (like
        // zombies and skeletons)" y "they burned in sunlight before
        // 1.9"; el sol también provoca el teleport.
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon(); // cénit solar, cielo abierto en el spawn.
        let mut mgr = MobManager::new(109);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96) as f32 + 1.0;
        let id = mgr.spawn_at(MobKind::Enderman, vec3(94.5, gy, 96.5));
        let pos0 = mgr.get(id).unwrap().pos;
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert!(mgr.get(id).unwrap().burning, "arde con sol (wiki 1.0)");
        // El sol marca el teleport pendiente: el tick siguiente huye.
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        let m = mgr.get(id).expect("un tick de sol no lo mata");
        assert!(
            (m.pos - pos0).length() > 0.5 || m.burning,
            "el sol lo hace huir (o al menos arder)"
        );
    }

    #[test]
    fn enderman_suelta_perlas_0_1() {
        // Wiki Enderman infobox: "Ender Pearl 0-1 on death".
        let w = test_world();
        let gy = w.height_at(96, 96) as f32 + 1.0;
        let mut drops = DropManager::new();
        let mut mgr = MobManager::new(113);
        let mut saw_one = false;
        for _ in 0..16 {
            let id = mgr.spawn_at(MobKind::Enderman, vec3(94.5, gy, 96.5));
            mgr.kill(id, &mut drops);
            for d in &drops.drops {
                assert_eq!(d.item, items::ENDER_PEARL, "sólo perlas");
                assert_eq!(d.count, 1, "0–1 por muerte");
                saw_one = true;
            }
            drops.clear();
        }
        assert!(saw_one, "con 16 muertes hay al menos un drop (rng 0–1)");
    }

    #[test]
    fn flecha_daña_y_teleporta_enderman() {
        // Wiki Enderman línea 46 (pre-1.9): las flechas DAÑABAN al
        // Enderman; el ROADMAP 14B añade el teleport al flecharlo.
        // DE NOCHE: el sol también marca tp_pending (wiki: la luz del
        // sol los hace huir), y con noon() el test no podría atribuir
        // el teleport a la flecha.
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = night();
        let mut mgr = MobManager::new(131);
        let mut drops = DropManager::new();
        // Arena plana 13×13 construida por el test (clear_spawn_area
        // solo aplana 3×3 y el terreno natural podría interceptar la
        // flecha): suelo de piedra en h, aire uniforme h+1..h+7.
        let h = w.height_at(96, 96);
        for x in 90..=102 {
            for z in 90..=102 {
                for y in (h + 1)..(h + 8) {
                    w.set(x, y, z, blocks::AIR);
                }
                w.set(x, h, z, blocks::STONE);
            }
        }
        let gy = h as f32 + 1.0; // pies sobre el suelo de la arena
        let id = mgr.spawn_at(MobKind::Enderman, vec3(100.5, gy, 96.5));
        // Flecha desde −X hacia el torso (40 bloques/s = 2 por tick;
        // en 1 tick cruza 98.5 → 100.5, centro de la caja).
        mgr.arrows.push(Arrow {
            pos: vec3(98.5, gy + 1.0, 96.5),
            vel: vec3(40.0, 0.0, 0.0),
            damage: 3,
            age: 0,
            by_player: false,
            stuck: false,
            anchor: None,
            origin: Vec3::ZERO, // Fase 17D (test)
        });
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert!(mgr.arrows.is_empty(), "la flecha se consume");
        assert_eq!(mgr.get(id).unwrap().health, 17, "3 de daño");
        // El teleport se resuelve en el paso especial de los ticks
        // siguientes; el destino aleatorio (radio 4–16) puede caer en
        // un árbol y el intento REINTENTA cada tick. Detectamos el
        // teleport como salto discontinuo > 1.0 en un tick (el
        // deambular/persecución máxima es 0.3 por tick a velocidad
        // 6.0).
        let mut prev = mgr.get(id).map(|m| m.pos).expect("vivo tras la flecha");
        let mut teleported = false;
        for _ in 0..80 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
            let Some(m) = mgr.get(id) else { break };
            let d = (m.pos - prev).length();
            if d > 1.0 {
                teleported = true;
                break;
            }
            prev = m.pos;
        }
        assert!(teleported, "flecharlo también teleporta (wiki: huye)");
    }

    // --- Fase 16A: arco y flechas del jugador (wiki Bow 2011,
    //     rev 207868 — la página Arrow de 2011 es un redirect a
    //     Bow#Arrows) ---

    #[test]
    fn fase16a_player_arrow_formulas() {
        // Daño: interpolación LINEAL POR TRAMOS que pasa por los
        // tres valores de la wiki — (0, 1) "1 if not charged at
        // all", (0.5, 6) "6 if charged to medium", (1, 9) "a fully
        // charged arrow CONSISTENTLY deals 9 damage".
        assert_eq!(player_arrow_damage(0.0), 1);
        assert_eq!(player_arrow_damage(0.25), 4); // 1 + 2.5 → redondea 4
        assert_eq!(player_arrow_damage(0.5), 6);
        assert_eq!(player_arrow_damage(0.75), 8); // 6 + 1.5 → redondea 8
        assert_eq!(player_arrow_damage(1.0), 9);
        // Velocidad 6/26/46 → alcances ~3/~15/~24 bloques (wiki).
        assert_eq!(player_arrow_speed(0.0), 6.0);
        assert_eq!(player_arrow_speed(0.5), 26.0);
        assert_eq!(player_arrow_speed(1.0), 46.0);
    }

    #[test]
    fn fase16a_arrow_hit_mob_scope() {
        // Las flechas del jugador golpean a TODOS los mobs; las de
        // esqueleto solo a Enderman/dragón/cristal (alcance acotado
        // 14B/14C — el combate esqueleto-jugador no cambia) + el
        // Creeper (17B: wiki Music_Disc_2011 — su muerte por flecha
        // de esqueleto suelta un disco).
        let mut mgr = MobManager::new(131);
        let _z = mgr.spawn_at(MobKind::Zombie, vec3(96.5, 22.0, 96.5));
        let np = vec3(96.5, 22.9, 96.5); // dentro de la caja del zombie
        assert!(MobManager::arrow_hit_mob(&mgr.mobs, np, true).is_some());
        assert!(MobManager::arrow_hit_mob(&mgr.mobs, np, false).is_none());
        // El Enderman SIGUE colisionando con flechas de esqueleto.
        let _e = mgr.spawn_at(MobKind::Enderman, vec3(98.5, 22.0, 98.5));
        let ne = vec3(98.5, 22.9, 98.5);
        assert!(MobManager::arrow_hit_mob(&mgr.mobs, ne, false).is_some());
        assert!(MobManager::arrow_hit_mob(&mgr.mobs, ne, true).is_some());
        // 17B: el Creeper TAMBIÉN colisiona con flechas de
        // esqueleto (antes 16A no lo hacía).
        let _c = mgr.spawn_at(MobKind::Creeper, vec3(94.5, 22.0, 94.5));
        let nc = vec3(94.5, 22.9, 94.5);
        assert!(MobManager::arrow_hit_mob(&mgr.mobs, nc, false).is_some());
    }

    #[test]
    fn fase17b_creeper_skeleton_arrow_disc() {
        // Wiki Music_Disc_2011: «The Music Discs "13" and "cat" …
        // are also dropped when a Creeper is killed by a Skeleton's
        // arrow». 50/50 entre ambos (relleno documentado, ROADMAP
        // 17B §6/§10). GOBIERNA la muerte por golpe: melee y
        // flechas del jugador NO sueltan disco.
        let mut mgr = MobManager::new(173);
        let mut drops = DropManager::new();
        // (a) Muerte por flecha de ESQUELETO → disco (13 o cat).
        let c = mgr.spawn_at(MobKind::Creeper, vec3(96.5, 23.0, 96.5));
        let i = mgr.find(c).unwrap();
        mgr.mobs[i].health = 1; // la flecha (4 de daño) mata.
        assert!(mgr.apply_damage(i, 4, Vec3::ZERO, &mut drops, 0, true));
        let disc = drops
            .drops
            .iter()
            .find(|d| items::is_music_disc(d.item))
            .expect("creeper muerto por flecha de esqueleto suelta disco");
        assert!(
            disc.item == items::DISC_13 || disc.item == items::DISC_CAT,
            "el disco es 13 o cat (50/50)"
        );
        assert_eq!(disc.count, 1, "drop único (NO afecta Looting)");
        // (b) Muerte por flecha DEL JUGADOR → sin disco.
        drops.clear();
        let c2 = mgr.spawn_at(MobKind::Creeper, vec3(98.5, 23.0, 98.5));
        let i2 = mgr.find(c2).unwrap();
        mgr.mobs[i2].health = 1;
        assert!(mgr.apply_damage(i2, 4, Vec3::ZERO, &mut drops, 0, false));
        assert!(
            !drops.drops.iter().any(|d| items::is_music_disc(d.item)),
            "la flecha del jugador NO suelta disco"
        );
        // (c) Muerte por MEDIDAS (melee) → sin disco.
        drops.clear();
        let c3 = mgr.spawn_at(MobKind::Creeper, vec3(94.5, 23.0, 94.5));
        let i3 = mgr.find(c3).unwrap();
        mgr.mobs[i3].health = 1;
        assert!(mgr.apply_damage(i3, 4, Vec3::ZERO, &mut drops, 0, false));
        assert!(
            !drops.drops.iter().any(|d| items::is_music_disc(d.item)),
            "el melee NO suelta disco"
        );
    }

    #[test]
    fn fase17b_skeleton_arrow_hits_creeper() {
        // Ruta COMPLETA: una flecha de esqueleto vuela, golpea al
        // creeper (alcance relajado en 17B), lo mata y suelta el
        // disco. Mismo patrón que fase16a_player_arrow_hits_all_mobs.
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(174);
        let mut drops = DropManager::new();
        let h = w.height_at(96, 96);
        for x in 92..=100 {
            for z in 92..=100 {
                for y in (h + 1)..(h + 6) {
                    w.set(x, y, z, blocks::AIR);
                }
                w.set(x, h, z, blocks::STONE);
            }
        }
        let gy = h as f32 + 1.0;
        // El jugador SE COLOCA DETRÁS del creeper (eje +X, a 3.0):
        // (1) su esfera de choque (0.7) no intercepta la flecha y
        // (2) el creeper persigue HACIA ÉL (mismo eje del disparo,
        // +X) en vez de cruzar la línea de la flecha. A 3.0 >
        // CREEPER_TRIGGER_DIST (2.0) NO se mecha.
        p.pos = vec3(100.5, gy, 96.5);
        let c = mgr.spawn_at(MobKind::Creeper, vec3(97.5, gy, 96.5));
        let i = mgr.find(c).unwrap();
        mgr.mobs[i].health = 1; // una flecha (4) basta.
        // Flecha de esqueleto desde x=95.0 hacia +X: tick 1 → 96.4
        // (aire), tick 2 → 97.8 (dentro de la caja que persigue en
        // +X: 97.35..98.15 → 97.6..98.4).
        mgr.arrows.push(Arrow {
            pos: vec3(95.0, gy + 0.9, 96.5),
            vel: vec3(ARROW_SPEED, 0.0, 0.0),
            damage: ARROW_DAMAGE,
            age: 0,
            by_player: false,
            stuck: false,
            anchor: None,
            origin: Vec3::ZERO, // Fase 17D (test)
        });
        for _ in 0..5 {
            if mgr.arrows().is_empty() {
                break;
            }
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        assert!(
            mgr.get(c).is_none(),
            "la flecha de esqueleto MATA al creeper (17B relaja el alcance)"
        );
        assert!(
            drops.drops.iter().any(|d| items::is_music_disc(d.item)),
            "muerte por flecha de esqueleto → disco de música"
        );
    }

    #[test]
    fn fase16a_player_arrow_hits_all_mobs() {
        // Una flecha del jugador DAÑA al zombie (tipo que NO
        // colisionaba con flechas en 14B/14C); una flecha de
        // esqueleto SIGUE sin golpearlo (alcance acotado).
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(139);
        let mut drops = DropManager::new();
        // Arena plana (mismo patrón que el test de flecha del
        // Enderman).
        let h = w.height_at(96, 96);
        for x in 92..=100 {
            for z in 92..=100 {
                for y in (h + 1)..(h + 6) {
                    w.set(x, y, z, blocks::AIR);
                }
                w.set(x, h, z, blocks::STONE);
            }
        }
        let gy = h as f32 + 1.0;
        let z_id = mgr.spawn_at(MobKind::Zombie, vec3(97.5, gy, 96.5));
        // Flecha a carga completa (46 → 2.3/tick) desde x=95.0: en
        // el primer tick llega a 97.3 (dentro de la caja 97.1..97.9
        // aunque el zombie persiga al jugador).
        mgr.spawn_player_arrow(vec3(95.0, gy + 1.0, 96.5), vec3(1.0, 0.0, 0.0), 1.0);
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        let z = mgr.get(z_id).unwrap();
        assert_eq!(z.health, 20 - 9, "carga completa hace 9 de daño");
        assert_eq!(z.arrow_cd, ARROW_CD_TICKS, "se fija la inmunidad");
        assert!(mgr.arrows().is_empty(), "la flecha se consume al impactar");
        // Flecha de esqueleto: NO golpea al zombie (alcance acotado).
        mgr.arrows.push(Arrow {
            pos: vec3(95.0, gy + 1.0, 96.5),
            vel: vec3(ARROW_SPEED, 0.0, 0.0),
            damage: ARROW_DAMAGE,
            age: 0,
            by_player: false,
            stuck: false,
            anchor: None,
            origin: Vec3::ZERO, // Fase 17D (test)
        });
        for _ in 0..5 {
            if mgr.arrows().is_empty() {
                break;
            }
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        assert_eq!(
            mgr.get(z_id).unwrap().health,
            11,
            "las flechas de esqueleto NO golpean zombies"
        );
    }

    #[test]
    fn fase16a_arrow_immunity_loses_speed() {
        // Wiki Arrow: "Immediately after hitting the target, there
        // is a cooldown during which the target will be immune to
        // further arrow damage. Arrows hitting the mob in this state
        // will lose all speed and drop to the ground."
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(157);
        let mut drops = DropManager::new();
        let h = w.height_at(96, 96);
        for x in 92..=100 {
            for z in 92..=100 {
                for y in (h + 1)..(h + 6) {
                    w.set(x, y, z, blocks::AIR);
                }
                w.set(x, h, z, blocks::STONE);
            }
        }
        let gy = h as f32 + 1.0;
        let z_id = mgr.spawn_at(MobKind::Zombie, vec3(97.5, gy, 96.5));
        // DOS flechas a carga completa a la misma distancia: ambas
        // llegan al zombie en el primer tick (95.0 + 2.3 = 97.3).
        mgr.spawn_player_arrow(vec3(95.0, gy + 1.0, 96.5), vec3(1.0, 0.0, 0.0), 1.0);
        mgr.spawn_player_arrow(vec3(95.0, gy + 1.1, 96.5), vec3(1.0, 0.0, 0.0), 1.0);
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        let z = mgr.get(z_id).unwrap();
        assert_eq!(z.health, 11, "SOLO la primera flecha hace daño");
        assert_eq!(z.arrow_cd, ARROW_CD_TICKS);
        // La segunda flecha PERDIÓ TODA la velocidad (cae al suelo).
        assert_eq!(mgr.arrows().len(), 1);
        assert_eq!(mgr.arrows()[0].vel.length(), 0.0, "velocidad cero");
        // Pasados los ticks de inmunidad, decae a 0.
        for _ in 0..ARROW_CD_TICKS {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        assert_eq!(mgr.get(z_id).unwrap().arrow_cd, 0, "la inmunidad decae");
    }

    #[test]
    fn fase16a_arrow_sticks_and_despawns() {
        // Wiki Arrow: la flecha que falla "will become stuck in the
        // block they hit" y permanece "exactly a minute" (1200
        // ticks); luego desaparece.
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(149);
        let mut drops = DropManager::new();
        // Suelo plano + MURO de piedra en x=97 (columna z=96).
        let h = w.height_at(96, 96);
        for x in 92..=100 {
            for z in 92..=100 {
                for y in (h + 1)..(h + 6) {
                    w.set(x, y, z, blocks::AIR);
                }
                w.set(x, h, z, blocks::STONE);
            }
        }
        for y in (h + 1)..(h + 6) {
            w.set(97, y, 96, blocks::STONE);
        }
        let gy = h as f32 + 1.0;
        // Flecha a carga completa desde x=95.5 hacia el muro: en 1
        // tick np.x = 97.8 → celda (97, h+1, 96) = piedra → SE CLAVA.
        mgr.spawn_player_arrow(vec3(95.5, gy + 1.0, 96.5), vec3(1.0, 0.0, 0.0), 1.0);
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert_eq!(mgr.arrows().len(), 1, "la flecha clavada sigue viva");
        {
            let a = &mgr.arrows()[0];
            assert!(a.stuck, "se clavó en el muro");
            assert!(a.by_player);
            assert_eq!(a.vel.length(), 0.0, "velocidad cero al clavarse");
            assert_eq!(a.age, 0, "la edad se reinicia al clavarse");
            assert!(a.anchor.is_some(), "queda ancla al bloque sólido");
        }
        // 1199 ticks más: sigue clavada (age 1199 < 1200).
        for _ in 0..1199 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        assert_eq!(mgr.arrows().len(), 1, "vive exactamente un minuto");
        // Un tick más: age = 1200 → desaparece.
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert!(mgr.arrows().is_empty(), "a los 1200 ticks desaparece");
    }

    #[test]
    fn fase16a_stuck_arrow_pickup_and_support() {
        // Wiki Arrow: "You are able to re-collect these arrows" —
        // el jugador cercano (+1 Arrow al inventario); las de
        // esqueleto NO son recuperables. Soporte roto → la flecha
        // CAE ("the arrow will fall").
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(151);
        let mut drops = DropManager::new();
        let mut inv = crate::inventory::Inventory::new();
        // Flecha PROPIA clavada a 0.5 de los pies → recogible.
        mgr.arrows.push(Arrow {
            pos: p.pos + vec3(0.5, 0.3, 0.0),
            vel: Vec3::ZERO,
            damage: 1,
            age: 30,
            by_player: true,
            stuck: true,
            anchor: None,
            origin: Vec3::ZERO, // Fase 17D (test)
        });
        // Flecha de esqueleto clavada cerca: NO recuperable.
        mgr.arrows.push(Arrow {
            pos: p.pos + vec3(-0.5, 0.3, 0.0),
            vel: Vec3::ZERO,
            damage: 4,
            age: 30,
            by_player: false,
            stuck: true,
            anchor: None,
            origin: Vec3::ZERO, // Fase 17D (test)
        });
        // Flecha propia FUERA de alcance (XZ 3.0 > 0.9).
        mgr.arrows.push(Arrow {
            pos: p.pos + vec3(3.0, 0.3, 0.0),
            vel: Vec3::ZERO,
            damage: 1,
            age: 30,
            by_player: true,
            stuck: true,
            anchor: None,
            origin: Vec3::ZERO, // Fase 17D (test)
        });
        let n = mgr.collect_stuck_arrows(&p, &mut inv);
        assert_eq!(n, 1, "solo la propia y cercana");
        assert_eq!(inv.count_of(items::ARROW), 1, "+1 Arrow al inventario");
        assert_eq!(mgr.arrows().len(), 2, "la de esqueleto y la lejana quedan");
        // Soporte roto → cae. La columna (96, h+2, 96) está en la
        // zona de spawn APLANADA (clear_spawn_area): aire h+1..h+3
        // y suelo generador en y=h — la flecha cae libremente.
        let h = w.height_at(96, 96);
        let (bx, by, bz) = (96, h + 2, 96);
        w.set(bx, by, bz, blocks::STONE);
        mgr.arrows.clear();
        mgr.arrows.push(Arrow {
            pos: vec3(bx as f32 + 0.5, by as f32 + 1.3, bz as f32 + 0.5),
            vel: Vec3::ZERO,
            damage: 1,
            age: 0,
            by_player: true,
            stuck: true,
            anchor: Some((bx, by, bz)),
            origin: Vec3::ZERO, // Fase 17D (test)
        });
        w.set(bx, by, bz, blocks::AIR); // rompe el soporte
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert!(!mgr.arrows()[0].stuck, "al romperse el soporte cae");
        assert_eq!(mgr.arrows()[0].age, 0, "la edad se reinicia");
        // Dos ticks más: gravedad aplicada (cae).
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert!(
            mgr.arrows()[0].vel.y < 0.0 || mgr.arrows()[0].pos.y < by as f32 + 1.3,
            "la flecha cae"
        );
    }

    #[test]
    fn perla_lanzada_teletransporta_jugador() {
        // Wiki Ender Pearl: al impactar teletransporta al jugador y
        // "teleporting causes 5 points of damage".
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(137);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96) as f32 + 1.0;
        let start = p.pos;
        // Perla lanzada hacia abajo desde 3 bloques sobre la cabeza.
        mgr.spawn_pearl(vec3(start.x, start.y + 3.0, start.z), vec3(0.0, -1.0, 0.0));
        assert_eq!(mgr.pearls().len(), 1);
        for _ in 0..40 {
            if mgr.pearls().is_empty() {
                break;
            }
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        assert!(mgr.pearls().is_empty(), "la perla impacta");
        assert_eq!(p.health, 15, "5 de daño por el teleport (wiki)");
        assert!(
            (p.pos.y - gy).abs() < 0.01,
            "de pie en el suelo seguro (y={:.2})",
            p.pos.y
        );
        assert!(
            (p.pos - start).length() < 6.0,
            "cerca del punto de impacto"
        );
    }

    #[test]
    fn ojo_lanzado_homeiza_y_se_recoge() {
        // Wiki Eye of Ender: flota ~15 bloques hacia el stronghold más
        // cercano (3 s) y luego cae como ítem recogible.
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(139);
        let mut drops = DropManager::new();
        let start = p.pos;
        let near = w
            .nearest_stronghold(start.x as i32, start.z as i32)
            .expect("stronghold del layout determinista");
        let target = vec3(near[0] as f32 + 0.5, near[1] as f32 + 1.0, near[2] as f32 + 0.5);
        let d0 = (target - start).length();
        // Corredor despejado hacia el stronghold (3 de ancho, hasta
        // y=54): árboles y colinas recortarían el vuelo y el test
        // debe ser determinista.
        let dx = target.x - start.x;
        let dz = target.z - start.z;
        let l = (dx * dx + dz * dz).sqrt();
        let (ux, uz) = (dx / l, dz / l);
        for t in 0..=26i32 {
            let px = (start.x + ux * t as f32) as i32;
            let pz = (start.z + uz * t as f32) as i32;
            for ox in -1..=1 {
                for oz in -1..=1 {
                    let cx = (px + ox).max(0) as usize;
                    let cz = (pz + oz).max(0) as usize;
                    let hh = w.height_at(cx, cz);
                    for y in (hh + 1)..=54 {
                        w.set(px + ox, y, pz + oz, blocks::AIR);
                    }
                }
            }
        }
        // Lanzado hacia arriba: la homeización corrige el rumbo.
        mgr.spawn_eye(start + vec3(0.0, 1.5, 0.0), vec3(0.0, 1.0, 0.0));
        let mut ticks = 0;
        let mut min_d = d0;
        while !mgr.eyes().is_empty() && ticks < 300 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
            ticks += 1;
            if let Some(e) = mgr.eyes().first() {
                let d = (target - e.pos).length();
                min_d = min_d.min(d);
                assert!(d < d0 + 2.0, "no se descarra (d={:.1})", d);
            }
        }
        assert!(mgr.eyes().is_empty(), "aterriza en {} ticks", ticks);
        assert!(min_d < d0 - 5.0, "se acercó al stronghold ({:.1} → {:.1})", d0, min_d);
        // Decisión 14B: SIEMPRE recogible al aterrizar.
        let land = drops
            .drops
            .iter()
            .find(|d| d.item == items::EYE_OF_ENDER)
            .expect("Eye of Ender como ítem recogible");
        // Aterrizó EN DIRECCIÓN al stronghold (producto escalar > 0).
        let to_target = vec3(target.x - start.x, 0.0, target.z - start.z);
        let to_land = vec3(land.pos.x - start.x, 0.0, land.pos.z - start.z);
        assert!(
            to_land.x * to_target.x + to_land.z * to_target.z > 0.0,
            "hacia el stronghold"
        );
    }

    #[test]
    fn cama_explota_en_el_end() {
        // Wiki Bed: "Placing a bed in The End and sleeping in it will
        // explode as well" + "The bed will drop as a resource".
        let mut w = World::new_end(WORLD_SEED);
        let mut mgr = MobManager::new(149);
        let mut drops = DropManager::new();
        let mut p = Player::new(vec3(96.5, 46.0, 96.5));
        // Columna de la isla junto a la plataforma de llegada.
        let (bx, bz) = (92i32, 96i32);
        let gy = w.height_at(bx as usize, bz as usize);
        assert_eq!(w.get(bx, gy, bz), blocks::END_STONE, "superficie de la isla");
        // Cama sobre la superficie y jugador al lado.
        w.set(bx, gy + 1, bz, blocks::BED);
        p.pos = vec3(bx as f32 + 2.5, (gy + 1) as f32, bz as f32 + 0.5);
        let hp0 = p.health;
        mgr.bed_explode((bx, gy + 1, bz), &mut w, &mut p, &mut drops);
        // La cama se retira y se suelta como ítem.
        assert_eq!(w.get(bx, gy + 1, bz), blocks::AIR);
        assert!(
            drops.drops.iter().any(|d| d.item == blocks::BED as u16),
            "la cama queda como recurso (wiki)"
        );
        // Cráter: End Stone destruido cerca del punto.
        let mut destroyed = 0;
        for dx in -3..=3 {
            for dy in -3..=0 {
                for dz in -3..=3 {
                    if w.get(bx + dx, gy + 1 + dy, bz + dz) == blocks::AIR {
                        destroyed += 1;
                    }
                }
            }
        }
        assert!(destroyed > 3, "cráter de la explosión ({} celdas)", destroyed);
        // Daño al jugador cercano (potencia 5).
        assert!(p.health < hp0, "la explosión lastima al jugador");
    }

    #[test]
    fn remove_foreign_end_conserva_endermen() {
        // Wiki Enderman: el End es "their homeworld" — conserva
        // Endermen y retira el resto; los proyectiles no cruzan.
        let gy = 30.0;
        let mut mgr = MobManager::new(151);
        mgr.spawn_at(MobKind::Enderman, vec3(96.5, gy, 96.5));
        mgr.spawn_at(MobKind::Zombie, vec3(94.5, gy, 96.5));
        mgr.remove_foreign(crate::world::Dim::End);
        assert_eq!(mgr.len(), 1);
        assert_eq!(mgr.mobs()[0].kind, MobKind::Enderman);
        // Overworld → Nether: el Enderman no es del Nether.
        let mut mgr2 = MobManager::new(157);
        mgr2.spawn_at(MobKind::Enderman, vec3(96.5, gy, 96.5));
        mgr2.spawn_at(MobKind::Pig, vec3(94.5, gy, 96.5));
        mgr2.remove_foreign(crate::world::Dim::Nether);
        assert!(mgr2.mobs().is_empty());
        // Perlas y ojos tampoco cruzan dimensiones.
        let mut mgr3 = MobManager::new(163);
        mgr3.spawn_pearl(vec3(96.5, gy, 96.5), vec3(1.0, 0.0, 0.0));
        mgr3.spawn_eye(vec3(96.5, gy, 96.5), vec3(0.0, 1.0, 0.0));
        mgr3.remove_foreign(crate::world::Dim::End);
        assert!(mgr3.pearls().is_empty() && mgr3.eyes().is_empty());
    }

    #[test]
    fn end_spawn_con_endermen() {
        // Wiki Enderman: "Endermen frequently spawn in the End".
        let mut w = World::new_end(WORLD_SEED);
        let p = Player::new(vec3(96.5, 46.0, 96.5));
        let mut mgr = MobManager::new(167);
        for _ in 0..120 {
            mgr.spawn_timer = 0; // fuerza el intento
            mgr.try_end_spawn(&mut w, &p);
            if mgr.count_hostile() >= MAX_HOSTILES {
                break;
            }
        }
        let ems = mgr.mobs().iter().filter(|m| m.kind == MobKind::Enderman).count();
        assert!(ems > 0, "el End genera Endermen");
        assert!(ems <= MAX_HOSTILES, "tope de hostiles: {}", ems);
        // Todos sobre la superficie de End Stone de la isla.
        for m in mgr.mobs() {
            let x = m.pos.x.floor() as i32;
            let z = m.pos.z.floor() as i32;
            let y = (m.pos.y - 1.0).floor() as i32;
            assert_eq!(w.get(x, y, z), blocks::END_STONE, "suelo de la isla");
        }
    }

    #[test]
    fn overworld_night_pool_incluye_enderman() {
        // Wiki Enderman: "can still be seen regularly at night on the
        // Overworld in groups of up to five" (luz ≤ 7).
        let mut w = test_world();
        let p = test_player(&w);
        let t = night();
        let mut mgr = MobManager::new(173);
        let mut drops = DropManager::new();
        let mut saw = false;
        for _ in 0..400 {
            mgr.spawn_timer = 0;
            mgr.try_natural_spawn(&mut w, &p, &t, &crate::weather::Fx::default());
            if mgr.mobs().iter().any(|m| m.kind == MobKind::Enderman) {
                saw = true;
                break;
            }
            let _ = &mut drops;
        }
        assert!(saw, "el pool nocturno de 5 especies incluye Enderman");
        let ems = mgr
            .mobs()
            .iter()
            .filter(|m| m.kind == MobKind::Enderman)
            .count();
        assert!(ems >= 1 && ems <= 5, "grupo de 1–5 (wiki): {}", ems);
    }

    // -------------------------------------------------------------------------
    // Fase 14C — Ender Dragon + End Crystal (wiki Ender Dragon / End
    // Crystal / Dragon Egg / The End).
    // -------------------------------------------------------------------------

    #[test]
    fn end_boss_kinds_registered() {
        // Los dos kinds de 14C están registrados y sus stats son las de
        // la investigación congelada (wiki Ender Dragon: 200 HP, daño
        // 10; End Crystal: estacionario, sin contacto).
        // (16D: + Slime en ALL = 16 kinds; 22A: + Squid = 17.)
        assert_eq!(MobKind::ALL.len(), 17);
        assert_eq!(
            MobKind::from_token("enderdragon"),
            Some(MobKind::EnderDragon)
        );
        assert_eq!(
            MobKind::from_token("End Crystal"),
            Some(MobKind::EndCrystal)
        );
        assert_eq!(
            MobKind::from_token("endcrystal"),
            Some(MobKind::EndCrystal)
        );
        assert!(MobKind::EnderDragon.is_hostile(), "el dragón es el jefe");
        assert!(
            !MobKind::EndCrystal.is_hostile(),
            "el cristal NO es hostil (no cuenta al tope)"
        );
        let d = MobKind::EnderDragon.stats();
        assert_eq!(d.health, 200, "wiki Ender Dragon: 200 HP");
        assert_eq!(d.contact_damage, 10, "wiki: daño 10");
        assert!(!d.burns_in_daylight, "el dragón no arde");
        let c = MobKind::EndCrystal.stats();
        assert_eq!(c.speed, 0.0, "estacionario");
        assert_eq!(c.contact_damage, 0);
    }

    #[test]
    fn dragon_destroy_blocks_exenta_los_duros() {
        // Wiki Ender Dragon: "will destroy any block it comes into
        // contact with excepting Obsidian, End Stone and Ender
        // Crystals". El Dragon Egg NO está en la lista de excluidos →
        // lo destruye ("Enderdragons destroy Dragon Eggs when passing
        // through them", wiki Dragon Egg). Bedrock tampoco se rompe.
        let mut w = World::new_end(WORLD_SEED);
        let y = 50;
        w.set(100, y, 102, blocks::DIRT);
        w.set(101, y, 102, blocks::OBSIDIAN);
        w.set(102, y, 102, blocks::END_STONE);
        w.set(103, y, 102, blocks::BEDROCK);
        w.set(104, y, 102, blocks::DRAGON_EGG);
        // Caja 5×3×5 del dragón centrada en (102.5, 49..52, 102.5).
        MobManager::dragon_destroy_blocks(vec3(102.5, 49.0, 102.5), &mut w);
        assert_eq!(w.get(100, y, 102), blocks::AIR, "tierra destruida");
        assert_eq!(w.get(101, y, 102), blocks::OBSIDIAN, "obsidiana inmune");
        assert_eq!(w.get(102, y, 102), blocks::END_STONE, "End Stone inmune");
        assert_eq!(w.get(103, y, 102), blocks::BEDROCK, "bedrock inmune");
        assert_eq!(w.get(104, y, 102), blocks::AIR, "el huevo SÍ se destruye");
    }

    #[test]
    fn dragon_death_builds_shrine_with_egg() {
        // Wiki The End / Ender Dragon: al morir genera un santuario —
        // anillo de bedrock 5×5 con "pool" de End Portal, 4 antorchas
        // y el Dragon Egg encima del pedestal central. La explosión de
        // muerte es SOLO de bloques (NO daña al jugador — desviación
        // documentada del ROADMAP 14C).
        let mut w = World::new_end(WORLD_SEED);
        let mut mgr = MobManager::new(179);
        let mut drops = DropManager::new();
        let mut p = Player::new(vec3(96.5, 46.0, 96.5));
        let did = mgr.spawn_at(MobKind::EnderDragon, vec3(92.5, 46.0, 96.5));
        // El comando kill lo marca (vida 0); la muerte la resuelve el
        // paso especial del siguiente tick.
        assert!(mgr.kill(did, &mut drops));
        assert!(!mgr.dragon_alive());
        mgr.tick(&mut w, &mut p, &noon(), &mut drops, &crate::weather::Fx::default());
        assert!(mgr.dragon_just_died, "flag de muerte del dragón");
        assert_eq!(mgr.count_kind(MobKind::EnderDragon), 0, "retirado");
        // El jugador NO recibió daño (explosión solo de bloques).
        assert_eq!(p.health, 20, "la muerte del dragón NO lastima");
        // Santuario: buscar el huevo (robusto a la altura exacta).
        let mut egg = None;
        for y in 40..=60 {
            for x in 88..=96 {
                for z in 92..=100 {
                    if w.get(x, y, z) == blocks::DRAGON_EGG {
                        egg = Some((x, y, z));
                    }
                }
            }
        }
        let (ex, ey, ez) = egg.expect("santuario con Dragon Egg (wiki The End)");
        assert_eq!((ex, ez), (92, 96), "sobre el punto de muerte");
        assert_eq!(w.get(ex, ey - 1, ez), blocks::BEDROCK, "pedestal");
        // 4 antorchas en las celdas-media del anillo (y del pedestal).
        assert_eq!(w.get(ex, ey - 1, ez - 2), blocks::TORCH);
        assert_eq!(w.get(ex + 2, ey - 1, ez), blocks::TORCH);
        assert_eq!(w.get(ex, ey - 1, ez + 2), blocks::TORCH);
        assert_eq!(w.get(ex - 2, ey - 1, ez), blocks::TORCH);
        // Base: anillo BEDROCK + "pool" END_PORTAL + centro BEDROCK
        // (base del pedestal).
        assert_eq!(w.get(ex - 2, ey - 2, ez), blocks::BEDROCK, "anillo");
        assert_eq!(w.get(ex + 2, ey - 2, ez), blocks::BEDROCK, "anillo");
        assert_eq!(w.get(ex - 1, ey - 2, ez), blocks::END_PORTAL, "pool");
        assert_eq!(w.get(ex, ey - 2, ez), blocks::BEDROCK, "centro");
        assert_eq!(w.get(ex, ey - 2, ez + 1), blocks::END_PORTAL, "pool");
    }

    #[test]
    fn crystal_death_leaves_bedrock_and_hurts_dragon() {
        // Wiki End Crystal: "When attacked, they explode, leaving a
        // block of Bedrock in their place" + si el dragón se estaba
        // regenerando con él, recibe ~5 de daño. La explosión SÍ daña
        // al jugador (fiel) — aquí el jugador está LEJOS (sin daño).
        let mut w = World::new_end(WORLD_SEED);
        let mut mgr = MobManager::new(181);
        let mut drops = DropManager::new();
        let mut p = Player::new(vec3(10.0, 60.0, 10.0)); // lejos (>6 de la explosión).
        let did = mgr.spawn_at(MobKind::EnderDragon, vec3(100.5, 50.0, 100.5));
        let cid = mgr.spawn_at(MobKind::EndCrystal, vec3(108.5, 50.0, 100.5));
        let hp0 = mgr.get(did).unwrap().health;
        assert_eq!(hp0, 200);
        mgr.hit_mob(cid, 999, Vec3::ZERO, &mut drops, 0);
        // Vida <= 0: el cristal SIGUE un tick (lo resuelve el paso
        // especial con acceso al mundo).
        assert_eq!(mgr.count_kind(MobKind::EndCrystal), 1);
        mgr.tick(&mut w, &mut p, &noon(), &mut drops, &crate::weather::Fx::default());
        assert_eq!(
            w.get(108, 50, 100),
            blocks::BEDROCK,
            "el cristal deja bedrock en su celda"
        );
        assert_eq!(mgr.count_kind(MobKind::EndCrystal), 0, "retirado");
        let hp1 = mgr.get(did).unwrap().health;
        assert_eq!(
            hp1,
            hp0 - CRYSTAL_DEATH_DRAGON_DAMAGE,
            "el dragón recibe ~5 al morir su cristal curador"
        );
        assert_eq!(p.health, 20, "jugador lejano: la explosión no le llega");
    }

    #[test]
    fn crystal_heals_dragon_one_hp_per_second() {
        // Wiki End Crystal: "their primary purpose is to recharge the
        // health of Enderdragons" — 1 HP/s por cristal a ≤ 48, SIN
        // línea de visión, toparado a 200.
        let mut w = World::new_end(WORLD_SEED);
        let mut mgr = MobManager::new(183);
        let mut drops = DropManager::new();
        let mut p = Player::new(vec3(96.5, 46.0, 96.5));
        let did = mgr.spawn_at(MobKind::EnderDragon, vec3(100.5, 50.0, 100.5));
        // Debilitar el dragón para observar la curación.
        let di = mgr.find(did).unwrap();
        mgr.mobs[di].health = 100;
        mgr.spawn_at(MobKind::EndCrystal, vec3(104.5, 50.0, 100.5));
        // 20 ticks: el cristal cura una vez (age 1..=20).
        for _ in 0..20 {
            mgr.tick(&mut w, &mut p, &noon(), &mut drops, &crate::weather::Fx::default());
        }
        let di = mgr.find(did).unwrap();
        assert_eq!(mgr.mobs[di].health, 101, "1 HP en 20 ticks");
        // Topado a la vida máxima.
        mgr.mobs[di].health = DRAGON_MAX_HEALTH;
        for _ in 0..25 {
            mgr.tick(&mut w, &mut p, &noon(), &mut drops, &crate::weather::Fx::default());
        }
        assert_eq!(
            mgr.mobs[mgr.find(did).unwrap()].health,
            DRAGON_MAX_HEALTH,
            "tope 200 HP"
        );
    }

    #[test]
    fn crystal_fuera_de_rango_no_cura() {
        // Rango de curación 48 (aproximación documentada): más lejos,
        // el cristal no cura.
        let mut w = World::new_end(WORLD_SEED);
        let mut mgr = MobManager::new(185);
        let mut drops = DropManager::new();
        let mut p = Player::new(vec3(96.5, 46.0, 96.5));
        let did = mgr.spawn_at(MobKind::EnderDragon, vec3(100.5, 50.0, 100.5));
        let di = mgr.find(did).unwrap();
        mgr.mobs[di].health = 100;
        // Cristal a 60 bloques (> 48).
        mgr.spawn_at(MobKind::EndCrystal, vec3(160.5, 50.0, 100.5));
        for _ in 0..25 {
            mgr.tick(&mut w, &mut p, &noon(), &mut drops, &crate::weather::Fx::default());
        }
        assert_eq!(
            mgr.mobs[mgr.find(did).unwrap()].health,
            100,
            "sin curación a 60 bloques"
        );
    }

    #[test]
    fn dragon_flees_looked_at_charges_otherwise() {
        // Wiki Ender Dragon: "will flee when looked at, but will
        // otherwise fly directly at the player". La MIRADA se resuelve
        // con raycast de los ojos (mismo alcance que el Enderman).
        let setup = |pitch: f32| {
            let mut w = World::new_end(WORLD_SEED);
            let mut mgr = MobManager::new(187);
            let mut drops = DropManager::new();
            let mut p = Player::new(vec3(96.5, 46.0, 96.5));
            p.yaw = std::f32::consts::FRAC_PI_2; // mira a +X.
            p.pitch = pitch;
            let did = mgr.spawn_at(MobKind::EnderDragon, vec3(104.5, 50.0, 96.5));
            mgr.tick(&mut w, &mut p, &noon(), &mut drops, &crate::weather::Fx::default());
            (mgr.get(did).unwrap().pos.x, w, mgr, p, drops)
        };
        // (a) MIRADO (pitch hacia la caja del dragón): HUYE (+X, se
        // aleja del jugador que está en −X).
        let (x_flee, ..) = setup(0.35);
        assert!(x_flee > 104.5 + 1e-3, "huye mirado: {}", x_flee);
        // (b) NO mirado (pitch 0: el rayo pasa por DEBAJO de la caja):
        // ABORDA al jugador (−X).
        let (x_charge, ..) = setup(0.0);
        assert!(x_charge < 104.5 - 1e-3, "abordando: {}", x_charge);
    }

    #[test]
    fn dragon_contact_attack_damage_and_knockback() {
        // El golpe "flying" del dragón: daño wiki 10 × 60 % de rebalanceo
        // (17-dic-2026) = 6 + empuje grande.
        let mut w = World::new_end(WORLD_SEED);
        let mut mgr = MobManager::new(189);
        let mut drops = DropManager::new();
        let mut p = Player::new(vec3(96.5, 46.0, 96.5));
        // Dragón a ~3 del jugador (dentro del alcance 4).
        mgr.spawn_at(MobKind::EnderDragon, vec3(99.5, 46.0, 96.5));
        mgr.tick(&mut w, &mut p, &noon(), &mut drops, &crate::weather::Fx::default());
        assert_eq!(p.health, 14, "daño 6 por contacto (10 wiki × 60 %)");
        assert!(p.vel.y > 0.0, "empuje vertical grande");
    }

    #[test]
    fn apply_damage_no_retira_al_jefe() {
        // Dragón/cristal con vida <= 0 NO se retiran en apply_damage:
        // su muerte (explosión/santuario/bedrock) la resuelve el paso
        // especial del siguiente tick con acceso al mundo.
        let mut mgr = MobManager::new(191);
        let mut drops = DropManager::new();
        let did = mgr.spawn_at(MobKind::EnderDragon, vec3(100.5, 50.0, 100.5));
        let died = mgr.hit_mob(did, 250, Vec3::ZERO, &mut drops, 0);
        assert!(!died, "apply_damage NO retira al dragón");
        assert_eq!(mgr.count_kind(MobKind::EnderDragon), 1);
        assert!(mgr.get(did).unwrap().health <= 0);
        assert_eq!(
            mgr.dragon_health(),
            None,
            "un dragón muerto no cuenta como vivo"
        );
        // El cristal también: sin knockback (estacionario).
        let cid = mgr.spawn_at(MobKind::EndCrystal, vec3(100.5, 52.0, 100.5));
        mgr.hit_mob(cid, 999, vec3(5.0, 0.0, 0.0), &mut drops, 0);
        assert_eq!(mgr.mobs[mgr.find(cid).unwrap()].vel.x, 0.0, "sin knockback");
    }

    #[test]
    fn sync_end_crystals_desde_voxels() {
        // Persistencia de cristales SIN campo propio: la celda sobre el
        // remate de bedrock de un pilar NO es bedrock ⟺ cristal vivo.
        // generate_end_decor deja las celdas en AIR → 8 cristales; al
        // morir uno su celda pasa a BEDROCK → el re-sync da 7.
        let mut w = World::new_end(WORLD_SEED);
        w.generate_end_decor(w.seed());
        let cells = w.end_pillar_crystal_cells(w.seed());
        assert!(!cells.is_empty(), "pilares con celdas de cristal");
        let mut mgr = MobManager::new(193);
        let mut drops = DropManager::new();
        let mut p = Player::new(vec3(10.0, 60.0, 10.0)); // lejos de todo.
        mgr.sync_end_crystals(&w);
        assert_eq!(
            mgr.count_kind(MobKind::EndCrystal),
            cells.len(),
            "un cristal por celda no-bedrock"
        );
        // Matar el cristal de la primera celda.
        let (cx, cy, cz) = cells[0];
        let cid = mgr
            .mobs()
            .iter()
            .find(|m| {
                m.kind == MobKind::EndCrystal
                    && (m.pos.x.floor() as i32, m.pos.y.floor() as i32, m.pos.z.floor() as i32)
                        == (cx, cy, cz)
            })
            .expect("cristal de la celda 0")
            .id;
        mgr.hit_mob(cid, 999, Vec3::ZERO, &mut drops, 0);
        mgr.tick(&mut w, &mut p, &noon(), &mut drops, &crate::weather::Fx::default());
        assert_eq!(w.get(cx, cy, cz), blocks::BEDROCK, "celda → bedrock");
        assert_eq!(
            mgr.count_kind(MobKind::EndCrystal),
            cells.len() - 1,
            "uno menos"
        );
        // Re-sync idempotente desde los voxels.
        mgr.sync_end_crystals(&w);
        assert_eq!(
            mgr.count_kind(MobKind::EndCrystal),
            cells.len() - 1,
            "la celda bedrock no recrea cristal"
        );
    }

    #[test]
    fn remove_foreign_end_conserva_jefes() {
        // Fase 14C: el End CONSERVA Enderman + Ender Dragon + End
        // Crystal; el Overworld retira dragón y cristal (son del End)
        // pero conserva al Enderman.
        let gy = 30.0;
        let mut mgr = MobManager::new(197);
        mgr.spawn_at(MobKind::Enderman, vec3(96.5, gy, 96.5));
        mgr.spawn_at(MobKind::EnderDragon, vec3(94.5, gy, 96.5));
        mgr.spawn_at(MobKind::EndCrystal, vec3(92.5, gy, 96.5));
        mgr.spawn_at(MobKind::Zombie, vec3(90.5, gy, 96.5));
        mgr.remove_foreign(crate::world::Dim::End);
        assert_eq!(mgr.len(), 3, "End conserva los tres del End");
        assert!(mgr
            .mobs()
            .iter()
            .all(|m| matches!(
                m.kind,
                MobKind::Enderman | MobKind::EnderDragon | MobKind::EndCrystal
            )));
        let mut mgr2 = MobManager::new(199);
        mgr2.spawn_at(MobKind::EnderDragon, vec3(96.5, gy, 96.5));
        mgr2.spawn_at(MobKind::EndCrystal, vec3(94.5, gy, 96.5));
        mgr2.spawn_at(MobKind::Enderman, vec3(92.5, gy, 96.5));
        mgr2.remove_foreign(crate::world::Dim::Overworld);
        assert_eq!(mgr2.len(), 1, "Overworld: solo el Enderman");
        assert_eq!(mgr2.mobs()[0].kind, MobKind::Enderman);
    }

    // -- Fase 15C (wiki Splash Potion 2011) ---------------------------

    #[test]
    fn fase15c_splash_fisica_impacto_y_auto_salpicadura() {
        // Wiki Splash Potion: "may be thrown as a weapon" — el
        // proyectil cae con gravedad y ESTALLA al impactar un bloque.
        // "Splash Effect Potions will affect the player if they are
        // within its radius" — el lanzador se salpica a sí mismo.
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(501);
        let mut drops = DropManager::new();
        mgr.spawn_splash(
            vec3(p.pos.x, p.pos.y + 3.0, p.pos.z),
            vec3(0.0, -1.0, 0.0),
            items::SPLASH_POISON,
        );
        assert_eq!(mgr.splashes().len(), 1);
        let mut ticks = 0;
        for _ in 0..40 {
            if mgr.splashes().is_empty() {
                break;
            }
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
            ticks += 1;
        }
        assert!(mgr.splashes().is_empty(), "la splash impacta y estalla");
        assert!(ticks > 0 && ticks < 40, "estallido rápido (ticks={})", ticks);
        // Auto-salpicadura fiel: el jugador (a ~1.9 del impacto) está
        // en el radio 5 → veneno con caída de duración (< 900).
        let (_, rem) = p.effects.poison.expect("el jugador se salpica");
        assert!(rem < 900, "caída de duración: {}", rem);
        assert!(rem > 400, "a 1.9 bloques la caída es moderada: {}", rem);
    }

    #[test]
    fn fase15c_splash_radio_y_caída_de_duración() {
        // Wiki Trivia: "The effects of Splash potions travel roughly
        // five blocks from the place it lands" ... "the duration
        // shortening the further away an entity is from the center".
        let w = test_world();
        let mut p = test_player(&w);
        let mut mgr = MobManager::new(502);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96) as f32 + 1.0;
        let center = vec3(96.5, gy + 2.0, 96.5);
        let zh = MobKind::Zombie.stats().height;
        // (a) CENTRO: su centro coincide con el impacto → duración ~plena.
        let m0 = mgr.spawn_at(MobKind::Zombie, center - vec3(0.0, zh * 0.5, 0.0));
        // (b) BORDE (~4.5): mult = 1 − 0.75·0.9 = 0.325 → ~292 ticks.
        let m1 = mgr.spawn_at(MobKind::Zombie, center + vec3(4.5, -zh * 0.5, 0.0));
        // (c) FUERA (~7): sin efecto.
        let m2 = mgr.spawn_at(MobKind::Zombie, center + vec3(7.0, -zh * 0.5, 0.0));
        mgr.splash_burst(center, items::SPLASH_POISON, &w, &mut p, &mut drops);
        let health_of = |mgr: &MobManager, id: u32| {
            mgr.mobs().iter().find(|m| m.id == id).unwrap().health
        };
        let poison_of = |mgr: &MobManager, id: u32| {
            mgr.mobs()
                .iter()
                .find(|m| m.id == id)
                .unwrap()
                .effects
                .remaining(crate::potions::Effect::Poison)
        };
        let z_health = MobKind::Zombie.stats().health;
        assert_eq!(poison_of(&mgr, m0), 900, "centro: duración plena");
        let r1 = poison_of(&mgr, m1);
        assert!(
            (280..=300).contains(&r1),
            "borde ~292 ticks (falloff): {}",
            r1
        );
        assert_eq!(poison_of(&mgr, m2), 0, "fuera del radio 5: sin efecto");
        // Empujón: el mob del centro recibe el impulso vertical pleno.
        let v0 = mgr.mobs().iter().find(|m| m.id == m0).unwrap().vel.y;
        assert!(v0 > 3.0, "empujón vertical en el centro: {}", v0);
        // Los mobs siguen vivos (el veneno aún no ha pulsado).
        assert_eq!(health_of(&mgr, m0), z_health);
        // El jugador (a 1.1 del centro) también se salpica.
        assert!(p.effects.poison.is_some());
    }

    #[test]
    fn fase15c_resistentes_se_curan_del_veneno() {
        // Wiki Splash Potion 2011, tabla "Mob Effects": "Healed by
        // Poison: Slime, Spiders" + "Healed by Poison & Instant Harm:
        // Skeletons, Zombie Pigmen, Zombies". El Slime no existe en el
        // clon. Cada pulso de veneno (+1 daño) CURA 1 HP a las
        // resistentes (tope de especie).
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon(); // las arañas no arden al sol.
        let mut mgr = MobManager::new(503);
        let mut drops = DropManager::new();
        // Alturas POR COLUMNA (clear_spawn_area solo nivela 3x3).
        let g94 = w.height_at(94, 94) as f32 + 1.0;
        let g90 = w.height_at(90, 90) as f32 + 1.0;
        // Araña: a mediodía (sin interferencia de burning).
        let spider = mgr.spawn_at(MobKind::Spider, vec3(94.5, g94, 94.5));
        mgr.mobs.iter_mut().find(|m| m.id == spider).unwrap().health = 8;
        mgr.mobs
            .iter_mut()
            .find(|m| m.id == spider)
            .unwrap()
            .effects
            .apply(crate::potions::Effect::Poison, 1, 900);
        for _ in 0..40 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        let h = mgr.mobs().iter().find(|m| m.id == spider).unwrap().health;
        assert_eq!(h, 10, "araña: 2 pulsos de veneno = +2 HP (8→10)");
        // No-muertos: a medianoche (sin burning que interfiera).
        let t2 = night();
        for &kind in &[MobKind::Zombie, MobKind::Skeleton, MobKind::ZombiePigman] {
            let id = mgr.spawn_at(kind, vec3(90.5, g90, 90.5));
            mgr.mobs.iter_mut().find(|m| m.id == id).unwrap().health = 8;
            mgr.mobs
                .iter_mut()
                .find(|m| m.id == id)
                .unwrap()
                .effects
                .apply(crate::potions::Effect::Poison, 1, 900);
            for _ in 0..40 {
                mgr.tick(&mut w, &mut p, &t2, &mut drops, &crate::weather::Fx::default());
            }
            let h = mgr.mobs().iter().find(|m| m.id == id).unwrap().health;
            assert_eq!(h, 10, "{}: curada del veneno (8→10)", kind.name());
        }
    }

    #[test]
    fn fase15c_muerte_por_veneno_suelta_drops_y_orbes() {
        // La splash SIEMPRE la lanza el jugador → by_player = true →
        // la muerte por veneno suelta loot + orbes de XP como
        // cualquier muerte por jugador (ROADMAP 15C §4). El pollo es
        // NO resistente al veneno y suelta 1 pollo crudo GARANTIZADO
        // (wiki Chicken) + 1-3 XP: aserciones deterministas.
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = night(); // sin burning.
        let mut mgr = MobManager::new(504);
        let mut drops = DropManager::new();
        let g94 = w.height_at(94, 94) as f32 + 1.0;
        let id = mgr.spawn_at(MobKind::Chicken, vec3(94.5, g94, 94.5));
        mgr.mobs.iter_mut().find(|m| m.id == id).unwrap().health = 2;
        let ch = MobKind::Chicken.stats().height;
        let cc = vec3(94.5, g94 + ch * 0.5, 94.5);
        mgr.splash_burst(cc, items::SPLASH_POISON, &w, &mut p, &mut drops);
        // Atribución al jugador (los efectos la ponen).
        assert!(mgr.mobs().iter().find(|m| m.id == id).unwrap().by_player);
        // El veneno pule a los 20 ticks: 2 HP mueren en el pulso 2.
        for _ in 0..60 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        assert!(
            mgr.mobs().iter().all(|m| m.id != id),
            "el pollo muere por el veneno"
        );
        assert!(
            drops
                .drops
                .iter()
                .any(|d| d.item == items::RAW_CHICKEN),
            "suelta 1 pollo crudo (garantizado, wiki Chicken)"
        );
        assert!(
            !mgr.xp.orbs.is_empty(),
            "orbes de XP (muerte atribuida al jugador)"
        );
    }

    #[test]
    fn fase15c_dragón_y_cristal_inmunes() {
        // Simplificación documentada (ROADMAP 15C §4): el dragón y el
        // EndCrystal son inmunes a los efectos y al empujón de una
        // splash (el cristal tampoco se mueve, como apply_damage).
        let w = test_world();
        let mut p = test_player(&w);
        let mut mgr = MobManager::new(505);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96) as f32 + 1.0;
        let d = mgr.spawn_at(MobKind::EnderDragon, vec3(96.5, gy + 4.0, 96.5));
        let c = mgr.spawn_at(MobKind::EndCrystal, vec3(97.5, gy + 1.0, 96.5));
        mgr.splash_burst(
            vec3(96.5, gy + 1.0, 96.5),
            items::SPLASH_POISON,
            &w,
            &mut p,
            &mut drops,
        );
        let dm = mgr.mobs().iter().find(|m| m.id == d).unwrap();
        assert!(dm.effects.is_empty(), "el dragón no recibe efectos");
        assert_eq!(dm.vel.y, 0.0, "el dragón no recibe empujón");
        let cm = mgr.mobs().iter().find(|m| m.id == c).unwrap();
        assert!(cm.effects.is_empty(), "el cristal no recibe efectos");
    }

    #[test]
    fn fase15c_empujón_sin_daño() {
        // "Splash potions can do minor explosive pushing damage" SIN
        // daño ("does not seem to harm ... in Creative Mode"): impulso
        // alejándose del impacto + sube al jugador. Una splash SIN
        // efecto (Awkward) solo empuja.
        let w = test_world();
        let mut p = test_player(&w);
        let mut mgr = MobManager::new(506);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96) as f32 + 1.0;
        p.pos = vec3(96.5, gy + 1.0, 96.5);
        p.vel = vec3(0.0, 0.0, 0.0);
        let g98 = w.height_at(98, 96) as f32 + 1.0;
        let pig = mgr.spawn_at(MobKind::Pig, vec3(98.0, g98, 96.5));
        let pig_x0 = 98.0f32;
        mgr.splash_burst(
            vec3(96.5, gy, 96.5),
            items::SPLASH_AWKWARD,
            &w,
            &mut p,
            &mut drops,
        );
        assert!(p.vel.y > 0.0, "el jugador es empujado hacia arriba");
        assert_eq!(p.effects.remaining(crate::potions::Effect::Poison), 0);
        let m = mgr.mobs().iter().find(|m| m.id == pig).unwrap();
        assert!(m.vel.y > 0.0, "el cerdo es empujado hacia arriba");
        assert!(m.pos.x > pig_x0, "el cerdo se aleja del impacto (+X)");
        // SIN daño: ni el jugador ni el cerdo pierden vida.
        assert_eq!(p.health, 20);
        assert_eq!(m.health, MobKind::Pig.stats().health);
    }

    #[test]
    fn fase15c_splash_caduca_sin_estallar() {
        // Fuera de vida útil (SPLASH_MAX_AGE) la splash desaparece SIN
        // estallar (no hay efectos ni empujón).
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(507);
        let mut drops = DropManager::new();
        mgr.spawn_splash(
            vec3(p.pos.x, p.pos.y + 3.0, p.pos.z),
            vec3(0.0, 1.0, 0.0),
            items::SPLASH_POISON,
        );
        mgr.splashes[0].age = SPLASH_MAX_AGE - 1;
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert!(mgr.splashes().is_empty(), "caduca a los MAX_AGE ticks");
        assert!(
            p.effects.poison.is_none(),
            "no estalla: el jugador no se salpica"
        );
    }

    // -------------------------------------------------------------------
    // Fase 16D (wiki Slime / Slimeball, rev 2011-11-20 congelada en
    // .wiki_research/). JavaRandom y la fórmula de slime chunks se
    // VERIFICARON contra OpenJDK real (vectores empíricos, java 25).
    // -------------------------------------------------------------------

    /// Plataforma plana de STONE a una altura común h sobre
    /// [x0..=x1]×[z0..=z1] (aire hasta el techo de cada columna);
    /// devuelve h (los pies se apoyan en h + 1). Determinismo: el
    /// terreno natural puede bloquear derivaciones de prueba.
    fn platform(w: &mut World, x0: i32, x1: i32, z0: i32, z1: i32) -> i32 {
        let mut h = i32::MAX;
        for x in x0..=x1 {
            for z in z0..=z1 {
                h = h.min(w.height_at(x as usize, z as usize));
            }
        }
        for x in x0..=x1 {
            for z in z0..=z1 {
                let top = w.height_at(x as usize, z as usize);
                for y in (h + 1)..=(top + 2) {
                    w.set(x, y, z, blocks::AIR);
                }
                w.set(x, h, z, blocks::STONE);
            }
        }
        h
    }

    #[test]
    fn java_random_fiel_a_openjdk() {
        // Vectores empíricos de OpenJDK 25 (java.util.Random):
        //   new Random(0).nextInt(10)    -> 0 8 9 7 5 3 1 1 9 4
        //   new Random(1337).nextInt(10) -> 1 4 9 2 9
        //   new Random(0).nextInt(8)     -> 5 6 1 4 5 (rama pot-2)
        let mut r = JavaRandom::new(0);
        let v: Vec<i32> = (0..10).map(|_| r.next_int(10)).collect();
        assert_eq!(v, vec![0, 8, 9, 7, 5, 3, 1, 1, 9, 4]);
        let mut r = JavaRandom::new(1337);
        let v: Vec<i32> = (0..5).map(|_| r.next_int(10)).collect();
        assert_eq!(v, vec![1, 4, 9, 2, 9]);
        // Rama de potencia de 2 (bound & (bound - 1) == 0):
        let mut r = JavaRandom::new(0);
        let v: Vec<i32> = (0..5).map(|_| r.next_int(8)).collect();
        assert_eq!(v, vec![5, 6, 1, 4, 5]);
        let mut r4 = JavaRandom::new(0);
        assert_eq!(r4.next_int(4), 2);
        let mut r2 = JavaRandom::new(0);
        assert_eq!(r2.next_int(2), 1);
        // Rango siempre [0, bound):
        for bound in [2, 3, 10, 51] {
            let mut r = JavaRandom::new(1337);
            for _ in 0..200 {
                let v = r.next_int(bound);
                assert!((0..bound).contains(&v), "bound {} -> {}", bound, v);
            }
        }
    }

    #[test]
    fn slime_chunks_fieles_a_la_wiki() {
        // Fórmula Java de la wiki Slime 2011, verificada contra
        // OpenJDK: semilla 1337 (WORLD_SEED), chunks 0..11 (el mundo
        // del clon es 192x192 -> 12x12 chunks).
        let expected: Vec<(i32, i32)> = vec![
            (1, 10),
            (2, 1),
            (2, 3),
            (3, 9),
            (5, 0),
            (5, 3),
            (5, 4),
            (6, 3),
            (6, 10),
            (7, 5),
            (8, 0),
            (8, 8),
            (8, 11),
            (10, 0),
            (11, 6),
        ];
        let mut found = Vec::new();
        for cx in 0..12 {
            for cz in 0..12 {
                if is_slime_chunk(1337, cx, cz) {
                    found.push((cx, cz));
                }
            }
        }
        assert_eq!(found, expected, "chunks de slime (15/144 ≈ 10.4%)");
        // Densidad global verificada en Java: 409/4096 ≈ 9.985%.
        let mut n = 0;
        for cx in 0..64 {
            for cz in 0..64 {
                if is_slime_chunk(1337, cx, cz) {
                    n += 1;
                }
            }
        }
        assert_eq!(n, 409, "densidad ~10% (wiki Slime)");
    }

    #[test]
    fn slime_stats_y_kind_fieles_a_la_wiki() {
        // Wiki Slime (infobox + galería): vida 1/4/16/32 y daño 0/2/4/10
        // por tamaño (Tiny/Small/Big/Huge); "Tiny slimes deal no
        // direct damage"; lados 0.6/1.2/2.4/4.8; velocidad 3.6/3.0/2.4/1.8.
        let table: [(u8, i32, i32, f32, f32); 4] = [
            (0, 1, 0, 0.6, 3.6),
            (1, 4, 2, 1.2, 3.0),
            (2, 16, 4, 2.4, 2.4),
            (3, 32, 10, 4.8, 1.8),
        ];
        for (size, hp, dmg, side, spd) in table {
            let st = slime_stats(size);
            assert_eq!(st.health, hp, "vida tamaño {}", size);
            assert_eq!(st.contact_damage, dmg, "daño tamaño {}", size);
            assert!((st.width - side).abs() < 1e-4, "lado {}", size);
            assert!((st.height - side).abs() < 1e-4, "altura {}", size);
            assert!((st.speed - spd).abs() < 1e-4, "velocidad {}", size);
            assert!(!st.burns_in_daylight, "el slime NO arde de día");
        }
        // mob_stats despacha + clamp defensivo.
        assert_eq!(mob_stats(MobKind::Slime, 9).health, 32);
        // Kind registrado (Fase 16D: ALL = 16; 22A: + Squid = 17).
        assert_eq!(MobKind::from_token("slime"), Some(MobKind::Slime));
        assert_eq!(MobKind::Slime.name(), "Slime");
        assert!(MobKind::Slime.is_hostile());
        assert_eq!(MobKind::ALL.len(), 17);
        // spawn_at nace BIG (size 2; paralelo del magma grande).
        assert_eq!(MobKind::Slime.stats().health, 16);
    }

    #[test]
    fn slime_se_divide_al_morir_siempre() {
        // Wiki Slime (Splitting): "Since 1.9 prerelease, slimes always
        // split upon death even if they take overkill damage" + "As of
        // Beta 1.9 Pre-release 6, slimes can split into 2 - 4 smaller
        // slimes". Huge -> 2-4 Big -> 2-4 Small -> 2-4 Tiny; Tiny NO.
        let w = test_world();
        let mut mgr = MobManager::new(74);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96) as f32 + 1.0;
        // Huge (32 HP) muere con OVERKILL (1000) -> sigue dividiendo.
        let huge = mgr.spawn_at(MobKind::Slime, vec3(94.5, gy, 96.5));
        assert!(mgr.set_mob_size(huge, 3));
        assert_eq!(mgr.get(huge).unwrap().health, 32);
        assert!(mgr.hit_mob(huge, 1000, Vec3::ZERO, &mut drops, 0));
        let bigs: Vec<_> = mgr
            .mobs()
            .iter()
            .filter(|m| m.kind == MobKind::Slime && m.size == 2)
            .collect();
        assert!((2..=4).contains(&bigs.len()), "Huge -> 2-4 Big");
        for b in &bigs {
            assert_eq!(b.health, 16, "hijo con vida llena");
        }
        assert!(drops.is_empty(), "Big no suelta ítems (sólo se divide)");
        // Big -> 2-4 Small.
        let bid = bigs[0].id;
        assert!(mgr.hit_mob(bid, 100, Vec3::ZERO, &mut drops, 0));
        let smalls: Vec<_> = mgr
            .mobs()
            .iter()
            .filter(|m| m.kind == MobKind::Slime && m.size == 1)
            .collect();
        assert!((2..=4).contains(&smalls.len()), "Big -> 2-4 Small");
        for s in &smalls {
            assert_eq!(s.health, 4, "hijo con vida llena");
        }
        // Small -> 2-4 Tiny.
        let sid = smalls[0].id;
        assert!(mgr.hit_mob(sid, 100, Vec3::ZERO, &mut drops, 0));
        let tinies: Vec<_> = mgr
            .mobs()
            .iter()
            .filter(|m| m.kind == MobKind::Slime && m.size == 0)
            .collect();
        assert!((2..=4).contains(&tinies.len()), "Small -> 2-4 Tiny");
        // Tiny NO se divide (pero suelta 0-2 slimeballs — abajo).
        let tid = tinies[0].id;
        let n_tinies = tinies.len();
        drops.clear();
        assert!(mgr.hit_mob(tid, 100, Vec3::ZERO, &mut drops, 0));
        let tinies2 = mgr
            .mobs()
            .iter()
            .filter(|m| m.kind == MobKind::Slime && m.size == 0)
            .count();
        assert_eq!(tinies2, n_tinies - 1, "Tiny no se divide");
        for d in &drops.drops {
            assert_eq!(d.item, items::SLIMEBALL, "el tiny suelta slimeballs");
            assert!((1..=2).contains(&d.count), "0-2 slimeballs");
        }
    }

    #[test]
    fn slime_drops_tiny_solo_slimeballs() {
        // Wiki Slimeball (infobox): "Slimeballs (0-2) when tiny slime
        // dies"; wiki Slime: "Tiny slimes do not split and drop 0-2
        // slimeballs on death". Los tamaños grandes NO sueltan ítems
        // (sólo se dividen). Sin bonificación de Looting (diseño
        // congelado 16D: la wiki 2011 no la menciona para slimeballs).
        let mut saw_ball = false;
        for seed in 0..40u64 {
            let mut drops = DropManager::new();
            let mut rng = Rng::new(seed);
            MobManager::drop_loot(
                MobKind::Slime,
                0, // Tiny
                false,
                0, // color: irrelevante (no es oveja — Fase 22B).
                vec3(96.5, 24.0, 96.5),
                &mut rng,
                &mut drops,
                3, // looting alto: NO suma (diseño 16D).
                false,
                true,
                false, // golpe no fue flecha de esqueleto (17B).
            );
            for d in &drops.drops {
                assert_eq!(d.item, items::SLIMEBALL);
                assert!((1..=2).contains(&d.count), "0-2 slimeballs");
                saw_ball = true;
            }
            // Tamaños grandes: CERO drops.
            for size in 1..=3u8 {
                drops.clear();
                let mut rng = Rng::new(seed);
                MobManager::drop_loot(
                    MobKind::Slime,
                    size,
                    false,
                    0, // color: irrelevante (no es oveja — Fase 22B).
                    vec3(96.5, 24.0, 96.5),
                    &mut rng,
                    &mut drops,
                    3,
                    false,
                    true,
                    false, // golpe no fue flecha de esqueleto (17B).
                );
                assert!(drops.is_empty(), "tamaño {} no suelta ítems", size);
            }
        }
        assert!(saw_ball, "con 40 semillas cae algún slimeball");
    }

    #[test]
    fn slime_xp_por_tamano() {
        // Wiki Slime (infobox): "exp=Huge: 8, Big: 4, Small: 2, Tiny: 1".
        let mut rng = Rng::new(5);
        assert_eq!(crate::xp::mob_value(MobKind::Slime, 3, &mut rng), 8);
        assert_eq!(crate::xp::mob_value(MobKind::Slime, 2, &mut rng), 4);
        assert_eq!(crate::xp::mob_value(MobKind::Slime, 1, &mut rng), 2);
        assert_eq!(crate::xp::mob_value(MobKind::Slime, 0, &mut rng), 1);
    }

    #[test]
    fn set_mob_size_slime_magma_y_otros() {
        let w = test_world();
        let mut mgr = MobManager::new(75);
        let gy = w.height_at(96, 96) as f32 + 1.0;
        // Slime: 0-3; clamp defensivo.
        let s = mgr.spawn_at(MobKind::Slime, vec3(94.5, gy, 96.5));
        assert!(mgr.set_mob_size(s, 3));
        assert_eq!(mgr.get(s).unwrap().size, 3);
        assert_eq!(mgr.get(s).unwrap().health, 32, "vida del nuevo tamaño");
        assert!(mgr.set_mob_size(s, 9));
        assert_eq!(mgr.get(s).unwrap().size, 3, "clamp a 3");
        // Magma cube: 0-2 (13D).
        let m = mgr.spawn_at(MobKind::MagmaCube, vec3(96.5, gy, 94.5));
        assert!(mgr.set_mob_size(m, 2));
        assert!(mgr.set_mob_size(m, 5));
        assert_eq!(mgr.get(m).unwrap().size, 2, "magma clamp a 2");
        // Otras especies: false.
        let pig = mgr.spawn_at(MobKind::Pig, vec3(98.5, gy, 96.5));
        assert!(!mgr.set_mob_size(pig, 1));
        // Id desconocido: false.
        assert!(!mgr.set_mob_size(9999, 1));
    }

    #[test]
    fn slime_salta_en_pasivo_hacia_su_yaw() {
        // Wiki Slime: "Slimes move by hopping. ... If no player is in
        // range, they will simply hop in a straight line in whatever
        // direction they were left facing." A diferencia del magma
        // (sólo salta provocado), el slime pasivo TAMBIÉN salta.
        let mut w = test_world();
        // Plataforma plana alrededor de (60, 60): la deriva no se
        // bloquea contra el terreno natural.
        let h = platform(&mut w, 52, 68, 52, 68);
        let mut p = test_player(&w); // a ~51 bloques: PASIVO (> 16).
        let t = noon();
        let mut mgr = MobManager::new(76);
        let mut drops = DropManager::new();
        let y = h as f32 + 1.0;
        let id = mgr.spawn_at(MobKind::Slime, vec3(60.5, y, 60.5));
        let i0 = mgr.find(id).unwrap();
        mgr.mobs[i0].yaw = 0.0; // mira a -Z.
        // Tick 1: puesta en el suelo (spawn_at arranca on_ground=false).
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        // Tick 2: salto (suelo + cooldown 0) -> despega.
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        let m = mgr.get(id).unwrap();
        assert!(!m.on_ground, "el slime pasivo también salta");
        assert!(m.vel.y > 0.0, "impulso vertical (SLIME_JUMP_SPEED)");
        // Ticks 3-13: vuelo (~12) + deriva hacia su yaw; aterriza.
        for _ in 0..11 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        let m = mgr.get(id).unwrap();
        assert!(m.on_ground, "aterriza (~12-13 ticks de vuelo)");
        assert!(
            m.pos.z < 60.5 - 0.5,
            "deriva hacia la dirección en la que mira (-Z): z={}",
            m.pos.z
        );
        assert!((m.pos.x - 60.5).abs() < 0.3, "sin deriva lateral");
        // Intervalo pasivo = 40: tras aterrizar NO vuelve a saltar
        // (cooldown > 0 bloquea el salto) hasta bien entrada la cuenta.
        for _ in 0..10 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        let m = mgr.get(id).unwrap();
        assert!(m.on_ground, "sigue en el suelo (cooldown 40)");
    }

    #[test]
    fn slime_provocado_salta_hacia_el_jugador() {
        // Wiki Slime: "They will always hop toward the closest player
        // within 16 blocks (spherical) distance, even if they can't
        // see that player." + "Slimes hop faster when pursuing a
        // player" (intervalo aggro 20 vs pasivo 40).
        let mut w = test_world();
        let h = platform(&mut w, 92, 108, 92, 100);
        let mut p = Player::new(vec3(96.5, h as f32 + 1.0, 96.5));
        let t = noon();
        let mut mgr = MobManager::new(77);
        let mut drops = DropManager::new();
        let y = h as f32 + 1.0;
        // Big a 8 bloques (+X): aggro SIN línea de visión.
        let id = mgr.spawn_at(MobKind::Slime, vec3(104.5, y, 96.5));
        let d0 = (mgr.get(id).unwrap().pos - p.pos).length();
        assert!(d0 <= 16.0 && d0 > 1.0);
        // Tick 22: 2º salto (intervalo aggro 20: el 1º fue el tick 2;
        // spawn_at arranca on_ground=false -> el primer salto es el
        // tick 2).
        for _ in 0..22 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        let m = mgr.get(id).unwrap();
        assert!(!m.on_ground && m.vel.y > 0.0, "2º salto en el tick 22");
        let d1 = (m.pos - p.pos).length();
        assert!(d1 < d0 - 1.0, "hacia el jugador: {} -> {}", d0, d1);
        assert_eq!(p.health, 20, "a ~6 bloques no hay contacto");
    }

    #[test]
    fn slime_tiny_empuje_sin_dano() {
        // Wiki Slime: "Tiny slimes deal no direct damage to the player
        // or other entities, but can push them". El empuje es
        // horizontal HACIA AFUERA del slime y sobreescribe la
        // velocidad (player.push/push_timer — lo consume
        // Player::update; ver test en player.rs).
        let mut w = test_world();
        let h = platform(&mut w, 92, 100, 92, 100);
        let mut p = Player::new(vec3(96.5, h as f32 + 1.0, 96.5));
        let t = noon();
        let mut mgr = MobManager::new(78);
        let mut drops = DropManager::new();
        let y = h as f32 + 1.0;
        // Tiny a 0.4 (+X): solape (hw = 0.6/2 + 0.3 = 0.6).
        let id = mgr.spawn_at(MobKind::Slime, vec3(p.pos.x + 0.4, y, p.pos.z));
        assert!(mgr.set_mob_size(id, 0));
        // Mira a +X (AFUERA del jugador): la deriva del salto lo aleja
        // y el empuje de los ticks de solape queda grabado.
        let i0 = mgr.find(id).unwrap();
        mgr.mobs[i0].yaw = std::f32::consts::FRAC_PI_2;
        for _ in 0..10 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        assert_eq!(p.health, 20, "el Tiny NO daña");
        assert_eq!(p.push_timer, 2, "renovado en el último tick de solape");
        assert!(
            p.push.x < -3.0 && p.push.x.abs() <= 4.0 + 1e-3,
            "empuje hacia -X (afuera del slime): {}",
            p.push.x
        );
        assert_eq!(p.push.z, 0.0);
    }

    #[test]
    fn slime_grande_dano_por_contacto() {
        // Wiki Slime: "The larger slimes cause damage on contact
        // proportional to their size" (Small 2 / Big 4 en Normal).
        // Sin i-frames del clon: ATTACK_COOLDOWN entre golpes.
        let mut w = test_world();
        let h = platform(&mut w, 92, 100, 92, 100);
        let t = noon();
        // Big (daño 4): hw = 2.4/2 + 0.3 = 1.5 -> a 1.0 hay solape.
        let mut p = Player::new(vec3(96.5, h as f32 + 1.0, 96.5));
        let mut mgr = MobManager::new(79);
        let mut drops = DropManager::new();
        let y = h as f32 + 1.0;
        let big = mgr.spawn_at(MobKind::Slime, vec3(p.pos.x + 1.0, y, p.pos.z));
        assert_eq!(mgr.get(big).unwrap().size, 2, "spawn_at nace Big");
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert_eq!(p.health, 18, "Big: daño de contacto 2 (4 wiki × 60 %)");
        // Segundo tick: attack_cooldown -> sin nuevo daño.
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        assert_eq!(p.health, 18, "ATTACK_COOLDOWN entre golpes");
        // Small (daño 2): hw = 1.2/2 + 0.3 = 0.9 -> a 0.5 hay solape.
        let mut p2 = Player::new(vec3(96.5, h as f32 + 1.0, 96.5));
        let mut mgr2 = MobManager::new(80);
        let s1 =
            mgr2.spawn_at(MobKind::Slime, vec3(p2.pos.x + 0.5, y, p2.pos.z));
        assert!(mgr2.set_mob_size(s1, 1));
        mgr2.tick(&mut w, &mut p2, &t, &mut drops, &crate::weather::Fx::default());
        assert_eq!(p2.health, 19, "Small: daño de contacto 1 (2 wiki × 60 %)");
    }

    /// 17-dic-2026 (pedido del usuario): rebalanceo de mobs — velocidad
    /// reducida al 75 %, daño de contacto al 60 % y retroceso horizontal
    /// real al ser golpeados (antes vel.x/z se sumaba pero no se integraba).
    #[test]
    fn rebalanceo_mobs_lentos_menos_dano_y_retroceso() {
        assert_eq!(MOB_SPEED_MULT, 0.75);
        assert_eq!(scaled_contact_damage(5, 0), 3, "zombi 5 → 3");
        assert_eq!(scaled_contact_damage(2, 0), 1, "araña 2 → 1");
        assert_eq!(scaled_contact_damage(3, 0), 2, "blaze 3 → 2");
        assert_eq!(scaled_contact_damage(4, 0), 2, "Big slime 4 → 2");
        assert_eq!(scaled_contact_damage(6, 0), 4, "magma grande 6 → 4");
        assert_eq!(scaled_contact_damage(10, 0), 6, "dragón 10 → 6");
        assert_eq!(scaled_contact_damage(0, 0), 0, "Tiny slime sigue 0");
        assert_eq!(scaled_contact_damage(3, 1), 2, "Fuerza I: (3+1)×60 %=2");

        // Retroceso: un calamar varado (INMÓVIL en tierra: sin deambular
        // que contamine el desplazamiento) golpeado con vel.x=4 retrocede
        // horizontalmente (colisión + fricción) y termina parándose.
        let mut w = test_world();
        let h = platform(&mut w, 92, 100, 92, 100);
        let mut p = Player::new(vec3(90.5, h as f32 + 1.0, 96.5));
        let mut mgr = MobManager::new(779);
        let mut drops = DropManager::new();
        let y = h as f32 + 1.0;
        let id = mgr.spawn_at(MobKind::Squid, vec3(96.5, y, 96.5));
        let x0 = mgr.get(id).unwrap().pos.x;
        let died = mgr.hit_mob(id, 1, vec3(4.0, 0.0, 0.0), &mut drops, 0);
        assert!(!died);
        // 40 ticks (2 s): el retroceso se agota y el mob se detiene.
        for _ in 0..40 {
            mgr.tick(&mut w, &mut p, &noon(), &mut drops, &crate::weather::Fx::default());
        }
        let m = mgr.get(id).expect("vivo");
        let moved = m.pos.x - x0;
        assert!(
            moved > 0.25 && moved < 2.0,
            "retroceso leve en +X (movió {:.2} bloques)",
            moved
        );
        assert_eq!(m.vel.x, 0.0, "la fricción detiene el retroceso");

        // Velocidad: un zombi persiguiendo al jugador avanza como máximo
        // speed × dt × MOB_SPEED_MULT por tick (25 % más lento).
        let mut w2 = test_world();
        let h2 = platform(&mut w2, 92, 102, 92, 100);
        let mut p2 = Player::new(vec3(96.5, h2 as f32 + 1.0, 96.5));
        let mut mgr2 = MobManager::new(780);
        let zid = mgr2.spawn_at(MobKind::Zombie, vec3(100.5, h2 as f32 + 1.0, 96.5));
        let zx0 = mgr2.get(zid).unwrap().pos.x;
        mgr2.tick(&mut w2, &mut p2, &noon(), &mut drops, &crate::weather::Fx::default());
        let zx1 = mgr2.get(zid).unwrap().pos.x;
        let max_step = MobKind::Zombie.stats().speed * TICK_DT * MOB_SPEED_MULT + 1e-3;
        assert!(
            zx1 < zx0 && (zx0 - zx1) <= max_step,
            "zombi lento: avanzó {:.4} (máx {:.4})",
            zx0 - zx1,
            max_step
        );
    }

    #[test]
    fn retroceso_visible_aunque_el_mob_persiga_al_jugador() {
        // Regresión 20-dic-2026: los mobs que persiguen (zombi) cancelaban
        // el knockback con su paso de IA en el mismo tick. Ahora el empujón
        // tiene prioridad mientras dura y se ven ~0.6 bloques de retroceso.
        let mut w = test_world();
        let h = platform(&mut w, 92, 104, 92, 100);
        let mut p = Player::new(vec3(96.5, h as f32 + 1.0, 96.5));
        let mut mgr = MobManager::new(781);
        let mut drops = DropManager::new();
        let y = h as f32 + 1.0;
        let id = mgr.spawn_at(MobKind::Zombie, vec3(98.5, y, 96.5));
        // Un tick persiguiendo (acerca al jugador) y luego el golpe.
        mgr.tick(&mut w, &mut p, &noon(), &mut drops, &crate::weather::Fx::default());
        let before = mgr.get(id).unwrap().pos.x;
        assert!(before < 98.5, "el zombi persigue al jugador");
        let died = mgr.hit_mob(id, 1, vec3(4.0, 0.0, 0.0), &mut drops, 0);
        assert!(!died);
        for _ in 0..6 {
            mgr.tick(&mut w, &mut p, &noon(), &mut drops, &crate::weather::Fx::default());
        }
        let after = mgr.get(id).unwrap().pos.x;
        assert!(
            after > before + 0.35,
            "retroceso visible contra IA de persecución: {:.3} -> {:.3}",
            before,
            after
        );
        // Al agotarse el knockback el zombi vuelve a perseguir.
        for _ in 0..30 {
            mgr.tick(&mut w, &mut p, &noon(), &mut drops, &crate::weather::Fx::default());
        }
        let later = mgr.get(id).unwrap().pos.x;
        assert!(
            later < after,
            "tras el retroceso la IA reanuda la persecución: {:.3} -> {:.3}",
            after,
            later
        );
    }

    #[test]
    fn try_spawn_slime_solo_en_slime_chunks() {
        // Wiki Slime: "Slimes only spawn in certain chunks ... and
        // only below layer 16 (as of 1.9 pre 5 ... up to level 40)" +
        // "any light level" — el gate de luz NO aplica al slime.
        let w = test_world();
        // Chunk (5,3) = bloques 80..95 x 48..63: slime chunk (vector
        // verificado en Java).
        assert!(is_slime_chunk(1337, 5, 3));
        let mut mgr = MobManager::new(81);
        mgr.try_spawn_slime(&w, 88, 56);
        assert_eq!(mgr.mobs().len(), 1, "slime chunk: aparece");
        let m = &mgr.mobs()[0];
        assert_eq!(m.kind, MobKind::Slime);
        assert!(m.size <= 3, "tamaño uniforme 0-3");
        assert_eq!(m.health, slime_stats(m.size).health, "vida llena");
        // Chunk NO slime (6,6): nada.
        assert!(!is_slime_chunk(1337, 6, 6));
        let mut mgr2 = MobManager::new(81);
        mgr2.try_spawn_slime(&w, 100, 100);
        assert!(mgr2.mobs().is_empty(), "chunk no slime: no aparece");
        // y > 40: nada ("Up to level 40"). Torre en el mismo chunk.
        let mut w2 = test_world();
        let h0 = w2.height_at(88, 56);
        for y in (h0 + 1)..=42 {
            w2.set(88, y, 56, blocks::STONE);
        }
        let mut mgr3 = MobManager::new(81);
        mgr3.try_spawn_slime(&w2, 88, 56);
        assert!(mgr3.mobs().is_empty(), "y > 40: no aparece");
    }

    #[test]
    fn spawn_natural_pool_ponderado_slime() {
        // Wiki Slime: "slimes have 90% less chances of being picked
        // for spawning compared to the other 4 hostile mobs"
        // (comparación POR especie): pool 51 -> slime 1/51; cada
        // especie del clon 10/51. INVARIANTE: todo slime natural nace
        // en un slime chunk.
        let mut w = test_world();
        let p = test_player(&w);
        let t = night(); // luz interna 4 <= 7: hostiles de superficie.
        let mut mgr = MobManager::new(82);
        let mut checked = std::collections::HashSet::new();
        let mut slimes = 0usize;
        let mut kinds = [0usize; 5];
        for cycle in 0..6000 {
            mgr.spawn_timer = 0;
            mgr.try_natural_spawn(&mut w, &p, &t, &crate::weather::Fx::default());
            for m in mgr.mobs() {
                match m.kind {
                    MobKind::Zombie => kinds[0] += 1,
                    MobKind::Skeleton => kinds[1] += 1,
                    MobKind::Creeper => kinds[2] += 1,
                    MobKind::Spider => kinds[3] += 1,
                    MobKind::Enderman => kinds[4] += 1,
                    MobKind::Slime => {
                        if checked.insert(m.id) {
                            slimes += 1;
                            let cx = m.pos.x.floor() as i32;
                            let cz = m.pos.z.floor() as i32;
                            assert!(
                                is_slime_chunk(
                                    w.seed() as i64,
                                    cx.div_euclid(16),
                                    cz.div_euclid(16)
                                ),
                                "slime FUERA de slime chunk en ({}, {})",
                                cx,
                                cz
                            );
                        }
                    }
                    _ => {}
                }
            }
            // Purga periódica (conserva slimes ya contados): los topes
            // no secuestran el flujo RNG de las ramas de decisión.
            if cycle % 30 == 29 {
                mgr.mobs.retain(|m| m.kind == MobKind::Slime);
            }
        }
        assert!(slimes >= 1, "con 6000 ciclos aparece algún slime");
        // Las 5 especies clásicas siguen apareciendo (~10/51 cada una).
        for (i, k) in kinds.iter().enumerate() {
            assert!(*k >= 200, "especie {}: {} apariciones", i, k);
        }
    }

    // --- Fase 18B (ROADMAP 18B §3; wiki Milk_Bucket_2011/Cow_2011) ----

    #[test]
    fn fase18b_milk_solo_vacas_e_ilimitado() {
        // Wiki Milk_Bucket_2011: la leche se obtiene de las VACAS y
        // «Cows can be milked an infinite number of times and will
        // always produce milk» — sin estado ni enfriamiento.
        let mut mgr = MobManager::new(181);
        let cow = mgr.spawn_at(MobKind::Cow, vec3(96.5, 23.0, 96.5));
        let pig = mgr.spawn_at(MobKind::Pig, vec3(98.5, 23.0, 98.5));
        assert!(mgr.milk(cow), "la vaca se puede ordeñar");
        // ILIMITADO: otro ordeño inmediato sigue funcionando.
        assert!(mgr.milk(cow));
        assert!(mgr.milk(cow));
        // Otros mobs NO dan leche.
        assert!(!mgr.milk(pig));
        // ID inexistente: false (sin pánico).
        assert!(!mgr.milk(9999));
    }

    /// Fase 18D (ROADMAP 18D §3.1; wiki Saddle_2011): ensillar —
    /// «Saddles cannot be placed on any other mobs»: solo cerdos, no
    /// repetible («cannot be recovered» — no hay des-ensillar) y sin
    /// pánico con ids inexistentes.
    #[test]
    fn fase18d_saddle_solo_cerdos() {
        let mut mgr = MobManager::new(184);
        let pig = mgr.spawn_at(MobKind::Pig, vec3(96.5, 23.0, 96.5));
        let cow = mgr.spawn_at(MobKind::Cow, vec3(98.5, 23.0, 96.5));
        let sheep = mgr.spawn_at(MobKind::Sheep, vec3(100.5, 23.0, 96.5));
        // El cerdo se ensilla.
        assert!(mgr.saddle(pig));
        assert!(mgr.get(pig).unwrap().saddled);
        // No repetible (no hay des-ensillar).
        assert!(!mgr.saddle(pig), "un cerdo ya ensillado no se vuelve a ensillar");
        // Otros mobs rechazan («cannot be placed on any other mobs»).
        assert!(!mgr.saddle(cow));
        assert!(!mgr.saddle(sheep));
        assert!(!mgr.get(cow).unwrap().saddled);
        // ID inexistente: false (sin pánico).
        assert!(!mgr.saddle(9999));
    }

    /// Fase 18D (ROADMAP 18D §3.5; wiki Achievement_2011 «When Pigs
    /// Fly»): «have the pig ... get hurt from fall damage while
    /// riding it» — un cerdo MONTADO que sufre daño por caída encola
    /// `RiddenFallDamage`; una caída SIN montar NO la encola.
    #[test]
    fn fase18d_caida_montada_encola_logro() {
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(185);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96);
        // Cerdo ~11 bloques sobre el suelo: supera SAFE_FALL(3) y
        // sufre daño (wiki Falling; la integración tick a tick da un
        // fall_distance ligeramente menor que la altura continua — el
        // cerdo de 10 HP sobrevive).
        let id = mgr.spawn_at(MobKind::Pig, vec3(94.5, gy as f32 + 12.0, 96.5));
        p.riding_pig = Some(id);
        for _ in 0..80 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
            if mgr.get(id).map_or(false, |m| m.on_ground) {
                break;
            }
        }
        let m = mgr.get(id).expect("el cerdo sobrevive la caída");
        assert!(m.on_ground, "el cerdo aterriza");
        assert!(
            (1..10).contains(&m.health),
            "el cerdo sufre daño por caída pero sobrevive: {} HP",
            m.health
        );
        assert!(
            mgr.achv_events
                .contains(&crate::achievements::AchvEvent::RiddenFallDamage),
            "la caída montada encola When Pigs Fly"
        );
        // La MISMA caída sin montar NO encola el evento.
        let mut mgr2 = MobManager::new(186);
        let mut drops2 = DropManager::new();
        let mut p2 = test_player(&w);
        let id2 = mgr2.spawn_at(MobKind::Pig, vec3(98.5, gy as f32 + 12.0, 96.5));
        for _ in 0..80 {
            mgr2.tick(&mut w, &mut p2, &t, &mut drops2, &crate::weather::Fx::default());
            if mgr2.get(id2).map_or(false, |m| m.on_ground) {
                break;
            }
        }
        assert!(
            (1..10).contains(&mgr2.get(id2).unwrap().health),
            "mismo daño por caída sin montar"
        );
        assert!(
            !mgr2.achv_events
                .contains(&crate::achievements::AchvEvent::RiddenFallDamage),
            "la caída sin montar NO encola el logro"
        );
    }

    // -------------------------------------------------------------------
    // Fase 22A (wiki Squid_2011 congelada en .wiki_research/;
    // ROADMAP 22A §3.1).
    // -------------------------------------------------------------------

    #[test]
    fn fase22a_squid_stats_y_token() {
        // Wiki Squid infobox: health=10 ({{hp|10}} literal), exp
        // 1-3, drops Ink Sacs (0-3). Velocidad 0.10 b/tick = 2.0
        // bloques/s (VALOR RELLENO — la wiki calla la cifra).
        assert_eq!(MobKind::from_token("squid"), Some(MobKind::Squid));
        assert_eq!(MobKind::Squid.name(), "Squid");
        assert!(!MobKind::Squid.is_hostile());
        assert!(MobKind::Squid.is_passive());
        let st = MobKind::Squid.stats();
        assert_eq!(st.health, 10);
        assert_eq!(st.speed, 2.0);
        assert_eq!(st.contact_damage, 0);
        assert!(!st.burns_in_daylight, "no arde al sol (ROADMAP 22A)");
        // El 17º mob del clon.
        assert_eq!(MobKind::ALL.len(), 17);
        assert!(MobKind::ALL.contains(&MobKind::Squid));
    }

    #[test]
    fn fase22a_squid_drops_ink_sacs_y_xp() {
        // Wiki Squid: «drops=Ink Sacs (0-3) upon death» (el 0 es un
        // resultado válido — se comprueba el ítem y el rango).
        let w = test_world();
        let mut mgr = MobManager::new(220);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96) as f32 + 1.0;
        let s = mgr.spawn_at(MobKind::Squid, vec3(94.5, gy, 96.5));
        mgr.kill(s, &mut drops);
        for d in &drops.drops {
            assert_eq!(d.item, items::INK_SAC);
            assert!((1..=3).contains(&d.count), "drop de 1-3 sacos");
        }
        // XP 1-3 (wiki infobox «exp=1 - 3»).
        let mut rng = Rng::new(5);
        for _ in 0..20 {
            let v = crate::xp::mob_value(MobKind::Squid, 2, &mut rng);
            assert!((1..=3).contains(&v), "exp 1-3, fue {}", v);
        }
    }

    #[test]
    fn fase22a_squid_no_cria_ni_se_le_aplica_nada() {
        // Wiki Squid trivia: «Squid are the only Passive mobs that
        // will not breed; squid can't enter "love mode"». Y las
        // interacciones de especie (esquilar/ordeñar/ensillar) no
        // aplican (ROADMAP 22A §3.1: shear/feed/milk/saddle/ride →
        // ERR sobre calamares).
        let w = test_world();
        let mut mgr = MobManager::new(221);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96) as f32 + 1.0;
        let s = mgr.spawn_at(MobKind::Squid, vec3(94.5, gy, 96.5));
        // feed → false (no entra en amor).
        assert!(!mgr.feed(s));
        assert_eq!(mgr.get(s).unwrap().love, 0);
        // shear/milk/saddle → None/false (especie equivocada).
        assert!(mgr.shear(s, &mut drops).is_none());
        assert!(!mgr.milk(s));
        assert!(!mgr.saddle(s));
        // Daño SIN represalia (wiki: «do not deliberately interact
        // with the player, even if attacked»): el calamar pasivo
        // recibe daño pero ESTRUCTURALMENTE nunca contraataca — la
        // rama pasiva no persigue (el flag `provoked` que pone
        // hit_mob no se usa en pasivos; mismo patrón que el cerdo).
        mgr.hit_mob(s, 3, Vec3::ZERO, &mut drops, 0);
        let m = mgr.get(s).unwrap();
        assert_eq!(m.health, 7);
        assert!(m.kind.is_passive(), "el calamar sigue pasivo");
    }

    #[test]
    fn fase22a_squid_spawn_en_agua() {
        // Wiki Squid: «spawn=Any depth water, any light level».
        let mut w = test_world();
        let mut mgr = MobManager::new(222);
        // Pozo artificial 3 celdas de agua en (94, 96) — y ≤ SEA_LEVEL.
        let base = 10;
        assert!(base < crate::world::SEA_LEVEL);
        for y in base..=base + 2 {
            w.set(94, y, 96, blocks::WATER_BASE);
        }
        // Suelo sólido bajo el pozo.
        for y in 0..base {
            w.set(94, y, 96, blocks::STONE);
        }
        mgr.try_spawn_squid(&w, 94, 96);
        assert_eq!(mgr.count_kind(MobKind::Squid), 1);
        let sq = mgr.mobs().iter().find(|m| m.kind == MobKind::Squid).unwrap();
        // Pies en la primera celda de agua con agua encima (de
        // SEA_LEVEL hacia abajo): y = base+1.
        assert!((sq.pos.y - (base as f32 + 1.0)).abs() < 1e-3);
        // Tope propio SQUID_CAP = 10 (VALOR RELLENO).
        for _ in 0..12 {
            mgr.try_spawn_squid(&w, 94, 96);
        }
        assert_eq!(mgr.count_kind(MobKind::Squid), SQUID_CAP);
        // SIN agua → sin spawn (columna rellenada de piedra).
        let mut w2 = test_world();
        let mut mgr2 = MobManager::new(223);
        for y in 1..=crate::world::SEA_LEVEL {
            w2.set(94, y, 96, blocks::STONE);
        }
        mgr2.try_spawn_squid(&w2, 94, 96);
        assert_eq!(mgr2.count_kind(MobKind::Squid), 0);
    }

    #[test]
    fn fase22a_squid_nada_en_agua_yace_en_tierra() {
        // Wiki Squid: «Squid will hover in place and wander around»
        // en agua (Beta 1.3+: 3 dimensiones; flotabilidad NEUTRA) y
        // «become immobile when beached on the land» (la gravedad y
        // el daño por caída sí se aplican). NO se ahoga (el clon no
        // tiene mecánica de ahogo).
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let mut mgr = MobManager::new(224);
        let mut drops = DropManager::new();
        // Piscina 9×9×3 (x 90..98, z 92..100, y 10..12) — ancha
        // suficiente para la deriva de 30 ticks (0.1 b/tick máx).
        let base = 10;
        for y in base..=base + 2 {
            for x in 90..=98 {
                for z in 92..=100 {
                    w.set(x, y, z, blocks::WATER_BASE);
                }
            }
        }
        for y in 0..base {
            for x in 90..=98 {
                for z in 92..=100 {
                    w.set(x, y, z, blocks::STONE);
                }
            }
        }
        let s = mgr.spawn_at(MobKind::Squid, vec3(94.5, base as f32 + 1.0, 96.5));
        for _ in 0..30 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        let m = mgr.get(s).expect("el calamar sigue vivo (no se ahoga)");
        assert_eq!(m.health, 10, "sin ahogo ni daño en agua");
        // Flotabilidad neutra: sigue en la piscina (ni cae al fondo
        // con gravedad ni sale del agua).
        let cell = w.get(
            m.pos.x.floor() as i32,
            m.pos.y.floor() as i32,
            m.pos.z.floor() as i32,
        );
        assert!(blocks::is_water(cell), "el calamar sigue en agua");
        assert!(
            ((base as f32 + 0.2)..=(base as f32 + 2.8)).contains(&m.pos.y),
            "y dentro del pozo: {}",
            m.pos.y
        );
        // En tierra («beached»): IMÓVIL (la deambulación no aplica).
        let mut w2 = test_world();
        let mut p2 = test_player(&w2);
        let mut mgr2 = MobManager::new(225);
        let mut drops2 = DropManager::new();
        let gy = w2.height_at(98, 96) as f32 + 1.0;
        let s2 = mgr2.spawn_at(MobKind::Squid, vec3(98.5, gy, 96.5));
        let (x0, z0) = {
            let m = mgr2.get(s2).unwrap();
            (m.pos.x, m.pos.z)
        };
        for _ in 0..60 {
            mgr2.tick(&mut w2, &mut p2, &t, &mut drops2, &crate::weather::Fx::default());
        }
        let m2 = mgr2.get(s2).expect("el calamar encallado sigue vivo");
        assert!(
            (m2.pos.x - x0).abs() < 1e-3 && (m2.pos.z - z0).abs() < 1e-3,
            "inmóvil en tierra: ({}, {})",
            m2.pos.x,
            m2.pos.z
        );
        assert!(m2.on_ground, "la gravedad lo deja en el suelo");
    }

    /// Fase 22A (ROADMAP 22A §3.3; wiki Cactus_2011: «When any
    /// entity, including players and mobs, touches a cactus, half a
    /// heart of damage is taken»): el contacto del mob hace 1 HP cada
    /// 10 ticks (cadencia vía `hurt_cooldown`), SIN knockback y SIN
    /// provocación. Usa un CALAMAR varado (en tierra es IMÓVIL — la
    /// deambulación solo ocurre en agua, fase 22A — así la cadencia
    /// no se contamina con movimientos).
    #[test]
    fn fase22a_cactus_mob() {
        let mut w = test_world();
        // Plataforma en y=40 (x 90..96, z 90..96) + SAND/cactus en
        // (93,·,93): el cactus ocupa la celda de los pies del mob.
        for x in 90..=96 {
            for z in 90..=96 {
                w.set(x, 39, z, blocks::STONE);
            }
        }
        w.set(93, 39, 93, blocks::SAND);
        w.set(93, 40, 93, blocks::CACTUS);
        assert_eq!(w.get(93, 40, 93), blocks::CACTUS, "cactus válido");
        let mut p = test_player(&w);
        let t = noon();
        let mut drops = DropManager::new();
        let mut mgr = MobManager::new(301);
        // Calamar PEGADO al cactus: hw = 0.75/2 + TOUCH_EPS = 0.425;
        // pos.x 92.6 → el barrido alcanza la celda 93.
        let s = mgr.spawn_at(MobKind::Squid, vec3(92.6, 40.0, 93.5));
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        let m = mgr.get(s).expect("el calamar sobrevive al primer golpe");
        assert_eq!(m.health, 9, "contacto = 1 HP (medio corazón)");
        assert_eq!(m.hurt_cooldown, 10, "cadencia vía hurt_cooldown");
        assert!(!m.provoked, "el cactus no es un agresor");
        assert!(
            m.vel.x.abs() < 1e-3 && m.vel.z.abs() < 1e-3,
            "SIN knockback"
        );
        // 24 ticks más: daño en los ticks 11 y 21 → 3 HP en total.
        for _ in 0..24 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        let m = mgr.get(s).expect("sigue vivo (10 − 3 = 7 HP)");
        assert_eq!(m.health, 7, "cadencia exacta de 10 ticks");
        // Contraste: una celda lejos = sin contacto.
        let mut w2 = test_world();
        for x in 90..=96 {
            for z in 90..=96 {
                w2.set(x, 39, z, blocks::STONE);
            }
        }
        w2.set(93, 39, 93, blocks::SAND);
        w2.set(93, 40, 93, blocks::CACTUS);
        let mut mgr2 = MobManager::new(302);
        let s2 = mgr2.spawn_at(MobKind::Squid, vec3(91.9, 40.0, 93.5));
        for _ in 0..25 {
            mgr2.tick(&mut w2, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        let m2 = mgr2.get(s2).expect("el calamar intacto");
        assert_eq!(m2.health, 10, "lejos del cactus no hay daño");
    }

    // --- Fase 22B (ROADMAP 22B §3) ----------------------------------

    /// Wiki Sheep_2011 (galería de spawn): la lana natural de las
    /// ovejas es white 81.84% / light gray 5% / gray 5% / black 5% /
    /// brown 3% / pink 0.16%. El roll es 0-9999 INCLUSIVE por oveja.
    #[test]
    fn fase22b_sheep_color_roll_ponderado() {
        let mut rng = Rng::new(2201);
        let mut counts = [0usize; 16];
        let n = 20000;
        for _ in 0..n {
            let c = sheep_color_roll(&mut rng) as usize;
            counts[c] += 1;
        }
        // Solo los 6 colores naturales posibles.
        let seen: Vec<usize> = counts
            .iter()
            .enumerate()
            .filter(|(_, &k)| k > 0)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(seen, vec![0, 6, 7, 8, 12, 15], "colores naturales");
        // white 81.84% (margen amplio: ±7 puntos).
        let white = counts[0] as f32 / n as f32;
        assert!(
            (0.748..0.888).contains(&white),
            "white {}% fuera de rango",
            white * 100.0
        );
        // light gray / gray / black 5% cada uno (±2.5 puntos).
        for &c in &[8usize, 7, 15] {
            let p = counts[c] as f32 / n as f32;
            assert!(
                (0.025..0.075).contains(&p),
                "color {} al {}% (esperado 5%)",
                c,
                p * 100.0
            );
        }
        // brown 3% (±1.5), pink 0.16% (<1% con margen).
        let brown = counts[12] as f32 / n as f32;
        assert!((0.015..0.045).contains(&brown), "brown {}%", brown * 100.0);
        assert!(counts[6] < n / 100, "pink {} < 1%", counts[6]);
    }

    /// Wiki Dye_2011/Sheep_2011: los 16 tintes → data value de lana.
    #[test]
    fn fase22b_dye_color_map() {
        assert_eq!(dye_color(items::INK_SAC), Some(15));
        assert_eq!(dye_color(items::ROSE_RED), Some(14));
        assert_eq!(dye_color(items::CACTUS_GREEN), Some(13));
        assert_eq!(dye_color(items::COCOA_BEANS), Some(12));
        assert_eq!(dye_color(items::LAPIS), Some(11));
        assert_eq!(dye_color(items::PURPLE_DYE), Some(10));
        assert_eq!(dye_color(items::CYAN_DYE), Some(9));
        assert_eq!(dye_color(items::LIGHT_GRAY_DYE), Some(8));
        assert_eq!(dye_color(items::GRAY_DYE), Some(7));
        assert_eq!(dye_color(items::PINK_DYE), Some(6));
        assert_eq!(dye_color(items::LIME_DYE), Some(5));
        assert_eq!(dye_color(items::DANDELION_YELLOW), Some(4));
        assert_eq!(dye_color(items::LIGHT_BLUE_DYE), Some(3));
        assert_eq!(dye_color(items::MAGENTA_DYE), Some(2));
        assert_eq!(dye_color(items::ORANGE_DYE), Some(1));
        assert_eq!(dye_color(items::BONE_MEAL), Some(0));
        // No-tintes: None.
        assert_eq!(dye_color(blocks::WOOL as u16), None);
        assert_eq!(dye_color(items::WHEAT), None);
        assert_eq!(dye_color(0), None);
    }

    /// Color (data value) → ítem de lana: 0 → blanca (24); c ≥ 1 →
    /// 318 + (c − 1).
    #[test]
    fn fase22b_wool_item_for_color() {
        assert_eq!(wool_item_for_color(0), blocks::WOOL as u16);
        assert_eq!(wool_item_for_color(1), items::ORANGE_WOOL);
        assert_eq!(wool_item_for_color(15), items::BLACK_WOOL);
        for c in 1..=15u8 {
            let it = wool_item_for_color(c);
            assert!((items::ORANGE_WOOL..=items::BLACK_WOOL).contains(&it));
        }
    }

    /// Wiki Sheep_2011: «The colour can be changed by right-clicking
    /// the sheep with a dye ... before shearing» — pintar solo ovejas
    /// NO esquiladas; repintar sin «bleach»; no-ovejas no pintan.
    #[test]
    fn fase22b_paint_oveja() {
        let w = test_world();
        let mut mgr = MobManager::new(2202);
        let gy = w.height_at(96, 96) as f32 + 1.0;
        let s = mgr.spawn_at(MobKind::Sheep, vec3(94.5, gy, 96.5));
        // Oveja nueva: blanca (spawn_at genérico).
        assert_eq!(mgr.get(s).unwrap().color, 0);
        // Pintar de rosa → 6.
        assert_eq!(mgr.paint(s, items::PINK_DYE), Some(6));
        assert_eq!(mgr.get(s).unwrap().color, 6);
        // Repintar SIN «bleach» → funciona.
        assert_eq!(mgr.paint(s, items::INK_SAC), Some(15));
        assert_eq!(mgr.get(s).unwrap().color, 15);
        // Bone meal → blanca de nuevo (0).
        assert_eq!(mgr.paint(s, items::BONE_MEAL), Some(0));
        // Esquilada: NO se puede pintar (wiki: «before shearing»).
        let mut drops = DropManager::new();
        assert!(mgr.shear(s, &mut drops).is_some());
        assert_eq!(mgr.paint(s, items::ROSE_RED), None);
        assert_eq!(mgr.get(s).unwrap().color, 0, "el color no cambió");
        // No-oveja: paint no-op.
        let c = mgr.spawn_at(MobKind::Cow, vec3(95.5, gy, 96.5));
        assert_eq!(mgr.paint(c, items::PINK_DYE), None);
        // Ítem que no es tinte: None.
        let s2 = mgr.spawn_at(MobKind::Sheep, vec3(96.5, gy, 96.5));
        assert_eq!(mgr.paint(s2, items::WHEAT), None);
        // Id inexistente: None.
        assert_eq!(mgr.paint(9999, items::PINK_DYE), None);
    }

    /// Wiki Shears_2011: el esquilmado suelta 2-4 de lana DEL COLOR
    /// de la oveja (ROADMAP 22B §3.2).
    #[test]
    fn fase22b_shear_suelta_lana_de_color() {
        let w = test_world();
        let mut mgr = MobManager::new(2203);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96) as f32 + 1.0;
        // Oveja rosa (6) → lana rosa (323).
        let s = mgr.spawn_at(MobKind::Sheep, vec3(94.5, gy, 96.5));
        mgr.paint(s, items::PINK_DYE);
        let n = mgr.shear(s, &mut drops).expect("se esquila");
        assert!((2..=4).contains(&n), "2-4 de lana, fue {}", n);
        assert_eq!(drops.drops[0].item, items::PINK_WOOL);
        assert_eq!(drops.drops[0].count, n);
        // Oveja blanca → lana blanca (24).
        drops.clear();
        let s2 = mgr.spawn_at(MobKind::Sheep, vec3(95.5, gy, 96.5));
        let n2 = mgr.shear(s2, &mut drops).expect("se esquila");
        assert_eq!(drops.drops[0].item, blocks::WOOL as u16);
        assert!((2..=4).contains(&n2));
    }

    /// Wiki Sheep_2011: la oveja muerta suelta 1 de lana de SU color
    /// (si no está esquilada). ROADMAP 22B §3.2.
    #[test]
    fn fase22b_muerte_suelta_lana_de_color() {
        let w = test_world();
        let mut mgr = MobManager::new(2204);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96) as f32 + 1.0;
        // Oveja negra (15) → 1 lana negra (332).
        let s = mgr.spawn_at(MobKind::Sheep, vec3(94.5, gy, 96.5));
        mgr.paint(s, items::INK_SAC);
        mgr.kill(s, &mut drops);
        assert_eq!(drops.len(), 1, "1 sola entidad de drop");
        assert_eq!(drops.drops[0].item, items::BLACK_WOOL);
        assert_eq!(drops.drops[0].count, 1, "la lana no crece con nada");
        // Esquilada: NO suelta lana.
        drops.clear();
        let s2 = mgr.spawn_at(MobKind::Sheep, vec3(95.5, gy, 96.5));
        mgr.paint(s2, items::LIME_DYE);
        mgr.shear(s2, &mut drops);
        drops.clear();
        mgr.kill(s2, &mut drops);
        assert_eq!(drops.len(), 0, "esquilada no suelta lana");
    }

    /// Wiki Breeding (1.0): la cría oveja hereda el color de UN
    /// padre al azar (moneda 50/50; ROADMAP 22B §3.1).
    #[test]
    fn fase22b_cria_hereda_color() {
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = noon();
        let gy = w.height_at(96, 96) as f32 + 1.0;
        let mut vistos = std::collections::BTreeSet::new();
        // Varias semillas: el bebé siempre hereda de {rosa, negra}.
        for seed in 0..8u64 {
            let mut mgr = MobManager::new(3000 + seed);
            let mut drops = DropManager::new();
            let a = mgr.spawn_at(MobKind::Sheep, vec3(94.5, gy, 96.5));
            let b = mgr.spawn_at(MobKind::Sheep, vec3(95.2, gy, 96.5));
            mgr.paint(a, items::PINK_DYE);
            mgr.paint(b, items::INK_SAC);
            assert!(mgr.feed(a) && mgr.feed(b));
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
            assert_eq!(mgr.count_kind(MobKind::Sheep), 3, "nace un bebé");
            let baby = mgr
                .mobs
                .iter()
                .find(|m| m.baby)
                .expect("hay un bebé");
            assert!(
                baby.color == 6 || baby.color == 15,
                "semilla {}: el bebé heredó {}",
                seed,
                baby.color
            );
            vistos.insert(baby.color);
        }
        // Con 8 semillas deben verse los dos colores (50/50).
        assert_eq!(vistos.len(), 2, "herencia 50/50 de ambos padres");
    }

    /// roll_sheep_color aplica el roll natural a la oveja (lo usan el
    /// spawn_group y el verbo IA `mob spawn`).
    #[test]
    fn fase22b_roll_sheep_color_spawn() {
        let w = test_world();
        let mut mgr = MobManager::new(2205);
        let gy = w.height_at(96, 96) as f32 + 1.0;
        let s = mgr.spawn_at(MobKind::Sheep, vec3(94.5, gy, 96.5));
        // spawn_at genérico nace blanca; el roll la tiñe.
        assert_eq!(mgr.get(s).unwrap().color, 0);
        mgr.roll_sheep_color(s);
        let c = mgr.get(s).unwrap().color;
        assert!([0, 6, 7, 8, 12, 15].contains(&c), "color {}", c);
        // Id inexistente: no-op sin pánico.
        mgr.roll_sheep_color(9999);
        // Mob que no es oveja: también no-op (el campo queda 0).
        let c2 = mgr.spawn_at(MobKind::Pig, vec3(95.5, gy, 96.5));
        mgr.roll_sheep_color(c2);
        assert_eq!(mgr.get(c2).unwrap().color, 0);
    }
    // -- Mejora 2: dificultad (spawns/daño) y pociones nuevas ---------

    #[test]
    fn mejora2_dificultad_dano_de_mobs_y_peaceful_sin_spawns() {
        use crate::difficulty::Difficulty;
        // Daño de contacto de un zombi (5 → 3 con el rebalanceo 60%) según
        // dificultad: Fácil 1, Normal 3, Difícil 4, Pacífico 0.
        let contact = scaled_contact_damage(5, 0);
        assert_eq!(Difficulty::Easy.scale_mob_damage(contact), 1);
        assert_eq!(Difficulty::Normal.scale_mob_damage(contact), 3);
        assert_eq!(Difficulty::Hard.scale_mob_damage(contact), 4);
        assert_eq!(Difficulty::Peaceful.scale_mob_damage(contact), 0);
        // Pacífico: el spawn natural nocturno no genera hostiles (sí
        // pasivos); en Normal sí aparecen hostiles de noche.
        let mut w = test_world();
        let mut p = test_player(&w);
        let t = night();
        let mut mgr = MobManager::new(601);
        let mut drops = DropManager::new();
        p.difficulty = Difficulty::Peaceful;
        for _ in 0..1500 {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        assert_eq!(mgr.count_hostile(), 0, "Pacífico no genera hostiles");
        // El daño de mob en Pacífico es nulo (aunque exista un hostil).
        let z = mgr.spawn_at(MobKind::Zombie, p.pos + vec3(1.0, 0.0, 0.0));
        mgr.hit_mob(z, 999, Vec3::ZERO, &mut drops, 0); // limpiar
        let mut mgr2 = MobManager::new(602);
        let mut p2 = test_player(&w);
        p2.difficulty = Difficulty::Peaceful;
        let _ = mgr2.spawn_at(MobKind::Zombie, p2.pos + vec3(1.0, 0.0, 0.0));
        for _ in 0..40 {
            mgr2.tick(&mut w, &mut p2, &t, &mut drops, &crate::weather::Fx::default());
        }
        assert_eq!(p2.health, 20, "Pacífico: sin daño de mobs");
        p2.difficulty = Difficulty::Hard;
        for _ in 0..40 {
            mgr2.tick(&mut w, &mut p2, &t, &mut drops, &crate::weather::Fx::default());
        }
        assert!(p2.health < 20, "Difícil: el zombi daña ({})", p2.health);
    }

    #[test]
    fn mejora2_splash_harming_dana_jugador_y_mobs() {
        let w = test_world();
        let mut p = test_player(&w);
        let mut mgr = MobManager::new(603);
        let mut drops = DropManager::new();
        let gy = w.height_at(96, 96) as f32 + 1.0;
        let center = vec3(96.5, gy + 2.0, 96.5);
        let zp = p.pos + vec3(0.5, 0.0, 0.0);
        let pig = mgr.spawn_at(MobKind::Pig, zp.clone());
        let zombie = mgr.spawn_at(MobKind::Zombie, center + vec3(1.0, -1.0, 0.0));
        let pig_hp = MobKind::Pig.stats().health;
        let z_hp = MobKind::Zombie.stats().health;
        mgr.splash_burst(center, items::SPLASH_HARMING, &w, &mut p, &mut drops);
        assert_eq!(p.health, 20 - 6, "Harming I al jugador: -6 HP");
        assert_eq!(
            mgr.mobs().iter().find(|m| m.id == pig).unwrap().health,
            pig_hp - 6,
            "Harming I al cerdo: -6"
        );
        assert_eq!(
            mgr.mobs().iter().find(|m| m.id == zombie).unwrap().health,
            z_hp - 6,
            "Harming I al zombi: -6"
        );
        // Harming II (12) mata al cerdo (10 HP) y suelta drops/XP.
        let pig2 = mgr.spawn_at(MobKind::Pig, zp);
        mgr.splash_burst(center, items::SPLASH_HARMING_II, &w, &mut p, &mut drops);
        assert!(mgr.mobs().iter().all(|m| m.id != pig2), "Harming II mata al cerdo");
        assert!(drops.drops.iter().any(|d| d.item == items::RAW_PORKCHOP), "suelta chuleta");
        // Creativo: el jugador no recibe daño.
        p.set_mode(crate::player::GameMode::Creative);
        p.health = 20;
        mgr.splash_burst(center, items::SPLASH_HARMING_II, &w, &mut p, &mut drops);
        assert_eq!(p.health, 20, "creativo invulnerable a Harming");
    }

    #[test]
    fn mejora2_splash_slowness_weakness_fire_resistance() {
        use crate::potions::Effect;
        let w = test_world();
        let mut p = test_player(&w);
        let mut mgr = MobManager::new(604);
        let mut drops = DropManager::new();
        let center = p.pos + vec3(0.5, 1.0, 0.0);
        mgr.splash_burst(center, items::SPLASH_SLOWNESS, &w, &mut p, &mut drops);
        assert!(p.effects.slowness.is_some(), "Slowness aplicada");
        assert!(p.effects.speed_mult() < 1.0);
        mgr.splash_burst(center, items::SPLASH_WEAKNESS, &w, &mut p, &mut drops);
        assert!(p.effects.weakness.is_some(), "Weakness aplicada");
        assert_eq!(p.effects.weakness_penalty(), 4);
        mgr.splash_burst(center, items::SPLASH_FIRE_RESISTANCE, &w, &mut p, &mut drops);
        assert!(p.effects.fire_resistant(), "Fire Resistance aplicada");
        assert_eq!(p.effects.remaining(Effect::FireResistance) > 0, true);
        // Un zombi dentro del radio recibe los efectos temporales.
        let z = mgr.spawn_at(MobKind::Zombie, center + vec3(0.5, -1.0, 0.0));
        mgr.splash_burst(center, items::SPLASH_SLOWNESS, &w, &mut p, &mut drops);
        assert!(mgr.mobs().iter().find(|m| m.id == z).unwrap().effects.slowness.is_some());
    }

    #[test]
    fn mobs_render_pose_interpolates_and_snaps_teleports() {
        let mut mgr = MobManager::new(900);
        let id = mgr.spawn_at(MobKind::Pig, vec3(10.0, 20.0, 10.0));
        let i = mgr.find(id).unwrap();
        let m = &mut mgr.mobs[i];
        m.prev_pos = vec3(10.0, 20.0, 10.0);
        m.pos = vec3(10.0, 20.0, 12.0);
        m.prev_yaw = 3.0;
        m.yaw = -3.0;
        let (p0, y0) = m.pose_at(0.0);
        assert!((p0.z - 10.0).abs() < 1e-5, "alpha 0 = prev_pos");
        assert!((y0 - 3.0).abs() < 1e-5);
        let (p5, y5) = m.pose_at(0.5);
        assert!((p5.z - 11.0).abs() < 1e-5, "alpha 0.5 = punto medio");
        // 3.0 → −3.0 por el arco corto pasa por π (no por 0).
        assert!(y5 > 3.1 && y5 < 3.19, "yaw interpola arco corto: {}", y5);
        let (p1, _) = m.pose_at(1.0);
        assert!((p1.z - 12.0).abs() < 1e-5, "alpha 1 = pos");
        // Un teleport (salto > INTERP_SNAP_DIST) no se interpola.
        m.prev_pos = vec3(0.0, 20.0, 0.0);
        m.pos = vec3(50.0, 20.0, 50.0);
        let (ps, _) = m.pose_at(0.5);
        assert_eq!(ps, m.pos, "teleport se dibuja directo");
        // Sin animación de daño no hay intensidad.
        assert_eq!(m.hurt_amount(0.0), 0.0);
    }

    #[test]
    fn mobs_hit_adds_hurt_animation_and_smooth_knockback() {
        let mut w = test_world();
        let h = platform(&mut w, 92, 100, 92, 100);
        let mut p = test_player(&w);
        let mut mgr = MobManager::new(901);
        let mut drops = DropManager::new();
        let t = noon();
        let y = h as f32 + 1.0;
        let id = mgr.spawn_at(MobKind::Squid, vec3(96.5, y, 96.5));
        let x0 = mgr.get(id).unwrap().pos.x;
        let died = mgr.hit_mob(id, 1, vec3(4.0, 0.0, 0.0), &mut drops, 0);
        assert!(!died);
        {
            let m = mgr.get(id).unwrap();
            assert_eq!(m.hurt_anim, HURT_ANIM_TICKS, "golpe activa animación");
            assert!((m.hurt_amount(0.0) - 1.0).abs() < 1e-5);
            assert!((m.hurt_dir.x - 1.0).abs() < 1e-4, "dirección del empuje");
            assert_eq!(m.hurt_dir.y, 0.0);
        }
        mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        let m = mgr.get(id).unwrap();
        assert_eq!(m.hurt_anim, HURT_ANIM_TICKS - 1, "la animación decae");
        assert!(m.vel.x > 0.0, "velocidad horizontal de retroceso");
        assert!(m.pos.x > x0, "el golpe lo empuja hacia atrás");
        let (mid, _) = m.pose_at(0.5);
        assert!(
            mid.x > x0 && mid.x < m.pos.x,
            "pose interpolada entre prev y pos ({:.3}..{:.3})",
            x0,
            m.pos.x
        );
        let moved = m.pos.x - x0;
        // `update` con dt = medio tick no simula otro tick, pero expone
        // alpha=0.5 para que el render quede a medio camino.
        mgr.update(
            0.025,
            &mut w,
            &mut p,
            &t,
            &mut drops,
            &crate::weather::Fx::default(),
        );
        assert!((mgr.interp_alpha() - 0.5).abs() < 1e-4, "alpha 0.5");
        assert!(moved > 0.05, "retroceso visible: {moved}");
        for _ in 0..HURT_ANIM_TICKS {
            mgr.tick(&mut w, &mut p, &t, &mut drops, &crate::weather::Fx::default());
        }
        let m = mgr.get(id).expect("sigue vivo");
        assert_eq!(m.hurt_anim, 0, "la animación termina");
        assert_eq!(m.hurt_amount(0.0), 0.0);
    }

}
