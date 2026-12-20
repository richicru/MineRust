//! Logros (Fase 17D).
//!
//! Wiki: [Achievement_2011] (`.wiki_research/Achievement_2011.wiki`,
//! rev 207846 — noviembre de 2011). Citas clave del diseño congelado
//! (ROADMAP 17D):
//!
//! - «Achievements were added to Minecraft on the 19th of April, 2011
//!   in the 1.5 update» — 27 logros en ÁRBOL con prerequisitos
//!   OBLIGATORIOS.
//! - «Achievements can be completed in any game mode, including
//!   Creative» — los disparadores NO filtran por modo de juego.
//! - Trivia: «Completing achievements without their prerequisites will
//!   not count» — sin prereq, el evento se DESCARTA (no hay disparo
//!   retroactivo).
//! - Interfaz (wiki «Interface»): el fondo del árbol imita el mundo —
//!   «sand at the top with dirt spanning below, bedrock at the bottom,
//!   and ores distributed as they would be in the world» (procedural
//!   propio; sin assets de Mojang).
//! - «Achievement Get!» (trivia: «a deliberate reference to a
//!   decade-old proto-meme» — NO es un error gramatical).
//!
//! ALCANCE (ROADMAP 17D §1): 21 de 27 implementados; 6 FUERA porque
//! sus sistemas no existen en el clon (azada/trigo/cultivo, pastel/
//! leche, saddle/montura, pesca, 1 km de raíl en un mundo 192×192).
//! Los OUT se siguen MOSTRANDO en el árbol (el árbol de vanilla es
//! fijo) pero NUNCA se desbloquean.
//!
//! Persistencia: máscara u32 (bits 0..26) al FINAL de la cola del
//! guardado (save v22; `LoadedGame::achv_mask`). Los popups NO se
//! persisten (son UI en vivo).

use macroquad::prelude::*;
use std::collections::VecDeque;

use crate::blocks;
use crate::items;
use crate::mobs::MobKind;
use crate::world::Dim;

/// Número de logros del árbol Achievement_2011 (27 caben en u32).
pub const COUNT: usize = 27;

/// Sentinel de «sin prerequisito» (Taking Inventory, bit 0).
pub const NO_PREREQ: usize = usize::MAX;

/// Icono de un logro: bloque (tile del atlas) o ítem (rejilla de
/// iconos). Desde la Fase 18C TODOS los logros implementados tienen
/// icono real (Delicious Fish → Cooked Fish); la variante gris
/// neutro que usaba el nodo 14 se eliminó (dead code).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Block(u8),
    Item(u16),
}

/// Nombres ORIGINAL (inglés), como los ítems del clon («Oak Planks»).
pub const NAMES: [&str; COUNT] = [
    "Taking Inventory",
    "Getting Wood",
    "Benchmarking",
    "Time to Farm!",
    "Bake Bread",
    "The Lie",
    "Time to Strike!",
    "Monster Hunter",
    "Sniper Duel",
    "Cow Tipper",
    "When Pigs Fly",
    "Time to Mine!",
    "Getting an Upgrade",
    "Hot Topic",
    "Delicious Fish",
    "Acquire Hardware",
    "On A Rail",
    "DIAMONDS!",
    "Enchanter",
    "Overkill",
    "Librarian",
    "We Need to Go Deeper",
    "Return to Sender",
    "Into Fire",
    "Local Brewery",
    "The End?",
    "The End.",
];

/// Descripciones en español, fieles a la columna «Description» de la
/// wiki Achievement_2011.
pub const DESCRIPTIONS: [&str; COUNT] = [
    "Abre tu inventario.",
    "Golpea un árbol hasta que cae un bloque de madera.",
    "Fabrica una mesa de trabajo con cuatro tablones de madera.",
    "Usa tablones y palos para fabricar una azada de madera.",
    "Convierte trigo en pan.",
    "Hornea un pastel con trigo, azúcar, leche y huevos.",
    "Usa tablones y palos para fabricar una espada de madera.",
    "Ataca y destruye a un monstruo.",
    "Mata a un esqueleto con una flecha desde más de 50 metros.",
    "Mata vacas para cosechar cuero.",
    "Usa una silla para montar un cerdo y que este sufra daño por caída.",
    "Usa tablones y palos para fabricar un pico de madera.",
    "Construye un pico mejor (pico de piedra).",
    "Construye un horno con ocho bloques de adoquín.",
    "Pescas y cocina un pez.",
    "Funde un lingote de hierro.",
    "Viaja en vagoneta al menos 1 km en una sola dirección desde donde empezaste.",
    "Consigue diamantes usando tus herramientas de hierro.",
    "Usa un libro, obsidiana y diamantes para construir una mesa de encantamientos.",
    "Inflige 8 corazones de daño en un solo golpe.",
    "Construye estanterías para mejorar tu mesa de encantamientos.",
    "Construye un portal al Nether. (Se recibe al cruzarlo)",
    "Destruye a un Ghast con una bola de fuego.",
    "Arráncale la vara a un Blaze.",
    "Destila una poción.",
    "Localiza el End. (Se recibe al entrar en el End)",
    "Derrota al Ender Dragon.",
];

/// Prerequisitos del árbol (wiki «Prerequisites»). Invariante testeada:
/// todo prereq tiene id MENOR que el logro; los prereqs de los
/// implementados son implementados (cadena cerrada — ROADMAP 17D §1).
pub const PREREQ: [usize; COUNT] = [
    NO_PREREQ, // 0 Taking Inventory
    0,         // 1 Getting Wood
    1,         // 2 Benchmarking
    2,         // 3 Time to Farm! (Fase 18A: azada de madera)
    3,         // 4 Bake Bread (Fase 18A: pan)
    3,         // 5 The Lie (Fase 18B: Time to Farm!)
    2,         // 6 Time to Strike!
    6,         // 7 Monster Hunter
    7,         // 8 Sniper Duel
    6,         // 9 Cow Tipper
    9,         // 10 When Pigs Fly (Fase 18D: Cow Tipper)
    2,         // 11 Time to Mine!
    11,        // 12 Getting an Upgrade
    11,        // 13 Hot Topic
    13,        // 14 Delicious Fish (Fase 18C: Hot Topic)
    13,        // 15 Acquire Hardware
    15,        // 16 On A Rail (OUT)
    15,        // 17 DIAMONDS!
    17,        // 18 Enchanter
    18,        // 19 Overkill
    18,        // 20 Librarian
    17,        // 21 We Need to Go Deeper
    21,        // 22 Return to Sender
    21,        // 23 Into Fire
    23,        // 24 Local Brewery
    23,        // 25 The End?
    25,        // 26 The End.
];

/// Iconos REUSADOS (la rejilla de iconos está llena — 149 ítems tras
/// la silla de 18D; ROADMAP 17D §5): bloques → tile del atlas; ítems
/// → índice de la rejilla. Desde la 18C todos tienen icono real
/// (Delicious Fish → Cooked Fish, icono 147; When Pigs Fly → Saddle,
/// icono 148).
pub const ICONS: [Icon; COUNT] = [
    Icon::Item(items::BOOK),            // 0 Taking Inventory
    Icon::Block(blocks::OAK_LOG),       // 1 Getting Wood
    Icon::Block(blocks::CRAFTING_TABLE), // 2 Benchmarking
    Icon::Item(items::WHEAT),           // 3 Time to Farm! (OUT)
    Icon::Item(items::BREAD),           // 4 Bake Bread (OUT)
    Icon::Item(items::CAKE),            // 5 The Lie (Fase 18B: pastel)
    Icon::Item(items::WOODEN_SWORD),    // 6 Time to Strike!
    Icon::Item(items::BONE),            // 7 Monster Hunter
    Icon::Item(items::BOW),             // 8 Sniper Duel
    Icon::Item(items::LEATHER),         // 9 Cow Tipper
    Icon::Item(items::SADDLE),          // 10 When Pigs Fly (Fase 18D: silla)
    Icon::Item(items::WOODEN_PICKAXE),  // 11 Time to Mine!
    Icon::Item(items::STONE_PICKAXE),   // 12 Getting an Upgrade
    Icon::Block(blocks::FURNACE),       // 13 Hot Topic
    Icon::Item(items::COOKED_FISH),     // 14 Delicious Fish (Fase 18C: pescado cocido)
    Icon::Item(items::IRON_INGOT),      // 15 Acquire Hardware
    Icon::Block(blocks::RAIL),          // 16 On A Rail (OUT)
    Icon::Item(items::DIAMOND),         // 17 DIAMONDS!
    Icon::Block(blocks::ENCHANTMENT_TABLE), // 18 Enchanter
    Icon::Item(items::DIAMOND_SWORD),   // 19 Overkill
    Icon::Block(blocks::BOOKSHELF),     // 20 Librarian
    Icon::Block(blocks::OBSIDIAN),      // 21 We Need to Go Deeper
    Icon::Item(items::GHAST_TEAR),      // 22 Return to Sender
    Icon::Item(items::BLAZE_ROD),       // 23 Into Fire
    Icon::Item(items::POTION_MUNDANE),  // 24 Local Brewery
    Icon::Item(items::EYE_OF_ENDER),    // 25 The End?
    Icon::Block(blocks::DRAGON_EGG),    // 26 The End.
];

/// Logros IMPLEMENTADOS (true) vs FUERA de alcance (false — sus
/// sistemas no existen en el clon; ROADMAP 17D §1). Los OUT nunca se
/// desbloquean (`unlock` los rechaza).
pub const IMPLEMENTED: [bool; COUNT] = [
    true,  // 0 Taking Inventory
    true,  // 1 Getting Wood
    true,  // 2 Benchmarking
    true,  // 3 Time to Farm! (Fase 18A: azada + cultivo de trigo)
    true,  // 4 Bake Bread (Fase 18A: trigo + receta de pan)
    true,  // 5 The Lie (Fase 18B: fabricar el pastel)
    true,  // 6 Time to Strike!
    true,  // 7 Monster Hunter
    true,  // 8 Sniper Duel
    true,  // 9 Cow Tipper
    true,  // 10 When Pigs Fly (Fase 18D: daño por caída montado)
    true,  // 11 Time to Mine!
    true,  // 12 Getting an Upgrade
    true,  // 13 Hot Topic
    true,  // 14 Delicious Fish (Fase 18C: cocinar pescado en el horno)
    true,  // 15 Acquire Hardware
    false, // 16 On A Rail (1 km imposible en 192×192)
    true,  // 17 DIAMONDS!
    true,  // 18 Enchanter
    true,  // 19 Overkill
    true,  // 20 Librarian
    true,  // 21 We Need to Go Deeper
    true,  // 22 Return to Sender
    true,  // 23 Into Fire
    true,  // 24 Local Brewery
    true,  // 25 The End?
    true,  // 26 The End.
];

/// Layout del árbol: (columna 0..11, fila 0..10) por logro. La columna
/// es la PROFUNDIDAD del nodo en el árbol (cada arista prereq→hijo une
/// columnas adyacentes) y la fila reparte las ramas (farm arriba,
/// combate en medio, minería abajo). Corrección B4: antes el layout en
/// cascada colocaba etiquetas/nodos apilados y aristas que cruzaban
/// nodos y textos; este reparto garantiza celdas únicas, sin cruces
/// entre aristas y sin que ninguna arista pase por un nodo ajeno
/// (invariante en `tree_layout_has_no_crossings`). Como en Java 1.0,
/// los nombres se muestran en un tooltip al pasar el ratón (no debajo
/// de cada icono).
pub const LAYOUT: [(f32, f32); COUNT] = [
    (0.0, 0.0),  // 0 Taking Inventory
    (1.0, 1.0),  // 1 Getting Wood
    (2.0, 2.0),  // 2 Benchmarking
    (3.0, 0.0),  // 3 Time to Farm!
    (4.0, 0.0),  // 4 Bake Bread
    (4.0, 1.0),  // 5 The Lie
    (3.0, 3.0),  // 6 Time to Strike!
    (4.0, 4.0),  // 7 Monster Hunter
    (5.0, 3.0),  // 8 Sniper Duel
    (4.0, 6.0),  // 9 Cow Tipper
    (5.0, 5.0),  // 10 When Pigs Fly
    (3.0, 8.0),  // 11 Time to Mine!
    (4.0, 9.0),  // 12 Getting an Upgrade
    (4.0, 7.0),  // 13 Hot Topic
    (5.0, 6.0),  // 14 Delicious Fish
    (5.0, 8.0),  // 15 Acquire Hardware
    (6.0, 9.0),  // 16 On A Rail
    (6.0, 8.0),  // 17 DIAMONDS!
    (7.0, 7.0),  // 18 Enchanter
    (8.0, 8.0),  // 19 Overkill
    (8.0, 6.0),  // 20 Librarian
    (7.0, 9.0),  // 21 We Need to Go Deeper
    (8.0, 10.0), // 22 Return to Sender
    (8.0, 9.0),  // 23 Into Fire
    (9.0, 10.0), // 24 Local Brewery
    (9.0, 9.0),  // 25 The End?
    (10.0, 9.0), // 26 The End.
];

/// Máximo de columna/fila del layout (para normalizar a pantalla).
pub const LAYOUT_COLS: f32 = 11.0;
pub const LAYOUT_ROWS: f32 = 10.0;

/// Duración de cada popup «Achievement Get!» en segundos (RELLENO
/// documentado — la wiki no da duración; ROADMAP 17D §5).
pub const POPUP_SECS: f32 = 4.0;

/// Fundido de entrada/salida del popup (relleno documentado).
pub const POPUP_FADE: f32 = 0.3;

/// Eventos que [`crate::mobs::MobManager`] ENCOLA para que main.rs
/// (dueño de `Boot.achv`) los aplique — MobManager no conoce al Boot.
/// Patrón established: `dragon_just_died` (flag que main.rs consume).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AchvEvent {
    /// Un mob de este tipo murió atribuido al jugador (Monster Hunter
    /// si es hostil — [`is_monster`]).
    MonsterKilled(MobKind),
    /// Un esqueleto murió por flecha del jugador a >50 m (Sniper
    /// Duel; la medición vive en el sitio de golpe de flecha, mobs.rs).
    SniperDuel,
    /// Un ghast murió por su propio fireball desviado (Return to
    /// Sender; mobs.rs ~3797-3816).
    GhastFireballKill,
    /// El mob MONTADO por el jugador sufrió daño por caída al
    /// aterrizar (When Pigs Fly; wiki Achievement_2011: «Use a
    /// saddle to ride a pig, then have the pig ... get hurt from
    /// fall damage while riding it»). Encolado por mobs.rs cuando el
    /// cerdo ensillado aterriza con fall_distance > SAFE_FALL y dmg
    /// > 0. En 1.0 el jugador NO recibe daño montado («as of Beta
    /// 1.6» — desviación documentada ROADMAP 18D §3.5).
    RiddenFallDamage,
}

/// ¿Cuenta como «monstruo» para Monster Hunter? (ROADMAP 17D §2):
/// TODOS los hostiles del clon; los pasivos (Pig/Sheep/Cow/Chicken) y
/// EndCrystal NO cuentan. El dragón SÍ (está en el set; su muerte
/// dispara también The End. — documentado).
pub fn is_monster(kind: MobKind) -> bool {
    matches!(
        kind,
        MobKind::Zombie
            | MobKind::Skeleton
            | MobKind::Creeper
            | MobKind::Spider
            | MobKind::Slime
            | MobKind::Ghast
            | MobKind::Blaze
            | MobKind::ZombiePigman
            | MobKind::MagmaCube
            | MobKind::Enderman
            | MobKind::EnderDragon
    )
}

/// Estado de logros del mundo (persistido como máscara u32, save
/// v22). Los popups en cola son UI en vivo (NO se persisten).
#[derive(Clone, Debug)]
pub struct Achievements {
    /// Máscara de logros CONSEGUIROS (bit i = logro i).
    pub mask: u32,
    /// Logros esperando su turno de popup (FIFO).
    queue: VecDeque<usize>,
    /// Logro mostrado ahora (None = nada en pantalla).
    current: Option<usize>,
    /// Segundos restantes del popup actual.
    t: f32,
}

impl Achievements {
    /// Mundo nuevo: ningún logro conseguido.
    pub fn new() -> Achievements {
        Achievements {
            mask: 0,
            queue: VecDeque::new(),
            current: None,
            t: 0.0,
        }
    }

    /// Estado inicial desde una máscara persistida (save v22; los
    /// guardados ≤ v21 migran con 0).
    pub fn with_mask(mask: u32) -> Achievements {
        Achievements {
            mask,
            queue: VecDeque::new(),
            current: None,
            t: 0.0,
        }
    }

    /// ¿El logro `id` está conseguido?
    pub fn has(&self, id: usize) -> bool {
        id < COUNT && (self.mask >> id) & 1 != 0
    }

    /// Nº de logros consecuídos (de los 27 del árbol).
    pub fn count(&self) -> usize {
        (0..COUNT).filter(|i| self.has(*i)).count()
    }

    /// Nombres (originales) de los logros consecuídos, en orden de bit.
    pub fn earned_names(&self) -> Vec<&'static str> {
        (0..COUNT).filter(|i| self.has(*i)).map(|i| NAMES[i]).collect()
    }

    /// ¿Hay un popup en pantalla (o en cola)?
    pub fn popup_active(&self) -> bool {
        self.current.is_some() || !self.queue.is_empty()
    }

    /// Encola un popup (lo muestra YA si no hay ninguno).
    fn enqueue(&mut self, id: usize) {
        if self.current.is_none() {
            self.current = Some(id);
            self.t = POPUP_SECS;
        } else {
            self.queue.push_back(id);
        }
    }

    /// Desbloquea `id` si es posible: implementado + prerequisito YA
    /// conseguido (wiki trivia: «Completing achievements without their
    /// prerequisites will not count» — sin prereq, el evento se
    /// descarta; NO hay disparo retroactivo). Devuelve si se
    /// desbloqueó (true = popup encolado).
    pub fn unlock(&mut self, id: usize) -> bool {
        if id >= COUNT || !IMPLEMENTED[id] || self.has(id) {
            return false;
        }
        let p = PREREQ[id];
        if p != NO_PREREQ && !self.has(p) {
            return false;
        }
        self.mask |= 1u32 << id;
        self.enqueue(id);
        true
    }

    /// Aplica un evento de [`MobManager`] (cola `achv_events`).
    pub fn apply_event(&mut self, ev: AchvEvent) {
        match ev {
            AchvEvent::MonsterKilled(kind) => {
                if is_monster(kind) {
                    self.unlock(7); // Monster Hunter
                }
            }
            AchvEvent::SniperDuel => {
                self.unlock(8); // Sniper Duel
            }
            AchvEvent::GhastFireballKill => {
                self.unlock(22); // Return to Sender
            }
            AchvEvent::RiddenFallDamage => {
                self.unlock(10); // When Pigs Fly (Fase 18D)
            }
        }
    }

    // --- Disparadores (ROADMAP 17D §2) -------------------------------

    /// Bit 0 Taking Inventory: abrir el inventario (tecla E y comando
    /// IA `inventory open`). Cualquier modo (wiki).
    pub fn on_inventory_open(&mut self) {
        self.unlock(0);
    }

    /// Bits 1/9/17/23 (pickup por contacto — `DropManager::update`
    /// devuelve los ítems recogidos): OAK_LOG, LEATHER, DIAMOND,
    /// BLAZE_ROD.
    pub fn on_pickup(&mut self, item: u16) {
        match item {
            x if x == blocks::OAK_LOG as u16 => {
                self.unlock(1); // Getting Wood
            }
            x if x == items::LEATHER => {
                self.unlock(9); // Cow Tipper
            }
            x if x == items::DIAMOND => {
                self.unlock(17); // DIAMONDS!
            }
            x if x == items::BLAZE_ROD => {
                self.unlock(23); // Into Fire
            }
            _ => {}
        }
    }

    /// Bits 2/3/4/6/11/12/13/18/20 (fabricación — `craft_output_click`):
    /// mesa de trabajo, azada de madera, pan, cualquier espada, pico de
    /// madera, pico de piedra, horno, mesa de encantamientos,
    /// estantería.
    pub fn on_craft(&mut self, item: u16) {
        match item {
            x if x == blocks::CRAFTING_TABLE as u16 => {
                self.unlock(2); // Benchmarking
            }
            x if x == items::WOODEN_HOE => {
                self.unlock(3); // Time to Farm! (Fase 18A)
            }
            x if x == items::BREAD => {
                self.unlock(4); // Bake Bread (Fase 18A)
            }
            // Fase 18B (ROADMAP 18B §7; wiki Cake_2011 §Achievements:
            // «A cake must be made in order to complete the "The Lie"
            // achievement»): PREREQ 3 (Time to Farm!, 18A).
            x if x == items::CAKE => {
                self.unlock(5); // The Lie
            }
            x if x == items::WOODEN_SWORD
                || x == items::STONE_SWORD
                || x == items::IRON_SWORD
                || x == items::DIAMOND_SWORD =>
            {
                self.unlock(6); // Time to Strike!
            }
            x if x == items::WOODEN_PICKAXE => {
                self.unlock(11); // Time to Mine!
            }
            x if x == items::STONE_PICKAXE => {
                self.unlock(12); // Getting an Upgrade
            }
            x if x == blocks::FURNACE as u16 => {
                self.unlock(13); // Hot Topic
            }
            x if x == blocks::ENCHANTMENT_TABLE as u16 => {
                self.unlock(18); // Enchanter
            }
            x if x == blocks::BOOKSHELF as u16 => {
                self.unlock(20); // Librarian
            }
            _ => {}
        }
    }

    /// Bit 19 Overkill: un golpe cuerpo a cuerpo inflige ≥16 HP (8
    /// corazones × 2 HP — wiki Overkill). Alcanzable: diamante 7 +
    /// Sharpness V 5 + Fuerza II 6 = 18 (ROADMAP 17D §6).
    pub fn on_big_hit(&mut self, dmg: i32) {
        if dmg >= 16 {
            self.unlock(19);
        }
    }

    /// Bit 15 Acquire Hardware: el horno COMPLETA una fundición que
    /// produce un lingote de hierro (la wiki 2011 dice «Smelt an iron
    /// ingot»; el pickup de la wiki actual es de otra época —
    /// documentado). Bit 14 Delicious Fish (Fase 18C; wiki
    /// Achievement_2011 trivia: «can be obtained by cooking any
    /// fish, even if you didn't catch the fish yourself»): el horno
    /// COMPLETA una fundición con salida Cooked Fish — da igual si el
    /// pescado se pesca con la caña o se consigue por cualquier otra
    /// vía (ROADMAP 18C §4).
    pub fn on_smelt(&mut self, item: u16) {
        if item == items::IRON_INGOT {
            self.unlock(15);
        }
        if item == items::COOKED_FISH {
            self.unlock(14);
        }
    }

    /// Bit 24 Local Brewery: una operación de brewing COMPLETA y al
    /// menos una botella se transforma (tick_brewing compara antes /
    /// después — `BrewState::tick` ya devuelve bool).
    pub fn on_brew(&mut self) {
        self.unlock(24);
    }

    /// Bits 21/25 (cambio de dimensión — `switch_dimension`): entrar
    /// al Nether / al End. El comando IA `dim` pasa por la misma ruta
    /// (documentado). La muerte/respawn va al Overworld → NO dispara.
    pub fn on_dimension(&mut self, dim: Dim) {
        match dim {
            Dim::Nether => {
                self.unlock(21); // We Need to Go Deeper
            }
            Dim::End => {
                self.unlock(25); // The End?
            }
            Dim::Overworld => {}
        }
    }

    /// Bit 26 The End.: el Ender Dragon ha muerto
    /// (`dragon_just_died`, main.rs).
    pub fn on_dragon_killed(&mut self) {
        self.unlock(26);
    }

    /// Avanza el temporizador del popup (se llama con el tick de
    /// juego; se congela en pausa — relleno documentado).
    pub fn tick(&mut self, dt: f32) {
        if self.current.is_none() {
            // Nada en pantalla: coge el siguiente de la cola.
            if let Some(id) = self.queue.pop_front() {
                self.current = Some(id);
                self.t = POPUP_SECS;
            }
            return;
        }
        self.t -= dt;
        if self.t <= 0.0 {
            self.current = self.queue.pop_front();
            self.t = if self.current.is_some() { POPUP_SECS } else { 0.0 };
        }
    }
}

// --- Dibujo -----------------------------------------------------------

/// Opacidad del popup dado el temporizador restante (fundido de
/// entrada/salida POPUP_FADE segundos).
fn popup_alpha(t: f32) -> f32 {
    let elapsed = POPUP_SECS - t;
    let a_in = (elapsed / POPUP_FADE).clamp(0.0, 1.0);
    let a_out = (t / POPUP_FADE).clamp(0.0, 1.0);
    a_in.min(a_out)
}

/// Dibuja el popup «Achievement Get!» (overlay ARRIBA A LA DERECHA —
/// relleno documentado, ROADMAP 17D §5): caja oscura + borde dorado +
/// icono + «¡Logro conseguido!» (dorado) + nombre ORIGINAL (blanco).
pub fn draw_popup(boot: &crate::Boot) {
    let Some(id) = boot.achv.current else {
        return;
    };
    let sw = screen_width();
    let w = 340.0;
    let h = 64.0;
    let x = sw - w - 16.0;
    let y = 16.0;
    let a = popup_alpha(boot.achv.t);
    if a <= 0.0 {
        return;
    }
    // Caja + borde dorado.
    draw_rectangle(x, y, w, h, Color::new(0.08, 0.08, 0.08, 0.88 * a));
    draw_rectangle_lines(
        x,
        y,
        w,
        h,
        2.0,
        Color::new(0.9, 0.75, 0.2, a),
    );
    // Icono del logro (36 px, reuso del helper de inventory_ui).
    let ir = Rect {
        x: x + 12.0,
        y: y + (h - 40.0) / 2.0,
        w: 40.0,
        h: 40.0,
    };
    draw_icon(boot, ICONS[id], ir, 1.0 * a);
    // Textos.
    let line1 = "¡Logro conseguido!";
    draw_text(
        line1,
        x + 62.0,
        y + 26.0,
        17.0,
        Color::new(0.95, 0.85, 0.3, a),
    );
    draw_text(NAMES[id], x + 62.0, y + 50.0, 17.0, Color::new(1.0, 1.0, 1.0, a));
}

/// Dibuja el icono de un logro dentro de `r` (bloque: tile del atlas;
/// ítem: rejilla de iconos; None: gris neutro). `alpha` atenúa el
/// icono (nodos bloqueados del árbol).
pub fn draw_icon(boot: &crate::Boot, icon: Icon, r: Rect, alpha: f32) {
    match icon {
        Icon::Block(b) => {
            let item = b as u16;
            crate::inventory_ui::draw_item_icon(
                &boot.atlas,
                &boot.item_icons,
                item,
                r,
                r.w.min(r.h) * 0.9,
            );
        }
        Icon::Item(it) => {
            crate::inventory_ui::draw_item_icon(
                &boot.atlas,
                &boot.item_icons,
                it,
                r,
                r.w.min(r.h) * 0.9,
            );
        }
    }
    if alpha < 1.0 {
        // Atenuado (nodo bloqueado): velo negro semitransparente.
        draw_rectangle(
            r.x,
            r.y,
            r.w,
            r.h,
            Color::new(0.0, 0.0, 0.0, (1.0 - alpha) * 0.6),
        );
    }
}

/// Corrección B4/B1: texto de ayuda del árbol. Separador «·» (glifo
/// presente en la fuente); antes «Esc — volver…» usaba «—» (recuadro □).
pub const TREE_HINT: &str = "Esc · volver al menú de pausa";

/// Corrección B4: rectángulo del tooltip (nombre + descripción) que
/// aparece JUNTO AL CURSOR al pasar el ratón por un nodo (como en Java
/// 1.0, donde los nombres no están impresos bajo cada icono). Se mantiene
/// dentro de la pantalla y por encima de la banda del pie (sh - 44), así
/// nunca se superpone al aviso «Esc · volver al menú de pausa».
pub fn tooltip_rect(mx: f32, my: f32, w: f32, h: f32, sw: f32, sh: f32) -> Rect {
    let x = (mx + 14.0)
        .max(8.0)
        .min((sw - w - 8.0).max(8.0));
    let y = (my - h - 12.0)
        .max(8.0)
        .min((sh - 44.0 - h).max(8.0));
    Rect { x, y, w, h }
}

/// Hash determinista para los «minerales» del fondo (sin RNG estado).
fn speck_hash(cx: u32, cy: u32) -> u32 {
    let mut h = cx.wrapping_mul(73856093) ^ cy.wrapping_mul(19349663);
    h ^= h >> 13;
    h = h.wrapping_mul(1274126177);
    h ^ (h >> 16)
}

/// Dibuja la pantalla del ÁRBOL de logros (Screen::Achievements):
/// fondo procedural según wiki Interface («sand at the top with dirt
/// spanning below, bedrock at the bottom, and ores distributed as they
/// would be in the world»), 27 nodos SOLO con icono (marco + icono,
/// como el árbol de Java 1.0) unidos por líneas prereq→hijo.
/// Desbloqueado = color + borde dorado; bloqueado = atenuado gris.
/// El nombre y la descripción del logro bajo el ratón se muestran en un
/// tooltip junto al cursor (corrección B4: antes los nombres iban
/// impresos bajo cada nodo y se solapaban con la fila siguiente y con
/// las líneas). Título «Logros» + contador «n/27».
pub fn draw_tree(boot: &crate::Boot) {
    let sw = screen_width();
    let sh = screen_height();

    // --- Fondo procedural (wiki Interface) ---
    let sand_top = sh * 0.16;
    let bedrock_top = sh * 0.84;
    draw_rectangle(0.0, 0.0, sw, sand_top, Color::new(0.76, 0.71, 0.53, 1.0)); // arena
    draw_rectangle(0.0, sand_top, sw, bedrock_top - sand_top, Color::new(0.36, 0.26, 0.17, 1.0)); // tierra
    draw_rectangle(0.0, bedrock_top, sw, sh - bedrock_top, Color::new(0.22, 0.22, 0.22, 1.0)); // bedrock
    // «Minerales» repartidos como en el mundo (puntos en la tierra):
    // hash determinista por celda de 28 px; carbón/hierro/diamante.
    let cell = 28.0;
    let mut cy = 0u32;
    let mut y = sand_top;
    while y < bedrock_top {
        let mut cx = 0u32;
        let mut x = 0.0;
        while x < sw {
            let h = speck_hash(cx, cy);
            if h % 23 == 0 {
                let (col, sz) = if h % 97 == 0 {
                    (Color::new(0.55, 0.75, 0.85, 1.0), 5.0) // diamante
                } else if h % 53 == 0 {
                    (Color::new(0.72, 0.6, 0.4, 1.0), 5.0) // hierro
                } else {
                    (Color::new(0.16, 0.16, 0.16, 1.0), 6.0) // carbón
                };
                draw_rectangle(x + 8.0, y + 8.0, sz, sz, col);
            }
            x += cell;
            cx += 1;
        }
        y += cell;
        cy += 1;
    }

    // --- Título + contador ---
    let title = "Logros";
    let tw = measure_text(title, None, 30, 1.0).width;
    draw_rectangle(0.0, 0.0, sw, 52.0, Color::new(0.0, 0.0, 0.0, 0.55));
    draw_text(title, (sw - tw) / 2.0, 36.0, 30.0, WHITE);
    let counter = format!("{}/{}", boot.achv.count(), COUNT);
    let cw = measure_text(&counter, None, 18, 1.0).width;
    draw_text(&counter, sw - cw - 16.0, 34.0, 18.0, Color::new(0.9, 0.75, 0.2, 1.0));

    // --- Geometría de nodos ---
    let margin_x = 80.0;
    let top = 70.0;
    let bottom = 56.0;
    let cell_w = (sw - 2.0 * margin_x) / LAYOUT_COLS;
    let cell_h = (sh - top - bottom) / LAYOUT_ROWS;
    let node = |id: usize| -> (f32, f32) {
        let (c, r) = LAYOUT[id];
        (margin_x + c * cell_w, top + r * cell_h)
    };

    // --- Líneas prereq → hijo ---
    for id in 0..COUNT {
        let p = PREREQ[id];
        if p == NO_PREREQ {
            continue;
        }
        let (x1, y1) = node(p);
        let (x2, y2) = node(id);
        let done = boot.achv.has(p) && boot.achv.has(id);
        let col = if done {
            Color::new(0.9, 0.75, 0.2, 0.95)
        } else {
            Color::new(0.62, 0.62, 0.62, 0.85)
        };
        // De centro a centro (los marcos opacos de los nodos, pintados
        // después, tapan los extremos: como en Java 1.0 las líneas unen
        // marcos y nunca se ven por encima de un icono).
        draw_line(x1, y1, x2, y2, 2.5, col);
    }

    // --- Nodos (SOLO icono + marco; el nombre va en el tooltip) ---
    let icon_sz = 40.0;
    for id in 0..COUNT {
        let (x, y) = node(id);
        let done = boot.achv.has(id);
        let ir = Rect {
            x: x - icon_sz / 2.0,
            y: y - icon_sz / 2.0,
            w: icon_sz,
            h: icon_sz,
        };
        // Caja del nodo (opaca para tapar las líneas que llegan a su
        // centro y para que el icono se lea sobre la tierra).
        draw_rectangle(
            ir.x - 4.0,
            ir.y - 4.0,
            ir.w + 8.0,
            ir.h + 8.0,
            Color::new(0.07, 0.07, 0.08, 0.92),
        );
        draw_icon(boot, ICONS[id], ir, if done { 1.0 } else { 0.55 });
        if done {
            draw_rectangle_lines(
                ir.x - 4.0,
                ir.y - 4.0,
                ir.w + 8.0,
                ir.h + 8.0,
                2.0,
                Color::new(0.9, 0.75, 0.2, 1.0),
            );
        } else {
            draw_rectangle_lines(
                ir.x - 4.0,
                ir.y - 4.0,
                ir.w + 8.0,
                ir.h + 8.0,
                2.0,
                Color::new(0.4, 0.4, 0.4, 1.0),
            );
        }
    }

    // --- Tooltip junto al cursor: nombre + descripción del logro bajo
    // el ratón (como en Java 1.0, que muestra el tooltip del logro al
    // pasar por encima; el hover es SOLO visual, no cambia estado). Se
    // coloca con `tooltip_rect` para no salir de pantalla ni pisar la
    // banda del pie. ---
    let (mx, my) = mouse_position();
    let mut hovered: Option<usize> = None;
    for id in 0..COUNT {
        let (x, y) = node(id);
        if (mx - x).abs() <= icon_sz / 2.0 + 4.0 && (my - y).abs() <= icon_sz / 2.0 + 4.0 {
            hovered = Some(id);
            break;
        }
    }
    if let Some(id) = hovered {
        let name = NAMES[id];
        let desc = DESCRIPTIONS[id];
        let nw = measure_text(name, None, 18, 1.0).width;
        let dw = measure_text(desc, None, 16, 1.0).width;
        let bw = nw.max(dw) + 24.0;
        let bh = 60.0;
        let r = tooltip_rect(mx, my, bw, bh, sw, sh);
        // Marco púrpura + fondo oscuro (estilo de tooltip de Java 1.0).
        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.08, 0.02, 0.14, 0.94));
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, Color::new(0.55, 0.25, 0.85, 1.0));
        let name_col = if boot.achv.has(id) {
            Color::new(1.0, 0.9, 0.45, 1.0)
        } else {
            Color::new(0.82, 0.82, 0.82, 1.0)
        };
        draw_text(name, r.x + 12.0, r.y + 24.0, 20.0, name_col);
        draw_text(desc, r.x + 12.0, r.y + 47.0, 16.0, Color::new(0.96, 0.96, 1.0, 1.0));
    }

    // --- Hint (sin glifos ausentes) ---
    let hint = TREE_HINT;
    let hw = measure_text(hint, None, 17, 1.0).width;
    draw_rectangle(0.0, sh - 40.0, sw, 40.0, Color::new(0.0, 0.0, 0.0, 0.86));
    draw_text(
        hint,
        (sw - hw) / 2.0,
        sh - 15.0,
        17.0,
        Color::new(0.96, 0.97, 1.0, 1.0),
    );
}

/// Entrada de la pantalla del árbol: Esc vuelve a la PAUSA (el árbol
/// solo se abre desde el menú de pausa — ROADMAP 17D §5). Devuelve
/// true si debe volver a Paused.
pub fn handle_tree_input() -> bool {
    is_key_pressed(KeyCode::Escape)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Máscara con TODA la cadena implementada hasta bit 18 (cubre los
    /// prereqs de 19/20/21/23 sin replay de disparadores): bits
    /// 0..=18 EXCEPTO los OUT (16) y los nodos de 18A/18B/18C/18D
    /// (3, 4, 5, 10, 14 — el golden path los reproduce desde cero con
    /// sus disparadores; el 10 se prueba con su propio hook en
    /// `fase18d_when_pigs_fly`, mismo trato que 5/14).
    const CHAIN_UP_18: u32 = {
        let mut m = 0u32;
        let mut i = 0;
        while i <= 18 {
            m |= 1u32 << i;
            i += 1;
        }
        m &= !((1 << 3) | (1 << 4) | (1 << 5) | (1 << 10) | (1 << 14) | (1 << 16));
        m
    };

    /// Invariantes estáticas del árbol (ROADMAP 17D §1/§2):
    /// - nombres y descripciones no vacías;
    /// - todo prereq tiene id MENOR que el logro (invariante del árbol);
    /// - los prereqs de un logro IMPLEMENTADO son también implementados
    ///   (cadena cerrada: ningún implementado depende de un OUT);
    /// - el layout cabe en LAYOUT_COLS × LAYOUT_ROWS;
    /// - exactamente 26 implementados / 1 OUT (16 On A Rail — fuera
    ///   de alcance del clon: 192×192 < 1 km).
    #[test]
    fn tree_tables_invariants() {
        for id in 0..COUNT {
            assert!(!NAMES[id].is_empty(), "nombre {} vacío", id);
            assert!(!DESCRIPTIONS[id].is_empty(), "descripción {} vacía", id);
            let p = PREREQ[id];
            if p != NO_PREREQ {
                assert!(p < id, "prereq {} no es menor que {}", p, id);
                if IMPLEMENTED[id] {
                    // Cadena cerrada: un logro implementado NUNCA
                    // depende de un OUT (ROADMAP 17D §1).
                    assert!(
                        IMPLEMENTED[p],
                        "prereq {} de un logro implementado ({}) es OUT",
                        p,
                        NAMES[id]
                    );
                }
            }
            let (c, r) = LAYOUT[id];
            assert!(c >= 0.0 && c <= LAYOUT_COLS, "col {} fuera", id);
            assert!(r >= 0.0 && r <= LAYOUT_ROWS, "fila {} fuera", id);
        }
        let impl_count = IMPLEMENTED.iter().filter(|&&b| b).count();
        assert_eq!(impl_count, 26, "26 logros implementados");
    }

    /// `unlock` rechaza ids fuera de rango, OUT y YA consecuídos; exige
    /// el prereq CONSEGUIDO (wiki trivia: «Completing achievements
    /// without their prerequisites will not count»).
    #[test]
    fn unlock_rules() {
        let mut a = Achievements::new();
        assert!(!a.unlock(COUNT), "id fuera de rango rechazado");
        // Bit 0: SIN prereq — se puede en cualquier momento.
        assert!(a.unlock(0), "Taking Inventory (sin prereq)");
        assert!(a.has(0));
        // Repetido: ya conseguido → false.
        assert!(!a.unlock(0), "repetido rechazado");
        // Bit 1 exige 0... que YA está: OK. Bit 2 exige 1 (falta).
        assert!(!a.unlock(2), "Benchmarking sin prereq (1)");
        assert!(a.unlock(1), "Getting Wood con prereq 0");
        assert!(a.unlock(2), "Benchmarking con prereq 1");
        // Bit 3 (Fase 18A: Time to Farm!): prereq 2 YA está → OK.
        assert!(a.unlock(3), "Time to Farm! con prereq 2");
        // Bit 4 (Fase 18A: Bake Bread): prereq 3 YA está → OK.
        assert!(a.unlock(4), "Bake Bread con prereq 3");
        // OUT: nunca (aunque cadena completa).
        assert!(!a.unlock(16), "On A Rail es OUT");
        assert!(!a.has(16));
    }

    /// Wiki trivia SIN disparo retroactivo: un evento capturado sin
    /// prereq se DESCARTA; conseguir el prereq DESPUÉS no lo recupera.
    #[test]
    fn no_retroactive_firing() {
        let mut a = Achievements::new();
        // Pickup de OAK_LOG sin Taking Inventory (bit 0 falta): se
        // descarta.
        a.on_pickup(blocks::OAK_LOG as u16);
        assert!(!a.has(1), "evento sin prereq descartado");
        // Ahora sí: bit 0... el bit 1 NO se recupera retroactivamente.
        a.on_inventory_open();
        assert!(a.has(0));
        assert!(!a.has(1), "sin disparo retroactivo");
        // Un NUEVO pickup de madera sí dispara (prereq ya conseguido).
        a.on_pickup(blocks::OAK_LOG as u16);
        assert!(a.has(1), "nuevo evento con prereq conseguido");
    }

    /// Cadena DORADA: los 26 logros implementados se consiguen con sus
    /// disparadores legítimos en orden de prereq (ROADMAP 17D §2 +
    /// 18A §4: bits 3/4 — azada y pan; 18B §7: bit 5 — pastel;
    /// 18D §4: bit 10 — daño por caída montado).
    #[test]
    fn golden_path_all_implemented() {
        let mut a = Achievements::new();
        a.on_inventory_open(); // 0
        a.on_pickup(blocks::OAK_LOG as u16); // 1
        a.on_craft(blocks::CRAFTING_TABLE as u16); // 2
        a.on_craft(items::WOODEN_HOE); // 3 (Fase 18A)
        a.on_craft(items::BREAD); // 4 (Fase 18A)
        a.on_craft(items::CAKE); // 5 (Fase 18B — The Lie)
        a.on_craft(items::WOODEN_SWORD); // 6
        a.apply_event(AchvEvent::MonsterKilled(MobKind::Zombie)); // 7
        a.apply_event(AchvEvent::SniperDuel); // 8
        a.on_pickup(items::LEATHER); // 9
        a.apply_event(AchvEvent::RiddenFallDamage); // 10 (Fase 18D — When Pigs Fly)
        a.on_craft(items::WOODEN_PICKAXE); // 11
        a.on_craft(items::STONE_PICKAXE); // 12
        a.on_craft(blocks::FURNACE as u16); // 13
        a.on_smelt(items::IRON_INGOT); // 15
        a.on_smelt(items::COOKED_FISH); // 14 (Fase 18C — Delicious Fish)
        a.on_pickup(items::DIAMOND); // 17
        a.on_craft(blocks::ENCHANTMENT_TABLE as u16); // 18
        a.on_big_hit(16); // 19
        a.on_craft(blocks::BOOKSHELF as u16); // 20
        a.on_dimension(Dim::Nether); // 21
        a.apply_event(AchvEvent::GhastFireballKill); // 22
        a.on_pickup(items::BLAZE_ROD); // 23
        a.on_brew(); // 24
        a.on_dimension(Dim::End); // 25
        a.on_dragon_killed(); // 26
        assert_eq!(a.count(), 26, "los 26 implementados consecuídos");
        for id in 0..COUNT {
            if IMPLEMENTED[id] {
                assert!(a.has(id), "bit {} implementado falta", id);
            } else {
                assert!(!a.has(id), "bit {} OUT conseguido", id);
            }
        }
    }

    /// Bit 14 Delicious Fish (Fase 18C; wiki Achievement_2011
    /// trivia: «can be obtained by cooking any fish, even if you
    /// didn't catch the fish yourself»): una fundición COMPLETADA con
    /// salida COOKED_FISH lo desbloquea — prereq 13 (Hot Topic).
    #[test]
    fn fase18c_delicious_fish() {
        // Gating: sin el prereq 13 → rechazado.
        let mut a = Achievements::new();
        a.unlock(0);
        assert!(!a.unlock(14), "Delicious Fish sin prereq 13");
        // Cadena hasta 13 (con 14 falta): cocinar pescado → 14.
        let mut a = Achievements::with_mask(CHAIN_UP_18);
        assert!(!a.has(14), "la máscara base no trae 14");
        a.on_smelt(items::COOKED_FISH);
        assert!(a.has(14), "fundición con Cooked Fish → Delicious Fish");
        // El pescado CRUDO no dispara (hay que cocinarlo; RAW_FISH
        // además ni es fundible).
        let mut a = Achievements::with_mask(CHAIN_UP_18);
        a.on_smelt(items::RAW_FISH);
        assert!(!a.has(14), "Raw Fish NO dispara Delicious Fish");
        // Repetido: ya conseguido → unlock rechaza.
        a.on_smelt(items::COOKED_FISH);
        assert!(a.has(14), "cook → consigue");
        assert!(!a.unlock(14), "repetido rechazado");
        // Ítems neutros: no disparan nada.
        a.on_smelt(items::BONE);
        assert!(a.has(14), "el bone meal no cambia nada");
    }

    /// Bit 10 When Pigs Fly (Fase 18D; wiki Achievement_2011: «Use a
    /// saddle to ride a pig, then have the pig ... get hurt from fall
    /// damage while riding it»): el evento `RiddenFallDamage` (encolado
    /// por mobs.rs cuando el cerdo MONTADO sufre daño por caída) lo
    /// desbloquea — prereq 9 (Cow Tipper).
    #[test]
    fn fase18d_when_pigs_fly() {
        // Gating: sin el prereq 9 → rechazado.
        let mut a = Achievements::new();
        a.unlock(0);
        assert!(!a.unlock(10), "When Pigs Fly sin prereq 9");
        // Cadena hasta 9 (con 10 falta): caída montada → 10.
        let mut a = Achievements::with_mask(CHAIN_UP_18);
        assert!(!a.has(10), "la máscara base no trae 10");
        a.apply_event(AchvEvent::RiddenFallDamage);
        assert!(a.has(10), "daño por caída montado → When Pigs Fly");
        // Repetido: ya conseguido → el evento no lo pierde.
        a.apply_event(AchvEvent::RiddenFallDamage);
        assert!(a.has(10), "evento repetido mantiene 10");
        // El icono del logro es la silla (wiki: icono Saddle).
        assert_eq!(ICONS[10], Icon::Item(items::SADDLE));
    }

    /// Filtros de disparadores: solo los ítems/tipos del ROADMAP 17D
    /// §2 disparan (pickup: 1/9/17/23; craft: 2/6/11/12/13/18/20;
    /// smelt: IRON_INGOT → 15 y COOKED_FISH → 14 (18C); big hit: ≥16
    /// → 19).
    #[test]
    fn trigger_filters() {
        let mut a = Achievements::with_mask(CHAIN_UP_18);
        // Pickup de ítems que NO disparan nada.
        a.on_pickup(blocks::COBBLESTONE as u16);
        a.on_pickup(items::STICK);
        assert_eq!(a.count(), CHAIN_UP_18.count_ones() as usize);
        // Smelt de otro ítem no dispara Acquire Hardware... (15 ya
        // está en la cadena; se prueba con un ítem neutral).
        a.on_smelt(items::BONE);
        // Overkill: 15 HP NO dispara (wiki: 8 corazones = 16 HP).
        let before = a.count();
        a.on_big_hit(15);
        assert!(!a.has(19), "15 HP no es Overkill");
        a.on_big_hit(16);
        assert!(a.has(19), "16 HP sí es Overkill");
        assert_eq!(a.count(), before + 1);
        // Dimensión Overworld (respawn/muerte) NO dispara.
        let before = a.count();
        a.on_dimension(Dim::Overworld);
        assert_eq!(a.count(), before, "Overworld no dispara");
    }

    /// Monster Hunter: SOLO hostiles (is_monster). Pasivos y EndCrystal
    /// NO disparan; el dragón SÍ (está en el set — documentado).
    #[test]
    fn monster_hunter_filter() {
        // Hostiles: true. Pasivos/EndCrystal: false.
        for k in [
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
        ] {
            assert!(is_monster(k), "{:?} es monstruo", k);
        }
        for k in [
            MobKind::Pig,
            MobKind::Sheep,
            MobKind::Cow,
            MobKind::Chicken,
            MobKind::EndCrystal,
        ] {
            assert!(!is_monster(k), "{:?} NO es monstruo", k);
        }
        // Con prereq 6 conseguido: un pasivo NO dispara; un zombie SÍ.
        let mut a = Achievements::with_mask(1 << 6);
        a.apply_event(AchvEvent::MonsterKilled(MobKind::Cow));
        assert!(!a.has(7), "vaca muerta no dispara Monster Hunter");
        a.apply_event(AchvEvent::MonsterKilled(MobKind::Creeper));
        assert!(a.has(7), "creeper muerto sí dispara");
        // Sin prereq 6: ni siquiera un hostil dispara.
        let mut b = Achievements::new();
        b.apply_event(AchvEvent::MonsterKilled(MobKind::Zombie));
        assert!(!b.has(7), "sin prereq no dispara");
    }

    /// Cola FIFO de popups: el primero se muestra YA; los siguientes
    /// esperan su turno (POPUP_SECS cada uno); al expirar el último la
    /// cola queda vacía. El temporizador avanza con `tick(dt)`.
    #[test]
    fn popup_fifo_queue() {
        let mut a = Achievements::new();
        assert!(!a.popup_active());
        // Cadena 0 → 1 → 2 (cada uno exige el anterior).
        assert!(a.unlock(0));
        assert!(a.popup_active());
        assert_eq!(a.current, Some(0));
        assert_eq!(a.t, POPUP_SECS);
        assert!(a.unlock(1));
        assert!(a.unlock(2));
        // 1 y 2 ENCOLADOS (FIFO: el primero en entrar, primero sale).
        assert_eq!(a.queue.len(), 2);
        // El popup actual expira → pasa al siguiente.
        a.tick(POPUP_SECS + 0.01);
        assert_eq!(a.current, Some(1));
        assert_eq!(a.t, POPUP_SECS);
        a.tick(POPUP_SECS + 0.01);
        assert_eq!(a.current, Some(2));
        a.tick(POPUP_SECS + 0.01);
        assert_eq!(a.current, None);
        assert!(!a.popup_active());
        // Tick con cola vacía: no-op.
        a.tick(1.0);
        assert_eq!(a.current, None);
    }

    /// `with_mask` reconstruye el estado persistido: bits, count y
    /// earned_names (orden de bit).
    #[test]
    fn with_mask_roundtrip() {
        let mask: u32 = (1 << 0) | (1 << 8) | (1 << 26);
        let a = Achievements::with_mask(mask);
        assert!(a.has(0) && a.has(8) && a.has(26));
        assert!(!a.has(1) && !a.has(25));
        assert_eq!(a.count(), 3);
        assert_eq!(
            a.earned_names(),
            vec![NAMES[0], NAMES[8], NAMES[26]],
            "nombres en orden de bit"
        );
        // Máscara llena: los 27 «conseguídos» (estado de depuración).
        let full = Achievements::with_mask(u32::MAX);
        assert_eq!(full.count(), COUNT);
    }

    /// Corrección B4: el layout del árbol no puede repetir celdas, ninguna
    /// arista puede cruzar a otra que no comparta extremo y ninguna arista
    /// puede pasar por encima de un nodo que no sea su origen/destino.
    /// (Antes el layout en cascada tenía aristas que atravesaban nodos y
    /// textos de otras ramas.)
    #[test]
    fn tree_layout_has_no_crossings() {
        let mut seen = std::collections::HashSet::new();
        for id in 0..COUNT {
            let (c, r) = LAYOUT[id];
            assert!(
                seen.insert((c as i32, r as i32)),
                "celda repetida en {} ({:?})",
                NAMES[id],
                (c, r)
            );
        }
        let edges: Vec<(usize, usize)> = (0..COUNT)
            .filter(|&id| PREREQ[id] != NO_PREREQ)
            .map(|id| (PREREQ[id], id))
            .collect();
        let pt = |id: usize| LAYOUT[id];
        let cross = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| -> f32 {
            (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
        };
        // (1) Ninguna arista pasa por un nodo ajeno (estrictamente en su
        //     interior o en el segmento).
        for &(u, v) in &edges {
            let (a, b) = (pt(u), pt(v));
            for w in 0..COUNT {
                if w == u || w == v {
                    continue;
                }
                let c = pt(w);
                let cr = cross(a, b, c);
                if cr.abs() < 1e-4 {
                    let dot = (c.0 - a.0) * (b.0 - a.0) + (c.1 - a.1) * (b.1 - a.1);
                    let len2 = (b.0 - a.0).powi(2) + (b.1 - a.1).powi(2);
                    assert!(
                        dot < -1e-4 || dot > len2 + 1e-4,
                        "la arista {}→{} pasa por {}",
                        NAMES[u], NAMES[v], NAMES[w]
                    );
                }
            }
        }
        // (2) Ningún par de aristas sin extremo común se cruza.
        for i in 0..edges.len() {
            for j in (i + 1)..edges.len() {
                let (u1, v1) = edges[i];
                let (u2, v2) = edges[j];
                if u1 == u2 || u1 == v2 || v1 == u2 || v1 == v2 {
                    continue;
                }
                let (a, b) = (pt(u1), pt(v1));
                let (c, d) = (pt(u2), pt(v2));
                let d1 = cross(a, b, c);
                let d2 = cross(a, b, d);
                let d3 = cross(c, d, a);
                let d4 = cross(c, d, b);
                let proper = ((d1 > 1e-4 && d2 < -1e-4) || (d1 < -1e-4 && d2 > 1e-4))
                    && ((d3 > 1e-4 && d4 < -1e-4) || (d3 < -1e-4 && d4 > 1e-4));
                assert!(
                    !proper,
                    "las aristas {}→{} y {}→{} se cruzan",
                    NAMES[u1], NAMES[v1], NAMES[u2], NAMES[v2]
                );
            }
        }
    }

    /// Corrección B4: el tooltip (nombre + descripción) se mantiene dentro
    /// de la pantalla y por encima de la banda del pie (sh - 44).
    #[test]
    fn tooltip_rect_stays_on_screen_and_clear_of_footer() {
        let (sw, sh) = (1280.0f32, 720.0f32);
        let (w, h) = (420.0f32, 54.0f32);
        for &(mx, my) in &[
            (0.0, 0.0),
            (sw, 0.0),
            (0.0, sh),
            (sw, sh),
            (640.0, 360.0),
            (1250.0, 700.0),
        ] {
            let r = tooltip_rect(mx, my, w, h, sw, sh);
            assert!(r.x >= 8.0 && r.x + r.w <= sw - 8.0 + 0.01, "x {:?}", r);
            assert!(r.y >= 8.0, "y arriba {:?}", r);
            assert!(
                r.y + r.h <= sh - 44.0 + 0.01,
                "el tooltip no debe invadir la banda del pie: {:?}",
                r
            );
        }
    }

    /// Corrección B1: las cadenas del árbol no usan los glifos ausentes
    /// «—» (U+2014) ni «−» (U+2212).
    #[test]
    fn tree_strings_have_no_missing_glyphs() {
        for s in [TREE_HINT, "Logros"] {
            assert!(!s.contains('\u{2014}'), "raya en {:?}", s);
            assert!(!s.contains('\u{2212}'), "menos en {:?}", s);
        }
    }
}
