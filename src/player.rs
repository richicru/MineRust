//! Jugador en primera persona: movimiento con colisión AABB contra voxels
//! (con sub-pasos para evitar tunneling), cámara FPS con yaw/pitch, modo vuelo
//! y raycast DDA (Amanatides & Woo) para seleccionar el bloque apuntado.

use macroquad::math::{vec2, vec3, Vec2, IVec3, Vec3};

use crate::blocks::{
    door_is_open, fence_gate_is_open, is_door, is_lava, is_slab_single, is_solid, is_stair,
    is_water, trapdoor_face, trapdoor_is_open, AIR, FENCE, FENCE_GATE, LADDER, SOUL_SAND,
    TRAPDOOR,
};
use crate::difficulty::Difficulty;
use crate::world::World;

/// Altura de los ojos sentado DENTRO de una vagoneta (la caja de la
/// vagoneta mide 0.7 de alto y su hueco interior queda bajo el borde;
/// la cámara baja para mirar desde dentro como en Minecraft).
pub const CART_EYE_HEIGHT: f32 = 0.95;

/// Semiancho de la caja del jugador (0.6 de ancho total).
pub const HALF_WIDTH: f32 = 0.3;
/// Altura del jugador.
pub const HEIGHT: f32 = 1.8;
/// Altura de los ojos respecto a los pies.
pub const EYE_HEIGHT: f32 = 1.62;
/// Altura de los ojos agachado (sigilo; se baja la cámara).
pub const SNEAK_EYE_HEIGHT: f32 = 1.54;
/// Multiplicador de velocidad caminando agachado (≈30 % de la velocidad).
pub const SNEAK_SPEED_MULT: f32 = 0.3;

const GRAVITY: f32 = 32.0;
const JUMP_SPEED: f32 = 9.0;
const WALK_SPEED: f32 = 4.3;
const SPRINT_SPEED: f32 = 7.0;
const FLY_SPEED: f32 = 12.0;
const MAX_FALL: f32 = 50.0;
/// Fase 21A (wiki Ladder_2011 «How ladders work»; ROADMAP 21A §3.2):
/// velocidad de trepado (subir/bajar) en m/s. VALOR RELLENO — la wiki
/// no da cifra (≈ 0.15 bloques/tick, la velocidad de escalera real de
/// 1.0). También es el TOPE de descenso («maximum downward speed is
/// reduced to a descending ladder speed»).
const CLIMB_SPEED: f32 = 3.0;
/// Alcance de interacción (rotura/colocación) en bloques.
pub const REACH: f32 = 5.0;
/// Sensibilidad del ratón (radianes por píxel lógico).
pub const MOUSE_SENS: f32 = 0.0022;
/// Límite de pitch (±89º).
const MAX_PITCH: f32 = 89.0_f32.to_radians();
/// Vida máxima del jugador: 20 HP = 10 corazones (wiki Health).
pub const MAX_HEALTH: i32 = 20;
/// Distancia de caída segura en bloques: a partir de ahí el daño por caída
/// es ⌊caída − 3⌋ HP (1 HP por bloque extra; wiki Damage § Fall damage).
pub const SAFE_FALL: f32 = 3.0;
/// Aire máximo bajo el agua (Fase 11): 300 ticks = 15 segundos — la barra
/// de burbujas de wiki Water 2011 ("an air gauge ... 15 seconds"). Agotado,
/// empieza el ahogo (2 HP/s; wiki Damage).
pub const MAX_AIR: u16 = 300;
/// Segundos que dura el fuego tras tocar la lava (Fase 11; wiki Fire 2011:
/// el fuego quema 1 HP/s hasta que el agua lo apaga). Se renueva mientras
/// el jugador toca lava.
pub const BURN_SECONDS: f32 = 10.0;
/// Bloques de caída seguros por cada nivel de profundidad de agua al
/// aterrizar (wiki Water 2011: el agua amortigua la caída; con 3 niveles
/// de agua se sobrevive a cualquier caída del mundo: 16×3 = 48 ≥ la caída
/// máxima posible). La lava NO amortigua (wiki Lava: "Unlike water, lava
/// does not stop a player's fall").
pub const FALL_CUSHION_PER_DEPTH: f32 = 16.0;

/// Modos de juego (wiki Game mode; introducidos en Beta 1.8, presentes en
/// Java 1.0.0 junto con el hardcore).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GameMode {
    /// Supervivencia: vida activa, daño por caída, sin vuelo.
    Survival,
    /// Creativo: invulnerable al daño, vuelo libre, bloques infinitos y
    /// rotura instantánea.
    Creative,
}

impl GameMode {
    /// Nombre para la interfaz y el reporte de estado de la IA.
    pub fn name(self) -> &'static str {
        match self {
            GameMode::Survival => "Survival",
            GameMode::Creative => "Creative",
        }
    }

    /// El otro modo (para la tecla de conmutación).
    pub fn other(self) -> GameMode {
        match self {
            GameMode::Survival => GameMode::Creative,
            GameMode::Creative => GameMode::Survival,
        }
    }

    /// Valor serializado en el archivo de guardado.
    pub fn to_u8(self) -> u8 {
        match self {
            GameMode::Survival => 0,
            GameMode::Creative => 1,
        }
    }

    /// Reconstruye el modo desde su valor serializado.
    pub fn from_u8(v: u8) -> Option<GameMode> {
        match v {
            0 => Some(GameMode::Survival),
            1 => Some(GameMode::Creative),
            _ => None,
        }
    }

    /// Resuelve un token de comando: "survival"/"s"/"0" o
    /// "creative"/"c"/"1" (case-insensitive, sin espacios).
    pub fn from_token(tok: &str) -> Option<GameMode> {
        match crate::ai::normalize_name(tok).as_str() {
            "survival" | "s" | "0" => Some(GameMode::Survival),
            "creative" | "c" | "1" => Some(GameMode::Creative),
            _ => None,
        }
    }
}

/// Delta de ratón en píxeles (convención de pantalla: x derecha +, y abajo +)
/// a partir de dos lecturas consecutivas de [`macroquad::prelude::mouse_position`].
///
/// ¿Por qué no usar `mouse_delta_position()` de macroquad? Porque con el
/// cursor capturado (`set_cursor_grab`) macroquad 0.4 solo actualiza la
/// posición con los deltas "raw" de XInput2/Wayland, y descarta el
/// movimiento absoluto; en algunos entornos (Xvfb, compositores sin XI2,
/// eventos sintéticos) los raw nunca llegan y la cámara muere. Midiendo nos
///otros el delta de `mouse_position()` frame a frame funcionamos en ambos
/// modos:
///
/// - **Sin grab**: `mouse_position()` es la posición absoluta del puntero en
///   la ventana; al entrar/salir de ella se descarta el salto (si no, la
///   cámara daría la vuelta al reentrar).
/// - **Con grab**: la posición se acumula sin límite (deltas raw); los
///   límites de ventana no aplican, solo el guarda de teleporte.
///
/// El resultado va directo a [`Player::look`] (que ya espera "y abajo +").
pub fn mouse_delta_px(prev: Vec2, cur: Vec2, screen: Vec2, grabbed: bool) -> Vec2 {
    if !grabbed {
        // `mouse_position()` es (0,0) hasta el primer MotionNotify: el
        // primer delta real sería basura desde la esquina. Se descarta.
        if prev.x == 0.0 && prev.y == 0.0 {
            return vec2(0.0, 0.0);
        }
        // Posición absoluta: ignorar transiciones de entrada/salida de ventana.
        let inside = |p: Vec2| {
            p.x >= -1.0 && p.y >= -1.0 && p.x <= screen.x + 1.0 && p.y <= screen.y + 1.0
        };
        if !inside(prev) || !inside(cur) {
            return vec2(0.0, 0.0);
        }
    }
    let d = cur - prev;
    // Guarda de teleporte: un salto mayor que 2x la pantalla no es un
    // movimiento de ratón real (cambio de DPI, evento sintético, etc.).
    let max = screen.x.max(screen.y) * 2.0;
    if d.x.abs() > max || d.y.abs() > max {
        return vec2(0.0, 0.0);
    }
    d
}

/// Resultado del raycast: bloque apuntado y la celda vacía adyacente.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RayHit {
    pub block: IVec3,
    pub adjacent: IVec3,
}

/// Tipo de daño para los encantamientos de armadura (mejora 2): las
/// protecciones elementales sólo reducen su tipo; Protection reduce todo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DamageKind {
    Generic,
    Fire,
    Blast,
    Projectile,
    Fall,
}

pub struct Player {
    /// Posición de los pies (centro de la base).
    pub pos: Vec3,
    pub vel: Vec3,
    /// Fase 16D (wiki Slime): empuje horizontal del Tiny slime —
    /// SOBRESCRIBE vel.x/z mientras `push_timer > 0` (no
    /// acumulativa; el clon no tiene knockback). Transitorio: NO se
    /// persiste (como los mobs).
    pub push: Vec3,
    /// Ticks restantes del empuje del Tiny (lo renueva el mob tick
    /// mientras dura el solape; decae solo).
    pub push_timer: u32,
    /// Segundos restantes de retroceso por golpe (PvP/daño recibido):
    /// mientras > 0 `update` conserva y amortigua vel.x/z en vez de
    /// sustituirlas por la intención de movimiento. Transitorio: NO se
    /// persiste (como push/push_timer).
    pub knockback_time: f32,
    /// Rotación alrededor de Y (0 = mira hacia -Z; crece hacia la derecha).
    pub yaw: f32,
    /// Rotación arriba/abajo (positivo = mira arriba).
    pub pitch: f32,
    pub on_ground: bool,
    pub flying: bool,
    /// ¿Agachado (sigilo) este frame? Mantener Ctrl sin volar.
    pub sneaking: bool,
    /// ¿Esprintando realmente este frame? (Shift con movimiento, sin
    /// sigilo/vuelo/escalera/agua). Se envía por red para la animación
    /// de brazos/piernas de los jugadores remotos.
    pub sprinting: bool,
    /// Vida actual en HP (0..=MAX_HEALTH).
    pub health: i32,
    /// Acumulado de bloques caídos desde el último despegue (daño por caída).
    pub fall_distance: f32,
    /// True si la vida llegó a 0 (pantalla de muerte hasta respawn).
    pub dead: bool,
    /// Modo de juego (wiki Game mode): supervivencia o creativo.
    pub mode: GameMode,
    /// Dificultad del mundo (mejora 2; wiki Difficulty). Por defecto
    /// Normal (compatibilidad con guardados previos). Se persiste (v23).
    pub difficulty: Difficulty,
    /// Agotamiento acumulado por daño recibido (Fase 9; wiki Exhaustion:
    /// en 1.0 recibir daño acumula 0.3 por instancia). El bucle principal
    /// lo drena hacia [`crate::food::FoodState`] cada frame; `damage()` lo
    /// acumula para que la hambruna (que se aplica fuera de `damage()`) no
    /// lo influya.
    pub dmg_exhaustion: f32,
    /// Aire restante bajo el agua (Fase 11; wiki Water): 0..=MAX_AIR.
    /// Los ojos bajo el agua lo drenan a 20 ticks/s; fuera se recarga al
    /// instante. A 0 empieza el ahogo.
    pub air: u16,
    /// Segundos de fuego restantes (Fase 11; wiki Fire): 0 = no arde. Se
    /// activa al tocar lava y se apaga con agua (o con el cubo de agua en
    /// los pies, ver main.rs).
    pub burning: f32,
    /// Resto fraccional del drenaje de aire (ticks no enteros).
    air_frac: f32,
    /// Acumuladores de daño periódico (fracciones de segundo): ahogo,
    /// lava, fuego y cactus (Fase 22A). No se guardan.
    drown_acc: f32,
    lava_acc: f32,
    burn_acc: f32,
    /// Segundos acumulados en contacto con un cactus (Fase 22A): el
    /// daño cae cada 0.5 s (10 ticks). No se guarda.
    cactus_acc: f32,
    /// ID de la vagoneta que el jugador está montando (Fase 12B; wiki
    /// Minecart: se monta con clic derecho y se desmonta con otro).
    /// None = a pie. La posición del jugador sigue a la vagoneta.
    pub riding_cart: Option<u32>,
    /// ID del cerdo ENSILLADO que el jugador está montando (Fase 18D;
    /// wiki Saddle_2011: «allows the player to ride them by
    /// right-clicking the saddle ... the pig's movement cannot be
    /// controlled by the Player»). None = a pie. RUNTIME — NO se
    /// persiste (mismo trato que mobs/bobber): se limpia al
    /// cargar/crear mundo y al cruzar dimensión.
    pub riding_pig: Option<u32>,
    /// Puntos de experiencia (Fase 15A; wiki Experience): el nivel y
    /// el progreso se DERIVAN de este total con E(n) = 7n(n+1)/2. Se
    /// persiste (save v15). Los orbes del mundo NO se persisten
    /// (mismo trato que los mobs, decisión ROADMAP 15A).
    pub xp: u32,
    /// Efectos de poción activos (Fase 15B; wiki Potion): velocidad,
    /// veneno, regeneración y fuerza. Se persisten (save v16) y se
    /// LIMPIAN al morir (vanilla los borra al respawn — decisión
    /// documentada en ROADMAP 15B §5).
    pub effects: crate::potions::PotionEffects,
    /// Carga del arco (Fase 16A; wiki Bow: "Holding right-click will
    /// pull back the string and send the arrow flying faster/farther
    /// when released"): ticks mantenido el clic derecho
    /// (0..=`crate::mobs::BOW_CHARGE_MAX`). Mientras > 0 el jugador
    /// se mueve al 30% (wiki: "the player will be forced to move at
    /// sneak speed"; el clon no tiene sigilo → aproximación
    /// documentada). NO se persiste (transitorio como el swing).
    pub bow_charge: u32,
    /// Armadura equipada (Fase 16B; wiki Armor 2011 rev 207052 +
    /// Durability 2011 rev 195994): 4 ranuras en orden
    /// yelmo/cap (0), pechera/tunic (1), pildoras/pants (2), botas
    /// (3). Cada pieza reduce el daño recibido (8% por punto
    /// efectivo, tope 80%) y pierde durabilidad al recibir daño
    /// (= daño base en medios-corazones). Se persiste (save v17).
    pub armor: [crate::inventory::Slot; crate::items::ARMOR_PIECES],
}

impl Player {
    pub fn new(spawn: Vec3) -> Self {
        Player {
            pos: spawn,
            vel: Vec3::ZERO,
            push: Vec3::ZERO,
            push_timer: 0,
            knockback_time: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: false,
            flying: false,
            sneaking: false,
            sprinting: false,
            health: MAX_HEALTH,
            fall_distance: 0.0,
            dead: false,
            mode: GameMode::Survival,
            difficulty: Difficulty::Normal,
            dmg_exhaustion: 0.0,
            air: MAX_AIR,
            burning: 0.0,
            air_frac: 0.0,
            drown_acc: 0.0,
            lava_acc: 0.0,
            burn_acc: 0.0,
            cactus_acc: 0.0,
            riding_cart: None,
            riding_pig: None,
            xp: 0,
            effects: crate::potions::PotionEffects::default(),
            bow_charge: 0,
            armor: [crate::inventory::Slot::EMPTY; crate::items::ARMOR_PIECES],
        }
    }

    // --- Experiencia (Fase 15A; wiki Experience) ---
    // Puntos totales para el nivel n: E(n) = 7n(n+1)/2 (tabla wiki:
    // nivel 9 = 315; trivia wiki: nivel 50 = 8925). El coste de
    // n→n+1 es (n+1)×7.

    /// Puntos totales necesarios para ALCANZAR el nivel `n` (E(n)).
    pub fn xp_for_level(n: u32) -> u64 {
        7 * (n as u64) * (n as u64 + 1) / 2
    }

    /// Nivel actual derivado de los puntos: el mayor n con E(n) ≤ xp.
    pub fn level(&self) -> u32 {
        let xp = self.xp as u64;
        // Cota superior por fórmula cuadrática, ajustada con un bucle.
        let mut n = ((1.0 + 8.0 * xp as f64).sqrt() / 2.0 - 0.5).floor() as i64;
        if n < 0 {
            n = 0;
        }
        while Self::xp_for_level((n + 1) as u32) <= xp {
            n += 1;
        }
        while n > 0 && Self::xp_for_level(n as u32) > xp {
            n -= 1;
        }
        n as u32
    }

    /// Puntos dentro del nivel actual (para la barra del HUD):
    /// xp − E(nivel).
    pub fn xp_into_level(&self) -> u32 {
        let n = self.level();
        (self.xp as u64 - Self::xp_for_level(n)) as u32
    }

    /// Puntos necesarios para el siguiente nivel: coste (nivel+1)×7.
    pub fn xp_to_next(&self) -> u32 {
        7 * (self.level() + 1)
    }

    /// Añade puntos de experiencia (orbes recogidos).
    pub fn add_xp(&mut self, points: u32) {
        self.xp = self.xp.saturating_add(points);
    }

    /// Gasta `levels` niveles de experiencia (wiki Enchanting: "The
    /// enchantment level is the cost ... in experience levels"). Se
    /// implementa el comportamiento INTENDIDO (consumir puntos): el
    /// xp queda en E(nivel−levels), perdiendo el progreso fraccional
    /// dentro del nivel (simplificación documentada — la wiki lista
    /// como BUG de B1.9pre4 que "enchanting only consumes experience
    /// levels, not the experience itself"). Devuelve false si el
    /// jugador no tiene tantos niveles (no gasta nada).
    pub fn spend_levels(&mut self, levels: u32) -> bool {
        let n = self.level();
        if n < levels {
            return false;
        }
        self.xp = Self::xp_for_level(n - levels) as u32;
        true
    }

    /// Cambia el modo de juego. Al pasar a supervivencia desde creativo se
    /// cancela el vuelo (el jugador cae); al pasar a creativo se conserva el
    /// estado de vuelo para poder activarlo.
    pub fn set_mode(&mut self, mode: GameMode) {
        self.mode = mode;
        if mode == GameMode::Survival {
            // El vuelo solo existe en creativo: al volver a supervivencia el
            // jugador deja de volar y la gravedad actúa.
            self.flying = false;
            self.vel.y = 0.0;
        }
    }

    /// Aplica daño. Si la vida llega a 0, el jugador muere. En creativo el
    /// jugador es invulnerable: el daño se ignora por completo (wiki Game
    /// mode — Creative: "players are invulnerable to almost all sources of
    /// damage").
    ///
    /// Fase 16B (wiki Armor 2011 + Durability 2011): la armadura
    /// equipada reduce el daño — "Each point of armor reduces the
    /// damage you take by 8%, up to the maximum reduction of 80%" — y
    /// cada pieza pierde durabilidad — "the armor loses durability
    /// equal to the number of half-hearts of the base damage" (1 HP =
    /// 1 medio-corazón; se usa el daño BASE, no el reducido). El daño
    /// reducido se redondea hacia ARRIBA en HP enteros: el ejemplo de
    /// la wiki (caída de 10 HP con set completo → 2 HP) se reproduce
    /// exacto y la armadura nunca anula el daño por completo (con
    /// floor, el daño de 1 HP quedaría en 0 y la armadura haría
    /// inmune al chip — decisión documentada en ROADMAP 16B §5).
    ///
    /// La reducción se calcula en ARITMÉTICA ENTERA EXACTA: con
    /// H = Σ puntos base (en mitades), C = Σ durabilidad actual y
    /// B = Σ durabilidad base, la reducción fraccional es
    /// 0.08×eff = H×C/(25×B) (pues 0.08 = 2/25 y eff = H×C/(2×B)),
    /// luego `reduced = ceil(amount×(25B − H×C) / (25B))`. Evita los
    /// errores de float del `ceil` (0.08×10 → 2.0000000004 → 3 en
    /// vez de 2). Como H ≤ 20 y C ≤ B, el numerador siempre es ≥
    /// 5×B×amount > 0: el daño reducido NUNCA es 0.
    pub fn damage(&mut self, amount: i32) {
        self.damage_kind(amount, DamageKind::Generic);
    }

    /// Núcleo de daño con tipo (mejora 2: encantamientos de armadura).
    /// Mantiene exactamente la fórmula de armadura de la Fase 16B cuando
    /// no hay EPF de encantamiento; si lo hay, aplica después la
    /// reducción de 4% por EPF (tope 20 → 80%, wiki Enchanting) con
    /// redondeo hacia arriba, de modo que un golpe positivo nunca queda
    /// en 0.
    fn damage_kind(&mut self, amount: i32, kind: DamageKind) {
        if self.dead || amount <= 0 {
            return;
        }
        if self.mode == GameMode::Creative {
            return;
        }
        // Mejora 2: Resistencia al fuego (inmune a fuego/lava/ardiendo).
        if kind == DamageKind::Fire && self.effects.fire_resistant() {
            return;
        }
        // Estadísticas de armadura ANTES del desgaste (la pieza que se
        // rompe con este golpe aún absorbe este golpe).
        let (halves, cur, base) = self.armor_stats();
        let armor_reduced = if base == 0 {
            amount
        } else {
            let num = (amount as i64) * (25 * base - halves * cur) as i64;
            let den = 25i64 * base as i64;
            // ceil(num/den) con num ≥ 0 y den > 0.
            ((num + den - 1) / den) as i32
        };
        let epf = self.enchant_epf(kind);
        let reduced = if epf == 0 {
            armor_reduced
        } else {
            let num = armor_reduced as i64 * (100 - 4 * epf as i64);
            (((num + 99) / 100) as i32).max(1)
        };
        // Desgaste: cada pieza equipada pierde `amount` de durabilidad;
        // la que llega a 0 SE ROMPE (wiki Durability: "the amount of
        // damage that can be absorbed before the armour is destroyed").
        self.wear_armor(amount);
        self.health = (self.health - reduced).max(0);
        // Fase 9 (wiki Exhaustion): recibir daño acumula agotamiento
        // (0.3 por instancia en 1.0). El bucle lo drena a `FoodState`.
        self.dmg_exhaustion += crate::food::EXH_DAMAGE;
        if self.health == 0 {
            self.dead = true;
        }
    }

    /// EPF (Enchantment Protection Factor) de armadura para un tipo de
    /// daño (wiki Enchanting): Protection +1/nivel en todas las piezas;
    /// Fire/Blast/Projectile Protection +2/nivel en su tipo; Feather
    /// Falling +3/nivel sólo en caídas; tope 20 (80%).
    fn enchant_epf(&self, kind: DamageKind) -> u32 {
        use crate::enchant::{
            get, BLAST_PROTECTION, FEATHER_FALLING, FIRE_PROTECTION,
            PROJECTILE_PROTECTION, PROTECTION,
        };
        let mut epf = 0u32;
        for s in self.armor.iter() {
            if s.is_empty() || !crate::items::is_armor(s.item) {
                continue;
            }
            epf += get(s.ench, PROTECTION) as u32;
            match kind {
                DamageKind::Generic => {}
                DamageKind::Fire => {
                    epf += 2 * get(s.ench, FIRE_PROTECTION) as u32;
                }
                DamageKind::Blast => {
                    epf += 2 * get(s.ench, BLAST_PROTECTION) as u32;
                }
                DamageKind::Projectile => {
                    epf += 2 * get(s.ench, PROJECTILE_PROTECTION) as u32;
                }
                DamageKind::Fall => {
                    epf += 3 * get(s.ench, FEATHER_FALLING) as u32;
                }
            }
        }
        epf.min(20)
    }

    /// Nivel de Respiration del yelmo equipado (0 si no hay).
    pub fn respiration_level(&self) -> u8 {
        self.armor
            .iter()
            .filter(|s| !s.is_empty() && crate::items::is_armor(s.item))
            .map(|s| crate::enchant::get(s.ench, crate::enchant::RESPIRATION))
            .max()
            .unwrap_or(0)
    }

    /// ¿Alguna pieza equipada tiene Aqua Affinity?
    pub fn has_aqua_affinity(&self) -> bool {
        self.armor
            .iter()
            .any(|s| !s.is_empty() && crate::items::is_armor(s.item) && crate::enchant::has(s.ench, crate::enchant::AQUA_AFFINITY))
    }

    /// Daño de caída (aplica Feather Falling).
    pub fn damage_fall(&mut self, amount: i32) {
        self.damage_kind(amount, DamageKind::Fall);
    }

    /// Daño de fuego/lava (aplica Fire Protection; sin escala de
    /// dificultad porque es ambiental).
    pub fn damage_fire(&mut self, amount: i32) {
        self.damage_kind(amount, DamageKind::Fire);
    }

    /// Daño de proyectil de mob: escala por dificultad y aplica
    /// Projectile Protection.
    pub fn damage_from_projectile(&mut self, amount: i32) {
        let scaled = self.difficulty.scale_mob_damage(amount);
        if scaled > 0 {
            self.damage_kind(scaled, DamageKind::Projectile);
        }
    }

    /// Daño de explosión de mob: escala por dificultad y aplica Blast
    /// Protection.
    pub fn damage_from_explosion(&mut self, amount: i32) {
        let scaled = self.difficulty.scale_mob_damage(amount);
        if scaled > 0 {
            self.damage_kind(scaled, DamageKind::Blast);
        }
    }

    /// Daño de fuego de mob (bola de fuego): escala por dificultad y
    /// aplica Fire Protection.
    pub fn damage_from_mob_fire(&mut self, amount: i32) {
        let scaled = self.difficulty.scale_mob_damage(amount);
        if scaled > 0 {
            self.damage_kind(scaled, DamageKind::Fire);
        }
    }

    /// Daño infligido por un mob/proyectil/explosión: aplica el    /// Daño infligido por un mob/proyectil/explosión: aplica el
    /// multiplicador de la dificultad antes de la armadura (wiki
    /// Difficulty). En Pacífico los hostiles no dañan.
    pub fn damage_from_mob(&mut self, amount: i32) {
        let scaled = self.difficulty.scale_mob_damage(amount);
        if scaled > 0 {
            self.damage_kind(scaled, DamageKind::Generic);
        }
    }

    /// Daño de hambruna según la dificultad (wiki Hunger § Starvation):
    /// Pacífico no daña; Fácil se detiene en 10 HP; Normal en 1 HP;
    /// Difícil puede matar (baja hasta 0 y marca `dead`). No pasa por
    /// `damage()` (la hambruna no acumula agotamiento ni la reduce la
    /// armadura — comportamiento previo conservado).
    pub fn starve(&mut self, difficulty: Difficulty) {
        if self.dead || self.mode == GameMode::Creative {
            return;
        }
        let floor = match difficulty {
            Difficulty::Peaceful => return,
            Difficulty::Easy => 10,
            Difficulty::Normal => crate::food::STARVE_MIN_HEALTH,
            Difficulty::Hard => 0,
        };
        if self.health > floor {
            self.health -= 1;
            if self.health == 0 {
                self.dead = true;
            }
        }
    }

    /// (Σ puntos base en mitades, Σ durabilidad actual, Σ durabilidad
    /// base) de las piezas equipadas (Fase 16B). Base 0 = sin
    /// armadura válida.
    fn armor_stats(&self) -> (u32, u32, u32) {
        let mut halves = 0u32;
        let mut cur = 0u32;
        let mut base = 0u32;
        for s in self.armor.iter() {
            if s.is_empty() {
                continue;
            }
            if let Some((piece, max_dur)) = crate::items::armor_info(s.item) {
                halves += crate::items::base_armor_points_halves(piece) as u32;
                cur += s.dur as u32;
                base += max_dur as u32;
            }
        }
        (halves, cur, base)
    }

    /// Puntos de armadura EFECTIVOS (Fase 16B; fórmula wiki Durability
    /// 2011): `(Σ pts_base) × (Σ dur_actual) / (Σ dur_base)` sobre las
    /// piezas equipadas, con los puntos base en MITADES (enteros:
    /// yelmo/botas 3, pechera 8, pildoras 6 → 1.5/4/3/1.5 puntos).
    /// El ejemplo de la wiki (pechera "de diamante" dañada —en realidad
    /// 192 de base, la del HIERRO según su propia tabla— con 96
    /// actuales + yelmo de cuero nuevo 34/34) da 5.5×130/226 ≈ 3.16.
    /// Sin piezas = 0.
    pub fn armor_points(&self) -> f32 {
        let (halves, cur, base) = self.armor_stats();
        if base == 0 {
            0.0
        } else {
            (halves * cur) as f32 / (base * 2) as f32
        }
    }

    /// Desgaste de la armadura al recibir `base_damage` de daño (Fase
    /// 16B; wiki Durability 2011): cada pieza equipada pierde
    /// durabilidad igual al daño BASE en medios-corazones (= HP, pues
    /// 1 HP = 1 medio-corazón). Al llegar a 0 la pieza se ROMPE y
    /// desaparece de la ranura.
    fn wear_armor(&mut self, base_damage: i32) {
        let loss = base_damage as u32;
        for s in self.armor.iter_mut() {
            if s.is_empty() {
                continue;
            }
            s.dur = s.dur.saturating_sub(loss as u16);
            if s.dur == 0 {
                *s = crate::inventory::Slot::EMPTY; // pieza rota
            }
        }
    }

    /// Equipa una pieza de armadura (Fase 16B; wiki Armor: las piezas
    /// van a su ranura). Devuelve la pieza ANTERIOR (para el
    /// intercambio de la GUI). `piece`: 0=yelmo, 1=pechera,
    /// 2=pildoras, 3=botas. Si `slot` no es la armadura de `piece`,
    /// no hace nada y devuelve None.
    pub fn equip_armor(
        &mut self,
        piece: u8,
        slot: crate::inventory::Slot,
    ) -> Option<crate::inventory::Slot> {
        let i = piece as usize;
        if i >= self.armor.len() {
            return None;
        }
        if !slot.is_empty()
            && crate::items::armor_info(slot.item).map(|(p, _)| p) != Some(piece)
        {
            return None; // ítem que no es la pieza de esta ranura
        }
        let old = self.armor[i];
        let mut new = slot;
        if !new.is_empty() {
            new.count = 1; // las piezas son únicas (max_stack=1)
        }
        self.armor[i] = new;
        Some(old)
    }

    /// Cura hasta `amount` HP (tope: MAX_HEALTH).
    pub fn heal(&mut self, amount: i32) {
        if self.dead {
            return;
        }
        self.health = (self.health + amount).min(MAX_HEALTH);
    }

    /// Aplica un retroceso horizontal + impulso vertical (golpe PvP). La
    /// dirección `(dir_x, dir_z)` se normaliza; `strength` es la velocidad
    /// horizontal inicial y `up` el impulso vertical mínimo. Creativo y
    /// muertos lo ignoran (mismo criterio que `damage`).
    pub fn knockback(&mut self, dir_x: f32, dir_z: f32, strength: f32, up: f32) {
        if self.dead || self.mode == GameMode::Creative {
            return;
        }
        let len = (dir_x * dir_x + dir_z * dir_z).sqrt();
        if len.is_finite() && len > 1e-4 && strength.is_finite() {
            self.vel.x = dir_x / len * strength;
            self.vel.z = dir_z / len * strength;
        }
        if up.is_finite() && self.vel.y < up {
            self.vel.y = up;
        }
        self.knockback_time = 0.22;
    }

    /// Respawn: vida completa en `spawn`, sin caída acumulada. (El hambre
    /// NO se resetea: la hambruna persiste hasta comer — Fase 9.) El aire
    /// y el fuego tampoco persisten (Fase 11).
    pub fn respawn(&mut self, spawn: Vec3) {
        self.pos = spawn;
        self.vel = Vec3::ZERO;
        self.knockback_time = 0.0;
        self.health = MAX_HEALTH;
        self.fall_distance = 0.0;
        self.dead = false;
        self.flying = false;
        self.sneaking = false;
        // Fase 18D (ROADMAP 18D §3.9): al morir/respawn el jugador
        // baja del cerdo montado (vanilla desmonta al respawn; el
        // cerdo se queda donde estaba y la silla se pierde con él).
        self.riding_pig = None;
        self.dmg_exhaustion = 0.0;
        self.air = MAX_AIR;
        self.burning = 0.0;
        self.air_frac = 0.0;
        self.drown_acc = 0.0;
        self.lava_acc = 0.0;
        self.burn_acc = 0.0;
        // Fase 15B (documentado): al morir/respawn los efectos de
        // poción se pierden (vanilla los borra al morir). El inventario y
        // la armadura equipada los suelta el llamador al morir
        // (`drop_inventory_on_death` / `DropManager`): `respawn` no los
        // toca para no duplicar drops si se invoca directamente.
        self.effects.clear();
    }

    /// Apaga el fuego (Fase 11; wiki Fire: "Fire can be extinguished by
    /// water"). Lo llama el bucle principal al tocar agua o al vaciar un
    /// cubo de agua en los pies.
    pub fn extinguish(&mut self) {
        self.burning = 0.0;
        self.burn_acc = 0.0;
    }

    /// ¿Los ojos del jugador están en una celda de agua? (Fase 11: drenaje
    /// de aire y penalización de minado).
    pub fn eye_in_water(&self, world: &World) -> bool {
        let e = self.eye_pos();
        is_water(world.get(e.x.floor() as i32, e.y.floor() as i32, e.z.floor() as i32))
    }

    /// ¿Alguna celda de la caja del jugador (pies..cabeza) es agua?
    pub fn body_in_water(&self, world: &World) -> bool {
        body_has_fluid(world, self.pos, is_water)
    }

    /// ¿Alguna celda de la caja del jugador (pies..cabeza) es lava?
    pub fn body_in_lava(&self, world: &World) -> bool {
        body_has_fluid(world, self.pos, is_lava)
    }

    /// Multiplicador del TIEMPO de rotura por estar bajo el agua (Fase 11;
    /// wiki Water 2011: minar bajo el agua es 5× más lento y, estando
    /// también en el aire (sin tocar suelo), 25×). 1.0 fuera del agua.
    pub fn mining_time_multiplier(&self, world: &World) -> f32 {
        if !self.eye_in_water(world) {
            return 1.0;
        }
        // Aqua Affinity (mejora 2; wiki Enchanting): minar bajo el agua
        // a velocidad normal.
        if self.has_aqua_affinity() {
            return 1.0;
        }
        if !self.on_ground && !self.flying {
            25.0
        } else {
            5.0
        }
    }

    /// Posición de la cámara (ojos): baja al agacharse (sigilo).
    #[inline]
    pub fn eye_pos(&self) -> Vec3 {
        let h = if self.riding_cart.is_some() {
            CART_EYE_HEIGHT
        } else if self.sneaking {
            SNEAK_EYE_HEIGHT
        } else {
            EYE_HEIGHT
        };
        self.pos + vec3(0.0, h, 0.0)
    }

    /// Vector hacia dónde mira (normalizado).
    pub fn forward(&self) -> Vec3 {
        let cp = self.pitch.cos();
        vec3(self.yaw.sin() * cp, self.pitch.sin(), -self.yaw.cos() * cp).normalize()
    }

    /// Dirección horizontal hacia adelante (para movimiento).
    pub fn horizontal_forward(&self) -> Vec3 {
        vec3(self.yaw.sin(), 0.0, -self.yaw.cos()).normalize()
    }

    /// Dirección horizontal a la derecha.
    pub fn right(&self) -> Vec3 {
        vec3(self.yaw.cos(), 0.0, self.yaw.sin()).normalize()
    }

    /// Aplica el movimiento del ratón. `dx`, `dy` en píxeles (dy positive = abajo).
    pub fn look(&mut self, dx: f32, dy: f32) {
        self.yaw += dx * MOUSE_SENS;
        self.pitch -= dy * MOUSE_SENS;
        self.pitch = self.pitch.clamp(-MAX_PITCH, MAX_PITCH);
        // Normalizar yaw a [-π, π) (válido para deltas enormes).
        use std::f32::consts::{PI, TAU};
        self.yaw = (self.yaw + PI).rem_euclid(TAU) - PI;
    }

    /// Actualiza física y posición.
    /// - `wish`: dirección horizontal de movimiento (normalizada o cero).
    /// - `up`: salto / subir al volar.
    /// - `down`: agacharse / bajar al volar.
    /// - `sprint`: correr.
    pub fn update(
        &mut self,
        world: &World,
        dt: f32,
        wish: Vec3,
        up: bool,
        down: bool,
        sprint: bool,
    ) {
        // Muerto: la física se congela (la pantalla de muerte gestiona
        // el respawn; el bucle principal solo acepta entrada de respawn).
        self.sneaking = false;
        self.sprinting = false;
        if self.dead {
            return;
        }
        // Regla de modo (wiki Game mode): el vuelo solo existe en creativo.
        // Defesa contra estado inconsistente: si alguien marcó flying en
        // supervivencia, se desactiva aquí.
        if self.mode == GameMode::Survival && self.flying {
            self.flying = false;
        }
        let y_before = self.pos.y;
        let was_air = !self.on_ground;

        // Fase 11 (wiki Water/Lava): estado de inmersión del cuerpo.
        let in_water = self.body_in_water(world);
        let in_lava = self.body_in_lava(world);

        // Fase 21A (wiki Ladder_2011 «How ladders work»; ROADMAP 21A
        // §3.2): ¿el jugador está trepando? La mitad inferior solapa una
        // celda LADDER. El vuelo creativo tiene PRIORIDAD (no se trepa
        // volando). En agua, la celda de escalera es bolsa de aire → el
        // trepado MANDA sobre la nado (desviación §3.2).
        let ladder = !self.flying && on_ladder(world, self.pos);

        // Sigilo (mejora 2; Minecraft 1.0): Ctrl sin volar. En escalera
        // Ctrl sigue siendo «bajar» (no agacha). Volar con Ctrl desciende.
        let sneaking = down && !self.flying && !ladder;
        self.sneaking = sneaking;

        // Velocidad horizontal. En el agua la velocidad se reduce (~45%,
        // wiki Water: el agua frena al jugador) y en la lava aún más
        // (~30%, la lava es viscosa).
        let fluid_mul = if in_water {
            0.45
        } else if in_lava {
            0.3
        } else {
            1.0
        };
        // Fase 13C (wiki Soul Sand): "It slows the movement of any player
        // or mob". La wiki 2011 no da cifra; se usa 0.4 (aproximación en
        // la escala del agua 0.45 / lava 0.3 de este clon). Solo cuenta
        // pisar: la celda BAJO los pies (en el aire no se frena).
        let on_soul_sand = world.get(
            self.pos.x.floor() as i32,
            (self.pos.y - 0.05).floor() as i32,
            self.pos.z.floor() as i32,
        ) == SOUL_SAND;
        let soul_mul = if on_soul_sand { 0.4 } else { 1.0 };
        let speed = if self.flying {
            FLY_SPEED
        } else if sneaking {
            WALK_SPEED * SNEAK_SPEED_MULT
        } else if sprint {
            SPRINT_SPEED
        } else {
            WALK_SPEED
        };
        // Fase 15B (wiki Potion of Swiftness: "Increases player's
        // movement, sprinting speed, and jumping length"): ×(1 +
        // 0.2×nivel) — interpretación documentada (la wiki no da
        // cifra). NO aplica en vuelo.
        let potion_mul = if self.flying { 1.0 } else { self.effects.speed_mult() };
        // Fase 16A (wiki Bow): "While the bow is being pulled back, the
        // player will be forced to move at sneak speed" — el clon no
        // tiene sigilo: ×0.3 (aproximación documentada en ROADMAP 16A).
        // Con sigilo ya se camina a velocidad de sigilo (no se multiplica
        // dos veces por llevar el arco cargado).
        let bow_mul = if self.bow_charge > 0 && !sneaking { 0.3 } else { 1.0 };
        let speed = speed * fluid_mul * soul_mul * potion_mul * bow_mul;
        let wish_flat = vec3(wish.x, 0.0, wish.z);
        let wish_norm = if wish_flat.length_squared() > 1e-6 {
            wish_flat.normalize()
        } else {
            Vec3::ZERO
        };
        // Estado REAL de esprintar (para la animación remota): solo si hay
        // movimiento horizontal y no se está agachado/volando/trepando o
        // en fluido.
        self.sprinting = sprint
            && !sneaking
            && !self.flying
            && !ladder
            && !in_water
            && !in_lava
            && wish_norm.length_squared() > 1e-6;
        // Fase 16D (wiki Slime): el empuje del Tiny slime ("can push
        // them") SOBRESCRIBE la velocidad horizontal mientras dure
        // (no acumulativa; el clon no tiene knockback — decisión
        // documentada). El mob tick renueva push/push_timer cada tick
        // de solape; decae solo cuando el jugador escapa.
        // Fase 23 (wiki Ice_2011): el hielo es resbaladizo — la
        // velocidad horizontal se aproxima a la deseada con mucha menos
        // aceleración/fricción que en el resto de superficies, de modo
        // que el jugador se desliza al soltar las teclas.
        let on_ice = crate::blocks::is_ice(world.get(
            self.pos.x.floor() as i32,
            (self.pos.y - 0.05).floor() as i32,
            self.pos.z.floor() as i32,
        ));
        if self.knockback_time > 0.0 {
            // Retroceso de golpe (PvP): conserva la velocidad recibida
            // frente a la intención de movimiento y la amortigua.
            self.knockback_time = (self.knockback_time - dt).max(0.0);
            let damp = (1.0 - 4.5 * dt).max(0.0);
            self.vel.x *= damp;
            self.vel.z *= damp;
        } else if self.push_timer > 0 {
            self.vel.x = self.push.x;
            self.vel.z = self.push.z;
            self.push_timer -= 1;
        } else if on_ice && self.on_ground && !self.flying && !in_water && !ladder {
            let target_x = wish_norm.x * speed;
            let target_z = wish_norm.z * speed;
            let moving = wish_norm.length_squared() > 1e-6;
            let k = if moving {
                (dt * 5.0).min(1.0)
            } else {
                (dt * 1.1).min(1.0)
            };
            self.vel.x += (target_x - self.vel.x) * k;
            self.vel.z += (target_z - self.vel.z) * k;
        } else {
            self.vel.x = wish_norm.x * speed;
            self.vel.z = wish_norm.z * speed;
        }
        // Fase 21A (ROADMAP 21A §3.2, desviación 5): en escalera el
        // input horizontal se BLOQUEA (agarre a la pared). El
        // deslizamiento «fricción de hielo» de la wiki queda fuera (§5).
        if ladder {
            self.vel.x = 0.0;
            self.vel.z = 0.0;
        }

        // Velocidad vertical
        if self.flying {
            let mut vy = 0.0;
            if up {
                vy += speed;
            }
            if down {
                vy -= speed;
            }
            self.vel.y = vy;
            self.on_ground = false;
        } else if ladder {
            // Fase 21A (wiki Ladder «How ladders work»; ROADMAP 21A
            // §3.2): trepado. GRAVEDAD DESACTIVADA (el agarre sostiene);
            // Space sube, Ctrl baja, sin input se queda (AGARRE
            // permanente — desviación 4: el sneak de B1.4 no existe en el
            // clon). El descenso se clampa a CLIMB_SPEED («maximum
            // downward speed is reduced»). El trepado MANDA sobre el
            // agua/lava (la celda de escalera es bolsa de aire).
            if up {
                self.vel.y = CLIMB_SPEED;
            } else if down {
                self.vel.y = -CLIMB_SPEED;
            } else {
                self.vel.y = 0.0;
            }
            if self.vel.y < -CLIMB_SPEED {
                self.vel.y = -CLIMB_SPEED;
            }
            self.on_ground = false;
        } else {
            self.vel.y -= GRAVITY * dt;
            if in_water {
                // Nado (wiki Water): la tecla de salto hace subir; sin
                // input se hunde lento (tope -2 m/s en vez de caída libre).
                if up {
                    self.vel.y = 4.0;
                } else if self.vel.y < -2.0 {
                    self.vel.y = -2.0;
                }
            } else if in_lava {
                // La lava frena la hundición (tope -1.5 m/s) pero NO
                // permite subir (wiki Lava: "lava does not stop a
                // player's fall" — ni siquiera se nada en ella).
                if self.vel.y < -1.5 {
                    self.vel.y = -1.5;
                }
            } else if self.vel.y < -MAX_FALL {
                self.vel.y = -MAX_FALL;
            }
            if up && self.on_ground && !in_water && !in_lava {
                self.vel.y = JUMP_SPEED;
                self.on_ground = false;
            }
        }

        // Integración con colisiones en sub-pasos.
        let max_disp = dt
            * self.vel.x.abs().max(self.vel.y.abs()).max(self.vel.z.abs());
        let steps = ((max_disp / 0.15).ceil() as usize).clamp(1, 24);
        let step_dt = dt / steps as f32;

        let mut grounded = false;
        let sneak_guard = sneaking && self.on_ground && !in_water && !in_lava && !ladder;
        for _ in 0..steps {
            if sneak_guard {
                // En sigilo no se camina fuera de un borde: si el paso
                // horizontal deja la caja sin apoyo debajo, se cancela ese
                // eje (permite deslizarse en diagonal pegado al borde).
                let dx = self.vel.x * step_dt;
                if dx != 0.0 {
                    let next = vec3(self.pos.x + dx, self.pos.y, self.pos.z);
                    if !has_ground_support(world, next) {
                        self.vel.x = 0.0;
                    } else {
                        self.move_axis(world, 0, dx);
                    }
                }
                let dz = self.vel.z * step_dt;
                if dz != 0.0 {
                    let next = vec3(self.pos.x, self.pos.y, self.pos.z + dz);
                    if !has_ground_support(world, next) {
                        self.vel.z = 0.0;
                    } else {
                        self.move_axis(world, 2, dz);
                    }
                }
            } else {
                self.move_axis(world, 0, self.vel.x * step_dt);
                self.move_axis(world, 2, self.vel.z * step_dt);
            }
            let y_delta = self.vel.y * step_dt;
            let collided_y = self.move_axis(world, 1, y_delta);
            if collided_y && y_delta < 0.0 {
                grounded = true;
            }
        }
        if !self.flying {
            self.on_ground = grounded;
        }

        // Daño por caída (wiki Damage § Fall damage): se acumula el descenso
        // en Y mientras se cae por los aires; al aterrizar, el daño es
        // ⌊caída − SAFE_FALL⌋ HP. Subir reinicia. Solo en supervivencia: en
        // creativo no hay daño por caída (wiki Game mode — Creative).
        //
        // El guardián es `was_air` (estuvo en el aire el frame anterior):
        // el descenso se filtra con `.max(0.0)`, así que los frames de
        // subida no suman. NO se mira `vel.y < 0`: en el frame de
        // aterrizaje la colisión anula vel.y (move_axis) y ese frame —que
        // es cuando más se cae— dejaría de contarse, subestimando el daño
        // hasta en ~1 bloque según el dt del frame.
        if ladder {
            // Fase 21A (wiki Ladder_2011: «Ladders provide a way to
            // safely cushion a player's impact after a free fall. Upon
            // entering a ladder's area of effect, the player's speed is
            // reduced instantly to normal ladder descent speed and no
            // damage is taken»; ROADMAP 21A §3.2): mientras la mitad
            // inferior solapa una escalera NO se acumula caída ni se
            // sufre daño por ella (entrar a la escalera amortigua).
            self.fall_distance = 0.0;
        } else if !self.flying && self.mode == GameMode::Survival {
            if was_air {
                self.fall_distance += (y_before - self.pos.y).max(0.0);
            }
            if self.on_ground {
                if self.fall_distance > SAFE_FALL {
                    // Fase 11 (wiki Water): el agua amortigua la caída —
                    // 16 bloques de caída seguros por cada nivel de agua
                    // de la columna del punto de aterrizaje. Caer a un
                    // agua NO reinicia fall_distance (sólo el aterrizaje).
                    // La lava NO amortigua (wiki Lava).
                    let depth = water_column_depth(world, self.pos);
                    let dmg = if depth > 0 {
                        (self.fall_distance
                            - FALL_CUSHION_PER_DEPTH * depth as f32)
                            .max(0.0)
                            .floor() as i32
                    } else {
                        (self.fall_distance - SAFE_FALL).floor() as i32
                    };
                    self.damage_fall(dmg);
                }
                self.fall_distance = 0.0;
            } else if self.vel.y >= 0.0 {
                self.fall_distance = 0.0;
            }
        } else if self.flying {
            // Volando no se acumula caída (en cualquier modo).
            self.fall_distance = 0.0;
        }

        // --- Fase 11: aire, lava y fuego (wiki Water/Lava/Fire) ---
        if self.mode == GameMode::Survival {
            // Aire (wiki Water: 15 s bajo el agua; los ojos drenan la
            // barra a 20 ticks/s).
            if self.eye_in_water(world) {
                // Respiration (mejora 2): +15 s de aire por nivel, es
                // decir, el drenaje se divide por (1 + nivel).
                let resp = self.respiration_level() as f32;
                self.air_frac += dt * 20.0 / (1.0 + resp);
                while self.air_frac >= 1.0 && self.air > 0 {
                    self.air -= 1;
                    self.air_frac -= 1.0;
                }
                if self.air == 0 {
                    // Ahogo: 2 HP por segundo (wiki Damage).
                    self.drown_acc += dt;
                    while self.drown_acc >= 0.5 {
                        self.drown_acc -= 0.5;
                        self.damage(1);
                    }
                }
            } else {
                // Fuera del agua el aire se recarga al instante. (El
                // truco de la bolsa de aire con el cubo — wiki Bucket —
                // se implementa en main.rs.)
                self.air = MAX_AIR;
                self.air_frac = 0.0;
                self.drown_acc = 0.0;
            }

            // Lava: 10 HP por segundo de contacto (wiki Lava, calibrado
            // con {{healthbar|10|9px}}) y prende fuego. En la lava NO se
            // puede ahogar (los ojos no están en agua).
            let fire_res = self.effects.fire_resistant();
            if in_lava {
                if !fire_res {
                    self.burning = BURN_SECONDS; // se renueva al tocar lava
                    self.lava_acc += dt;
                    while self.lava_acc >= 0.1 {
                        self.lava_acc -= 0.1;
                        self.damage_fire(1);
                    }
                } else {
                    self.lava_acc = 0.0;
                }
            } else {
                self.lava_acc = 0.0;
            }

            // Fuego: 1 HP por segundo hasta apagarse; el contacto con
            // agua lo apaga (wiki Fire). Con Resistencia al fuego no daña.
            if self.burning > 0.0 {
                if in_water {
                    self.extinguish();
                } else {
                    self.burning -= dt;
                    if !fire_res {
                        self.burn_acc += dt;
                        while self.burn_acc >= 1.0 {
                            self.burn_acc -= 1.0;
                            self.damage_fire(1);
                        }
                    } else {
                        self.burn_acc = 0.0;
                    }
                }
            }

            // Cactus (Fase 22A; wiki Cactus_2011: «When any entity,
            // including players and mobs, touches a cactus, half a
            // heart of damage is taken»): 1 HP cada 10 ticks = 0.5 s
            // (CADENCIA RELLENO — ROADMAP 22A §3.3; el acumulador dt
            // sigue el patrón de lava/fuego). SIN knockback (la wiki
            // no lo especifica; simplificación del clon).
            if body_touches_cactus(world, self.pos) {
                self.cactus_acc += dt;
                while self.cactus_acc >= 0.5 {
                    self.cactus_acc -= 0.5;
                    self.damage(1);
                }
            } else {
                self.cactus_acc = 0.0;
            }
        } else {
            // Creativo: sin aire ni fuego.
            self.air = MAX_AIR;
            self.burning = 0.0;
            self.air_frac = 0.0;
            self.drown_acc = 0.0;
            self.lava_acc = 0.0;
            self.burn_acc = 0.0;
            self.cactus_acc = 0.0;
        }

        // Red de seguridad: si cae por debajo del mundo, respawn.
        if self.pos.y < -8.0 {
            self.pos.y = 40.0;
            self.vel.y = 0.0;
            self.fall_distance = 0.0;
        }
    }

    /// Mueve a lo largo de un eje (0=X, 1=Y, 2=Z) con detección de colisión.
    /// Devuelve true si hubo colisión (y se revierte el movimiento de ese eje).
    fn move_axis(&mut self, world: &World, axis: usize, delta: f32) -> bool {
        if delta == 0.0 {
            return false;
        }
        let old = match axis {
            0 => self.pos.x,
            1 => self.pos.y,
            _ => self.pos.z,
        };
        let new = old + delta;
        let test = match axis {
            0 => vec3(new, self.pos.y, self.pos.z),
            1 => vec3(self.pos.x, new, self.pos.z),
            _ => vec3(self.pos.x, self.pos.y, new),
        };
        if collides(world, test) {
            // Revertir este eje y anular su velocidad.
            match axis {
                0 => self.vel.x = 0.0,
                1 => self.vel.y = 0.0,
                _ => self.vel.z = 0.0,
            }
            true
        } else {
            match axis {
                0 => self.pos.x = new,
                1 => self.pos.y = new,
                _ => self.pos.z = new,
            }
            false
        }
    }

    /// Raycast desde los ojos hacia `dir` (normalizado). Devuelve el primer
    /// bloque sólido/no-aire alcanzado y la celda vacía previa (para colocar).
    pub fn raycast(&self, world: &World) -> Option<RayHit> {
        let origin = self.eye_pos();
        let dir = self.forward();

        let mut voxel = IVec3::new(
            origin.x.floor() as i32,
            origin.y.floor() as i32,
            origin.z.floor() as i32,
        );
        let step = IVec3::new(
            if dir.x > 0.0 {
                1
            } else if dir.x < 0.0 {
                -1
            } else {
                0
            },
            if dir.y > 0.0 {
                1
            } else if dir.y < 0.0 {
                -1
            } else {
                0
            },
            if dir.z > 0.0 {
                1
            } else if dir.z < 0.0 {
                -1
            } else {
                0
            },
        );

        let inv = |d: f32| {
            if d.abs() < 1e-8 {
                f32::INFINITY
            } else {
                (1.0 / d).abs()
            }
        };
        let t_delta = vec3(inv(dir.x), inv(dir.y), inv(dir.z));
        let t_max_x = if dir.x > 0.0 {
            (voxel.x as f32 + 1.0 - origin.x) / dir.x
        } else if dir.x < 0.0 {
            (voxel.x as f32 - origin.x) / dir.x
        } else {
            f32::INFINITY
        };
        let t_max_y = if dir.y > 0.0 {
            (voxel.y as f32 + 1.0 - origin.y) / dir.y
        } else if dir.y < 0.0 {
            (voxel.y as f32 - origin.y) / dir.y
        } else {
            f32::INFINITY
        };
        let t_max_z = if dir.z > 0.0 {
            (voxel.z as f32 + 1.0 - origin.z) / dir.z
        } else if dir.z < 0.0 {
            (voxel.z as f32 - origin.z) / dir.z
        } else {
            f32::INFINITY
        };
        let mut t_max = vec3(t_max_x, t_max_y, t_max_z);

        let mut prev = voxel;
        let mut t = 0.0f32;

        for _ in 0..128 {
            let b = world.get(voxel.x, voxel.y, voxel.z);
            if b != AIR && t <= REACH {
                return Some(RayHit {
                    block: voxel,
                    adjacent: prev,
                });
            }
            // Avanzar al siguiente voxel por el eje con t_max menor.
            if t_max.x <= t_max.y && t_max.x <= t_max.z {
                t = t_max.x;
                t_max.x += t_delta.x;
                prev = voxel;
                voxel.x += step.x;
            } else if t_max.y <= t_max.z {
                t = t_max.y;
                t_max.y += t_delta.y;
                prev = voxel;
                voxel.y += step.y;
            } else {
                t = t_max.z;
                t_max.z += t_delta.z;
                prev = voxel;
                voxel.z += step.z;
            }
            if t > REACH {
                break;
            }
        }
        None
    }
}

/// ¿La caja del jugador (pies..cabeza en `pos`) contiene alguna celda que
/// cumple `pred`? (Fase 11: detección de inmersión en agua/lava).
fn body_has_fluid(world: &World, pos: Vec3, pred: fn(u8) -> bool) -> bool {
    let x0 = (pos.x - HALF_WIDTH).floor() as i32;
    let x1 = (pos.x + HALF_WIDTH).floor() as i32;
    let z0 = (pos.z - HALF_WIDTH).floor() as i32;
    let z1 = (pos.z + HALF_WIDTH).floor() as i32;
    let y0 = pos.y.floor() as i32;
    let y1 = (pos.y + HEIGHT).floor() as i32;
    for ix in x0..=x1 {
        for iy in y0..=y1 {
            for iz in z0..=z1 {
                if pred(world.get(ix, iy, iz)) {
                    return true;
                }
            }
        }
    }
    false
}

/// Margen de contacto con bloques sólidos que NO se pueden solapar
/// (Fase 22A cactus): el cactus del clon es un cubo sólido completo —
/// la colisión impide que la caja entre en su celda — así que
/// «tocar» se mide con este margen alrededor de la caja del jugador
/// (estar PEGADO al cactus cuenta como contacto). VALOR RELLENO
/// documentado (ROADMAP 22A §3.3); lo comparte el módulo de mobs
/// (`mob_touches_cactus`).
pub const TOUCH_EPS: f32 = 0.05;

/// ¿La caja del jugador (pies..cabeza) toca un cactus? (Fase 22A;
/// wiki Cactus_2011: «When any entity, including players and mobs,
/// touches a cactus, half a heart of damage is taken»). Mismo
/// barrido de celdas que [`body_has_fluid`] pero con el margen
/// [`TOUCH_EPS`] SOLO en horizontal (la franja vertical de celdas ya
/// cubre el alcance del cuerpo).
pub fn body_touches_cactus(world: &World, pos: Vec3) -> bool {
    let x0 = (pos.x - HALF_WIDTH - TOUCH_EPS).floor() as i32;
    let x1 = (pos.x + HALF_WIDTH + TOUCH_EPS).floor() as i32;
    let z0 = (pos.z - HALF_WIDTH - TOUCH_EPS).floor() as i32;
    let z1 = (pos.z + HALF_WIDTH + TOUCH_EPS).floor() as i32;
    let y0 = pos.y.floor() as i32;
    let y1 = (pos.y + HEIGHT).floor() as i32;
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

/// Profundidad de la columna de agua en el punto de aterrizaje (Fase 11):
/// celdas de agua consecutivas desde la celda de los pies hacia arriba.
/// Con 3 niveles se amortiguan todas las caída del mundo (16×3 = 48).
fn water_column_depth(world: &World, pos: Vec3) -> i32 {
    let x = pos.x.floor() as i32;
    let z = pos.z.floor() as i32;
    let mut y = pos.y.floor() as i32;
    let mut depth = 0;
    while is_water(world.get(x, y, z)) {
        depth += 1;
        y += 1;
    }
    depth
}

/// Fase 21A (wiki Ladder_2011 «How ladders work»: «A ladder takes effect
/// whenever your **lower half** is in the cube occupied by a ladder»;
/// ROADMAP 21A §3.2): ¿la MITAD INFERIOR del jugador (pies..pies+0.9)
/// solapa alguna celda LADDER? La mitad inferior es la mitad de la
/// altura 1.8 → 0.9. Se comprueban las celdas x/z que toca la AABB y el
/// rango Y de la mitad inferior. El vuelo creativo tiene PRIORIDAD (el
/// llamador solo consulta esto cuando `!flying`).
pub fn on_ladder(world: &World, pos: Vec3) -> bool {
    let minx = pos.x - HALF_WIDTH;
    let maxx = pos.x + HALF_WIDTH;
    let minz = pos.z - HALF_WIDTH;
    let maxz = pos.z + HALF_WIDTH;
    let x0 = minx.floor() as i32;
    let x1 = (maxx - 1e-4).floor() as i32;
    let z0 = minz.floor() as i32;
    let z1 = (maxz - 1e-4).floor() as i32;
    // Mitad inferior: pies .. pies+0.9. Rango de celdas Y solapadas.
    let y0 = pos.y.floor() as i32;
    let y1 = (pos.y + 0.9 - 1e-4).floor() as i32;
    if y1 < y0 {
        return false;
    }
    for ix in x0..=x1 {
        for iy in y0..=y1 {
            for iz in z0..=z1 {
                if world.get(ix, iy, iz) == LADDER {
                    return true;
                }
            }
        }
    }
    false
}

/// ¿Hay algún bloque sólido justo debajo de la caja del jugador (apoyo
/// para el sigilo)? Se comprueba la capa `floor(pos.y - 0.05)` bajo el
/// área horizontal de la AABB.
pub fn has_ground_support(world: &World, pos: Vec3) -> bool {
    let y = (pos.y - 0.05).floor() as i32;
    let minx = pos.x - HALF_WIDTH;
    let maxx = pos.x + HALF_WIDTH;
    let minz = pos.z - HALF_WIDTH;
    let maxz = pos.z + HALF_WIDTH;
    let x0 = minx.floor() as i32;
    let x1 = (maxx - 1e-4).floor() as i32;
    let z0 = minz.floor() as i32;
    let z1 = (maxz - 1e-4).floor() as i32;
    for ix in x0..=x1 {
        for iz in z0..=z1 {
            if world.solid_at(ix, y, iz) {
                return true;
            }
        }
    }
    false
}

/// ¿Colisiona la caja del jugador (pies en `pos`) con algún voxel sólido?
pub fn collides(world: &World, pos: Vec3) -> bool {
    let minx = pos.x - HALF_WIDTH;
    let maxx = pos.x + HALF_WIDTH;
    let miny = pos.y;
    let maxy = pos.y + HEIGHT;
    let minz = pos.z - HALF_WIDTH;
    let maxz = pos.z + HALF_WIDTH;

    let x0 = minx.floor() as i32;
    let x1 = (maxx - 1e-4).floor() as i32;
    let y0 = miny.floor() as i32;
    let y1 = (maxy - 1e-4).floor() as i32;
    let z0 = minz.floor() as i32;
    let z1 = (maxz - 1e-4).floor() as i32;

    // Fase 20 (wiki Fence_2011; ROADMAP 20 §3.1): la caja de colisión
    // de la VALLA se extiende hasta y+1.5 — por ENCIMA de su propio
    // véxel. El bucle principal sólo mira las celdas que tocan la AABB
    // ([floor(pies), floor(cabeza)]), así que con los pies en
    // [iy+1, iy+1.5) la celda de la valla (iy) nunca se consulta y el
    // jugador se hundiría 0.5 dentro. Comprobación EXTRA de la fila
    // inferior (y0-1) para cajas que sobresalen del véxel.
    if y0 > 0 {
        for ix in x0..=x1 {
            for iz in z0..=z1 {
                let below = world.get(ix, y0 - 1, iz);
                // Fase 21B: el portón CERRADO también sobresale 1.5
                // (caja compartida con la valla); abierto = pasable.
                let tall_box = below == FENCE
                    || (below == FENCE_GATE && !fence_gate_is_open(world.variant_at(ix, y0 - 1, iz)));
                if tall_box
                    && aabb_hits_fence(minx, miny, minz, maxx, maxy, maxz, ix, y0 - 1, iz)
                {
                    return true;
                }
            }
        }
    }

    for ix in x0..=x1 {
        for iy in y0..=y1 {
            for iz in z0..=z1 {
                // Bajo el mundo = sólido; sobre la altura = aire. X/Z ya no
                // tienen muro en 192: los chunks dinámicos generados al
                // acercarse al borde (incluidos negativos) son transitables
                // y consultan sus voxels reales.
                if iy < 0 {
                    return true;
                }
                if iy >= crate::world::WORLD_HEIGHT as i32 {
                    continue;
                }
                // Chunk aún no generado/cargado: muro invisible temporal
                // (el generador automático lo crea al acercarse; los
                // chunks dinámicos ya generados sí son transitables).
                if !world.has_chunk_at(
                    ix.div_euclid(crate::world::CHUNK_SIZE as i32),
                    iz.div_euclid(crate::world::CHUNK_SIZE as i32),
                ) {
                    return true;
                }
                let id = world.get(ix, iy, iz);
                if is_stair(id) || is_slab_single(id) {
                    // Escalera/losa simple: cajas PARCIALES de la celda
                    // según la variante (World.variants). Subir a un
                    // escalón requiere saltar (comportamiento real de
                    // 1.0 — la prosa de la wiki es idealizada).
                    let variant = world.variant_at(ix, iy, iz);
                    if aabb_hits_partial(
                        minx, miny, minz, maxx, maxy, maxz,
                        ix, iy, iz, id, variant,
                    ) {
                        return true;
                    }
                    continue;
                }
                if id == FENCE {
                    // Fase 20 (wiki Fence_2011): «count as one and a
                    // half blocks tall for player/mob collision, and
                    // one block tall for all other purposes. This
                    // prevents players and mobs from jumping over
                    // them» — caja PARCIAL y..y+1.5 (extensión x/z
                    // completa). Con JUMP_SPEED 9.0 / GRAVITY 32 el
                    // vértice del salto es ~1.27 < 1.5 → el jugador NO
                    // puede saltar la valla (comportamiento wiki).
                    // Pararse ENCIMA (pies en y+1.5) no intersecta →
                    // se puede caminar por arriba. Los mobs usan
                    // `solid_at` (véxel completo — DESVIACIÓN
                    // documentada ROADMAP 20 §3.1).
                    if aabb_hits_fence(minx, miny, minz, maxx, maxy, maxz, ix, iy, iz) {
                        return true;
                    }
                    continue;
                }
                if id == FENCE_GATE {
                    // Fase 21B (wiki Fence_Gate_2011: «count as one and
                    // a half blocks tall for player and mob
                    // collisions» CERRADA — misma caja que la valla
                    // 20; «Open fence gates will easily allow boats and
                    // minecarts through» → ABIERTA = pasable). Cerrada
                    // NO se puede saltar (vértice 1.266 < 1.5).
                    let variant = world.variant_at(ix, iy, iz);
                    if !fence_gate_is_open(variant)
                        && aabb_hits_fence(minx, miny, minz, maxx, maxy, maxz, ix, iy, iz)
                    {
                        return true;
                    }
                    continue;
                }
                if id == TRAPDOOR {
                    // Fase 21B (wiki Trapdoor_2011: espesor 3/16;
                    // ROADMAP 21B §3.4): caja FINA según la cara del
                    // soporte CERRADA; ABIERTA = pasable (desviación
                    // documentada — la trampilla abierta de suelo se
                    // PARA vertical y en el juego real estorba).
                    let variant = world.variant_at(ix, iy, iz);
                    if !trapdoor_is_open(variant)
                        && aabb_hits_trapdoor(
                            minx, miny, minz, maxx, maxy, maxz, ix, iy, iz, variant,
                        )
                    {
                        return true;
                    }
                    continue;
                }
                if is_door(id) {
                    // Puerta CERRADA: bloquea la celda completa. Puerta
                    // ABIERTA: sin caja de colisión (la hoja se apoya en
                    // un lateral y el jugador pasa a través).
                    if !door_is_open(id) {
                        return true;
                    }
                    continue;
                }
                if is_solid(id) {
                    return true;
                }
            }
        }
    }
    false
}

/// Fase 16E (wiki Stairs_2011 / Slab_2011; ROADMAP 16E §5): ¿intersecta
/// la AABB (minx..maxx, miny..maxy, minz..maxz) con las CAJAS PARCIALES
/// de la celda (cx,cy,cz)?
/// - Losa simple: UNA caja de media altura (variant 0 = inferior
///   y..y+0.5; variant 1 = superior y+0.5..y+1).
/// - Escalera: caja inferior completa (y..y+0.5) + cuarto superior en
///   la mitad CONTRARIA a la orientación (variant 0=+X, 1=−X, 2=+Z,
///   3=−Z — la dirección hacia la que mira el escalón).
/// EPS=1e-4: misma convención de borde que el floor trick del
/// llamador (tocar la caja NO cuenta como penetración).
#[allow(non_snake_case)] // X/Y/Z: esquina de la celda (legibilidad).
#[inline]
fn aabb_hits_partial(
    minx: f32,
    miny: f32,
    minz: f32,
    maxx: f32,
    maxy: f32,
    maxz: f32,
    cx: i32,
    cy: i32,
    cz: i32,
    id: u8,
    variant: u8,
) -> bool {
    const EPS: f32 = 1e-4;
    let hit = |bx0: f32, by0: f32, bz0: f32, bx1: f32, by1: f32, bz1: f32| -> bool {
        minx < bx1 - EPS
            && maxx > bx0 + EPS
            && miny < by1 - EPS
            && maxy > by0 + EPS
            && minz < bz1 - EPS
            && maxz > bz0 + EPS
    };
    let X = cx as f32;
    let Y = cy as f32;
    let Z = cz as f32;
    if is_slab_single(id) {
        let (y0, y1) = if variant == 1 {
            (Y + 0.5, Y + 1.0)
        } else {
            (Y, Y + 0.5)
        };
        return hit(X, y0, Z, X + 1.0, y1, Z + 1.0);
    }
    // Escalera: inferior completa + cuarto superior del lado alto.
    if hit(X, Y, Z, X + 1.0, Y + 0.5, Z + 1.0) {
        return true;
    }
    let tall = match variant % 4 {
        0 => (X, Y + 0.5, Z, X + 0.5, Y + 1.0, Z + 1.0),
        1 => (X + 0.5, Y + 0.5, Z, X + 1.0, Y + 1.0, Z + 1.0),
        2 => (X, Y + 0.5, Z, X + 1.0, Y + 1.0, Z + 0.5),
        _ => (X, Y + 0.5, Z + 0.5, X + 1.0, Y + 1.0, Z + 1.0),
    };
    hit(tall.0, tall.1, tall.2, tall.3, tall.4, tall.5)
}

/// Fase 20 (wiki Fence_2011; ROADMAP 20 §3.1): ¿intersecta la AABB
/// (minx..maxx, miny..maxy, minz..maxz) con la caja PARCIAL de la
/// valla (cx, cy..cy+**1.5**, cz — extensión x/z completa)? EPS=1e-4:
/// misma convención de borde que `aabb_hits_partial` (tocar la caja NO
/// cuenta como penetración → pies exactamente en cy+1.5 = parado
/// encima, sin colisión).
#[allow(non_snake_case)] // X/Y/Z: esquina de la celda (legibilidad, igual
                         // que aabb_hits_partial).
#[inline]
fn aabb_hits_fence(
    minx: f32,
    miny: f32,
    minz: f32,
    maxx: f32,
    maxy: f32,
    maxz: f32,
    cx: i32,
    cy: i32,
    cz: i32,
) -> bool {
    const EPS: f32 = 1e-4;
    let X = cx as f32;
    let Y = cy as f32;
    let Z = cz as f32;
    minx < X + 1.0 - EPS
        && maxx > X + EPS
        && miny < Y + 1.5 - EPS
        && maxy > Y + EPS
        && minz < Z + 1.0 - EPS
        && maxz > Z + EPS
}

/// Fase 21B (wiki Trapdoor_2011: espesor real 3/16 — tweet Notch
/// «Trapdoor Dimensions»; ROADMAP 21B §3.4): ¿intersecta la AABB con la
/// caja FINA de la trampilla CERRADA según la cara del soporte (bits
/// 0-2 de la variante)?
/// - Face 0 (floor): y0..y0+3/16, x/z completas (se camina ENCIMA).
/// - Face 1 (ceiling): y0+13/16..y0+1, x/z completas.
/// - Face 2..5 (walls): caja fina pegada a la cara del soporte, altura
///   y anchura completas (bloquea el paso — «they stop horizontal
///   movement as well»).
/// EPS=1e-4: misma convención de borde que `aabb_hits_partial`.
#[allow(non_snake_case)] // X/Y/Z: esquina de la celda (legibilidad).
#[inline]
fn aabb_hits_trapdoor(
    minx: f32,
    miny: f32,
    minz: f32,
    maxx: f32,
    maxy: f32,
    maxz: f32,
    cx: i32,
    cy: i32,
    cz: i32,
    variant: u8,
) -> bool {
    const EPS: f32 = 1e-4;
    const T: f32 = 0.1875; // 3/16 — espesor de la trampilla.
    let X = cx as f32;
    let Y = cy as f32;
    let Z = cz as f32;
    // Caja (esquina mín, esquina máx) según la cara HACIA el soporte.
    let (bx0, by0, bz0, bx1, by1, bz1) = match trapdoor_face(variant) {
        0 => (X, Y, Z, X + 1.0, Y + T, Z + 1.0),
        1 => (X, Y + 1.0 - T, Z, X + 1.0, Y + 1.0, Z + 1.0),
        2 => (X + 1.0 - T, Y, Z, X + 1.0, Y + 1.0, Z + 1.0),
        3 => (X, Y, Z, X + T, Y + 1.0, Z + 1.0),
        4 => (X, Y, Z + 1.0 - T, X + 1.0, Y + 1.0, Z + 1.0),
        _ => (X, Y, Z, X + 1.0, Y + 1.0, Z + T),
    };
    minx < bx1 - EPS
        && maxx > bx0 + EPS
        && miny < by1 - EPS
        && maxy > by0 + EPS
        && minz < bz1 - EPS
        && maxz > bz0 + EPS
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::WORLD_SEED;

    fn sneak_platform() -> World {
        let mut w = World::new(WORLD_SEED);
        for x in 0..40 {
            for z in 0..40 {
                w.set(x, 20, z, crate::blocks::STONE);
                for y in 21..26 {
                    w.set(x, y, z, crate::blocks::AIR);
                }
            }
        }
        w
    }

    #[test]
    fn sneaking_slows_movement_and_lowers_eye() {
        let w = sneak_platform();
        let run = |down: bool| {
            let mut p = Player::new(vec3(4.5, 21.0, 20.5));
            // Asentar en el suelo.
            for _ in 0..4 {
                p.update(&w, 1.0 / 60.0, Vec3::ZERO, false, false, false);
            }
            assert!(p.on_ground);
            let start = p.pos;
            for _ in 0..60 {
                p.update(&w, 1.0 / 60.0, vec3(0.0, 0.0, -1.0), false, down, false);
            }
            (start.z - p.pos.z, p)
        };
        let (walk, pwalk) = run(false);
        let (sneak, psneak) = run(true);
        assert!(!pwalk.sneaking);
        assert!(psneak.sneaking);
        assert!((walk - 4.3).abs() < 0.2, "walk={walk}");
        assert!((sneak - 4.3 * SNEAK_SPEED_MULT).abs() < 0.15, "sneak={sneak}");
        assert!((pwalk.eye_pos().y - pwalk.pos.y - EYE_HEIGHT).abs() < 1e-4);
        assert!((psneak.eye_pos().y - psneak.pos.y - SNEAK_EYE_HEIGHT).abs() < 1e-4);
        assert!(psneak.eye_pos().y < pwalk.eye_pos().y);
    }

    #[test]
    fn sneaking_stops_at_ledge_but_walks_off_when_not_sneaking() {
        let mut w = World::new(WORLD_SEED);
        for x in 0..12 {
            for z in 0..12 {
                for y in 0..30 {
                    w.set(x, y, z, crate::blocks::AIR);
                }
                // Plataforma interior en z=4..12 (borde en z=4, dentro del
                // mundo para poder caer al vacío sin el muro del límite).
                if z >= 4 {
                    w.set(x, 20, z, crate::blocks::STONE);
                }
            }
        }
        let settle = || {
            let mut p = Player::new(vec3(4.5, 21.0, 6.5));
            for _ in 0..4 {
                p.update(&w, 1.0 / 60.0, Vec3::ZERO, false, false, false);
            }
            assert!(p.on_ground);
            p
        };
        // Con sigilo: se detiene en el borde y sigue apoyado.
        let mut ps = settle();
        for _ in 0..240 {
            ps.update(&w, 1.0 / 60.0, vec3(0.0, 0.0, -1.0), false, true, false);
        }
        // La AABB sigue apoyada mientras solapa la celda z=4: el centro
        // puede sobrepasar el borde hasta ~4.0−HALF_WIDTH.
        let stop_z = 4.0 - HALF_WIDTH;
        assert!(ps.sneaking && ps.on_ground, "sigue en el borde");
        assert!(ps.pos.z >= stop_z - 0.01, "no cae: z={}", ps.pos.z);
        assert!((ps.pos.z - stop_z).abs() < 0.02, "se detiene en el borde: z={}", ps.pos.z);
        assert_eq!(ps.health, MAX_HEALTH);
        // Sin sigilo: cruza el borde y cae (tras 1 s ya está en el aire).
        let mut pn = settle();
        for _ in 0..60 {
            pn.update(&w, 1.0 / 60.0, vec3(0.0, 0.0, -1.0), false, false, false);
        }
        assert!(pn.pos.z < stop_z, "sin sigilo cruza el borde: z={}", pn.pos.z);
        assert!(pn.pos.y < 21.0 - 1e-3 && !pn.on_ground, "cae: y={}", pn.pos.y);
    }

    #[test]
    fn sneaking_slides_along_ledge_and_not_while_flying() {
        let mut w = World::new(WORLD_SEED);
        for x in 0..12 {
            for z in 0..12 {
                w.set(x, 20, z, crate::blocks::STONE);
                for y in 21..30 {
                    w.set(x, y, z, crate::blocks::AIR);
                }
            }
        }
        let mut p = Player::new(vec3(1.5, 21.0, 0.5));
        for _ in 0..4 {
            p.update(&w, 1.0 / 60.0, Vec3::ZERO, false, false, false);
        }
        for _ in 0..60 {
            p.update(&w, 1.0 / 60.0, vec3(1.0, 0.0, -1.0), false, true, false);
        }
        assert!(p.sneaking && p.on_ground);
        assert!(p.pos.z >= HALF_WIDTH - 1e-4, "z bloqueado en el borde: {}", p.pos.z);
        assert!(p.pos.x > 2.2, "se desliza en X: x={}", p.pos.x);
        // Volando, Ctrl desciende y NO activa sigilo.
        p.set_mode(GameMode::Creative);
        p.flying = true;
        p.pos.y = 30.0;
        let y0 = p.pos.y;
        p.update(&w, 1.0 / 60.0, Vec3::ZERO, false, true, false);
        assert!(!p.sneaking);
        assert!(p.pos.y < y0, "en vuelo Ctrl baja: {} -> {}", y0, p.pos.y);
    }

    #[test]
    fn difficulty_damage_and_starvation_rules() {
        // Daño de mob según dificultad (Normal por defecto).
        let mut p = Player::new(vec3(0.0, 10.0, 0.0));
        assert_eq!(p.difficulty, Difficulty::Normal);
        p.damage_from_mob(5);
        assert_eq!(p.health, 15);
        p.health = MAX_HEALTH;
        p.difficulty = Difficulty::Easy;
        p.damage_from_mob(5);
        assert_eq!(p.health, 18, "Fácil ×0.5: 5→2");
        p.health = MAX_HEALTH;
        p.difficulty = Difficulty::Hard;
        p.damage_from_mob(5);
        assert_eq!(p.health, 13, "Difícil ×1.5: 5→7");
        p.health = MAX_HEALTH;
        p.difficulty = Difficulty::Peaceful;
        p.damage_from_mob(5);
        assert_eq!(p.health, MAX_HEALTH, "Pacífico: mobs no dañan");
        // Hambruna: Normal se detiene en 1 HP, Fácil en 10, Difícil mata.
        let mut n = Player::new(vec3(0.0, 10.0, 0.0));
        for _ in 0..30 {
            n.starve(Difficulty::Normal);
        }
        assert_eq!(n.health, 1);
        assert!(!n.dead, "Normal no muere de hambre");
        let mut e = Player::new(vec3(0.0, 10.0, 0.0));
        for _ in 0..30 {
            e.starve(Difficulty::Easy);
        }
        assert_eq!(e.health, 10);
        assert!(!e.dead);
        let mut h = Player::new(vec3(0.0, 10.0, 0.0));
        for _ in 0..25 {
            h.starve(Difficulty::Hard);
        }
        assert_eq!(h.health, 0);
        assert!(h.dead, "Difícil: la hambruna puede matar");
        let mut pc = Player::new(vec3(0.0, 10.0, 0.0));
        for _ in 0..30 {
            pc.starve(Difficulty::Peaceful);
        }
        assert_eq!(pc.health, MAX_HEALTH, "Pacífico no pasa hambre");
        // Creativo sigue invulnerable a la hambruna.
        let mut cr = Player::new(vec3(0.0, 10.0, 0.0));
        cr.set_mode(GameMode::Creative);
        for _ in 0..30 {
            cr.starve(Difficulty::Hard);
        }
        assert_eq!(cr.health, MAX_HEALTH);
    }

    #[test]
    fn armor_enchantments_reduce_their_damage_types() {
        use crate::enchant::{add, BLAST_PROTECTION, FEATHER_FALLING, FIRE_PROTECTION, PROJECTILE_PROTECTION, PROTECTION, RESPIRATION, AQUA_AFFINITY};
        // Pechera de hierro (4 pts = 32%): daño 10 → ceil(6.8)=7.
        let base = |ench: u64| {
            let mut p = Player::new(vec3(0.0, 10.0, 0.0));
            p.armor[1] = crate::inventory::Slot::enchanted(crate::items::IRON_CHESTPLATE, 1, ench);
            p
        };
        let mut plain = base(0);
        plain.damage(10);
        assert_eq!(plain.health, 13, "sin encantar: 10→7");
        // Protection IV: +4 EPF (16%) sobre 7 → ceil(5.88)=6.
        let mut prot = base(add(0, PROTECTION, 4));
        prot.damage(10);
        assert_eq!(prot.health, 14, "Protection IV: 7→6");
        // Fire Protection IV: +8 EPF (32%) sólo en fuego → 7→ceil(4.76)=5.
        let mut fire = base(add(0, FIRE_PROTECTION, 4));
        fire.damage(10);
        assert_eq!(fire.health, 13, "Fire Protection no reduce daño genérico");
        fire.health = MAX_HEALTH;
        fire.damage_fire(10);
        assert_eq!(fire.health, 15, "Fire Protection IV: 7→5");
        // Blast Protection IV (explosión).
        let mut blast = base(add(0, BLAST_PROTECTION, 4));
        blast.damage_from_explosion(10);
        assert_eq!(blast.health, 15, "Blast Protection IV: 7→5");
        // Projectile Protection IV.
        let mut proj = base(add(0, PROJECTILE_PROTECTION, 4));
        proj.damage_from_projectile(10);
        assert_eq!(proj.health, 15, "Projectile Protection IV: 7→5");
        // Feather Falling IV en botas (base 1.5 pts → 10→ceil(8.8)=9;
        // EPF 12 → 48% → ceil(4.68)=5).
        let mut pfall = Player::new(vec3(0.0, 10.0, 0.0));
        pfall.armor[3] = crate::inventory::Slot::enchanted(crate::items::IRON_BOOTS, 1, add(0, FEATHER_FALLING, 4));
        pfall.damage(10);
        assert_eq!(pfall.health, 11, "sin reducir daño genérico: 10→9");
        pfall.health = MAX_HEALTH;
        pfall.damage_fall(10);
        assert_eq!(pfall.health, 15, "Feather Falling IV: 9→5");
        // Respiration y Aqua Affinity en yelmo.
        let mut helm = Player::new(vec3(0.0, 10.0, 0.0));
        let mut ench = add(0, RESPIRATION, 3);
        ench = add(ench, AQUA_AFFINITY, 1);
        helm.armor[0] = crate::inventory::Slot::enchanted(crate::items::IRON_HELMET, 1, ench);
        assert_eq!(helm.respiration_level(), 3);
        assert!(helm.has_aqua_affinity());
        // Respiración: en la piscina 5 s drenan 100/(1+3)=25 ticks.
        let w = pool_world(5);
        let mut pr = Player::new(vec3(50.0, 21.0, 50.0));
        pr.armor[0] = crate::inventory::Slot::enchanted(crate::items::IRON_HELMET, 1, add(0, RESPIRATION, 3));
        for _ in 0..100 {
            pr.update(&w, 0.05, Vec3::ZERO, false, false, false);
        }
        assert_eq!(pr.air, MAX_AIR - 25, "Respiración III: 5 s → 25 ticks");
        // Aqua Affinity: minería bajo el agua a velocidad normal.
        assert_eq!(helm.mining_time_multiplier(&w), 1.0);
        let mut no_aqua = Player::new(vec3(50.0, 21.0, 50.0));
        no_aqua.armor[0] = crate::inventory::Slot::enchanted(crate::items::IRON_HELMET, 1, add(0, RESPIRATION, 3));
        assert!(no_aqua.mining_time_multiplier(&w) > 1.0);
    }

    #[test]
    fn fire_resistance_blocks_fire_lava_and_burning() {
        use crate::potions::Effect;
        let w = lava_world();
        let mut p = Player::new(vec3(50.0, 21.0, 50.0));
        p.effects.apply(Effect::FireResistance, 1, 100);
        assert!(p.effects.fire_resistant());
        // 0.5 s en lava: sin daño y sin prenderse.
        for _ in 0..2 {
            p.update(&w, 0.25, Vec3::ZERO, false, false, false);
        }
        assert_eq!(p.health, MAX_HEALTH, "Resistencia al fuego anula la lava");
        assert_eq!(p.burning, 0.0, "no se prende con resistencia");
        // Ardiendo antes de beber: el fuego tampoco daña.
        p.pos = vec3(50.0, 21.0, 44.0);
        p.burning = 5.0;
        for _ in 0..4 {
            p.update(&w, 0.25, Vec3::ZERO, false, false, false);
        }
        assert_eq!(p.health, MAX_HEALTH, "ardiendo con resistencia: 0 daño");
        p.damage_fire(5);
        assert_eq!(p.health, MAX_HEALTH, "damage_fire también se anula");
        // Daño genérico sigue funcionando.
        p.damage(2);
        assert_eq!(p.health, MAX_HEALTH - 2);
        // Al caducar/limpiar, la lava vuelve a dañar.
        p.effects.clear();
        assert!(p.effects.is_empty() && !p.effects.fire_resistant());
        p.health = MAX_HEALTH;
        p.burning = 0.0;
        p.pos = vec3(50.0, 21.0, 50.0);
        for _ in 0..2 {
            p.update(&w, 0.25, Vec3::ZERO, false, false, false);
        }
        assert!(p.health < MAX_HEALTH, "sin resistencia la lava daña");
    }

    #[test]
    fn slowness_and_swiftness_scale_player_movement() {
        use crate::potions::Effect;
        let w = sneak_platform();
        let run = |effects: &crate::potions::PotionEffects| {
            let mut p = Player::new(vec3(4.5, 21.0, 30.5));
            for _ in 0..4 {
                p.update(&w, 1.0 / 60.0, Vec3::ZERO, false, false, false);
            }
            p.effects = effects.clone();
            let start = p.pos.z;
            for _ in 0..60 {
                p.update(&w, 1.0 / 60.0, vec3(0.0, 0.0, -1.0), false, false, false);
            }
            start - p.pos.z
        };
        let mut slow = crate::potions::PotionEffects::default();
        slow.apply(Effect::Slowness, 1, 1000);
        let d_slow = run(&slow);
        assert!((d_slow - 4.3 * 0.85).abs() < 0.12, "Slowness I: {}", d_slow);
        let mut both = crate::potions::PotionEffects::default();
        both.apply(Effect::Swiftness, 2, 1000);
        both.apply(Effect::Slowness, 1, 1000);
        let d_both = run(&both);
        assert!(
            (d_both - 4.3 * 1.4 * 0.85).abs() < 0.12,
            "Swiftness II + Slowness I: {}",
            d_both
        );
    }

    #[test]
    fn mouse_delta_px_signs_and_guards() {
        let screen = vec2(1280.0, 720.0);
        // Movimiento real a la derecha 160px y abajo 90px (coords de ventana).
        let d = mouse_delta_px(vec2(400.0, 300.0), vec2(560.0, 390.0), screen, false);
        assert!((d.x - 160.0).abs() < 1e-3, "dx={}", d.x);
        assert!((d.y - 90.0).abs() < 1e-3, "dy={}", d.y);

        // (0,0) es el valor por defecto de macroquad antes del primer evento:
        // el primer delta real no debe contar como movimiento.
        let d0 = mouse_delta_px(vec2(0.0, 0.0), vec2(640.0, 360.0), screen, false);
        assert!(d0.x.abs() < 1e-6 && d0.y.abs() < 1e-6);

        // Entrada/salida de ventana: el puntero vuelve de fuera => sin giro.
        let d1 = mouse_delta_px(vec2(-50.0, 300.0), vec2(100.0, 300.0), screen, false);
        assert!(d1.x.abs() < 1e-6);
        let d2 = mouse_delta_px(vec2(600.0, 300.0), vec2(2000.0, 300.0), screen, false);
        assert!(d2.x.abs() < 1e-6);

        // Flick grande pero dentro de la ventana: se acepta (movimiento real).
        let d3 = mouse_delta_px(vec2(10.0, 10.0), vec2(1200.0, 700.0), screen, false);
        assert!((d3.x - 1190.0).abs() < 1e-3 && (d3.y - 690.0).abs() < 1e-3);

        // Modo grab: la posición se acumula sin límite; los límites de
        // ventana NO aplican, pero el guarda de teleporte sí.
        let d4 = mouse_delta_px(vec2(5000.0, 9000.0), vec2(5160.0, 9000.0), screen, true);
        assert!((d4.x - 160.0).abs() < 1e-3, "dx grab={}", d4.x);
        let d5 = mouse_delta_px(vec2(0.0, 0.0), vec2(9000.0, 0.0), screen, true);
        assert!(d5.x.abs() < 1e-6);
    }

    #[test]
    fn mouse_up_looks_up_and_right_turns_right() {
        // Convención FPS completa: delta de pantalla -> look() -> yaw/pitch.
        let screen = vec2(1280.0, 720.0);
        let mut p = Player::new(vec3(0.0, 10.0, 0.0));
        // Derecha 160px => yaw += 160*0.0022 rad ≈ +20.17º (girar a la derecha).
        let d = mouse_delta_px(vec2(640.0, 360.0), vec2(800.0, 360.0), screen, false);
        p.look(d.x, d.y);
        assert!((p.yaw.to_degrees() - 20.16).abs() < 0.5, "yaw={}", p.yaw);
        // Arriba 160px (y de pantalla disminuye) => pitch positivo = mirar arriba.
        let mut p2 = Player::new(vec3(0.0, 10.0, 0.0));
        let d2 = mouse_delta_px(vec2(640.0, 360.0), vec2(640.0, 200.0), screen, false);
        p2.look(d2.x, d2.y);
        assert!(p2.pitch > 0.0, "pitch debe ser positivo mirando arriba: {}", p2.pitch);
        assert!((p2.pitch.to_degrees() - 20.16).abs() < 0.5);
    }

    #[test]
    fn damage_heal_death_respawn() {
        let mut p = Player::new(vec3(0.0, 10.0, 0.0));
        assert_eq!(p.health, MAX_HEALTH);
        p.damage(7);
        assert_eq!(p.health, 13);
        assert!(!p.dead);
        p.heal(3);
        assert_eq!(p.health, 16);
        p.heal(100); // con tope en MAX_HEALTH
        assert_eq!(p.health, MAX_HEALTH);
        p.damage(25); // daño > vida restante
        assert!(p.dead);
        assert_eq!(p.health, 0);
        // Tras la muerte, el daño adicional no cambia nada.
        p.damage(5);
        assert_eq!(p.health, 0);
        p.respawn(vec3(1.0, 2.0, 3.0));
        assert!(!p.dead);
        assert_eq!(p.health, MAX_HEALTH);
        assert_eq!(p.pos, vec3(1.0, 2.0, 3.0));
    }

    #[test]
    fn damage_accumulates_exhaustion_fase9() {
        // Wiki Exhaustion (época 1.0): recibir daño acumula 0.3 por
        // instancia; el bucle lo drena a `FoodState`.
        let mut p = Player::new(vec3(0.0, 10.0, 0.0));
        assert_eq!(p.dmg_exhaustion, 0.0);
        p.damage(3);
        assert!((p.dmg_exhaustion - crate::food::EXH_DAMAGE).abs() < 1e-6);
        p.damage(2);
        assert!((p.dmg_exhaustion - 2.0 * crate::food::EXH_DAMAGE).abs() < 1e-6);
        // Daño <= 0: no acumula.
        p.damage(0);
        assert!((p.dmg_exhaustion - 0.6).abs() < 1e-6);
        // En creativo el daño se ignora: tampoco agotamiento.
        let mut c = Player::new(vec3(0.0, 10.0, 0.0));
        c.set_mode(GameMode::Creative);
        c.damage(10);
        assert_eq!(c.dmg_exhaustion, 0.0);
        // El respawn reinicia el acumulador.
        p.damage(5);
        p.respawn(vec3(0.0, 10.0, 0.0));
        assert_eq!(p.dmg_exhaustion, 0.0);
    }

    /// Fase 16B (wiki Durability 2011): la fórmula de puntos
    /// EFECTIVOS `(Σ pts_base) × (Σ dur_actual) / (Σ dur_base)`, con
    /// el ejemplo de la wiki: pechera dañada (4 pts, 192 base, 96
    /// actual) + yelmo de cuero nuevo (1.5 pts, 34/34) =
    /// 5.5×130/226 ≈ 3.16. OJO: la wiki llama "diamante" a esa
    /// pechera, pero 192 es la base de la de HIERRO según su propia
    /// tabla (la de diamante son 384) — el test reproduce la
    /// aritmética de la wiki con la pechera de hierro (base 192) y
    /// comprueba además la variante literal con la de diamante.
    #[test]
    fn armor_points_wiki_formula() {
        let mut p = Player::new(vec3(0.0, 10.0, 0.0));
        // Sin piezas: 0.
        assert_eq!(p.armor_points(), 0.0);
        // Aritmética del ejemplo de la wiki (pechera de base 192).
        p.armor[0] = crate::inventory::Slot::of(crate::items::LEATHER_CAP, 1);
        p.armor[1] = crate::inventory::Slot {
            item: crate::items::IRON_CHESTPLATE,
            count: 1,
            dur: 96,
            ench: 0,
        };
        let eff = p.armor_points();
        assert!(
            (eff - 5.5_f32 * 130.0 / 226.0).abs() < 1e-4,
            "eff={}",
            eff
        );
        assert!((eff - 3.16).abs() < 0.01, "eff={}", eff);
        // Variante LITERAL de la wiki (pechera de diamante, base 384
        // según la tabla): 5.5×130/418 ≈ 1.71.
        p.armor[1] = crate::inventory::Slot {
            item: crate::items::DIAMOND_CHESTPLATE,
            count: 1,
            dur: 96,
            ench: 0,
        };
        let eff2 = p.armor_points();
        assert!(
            (eff2 - 5.5_f32 * 130.0 / 418.0).abs() < 1e-4,
            "eff2={}",
            eff2
        );
        // Set completo de hierro: 10 puntos EXACTOS (wiki Armor:
        // "a separate health bar that reaches 10 armor points").
        let mut full = Player::new(vec3(0.0, 10.0, 0.0));
        for (i, id) in [
            crate::items::IRON_HELMET,
            crate::items::IRON_CHESTPLATE,
            crate::items::IRON_LEGGINGS,
            crate::items::IRON_BOOTS,
        ]
        .iter()
        .enumerate()
        {
            full.armor[i] = crate::inventory::Slot::of(*id, 1);
        }
        assert!((full.armor_points() - 10.0).abs() < 1e-4);
        // Pieza dañada a la mitad: puntos a la mitad (yelmo diamante
        // 136/272 → 0.75).
        let mut half = Player::new(vec3(0.0, 10.0, 0.0));
        half.armor[0] = crate::inventory::Slot {
            item: crate::items::DIAMOND_HELMET,
            count: 1,
            dur: 136,
            ench: 0,
        };
        assert!((half.armor_points() - 0.75).abs() < 1e-4);
    }

    /// Fase 16B (wiki Armor 2011): "Each point of armor reduces the
    /// damage you take by 8%, up to the maximum reduction of 80%".
    /// El daño reducido se redondea hacia ARRIBA en HP enteros: el
    /// ejemplo de la wiki (caída de 10 HP con set completo → 2 HP) se
    /// reproduce exacto y el chip de 1 HP NUNCA se anula.
    #[test]
    fn armor_reduces_damage_wiki_example() {
        let mut full = Player::new(vec3(0.0, 10.0, 0.0));
        for (i, id) in [
            crate::items::IRON_HELMET,
            crate::items::IRON_CHESTPLATE,
            crate::items::IRON_LEGGINGS,
            crate::items::IRON_BOOTS,
        ]
        .iter()
        .enumerate()
        {
            full.armor[i] = crate::inventory::Slot::of(*id, 1);
        }
        // Ejemplo wiki: 10 HP con set completo (10 pts → 80%) → 2 HP.
        full.damage(10);
        assert_eq!(full.health, 18, "10 - 8 = 2 HP reducidos");
        // Chip de 1 HP: ceil(0.2) = 1 — la armadura no hace inmune.
        let mut chip = Player::new(vec3(0.0, 10.0, 0.0));
        for (i, id) in [
            crate::items::GOLDEN_HELMET,
            crate::items::GOLDEN_CHESTPLATE,
            crate::items::GOLDEN_LEGGINGS,
            crate::items::GOLDEN_BOOTS,
        ]
        .iter()
        .enumerate()
        {
            chip.armor[i] = crate::inventory::Slot::of(*id, 1);
        }
        chip.damage(1);
        assert_eq!(chip.health, 19, "el chip de 1 HP sobrevive");
        // Pechera sola (4 pts → 32%): 10 → ceil(6.8) = 7.
        let mut chest = Player::new(vec3(0.0, 10.0, 0.0));
        chest.armor[1] = crate::inventory::Slot::of(crate::items::IRON_CHESTPLATE, 1);
        chest.damage(10);
        assert_eq!(chest.health, 13);
        // Sin armadura: daño intacto (regression del camino base).
        let mut bare = Player::new(vec3(0.0, 10.0, 0.0));
        bare.damage(10);
        assert_eq!(bare.health, 10);
        // Creativo: la armadura no cuenta (invulnerable).
        let mut cr = Player::new(vec3(0.0, 10.0, 0.0));
        cr.set_mode(GameMode::Creative);
        cr.armor[0] = crate::inventory::Slot::of(crate::items::DIAMOND_HELMET, 1);
        cr.damage(10);
        assert_eq!(cr.health, MAX_HEALTH);
    }

    /// Fase 16B (wiki Durability 2011): "the armor loses durability
    /// equal to the number of half-hearts of the base damage" — cada
    /// pieza equipada pierde el daño BASE (1 HP = 1 medio-corazón) y
    /// al llegar a 0 SE ROMPE. El desgaste usa el daño BASE, no el
    /// reducido. En creativo no hay desgaste.
    #[test]
    fn armor_wear_and_break() {
        // Pechera de cuero (49): daño 10 → 39 restantes.
        let mut p = Player::new(vec3(0.0, 10.0, 0.0));
        p.armor[1] = crate::inventory::Slot::of(crate::items::LEATHER_TUNIC, 1);
        p.damage(10);
        assert_eq!(p.armor[1].dur, 39);
        // El desgaste es del daño BASE (10), no del reducido (7 con
        // pechera: 4 pts → 32% → ceil(6.8) = 7).
        assert_eq!(p.health, 13);
        // Botas de cuero (40): dos golpes de 20 la ROMPEN (ranura
        // vacía). El segundo golpe ya no tiene reducción.
        let mut b = Player::new(vec3(0.0, 10.0, 0.0));
        b.armor[3] = crate::inventory::Slot::of(crate::items::LEATHER_BOOTS, 1);
        b.damage(20); // 40 - 20 = 20 dur; 1.5 pts → 12% → ceil(17.6) = 18.
        assert_eq!(b.armor[3].dur, 20);
        assert_eq!(b.health, 2);
        b.damage(20); // la bota se rompe; sin armadura el daño es íntegro.
        assert!(b.armor[3].is_empty(), "la pieza rota desaparece");
        assert_eq!(b.health, 0);
        assert!(b.dead);
        // Varias piezas: TODAS se desgastan con cada golpe.
        let mut all = Player::new(vec3(0.0, 10.0, 0.0));
        for (i, id) in [
            crate::items::LEATHER_CAP,
            crate::items::LEATHER_TUNIC,
            crate::items::LEATHER_PANTS,
            crate::items::LEATHER_BOOTS,
        ]
        .iter()
        .enumerate()
        {
            all.armor[i] = crate::inventory::Slot::of(*id, 1);
        }
        all.damage(5); // set cuero = 10 pts → 80% → ceil(1) = 1.
        assert_eq!(all.health, 19);
        // TODAS las piezas pierden el daño BASE (5): cap 34-5, pechera
        // 49-5, pildoras 46-5, botas 40-5.
        let expected = [29u16, 44, 41, 35];
        for (i, s) in all.armor.iter().enumerate() {
            assert_eq!(s.dur, expected[i], "pieza {} desgastada", i);
        }
        // Creativo: sin desgaste ni daño.
        let mut cr = Player::new(vec3(0.0, 10.0, 0.0));
        cr.set_mode(GameMode::Creative);
        cr.armor[0] = crate::inventory::Slot::of(crate::items::DIAMOND_HELMET, 1);
        cr.damage(100);
        assert_eq!(cr.armor[0].dur, 272);
        assert_eq!(cr.health, MAX_HEALTH);
    }

    /// Fase 16B (wiki Armor): el intercambio de piezas — cada ítem va
    /// a SU ranura; una pieza que no coincide se rechaza; la pieza
    /// antigua vuelve al llamador; la cantidad se normaliza a 1.
    #[test]
    fn armor_equip_swap_rules() {
        let mut p = Player::new(vec3(0.0, 10.0, 0.0));
        // Ranura vacía: devuelve la pieza antigua (vacía).
        let old = p.equip_armor(0, crate::inventory::Slot::of(crate::items::LEATHER_CAP, 1));
        assert!(old.is_some());
        assert!(old.unwrap().is_empty());
        assert_eq!(p.armor[0].item, crate::items::LEATHER_CAP);
        // Pieza QUE NO COINCIDE con la ranura: rechazada (None).
        assert!(p
            .equip_armor(0, crate::inventory::Slot::of(crate::items::IRON_CHESTPLATE, 1))
            .is_none());
        assert_eq!(p.armor[0].item, crate::items::LEATHER_CAP);
        // Intercambio: el yelmo de hierro sustituye al de cuero y
        // devuelve el antiguo.
        let old = p
            .equip_armor(0, crate::inventory::Slot::of(crate::items::IRON_HELMET, 1))
            .unwrap();
        assert_eq!(old.item, crate::items::LEATHER_CAP);
        assert_eq!(p.armor[0].item, crate::items::IRON_HELMET);
        // Ranura fuera de rango: None.
        assert!(p.equip_armor(4, crate::inventory::Slot::of(crate::items::IRON_BOOTS, 1)).is_none());
        // Cantidad normalizada a 1 (las piezas son únicas) y la
        // durabilidad llega íntegra (60/80 de botas de oro).
        let stacked = crate::inventory::Slot {
            item: crate::items::GOLDEN_BOOTS,
            count: 5,
            dur: 60,
            ench: 0,
        };
        p.equip_armor(3, stacked);
        assert_eq!(p.armor[3].count, 1);
        assert_eq!(p.armor[3].dur, 60);
        // Morir y respawn: la armadura EQUIPADA se conserva (el clon
        // conserva el inventario al morir). Golpe de 40: con yelmo de
        // hierro (136) + botas de oro (60) la reducción deja el daño
        // en 24 (mata) y el desgaste (40) NO rompe ninguna pieza.
        p.damage(40);
        assert!(p.dead);
        p.respawn(vec3(0.0, 10.0, 0.0));
        assert_eq!(p.armor[0].item, crate::items::IRON_HELMET);
        assert_eq!(p.armor[0].dur, 96);
        assert_eq!(p.armor[3].item, crate::items::GOLDEN_BOOTS);
        assert_eq!(p.armor[3].dur, 20);
    }

    #[test]
    fn game_mode_defaults_and_switching() {
        // El modo por defecto es supervivencia (wiki Game mode).
        let p = Player::new(vec3(0.0, 10.0, 0.0));
        assert_eq!(p.mode, GameMode::Survival);
        assert_eq!(p.mode.other(), GameMode::Creative);
        assert_eq!(GameMode::Creative.other(), GameMode::Survival);
        // Serialización estable para el guardado.
        assert_eq!(GameMode::Survival.to_u8(), 0);
        assert_eq!(GameMode::Creative.to_u8(), 1);
        assert_eq!(GameMode::from_u8(0), Some(GameMode::Survival));
        assert_eq!(GameMode::from_u8(1), Some(GameMode::Creative));
        assert_eq!(GameMode::from_u8(7), None);
        // Tokens de comando.
        assert_eq!(GameMode::from_token("Creative"), Some(GameMode::Creative));
        assert_eq!(GameMode::from_token("s"), Some(GameMode::Survival));
        assert_eq!(GameMode::from_token("0"), Some(GameMode::Survival));
        assert_eq!(GameMode::from_token("nobody"), None);
    }

    #[test]
    fn creative_is_invulnerable() {
        let mut p = Player::new(vec3(0.0, 10.0, 0.0));
        p.set_mode(GameMode::Creative);
        p.damage(10);
        assert_eq!(p.health, MAX_HEALTH, "creativo ignora el daño");
        assert!(!p.dead);
        p.damage(100); // daño masivo: sigue invulnerable
        assert_eq!(p.health, MAX_HEALTH);
        assert!(!p.dead);
        // Al volver a supervivencia el daño vuelve a aplicarse.
        p.set_mode(GameMode::Survival);
        p.damage(100);
        assert!(p.dead);
    }

    #[test]
    fn switching_to_survival_cancels_flight() {
        let mut p = Player::new(vec3(0.0, 30.0, 0.0));
        p.set_mode(GameMode::Creative);
        p.flying = true;
        p.set_mode(GameMode::Survival);
        assert!(!p.flying, "el vuelo se cancela al volver a supervivencia");
        // Defesa: update() también lo fuerza si el estado quedó inconsistente.
        let mut p2 = Player::new(vec3(0.0, 30.0, 0.0));
        p2.flying = true; // modo supervivencia + flying a la fuerza
        let w = World::new(WORLD_SEED);
        p2.update(&w, 1.0 / 60.0, Vec3::ZERO, false, false, false);
        assert!(!p2.flying, "update() desactiva el vuelo en supervivencia");
    }

    #[test]
    fn creative_fall_has_no_damage() {
        // La misma caída mortal en supervivencia (23.5 bloques → muerte)
        // en creativo no debe dañar (wiki Game mode — Creative).
        let mut w = World::new(WORLD_SEED);
        for x in 0..8 {
            for z in 0..8 {
                w.set(x, 20, z, crate::blocks::STONE);
                for y in 21..40 {
                    w.set(x, y, z, crate::blocks::AIR);
                }
            }
        }
        let mut p = Player::new(vec3(4.5, 44.5, 4.5));
        p.set_mode(GameMode::Creative);
        for _ in 0..900 {
            p.update(&w, 1.0 / 60.0, Vec3::ZERO, false, false, false);
            if p.on_ground {
                break;
            }
        }
        assert!(p.on_ground);
        assert_eq!(p.health, MAX_HEALTH, "caída mortal en creativo: {}", p.health);
        assert!(!p.dead);
        assert_eq!(p.fall_distance, 0.0, "en creativo no se acumula caída");
    }

    #[test]
    fn fall_damage_formula() {
        // Suelo de piedra en y=20 (superficie pisable y=21), aire hasta y=40.
        // Caídas no enteras para evitar ambigüedad del sub-paso de colisión
        // (el aterrizaje queda en [21.0, 21.15)).
        let mut w = World::new(WORLD_SEED);
        for x in 0..8 {
            for z in 0..8 {
                w.set(x, 20, z, crate::blocks::STONE);
                for y in 21..40 {
                    w.set(x, y, z, crate::blocks::AIR);
                }
            }
        }
        let drop_from = |from_y: f32| {
            let mut p = Player::new(vec3(4.5, from_y, 4.5));
            for _ in 0..900 {
                p.update(&w, 1.0 / 60.0, Vec3::ZERO, false, false, false);
                if p.on_ground {
                    break;
                }
            }
            p
        };
        // 2.5 bloques: caída segura, sin daño.
        let p = drop_from(23.5);
        assert!(p.on_ground && p.health == MAX_HEALTH, "segura: {}", p.health);
        // 4.5 bloques: daño ⌊4.5-3⌋ = 1.
        let p = drop_from(25.5);
        assert!(p.on_ground && p.health == MAX_HEALTH - 1, "4.5: {}", p.health);
        // 10.5 bloques: daño 7.
        let p = drop_from(31.5);
        assert!(p.on_ground && p.health == MAX_HEALTH - 7, "10.5: {}", p.health);
        // 20.5 bloques: daño 17 (sobrevive con 3).
        let p = drop_from(41.5);
        assert!(p.on_ground && p.health == 3, "20.5: {}", p.health);
        // 23.5 bloques: daño 20 → muerte.
        let p = drop_from(44.5);
        assert!(p.dead && p.health == 0, "23.5: {}", p.health);
    }

    #[test]
    fn flying_landing_has_no_fall_damage() {
        // Aterrizar mientras se vuela no daña; soltarse desde altura sí.
        let mut w = World::new(WORLD_SEED);
        for x in 0..8 {
            for z in 0..8 {
                w.set(x, 20, z, crate::blocks::STONE);
                for y in 21..40 {
                    w.set(x, y, z, crate::blocks::AIR);
                }
            }
        }
        // Volar es exclusivo de creativo (wiki Game mode): en creativo,
        // descender hasta el suelo no hace daño.
        let mut p = Player::new(vec3(4.5, 31.0, 4.5));
        p.set_mode(GameMode::Creative);
        p.flying = true;
        // Desciende hasta el suelo volando: sin daño. El rollback de
        // colisión deja el pie hasta un sub-paso (0.1) por encima del suelo.
        for _ in 0..300 {
            p.update(&w, 1.0 / 60.0, Vec3::ZERO, false, true, false);
            if p.pos.y <= 21.15 {
                break;
            }
        }
        assert!(p.pos.y <= 21.15, "debería haber aterrizado: {}", p.pos.y);
        assert_eq!(p.health, MAX_HEALTH, "aterrizar volando no daña");
        // Suelto desde 31.5 en supervivencia (caída de 10.5): daño ⌊10.5-3⌋ = 7.
        p.set_mode(GameMode::Survival); // cancela el vuelo
        p.pos.y = 31.5;
        p.vel = Vec3::ZERO;
        for _ in 0..900 {
            p.update(&w, 1.0 / 60.0, Vec3::ZERO, false, false, false);
            if p.on_ground {
                break;
            }
        }
        assert!(p.on_ground);
        assert_eq!(p.health, MAX_HEALTH - 7, "caída tras soltarse: {}", p.health);
    }

    #[test]
    fn mouse_sensitivity_is_fps_sane() {
        // Un barrido de media pantalla (640px) debe girar ~80-100º:
        // 640 * 0.0022 rad = 1.408 rad = 80.7º. Ni "apenas giro" ni mareo.
        let deg = 640.0 * MOUSE_SENS * 180.0 / std::f32::consts::PI;
        assert!(deg > 60.0 && deg < 120.0, "grados por media pantalla: {}", deg);
    }

    #[test]
    fn collides_with_block_in_air() {
        let mut w = World::new(WORLD_SEED);
        // A y=50 no hay terreno (las colinas llegan como máximo ~y=38 y los
        // árboles ~y=45), así que todo es aire.
        let base_y = 50i32;
        // Jugador flotando en el aire: no colisiona.
        assert!(!collides(&w, vec3(10.5, base_y as f32, 10.5)));
        // Colocamos un bloque donde están los pies: ahora sí colisiona.
        w.set(10, base_y, 10, crate::blocks::STONE);
        assert!(collides(&w, vec3(10.5, base_y as f32, 10.5)));
        // Justo encima del bloque, sin colisión.
        assert!(!collides(&w, vec3(10.5, (base_y + 1) as f32, 10.5)));
    }

    /// Fase 20 (wiki Fence_2011; ROADMAP 20 §3.1): la valla cuenta
    /// «one and a half blocks tall for player collision» — caja
    /// PARCIAL y..y+1.5. El jugador la atraviesa sólo por encima de
    /// y+1.5 y NO puede saltarla (vértice ~1.266 < 1.5).
    #[test]
    fn fase20_fence_partial_collision() {
        let mut w = World::new(WORLD_SEED);
        let base_y = 50i32; // aire puro (ver collides_with_block_in_air).
        w.set(10, base_y, 10, crate::blocks::FENCE);
        // Pies DENTRO de la caja (y < 51.5): colisión — no se puede
        // entrar ni caminar a través.
        assert!(collides(&w, vec3(10.5, base_y as f32, 10.5)));
        assert!(collides(&w, vec3(10.5, (base_y as f32) + 1.0, 10.5)));
        // Caminar CHOCANDO el poste lateral (maxx = 9.85+0.3 > 10).
        assert!(collides(&w, vec3(9.85, base_y as f32, 10.5)));
        // Pies EXACTAMENTE en lo alto de la caja (51.5): parado
        // ENCIMA de la valla, sin colisión (convención EPS: tocar la
        // caja no cuenta como penetración).
        assert!(!collides(&w, vec3(10.5, (base_y as f32) + 1.5, 10.5)));
        // Muy por encima (pies en 52): sin colisión.
        assert!(!collides(&w, vec3(10.5, (base_y as f32) + 2.0, 10.5)));
        // El salto NO alcanza los 1.5: vértice = v²/(2g) con
        // JUMP_SPEED 9.0 / GRAVITY 32 → 1.265625 < 1.5 (wiki: «this
        // prevents players and mobs from jumping over them»).
        let apex = JUMP_SPEED * JUMP_SPEED / (2.0 * GRAVITY);
        assert!(apex < 1.5, "vértice {} >= 1.5", apex);
        // Comparativa: un bloque SÓLIDO normal colisiona en todo el
        // véxel (la valla NO es un cubo completo — pies en 50.9
        // dentro de un STONE colisionarían igual, pero pies en 51.6
        // sobre un STONE a y=50 NO colisionarían... aquí la valla sí
        // retiene hasta 51.5).
        let mut w2 = World::new(WORLD_SEED);
        w2.set(10, base_y, 10, crate::blocks::STONE);
        assert!(!collides(&w2, vec3(10.5, (base_y as f32) + 1.2, 10.5)));
        w2.set(10, base_y, 10, crate::blocks::FENCE);
        assert!(collides(&w2, vec3(10.5, (base_y as f32) + 1.2, 10.5)));
    }

    /// Fase 21B (wiki Fence_Gate_2011 «one and a half blocks tall for
    /// player and mob collisions»; ROADMAP 21B §3.4): el portón CERRADO
    /// comparte la caja de la valla (y..y+1.5, x/z completas — no se
    /// puede saltar, vértice 1.266 < 1.5); el portón ABIERTO es
    /// pasable («open fence gates will easily allow boats and minecarts
    /// through»).
    #[test]
    fn fase21b_fence_gate_collision() {
        let mut w = World::new(WORLD_SEED);
        let base_y = 50i32;
        w.set(10, base_y, 10, crate::blocks::FENCE_GATE);
        // Variante 0 = eje X, CERRADA, swing −A.
        w.set_variant(10, base_y, 10, 0);
        // Pies DENTRO de la caja 1.5: colisión (no se entra ni atraviesa).
        assert!(collides(&w, vec3(10.5, base_y as f32, 10.5)));
        assert!(collides(&w, vec3(10.5, (base_y as f32) + 1.0, 10.5)));
        // Caminar chocando el poste lateral.
        assert!(collides(&w, vec3(9.85, base_y as f32, 10.5)));
        // Pies EXACTAMENTE en lo alto (51.5): parado ENCIMA, sin colisión.
        assert!(!collides(&w, vec3(10.5, (base_y as f32) + 1.5, 10.5)));
        // El salto NO alcanza 1.5 (wiki: el jugador no salta el portón).
        let apex = JUMP_SPEED * JUMP_SPEED / (2.0 * GRAVITY);
        assert!(apex < 1.5, "vértice {} >= 1.5", apex);
        // ABIERTO (bit 2): pasable — pies dentro, sin colisión.
        w.set_variant(10, base_y, 10, 0x04);
        assert!(!collides(&w, vec3(10.5, base_y as f32, 10.5)));
        assert!(!collides(&w, vec3(10.5, (base_y as f32) + 1.0, 10.5)));
    }

    /// Fase 21B (wiki Trapdoor_2011 espesor 3/16; ROADMAP 21B §3.4): la
    /// trampilla CERRADA tiene caja FINA según la cara del soporte
    /// (floor se pisa, ceiling estorba al saltar, wall bloquea el paso);
    /// la ABIERTA es pasable (desviación documentada).
    #[test]
    fn fase21b_trapdoor_collision() {
        let mut w = World::new(WORLD_SEED);
        let base_y = 50i32;
        const T: f32 = 0.1875; // 3/16.

        // FLOOR (cara 0): caja y0..y0+T — se CAMINA ENCIMA.
        w.set(10, base_y, 10, crate::blocks::TRAPDOOR);
        w.set_variant(10, base_y, 10, 0);
        // Pies en el fondo de la celda (dentro del panel): colisión.
        assert!(collides(&w, vec3(10.5, base_y as f32, 10.5)));
        // Pies EXACTAMENTE en lo alto del panel (y0+T): parado encima.
        assert!(!collides(&w, vec3(10.5, (base_y as f32) + T, 10.5)));
        // Un poco por debajo del borde superior: colisión (penetración).
        assert!(collides(&w, vec3(10.5, (base_y as f32) + T - 0.05, 10.5)));

        // CEILING (cara 1): caja y0+1−T..y0+1 — estorba al SALTAR hacia
        // arriba pero un jugador de 1.8 bajo ella pasa.
        w.set_variant(10, base_y, 10, 1);
        // Jugador DEBAJO (pies base_y−1, cabeza base_y+0.8): pasa.
        assert!(!collides(&w, vec3(10.5, (base_y as f32) - 1.0, 10.5)));
        // Saltando (cabeza por encima de y0+1−T): colisión con el panel.
        assert!(collides(&w, vec3(10.5, (base_y as f32) + 0.3, 10.5)));

        // WALL +X (cara 2): caja fina en la cara +X del véxel (x0+1−T..
        // x0+1), altura/anchura completas — bloquea el paso pegado al
        // soporte.
        w.set_variant(10, base_y, 10, 2);
        // Jugador pegado a la cara +X (maxx > x0+1−T): colisión.
        assert!(collides(&w, vec3(10.85, base_y as f32, 10.5)));
        // Jugador lejos (en la celda −X): sin colisión con esta trampilla.
        assert!(!collides(&w, vec3(9.5, base_y as f32, 10.5)));

        // ABIERTA (bit 3): pasable en todos los estados.
        w.set_variant(10, base_y, 10, 0x08); // floor abierta.
        assert!(!collides(&w, vec3(10.5, base_y as f32, 10.5)));
        w.set_variant(10, base_y, 10, 2 | 0x08); // wall +X abierta.
        assert!(!collides(&w, vec3(10.85, base_y as f32, 10.5)));
    }

    /// Puerta de madera: CERRADA bloquea la celda completa; ABIERTA no
    /// tiene caja de colisión y deja pasar al jugador (y a los mobs).
    #[test]
    fn door_closed_blocks_and_open_has_no_collision() {
        use crate::blocks::{
            door_is_open, WOOD_DOOR_CLOSED_BOTTOM, WOOD_DOOR_CLOSED_TOP,
            WOOD_DOOR_OPEN_BOTTOM, WOOD_DOOR_OPEN_TOP,
        };
        let mut w = World::new(WORLD_SEED);
        let base_y = 50i32;
        let (x, z) = (10i32, 10i32);
        w.set(x, base_y - 1, z, crate::blocks::STONE);
        w.set(x, base_y, z, WOOD_DOOR_CLOSED_BOTTOM);
        w.set(x, base_y + 1, z, WOOD_DOOR_CLOSED_TOP);
        w.set_variant(x, base_y, z, 0);
        w.set_variant(x, base_y + 1, z, 0);
        let inside = vec3(x as f32 + 0.5, base_y as f32, z as f32 + 0.5);
        assert!(collides(&w, inside), "cerrada: bloquea el paso");
        // Un paso a través de la puerta cerrada se rechaza.
        let mut p = Player::new(vec3(9.4, base_y as f32, z as f32 + 0.5));
        assert!(p.move_axis(&w, 0, 1.2));
        assert!((p.pos.x - 9.4).abs() < 1e-6, "no atraviesa la cerrada");

        // Abrir con la interacción normal (clic derecho / redstone).
        assert!(crate::redstone::interact(&mut w, (x, base_y, z)));
        assert_eq!(w.get(x, base_y, z), WOOD_DOOR_OPEN_BOTTOM);
        assert_eq!(w.get(x, base_y + 1, z), WOOD_DOOR_OPEN_TOP);
        assert!(door_is_open(w.get(x, base_y, z)));
        assert!(!collides(&w, inside), "abierta: sin caja de colisión");
        assert!(!collides(&w, vec3(x as f32 + 0.2, base_y as f32, z as f32 + 0.2)));
        assert!(!collides(&w, vec3(x as f32 + 0.8, base_y as f32 + 0.5, z as f32 + 0.8)));
        // El jugador atraviesa la puerta abierta de un paso.
        let mut p2 = Player::new(vec3(9.4, base_y as f32, z as f32 + 0.5));
        assert!(!p2.move_axis(&w, 0, 1.2), "la abierta deja pasar");
        assert!((p2.pos.x - 10.6).abs() < 1e-4, "pos x={}", p2.pos.x);
        // Los mobs tampoco chocan con la puerta abierta.
        assert!(!crate::mobs::mob_collides(
            &w,
            vec3(x as f32 + 0.5, base_y as f32, z as f32 + 0.5),
            0.3,
            1.8
        ));
        // Al cerrarla vuelve a bloquear.
        assert!(crate::redstone::interact(&mut w, (x, base_y + 1, z)));
        assert_eq!(w.get(x, base_y, z), WOOD_DOOR_CLOSED_BOTTOM);
        assert!(collides(&w, inside));
    }

    /// Fase 21A (wiki Ladder_2011 «How ladders work»; ROADMAP 21A
    /// §3.2): la escalera NO es sólida (el jugador la atraviesa) y la
    /// mitad inferior solapando una celda LADDER activa el trepado
    /// (Space sube, Ctrl baja, sin input agarra, la caída se amortigua).
    #[test]
    fn fase21a_ladder_climb_physics() {
        let mut w = World::new(WORLD_SEED);
        let base_y = 20i32;
        // Suelo de piedra en y=20 (todo x/z 0..15) para aterrizar.
        for x in 0..16 {
            for z in 0..16 {
                w.set(x, base_y, z, crate::blocks::STONE);
            }
        }
        // Columna de escaleras en (10, 21..30, 10) — muro soporte en +X.
        for y in 21..31 {
            w.set(11, y, 10, crate::blocks::STONE);
            w.set(10, y, 10, crate::blocks::LADDER);
        }
        // La escalera NO es sólida: el jugador la atraviesa (pies en la
        // celda de la escalera, sin colisión — el suelo está debajo).
        assert!(!collides(&w, vec3(10.5, 21.0, 10.5)));
        // on_ladder: la mitad inferior (21.0..21.9) solapa la celda 21.
        assert!(on_ladder(&w, vec3(10.5, 21.0, 10.5)));
        // Lejos de la escalera: no trepa.
        assert!(!on_ladder(&w, vec3(12.5, 21.0, 12.5)));
        // Pies por ENCIMA de toda la columna: la mitad inferior ya no
        // solapa ninguna escalera.
        assert!(!on_ladder(&w, vec3(10.5, 31.5, 10.5)));

        // --- SUBIR: Space → CLIMB_SPEED (3.0 m/s) ----------------------
        let mut p = Player::new(vec3(10.5, 21.0, 10.5));
        p.set_mode(GameMode::Survival);
        let y0 = p.pos.y;
        for _ in 0..60 {
            p.update(&w, 1.0 / 60.0, Vec3::ZERO, true, false, false);
        }
        // 1 s a 3.0 m/s → +3.0 bloques (margen por sub-pasos).
        assert!(
            p.pos.y > y0 + 2.5,
            "debería subir ~3 bloques: {}",
            p.pos.y - y0
        );
        assert_eq!(p.health, MAX_HEALTH, "trepar no daña");

        // --- BAJAR: Ctrl → −CLIMB_SPEED --------------------------------
        let mut p2 = Player::new(vec3(10.5, 25.0, 10.5));
        p2.set_mode(GameMode::Survival);
        let y1 = p2.pos.y;
        for _ in 0..60 {
            p2.update(&w, 1.0 / 60.0, Vec3::ZERO, false, true, false);
        }
        assert!(
            p2.pos.y < y1 - 2.5,
            "debería bajar ~3 bloques: {}",
            y1 - p2.pos.y
        );

        // --- AGARRE: sin input → vel.y = 0, se queda donde está -------
        let mut p3 = Player::new(vec3(10.5, 25.0, 10.5));
        p3.set_mode(GameMode::Survival);
        for _ in 0..30 {
            p3.update(&w, 1.0 / 60.0, Vec3::ZERO, false, false, false);
        }
        assert!(
            (p3.pos.y - 25.0).abs() < 0.1,
            "el agarre sostiene: {}",
            p3.pos.y
        );
        assert_eq!(p3.vel.y, 0.0, "sin input, vel.y = 0 (agarre)");

        // --- AMORTIGUACIÓN: caída rápida sobre la escalera → sin daño -
        let mut p4 = Player::new(vec3(10.5, 28.0, 10.5));
        p4.set_mode(GameMode::Survival);
        p4.vel.y = -10.0; // cae rápido.
        p4.update(&w, 1.0 / 60.0, Vec3::ZERO, false, false, false);
        // Al solapar la escalera, el agarre frena (vel.y ≥ −CLIMB_SPEED)
        // y NO se acumula caída → sin daño.
        assert!(
            p4.vel.y >= -CLIMB_SPEED,
            "tope de descenso: {}",
            p4.vel.y
        );
        assert_eq!(p4.health, MAX_HEALTH, "la escalera amortigua la caída");
        assert_eq!(p4.fall_distance, 0.0, "sin caída acumulada en escalera");

        // --- Bloqueo horizontal: en escalera el input no mueve en x/z --
        let mut p5 = Player::new(vec3(10.5, 25.0, 10.5));
        p5.set_mode(GameMode::Survival);
        // wish hacia +X (derecha): la escalera lo bloquea.
        p5.update(&w, 1.0 / 60.0, vec3(1.0, 0.0, 0.0), false, false, false);
        assert_eq!(p5.vel.x, 0.0, "input horizontal bloqueado en escalera");
        assert_eq!(p5.vel.z, 0.0);
    }

    #[test]
    fn forward_and_right_orthogonal() {
        let p = Player::new(vec3(0.0, 10.0, 0.0));
        let f = p.horizontal_forward();
        let r = p.right();
        // Deben ser perpendiculares.
        assert!(f.dot(r).abs() < 1e-4);
        // Con yaw=0, forward debe mirar hacia -Z.
        assert!((f.z + 1.0).abs() < 1e-4);
    }

    #[test]
    fn raycast_hits_block_in_front() {
        let mut w = World::new(WORLD_SEED);
        // Despejar un corredor de aire alrededor del jugador. Los ojos
        // quedan en y = 20 + EYE_HEIGHT(1.62) = 21.62.
        for dx in -1..=1 {
            for dz in -6..=1 {
                for dy in -1..=5 {
                    w.set(10 + dx, 20 + dy, 10 + dz, AIR);
                }
            }
        }
        // Bloque a 2 unidades en -Z, a la altura de los ojos (y=21 ocupa
        // el rango 21..22, por donde pasa el rayo horizontal).
        w.set(10, 21, 8, crate::blocks::STONE);
        let mut p = Player::new(vec3(10.5, 20.0, 10.5));
        p.yaw = 0.0; // mira hacia -Z
        p.pitch = 0.0;
        let hit = p.raycast(&w);
        assert!(hit.is_some(), "el raycast debería golpear el bloque");
        let hit = hit.unwrap();
        assert_eq!(hit.block, IVec3::new(10, 21, 8));
        // El adyacente debe ser la celda vacía entre el jugador y el bloque.
        assert_eq!(hit.adjacent, IVec3::new(10, 21, 9));
    }

    #[test]
    fn gravity_pulls_down_and_lands() {
        let mut w = World::new(WORLD_SEED);
        // Despejar la columna (el terreno natural llega hasta ~y=38) y
        // construir un suelo plano de piedra en y=0.
        for x in 8..13 {
            for z in 8..13 {
                for y in 1..12 {
                    w.set(x, y, z, AIR);
                }
                w.set(x, 0, z, crate::blocks::STONE);
            }
        }
        let mut p = Player::new(vec3(10.5, 5.0, 10.5));
        // Simular caída hasta aterrizar.
        for _ in 0..240 {
            p.update(&w, 1.0 / 60.0, Vec3::ZERO, false, false, false);
        }
        // Debería estar de pie sobre el suelo (pies en y≈1) y en el suelo.
        assert!(p.on_ground, "el jugador debería haber aterrizado");
        assert!(p.pos.y >= 0.9 && p.pos.y <= 1.2, "pos.y={}", p.pos.y);
    }

    // --- Fase 11: agua, lava, aire y fuego ---

    /// Mundo de prueba: piedra de y=0..=20 en [40..60)×[40..60), aire
    /// encima y una piscina de agua de profundidad `depth` en
    /// [46..54)×[46..54) (y=21..21+depth). Escritura cruda + relight.
    fn pool_world(depth: i32) -> World {
        let mut w = World::new(WORLD_SEED);
        for x in 40..60 {
            for z in 40..60 {
                for y in 0..=20 {
                    w.set_raw(x, y, z, crate::blocks::STONE);
                }
                for y in 21..40 {
                    w.set_raw(x, y, z, AIR);
                }
            }
        }
        for x in 46..54 {
            for z in 46..54 {
                for y in 21..21 + depth {
                    w.set_raw(x, y, z, crate::blocks::water_id(0));
                }
            }
        }
        w.relight_full();
        w
    }

    /// Mundo de lava: igual que pool_world pero con LAVA en la piscina.
    fn lava_world() -> World {
        let mut w = World::new(WORLD_SEED);
        for x in 40..60 {
            for z in 40..60 {
                for y in 0..=20 {
                    w.set_raw(x, y, z, crate::blocks::STONE);
                }
                for y in 21..40 {
                    w.set_raw(x, y, z, AIR);
                }
            }
        }
        for x in 46..54 {
            for z in 46..54 {
                for y in 21..24 {
                    w.set_raw(x, y, z, crate::blocks::lava_id(0));
                }
            }
        }
        w.relight_full();
        w
    }

    #[test]
    fn air_drains_underwater_and_refills_out() {
        let w = pool_world(5);
        // De pie en el fondo de la piscina (pies y=21, ojos y=22.62).
        let mut p = Player::new(vec3(50.0, 21.0, 50.0));
        assert_eq!(p.air, MAX_AIR);
        assert!(p.eye_in_water(&w), "los ojos deberían estar bajo el agua");
        // 5 segundos bajo el agua = 100 ticks de drenaje.
        for _ in 0..100 {
            p.update(&w, 0.05, Vec3::ZERO, false, false, false);
        }
        assert_eq!(p.air, MAX_AIR - 100, "aire tras 5 s = {}", p.air);
        // Fuera del agua: recarga instantánea.
        p.pos = vec3(50.0, 21.0, 44.0);
        p.update(&w, 0.05, Vec3::ZERO, false, false, false);
        assert_eq!(p.air, MAX_AIR);
        // Creativo: el aire no drena nunca.
        let mut c = Player::new(vec3(50.0, 21.0, 50.0));
        c.mode = GameMode::Creative;
        for _ in 0..100 {
            c.update(&w, 0.05, Vec3::ZERO, false, false, false);
        }
        assert_eq!(c.air, MAX_AIR);
    }

    #[test]
    fn drowning_deals_two_hp_per_second() {
        // Wiki Damage: el ahogo hace 2 HP/s. Con el aire a 0, 2 s bajo
        // el agua = 4 HP. (dt=0.25: exacto en binario, acumuladores
        // deterministas.)
        let w = pool_world(5);
        let mut p = Player::new(vec3(50.0, 21.0, 50.0));
        p.air = 0;
        for _ in 0..8 {
            p.update(&w, 0.25, Vec3::ZERO, false, false, false);
        }
        assert_eq!(p.health, MAX_HEALTH - 4, "vida = {}", p.health);
    }

    #[test]
    fn lava_burns_ten_hp_per_second_and_sets_fire() {
        // Wiki Lava: 10 HP/s de contacto + fuego. Wiki Fire: el fuego
        // quema 1 HP/s hasta que el agua lo apaga.
        let w = lava_world();
        let mut p = Player::new(vec3(50.0, 21.0, 50.0));
        // 0.5 s en la lava = 5 HP; además arde.
        for _ in 0..2 {
            p.update(&w, 0.25, Vec3::ZERO, false, false, false);
        }
        assert_eq!(p.health, MAX_HEALTH - 5, "vida = {}", p.health);
        assert!(p.burning > 0.0, "el jugador debería estar ardiendo");
        // En la lava NO se ahoga (los ojos no están en agua).
        assert_eq!(p.air, MAX_AIR);
        // Salir de la lava: el fuego sigue (1 HP/s) hasta apagarse.
        p.pos = vec3(50.0, 21.0, 44.0);
        let health_before = p.health;
        for _ in 0..4 {
            p.update(&w, 0.25, Vec3::ZERO, false, false, false);
        }
        assert_eq!(p.health, health_before - 1, "fuego: 1 HP/s");
        // El contacto con agua apaga el fuego.
        p.extinguish();
        assert_eq!(p.burning, 0.0);
    }

    #[test]
    fn water_cushions_fall_damage() {
        // Wiki Water: el agua amortigua la caída — con 3 niveles de
        // profundidad se sobrevive a cualquier caída del mundo.
        let w = pool_world(3);
        let mut p = Player::new(vec3(50.0, 40.0, 50.0)); // cae desde y=40
        for _ in 0..400 {
            p.update(&w, 0.05, Vec3::ZERO, false, false, false);
            if p.on_ground {
                break;
            }
        }
        assert!(p.on_ground, "debería haber aterrizado en el fondo");
        assert_eq!(p.health, MAX_HEALTH, "3 de agua amortiguan la caída");
        // En SECO, la misma caída sí hace daño.
        let w2 = pool_world(0);
        let mut p2 = Player::new(vec3(50.0, 40.0, 50.0));
        for _ in 0..400 {
            p2.update(&w2, 0.05, Vec3::ZERO, false, false, false);
            if p2.on_ground {
                break;
            }
        }
        assert!(p2.on_ground);
        assert!(p2.health < MAX_HEALTH, "caída seca = daño (vida {})", p2.health);
    }

    #[test]
    fn swimming_slows_movement_and_rises_with_jump() {
        let w = pool_world(5);
        let mut p = Player::new(vec3(50.0, 21.0, 50.0));
        // En el agua la velocidad horizontal se reduce (~45%).
        p.update(&w, 0.05, vec3(1.0, 0.0, 0.0), false, false, false);
        assert!(
            (p.vel.x - WALK_SPEED * 0.45).abs() < 1e-3,
            "vel.x = {}",
            p.vel.x
        );
        // Con la tecla de salto se nada hacia arriba.
        p.update(&w, 0.05, Vec3::ZERO, true, false, false);
        assert!(p.vel.y > 0.0, "vel.y = {}", p.vel.y);
        // Sin input: hundición lenta (tope -2 m/s).
        p.update(&w, 0.05, Vec3::ZERO, false, false, false);
        assert!(p.vel.y >= -2.0 - 1e-6, "vel.y = {}", p.vel.y);
    }

    #[test]
    fn bow_charge_slows_movement() {
        // Fase 16A (wiki Bow 2011): "While the bow is being pulled
        // back, the player will be forced to move at sneak speed" —
        // el clon NO tiene sigilo: ×0.3 (aproximación documentada en
        // ROADMAP 16A §3).
        let mut w = World::new(WORLD_SEED);
        for x in 40..60 {
            for z in 40..60 {
                w.set_raw(x, 20, z, crate::blocks::STONE);
                for y in 21..40 {
                    w.set_raw(x, y, z, AIR);
                }
            }
        }
        w.relight_full();
        let mut p = Player::new(vec3(50.0, 21.0, 50.0));
        // Andando: velocidad normal.
        p.update(&w, 0.05, vec3(1.0, 0.0, 0.0), false, false, false);
        assert!(
            (p.vel.x - WALK_SPEED).abs() < 1e-3,
            "velocidad normal: {}",
            p.vel.x
        );
        // Cargando el arco: ×0.3.
        p.vel = Vec3::ZERO;
        p.bow_charge = 10;
        p.update(&w, 0.05, vec3(1.0, 0.0, 0.0), false, false, false);
        assert!(
            (p.vel.x - WALK_SPEED * 0.3).abs() < 1e-3,
            "velocidad cargando: {}",
            p.vel.x
        );
        // Sin cargar: vuelve a la normal.
        p.vel = Vec3::ZERO;
        p.bow_charge = 0;
        p.update(&w, 0.05, vec3(1.0, 0.0, 0.0), false, false, false);
        assert!((p.vel.x - WALK_SPEED).abs() < 1e-3);
    }

    #[test]
    fn mining_is_slower_underwater() {
        // Wiki Water: minar bajo el agua 5× más lento; en el aire + agua
        // 25×.
        let w = pool_world(5);
        let mut p = Player::new(vec3(50.0, 21.0, 50.0));
        p.update(&w, 0.05, Vec3::ZERO, false, false, false); // toca el fondo
        assert_eq!(p.mining_time_multiplier(&w), 5.0, "bajo el agua, en el suelo");
        p.on_ground = false;
        assert_eq!(p.mining_time_multiplier(&w), 25.0, "bajo el agua, en el aire");
        p.pos = vec3(50.0, 21.0, 44.0); // fuera de la piscina
        assert_eq!(p.mining_time_multiplier(&w), 1.0, "fuera del agua");
    }

    // --- Experiencia (Fase 15A; wiki Experience) ---

    #[test]
    fn xp_niveles_wiki() {
        // Tabla wiki: E(n) = 7n(n+1)/2. Nivel 9 = 315; nivel 50 = 8925.
        assert_eq!(Player::xp_for_level(0), 0);
        assert_eq!(Player::xp_for_level(1), 7);
        assert_eq!(Player::xp_for_level(9), 315);
        assert_eq!(Player::xp_for_level(50), 8925);
        // Coste de n→n+1 = (n+1)×7.
        let mut p = Player::new(vec3(0.0, 20.0, 0.0));
        assert_eq!(p.xp_to_next(), 7); // nivel 0.
        p.xp = 315; // nivel 9 exacto.
        assert_eq!(p.level(), 9);
        assert_eq!(p.xp_into_level(), 0);
        assert_eq!(p.xp_to_next(), 70); // (9+1)×7.
        p.xp = 316;
        assert_eq!(p.level(), 9);
        assert_eq!(p.xp_into_level(), 1);
        // add_xp acumula.
        p.add_xp(100);
        assert_eq!(p.xp, 416);
        assert_eq!(p.level(), 10); // E(10) = 385 ≤ 416 < E(11) = 462.
    }

    #[test]
    fn xp_gastar_niveles() {
        let mut p = Player::new(vec3(0.0, 20.0, 0.0));
        p.xp = 416; // nivel 10, progreso 31.
        // Gastar 3 niveles: xp = E(10-3) = E(7) = 7·7·8/2 = 196 (el
        // progreso fraccional se pierde — simplificación documentada).
        assert!(p.spend_levels(3));
        assert_eq!(p.xp, 196);
        assert_eq!(p.level(), 7);
        // Gastar más de lo que se tiene: NO gasta nada.
        assert!(!p.spend_levels(8));
        assert_eq!(p.xp, 196);
        // Gastar exacto hasta 0.
        assert!(p.spend_levels(7));
        assert_eq!(p.xp, 0);
        assert_eq!(p.level(), 0);
        assert!(!p.spend_levels(1), "nivel 0 no se puede gastar");
    }

    #[test]
    fn fase16d_push_tiny_sobrescribe_velocidad() {
        // Wiki Slime: el Tiny "can push" al jugador. El mob tick fija
        // push/push_timer; update() SOBREScribe vel.x/z mientras dure
        // (no acumulativa; el clon no tiene knockback — decisión
        // documentada). Sin solape, la velocidad vuelve a la wish.
        let w = World::new(WORLD_SEED);
        let mut p = Player::new(vec3(96.5, 30.0, 96.5)); // en el aire.
        // Tick 1 de solape: el empuje manda sobre la wish (0).
        p.push = vec3(-4.0, 0.0, 0.0);
        p.push_timer = 2;
        p.update(&w, 0.05, Vec3::ZERO, false, false, false);
        assert!(
            (p.vel.x + 4.0).abs() < 1e-3,
            "vel.x = push.x: {}",
            p.vel.x
        );
        assert_eq!(p.vel.z, 0.0);
        assert_eq!(p.push_timer, 1, "decae cada update");
        // Tick 2: sigue el empuje.
        p.update(&w, 0.05, Vec3::ZERO, false, false, false);
        assert!((p.vel.x + 4.0).abs() < 1e-3);
        assert_eq!(p.push_timer, 0);
        // Tick 3: sin solape -> la wish manda de nuevo (0 aquí).
        p.update(&w, 0.05, Vec3::ZERO, false, false, false);
        assert_eq!(p.vel.x, 0.0, "el empuje decae solo");
    }

    #[test]
    fn knockback_desplaza_y_amortigua() {
        let w = World::new(WORLD_SEED);
        let mut p = Player::new(vec3(96.5, 30.0, 96.5));
        p.knockback(1.0, 0.0, 6.0, 4.0);
        assert!(p.vel.x > 5.5);
        assert!(p.vel.y >= 3.5);
        assert!(p.knockback_time > 0.0);
        let x0 = p.pos.x;
        p.update(&w, 0.05, Vec3::ZERO, false, false, false);
        assert!(p.pos.x > x0, "el retroceso mueve al jugador");
        assert!(p.vel.x > 0.0);
        // Sin nuevo golpe, el retroceso termina y la wish vuelve a mandar.
        for _ in 0..8 {
            p.update(&w, 0.05, Vec3::ZERO, false, false, false);
        }
        assert_eq!(p.knockback_time, 0.0);
        p.update(&w, 0.05, Vec3::ZERO, false, false, false);
        assert_eq!(p.vel.x, 0.0);
        // Creativo: invulnerable también al retroceso.
        p.set_mode(GameMode::Creative);
        p.vel = Vec3::ZERO;
        p.knockback(1.0, 0.0, 6.0, 4.0);
        assert_eq!(p.knockback_time, 0.0);
        assert_eq!(p.vel.x, 0.0);
    }

    // ---- Fase 16E: colisión con cajas parciales (ROADMAP 16E §5) ----

    #[test]
    fn fase16e_slab_collision() {
        use crate::blocks::STONE_SLAB;
        let mut w = crate::world::World::new(WORLD_SEED);
        let (x, y, z) = (10, 40, 10); // sobre el terreno generado (aire).
        // Losa INFERIOR (variant 0): caja y..y+0.5.
        w.set(x, y, z, STONE_SLAB);
        w.set_variant(x, y, z, 0);
        // Pies a 40.0: el AABB (40..41.8) pisa la caja → colisión.
        assert!(collides(&w, vec3(x as f32 + 0.5, 40.0, z as f32 + 0.5)));
        // Pies a 40.4: sigue dentro de la media caja → colisión.
        assert!(collides(&w, vec3(x as f32 + 0.5, 40.4, z as f32 + 0.5)));
        // Pies a 40.5: ENCIMA de la losa (tocar la caja no cuenta,
        // EPS) → sin colisión: es el suelo de media altura.
        assert!(!collides(&w, vec3(x as f32 + 0.5, 40.5, z as f32 + 0.5)));
        // Losa SUPERIOR (variant 1): caja y+0.5..y+1.
        w.set_variant(x, y, z, 1);
        // Pies a 40.0: el cuerpo (40..41.8) atraviesa la caja → colisión.
        assert!(collides(&w, vec3(x as f32 + 0.5, 40.0, z as f32 + 0.5)));
        // Pies a 40.6: dentro de la caja superior → colisión.
        assert!(collides(&w, vec3(x as f32 + 0.5, 40.6, z as f32 + 0.5)));
        // Pies a 41.0: encima del borde de la celda → libre.
        assert!(!collides(&w, vec3(x as f32 + 0.5, 41.0, z as f32 + 0.5)));
    }

    #[test]
    fn fase16e_stair_collision() {
        use crate::blocks::WOOD_STAIRS;
        let mut w = crate::world::World::new(WORLD_SEED);
        let (x, y, z) = (10, 40, 10);
        w.set(x, y, z, WOOD_STAIRS);
        // Variante 0 (mira +X): caja inferior completa (40..40.5) +
        // cuarto superior en la mitad −X (respaldo, x 10..10.5).
        w.set_variant(x, y, z, 0);
        // Pies a 40.0 en cualquier punto: la caja inferior es plena.
        assert!(collides(&w, vec3(x as f32 + 0.8, 40.0, z as f32 + 0.5)));
        // Encima del peldaño (40.5) del lado ABIERTO (+X): libre —
        // el cuarto superior NO llega hasta ahí.
        assert!(!collides(&w, vec3(x as f32 + 0.8, 40.5, z as f32 + 0.5)));
        // Encima del peldaño (40.5) del lado del RESPALDO (−X): el
        // cuarto superior (x 10..10.5, y 40.5..41) bloquea.
        assert!(collides(&w, vec3(x as f32 + 0.2, 40.5, z as f32 + 0.5)));
        // Variante 2 (mira +Z): el cuarto superior pasa a ser la
        // mitad −Z (z 10..10.5).
        w.set_variant(x, y, z, 2);
        assert!(!collides(&w, vec3(x as f32 + 0.5, 40.5, z as f32 + 0.8)));
        assert!(collides(&w, vec3(x as f32 + 0.5, 40.5, z as f32 + 0.2)));
        // Variante 3 (mira −Z): cuarto superior en la mitad +Z.
        w.set_variant(x, y, z, 3);
        assert!(!collides(&w, vec3(x as f32 + 0.5, 40.5, z as f32 + 0.2)));
        assert!(collides(&w, vec3(x as f32 + 0.5, 40.5, z as f32 + 0.8)));
        // Variante 1 (mira −X): cuarto superior en la mitad +X.
        w.set_variant(x, y, z, 1);
        assert!(collides(&w, vec3(x as f32 + 0.8, 40.5, z as f32 + 0.5)));
        assert!(!collides(&w, vec3(x as f32 + 0.2, 40.5, z as f32 + 0.5)));
    }

    #[test]
    fn fase16e_double_slab_is_full_cube() {
        // La losa doble NO tiene variante ni caja parcial: celda
        // completa (regresión del pase genérico de colisión).
        use crate::blocks::STONE_DOUBLE_SLAB;
        let mut w = crate::world::World::new(WORLD_SEED);
        let (x, y, z) = (10, 40, 10);
        w.set(x, y, z, STONE_DOUBLE_SLAB);
        assert!(collides(&w, vec3(x as f32 + 0.5, 40.0, z as f32 + 0.5)));
        assert!(!collides(&w, vec3(x as f32 + 0.5, 41.0, z as f32 + 0.5)));
        assert!(!w.variants.contains_key(&(x, y, z)));
    }

    /// Fase 22A (ROADMAP 22A §3.3; wiki Cactus_2011: «When any
    /// entity, including players and mobs, touches a cactus, half a
    /// heart of damage is taken»): el contacto hace 1 HP cada 0.5 s
    /// (10 ticks — CADENCIA RELLENO), SIN knockback; creativo es
    /// invulnerable.
    #[test]
    fn fase22a_cactus_jugador() {
        let mut w = World::new(WORLD_SEED);
        // Suelo en y=44 (x 98..104, z 98..104) + SAND/cactus en
        // (101,·,100): el cactus ocupa la celda de los pies.
        for x in 98..=104 {
            for z in 98..=104 {
                w.set(x, 44, z, crate::blocks::STONE);
            }
        }
        w.set(101, 44, 100, crate::blocks::SAND);
        w.set(101, 45, 100, crate::blocks::CACTUS);
        assert_eq!(
            w.get(101, 45, 100),
            crate::blocks::CACTUS,
            "cactus válido sobre SAND"
        );
        // Jugador PEGADO al cactus (borde derecho de la caja en
        // 100.99; el barrido de contacto con TOUCH_EPS alcanza la
        // celda 101).
        let mut p = Player::new(vec3(100.69, 45.0, 100.5));
        p.set_mode(GameMode::Survival);
        // 0.5 s de contacto = 1 HP (5 updates de 0.1 s).
        for _ in 0..5 {
            p.update(&w, 0.1, Vec3::ZERO, false, false, false);
        }
        assert_eq!(p.health, 19, "1 HP por 0.5 s de contacto");
        for _ in 0..5 {
            p.update(&w, 0.1, Vec3::ZERO, false, false, false);
        }
        assert_eq!(p.health, 18, "la cadencia se mantiene");
        // Al alejarse el acumulador se reinicia: ya no hay daño.
        p.pos = vec3(99.0, 45.0, 100.5);
        for _ in 0..10 {
            p.update(&w, 0.1, Vec3::ZERO, false, false, false);
        }
        assert_eq!(p.health, 18, "lejos del cactus no hay daño");
        // Creativo: invulnerable (wiki Game mode).
        let mut pc = Player::new(vec3(100.69, 45.0, 100.5));
        pc.set_mode(GameMode::Creative);
        for _ in 0..10 {
            pc.update(&w, 0.1, Vec3::ZERO, false, false, false);
        }
        assert_eq!(pc.health, 20, "creativo es invulnerable al cactus");
    }

    /// Montado en una vagoneta, los ojos bajan al hueco interior (la
    /// cámara queda dentro, bajo el borde de la caja) y al desmontar
    /// recuperan la altura normal (o la de sigilo si se agacha).
    #[test]
    fn cart_eye_height_is_lowered_while_riding() {
        let mut p = Player::new(vec3(10.5, 50.0, 10.5));
        assert!((p.eye_pos().y - 50.0 - EYE_HEIGHT).abs() < 1e-4);
        p.riding_cart = Some(7);
        assert!((p.eye_pos().y - 50.0 - CART_EYE_HEIGHT).abs() < 1e-4);
        assert!(CART_EYE_HEIGHT < EYE_HEIGHT);
        p.riding_cart = None;
        assert!((p.eye_pos().y - 50.0 - EYE_HEIGHT).abs() < 1e-4);
    }


    #[test]
    fn fase23_hielo_resbaladizo() {
        use crate::blocks::{ICE, STONE};
        let mut w = crate::world::World::new(WORLD_SEED);
        let (x, y, z) = (40i32, 40i32, 40i32);
        // Plataforma de hielo 5×5 con muro-queso de piedra al lado para
        // comparar la fricción.
        for dx in 0..5 {
            for dz in 0..5 {
                w.set_raw(x + dx, y - 1, z + dz, ICE);
                for yy in y..=(y + 3) {
                    w.set_raw(x + dx, yy, z + dz, crate::blocks::AIR);
                }
            }
        }
        for dx in 0..5 {
            for dz in 0..5 {
                w.set_raw(x + dx + 10, y - 1, z + dz, STONE);
                for yy in y..=(y + 3) {
                    w.set_raw(x + dx + 10, yy, z + dz, crate::blocks::AIR);
                }
            }
        }
        w.relight_full();
        // Sobre hielo: acelerar y luego soltar deja velocidad residual.
        let mut p = Player::new(vec3(x as f32 + 0.5, y as f32, z as f32 + 0.5));
        // Un frame de asentamiento para quedar apoyado en el hielo.
        p.update(&w, 0.05, Vec3::ZERO, false, false, false);
        assert!(p.on_ground, "sobre el hielo");
        p.update(&w, 0.05, vec3(1.0, 0.0, 0.0), false, false, false);
        p.update(&w, 0.05, vec3(1.0, 0.0, 0.0), false, false, false);
        let v_ice = p.vel.x;
        assert!(v_ice > 0.0 && v_ice < WALK_SPEED, "acelera gradualmente: {}", v_ice);
        p.update(&w, 0.05, Vec3::ZERO, false, false, false);
        assert!(p.vel.x > 0.0, "se desliza al soltar: {}", p.vel.x);
        assert!(p.vel.x < v_ice, "la fricción reduce poco a poco");
        // Sobre piedra: la velocidad es instantánea y se detiene en seco.
        let mut q = Player::new(vec3(x as f32 + 10.5, y as f32, z as f32 + 0.5));
        q.update(&w, 0.05, Vec3::ZERO, false, false, false);
        q.update(&w, 0.05, vec3(1.0, 0.0, 0.0), false, false, false);
        assert!((q.vel.x - WALK_SPEED).abs() < 1e-3);
        q.update(&w, 0.05, Vec3::ZERO, false, false, false);
        assert_eq!(q.vel.x, 0.0);
    }


    #[test]
    fn fase23_flag_sprinting_solo_con_movimiento_real() {
        let w = sneak_platform();
        let mut p = Player::new(vec3(4.5, 21.0, 20.5));
        for _ in 0..4 {
            p.update(&w, 1.0 / 60.0, Vec3::ZERO, false, false, false);
        }
        assert!(p.on_ground);
        // Shift sin moverse: no está esprintando (aunque el input sea true).
        p.update(&w, 1.0 / 60.0, Vec3::ZERO, false, false, true);
        assert!(!p.sprinting, "parado no esprinta");
        // Shift moviéndose: sprinting=true.
        p.update(&w, 1.0 / 60.0, vec3(0.0, 0.0, -1.0), false, false, true);
        assert!(p.sprinting, "movimiento + sprint");
        // Agachado no esprinta.
        p.update(&w, 1.0 / 60.0, vec3(0.0, 0.0, -1.0), false, true, true);
        assert!(p.sneaking && !p.sprinting);
        // Al soltar Shift deja de esprintar.
        p.update(&w, 1.0 / 60.0, vec3(0.0, 0.0, -1.0), false, false, false);
        assert!(!p.sprinting);
    }

}
