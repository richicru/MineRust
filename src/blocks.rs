//! Definición de bloques: IDs, nombres originales de Minecraft, propiedades y
//! qué textura (tile del atlas) corresponde a cada cara del bloque.

/// Tipo de cara de un bloque (para elegir la textura).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FaceType {
    Top,
    Bottom,
    Side,
}

/// Categoría de herramienta asociada a un bloque (Fase 6; wiki Breaking):
/// la herramienta correcta mina más rápido. `None` = ninguna categoría
/// (cristal, antorcha, hojas: no hay herramienta que las acelere).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToolCategory {
    Pickaxe,
    Axe,
    Shovel,
}

/// Índices de tile dentro del atlas de texturas.
pub mod tile {
    pub const GRASS_TOP: usize = 0;
    pub const GRASS_SIDE: usize = 1;
    pub const DIRT: usize = 2;
    pub const STONE: usize = 3;
    pub const COBBLESTONE: usize = 4;
    pub const OAK_PLANKS: usize = 5;
    pub const OAK_LOG_SIDE: usize = 6;
    pub const OAK_LOG_TOP: usize = 7;
    pub const OAK_LEAVES: usize = 8;
    pub const SAND: usize = 9;
    pub const GRAVEL: usize = 10;
    pub const GLASS: usize = 11;
    pub const BEDROCK: usize = 12;
    pub const COAL_ORE: usize = 13;
    pub const IRON_ORE: usize = 14;
    pub const DIAMOND_ORE: usize = 15;
    // Fase 5 (crafting): mesa de trabajo, antorcha, cofre y horno.
    pub const CRAFTING_TABLE_TOP: usize = 16;
    pub const CRAFTING_TABLE_SIDE: usize = 17;
    pub const TORCH: usize = 18;
    pub const CHEST_FRONT: usize = 19;
    pub const CHEST_TOP: usize = 20;
    pub const FURNACE_FRONT: usize = 21;
    pub const FURNACE_TOP: usize = 22;
    // Fase 8 (day/night): cama.
    pub const BED: usize = 23;
    // Fase 10 (mobs): lana (drop de las ovejas; wiki Sheep).
    pub const WOOL: usize = 24;
    // Fase 11 (flujos): agua y lava. Cada fluido tiene un tile para el
    // bloque FUENTE (still, nivel 0) y otro para el flujo (animated),
    // fiel a los dos data values de 1.0 (wiki Water: "Flowing Water (8)
    // / Still Water (9)"). Los tiles de flujo se animan actualizando sus
    // píxeles en el atlas (ver `textures::fluid_tile_frame`).
    pub const WATER_FLOW: usize = 25;
    pub const WATER_STILL: usize = 26;
    pub const LAVA_FLOW: usize = 27;
    pub const LAVA_STILL: usize = 28;
    // Fase 11 (flujos): obsidiana (wiki Obsidian: "deep purple and black").
    pub const OBSIDIAN: usize = 29;
    // Fase 12 (redstone): mineral, polvo/cable, antorcha, palanca, botón,
    // placas, puerta y repetidor (wiki Redstone Ore/Wire/Torch, Lever,
    // Button, Pressure Plates, Wooden Door, Redstone Repeater).
    pub const REDSTONE_ORE: usize = 30;
    pub const GLOWING_REDSTONE_ORE: usize = 31;
    pub const WIRE_OFF: usize = 32;
    pub const WIRE_ON: usize = 33;
    pub const RS_TORCH_OFF: usize = 34;
    pub const RS_TORCH_ON: usize = 35;
    pub const LEVER_OFF: usize = 36;
    pub const LEVER_ON: usize = 37;
    pub const BUTTON: usize = 38;
    pub const PLATE_WOOD: usize = 39;
    pub const PLATE_STONE: usize = 40;
    pub const DOOR_BOTTOM: usize = 41;
    pub const DOOR_TOP: usize = 42;
    pub const REPEATER_OFF: usize = 43;
    pub const REPEATER_ON: usize = 44;
    // Fase 12B (raíles y vagonetas): mineral de oro y los tres raíles
    // (wiki Gold Ore/Rail/Powered Rail/Detector Rail). El tile del raíl se
    // usa en el mini-cubo del drop y en el hotbar; el raíl COLOCADO se
    // mallsea con geometría procedural (brazos + traviesas, ver meshing).
    pub const GOLD_ORE: usize = 45;
    pub const RAIL: usize = 46;
    pub const POWERED_RAIL: usize = 47;
    pub const DETECTOR_RAIL: usize = 48;
    // Fase 13A (fuego): tile animado de 4 fotogramas (wiki Fire: "animated
    // face on all four sides"); la animación actualiza los píxeles del
    // atlas in-place igual que los fluidos (textures::update_fire_tile).
    pub const FIRE: usize = 49;
    // Fase 13B (wiki Nether Portal): tile animado del vórtice púrpura
    // ("purple ... vortex animated block"), 4 fotogramas, mismo mecanismo
    // de animación in-place (textures::update_portal_tile).
    pub const NETHER_PORTAL: usize = 50;
    // Fase 13C (wiki The Nether — bloques generados naturalmente):
    // Netherrack (roca roja del Nether), Soul Sand (arena de almas,
    // frena el movimiento) y Glowstone (bloque dorado de luz 15).
    pub const NETHERRACK: usize = 51;
    pub const SOUL_SAND: usize = 52;
    pub const GLOWSTONE: usize = 53;
    // Fase 13D (wiki Nether Fortress / Nether Wart / Monster Spawner):
    // ladrillo y valla de la fortaleza, planta del moco y jaula del
    // generador. La valla se mallsea con geometría procedural (postes,
    // como los raíles); este tile se usa en el mini-cubo del hotbar.
    pub const NETHER_BRICK: usize = 54;
    pub const NETHER_BRICK_FENCE: usize = 55;
    pub const NETHER_WART: usize = 56;
    pub const MONSTER_SPAWNER: usize = 57;
    // Fase 14A (wiki Stone Bricks / End Stone / Technical blocks § End
    // Portal Frame + End Portal): ladrillo de piedra, piedra del End,
    // tres tiles del marco (superior con ojo, lateral y —la base
    // comparte la textura de End Stone—) y el mapa de estrellas del
    // portal. El ojo insertado se distingue por el tile SUPERIOR.
    pub const STONE_BRICK: usize = 58;
    pub const END_STONE: usize = 59;
    pub const END_PORTAL_FRAME_TOP: usize = 60;
    pub const END_PORTAL_FRAME_SIDE: usize = 61;
    pub const END_PORTAL_FRAME_EYE_TOP: usize = 62;
    pub const END_PORTAL: usize = 63;
    // Fase 14C (wiki Dragon Egg): el trofeo del dragón — negro con
    // motas púrpuras (textura procedural original). Primer tile de la
    // FILA 17 del atlas (ATLAS_ROWS 16→17 en textures.rs).
    pub const DRAGON_EGG: usize = 64;
    // Fase 15A (wiki Sugar Cane / Bookshelf / Enchantment Table / Lapis
    // Lazuli Ore / Lapis Lazuli Block): tiles 65-69 — los primeros de
    // la FILA 18 del atlas (ATLAS_ROWS 17→18 en textures.rs). El
    // Bookshelf reutiliza OAK_PLANKS arriba/abajo (wiki Bookshelf: "one
    // borrowed from the plank block put on the top and bottom").
    pub const SUGAR_CANE: usize = 65;
    pub const BOOKSHELF_SIDE: usize = 66;
    pub const ENCHANTMENT_TABLE: usize = 67;
    pub const LAPIS_ORE: usize = 68;
    pub const LAPIS_BLOCK: usize = 69;
    /// Mesa de brewing (Fase 15B; wiki Brewing Stand): losa base + 3
    /// brazos con fondo transparente (se mallsea como CRUZ X, el
    /// mismo mecanismo que Fuego/Nether Wart).
    pub const BREWING_STAND: usize = 70;
    // Fase 16C (wiki Mushroom/Huge_Mushroom/Melon 2011): tiles 71-79
    // — los primeros de la FILA 19 del atlas (ATLAS_ROWS 18→20 en
    // textures.rs; la fila 19 queda para 76-79 y la 20 empieza vacía
    // hasta 80 celdas LLENAS).
    /// Seta marrón pequeña (sprite de planta sobre fondo transparente;
    /// se mallsea como CRUZ X).
    pub const MUSHROOM_BROWN: usize = 71;
    /// Seta roja pequeña (sprite de planta; CRUZ X).
    pub const MUSHROOM_RED: usize = 72;
    /// Bloque de melón (rayas verdes verticales, estética 16×16
    /// original).
    pub const MELON_BLOCK: usize = 73;
    /// Tallo de melón joven/maduro (sprite de planta; CRUZ X).
    pub const MELON_STEM: usize = 74;
    /// Copa de hongo grande marrón (textura moteada marrón; la cara
    /// superior y los lados expuestos).
    pub const MUSHROOM_CAP_BROWN: usize = 75;
    /// Poros marrones (la wiki Huge_Mushroom: "the pore texture" —
    /// lados/abajo de la copa marrón y arriba/abajo del stalk).
    pub const MUSHROOM_PORE_BROWN: usize = 76;
    /// Copa de hongo grande rojo (rojo con motas claras, estética
    /// Amanita muscaria — trivia wiki Mushroom).
    pub const MUSHROOM_CAP_RED: usize = 77;
    /// Poros rojizos (lados/abajo de la copa roja).
    pub const MUSHROOM_PORE_RED: usize = 78;
    /// Stalk fibroso pálido (textura única en las 6 caras — la wiki
    /// dice poros arriba/abajo del stalk; simplificación documentada).
    pub const MUSHROOM_STALK: usize = 79;
    /// Capa de nieve (Fase 16F; FILA 20 del atlas, ATLAS_ROWS
    /// 20→21): blanco con motas azuladas pálidas (procedural
    /// original — estética pixel-art 16×16).
    pub const SNOW_LAYER: usize = 80;
    /// Bloque de nieve (Fase 16F; FILA 20 del atlas): blanco más
    /// claro con rejilla sutil de compactación (procedural
    /// original).
    pub const SNOW_BLOCK: usize = 81;
    /// Tapa superior del jukebox (Fase 17B; FILA 20 del atlas — el
    /// atlas 4×21 = 84 huecos queda EXACTAMENTE lleno, ATLAS_ROWS
    /// sigue 21): tablones de madera con un círculo oscuro central
    /// (el «agujero del disco»). Recreación procedural original —
    /// estética pixel-art 16×16, sin assets de Mojang.
    pub const JUKEBOX_TOP: usize = 82;
    /// Lados del jukebox (Fase 17B; FILA 20 del atlas): textura estilo
    /// Note Block (wiki Jukebox: «the Note Block's texture on all
    /// other sides») — el clon no tiene Note Block, así que se
    /// recrea proceduralmente (veta de madera con patrón distintivo).
    pub const JUKEBOX_SIDE: usize = 83;
    // Fase 18A (agricultura; wiki Hoe/Wheat/Farmland/Grass Block 2011):
    // hierva alta (CRUZ X), farmland seca/húmeda (topo arado) y las 8
    // etapas del cultivo de trigo (0 = brotes, 7 = dorado maduro).
    // FILAS 21-23 del atlas (4×24 = 96 huecos; tile::COUNT 95).
    pub const TALL_GRASS: usize = 84;
    pub const FARMLAND_DRY_TOP: usize = 85;
    pub const FARMLAND_WET_TOP: usize = 86;
    pub const WHEAT_0: usize = 87;
    pub const WHEAT_1: usize = 88;
    pub const WHEAT_2: usize = 89;
    pub const WHEAT_3: usize = 90;
    pub const WHEAT_4: usize = 91;
    pub const WHEAT_5: usize = 92;
    pub const WHEAT_6: usize = 93;
    pub const WHEAT_7: usize = 94;
    // Fase 18B (leche y pastel; ROADMAP 18B §2): tiles del pastel —
    // topo con glaseado blanco y virutas rojas; lateral con base
    // marrón y borde de glaseado. FILA 23-24 del atlas (4×25 = 100
    // huecos; ATLAS_ROWS 24→25; tile::COUNT 97).
    pub const CAKE_TOP: usize = 95;
    pub const CAKE_SIDE: usize = 96;
    // Fase 19 (decoración; ROADMAP 19 §2): flores + calabaza. FILA 24
    // del atlas (4×26 = 104 huecos; ATLAS_ROWS 25→26; tile::COUNT
    // 97→103). El tallo de calabaza REUTILIZA tile::MELON_STEM
    // (simplificación documentada: tallos verdes similares; los drops
    // se resuelven por ID de bloque).
    pub const ROSE: usize = 97;
    pub const DANDELION: usize = 98;
    pub const PUMPKIN_TOP: usize = 99;
    pub const PUMPKIN_SIDE: usize = 100;
    pub const PUMPKIN_FACE: usize = 101;
    pub const JACK_O_LANTERN_FACE: usize = 102;
    // Fase 20 (barreras; ROADMAP 20 §2): valla de madera y barras de
    // hierro. FILA 26-27 del atlas (4×27 = 108 huecos; ATLAS_ROWS
    // 26→27; tile::COUNT 103→105). El GLASS PANE reutiliza tile::GLASS
    // (wiki Glass_Pane_2011: «They have the same texture as Glass»).
    pub const FENCE: usize = 103;
    pub const IRON_BARS: usize = 104;
    // Fase 21A (escalera; ROADMAP 21A §2): dos rieles verticales +
    // travesaños con huecos alfa (alpha cutout — precedente GLASS/
    // IRON_BARS 20). Tile 105; ATLAS_ROWS sigue en 27 (capacidad 108
    // ≥ 106); tile::COUNT 105→106.
    pub const LADDER: usize = 105;
    // Fase 21B (ROADMAP 21B §2): trampilla (roble + marco) y portón
    // (roble + travesaños). Tiles 106/107; ATLAS_ROWS sigue en 27
    // (capacidad 108 — QUEDA LLENA); tile::COUNT 106→108.
    pub const TRAPDOOR: usize = 106;
    pub const FENCE_GATE: usize = 107;
    // Fase 22A (ROADMAP 22A §2; wiki Cactus_2011: «one texture put on
    // all vertical sides of the block, with another on top, and a third
    // on the bottom»): TRES tiles para el cactus (laterales/superior/
    // inferior). Tiles 108/109/110; ATLAS_ROWS 27→28 (capacidad 112);
    // tile::COUNT 108→111.
    pub const CACTUS_SIDE: usize = 108;
    pub const CACTUS_TOP: usize = 109;
    pub const CACTUS_BOTTOM: usize = 110;
    // Fase 22B (ROADMAP 22B §2; wiki Wool_2011 data 1-15): las QUINCE
    // lanas de colores (white=0 es tile::WOOL existente). Tiles
    // 111-125 en el orden de los data values (orange=1 … black=15);
    // ATLAS_ROWS 28→32 (capacidad 128); tile::COUNT 111→126.
    pub const ORANGE_WOOL: usize = 111;
    pub const MAGENTA_WOOL: usize = 112;
    pub const LIGHT_BLUE_WOOL: usize = 113;
    pub const YELLOW_WOOL: usize = 114;
    pub const LIME_WOOL: usize = 115;
    pub const PINK_WOOL: usize = 116;
    pub const GRAY_WOOL: usize = 117;
    pub const LIGHT_GRAY_WOOL: usize = 118;
    pub const CYAN_WOOL: usize = 119;
    pub const PURPLE_WOOL: usize = 120;
    pub const BLUE_WOOL: usize = 121;
    pub const BROWN_WOOL: usize = 122;
    pub const GREEN_WOOL: usize = 123;
    pub const RED_WOOL: usize = 124;
    pub const BLACK_WOOL: usize = 125;
    // Fase 23 (huecos clásicos de 1.0): arenisca, arcilla, ladrillos,
    // hielo, micelio, esponja, ladrillo de piedra agrietado/con musgo,
    // TNT y caldero (tiles 126..140; COUNT 141, ATLAS_ROWS 36).
    pub const SANDSTONE_TOP: usize = 126;
    pub const SANDSTONE_SIDE: usize = 127;
    pub const CLAY: usize = 128;
    pub const BRICKS: usize = 129;
    pub const ICE: usize = 130;
    pub const MYCELIUM_TOP: usize = 131;
    pub const MYCELIUM_SIDE: usize = 132;
    pub const SPONGE: usize = 133;
    pub const MOSSY_STONE_BRICK: usize = 134;
    pub const CRACKED_STONE_BRICK: usize = 135;
    pub const TNT_SIDE: usize = 136;
    pub const TNT_TOP: usize = 137;
    pub const TNT_BOTTOM: usize = 138;
    pub const CAULDRON_SIDE: usize = 139;
    pub const CAULDRON_TOP: usize = 140;
    pub const COUNT: usize = 141;
}

/// IDs de bloque (caben en u8).
pub const AIR: u8 = 0;
pub const STONE: u8 = 1;
pub const GRASS_BLOCK: u8 = 2;
pub const DIRT: u8 = 3;
pub const COBBLESTONE: u8 = 4;
pub const OAK_PLANKS: u8 = 5;
pub const OAK_LOG: u8 = 6;
pub const OAK_LEAVES: u8 = 7;
pub const SAND: u8 = 8;
pub const GRAVEL: u8 = 9;
pub const GLASS: u8 = 10;
pub const BEDROCK: u8 = 11;
pub const COAL_ORE: u8 = 12;
pub const IRON_ORE: u8 = 13;
pub const DIAMOND_ORE: u8 = 14;
// Fase 5 (crafting, wiki Crafting/Crafting Table): bloques fabricables.
pub const CRAFTING_TABLE: u8 = 15;
pub const TORCH: u8 = 16;
pub const CHEST: u8 = 17;
pub const FURNACE: u8 = 18;
// Fase 8 (day/night, wiki Bed): la cama permite dormir (saltar la noche)
// y fija el punto de reaparición.
pub const BED: u8 = 19;
// Fase 10 (mobs, wiki Sheep): la Lana se obtiene esquilando ovejas (2–4
// en la época 1.0) o matándolas (1 si no esquilada); también se fabrica
// con 4 hilos (receta Beta 1.6).
pub const WOOL: u8 = 20;

// Fase 11 (flujos, wiki Water/Lava/Fluid): el NIVEL de flujo se codifica
// en el propio ID del bloque (como los data values 8..=11 de 1.0, pero
// con un rango por fluido): agua = niveles 0..=7 (wiki Fluid: el agua se
// propaga 7 tiles desde la fuente), lava = niveles 0..=3 (la lava fluye
// 3 bloques). Nivel 0 = bloque FUENTE (still, no se consume); nivel n =
// flujo que se propaga con nivel n.
pub const WATER_BASE: u8 = 21; // 21..=28 -> agua nivel 0..=7
pub const WATER_MAX_LEVEL: u8 = 7;
pub const LAVA_BASE: u8 = 29; // 29..=32 -> lava nivel 0..=3
pub const LAVA_MAX_LEVEL: u8 = 3;

// Fase 11 (flujos, wiki Obsidian): la Obsidiana se forma cuando el agua
// toca una fuente de lava ("Obsidian is created when flowing water hits a
// lava source block"). Solo la cosecha un pico de DIAMANTE (wiki: "can be
// broken with a non-diamond pickaxe, but ... will not yield a collectible
// block"); sus tiempos de minado son especiales (ver `tools::break_seconds`).
pub const OBSIDIAN: u8 = 33;

// --- Fase 12 (redstone y mecanismos) ---
// El estado binario de los componentes viaja en el ID del bloque (como los
// niveles de los fluidos y los data values de 1.0), así la persistencia es
// gratis (el ID se guarda con el chunk). El NIVEL de alimentación del cable
// (0..15) también viaja en el ID: fiel a los data values de la Redstone
// Wire de 1.0 (wiki Redstone Wire: data 55 con el nivel en el data value).

/// Mineral de redstone (wiki Redstone Ore: data 73). Generado en las capas
/// profundas; suelta 4-5 de Polvo de Redstone con pico de hierro o mejor.
pub const REDSTONE_ORE: u8 = 34;
/// Mineral de redstone BRILLANTE (wiki Redstone Ore: data 74, "Glowing
/// Redstone Ore"): emite luz 9 durante 3 s cuando un entidad lo pisa o lo
/// clica. Transitorio: revierte a [`REDSTONE_ORE`] a los 60 ticks.
pub const GLOWING_REDSTONE_ORE: u8 = 35;

/// Cable de redstone (polvo colocado): 36..=51 -> nivel de alimentación
/// 0..=15 (wiki Redstone Wire: "Power will only travel through 15 blocks").
pub const REDSTONE_WIRE_BASE: u8 = 36;
pub const WIRE_MAX_POWER: u8 = 15;

/// Antorcha de redstone (wiki Redstone Torch: data 75 apagada / 76
/// encendida). Emite luz 7 encendida ("Luminance: Yes, 7 (when on)").
pub const REDSTONE_TORCH_OFF: u8 = 52;
pub const REDSTONE_TORCH_ON: u8 = 53;

/// Palanca (wiki Lever: data 69): interruptor ESTABLE (se conmuta al clic).
pub const LEVER_OFF: u8 = 54;
pub const LEVER_ON: u8 = 55;

/// Botón de piedra (wiki Button: data 77): interruptor MOMENTÁNEO — queda
/// presionado 0.9 s (18 ticks) y luego salta solo.
pub const STONE_BUTTON_UP: u8 = 56;
pub const STONE_BUTTON_DOWN: u8 = 57;
/// Duración de un pulso de botón en ticks (wiki Button: "0.9 seconds").
pub const BUTTON_TICKS: u32 = 18;

/// Placas de presión (wiki Pressure Plates: Stone Plate / Wood Plate). La
/// placa de MADERA la activan jugadores, mobs E ítems tirados; la de PIEDRA
/// solo jugadores y mobs ("stone plates are not affected" por ítems).
pub const WOOD_PLATE: u8 = 58;
pub const STONE_PLATE: u8 = 59;

/// Puerta de madera (wiki Wooden Door: data 64). OCUPA DOS CELDAS (abajo y
/// arriba); el estado abierto/cerrado viaja en el ID. Cerrada: las dos
/// celdas son sólidas (bloquean paso y agua). Abierta: atraviesable.
pub const WOOD_DOOR_CLOSED_BOTTOM: u8 = 60;
pub const WOOD_DOOR_CLOSED_TOP: u8 = 61;
pub const WOOD_DOOR_OPEN_BOTTOM: u8 = 62;
pub const WOOD_DOOR_OPEN_TOP: u8 = 63;

/// Repetidor de redstone (wiki Redstone Repeater): 64..=95 codifican
/// dirección (0=+X, 1=−X, 2=+Z, 3=−Z) × retardo (1..4 ticks, ajustable con
/// clic derecho) × activo (0/1). Funciones: repetidor (refresca la señal),
/// diodo (solo acepta entrada por detrás) y retardo (1-4 ticks).
pub const REDSTONE_REPEATER_BASE: u8 = 64;
pub const REPEATER_DIR_COUNT: u8 = 4;
pub const REPEATER_DELAY_MIN: u8 = 1;
pub const REPEATER_DELAY_MAX: u8 = 4;

/// Mineral de oro (Fase 12B; wiki Gold Ore, data=14 en 1.0): se funde en
/// lingotes de oro (ingrediente del raíl propulsado). Se mina con pico
/// (como el mineral de hierro) y genera en las capas profundas.
pub const GOLD_ORE: u8 = 96;

/// Raíl normal (Fase 12B; wiki Rail, data=66). BLOQUE NO SÓLIDO: la forma
/// (recta/curva/pendiente/cruce) se calcula de los vecinos en el mallado,
/// fiel a 1.0 donde el raíl no llevaba data value de forma.
pub const RAIL: u8 = 97;
/// Raíl propulsado (wiki Powered Rail, data=27): con redstone ACELERA el
/// raíl; sin ella FRENA. El estado encendido/apagado es transitorio
/// (`RedstoneState.rails_lit`), no viaja en el ID.
pub const POWERED_RAIL: u8 = 98;
/// Raíl de detector (wiki Detector Rail, data=28): con una vagoneta encima
/// genera señal de redstone "like pressure plates".
pub const DETECTOR_RAIL: u8 = 99;

/// Fuego (Fase 13A; wiki Fire, data=51): bloque NO sólido y transparente
/// que se coloca con Flint and Steel (wiki Flint and Steel). Se apaga al
/// golpearlo (no suelta nada — wiki Fire: "Punching … will extinguish the
/// fire"), emite luz 15 y se propaga por bloques inflamables. Su vida
/// restante vive en el registro `World.fires` (no en el ID).
pub const FIRE: u8 = 100;
// Fase 13B (wiki Nether Portal): el bloque de portal que rellena el
// interior 2x3 del marco de obsidiana. Primer id de los reservados
// 101..111 para los bloques del Nether (13B–13D).
pub const NETHER_PORTAL: u8 = 101;

// Fase 13C (wiki The Nether / Netherrack / Soul Sand / Glowstone): los
// tres bloques del Nether generados naturalmente (la wiki Halloween
// Update lista 6 bloques nuevos: Glowstone, Netherrack, Soul Sand,
// Pumpkin, Jack-O-Lantern y Portal — este clon implementa los tres
// primeros; las calabazas y el clock/pescar son de otras fases).
/// Roca del Nether (wiki Netherrack, data=87): "rather fragile", se
/// cosecha SOLO con pico ("using your hand or a tool other than a pick
/// will drop no material").
pub const NETHERRACK: u8 = 102;
/// Arena de almas (wiki Soul Sand, data=88): frena el movimiento de
/// jugadores y mobs; se cosecha a mano (tipo dirt).
pub const SOUL_SAND: u8 = 103;
/// Glowstone (wiki Glowstone, data=89): luz 15 ("higher light level
/// than Torches (15 as opposed to 14)"); suelta Polvo de Glowstone
/// (2–4, wiki beta 1.6.6) y se re-fabrica con 4 de polvo.
pub const GLOWSTONE: u8 = 104;

// Fase 13D (wiki Nether Fortress / Nether Wart / Blaze / Monster
// Spawner): los cuatro bloques nuevos. Los IDs 109..111 quedan
// reservadas (escaleras y losas no existen en este motor; la wiki de
// la fortaleza las menciona pero este clon no tiene ese sistema).
/// Ladrillo del Nether (wiki Nether Brick): "bridges with supporting
/// pillars outside and corridors inside" de las fortalezas. Las
/// fireballs de Ghast NO lo destruyen (wiki Nether Fortress: "made out
/// of materials that Ghast fireballs can't destroy").
pub const NETHER_BRICK: u8 = 105;
/// Valla de ladrillo del Nether (wiki Nether Brick Fence): "1x3
/// windows with Nether Brick Fences as the windowpanes" y portones en
/// las entradas de habitaciones. Simplificación documentada: en este
/// clon la valla NO colisiona (se atraviesa) — el modelo 1.0 tiene
/// postes de 1.5 con conexiones; aquí se mallsea como poste central
/// (geometría procedural, como los raíles) y se anda a través.
pub const NETHER_BRICK_FENCE: u8 = 106;
/// Moco del Nether (wiki Nether Wart): planta que se siembra en Arena
/// de Almas y crece en 3 etapas SOLO en el Nether ("planted in Soul
/// Sand ... will not grow" fuera del Nether). Etapa final: 2–4 de
/// cosecha; etapas tempranas: 1.
pub const NETHER_WART: u8 = 107;
/// Generador de mobs (wiki Monster Spawner): "transparent dark grey
/// lattice structure"; los de las fortalezas generan BLAZE. NO se
/// puede colocar desde el inventario (solo generación) y NO suelta
/// nada al romperse ("Spawners do not drop resources when destroyed").
pub const MONSTER_SPAWNER: u8 = 108;
// Fase 14A (wiki Stone Bricks / End Stone / Technical blocks § End
// Portal Frame / End Portal). El estado "ojo insertado" del marco viaja
// en el ID (END_PORTAL_FRAME_EYE), igual que las puertas/palancas: la
// persistencia es gratis. GAP reservado 114..=127 para fases
// posteriores (Dragon Egg, Mossy/Cracked Stone Brick, Iron Bars, Snow
// Block, …): FIRST_NON_BLOCK se elevó a 128 (items.rs, save v13).
pub const STONE_BRICK: u8 = 109;
pub const END_STONE: u8 = 110;
pub const END_PORTAL_FRAME: u8 = 111;
pub const END_PORTAL: u8 = 112;
pub const END_PORTAL_FRAME_EYE: u8 = 113;
// Fase 14C (wiki Dragon Egg): bloque trofeo de la muerte del Ender
// Dragon. ID 114 — dentro del GAP 114..127 reservado para bloques de
// fases posteriores (items.rs), SIN migración de IDs de ítems.
pub const DRAGON_EGG: u8 = 114;
// Fase 15A (ROADMAP 15A §2): la cadena papel→libro→estantería→mesa de
// encantamiento + lapis lazuli. IDs 115-119 — dentro del GAP
// 114..127 reservado para bloques de fases posteriores (items.rs).
/// Caña de azúcar (wiki Sugar Cane): no sólida, se planta junto al
/// agua, crece hasta 3 bloques; suelta sí misma y da AZÚCAR/PAPEL.
pub const SUGAR_CANE: u8 = 115;
/// Estantería (wiki Bookshelf): decorativa + fuel; fuente de libros
/// para la mesa de encantamiento (3 libros al romperla).
pub const BOOKSHELF: u8 = 116;
/// Mesa de encantamiento (wiki Enchanting): GUI propia; cuenta
/// estanterías con línea de visión (tope 30).
pub const ENCHANTMENT_TABLE: u8 = 117;
/// Mineral de lapislázuli (wiki Lapis Lazuli Ore): pico de piedra o
/// mejor; suelta 4-8 Lapis Lazuli.
pub const LAPIS_ORE: u8 = 118;
/// Bloque de lapislázuli (wiki Lapis Lazuli): decorativo, 9 ítems.
pub const LAPIS_BLOCK: u8 = 119;
/// Mesa de brewing (wiki Brewing Stand 2011): "type=Solid Block,
/// transparent=Yes, tool=Wooden Pickaxe, stackable=Yes". GUI propia
/// (1 reactivo + 3 botellas; wiki Brewing). Fase 15B.
pub const BREWING_STAND: u8 = 120;

// --- Fase 16C (wiki Mushroom_2011 rev 207675, Huge_Mushroom_2011
// rev 207867, Melon_2011, Melon_Slice_2011 rev 204360,
// Melon_Seeds_2011 rev 196960): hongos + melón + tallo. IDs
// 121..=127 — el hueco entonces disponible justo antes de
// FIRST_NON_BLOCK (128 en esa época). La 16E AGOTÓ el GAP
// (121..127 + 114..120 ya usados) y lo elevó a 140 con migración v18
// (3.er precedente: v11 100→112, v13 112→128 — ROADMAP 16E §2).
/// Seta marrón (wiki Mushroom: data=39, "planted on the ground in
/// light levels below 13", emite luz 1 — trivia de la misma wiki).
/// Planta: se mallsea como CRUZ X (mecanismo de Fuego/Moco/Mesa de
/// brewing), no colisiona.
pub const MUSHROOM_BROWN: u8 = 121;
/// Seta roja (wiki Mushroom: data=40, luz 0; "Red mushrooms are
/// generally rarer than their brown counterparts").
pub const MUSHROOM_RED: u8 = 122;
/// Bloque de melón (wiki Melon_2011: title "Melon", data=103,
/// "Destroying a melon yields 3-7 melon slices", stack 64). La wiki
/// dice tool=sword; el clon no tiene categoría de espada → tool None
/// (se rompe de mano igual; documentado).
pub const MELON: u8 = 123;
/// Copa de hongo grande marrón (wiki Huge_Mushroom_2011: infobox
/// "Huge Brown Mushroom", data=99). "may be destroyed by hand to
/// yield 0-2 normal mushrooms" POR BLOQUE.
pub const MUSHROOM_BROWN_CAP: u8 = 124;
/// Copa de hongo grande rojo (wiki: "Huge Red Mushroom", data=100).
pub const MUSHROOM_RED_CAP: u8 = 125;
/// Stalk de hongo grande (wiki: "light=2 (stalk only)" + trivia "Huge
/// Mushroom stalks give off a light level of 2"). ID COMPARTIDO por
/// ambos colores (el clon no tiene metadata): al romperse no sabe su
/// color → no suelta champiñón (desviación documentada en ROADMAP 16C
/// §1/§6).
pub const MUSHROOM_STALK: u8 = 126;
/// Tallo de melón (wiki Melon_Seeds_2011: "grow into a stem"; la
/// semilla se planta y produce melones adyacentes). El clon no tiene
/// tierra de cultivo → se planta sobre tierra/pasto (desviación
/// documentada, ROADMAP 16C §5).
pub const MELON_STEM: u8 = 127;

// --- Fase 16E (wiki Stairs_2011 rev 202173 y Slab_2011 rev 207870;
// ROADMAP 16E §1/§2): escaleras y losas. El GAP 114..127 se agotó
// (16C usó 121..127) → FIRST_NON_BLOCK se eleva 128→140 (3.er
// precedente del propio código: v11 100→112, v13 112→128) y los
// ítems no-bloque se desplazan +12 (140..264). La ORIENTACIÓN de la
// escalera y la MITAD de la losa NO viajan en el ID: viven en
// `World.variants` (§3 del diseño) para que el ítem apile como en
// Java (misma escalera, distinta orientación = mismo ítem).
/// Escalera de madera (wiki Stairs: "Wooden Stairs", data=53).
/// Receta: 6 tablas → 4. Se coloca MIRANDO AL JUGADOR (Alpha 1.2+).
/// INFLAMABLE desde Beta 1.6 ("Wooden Stairs and Fences have become
/// flammable"); un hacha NO la cosecha más rápido que la mano
/// (Trivia) → tool None. Drops: sí misma (Beta 1.9pre6+).
pub const WOOD_STAIRS: u8 = 128;
/// Escalera de adoquín (wiki Stairs: "Cobblestone Stairs", data=67).
/// Receta: 6 adoquines → 4. Sin exige-pico (consistente con el
/// COBBLESTONE del clon, que no está en needs_pickaxe — la wiki no lo
/// dice; ROADMAP 16E §7).
pub const COBBLE_STAIRS: u8 = 129;
/// Escalera de ladrillo de piedra (wiki Stairs: "Stone Brick Stairs",
/// data=109). Receta: 6 ladrillos de piedra → 4. Stone-type: pico.
pub const STONE_BRICK_STAIRS: u8 = 130;
/// Escalera de ladrillo del Nether (wiki Stairs: "Nether Brick
/// Stairs", data=114, añadida en 1.9pr3). Receta: 6 ladrillos del
/// Nether → 4. Stone-type: pico.
pub const NETHER_BRICK_STAIRS: u8 = 131;
/// Losa de piedra (wiki Slab: damage=0). Receta: 3 piedra (columna)
/// → 3. Infobox: tool=wooden pickaxe → exige pico (el bug documentado
/// de la losa de madera — "wooden slabs can currently only be
/// collected with a pickaxe" — comparte data con las de piedra y se
/// aplica a TODAS: ROADMAP 16E §7). NO inflamable ("wooden slabs are
/// not affected by fire" vale para la de madera; la de piedra tampoco
/// arde). Mitad inferior/superior en World.variants.
pub const STONE_SLAB: u8 = 132;
/// Losa de madera (wiki Slab: "Wooden Slab", damage=2). Receta: 3
/// tablas → 3. NO inflamable (wiki Slab: "wooden slabs are not
/// affected by fire"). Exige pico (bug 2011 documentado).
pub const WOOD_SLAB: u8 = 133;
/// Losa de adoquín (wiki Slab: "Cobblestone Slab", damage=3).
/// Receta: 3 adoquines → 3. Exige pico.
pub const COBBLE_SLAB: u8 = 134;
/// Losa de ladrillo de piedra (wiki Slab: "Stone Bricks Slab",
/// damage=5; el clon usa el singular "Stone Brick Slab" por
/// consistencia con su bloque STONE_BRICK — ROADMAP 16E §10).
/// Receta: 3 ladrillos de piedra → 3. Exige pico.
pub const STONE_BRICK_SLAB: u8 = 135;
/// Losa doble de piedra (wiki Slab: data=43 "Double Slab"; "Two slabs
/// of the same type ... can be placed one on top of the other to make
/// a single full-size block"). CUBO COMPLETO (pase genérico de
/// mallado): solid+opaque. NO placeable (en Java 1.0 no existe ítem
/// de losa doble — sólo se obtiene apilando). Al romperse suelta 2
/// losas simples ("all double slabs yield 2 of their respective
/// single slabs when broken"). Hardness 3.0 (relleno documentado:
/// "take a longer time to break"). Nombre "<Material> Double Slab"
/// (reconstrucción — la wiki sólo documenta "Double Slab"; ROADMAP
/// 16E §10).
pub const STONE_DOUBLE_SLAB: u8 = 136;
/// Losa doble de madera (wiki Slab: "Sandstone, wooden, and
/// cobblestone double-slabs look exactly the same as their full block
/// counter-parts" — textura de tablas en las 6 caras).
pub const WOOD_DOUBLE_SLAB: u8 = 137;
/// Losa doble de adoquín (textura de adoquín, como su bloque).
pub const COBBLE_DOUBLE_SLAB: u8 = 138;
/// Losa doble de ladrillo de piedra (textura de ladrillo de piedra).
pub const STONE_BRICK_DOUBLE_SLAB: u8 = 139;
/// Capa de nieve (wiki Snow_2011 rev 202175: "Snow is a block
/// modifier", data=78, hardness=0.15, tool=spade, transparent).
/// SÓLO la forma el clima (nieve en la franja fría z<32, ROADMAP
/// 16F §3.7): placeable=false. NO sólida (la wiki 2011 no da el
/// campo solid; decisión documentada ROADMAP 16F §3.9: una caja de
/// 0.125 sin auto-paso bloquearía al jugador — se atraviesa). El
/// raycast (todo voxel no-AIR) SÍ la apunta → se rompe con pala
/// (1 Snowball) o no suelta nada con otra cosa. Grosor visual
/// único 2/16 (la Trivia jeb_ habla de grosor por data value —
/// simplificación de un solo grosor documentada).
pub const SNOW_LAYER: u8 = 140;
/// Bloque de nieve (wiki Snow_Block_2011 rev 188777: data=80,
/// tool=spade, stackable=Yes (64); "placed and destroyed with a
/// shovel, yielding 4 snowballs"). Cubo completo (pase genérico de
/// mallado). Hardness 0.5 (valor de relleno documentado — el
/// infobox 2011 no lista hardness; ROADMAP 16F §3.10). "not
/// destroyed by ... lava, fire, and torches, and are unaffected by
/// water": ningún sistema lo toca. Receta: 4 snowballs (2×2) → 1;
/// SIN receta inversa ("You cannot reverse the crafting process").
pub const SNOW_BLOCK: u8 = 141;
/// Jukebox (Fase 17B; wiki Jukebox_2011 rev 205714: bloque sólido,
/// data=84, receta 8 tablillas + 1 diamante en anillo, right-click
/// reproduce/eyecta un disco de música, al romperse suelta el bloque
/// Y el disco). ID 142 = el `FIRST_NON_BLOCK` previous → todos los
/// ítems se desplazan +1 (save v21, ROADMAP 17B §1/§7). Hardness 2.5
/// + tool Axe (relleno documentado — la wiki 2011 dice `tool=sword`
/// pero el clon no tiene variante Sword en ToolCategory; convención
/// de utility-blocks de madera = Axe).
pub const JUKEBOX: u8 = 142;

// --- Fase 18A (agricultura; ROADMAP 18A §2) -------------------------
// IDs al FINAL del espacio (compatibilidad de guardados v22: los
// voxels crudos nunca almacenan IDs nuevos en mundos anteriores).
/// Hierva alta (wiki Grass_Block_2011: «the tall grass that drops
/// seeds when destroyed»): no sólida, CRUZ X, solo worldgen (sin
/// forma de ítem — en 1.0 no se conseguía a mano).
pub const TALL_GRASS: u8 = 143;
/// Tierra de cultivo SECA (wiki Farmland_2011): se crea arando
/// dirt/grass con azada; al romperla suelta dirt.
pub const FARMLAND_DRY: u8 = 144;
/// Tierra de cultivo HÚMEDA (wiki Farmland_2011: «becomes darker to
/// replicate the appearance of wet soil»): hidratación por agua cercana
/// o lluvia; acelera el cultivo.
pub const FARMLAND_WET: u8 = 145;
/// Cultivo de trigo, etapas 0..7 (wiki Wheat_2011/Wheat_Seeds_2011):
/// la etapa viaja en el ID del bloque (persistencia vía voxels —
/// precedente: nivel del cable de redstone; NO se usa `world.stems`
/// porque no persiste). Etapa 7 = maduro cosechable.
pub const WHEAT_CROP_0: u8 = 146;
pub const WHEAT_CROP_1: u8 = 147;
pub const WHEAT_CROP_2: u8 = 148;
pub const WHEAT_CROP_3: u8 = 149;
pub const WHEAT_CROP_4: u8 = 150;
pub const WHEAT_CROP_5: u8 = 151;
pub const WHEAT_CROP_6: u8 = 152;
pub const WHEAT_CROP_7: u8 = 153;
/// Pastel (wiki Cake_2011): bloque sólido COMIBLE en porciones
/// (ROADMAP 18B §5). La forma de ítem vive en `items::CAKE` (287 —
/// el ID 154 colisiona numéricamente con STONE_SHOVEL, misma clase
/// de colisión que 18A pero con ítem propio). Las porciones
/// restantes (6..1) viajan en `world.variants` (persisten en v22).
pub const CAKE: u8 = 154;

// --- Fase 19 (decoración; ROADMAP 19 §2) --------------------------------
// IDs ≥ 143 colisionan numéricamente con el espacio de ítems
// no-bloque (misma clase que 18A/18B): las formas de ítem viven en
// `items.rs` (PUMPKIN 292, JACK_O_LANTERN 293, ROSE 294, DANDELION
// 295, PUMPKIN_SEEDS 296) con casos especiales en `to_block` (patrón
// CAKE 18B). PUMPKIN_STEM NO tiene forma de ítem (placeable=false).

/// Calabaza (wiki Pumpkin_2011 data=86): «an uncommon block that
/// appears on grass in a similar manner to mushrooms but does not
/// spread». «Pumpkins can currently only be found with a carved
/// face» — la cara tallada viaja en la variante de orientación
/// (§3.3: «When placed, pumpkins automatically face the player»).
pub const PUMPKIN: u8 = 155;
/// Jack-O-Lantern (wiki Halloween_Update_2011: «Craftable
/// Jack-O-Lanterns»): calabaza iluminada — light_emission 15 (relleno
/// documentado: la wiki 2011 no lista luz; la actual «light=Yes
/// (15)»). Misma geometría/orientación que PUMPKIN.
pub const JACK_O_LANTERN: u8 = 156;
/// Tallo de calabaza (granja 16C-espejo): no sólido, CRUZ X, sin
/// forma de ítem (placeable=false — DESVIACIÓN documentada: id ≥ 143
/// colisiona con el espacio de ítems; en 1.0 los tallos tampoco son
/// ítems). Etapa joven/madura en `world.stems` (como MELON_STEM).
pub const PUMPKIN_STEM: u8 = 157;
/// Rosa (wiki Flower_2011 data=38): «Roses can be collected in one
/// hit». CRUZ X, no sólida, placeable sobre hierba/tierra.
pub const ROSE: u8 = 158;
/// Diente de León (wiki Flower_2011 data=37): idem rosa. En 1.0 hay
/// SOLO estas dos flores PC («Cyan Flower» es de Pocket Edition).
pub const DANDELION: u8 = 159;
/// Valla de madera (wiki Fence_2011 data=85 — fuente especial:
/// snapshot de archive.org del 2011-11-12; minecraft.wiki perdió el
/// historial pre-2023): «count as one and a half blocks tall for
/// player/mob collision, and one block tall for all other purposes.
/// This prevents players and mobs from jumping over them». En el clon:
/// caja PARCIAL de 1.5 para el jugador (`collides`, precedentes 16E) y
/// véxel completo para mobs (`solid_at` — DESVIACIÓN documentada).
/// Geometría procedural de poste + brazos hacia CUALQUIER vecino
/// no-aire (wiki 1.9pre+: «connects to any block placed next to it»).
/// Hardness 2.0 = VALOR RELLENO (wiki muda); tool=None (infobox
/// vacío); la espada la rompe más rápido y gasta el doble (§3.6).
/// Inflamable (wiki: «flammable as of Beta 1.6») y combustible de
/// horno (wiki: «can also be used to fuel a furnace»).
pub const FENCE: u8 = 160;
/// Barras de hierro (wiki Iron_Bars_2011 data=101): «serve a similar
/// purpose to fences or a glass pane». Cubo completo con culling
/// (las filas quedan continuas); tile con huecos alfa. tool=Pickaxe
/// (wiki) → requiere pico para soltar drop. Hardness 5.0 = VALOR
/// RELLENO (la trivia «7 s con pico de diamante» no cuadra con la
/// fórmula Breaking de la propia wiki — ROADMAP 20 §1).
pub const IRON_BARS: u8 = 161;
/// Panel de vidrio (wiki Glass_Pane_2011 data=102): «connect to
/// adjacent panes» (en 1.0 SÓLO a otros paneles) y «same texture as
/// Glass» (reutiliza tile::GLASS). Geometría de losas finas (1/16)
/// según conexiones: ┼ aislado, plano un eje, ┌/┬ dos ejes (wiki).
/// Colisión: véxel completo (detiene el agua — «displace water»).
/// Sin drops desde Beta 1.9pre2 (wiki). Hardness 0.3 = VALOR RELLENO
/// (wiki «?»; iguala el vidrio del clon); tool=None (wiki sword — el
/// ToolCategory del clon no tiene espada, precedente 17B/19).
pub const GLASS_PANE: u8 = 162;
/// Escalera de mano (wiki Ladder_2011 data=65): «Wooden blocks used
/// for climbing walls either vertically or horizontally. They can only
/// be placed on the sides of other blocks». NO sólida (el jugador la
/// atraviesa — la escalera es una caja FINA decorativa pegada a la cara
/// del soporte; el trepado vive en `player::update`). Variante 0..3 =
/// dirección HACIA el bloque de soporte (0=+X, 1=−X, 2=+Z, 3=−Z —
/// codificación de escaleras 16E), persistida en `World.variants`
/// (v22 → SIN migración). Hardness 0.4 = VALOR RELLENO (el infobox
/// 2011 no la lista); tool=None (wiki dice Sword — el ToolCategory del
/// clon no tiene espada; precedente 17B/19/20).
pub const LADDER: u8 = 163;

/// Fase 21B (wiki Trapdoor_2011 / Fence_Gate_2011; ROADMAP 21B §2):
/// TRAMPILLA — «a horizontal door that fills one block space» (Beta
/// 1.6; espesor real 3/16). Sólida (wiki Solid Block) pero su caja de
/// colisión es FINA según estado (mallado/colisión propios — §3.4/§3.5
/// de 21B); el estado abierto/cerrado + cara del soporte + bisagra
/// viajan en `World.variants` (mecanismo 16E/21A, persistido v22).
pub const TRAPDOOR: u8 = 164;

/// PORTÓN DE VALLA — «count as one and a half blocks tall for player
/// and mob collisions» (Beta 1.8; cierra/saltá igual que la valla 20;
/// abierto = atraviesable). Estado + eje + lado de vaivén en
/// `World.variants`.
pub const FENCE_GATE: u8 = 165;

/// Fase 22A (ROADMAP 22A §2; wiki Cactus_2011): cactus — «a block
/// that is found naturally on Sand», daño por contacto, se funde en
/// el horno para el tinte verde de cactus.
pub const CACTUS: u8 = 166;

// --- Fase 22B (ROADMAP 22B §2; wiki Wool_2011 data values 1-15) -----
// LAS 15 LANAS DE COLORES — «same colour only» (no se apilan con la
// blanca ni con otro color: cada color es su propio ID). El orden es
// el de los data values de la página Wool (white=0 es WOOL=24
// existente). El color viaja en el ID, NO en variantes
// (needs_variant=false). Inflamables («very flammable»), fuel 0
// (VALOR RELLENO — la wiki calla), hardness 0.8 (VALOR RELLENO —
// desviación documentada como en 21B).
pub const ORANGE_WOOL: u8 = 167;
pub const MAGENTA_WOOL: u8 = 168;
pub const LIGHT_BLUE_WOOL: u8 = 169;
pub const YELLOW_WOOL: u8 = 170;
pub const LIME_WOOL: u8 = 171;
pub const PINK_WOOL: u8 = 172;
pub const GRAY_WOOL: u8 = 173;
pub const LIGHT_GRAY_WOOL: u8 = 174;
pub const CYAN_WOOL: u8 = 175;
pub const PURPLE_WOOL: u8 = 176;
pub const BLUE_WOOL: u8 = 177;
pub const BROWN_WOOL: u8 = 178;
pub const GREEN_WOOL: u8 = 179;
pub const RED_WOOL: u8 = 180;
pub const BLACK_WOOL: u8 = 181;

// --- Fase 23 (huecos clásicos de 1.0) ---------------------------------
// IDs al FINAL para conservar los guardados existentes. Los bloques con
// ID >= FIRST_NON_BLOCK (143) tienen su forma de ítem en el espacio
// no-bloque (items.rs) y se obtienen con `items::to_block`.
pub const SANDSTONE: u8 = 182;
pub const SANDSTONE_SLAB: u8 = 183;
pub const SANDSTONE_DOUBLE_SLAB: u8 = 184;
pub const CLAY: u8 = 185;
pub const BRICKS: u8 = 186;
pub const BRICK_STAIRS: u8 = 187;
pub const BRICK_SLAB: u8 = 188;
pub const BRICK_DOUBLE_SLAB: u8 = 189;
pub const ICE: u8 = 190;
pub const MYCELIUM: u8 = 191;
pub const SPONGE: u8 = 192;
pub const MOSSY_STONE_BRICK: u8 = 193;
pub const CRACKED_STONE_BRICK: u8 = 194;
pub const TNT: u8 = 195;
pub const CAULDRON: u8 = 196;

pub const BLOCK_COUNT: usize = 197; // 0..=196

/// ¿Es un bloque de lana (blanca o de color)? Fase 22B — lo usan las
/// tijeras (rotura instantánea; wiki Shears_2011 trivia) y los tests.
#[inline]
pub fn is_wool_any(id: u8) -> bool {
    id == WOOL || (ORANGE_WOOL..=BLACK_WOOL).contains(&id)
}

/// ¿Es un bloque de agua (cualquier nivel)?
#[inline]
pub fn is_water(id: u8) -> bool {
    (WATER_BASE..=WATER_BASE + WATER_MAX_LEVEL).contains(&id)
}

/// ¿Es un bloque de lava (cualquier nivel)?
#[inline]
pub fn is_lava(id: u8) -> bool {
    (LAVA_BASE..=LAVA_BASE + LAVA_MAX_LEVEL).contains(&id)
}

// --- Fase 18A (agricultura): consultas de bloques de cultivo ---------

/// ¿Es hierva alta? (decoración worldgen; suelta semillas al romperse)
// allow(dead_code): el worldgen y las mecánicas de 18A (pendientes) la
// consumen — la capa de contenido ya está completa.
#[allow(dead_code)]
#[inline]
pub fn is_tall_grass(id: u8) -> bool {
    id == TALL_GRASS
}

/// ¿Es tierra de cultivo (seca o húmeda)?
// allow(dead_code): arar/plantar/hidratación de 18A (pendientes).
#[allow(dead_code)]
#[inline]
pub fn is_farmland(id: u8) -> bool {
    id == FARMLAND_DRY || id == FARMLAND_WET
}

/// ¿Es una etapa del cultivo de trigo?
#[inline]
pub fn is_wheat_crop(id: u8) -> bool {
    (WHEAT_CROP_0..=WHEAT_CROP_7).contains(&id)
}

/// Etapa (0..=7) de un cultivo de trigo; None si no lo es.
// allow(dead_code): crecimiento/pisoteo/cosecha de 18A (pendientes).
#[allow(dead_code)]
#[inline]
pub fn wheat_crop_stage(id: u8) -> Option<u8> {
    if is_wheat_crop(id) {
        Some(id - WHEAT_CROP_0)
    } else {
        None
    }
}

/// ¿Es un pastel? (ROADMAP 18B §5: bloque comible en porciones)
#[inline]
pub fn is_cake(id: u8) -> bool {
    id == CAKE
}

/// ¿Es un fluido (agua o lava)?
#[inline]
pub fn is_fluid(id: u8) -> bool {
    is_water(id) || is_lava(id)
}

/// ¿Es fuego? (Fase 13A; wiki Fire).
#[inline]
pub fn is_fire(id: u8) -> bool {
    id == FIRE
}

/// ¿Es un bloque de portal del Nether? (Fase 13B; wiki Nether Portal).
#[inline]
pub fn is_portal(id: u8) -> bool {
    id == NETHER_PORTAL
}

/// ¿Es Moco del Nether? (Fase 13D; wiki Nether Wart). Las etapas de
/// crecimiento viven en `World.warts`.
#[inline]
pub fn is_nether_wart(id: u8) -> bool {
    id == NETHER_WART
}

/// ¿Es un generador de mobs? (Fase 13D; wiki Monster Spawner).
#[inline]
pub fn is_spawner(id: u8) -> bool {
    id == MONSTER_SPAWNER
}

/// ¿Es Nether Brick? (Fase 13D; wiki Nether Fortress): las fireballs
/// de Ghast no lo destruyen ("materials that Ghast fireballs can't
/// destroy").
#[inline]
pub fn is_nether_brick(id: u8) -> bool {
    id == NETHER_BRICK
}

/// ¿Es Stone Brick? (Fase 14A; wiki Stone Bricks): material de los
/// strongholds.
#[inline]
pub fn is_stone_brick(id: u8) -> bool {
    matches!(id, STONE_BRICK | MOSSY_STONE_BRICK | CRACKED_STONE_BRICK)
}

/// ¿Es End Stone? (Fase 14A; wiki End Stone): la roca de la isla del
/// End. El Ender Dragon NO la destruye (14C).
#[inline]
pub fn is_end_stone(id: u8) -> bool {
    id == END_STONE
}

/// ¿Es un portal del End (bloque activado)? (Fase 14A; wiki Technical
/// blocks § End Portal): atraviesa al jugador y lo teletransporta al
/// End.
#[inline]
pub fn is_end_portal(id: u8) -> bool {
    id == END_PORTAL
}

/// ¿Es un marco del portal del End (con o sin ojo)? (Fase 14A; wiki
/// Technical blocks § End Portal Frame).
#[inline]
pub fn is_end_portal_frame(id: u8) -> bool {
    id == END_PORTAL_FRAME || id == END_PORTAL_FRAME_EYE
}

/// ¿El marco del portal del End ya tiene un Eye of Ender insertado?
/// (Fase 14A). El estado viaja en el ID.
#[inline]
pub fn frame_has_eye(id: u8) -> bool {
    id == END_PORTAL_FRAME_EYE
}

/// ¿El bloque es INFLAMABLE? (Fase 13A; wiki Fire: "Wood, Logs, Leaves,
/// Vines, Wool, and Bookcase blocks are all flammable"). Enredaderas y
/// bookcase no existen en este clon; la lana sí (drop de ovejas, Fase
/// 10). Las hojas arden "slightly faster" que la madera — la diferencia
/// de velocidad se omite (simplificación documentada). Fase 16E (wiki
/// Stairs History): "as of Beta 1.6, Wooden Stairs and Fences have
/// become flammable" → la escalera de madera arde; la losa de madera
/// NO ("wooden slabs are not affected by fire", wiki Slab).
#[inline]
pub fn flammable(id: u8) -> bool {
    // Fase 20 (wiki Fence_2011 History): «Fences became flammable as
    // of Beta 1.6» (+ wiki Stairs ya citada en 16E: «Wooden Stairs
    // and Fences have become flammable»).
    // Fase 21B (ROADMAP 21B §2): FENCE_GATE=TRUE es VALOR RELLENO (la
    // wiki del portón calla; familia madera como la valla). La
    // TRAPDOOR NO quema (wiki explícita: «Like doors, trapdoors are
    // not flammable and do not burn»).
    matches!(
        id,
        OAK_PLANKS | OAK_LOG | OAK_LEAVES | WOOL | WOOD_STAIRS | FENCE
            | FENCE_GATE
            // Fase 22B (ROADMAP 22B §2; wiki Wool_2011): las 15 lanas
            // de colores también queman («very flammable»).
            | ORANGE_WOOL..=BLACK_WOOL
    )
}

/// Nivel de flujo de un fluido (0 = fuente). Fuera de fluido: 255.
#[inline]
pub fn fluid_level(id: u8) -> u8 {
    if is_water(id) {
        id - WATER_BASE
    } else if is_lava(id) {
        id - LAVA_BASE
    } else {
        255
    }
}

/// ID del bloque de agua de nivel `level` (0 = fuente).
#[inline]
pub fn water_id(level: u8) -> u8 {
    WATER_BASE + level.min(WATER_MAX_LEVEL)
}

/// ID del bloque de lava de nivel `level` (0 = fuente).
#[inline]
pub fn lava_id(level: u8) -> u8 {
    LAVA_BASE + level.min(LAVA_MAX_LEVEL)
}

/// ID del fluido `water` con nivel `level`.
#[inline]
pub fn fluid_id(water: bool, level: u8) -> u8 {
    if water {
        water_id(level)
    } else {
        lava_id(level)
    }
}

/// ¿Mismo fluido (agua con agua, lava con lava)?
#[inline]
pub fn same_fluid(a: u8, b: u8) -> bool {
    (is_water(a) && is_water(b)) || (is_lava(a) && is_lava(b))
}

// --- Helpers de Fase 12 (redstone) ---

/// ¿Es cable de redstone (cualquier nivel de alimentación)?
#[inline]
pub fn is_wire(id: u8) -> bool {
    (REDSTONE_WIRE_BASE..=REDSTONE_WIRE_BASE + WIRE_MAX_POWER).contains(&id)
}

/// Nivel de alimentación del cable (0 = sin alimentar). No cable: 255.
#[inline]
pub fn wire_power(id: u8) -> u8 {
    if is_wire(id) {
        id - REDSTONE_WIRE_BASE
    } else {
        255
    }
}

/// ID del cable con nivel `power` (0..=15).
#[inline]
pub fn wire_id(power: u8) -> u8 {
    REDSTONE_WIRE_BASE + power.min(WIRE_MAX_POWER)
}

/// ¿Es una antorcha de redstone (cualquier estado)?
#[inline]
pub fn is_rs_torch(id: u8) -> bool {
    id == REDSTONE_TORCH_OFF || id == REDSTONE_TORCH_ON
}

/// ¿Es una palanca (cualquier estado)?
#[inline]
pub fn is_lever(id: u8) -> bool {
    id == LEVER_OFF || id == LEVER_ON
}

/// ¿Es un botón de piedra (cualquier estado)?
#[inline]
pub fn is_button(id: u8) -> bool {
    id == STONE_BUTTON_UP || id == STONE_BUTTON_DOWN
}

/// ¿Es una placa de presión (madera o piedra)?
#[inline]
pub fn is_plate(id: u8) -> bool {
    id == WOOD_PLATE || id == STONE_PLATE
}

/// ¿Es un mineral (mena) del Overworld? (incluye la variante encendida
/// de la mena de redstone; las menas se tallan al excavar cuevas).
#[inline]
pub fn is_ore(id: u8) -> bool {
    matches!(
        id,
        COAL_ORE
            | IRON_ORE
            | GOLD_ORE
            | DIAMOND_ORE
            | REDSTONE_ORE
            | GLOWING_REDSTONE_ORE
            | LAPIS_ORE
    )
}

/// ¿Es una puerta de madera (cualquier estado y celda)?
#[inline]
pub fn is_door(id: u8) -> bool {
    (WOOD_DOOR_CLOSED_BOTTOM..=WOOD_DOOR_OPEN_TOP).contains(&id)
}

/// ¿Es la celda INFERIOR de una puerta?
#[inline]
pub fn is_door_bottom(id: u8) -> bool {
    id == WOOD_DOOR_CLOSED_BOTTOM || id == WOOD_DOOR_OPEN_BOTTOM
}

/// ¿Es la celda SUPERIOR de una puerta?
#[inline]
pub fn is_door_top(id: u8) -> bool {
    id == WOOD_DOOR_CLOSED_TOP || id == WOOD_DOOR_OPEN_TOP
}

/// ¿La puerta está ABIERTA (cualquiera de sus dos celdas)? Las puertas
/// abiertas no tienen caja de colisión: dejan pasar jugador y mobs.
#[inline]
pub fn door_is_open(id: u8) -> bool {
    id == WOOD_DOOR_OPEN_BOTTOM || id == WOOD_DOOR_OPEN_TOP
}

/// Puerta de madera (17-dic-2026): variante = dirección hacia la que MIRA
/// la cara frontal de la puerta cerrada (la que mira al jugador al
/// colocarla), misma codificación que escaleras/calabazas: 0=+X, 1=−X,
/// 2=+Z, 3=−Z. El bit 2 (0x04) guarda el lado de la BISAGRA: 0 = borde
/// bajo (−Z si la puerta mira en X, −X si mira en Z), 1 = borde alto.
/// La variante se guarda en `World.variants` en las DOS celdas (inferior
/// y superior) y se conserva al abrir/cerrar. Las variantes legacy 0..3
/// equivalen a bisagra 0.
#[inline]
pub fn door_facing(variant: u8) -> u8 {
    variant & 0x03
}

/// Lado de la bisagra de la puerta (0 = borde bajo, 1 = borde alto).
#[inline]
pub fn door_hinge(variant: u8) -> u8 {
    (variant >> 2) & 0x01
}

/// Compone una variante de puerta con orientación + bisagra.
#[inline]
pub fn door_variant_with_hinge(facing: u8, hinge: u8) -> u8 {
    (facing & 0x03) | ((hinge & 0x01) << 2)
}

/// Variante de puerta desde el desplazamiento horizontal (dx, dz) de la
/// celda al jugador: la puerta mira HACIA el jugador al colocarla.
#[inline]
pub fn door_variant_from_offsets(dx: f32, dz: f32) -> u8 {
    stair_dir_from_offsets(dx, dz)
}

/// Variante de puerta al colocarla: orientación hacia el jugador y
/// bisagra en el lado CONTRARIO al desplazamiento lateral del jugador
/// (la hoja abierta queda del lado de la pared, no en medio del paso).
/// Si el jugador está centrado, la bisagra va al borde bajo.
#[inline]
pub fn door_variant_from_offsets_with_hinge(dx: f32, dz: f32) -> u8 {
    let facing = door_variant_from_offsets(dx, dz);
    let hinge = if facing < 2 {
        if dz >= 0.0 { 0 } else { 1 }
    } else if dx >= 0.0 {
        0
    } else {
        1
    };
    door_variant_with_hinge(facing, hinge)
}

/// ¿Es un repetidor?
#[inline]
pub fn is_repeater(id: u8) -> bool {
    id >= REDSTONE_REPEATER_BASE && id < REDSTONE_REPEATER_BASE + 32
}

/// Dirección de un repetidor (0=+X, 1=−X, 2=+Z, 3=−Z). No repetidor: 255.
#[inline]
pub fn repeater_dir(id: u8) -> u8 {
    if is_repeater(id) {
        (id - REDSTONE_REPEATER_BASE) / 8
    } else {
        255
    }
}

/// Retardo de un repetidor (1..4 ticks). No repetidor: 255.
#[inline]
pub fn repeater_delay(id: u8) -> u8 {
    if is_repeater(id) {
        ((id - REDSTONE_REPEATER_BASE) / 2) % 4 + 1
    } else {
        255
    }
}

/// ¿El repetidor está alimentando (salida activa)?
#[inline]
pub fn repeater_on(id: u8) -> bool {
    is_repeater(id) && (id - REDSTONE_REPEATER_BASE) % 2 == 1
}

/// ID de un repetidor con dirección, retardo y estado dados.
#[inline]
pub fn repeater_id(dir: u8, delay: u8, on: bool) -> u8 {
    let dir = dir % REPEATER_DIR_COUNT;
    let delay = delay.clamp(REPEATER_DELAY_MIN, REPEATER_DELAY_MAX);
    REDSTONE_REPEATER_BASE + dir * 8 + (delay - 1) * 2 + u8::from(on)
}

/// Vector (dx, dz) de una dirección de repetidor (0=+X, 1=−X, 2=+Z, 3=−Z).
#[inline]
pub fn repeater_vec(dir: u8) -> (i32, i32) {
    match dir % 4 {
        0 => (1, 0),
        1 => (-1, 0),
        2 => (0, 1),
        _ => (0, -1),
    }
}

/// ¿Es un componente de redstone (algo que alimentar, conmutar o propagar)?
#[inline]
pub fn is_redstone_component(id: u8) -> bool {
    is_wire(id)
        || is_rs_torch(id)
        || is_lever(id)
        || is_button(id)
        || is_plate(id)
        || is_repeater(id)
}

/// ¿Es un raíl (cualquier tipo)? (Fase 12B; wiki Rail/Powered Rail/
/// Detector Rail). Los tres comparten familia para conectividad de forma.
#[inline]
pub fn is_rail(id: u8) -> bool {
    id == RAIL || id == POWERED_RAIL || id == DETECTOR_RAIL
}

// --- Fase 16E (wiki Stairs_2011 / Slab_2011): helpers de escaleras y
// losas. La orientación/mitad NO viaja en el ID (ROADMAP 16E §3): vive
// en `World.variants`. Convención de orientación de escalera = la del
// repetidor (0=+X, 1=−X, 2=+Z, 3=−Z): la dirección hacia la que MIRA
// el escalón (el lado bajo/abierto; el respaldo alto queda en el borde
// contrario).
/// ¿Es una escalera (cualquier material)?
#[inline]
pub fn is_stair(id: u8) -> bool {
    (WOOD_STAIRS..=NETHER_BRICK_STAIRS).contains(&id) || id == BRICK_STAIRS
}

/// ¿Es una losa SIMPLE (mitad de celda; la mitad vive en variants)?
#[inline]
pub fn is_slab_single(id: u8) -> bool {
    (STONE_SLAB..=STONE_BRICK_SLAB).contains(&id)
        || id == SANDSTONE_SLAB
        || id == BRICK_SLAB
}

/// ¿Es una losa DOBLE (cubo completo)?
#[inline]
pub fn is_slab_double(id: u8) -> bool {
    (STONE_DOUBLE_SLAB..=STONE_BRICK_DOUBLE_SLAB).contains(&id)
        || id == SANDSTONE_DOUBLE_SLAB
        || id == BRICK_DOUBLE_SLAB
}

/// ¿Es hielo? (Fase 23: deslizante y se rompe en agua si tiene soporte).
#[inline]
pub fn is_ice(id: u8) -> bool {
    id == ICE
}

/// ¿Es TNT? (Fase 23).
#[inline]
pub fn is_tnt(id: u8) -> bool {
    id == TNT
}

/// ¿Es un caldero? (Fase 23).
#[inline]
pub fn is_cauldron(id: u8) -> bool {
    id == CAULDRON
}

/// ¿Necesita mantenimiento de variante (escalera/losa simple)? Las
/// losas dobles NO tienen variante (cubo completo). Fase 19: la
/// calabaza y el Jack-O-Lantern llevan la ORIENTACIÓN de la cara
/// tallada (wiki Pumpkin_2011: «When placed, pumpkins automatically
/// face the player») — misma codificación que escaleras
/// (`stair_dir_from_offsets`: 0=+X, 1=−X, 2=+Z, 3=−Z). Fase 21A: la
/// escalera lleva la dirección HACIA el bloque de soporte (misma
/// codificación; ROADMAP 21A §2/§3.1).
#[inline]
pub fn needs_variant(id: u8) -> bool {
    is_stair(id)
        || is_slab_single(id)
        || is_pumpkin_family(id)
        || id == LADDER
        // Fase 21B (ROADMAP 21B §2): trampilla y portón llevan su
        // estado (abierto/cerrado + orientación) en `World.variants`.
        || id == TRAPDOOR
        || id == FENCE_GATE
        // 17-dic-2026: la puerta de madera lleva su orientación en la
        // variante (se conserva al abrir/cerrar: ambos IDs son door).
        || is_door(id)
        // Fase 23: el caldero guarda su nivel de agua (0 vacío, 1..3
        // botellas) en `World.variants`.
        || id == CAULDRON
}

/// Fase 21A (wiki Ladder_2011; ROADMAP 21A §3.1): ¿puede una escalera
/// apoyarse en el bloque `support`? La wiki: «They can only be placed
/// on the sides of other blocks» + «cannot be placed on glass» +
/// History B1.6: «made impossible to place ladders on Glowstone». El
/// clon exige además soporte de CUBO COMPLETO (no escaleras/losas/
/// calabazas — `needs_variant`) ni la familia valla (FENCE/
/// NETHER_BRICK_FENCE) ni paneles (GLASS_PANE): cajas parciales o
/// finas no son «the sides of other blocks» en el sentido 1.0.
#[inline]
pub fn ladder_support_ok(support: u8) -> bool {
    if !is_solid(support) || needs_variant(support) {
        return false;
    }
    !matches!(
        support,
        FENCE | NETHER_BRICK_FENCE | GLASS_PANE | GLASS | GLOWSTONE
    )
}

/// Fase 21A: variante de la escalera = dirección HACIA el soporte, a
/// partir de la normal de la cara clicada (normal = adjacent − block).
/// Codificación de escaleras: 0=+X, 1=−X, 2=+Z, 3=−Z. Cara lateral
/// garantizada por el llamador (`do_place` rechaza normal_y ≠ 0).
#[inline]
pub fn ladder_variant_from_normal(normal_x: i32, normal_z: i32) -> u8 {
    if normal_x == 1 {
        1 // soporte en −X de la escalera.
    } else if normal_x == -1 {
        0 // soporte en +X.
    } else if normal_z == 1 {
        3 // soporte en −Z.
    } else {
        2 // soporte en +Z.
    }
}

/// Fase 21B (ROADMAP 21B §3.1): ¿es la trampilla?
#[inline]
pub fn is_trapdoor(id: u8) -> bool {
    id == TRAPDOOR
}

/// Fase 21B (ROADMAP 21B §3.1): ¿es el portón de valla?
#[inline]
pub fn is_fence_gate(id: u8) -> bool {
    id == FENCE_GATE
}

/// Fase 21B (ROADMAP 21B §3.1): cara HACIA el soporte de la trampilla
/// (0=−Y suelo/floor, 1=+Y techo/ceiling, 2=+X, 3=−X, 4=+Z, 5=−Z —
/// convención «hacia el soporte» de la escalera 21A) a partir de la
/// normal del raycast. La normal = adjacent − block apunta DEL soporte
/// HACIA la celda destino, así que la cara es lo OPUESTO.
pub fn trapdoor_face_from_normal(normal_x: i32, normal_y: i32, normal_z: i32) -> u8 {
    if normal_y == 1 {
        0 // el soporte está DEBAJO (suelo).
    } else if normal_y == -1 {
        1 // el soporte está ENCIMA (techo).
    } else if normal_x == 1 {
        3 // el soporte está en −X.
    } else if normal_x == -1 {
        2 // el soporte está en +X.
    } else if normal_z == 1 {
        5 // el soporte está en −Z.
    } else {
        4 // el soporte está en +Z.
    }
}

/// Fase 21B (ROADMAP 21B §3.1): bisagra de la trampilla desde el yaw
/// del jugador al colocar. Floor/ceiling (face 0/1): arista
/// HORIZONTAL dominante de la mirada (0=+X, 1=−X, 2=+Z, 3=−Z —
/// convención escalera/repetidor). Wall (face 2..5): arista VERTICAL
/// perpendicular a la normal — 0 = lado −perpendicular, 1 = lado
/// +perpendicular (signo de la proyección de la mirada).
pub fn trapdoor_hinge_from_yaw(yaw: f32, face: u8) -> u8 {
    let fx = yaw.sin();
    let fz = -yaw.cos();
    if face <= 1 {
        if fx.abs() > fz.abs() {
            if fx > 0.0 {
                0
            } else {
                1
            }
        } else if fz > 0.0 {
            2
        } else {
            3
        }
    } else if face <= 3 {
        // Pared con normal en X: perpendiculares = Z.
        if fz > 0.0 {
            0
        } else {
            1
        }
    } else {
        // Pared con normal en Z: perpendiculares = X.
        if fx > 0.0 {
            0
        } else {
            1
        }
    }
}

/// Fase 21B (ROADMAP 21B §3.1): variante del portón desde el yaw
/// («automatically face towards the player»): el panel se extiende
/// PERPENDICULAR al eje dominante de la mirada; el lado de vaivén
/// (bit 3) = signo del eje dominante (el panel barre hacia el lado
/// opuesto al colocador — «always open away from the player»).
pub fn fence_gate_variant_from_yaw(yaw: f32) -> u8 {
    let fx = yaw.sin();
    let fz = -yaw.cos();
    if fx.abs() > fz.abs() {
        // Mirada dominante en X → panel a lo largo de Z (eje 1),
        // barre hacia ±X según el signo de fx.
        let swing = if fx > 0.0 { 1u8 } else { 0u8 };
        1 | (swing << 3)
    } else {
        // Mirada dominante en Z → panel a lo largo de X (eje 0),
        // barre hacia ±Z según el signo de fz.
        let swing = if fz > 0.0 { 1u8 } else { 0u8 };
        swing << 3
    }
}

/// Fase 21B: ¿la trampilla (variante) está abierta? (bit 3).
#[inline]
pub fn trapdoor_is_open(variant: u8) -> bool {
    variant & 0x08 != 0
}

/// Fase 21B: variante de trampilla con el bit open conmutado.
#[inline]
pub fn trapdoor_toggle_open(variant: u8) -> u8 {
    variant ^ 0x08
}

/// Fase 21B: cara de la trampilla (bits 0-2).
#[inline]
pub fn trapdoor_face(variant: u8) -> u8 {
    variant & 0x07
}

/// Fase 21B: ¿el portón (variante) está abierto? (bit 2).
#[inline]
pub fn fence_gate_is_open(variant: u8) -> bool {
    variant & 0x04 != 0
}

/// Fase 21B: variante de portón con el bit open conmutado.
#[inline]
pub fn fence_gate_toggle_open(variant: u8) -> u8 {
    variant ^ 0x04
}

/// Fase 21B: eje del panel del portón (bits 0-1: 0=X, 1=Z).
#[inline]
pub fn fence_gate_axis(variant: u8) -> u8 {
    variant & 0x03
}

/// Fase 21B (ROADMAP 21B §3.1): celda del SOPORTE de una trampilla a
/// partir de su variante (la cara bits 0-2 apunta HACIA el soporte).
pub fn trapdoor_support_cell(x: i32, y: i32, z: i32, variant: u8) -> (i32, i32, i32) {
    match trapdoor_face(variant) {
        0 => (x, y - 1, z), // floor: soporte DEBAJO.
        1 => (x, y + 1, z), // ceiling: soporte ENCIMA.
        2 => (x + 1, y, z), // soporte en +X.
        3 => (x - 1, y, z), // soporte en −X.
        4 => (x, y, z + 1), // soporte en +Z.
        _ => (x, y, z - 1), // soporte en −Z.
    }
}

/// Fase 19 (ROADMAP 19 §3.7): ¿es la familia calabaza/Jack-O-Lantern
/// (geometría propia con cara según variante en meshing)?
#[inline]
pub fn is_pumpkin_family(id: u8) -> bool {
    id == PUMPKIN || id == JACK_O_LANTERN
}

/// Fase 19 (ROADMAP 19 §3): ¿es una flor (CRUZ X colocable sobre
/// hierba/tierra, con regla de pop-out por oscuridad)?
#[inline]
pub fn is_flower(id: u8) -> bool {
    id == ROSE || id == DANDELION
}

/// Losa doble del mismo material que una losa simple dada. Las losas
/// antiguas conservan el offset +4 (132↔136 … 135↔139); las de la
/// Fase 23 (arenisca 183↔184 y ladrillo 188↔189) usan su pareja
/// contigua. Losa simple no válida: None.
#[inline]
pub fn slab_double_of(id: u8) -> Option<u8> {
    match id {
        STONE_SLAB..=STONE_BRICK_SLAB => Some(id + 4),
        SANDSTONE_SLAB => Some(SANDSTONE_DOUBLE_SLAB),
        BRICK_SLAB => Some(BRICK_DOUBLE_SLAB),
        _ => None,
    }
}

/// Losa simple del mismo material que una losa doble dada.
#[inline]
pub fn slab_single_of(id: u8) -> Option<u8> {
    match id {
        STONE_DOUBLE_SLAB..=STONE_BRICK_DOUBLE_SLAB => Some(id - 4),
        SANDSTONE_DOUBLE_SLAB => Some(SANDSTONE_SLAB),
        BRICK_DOUBLE_SLAB => Some(BRICK_SLAB),
        _ => None,
    }
}

/// ¿Misma familia de losa (simple/doble del MISMO material)? Regla de
/// fusión en apilado (wiki Slab: "different slab types cannot be
/// mixed in this way"): mismo material → doble; distinto → no.
#[inline]
pub fn same_slab_material(a: u8, b: u8) -> bool {
    let ma = if is_slab_single(a) {
        a
    } else if let Some(single) = slab_single_of(a) {
        single
    } else {
        return false;
    };
    let mb = if is_slab_single(b) {
        b
    } else if let Some(single) = slab_single_of(b) {
        single
    } else {
        return false;
    };
    ma == mb
}

/// Fase 24 (soporte de bloques; wiki Java 1.0): ¿es un bloque que se
/// rompe/poppea cuando falta el bloque que lo sostiene? Incluye plantas
/// de suelo, cultivos, nieve, componentes de redstone y fijaciones.
pub fn support_dependent(id: u8) -> bool {
    matches!(
        id,
        ROSE | DANDELION
            | TALL_GRASS
            | MUSHROOM_BROWN
            | MUSHROOM_RED
            | SNOW_LAYER
            | SUGAR_CANE
            | MELON_STEM
            | PUMPKIN_STEM
            | NETHER_WART
            | CAKE
            | LADDER
            | TORCH
            | LEVER_OFF
            | LEVER_ON
            | STONE_BUTTON_UP
            | STONE_BUTTON_DOWN
            | WOOD_PLATE
            | STONE_PLATE
            | RAIL
            | POWERED_RAIL
            | DETECTOR_RAIL
            | WOOD_DOOR_CLOSED_BOTTOM
            | WOOD_DOOR_CLOSED_TOP
            | WOOD_DOOR_OPEN_BOTTOM
            | WOOD_DOOR_OPEN_TOP
            | TRAPDOOR
    ) || is_wheat_crop(id)
        || is_rs_torch(id)
        || is_repeater(id)
        || is_wire(id)
}

/// Fase 24: celda del bloque de SOPORTE de una escalera según la
/// variante (0=+X, 1=−X, 2=+Z, 3=−Z — dirección HACIA el soporte,
/// misma convención que `ladder_variant_from_normal`).
#[inline]
pub fn ladder_support_cell(x: i32, y: i32, z: i32, variant: u8) -> (i32, i32, i32) {
    match variant & 3 {
        0 => (x + 1, y, z),
        1 => (x - 1, y, z),
        2 => (x, y, z + 1),
        _ => (x, y, z - 1),
    }
}

/// Orientación de una escalera colocada MIRANDO AL JUGADOR (wiki
/// Stairs Behavior: "Stairs are placed facing the player so they may
/// be immediately climbed"): la orientación es la dirección horizontal
/// DOMINANTE de (jugador − celda objetivo). `dx`/`dz` = componentes de
/// esa diferencia. Empate exacto → eje X (determinista; la situación
/// es teóricamente posible con el jugador en una arista). Devuelve
/// 0=+X, 1=−X, 2=+Z, 3=−Z (convención del repetidor).
#[inline]
pub fn stair_dir_from_offsets(dx: f32, dz: f32) -> u8 {
    if dx.abs() >= dz.abs() {
        if dx >= 0.0 {
            0
        } else {
            1
        }
    } else if dz >= 0.0 {
        2
    } else {
        3
    }
}

/// Mitad de una losa simple según la cara clicada (normal = cara de
/// apoyo: +1 = cara SUPERIOR del bloque clicado → la losa se apoya en
/// él → mitad INFERIOR de la celda objetivo; −1 = cara INFERIOR → la
/// losa cuelga → mitad SUPERIOR; lateral → mitad INFERIOR). La wiki
/// 2011 no documenta la regla — relleno documentado (ROADMAP 16E §6).
#[inline]
pub fn slab_half_from_normal(normal_y: i32) -> u8 {
    if normal_y < 0 {
        1
    } else {
        0
    }
}

/// ¿Es un raíl propulsado?
#[inline]
pub fn is_powered_rail(id: u8) -> bool {
    id == POWERED_RAIL
}

/// ¿Es un raíl de detector?
#[inline]
pub fn is_detector_rail(id: u8) -> bool {
    id == DETECTOR_RAIL
}

/// Definición estática de un bloque.
pub struct BlockDef {
    /// Nombre original de Minecraft (se muestra en el HUD).
    pub name: &'static str,
    /// Colisiona con el jugador.
    pub solid: bool,
    /// Opaco: oculta las caras de los bloques vecinos (para el culling de malla).
    pub opaque: bool,
    /// Tile del atlas para cada tipo de cara: [top, side, bottom].
    pub tiles: [usize; 3],
    /// Bloque seleccionable en la hotbar (true) o no (false).
    pub placeable: bool,
    /// Dureza (wiki Breaking / Blocks by hardness): determina el tiempo de
    /// minado. <= 0 = se rompe al instante; Bedrock usa -1 (no rompible).
    pub hardness: f32,
    /// Categoría de herramienta que lo mina más rápido (Fase 6).
    pub tool: Option<ToolCategory>,
}

/// Definición repetida del cable de redstone (los 16 niveles comparten
/// propiedades; el tile se elige en `face_tile` según el nivel).
macro_rules! wire_def {
    () => {
        BlockDef {
            name: "Redstone Wire",
            solid: false,
            opaque: false,
            tiles: [tile::WIRE_OFF, tile::WIRE_OFF, tile::WIRE_OFF],
            placeable: true,
            hardness: 0.0,
            tool: None,
        }
    };
}

/// Definición repetida del repetidor (las 32 combinaciones dirección ×
/// retardo × estado comparten propiedades; el tile activo/se apaga se
/// elige en `face_tile`).
macro_rules! repeater_def {
    () => {
        BlockDef {
            name: "Redstone Repeater",
            solid: false,
            opaque: false,
            tiles: [tile::REPEATER_OFF, tile::REPEATER_OFF, tile::REPEATER_OFF],
            placeable: true,
            hardness: 0.5,
            tool: None,
        }
    };
}

/// Tabla de bloques indexada por ID. Los tiles se referencian con `tile::`
/// para no confundirlos con los IDs de bloque (mismos nombres, distinto tipo).
pub const BLOCKS: [BlockDef; BLOCK_COUNT] = [
    // AIR
    BlockDef {
        name: "Air",
        solid: false,
        opaque: false,
        tiles: [tile::DIRT, tile::DIRT, tile::DIRT],
        placeable: false,
        hardness: 0.0,
        tool: None,
    },

    // STONE
    BlockDef {
        name: "Stone",
        solid: true,
        opaque: true,
        tiles: [tile::STONE, tile::STONE, tile::STONE],
        placeable: true,
        hardness: 1.5,
        tool: Some(ToolCategory::Pickaxe),
    },

    // GRASS_BLOCK
    BlockDef {
        name: "Grass Block",
        solid: true,
        opaque: true,
        tiles: [tile::GRASS_TOP, tile::GRASS_SIDE, tile::DIRT],
        placeable: true,
        hardness: 0.6,
        tool: Some(ToolCategory::Shovel),
    },

    // DIRT
    BlockDef {
        name: "Dirt",
        solid: true,
        opaque: true,
        tiles: [tile::DIRT, tile::DIRT, tile::DIRT],
        placeable: true,
        hardness: 0.5,
        tool: Some(ToolCategory::Shovel),
    },

    // COBBLESTONE
    BlockDef {
        name: "Cobblestone",
        solid: true,
        opaque: true,
        tiles: [tile::COBBLESTONE, tile::COBBLESTONE, tile::COBBLESTONE],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Pickaxe),
    },

    // OAK_PLANKS
    BlockDef {
        name: "Oak Planks",
        solid: true,
        opaque: true,
        tiles: [tile::OAK_PLANKS, tile::OAK_PLANKS, tile::OAK_PLANKS],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Axe),
    },

    // OAK_LOG
    BlockDef {
        name: "Oak Log",
        solid: true,
        opaque: true,
        tiles: [tile::OAK_LOG_TOP, tile::OAK_LOG_SIDE, tile::OAK_LOG_TOP],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Axe),
    },

    // OAK_LEAVES
    BlockDef {
        name: "Oak Leaves",
        solid: true,
        opaque: true,
        tiles: [tile::OAK_LEAVES, tile::OAK_LEAVES, tile::OAK_LEAVES],
        placeable: true,
        hardness: 0.2,
        tool: None,
    },

    // SAND
    BlockDef {
        name: "Sand",
        solid: true,
        opaque: true,
        tiles: [tile::SAND, tile::SAND, tile::SAND],
        placeable: true,
        hardness: 0.5,
        tool: Some(ToolCategory::Shovel),
    },

    // GRAVEL
    BlockDef {
        name: "Gravel",
        solid: true,
        opaque: true,
        tiles: [tile::GRAVEL, tile::GRAVEL, tile::GRAVEL],
        placeable: true,
        hardness: 0.6,
        tool: Some(ToolCategory::Shovel),
    },

    // GLASS (transparente)
    BlockDef {
        name: "Glass",
        solid: true,
        opaque: false,
        tiles: [tile::GLASS, tile::GLASS, tile::GLASS],
        placeable: true,
        hardness: 0.3,
        tool: None,
    },

    // BEDROCK
    BlockDef {
        name: "Bedrock",
        solid: true,
        opaque: true,
        tiles: [tile::BEDROCK, tile::BEDROCK, tile::BEDROCK],
        placeable: false, // no se puede colocar (ni romper)
        hardness: -1.0,
        tool: None,
    },

    // COAL_ORE
    BlockDef {
        name: "Coal Ore",
        solid: true,
        opaque: true,
        tiles: [tile::COAL_ORE, tile::COAL_ORE, tile::COAL_ORE],
        placeable: true,
        hardness: 3.0,
        tool: Some(ToolCategory::Pickaxe),
    },

    // IRON_ORE
    BlockDef {
        name: "Iron Ore",
        solid: true,
        opaque: true,
        tiles: [tile::IRON_ORE, tile::IRON_ORE, tile::IRON_ORE],
        placeable: true,
        hardness: 3.0,
        tool: Some(ToolCategory::Pickaxe),
    },

    // DIAMOND_ORE
    BlockDef {
        name: "Diamond Ore",
        solid: true,
        opaque: true,
        tiles: [tile::DIAMOND_ORE, tile::DIAMOND_ORE, tile::DIAMOND_ORE],
        placeable: true,
        hardness: 3.0,
        tool: Some(ToolCategory::Pickaxe),
    },

    // CRAFTING_TABLE (Fase 5): mesa de trabajo; cara superior con la rejilla
    // de fabricación, lados con herramientas, base de tablones.
    BlockDef {
        name: "Crafting Table",
        solid: true,
        opaque: true,
        tiles: [tile::CRAFTING_TABLE_TOP, tile::CRAFTING_TABLE_SIDE, tile::OAK_PLANKS],
        placeable: true,
        hardness: 2.5,
        tool: Some(ToolCategory::Axe),
    },

    // TORCH (Fase 5): antorcha. No sólida (el jugador atraviesa); desde el
    // 17-dic-2026 se mallaa como palo fino con llama (meshing::torch_geometry),
    // no como bloque completo.
    // Fase 8 (wiki Torch): emite luz nivel 14 y necesita soporte para
    // colocarse (wiki: sobre caras superiores/laterales de bloques sólidos,
    // nunca colgando del techo).
    BlockDef {
        name: "Torch",
        solid: false,
        opaque: false,
        tiles: [tile::TORCH, tile::TORCH, tile::TORCH],
        placeable: true,
        hardness: 0.0,
        tool: None,
    },

    // CHEST (Fase 5): cofre como bloque colocable; su interfaz de
    // almacenamiento (27 ranuras persistentes por posición, Fase 12C;
    // wiki Chest) vive en el registro de cofres del mundo. Sin
    // orientación: la cara con cerradura se usa en los cuatro lados.
    BlockDef {
        name: "Chest",
        solid: true,
        opaque: true,
        tiles: [tile::CHEST_TOP, tile::CHEST_FRONT, tile::CHEST_TOP],
        placeable: true,
        hardness: 2.5,
        tool: Some(ToolCategory::Axe),
    },

    // FURNACE (Fase 5): horno como bloque colocable; su interfaz de
    // fundición llega en la Fase 7.
    BlockDef {
        name: "Furnace",
        solid: true,
        opaque: true,
        tiles: [tile::FURNACE_TOP, tile::FURNACE_FRONT, tile::FURNACE_TOP],
        placeable: true,
        hardness: 3.5,
        tool: Some(ToolCategory::Pickaxe),
    },

    // BED (Fase 8; wiki Bed): no sólido (el jugador la atraviesa), se rompe
    // en un instante razonable (dureza 0.2, ninguna herramienta la acelera)
    // y suelta el bloque que es. Clic derecho para dormir (wiki Bed).
    BlockDef {
        name: "Bed",
        solid: false,
        opaque: false,
        tiles: [tile::BED, tile::BED, tile::BED],
        placeable: true,
        hardness: 0.2,
        tool: None,
    },

    // WOOL (Fase 10; wiki Sheep/Wool): bloque blando de lana blanca; se
    // rompe en un instante (dureza 0.8, ninguna herramienta la acelera) y
    // suelta el bloque que es.
    BlockDef {
        name: "Wool",
        solid: true,
        opaque: true,
        tiles: [tile::WOOL, tile::WOOL, tile::WOOL],
        placeable: true,
        hardness: 0.8,
        tool: None,
    },

    // --- Fase 11 (flujos; wiki Water/Lava/Fluid) ---
    // Los fluidos NO colisionan (el jugador nada), NO son rompibles (solo
    // se recogen con Cubos) ni colocables directamente (wiki Water 2011:
    // "water can only be placed by the player when using a bucket"). El
    // nivel de flujo va en el ID (ver `is_water`/`water_id`); los tiles
    // se eligen por nivel en `face_tile`. La lava es OPACA (wiki Lava:
    // "you cannot see through lava from outside") y emite luz 15; el
    // agua es transparente y atenúa la luz (wiki Water: "-2 to light",
    // aplicado en `light.rs`).
    // AGUA niveles 0..=7 (21..=28).
    BlockDef {
        name: "Water",
        solid: false,
        opaque: false,
        tiles: [tile::WATER_FLOW, tile::WATER_FLOW, tile::WATER_FLOW],
        placeable: false,
        hardness: -1.0,
        tool: None,
    },
    BlockDef {
        name: "Water",
        solid: false,
        opaque: false,
        tiles: [tile::WATER_FLOW, tile::WATER_FLOW, tile::WATER_FLOW],
        placeable: false,
        hardness: -1.0,
        tool: None,
    },
    BlockDef {
        name: "Water",
        solid: false,
        opaque: false,
        tiles: [tile::WATER_FLOW, tile::WATER_FLOW, tile::WATER_FLOW],
        placeable: false,
        hardness: -1.0,
        tool: None,
    },
    BlockDef {
        name: "Water",
        solid: false,
        opaque: false,
        tiles: [tile::WATER_FLOW, tile::WATER_FLOW, tile::WATER_FLOW],
        placeable: false,
        hardness: -1.0,
        tool: None,
    },
    BlockDef {
        name: "Water",
        solid: false,
        opaque: false,
        tiles: [tile::WATER_FLOW, tile::WATER_FLOW, tile::WATER_FLOW],
        placeable: false,
        hardness: -1.0,
        tool: None,
    },
    BlockDef {
        name: "Water",
        solid: false,
        opaque: false,
        tiles: [tile::WATER_FLOW, tile::WATER_FLOW, tile::WATER_FLOW],
        placeable: false,
        hardness: -1.0,
        tool: None,
    },
    BlockDef {
        name: "Water",
        solid: false,
        opaque: false,
        tiles: [tile::WATER_FLOW, tile::WATER_FLOW, tile::WATER_FLOW],
        placeable: false,
        hardness: -1.0,
        tool: None,
    },
    BlockDef {
        name: "Water",
        solid: false,
        opaque: false,
        tiles: [tile::WATER_FLOW, tile::WATER_FLOW, tile::WATER_FLOW],
        placeable: false,
        hardness: -1.0,
        tool: None,
    },
    // LAVA niveles 0..=3 (29..=32).
    BlockDef {
        name: "Lava",
        solid: false,
        opaque: true,
        tiles: [tile::LAVA_FLOW, tile::LAVA_FLOW, tile::LAVA_FLOW],
        placeable: false,
        hardness: -1.0,
        tool: None,
    },
    BlockDef {
        name: "Lava",
        solid: false,
        opaque: true,
        tiles: [tile::LAVA_FLOW, tile::LAVA_FLOW, tile::LAVA_FLOW],
        placeable: false,
        hardness: -1.0,
        tool: None,
    },
    BlockDef {
        name: "Lava",
        solid: false,
        opaque: true,
        tiles: [tile::LAVA_FLOW, tile::LAVA_FLOW, tile::LAVA_FLOW],
        placeable: false,
        hardness: -1.0,
        tool: None,
    },
    BlockDef {
        name: "Lava",
        solid: false,
        opaque: true,
        tiles: [tile::LAVA_FLOW, tile::LAVA_FLOW, tile::LAVA_FLOW],
        placeable: false,
        hardness: -1.0,
        tool: None,
    },

    // OBSIDIAN (Fase 11; wiki Obsidian): bloque violeta-negro casi
    // invulnerable; solo lo cosecha un pico de DIAMANTE ("can be broken
    // with a non-diamond pickaxe, but ... will not yield a collectible
    // block") y las explosiones la respetan (wiki: blast resistance 6000;
    // en `mobs::explode_at` la resistencia = dureza × 2, así que la
    // dureza 15 de la wiki ya la vuelve inmune a creepers). Los tiempos de
    // minado concretos (diamante 10 s, otro pico 50 s, a mano 4 min 10 s)
    // se aplican en `tools::break_seconds`.
    BlockDef {
        name: "Obsidian",
        solid: true,
        opaque: true,
        tiles: [tile::OBSIDIAN, tile::OBSIDIAN, tile::OBSIDIAN],
        placeable: true,
        hardness: 15.0,
        tool: Some(ToolCategory::Pickaxe),
    },

    // --- Fase 12 (redstone y mecanismos; wiki Redstone Ore/Wire/Torch,
    // Lever, Button, Pressure Plates, Wooden Door, Redstone Repeater) ---
    // Los componentes decorativos NO sólidos se dibujan con geometría
    // especial (cable plano, placa fina, botón/palanca pequeños) o como cubo
    // completo con su tile (antorcha, repetidor, puerta cerrada — mismo
    // criterio que la antorcha de carbón de la Fase 5). El estado viaja en
    // el ID (ver helpers de arriba); los tiles se eligen en `face_tile`.

    // REDSTONE_ORE (34): mineral con vetas rojas (wiki Redstone Ore).
    BlockDef {
        name: "Redstone Ore",
        solid: true,
        opaque: true,
        tiles: [tile::REDSTONE_ORE, tile::REDSTONE_ORE, tile::REDSTONE_ORE],
        placeable: true,
        hardness: 3.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    // GLOWING_REDSTONE_ORE (35): transitorio (brilla 3 s al pisarlo/clicarlo).
    BlockDef {
        name: "Redstone Ore",
        solid: true,
        opaque: true,
        tiles: [
            tile::GLOWING_REDSTONE_ORE,
            tile::GLOWING_REDSTONE_ORE,
            tile::GLOWING_REDSTONE_ORE,
        ],
        placeable: false,
        hardness: 3.0,
        tool: Some(ToolCategory::Pickaxe),
    },

    // REDSTONE_WIRE 36..=51 (nivel de alimentación en el ID). El tile se
    // elige en `face_tile` (oscuro sin alimentación, rojo vivo con).
    wire_def!(),
    wire_def!(),
    wire_def!(),
    wire_def!(),
    wire_def!(),
    wire_def!(),
    wire_def!(),
    wire_def!(),
    wire_def!(),
    wire_def!(),
    wire_def!(),
    wire_def!(),
    wire_def!(),
    wire_def!(),
    wire_def!(),
    wire_def!(),

    // REDSTONE_TORCH apagada (52) / encendida (53).
    BlockDef {
        name: "Redstone Torch",
        solid: false,
        opaque: false,
        tiles: [tile::RS_TORCH_OFF, tile::RS_TORCH_OFF, tile::RS_TORCH_OFF],
        placeable: true,
        hardness: 0.0,
        tool: None,
    },
    BlockDef {
        name: "Redstone Torch",
        solid: false,
        opaque: false,
        tiles: [tile::RS_TORCH_ON, tile::RS_TORCH_ON, tile::RS_TORCH_ON],
        placeable: true,
        hardness: 0.0,
        tool: None,
    },

    // LEVER apagada (54) / encendida (55): interruptor estable (wiki Lever).
    BlockDef {
        name: "Lever",
        solid: false,
        opaque: false,
        tiles: [tile::LEVER_OFF, tile::LEVER_OFF, tile::LEVER_OFF],
        placeable: true,
        hardness: 0.5,
        tool: None,
    },
    BlockDef {
        name: "Lever",
        solid: false,
        opaque: false,
        tiles: [tile::LEVER_ON, tile::LEVER_ON, tile::LEVER_ON],
        placeable: true,
        hardness: 0.5,
        tool: None,
    },

    // STONE_BUTTON suelto (56) / presionado (57): pulso de 18 ticks
    // (wiki Button: "0.9 seconds").
    BlockDef {
        name: "Stone Button",
        solid: false,
        opaque: false,
        tiles: [tile::BUTTON, tile::BUTTON, tile::BUTTON],
        placeable: true,
        hardness: 0.5,
        tool: None,
    },
    BlockDef {
        name: "Stone Button",
        solid: false,
        opaque: false,
        tiles: [tile::BUTTON, tile::BUTTON, tile::BUTTON],
        placeable: true,
        hardness: 0.5,
        tool: None,
    },

    // Placas de presión (wiki Pressure Plates). La de madera la activan
    // ítems además de jugadores/mobs; la de piedra solo jugadores/mobs.
    BlockDef {
        name: "Pressure Plate",
        solid: false,
        opaque: false,
        tiles: [tile::PLATE_WOOD, tile::PLATE_WOOD, tile::PLATE_WOOD],
        placeable: true,
        hardness: 0.5,
        tool: None,
    },
    BlockDef {
        name: "Stone Pressure Plate",
        solid: false,
        opaque: false,
        tiles: [tile::PLATE_STONE, tile::PLATE_STONE, tile::PLATE_STONE],
        placeable: true,
        hardness: 0.5,
        tool: None,
    },

    // Puerta de madera CERRADA (60 abajo / 61 arriba): las dos celdas son
    // sólidas y opacas (bloquean paso y agua — wiki Wooden Door: "Water
    // will not pass through either").
    BlockDef {
        name: "Wooden Door",
        solid: true,
        opaque: false,
        tiles: [tile::DOOR_BOTTOM, tile::DOOR_BOTTOM, tile::DOOR_BOTTOM],
        placeable: true,
        hardness: 3.0,
        tool: Some(ToolCategory::Axe),
    },
    BlockDef {
        name: "Wooden Door",
        solid: true,
        opaque: false,
        tiles: [tile::DOOR_TOP, tile::DOOR_TOP, tile::DOOR_TOP],
        placeable: true,
        hardness: 3.0,
        tool: Some(ToolCategory::Axe),
    },
    // Puerta de madera ABIERTA (62 abajo / 63 arriba): atraviesable, no
    // opaca; se dibuja como panel fino girado 90° (meshing::door_geometry).
    BlockDef {
        name: "Wooden Door",
        solid: false,
        opaque: false,
        tiles: [tile::DOOR_BOTTOM, tile::DOOR_BOTTOM, tile::DOOR_BOTTOM],
        placeable: true,
        hardness: 3.0,
        tool: Some(ToolCategory::Axe),
    },
    BlockDef {
        name: "Wooden Door",
        solid: false,
        opaque: false,
        tiles: [tile::DOOR_TOP, tile::DOOR_TOP, tile::DOOR_TOP],
        placeable: true,
        hardness: 3.0,
        tool: Some(ToolCategory::Axe),
    },

    // REDSTONE_REPEATER 64..=95: dirección × retardo × activo en el ID.
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),
    repeater_def!(),

    // ---- Fase 12B: raíles y vagonetas ----

    // GOLD_ORE (wiki Gold Ore): como el mineral de hierro (pico, 3.0).
    BlockDef {
        name: "Gold Ore",
        solid: true,
        opaque: true,
        tiles: [tile::GOLD_ORE, tile::GOLD_ORE, tile::GOLD_ORE],
        placeable: true,
        hardness: 3.0,
        tool: Some(ToolCategory::Pickaxe),
    },

    // RAIL / POWERED_RAIL / DETECTOR_RAIL (wiki Rail/Powered Rail/
    // Detector Rail): bloques NO sólidos e instantáneos (como el cable
    // y la antorcha). El tile solo se usa en el drop/hotbar; el raíl
    // colocado se mallsea con geometría procedural (meshing.rs).
    BlockDef {
        name: "Rail",
        solid: false,
        opaque: false,
        tiles: [tile::RAIL, tile::RAIL, tile::RAIL],
        placeable: true,
        hardness: 0.0,
        tool: None,
    },
    BlockDef {
        name: "Powered Rail",
        solid: false,
        opaque: false,
        tiles: [tile::POWERED_RAIL, tile::POWERED_RAIL, tile::POWERED_RAIL],
        placeable: true,
        hardness: 0.0,
        tool: None,
    },
    BlockDef {
        name: "Detector Rail",
        solid: false,
        opaque: false,
        tiles: [tile::DETECTOR_RAIL, tile::DETECTOR_RAIL, tile::DETECTOR_RAIL],
        placeable: true,
        hardness: 0.0,
        tool: None,
    },

    // FIRE (Fase 13A; wiki Fire): no sólido, transparente, luz 15, se
    // apaga al golpearlo (dureza 0 = rotura instantánea) y NO es
    // colocable desde el inventario (wiki Fire: invimage "None"; en
    // creativo solo se obtiene con comandos). Los tiles se usan solo en
    // el drop… que no existe: el fuego no suelta ítems.
    BlockDef {
        name: "Fire",
        solid: false,
        opaque: false,
        tiles: [tile::FIRE, tile::FIRE, tile::FIRE],
        placeable: false,
        hardness: 0.0,
        tool: None,
    },

    // NETHER_PORTAL (Fase 13B; wiki Nether Portal / Technical blocks):
    // "The purple, indestructable, transparent, vortex animated block
    // that fills in the Nether Portal". NO sólido (el jugador y los mobs
    // atraviesan las celdas), OPAQUE para el mallado: wiki Trivia —
    // "Portal blocks are invisible if they are looked at from behind
    // another portal block, mimicking glass" (las caras portal-portal se
    // cullan). IRROMPIBLE como bedrock (hardness -1; wiki: "Like
    // Bedrock, portal blocks cannot be broken (although they can
    // disappear)" — el golpe apaga el portal entero, ver main.rs). NO
    // colocable ("they cannot be placed with modding"). Luz 11 (wiki:
    // "The purple portal blocks emit light of level 11, which is less
    // powerful than a Torch, but more than glowing Redstone Ore").
    BlockDef {
        name: "Nether Portal",
        solid: false,
        opaque: true,
        tiles: [tile::NETHER_PORTAL, tile::NETHER_PORTAL, tile::NETHER_PORTAL],
        placeable: false,
        hardness: -1.0,
        tool: None,
    },

    // NETHERRACK (Fase 13C; wiki Netherrack): "rather fragile and can be
    // mined with one hit, even using a stone pickaxe" — dureza baja
    // (0.4). tool=wooden pickaxe: SOLO el pico cosecha ("using your hand
    // or a tool other than a pick will drop no material"). NO es
    // inflamable y NO es combustible ("Netherrack cannot be used as
    // fuel in a Powered Minecart or Furnace"); su fuego ETERNO es 13D.
    BlockDef {
        name: "Netherrack",
        solid: true,
        opaque: true,
        tiles: [tile::NETHERRACK, tile::NETHERRACK, tile::NETHERRACK],
        placeable: true,
        hardness: 0.4,
        tool: Some(ToolCategory::Pickaxe),
    },

    // SOUL_SAND (Fase 13C; wiki Soul Sand): "brown-grey dirt-type block"
    // que "slows the movement of any player or mob". La wiki 2011 dice
    // tool=sword ("Swords can harvest it slightly faster, but this costs
    // two uses") — este clon no tiene categoría de espada en el minado
    // (ToolCategory solo Pickaxe/Axe/Shovel) y la arena se cosecha a
    // mano como la tierra (simplificación documentada). Frenar el
    // movimiento: player.rs / mobs.rs.
    BlockDef {
        name: "Soul Sand",
        solid: true,
        opaque: true,
        tiles: [tile::SOUL_SAND, tile::SOUL_SAND, tile::SOUL_SAND],
        placeable: true,
        hardness: 0.5,
        tool: None,
    },

    // GLOWSTONE (Fase 13C; wiki Glowstone): "golden block that glows
    // indefinitely ... luminance of 15" (más que la antorcha, 14).
    // tool=wooden pickaxe (stone-type desde beta 1.6.6). Suelta Polvo de
    // Glowstone 2–4 (wiki beta 1.6.6: "the amount of Glowstone Dust
    // dropped ... changed from 1 to a range of 2 to 4"); NO se ve
    // afectada por el agua ("isn't destroyed by water and continues to
    // emit light even when submerged").
    BlockDef {
        name: "Glowstone",
        solid: true,
        opaque: true,
        tiles: [tile::GLOWSTONE, tile::GLOWSTONE, tile::GLOWSTONE],
        placeable: true,
        hardness: 0.3,
        tool: Some(ToolCategory::Pickaxe),
    },

    // NETHER_BRICK (Fase 13D; wiki Nether Fortress): material de las
    // fortalezas ("complexes made mainly of Nether Bricks"). Las
    // fireballs de Ghast NO lo destruyen (wiki Nether Fortress: "made
    // out of materials that Ghast fireballs can't destroy" — la
    // inmunidad se aplica en la explosión de fireball de mobs.rs).
    // Dureza/tool: la wiki 2011 de Nether Brick no está congelable
    // (sin revisiones previas a 2011-11-20); se usa la dureza típica
    // de los bloques de fábrica (2.0, pico) — aproximación documentada.
    BlockDef {
        name: "Nether Brick",
        solid: true,
        opaque: true,
        tiles: [tile::NETHER_BRICK, tile::NETHER_BRICK, tile::NETHER_BRICK],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Pickaxe),
    },

    // NETHER_BRICK_FENCE (Fase 13D; wiki Nether Fortress): "The
    // interior of the structures have 1x3 windows with Nether Brick
    // Fences as the windowpanes. The fences also form gate-like
    // structures at the entrances". Simplificación: NO colisiona (el
    // jugador y los mobs la atraviesan) — documentada en la constante.
    BlockDef {
        name: "Nether Brick Fence",
        solid: false,
        opaque: false,
        tiles: [tile::NETHER_BRICK_FENCE, tile::NETHER_BRICK_FENCE, tile::NETHER_BRICK_FENCE],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Pickaxe),
    },

    // NETHER_WART (Fase 13D; wiki Nether Wart): planta no sólida que
    // se siembra sobre Soul Sand ("can be found within Nether
    // fortresses on Soul Sand ... planted onto Soul Sand by
    // right-clicking ... where it will grow"). Crece SOLO en el Nether
    // y sus etapas viven en `World.warts` (registro paralelo al de
    // `fires`; no se persiste — al recargar el mundo vuelve a etapa 0,
    // mismo trato que la vida del fuego). Dureza 0 = rotura instantánea
    // (como las plantas).
    BlockDef {
        name: "Nether Wart",
        solid: false,
        opaque: false,
        tiles: [tile::NETHER_WART, tile::NETHER_WART, tile::NETHER_WART],
        placeable: true,
        hardness: 0.0,
        tool: None,
    },

    // MONSTER_SPAWNER (Fase 13D; wiki Monster Spawner): "transparent
    // dark grey lattice structure" con llamas dentro que NO emiten
    // luz. Dureza 7.5 (wiki Monster Spawner). NO colocable desde el
    // inventario (solo generación en fortalezas) y no suelta nada al
    // romperse ("Spawners do not drop resources when destroyed"). El
    // temporizador de spawn vive en `World.spawners`.
    BlockDef {
        name: "Monster Spawner",
        solid: true,
        opaque: false,
        tiles: [tile::MONSTER_SPAWNER, tile::MONSTER_SPAWNER, tile::MONSTER_SPAWNER],
        placeable: false,
        hardness: 7.5,
        tool: None,
    },

    // STONE_BRICK (Fase 14A; wiki Stone Bricks, data 98): material de
    // los strongholds ("made mostly of Stone Brick"). Receta wiki: 4
    // piedra en 2×2 (SIN mesa de trabajo) → 4. Dureza: la wiki 2011 dice
    // "N/A" — se usa 2.0 (aproximación documentada, como la del Nether
    // Brick). Solo pico.
    BlockDef {
        name: "Stone Brick",
        solid: true,
        opaque: true,
        tiles: [tile::STONE_BRICK, tile::STONE_BRICK, tile::STONE_BRICK],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Pickaxe),
    },

    // END_STONE (Fase 14A; wiki End Stone, data 121): "white block with
    // a mottled texture" que forma la isla del End. Solo pico; desde
    // 1.9pre5 suelta sí misma (antes suelta Cobblestone "like normal
    // Stone" — corregido). Dureza 3.0 (aproximación documentada; la
    // wiki 2011 no la lista). "This block, along with Obsidian, cannot
    // be destroyed by Enderdragons" (14C).
    BlockDef {
        name: "End Stone",
        solid: true,
        opaque: true,
        tiles: [tile::END_STONE, tile::END_STONE, tile::END_STONE],
        placeable: true,
        hardness: 3.0,
        tool: Some(ToolCategory::Pickaxe),
    },

    // END_PORTAL_FRAME (Fase 14A; wiki Technical blocks § End Portal
    // Frame, data 120): "resembles an End Stone with a decorative
    // bluish-green top, with sides decorated in hollow rounded
    // rectangles"; la base comparte la textura de End Stone. LUZ 15
    // ("light=Yes (15)"). IRROMPIBLE fuera de creativo ("like Bedrock,
    // the frame blocks are only destructible in Creative Mode"):
    // dureza -1. NO colocable (solo generación en strongholds).
    BlockDef {
        name: "End Portal Frame",
        solid: true,
        opaque: true,
        tiles: [
            tile::END_PORTAL_FRAME_TOP,
            tile::END_PORTAL_FRAME_SIDE,
            tile::END_STONE,
        ],
        placeable: false,
        hardness: -1.0,
        tool: None,
    },

    // END_PORTAL (Fase 14A; wiki Technical blocks § End Portal, data
    // 119): "looks like a white-on-black two-dimensional star map, and
    // emits light" (luz 15). NO sólido (el jugador lo atraviesa y cae
    // al End). OPAQUE para el mallado: igual que el portal del Nether
    // (wiki Trivia: las caras portal-portal se cullan, "mimicking
    // glass"). IRROMPIBLE (hardness -1). NO colocable.
    BlockDef {
        name: "End Portal",
        solid: false,
        opaque: true,
        tiles: [tile::END_PORTAL, tile::END_PORTAL, tile::END_PORTAL],
        placeable: false,
        hardness: -1.0,
        tool: None,
    },

    // END_PORTAL_FRAME_EYE (Fase 14A): el mismo marco CON un Eye of
    // Ender insertado ("some of the blocks have an Eye of Ender
    // inserted into it"). El estado viaja en el ID (como las puertas /
    // palancas) para que la persistencia sea gratis. Mismo nombre que
    // el marco sin ojo (el HUD no distingue data values como en 1.0).
    BlockDef {
        name: "End Portal Frame",
        solid: true,
        opaque: true,
        tiles: [
            tile::END_PORTAL_FRAME_EYE_TOP,
            tile::END_PORTAL_FRAME_SIDE,
            tile::END_STONE,
        ],
        placeable: false,
        hardness: -1.0,
        tool: None,
    },

    // DRAGON_EGG (Fase 14C; wiki Dragon Egg): "a block that spawns on
    // top of the Bedrock portal created by the defeat of the
    // Enderdragon". Sólido y opaco (caja completa — el clon no modela
    // la forma de huevo curva; simplificación documentada), COLOCABLE
    // (stack 64), "light=Yes, 1" (infobox) → emite 1. Dureza 3.0 con
    // pico (aproximación documentada — el infobox dice "Diamond
    // Pickaxe"; la vía de obtención de 1.0 es minarlo). El teleport al
    // clic derecho y la gravedad (asiento instantáneo) viven en
    // main.rs/world.rs — aquí solo vive la definición estática.
    BlockDef {
        name: "Dragon Egg",
        solid: true,
        opaque: true,
        tiles: [tile::DRAGON_EGG, tile::DRAGON_EGG, tile::DRAGON_EGG],
        placeable: true,
        hardness: 3.0,
        tool: Some(ToolCategory::Pickaxe),
    },

    // --- Fase 15A (ROADMAP 15A §2) ---

    // SUGAR_CANE (wiki Sugar Cane): "type=Non-Solid Block",
    // "transparent=Yes", tool N/A (se cosecha a mano), hardness 0.
    // El clon lo renderiza como cubo completo (no modela la planta
    // fina — simplificación documentada, mismo criterio que antorchas).
    // NO bloquea el flujo de fluidos (simplificación documentada — la
    // wiki dice que los bloquea).
    BlockDef {
        name: "Sugar Cane",
        solid: false,
        opaque: false,
        tiles: [tile::SUGAR_CANE, tile::SUGAR_CANE, tile::SUGAR_CANE],
        placeable: true,
        hardness: 0.0,
        tool: None,
    },

    // BOOKSHELF (wiki Bookshelf): sólido, "tool=Axe", "stackable Yes
    // (64)". Dureza 1.5 (decisión documentada — la wiki 2011 no la
    // da). Dos texturas: tablones arriba/abajo + lado con libros
    // (wiki: "one borrowed from the plank block … and one edited
    // version of the plank texture put on all four sides"). Suelta 3
    // LIBROS al romperse (fix de B1.9pre4: "bookshelves drop 3 books
    // when destroyed"). Combustible de horno: 15 s (wiki: "burn time
    // being only fifteen seconds" = 300 ticks, furnace.rs).
    BlockDef {
        name: "Bookshelf",
        solid: true,
        opaque: true,
        tiles: [tile::OAK_PLANKS, tile::BOOKSHELF_SIDE, tile::OAK_PLANKS],
        placeable: true,
        hardness: 1.5,
        tool: Some(ToolCategory::Axe),
    },

    // ENCHANTMENT_TABLE (wiki Enchanting): la página 2011 no existía;
    // dureza 5.0 y sin requisito de herramienta (decisiones
    // documentadas en ROADMAP 15A). Sólida y opaca; un solo tile para
    // las 6 caras (simplificación). La GUI vive en main.rs/enchant_ui.
    BlockDef {
        name: "Enchantment Table",
        solid: true,
        opaque: true,
        tiles: [
            tile::ENCHANTMENT_TABLE,
            tile::ENCHANTMENT_TABLE,
            tile::ENCHANTMENT_TABLE,
        ],
        placeable: true,
        hardness: 5.0,
        tool: None,
    },

    // LAPIS_ORE (wiki Lapis Lazuli Ore): "tool=stone pickaxe" — el
    // clon exige cualquier pico (aproximación ya establecida para el
    // resto de minerales, documentada). Drops 4-8 en items.rs.
    BlockDef {
        name: "Lapis Lazuli Ore",
        solid: true,
        opaque: true,
        tiles: [tile::LAPIS_ORE, tile::LAPIS_ORE, tile::LAPIS_ORE],
        placeable: true,
        hardness: 3.0,
        tool: Some(ToolCategory::Pickaxe),
    },

    // LAPIS_BLOCK (wiki Lapis Lazuli: "can be formed by filling a
    // crafting grid with 9 dye pieces"): decorativo; sin requisito de
    // herramienta (decisión documentada — no verificable en la wiki
    // 2011).
    BlockDef {
        name: "Lapis Lazuli Block",
        solid: true,
        opaque: true,
        tiles: [tile::LAPIS_BLOCK, tile::LAPIS_BLOCK, tile::LAPIS_BLOCK],
        placeable: true,
        hardness: 2.0,
        tool: None,
    },

    // BREWING_STAND (wiki Brewing Stand 2011): "type=Solid Block,
    // transparent=Yes, tool=Wooden Pickaxe". Sólida (la caja de
    // colisión vanilla es un cubo completo) pero NO opaca (la luz pasa
    // y las caras vecinas se dibujan). Dureza 0.5 y tool Pickaxe
    // (aproximación del clon: cualquier pico). Se mallsea como CRUZ X
    // (meshing.rs) con el tile propio: losa base + 3 brazos.
    BlockDef {
        name: "Brewing Stand",
        solid: true,
        opaque: false,
        tiles: [
            tile::BREWING_STAND,
            tile::BREWING_STAND,
            tile::BREWING_STAND,
        ],
        placeable: true,
        hardness: 0.5,
        tool: Some(ToolCategory::Pickaxe),
    },

    // --- Fase 16C: hongos + melón + tallo (wiki Mushroom/Huge_Mushroom/
    // Melon 2011 — ver ROADMAP 16C §1). Las plantas (setas, tallo de
    // melón) se mallsean como CRUZ X (meshing.rs, mismo mecanismo que
    // Fuego/Moco/Mesa de brewing); las copas/stalk son cubos sólidos.
    BlockDef {
        name: "Brown Mushroom",
        solid: false,
        opaque: false,
        tiles: [tile::MUSHROOM_BROWN, tile::MUSHROOM_BROWN, tile::MUSHROOM_BROWN],
        placeable: true,
        hardness: 0.0,
        tool: None,
    },
    BlockDef {
        name: "Red Mushroom",
        solid: false,
        opaque: false,
        tiles: [tile::MUSHROOM_RED, tile::MUSHROOM_RED, tile::MUSHROOM_RED],
        placeable: true,
        hardness: 0.0,
        tool: None,
    },
    BlockDef {
        name: "Melon",
        solid: true,
        opaque: true,
        tiles: [tile::MELON_BLOCK, tile::MELON_BLOCK, tile::MELON_BLOCK],
        placeable: true,
        // wiki Melon_2011: tool=sword (el clon no tiene categoría de
        // espada → None; se rompe de mano, documentado).
        hardness: 1.0,
        tool: None,
    },
    BlockDef {
        name: "Huge Brown Mushroom",
        solid: true,
        opaque: true,
        // Wiki Huge_Mushroom_2011: la textura de la copa depende de la
        // posición (esquinas: 3 lados marrón; centro: solo arriba);
        // BlockDef [top,side,bottom] no lo expresa → arriba/lado =
        // copa, abajo = poros (simplificación documentada).
        tiles: [
            tile::MUSHROOM_CAP_BROWN,
            tile::MUSHROOM_CAP_BROWN,
            tile::MUSHROOM_PORE_BROWN,
        ],
        placeable: true,
        // "may be destroyed by hand" — dureza aproximada documentada
        // (la wiki 2011 no la da).
        hardness: 0.2,
        tool: None,
    },
    BlockDef {
        name: "Huge Red Mushroom",
        solid: true,
        opaque: true,
        tiles: [
            tile::MUSHROOM_CAP_RED,
            tile::MUSHROOM_CAP_RED,
            tile::MUSHROOM_PORE_RED,
        ],
        placeable: true,
        hardness: 0.2,
        tool: None,
    },
    BlockDef {
        name: "Huge Mushroom Stalk",
        solid: true,
        opaque: true,
        // Wiki: "light=2 (stalk only)" — una textura fibrosa en las 6
        // caras (simplificación documentada; la wiki dice poros
        // arriba/abajo del stalk).
        tiles: [tile::MUSHROOM_STALK, tile::MUSHROOM_STALK, tile::MUSHROOM_STALK],
        placeable: true,
        hardness: 0.2,
        tool: None,
    },
    BlockDef {
        name: "Melon Stem",
        solid: false,
        opaque: false,
        tiles: [tile::MELON_STEM, tile::MELON_STEM, tile::MELON_STEM],
        placeable: true,
        hardness: 0.0,
        tool: None,
    },
    // --- Fase 16E (wiki Stairs_2011 / Slab_2011): escaleras y losas.
    // Escaleras: solid + NO opaque (infobox transparent=Yes) +
    // geometría propia en meshing.rs; la orientación viaja en
    // World.variants (§3). Losas simples: ídem con mitad inferior/
    // superior en variants. Losas dobles: CUBO completo (pase
    // genérico), solid+opaque, NO placeable (§6). Hardness 2.0 en
    // simples/escaleras (material), 3.0 en dobles (relleno §7).
    BlockDef {
        name: "Wooden Stairs",
        solid: true,
        opaque: false,
        tiles: [tile::OAK_PLANKS, tile::OAK_PLANKS, tile::OAK_PLANKS],
        placeable: true,
        hardness: 2.0,
        // Wiki Stairs Trivia: "Using an axe on wooden stairs does not
        // harvest any faster than your hands" → sin categoría rápida.
        tool: None,
    },
    BlockDef {
        name: "Cobblestone Stairs",
        solid: true,
        opaque: false,
        tiles: [tile::COBBLESTONE, tile::COBBLESTONE, tile::COBBLESTONE],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "Stone Brick Stairs",
        solid: true,
        opaque: false,
        tiles: [tile::STONE_BRICK, tile::STONE_BRICK, tile::STONE_BRICK],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "Nether Brick Stairs",
        solid: true,
        opaque: false,
        tiles: [tile::NETHER_BRICK, tile::NETHER_BRICK, tile::NETHER_BRICK],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "Stone Slab",
        solid: true,
        opaque: false,
        tiles: [tile::STONE, tile::STONE, tile::STONE],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "Wooden Slab",
        solid: true,
        opaque: false,
        tiles: [tile::OAK_PLANKS, tile::OAK_PLANKS, tile::OAK_PLANKS],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "Cobblestone Slab",
        solid: true,
        opaque: false,
        tiles: [tile::COBBLESTONE, tile::COBBLESTONE, tile::COBBLESTONE],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "Stone Brick Slab",
        solid: true,
        opaque: false,
        tiles: [tile::STONE_BRICK, tile::STONE_BRICK, tile::STONE_BRICK],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "Stone Double Slab",
        solid: true,
        opaque: true,
        tiles: [tile::STONE, tile::STONE, tile::STONE],
        // NO placeable: en Java 1.0 no hay ítem de losa doble (§6).
        placeable: false,
        hardness: 3.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "Wooden Double Slab",
        solid: true,
        opaque: true,
        tiles: [tile::OAK_PLANKS, tile::OAK_PLANKS, tile::OAK_PLANKS],
        placeable: false,
        hardness: 3.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "Cobblestone Double Slab",
        solid: true,
        opaque: true,
        tiles: [tile::COBBLESTONE, tile::COBBLESTONE, tile::COBBLESTONE],
        placeable: false,
        hardness: 3.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "Stone Brick Double Slab",
        solid: true,
        opaque: true,
        tiles: [tile::STONE_BRICK, tile::STONE_BRICK, tile::STONE_BRICK],
        placeable: false,
        hardness: 3.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    // Fase 16F (wiki Snow_2011 rev 202175): la capa de nieve es un
    // "block modifier" (data=78, hardness=0.15, tool=spade,
    // transparent=Yes) que SÓLO forma el clima — no sólida (ROADMAP
    // 16F §3.9), no placeable, sin ítem de bloque.
    BlockDef {
        name: "Snow Layer",
        solid: false,
        opaque: false,
        tiles: [tile::SNOW_LAYER, tile::SNOW_LAYER, tile::SNOW_LAYER],
        placeable: false,
        hardness: 0.15,
        tool: Some(ToolCategory::Shovel),
    },
    // Fase 16F (wiki Snow_Block_2011 rev 188777): cubo completo de
    // nieve (data=80, tool=spade, stackable 64). Hardness 0.5 =
    // relleno documentado (el infobox 2011 no lo lista).
    BlockDef {
        name: "Snow Block",
        solid: true,
        opaque: true,
        tiles: [tile::SNOW_BLOCK, tile::SNOW_BLOCK, tile::SNOW_BLOCK],
        placeable: true,
        hardness: 0.5,
        tool: Some(ToolCategory::Shovel),
    },
    // Fase 17B (wiki Jukebox_2011 rev 205714): bloque sólido/utility.
    // Tapa superior propia + lados estilo Note Block (el clon no tiene
    // Note Block → lado recreado proceduralmente). Hardness 2.5 + Axe
    // = relleno documentado (wiki `tool=sword` sin equivalente en el
    // clon; convención de utility-blocks de madera = Axe).
    BlockDef {
        name: "Jukebox",
        solid: true,
        opaque: true,
        tiles: [tile::JUKEBOX_TOP, tile::JUKEBOX_SIDE, tile::JUKEBOX_SIDE],
        placeable: true,
        hardness: 2.5,
        tool: Some(ToolCategory::Axe),
    },

    // --- Fase 18A (agricultura; ROADMAP 18A §2) ----------------------

    // TALL_GRASS (wiki Grass_Block_2011: «the tall grass that drops
    // seeds when destroyed»): no sólida, CRUZ X (mismo mallado que las
    // setas), solo worldgen — placeable=false (sin forma de ítem).
    BlockDef {
        name: "Tall Grass",
        solid: false,
        opaque: false,
        tiles: [tile::TALL_GRASS, tile::TALL_GRASS, tile::TALL_GRASS],
        placeable: false,
        hardness: 0.0,
        tool: None,
    },

    // FARMLAND_DRY / FARMLAND_WET (wiki Farmland_2011): «To make
    // farmland, you can use a hoe on dirt or grass blocks»; «If you
    // destroy a farmland block ... it will drop dirt» (drops_for).
    // Sólidas y opacas; topo = suelo arado (WET más oscuro — «A block
    // of farmland becomes darker to replicate the appearance of wet
    // soil»); laterales = dirt (la wiki documenta el desplazamiento
    // visual del topo «sinking» — simplificación documentada).
    // Hardness 0.5 + pala: VALOR RELLENO (la wiki 2011 no los da;
    // misma tierra que dirt/grass). placeable=false (sin ítem).
    BlockDef {
        name: "Farmland",
        solid: true,
        opaque: true,
        tiles: [tile::FARMLAND_DRY_TOP, tile::DIRT, tile::DIRT],
        placeable: false,
        hardness: 0.5,
        tool: Some(ToolCategory::Shovel),
    },
    BlockDef {
        name: "Farmland",
        solid: true,
        opaque: true,
        tiles: [tile::FARMLAND_WET_TOP, tile::DIRT, tile::DIRT],
        placeable: false,
        hardness: 0.5,
        tool: Some(ToolCategory::Shovel),
    },

    // WHEAT_CROP_0..7 (wiki Wheat_2011/Wheat_Seeds_2011): cultivo en 8
    // etapas; la etapa viaja en el ID (persistencia voxel). No sólidas,
    // CRUZ X con tile propio por etapa (0 = brotes verdes, 7 = dorado
    // maduro). placeable=false (no tienen ítem; se siembran semillas).
    BlockDef {
        name: "Wheat",
        solid: false,
        opaque: false,
        tiles: [tile::WHEAT_0, tile::WHEAT_0, tile::WHEAT_0],
        placeable: false,
        hardness: 0.0,
        tool: None,
    },
    BlockDef {
        name: "Wheat",
        solid: false,
        opaque: false,
        tiles: [tile::WHEAT_1, tile::WHEAT_1, tile::WHEAT_1],
        placeable: false,
        hardness: 0.0,
        tool: None,
    },
    BlockDef {
        name: "Wheat",
        solid: false,
        opaque: false,
        tiles: [tile::WHEAT_2, tile::WHEAT_2, tile::WHEAT_2],
        placeable: false,
        hardness: 0.0,
        tool: None,
    },
    BlockDef {
        name: "Wheat",
        solid: false,
        opaque: false,
        tiles: [tile::WHEAT_3, tile::WHEAT_3, tile::WHEAT_3],
        placeable: false,
        hardness: 0.0,
        tool: None,
    },
    BlockDef {
        name: "Wheat",
        solid: false,
        opaque: false,
        tiles: [tile::WHEAT_4, tile::WHEAT_4, tile::WHEAT_4],
        placeable: false,
        hardness: 0.0,
        tool: None,
    },
    BlockDef {
        name: "Wheat",
        solid: false,
        opaque: false,
        tiles: [tile::WHEAT_5, tile::WHEAT_5, tile::WHEAT_5],
        placeable: false,
        hardness: 0.0,
        tool: None,
    },
    BlockDef {
        name: "Wheat",
        solid: false,
        opaque: false,
        tiles: [tile::WHEAT_6, tile::WHEAT_6, tile::WHEAT_6],
        placeable: false,
        hardness: 0.0,
        tool: None,
    },
    BlockDef {
        name: "Wheat",
        solid: false,
        opaque: false,
        tiles: [tile::WHEAT_7, tile::WHEAT_7, tile::WHEAT_7],
        placeable: false,
        hardness: 0.0,
        tool: None,
    },

    // --- Fase 18B (leche y pastel; ROADMAP 18B §2) ---------------------

    // CAKE (wiki Cake_2011): «a solid block used as food ... must be
    // placed on a suitable surface». Sólido y opaco; placeable=true
    // (su forma de ítem es `items::CAKE` 287 — el ID de bloque 154
    // colisiona con STONE_SHOVEL, misma clase que 18A pero con ítem
    // propio). Topo = glaseado con virutas; laterales y base = pastel
    // lateral (la base nunca se ve — documentado). Hardness 1.0 +
    // espada: wiki `tool=sword`, pero el modelo de herramientas del
    // clon SOLO tiene Pickaxe/Axe/Shovel (ToolCategory) — sin
    // categoría espada; se rompe a mano sin aceleración (desviación
    // documentada). Las porciones restantes viajan en
    // `world.variants`.
    BlockDef {
        name: "Cake",
        solid: true,
        opaque: true,
        tiles: [tile::CAKE_TOP, tile::CAKE_SIDE, tile::CAKE_SIDE],
        placeable: true,
        hardness: 1.0,
        tool: None,
    },

    // --- Fase 19 (decoración; ROADMAP 19 §2/§3) -------------------------

    // PUMPKIN (wiki Pumpkin_2011: tool=sword, hardness sin lista):
    // hardness 1.0 = VALOR RELLENO; tool=None (DESVIACIÓN: el modelo
    // de herramientas del clon solo tiene Pickaxe/Axe/Shovel —
    // precedente CAKE 18B). tiles [topo con tallo, lado con
    // costillas, base] — la CARA tallada se resuelve en
    // `pumpkin_geometry` (meshing) vía la variante de orientación.
    BlockDef {
        name: "Pumpkin",
        solid: true,
        opaque: true,
        tiles: [tile::PUMPKIN_TOP, tile::PUMPKIN_SIDE, tile::PUMPKIN_SIDE],
        placeable: true,
        hardness: 1.0,
        tool: None,
    },
    // JACK_O_LANTERN: idéntico a PUMPKIN + luz 15 (light_emission) y
    // cara iluminada (pumpkin_geometry elige el tile por ID).
    BlockDef {
        name: "Jack-O-Lantern",
        solid: true,
        opaque: true,
        tiles: [tile::PUMPKIN_TOP, tile::PUMPKIN_SIDE, tile::PUMPKIN_SIDE],
        placeable: true,
        hardness: 1.0,
        tool: None,
    },
    // PUMPKIN_STEM: espejo de MELON_STEM (hardness 0.0, tool=None)
    // pero placeable=false (§2: sin forma de ítem). Tile reutilizado
    // del tallo de melón (simplificación documentada).
    BlockDef {
        name: "Pumpkin Stem",
        solid: false,
        opaque: false,
        tiles: [tile::MELON_STEM, tile::MELON_STEM, tile::MELON_STEM],
        placeable: false,
        hardness: 0.0,
        tool: None,
    },
    // ROSE / DANDELION (wiki Flower_2011): CRUZ X (mismo mallado que
    // TALL_GRASS), no sólidas, hardness 0.0 (espejo), placeable
    // sobre hierba/tierra (§3.1).
    BlockDef {
        name: "Rose",
        solid: false,
        opaque: false,
        tiles: [tile::ROSE, tile::ROSE, tile::ROSE],
        placeable: true,
        hardness: 0.0,
        tool: None,
    },
    BlockDef {
        name: "Dandelion",
        solid: false,
        opaque: false,
        tiles: [tile::DANDELION, tile::DANDELION, tile::DANDELION],
        placeable: true,
        hardness: 0.0,
        tool: None,
    },

    // FENCE (Fase 20; wiki Fence_2011 data=85): sólido para
    // consultas simples (mobs, soporte de antorchas/placas) — el
    // jugador recibe la caja PARCIAL de 1.5 en `collides` (ROADMAP
    // 20 §3.1). opaque=false (la luz y la vista la atraviesan).
    // Hardness 2.0 y tool=None son rellenos documentados (infobox
    // 2011 vacío); la espada acelera + dura ×2 (§3.6).
    BlockDef {
        name: "Fence",
        solid: true,
        opaque: false,
        tiles: [tile::FENCE, tile::FENCE, tile::FENCE],
        placeable: true,
        hardness: 2.0,
        tool: None,
    },

    // IRON_BARS (Fase 20; wiki Iron_Bars_2011 data=101): cubo
    // completo con culling; tile con huecos alfa. tool=Pickaxe →
    // requiere pico para el drop (lista needs_pickaxe). Hardness 5.0
    // relleno documentado (ROADMAP 20 §1).
    BlockDef {
        name: "Iron Bars",
        solid: true,
        opaque: false,
        tiles: [tile::IRON_BARS, tile::IRON_BARS, tile::IRON_BARS],
        placeable: true,
        hardness: 5.0,
        tool: Some(ToolCategory::Pickaxe),
    },

    // GLASS_PANE (Fase 20; wiki Glass_Pane_2011 data=102): losas
    // finas conectadas sólo a paneles (mallado propio, ROADMAP 20
    // §3.4); colisión de véxel completo. Reutiliza tile::GLASS
    // («same texture as Glass»). Hardness 0.3 relleno (= vidrio del
    // clon); tool=None (wiki sword; precedente 17B/19).
    BlockDef {
        name: "Glass Pane",
        solid: true,
        opaque: false,
        tiles: [tile::GLASS, tile::GLASS, tile::GLASS],
        placeable: true,
        hardness: 0.3,
        tool: None,
    },

    // LADDER (Fase 21A; wiki Ladder_2011 data=65): «Ladders are
    // classified as a solid block, although this may not be apparent
    // due to their thin nature» — la geometría es una caja FINA pegada
    // a la cara del soporte (mallado propio `ladder_geometry`) y el
    // jugador la ATRAVIESA (solid=false; el trepado es física de
    // `player::update`, ROADMAP 21A §3.2). No colisiona con el agua
    // (bolsa de aire: la celda deja de ser AIR al colocarse sobre un
    // fluido — §3.3). Hardness 0.4 y tool=None son rellenos
    // documentados (ROADMAP 21A §2).
    BlockDef {
        name: "Ladder",
        solid: false,
        opaque: false,
        tiles: [tile::LADDER, tile::LADDER, tile::LADDER],
        placeable: true,
        hardness: 0.4,
        tool: None,
    },

    // TRAPDOOR (Fase 21B; wiki Trapdoor_2011 data=96): «Solid Block»
    // (sólida para consultas simples — mobs/flujos), pero la caja del
    // JUGADOR es FINA de 3/16 según estado (`aabb_hits_trapdoor`,
    // ROADMAP 21B §3.4) y el mallado es caja fina propia (§3.5).
    // opaque=false (transparent=Yes: la luz atraviesa). Hardness 3.0
    // = VALOR RELLENO (infobox mudo); tool=Pickaxe (infobox) → gate de
    // pico para el drop (precedente IRON_BARS 20). NO inflamable
    // (wiki explícita). Combustible 300 (wiki: «burn only as much as
    // a wooden plank» — en furnace.rs).
    BlockDef {
        name: "Trapdoor",
        solid: true,
        opaque: false,
        tiles: [tile::TRAPDOOR, tile::TRAPDOOR, tile::TRAPDOOR],
        placeable: true,
        hardness: 3.0,
        tool: Some(ToolCategory::Pickaxe),
    },

    // FENCE_GATE (Fase 21B; wiki Fence_Gate_2011 data=107): «Solid
    // Block» + «count as one and a half blocks tall for player/mob
    // collision» CERRADA (`aabb_hits_fence` compartido, ROADMAP 21B
    // §3.4); abierta = atraviesable. opaque=false (Transparency=Yes).
    // Hardness 2.0 y tool=None son rellenos documentados (infobox
    // mudo/vacío; misma madera que la valla). Inflamable=TRUE es
    // relleno (familia madera — la wiki calla). Sin combustible
    // (wiki calla → 0).
    BlockDef {
        name: "Fence Gate",
        solid: true,
        opaque: false,
        tiles: [tile::FENCE_GATE, tile::FENCE_GATE, tile::FENCE_GATE],
        placeable: true,
        hardness: 2.0,
        tool: None,
    },

    // CACTUS (Fase 22A; wiki Cactus_2011 data=81): «Solid Block»
    // (colisión de celda completa — el hitbox real es ligeramente
    // menor, simplificación documentada en ROADMAP 22A §3.2),
    // transparent=Yes (opaque=false), NO inflamable (explícito:
    // «Cacti do not need light to grow and are non-flammable»), luz
    // 0. Hardness 0.5 = VALOR RELLENO (el infobox no da hardness).
    // tool=None aunque el infobox dice `sword`: el ToolCategory del
    // clon solo tiene Pickaxe/Axe/Shovel (precedente desviación #2
    // de 21A con la escalera) — el drop es a mano (el peligro del
    // cactus es el daño por contacto, no la dureza). SIN
    // combustible (wiki calla → 0, VALOR RELLENO). Tiles [top,
    // side, bottom] (convención del mallado): TRES texturas
    // distintas (wiki explícita).
    BlockDef {
        name: "Cactus",
        solid: true,
        opaque: false,
        tiles: [tile::CACTUS_TOP, tile::CACTUS_SIDE, tile::CACTUS_BOTTOM],
        placeable: true,
        hardness: 0.5,
        tool: None,
    },

    // --- Fase 22B (ROADMAP 22B §2; wiki Wool_2011 data 1-15) ---------
    // Las 15 lanas de colores: defs IDÉNTICAS a la lana blanca (WOOL)
    // salvo name/tiles — solid, opaque (Transparency No), hardness 0.8
    // (VALOR RELLENO — la wiki da Blast Resistance 4 pero no hardness;
    // desviación documentada como en 21B), tool None (infobox en
    // blanco), inflamables («very flammable» — en `flammable()`), fuel
    // 0 (VALOR RELLENO), luz 0, placeable, drop a sí misma SIN gate
    // (casos explícitos en `drops_for` — el fallback genérico soltaría
    // el ID de bloque crudo, que colisiona con ítems, p.ej. 179=Wheat).
    BlockDef {
        name: "Orange Wool",
        solid: true,
        opaque: true,
        tiles: [tile::ORANGE_WOOL, tile::ORANGE_WOOL, tile::ORANGE_WOOL],
        placeable: true,
        hardness: 0.8,
        tool: None,
    },
    BlockDef {
        name: "Magenta Wool",
        solid: true,
        opaque: true,
        tiles: [tile::MAGENTA_WOOL, tile::MAGENTA_WOOL, tile::MAGENTA_WOOL],
        placeable: true,
        hardness: 0.8,
        tool: None,
    },
    BlockDef {
        name: "Light Blue Wool",
        solid: true,
        opaque: true,
        tiles: [tile::LIGHT_BLUE_WOOL, tile::LIGHT_BLUE_WOOL, tile::LIGHT_BLUE_WOOL],
        placeable: true,
        hardness: 0.8,
        tool: None,
    },
    BlockDef {
        name: "Yellow Wool",
        solid: true,
        opaque: true,
        tiles: [tile::YELLOW_WOOL, tile::YELLOW_WOOL, tile::YELLOW_WOOL],
        placeable: true,
        hardness: 0.8,
        tool: None,
    },
    BlockDef {
        name: "Lime Wool",
        solid: true,
        opaque: true,
        tiles: [tile::LIME_WOOL, tile::LIME_WOOL, tile::LIME_WOOL],
        placeable: true,
        hardness: 0.8,
        tool: None,
    },
    BlockDef {
        name: "Pink Wool",
        solid: true,
        opaque: true,
        tiles: [tile::PINK_WOOL, tile::PINK_WOOL, tile::PINK_WOOL],
        placeable: true,
        hardness: 0.8,
        tool: None,
    },
    BlockDef {
        name: "Gray Wool",
        solid: true,
        opaque: true,
        tiles: [tile::GRAY_WOOL, tile::GRAY_WOOL, tile::GRAY_WOOL],
        placeable: true,
        hardness: 0.8,
        tool: None,
    },
    BlockDef {
        name: "Light Gray Wool",
        solid: true,
        opaque: true,
        tiles: [tile::LIGHT_GRAY_WOOL, tile::LIGHT_GRAY_WOOL, tile::LIGHT_GRAY_WOOL],
        placeable: true,
        hardness: 0.8,
        tool: None,
    },
    BlockDef {
        name: "Cyan Wool",
        solid: true,
        opaque: true,
        tiles: [tile::CYAN_WOOL, tile::CYAN_WOOL, tile::CYAN_WOOL],
        placeable: true,
        hardness: 0.8,
        tool: None,
    },
    BlockDef {
        name: "Purple Wool",
        solid: true,
        opaque: true,
        tiles: [tile::PURPLE_WOOL, tile::PURPLE_WOOL, tile::PURPLE_WOOL],
        placeable: true,
        hardness: 0.8,
        tool: None,
    },
    BlockDef {
        name: "Blue Wool",
        solid: true,
        opaque: true,
        tiles: [tile::BLUE_WOOL, tile::BLUE_WOOL, tile::BLUE_WOOL],
        placeable: true,
        hardness: 0.8,
        tool: None,
    },
    BlockDef {
        name: "Brown Wool",
        solid: true,
        opaque: true,
        tiles: [tile::BROWN_WOOL, tile::BROWN_WOOL, tile::BROWN_WOOL],
        placeable: true,
        hardness: 0.8,
        tool: None,
    },
    BlockDef {
        name: "Green Wool",
        solid: true,
        opaque: true,
        tiles: [tile::GREEN_WOOL, tile::GREEN_WOOL, tile::GREEN_WOOL],
        placeable: true,
        hardness: 0.8,
        tool: None,
    },
    BlockDef {
        name: "Red Wool",
        solid: true,
        opaque: true,
        tiles: [tile::RED_WOOL, tile::RED_WOOL, tile::RED_WOOL],
        placeable: true,
        hardness: 0.8,
        tool: None,
    },
    BlockDef {
        name: "Black Wool",
        solid: true,
        opaque: true,
        tiles: [tile::BLACK_WOOL, tile::BLACK_WOOL, tile::BLACK_WOOL],
        placeable: true,
        hardness: 0.8,
        tool: None,
    },

    // --- Fase 23: bloques clásicos de 1.0 que faltaban ---------------
    BlockDef {
        name: "Sandstone",
        solid: true,
        opaque: true,
        tiles: [tile::SANDSTONE_TOP, tile::SANDSTONE_SIDE, tile::SANDSTONE_TOP],
        placeable: true,
        hardness: 0.8,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "Sandstone Slab",
        solid: true,
        opaque: false,
        tiles: [tile::SANDSTONE_TOP, tile::SANDSTONE_SIDE, tile::SANDSTONE_TOP],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "Sandstone Double Slab",
        solid: true,
        opaque: true,
        tiles: [tile::SANDSTONE_TOP, tile::SANDSTONE_SIDE, tile::SANDSTONE_TOP],
        placeable: false,
        hardness: 3.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "Clay Block",
        solid: true,
        opaque: true,
        tiles: [tile::CLAY, tile::CLAY, tile::CLAY],
        placeable: true,
        hardness: 0.6,
        tool: Some(ToolCategory::Shovel),
    },
    BlockDef {
        name: "Bricks",
        solid: true,
        opaque: true,
        tiles: [tile::BRICKS, tile::BRICKS, tile::BRICKS],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "Brick Stairs",
        solid: true,
        opaque: false,
        tiles: [tile::BRICKS, tile::BRICKS, tile::BRICKS],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "Brick Slab",
        solid: true,
        opaque: false,
        tiles: [tile::BRICKS, tile::BRICKS, tile::BRICKS],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "Brick Double Slab",
        solid: true,
        opaque: true,
        tiles: [tile::BRICKS, tile::BRICKS, tile::BRICKS],
        placeable: false,
        hardness: 3.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "Ice",
        solid: true,
        opaque: false,
        tiles: [tile::ICE, tile::ICE, tile::ICE],
        placeable: true,
        hardness: 0.75,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "Mycelium",
        solid: true,
        opaque: true,
        tiles: [tile::MYCELIUM_TOP, tile::MYCELIUM_SIDE, tile::DIRT],
        placeable: true,
        hardness: 0.6,
        tool: Some(ToolCategory::Shovel),
    },
    BlockDef {
        name: "Sponge",
        solid: true,
        opaque: true,
        tiles: [tile::SPONGE, tile::SPONGE, tile::SPONGE],
        placeable: true,
        hardness: 0.9,
        tool: None,
    },
    BlockDef {
        name: "Mossy Stone Brick",
        solid: true,
        opaque: true,
        tiles: [tile::MOSSY_STONE_BRICK, tile::MOSSY_STONE_BRICK, tile::MOSSY_STONE_BRICK],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "Cracked Stone Brick",
        solid: true,
        opaque: true,
        tiles: [tile::CRACKED_STONE_BRICK, tile::CRACKED_STONE_BRICK, tile::CRACKED_STONE_BRICK],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Pickaxe),
    },
    BlockDef {
        name: "TNT",
        solid: true,
        opaque: true,
        tiles: [tile::TNT_TOP, tile::TNT_SIDE, tile::TNT_BOTTOM],
        placeable: true,
        hardness: 0.0,
        tool: None,
    },
    BlockDef {
        name: "Cauldron",
        solid: true,
        opaque: true,
        tiles: [tile::CAULDRON_TOP, tile::CAULDRON_SIDE, tile::CAULDRON_TOP],
        placeable: true,
        hardness: 2.0,
        tool: Some(ToolCategory::Pickaxe),
    },

];

/// Devuelve la definición de un bloque (AIR si el ID es inválido).
#[inline]
pub fn def(id: u8) -> &'static BlockDef {
    BLOCKS.get(id as usize).unwrap_or(&BLOCKS[0])
}

/// Nombre original del bloque.
#[inline]
pub fn name(id: u8) -> &'static str {
    def(id).name
}

/// ¿El bloque colisiona con el jugador?
#[inline]
pub fn is_solid(id: u8) -> bool {
    def(id).solid
}

/// ¿El bloque es opaco (oculta caras vecinas)?
#[inline]
pub fn is_opaque(id: u8) -> bool {
    def(id).opaque
}

/// Nivel de luz de bloque que emite un bloque (0 = no emite). Fase 8;
/// wiki Torch: "Luminous: Yes (14)". La Fase 11 añade la LAVA
/// (wiki Lava 2011: "Lava is luminous", emite 15). La Fase 12 añade la
/// antorcha de redstone encendida (wiki Redstone Torch: "Luminance: Yes,
/// 7 (when on)") y el mineral de redstone brillante (wiki Redstone Ore:
/// "Luminance: Yes, 9 (when clicked or stepped on)"). La Fase 13A añade
/// el FUEGO (wiki Fire: "Fire produces 15 units of light") y la 13B el
/// portal del Nether (wiki Nether Portal: "emit light of level 11,
/// which is less powerful than a Torch, but more than glowing
/// Redstone Ore").
#[inline]
pub fn light_emission(id: u8) -> u8 {
    match id {
        TORCH => 14,
        REDSTONE_TORCH_ON => 7,
        GLOWING_REDSTONE_ORE => 9,
        FIRE => 15,
        NETHER_PORTAL => 11,
        // Fase 13C (wiki Glowstone): "Glowstone has a luminance of 15" —
        // "higher light level than Torches (15 as opposed to 14)".
        GLOWSTONE => 15,
        // Fase 14A (wiki Technical blocks): el marco del portal del End
        // ("light=Yes (15)") y el portal activado ("emits light", luz
        // 15).
        END_PORTAL_FRAME | END_PORTAL_FRAME_EYE => 15,
        END_PORTAL => 15,
        // Fase 14C (wiki Dragon Egg infobox): "light=Yes, 1".
        DRAGON_EGG => 1,
        // Fase 16C (wiki Mushroom_2011 trivia): "Brown Mushrooms
        // produce light (level 1), while red ones don't." Y wiki
        // Huge_Mushroom_2011: "light=2 (stalk only)".
        MUSHROOM_BROWN => 1,
        MUSHROOM_STALK => 2,
        // Fase 19 (ROADMAP 19 §3.9): el Jack-O-Lantern es una
        // linterna — VALOR RELLENO documentado (la wiki 2011 no lista
        // su luz; la wiki actual dice «light=Yes (15)»).
        JACK_O_LANTERN => 15,
        _ if is_lava(id) => 15,
        _ => 0,
    }
}

/// ¿El bloque es aire?
#[inline]
pub fn is_air(id: u8) -> bool {
    id == AIR
}

/// Tile del atlas correspondiente a una cara del bloque. Los fluidos
/// (Fase 11) usan el tile "still" en el bloque fuente (nivel 0) y el
/// tile "flow" (animado) en el flujo.
#[inline]
pub fn face_tile(id: u8, face: FaceType) -> usize {
    if is_water(id) {
        return if fluid_level(id) == 0 {
            tile::WATER_STILL
        } else {
            tile::WATER_FLOW
        };
    }
    if is_lava(id) {
        return if fluid_level(id) == 0 {
            tile::LAVA_STILL
        } else {
            tile::LAVA_FLOW
        };
    }
    // Fase 12: el cable se dibuja OSCURO sin alimentación y ROJO VIVO con
    // ella (wiki Redstone Wire: "Unpowered wire will appear dark red, and
    // powered wire will appear in shades bright red"); el brillo fino por
    // nivel lo aplica la malla con el color del vértice. El repetidor usa
    // el tile activo/inactivo (wiki: dos texturas, Idle/Active).
    if is_wire(id) {
        return if wire_power(id) > 0 {
            tile::WIRE_ON
        } else {
            tile::WIRE_OFF
        };
    }
    if is_repeater(id) {
        return if repeater_on(id) {
            tile::REPEATER_ON
        } else {
            tile::REPEATER_OFF
        };
    }
    let d = def(id);
    match face {
        FaceType::Top => d.tiles[0],
        FaceType::Side => d.tiles[1],
        FaceType::Bottom => d.tiles[2],
    }
}

/// ¿Se puede romper este bloque? (Bedrock y los fluidos no: el agua y la
/// lava solo se recogen con Cubos — wiki Bucket. El portal del Nether
/// tampoco: wiki Nether Portal — "Like Bedrock, portal blocks cannot be
/// broken (although they can disappear)"; golpearlo APAGA el portal
/// entero, ver portal::deactivate_at.)
#[inline]
pub fn breakable(id: u8) -> bool {
    id != AIR
        && id != BEDROCK
        && id != NETHER_PORTAL
        // Fase 14A (wiki Technical blocks § End Portal): el portal del
        // End es un bloque técnico irrompible (hardness -1), igual que
        // el del Nether.
        && id != END_PORTAL
        && !is_fluid(id)
}

/// Bloques disponibles en la hotbar (en orden), por ID.
pub const HOTBAR: [u8; 9] = [
    GRASS_BLOCK,
    DIRT,
    STONE,
    COBBLESTONE,
    OAK_PLANKS,
    OAK_LOG,
    OAK_LEAVES,
    SAND,
    GLASS,
];
// ------------------------------------------------------------------
// Fase 16E (wiki Stairs_2011 rev 202173 / Slab_2011 rev 207870):
// tests de los helpers de escaleras/losas y de las propiedades de
// tabla de los 12 bloques nuevos (ROADMAP 16E §7).
// ------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fase16e_classification_helpers() {
        // Escaleras: 128..=131.
        for id in [WOOD_STAIRS, COBBLE_STAIRS, STONE_BRICK_STAIRS, NETHER_BRICK_STAIRS] {
            assert!(is_stair(id), "{} debe ser escalera", id);
            assert!(!is_slab_single(id) && !is_slab_double(id));
            assert!(needs_variant(id));
        }
        // Losas simples: 132..=135.
        for id in [STONE_SLAB, WOOD_SLAB, COBBLE_SLAB, STONE_BRICK_SLAB] {
            assert!(is_slab_single(id), "{} debe ser losa simple", id);
            assert!(!is_stair(id) && !is_slab_double(id));
            assert!(needs_variant(id));
        }
        // Losas dobles: 136..=139 — NO necesitan variante (cubo).
        for id in [STONE_DOUBLE_SLAB, WOOD_DOUBLE_SLAB, COBBLE_DOUBLE_SLAB, STONE_BRICK_DOUBLE_SLAB] {
            assert!(is_slab_double(id), "{} debe ser losa doble", id);
            assert!(!is_stair(id) && !is_slab_single(id));
            assert!(!needs_variant(id));
        }
        // Los demás bloques: ni escalera ni losa.
        for id in [AIR, STONE, DIRT, OAK_PLANKS, COBBLESTONE, GLASS, FIRE, MELON_STEM] {
            assert!(!is_stair(id) && !is_slab_single(id) && !is_slab_double(id));
            assert!(!needs_variant(id));
        }
    }

    #[test]
    fn fase16e_slab_double_roundtrip() {
        // Offset +4 / −4 entre simple y doble del MISMO material.
        for simple in [STONE_SLAB, WOOD_SLAB, COBBLE_SLAB, STONE_BRICK_SLAB] {
            let double = slab_double_of(simple).unwrap();
            assert_eq!(double, simple + 4);
            assert_eq!(slab_single_of(double).unwrap(), simple);
            // Misma familia: simple↔doble del mismo material.
            assert!(same_slab_material(simple, double));
            assert!(same_slab_material(double, simple));
            // Materiales distintos: NO fusionan (wiki Slab: "different
            // slab types cannot be mixed in this way").
            for other in [STONE_SLAB, WOOD_SLAB, COBBLE_SLAB, STONE_BRICK_SLAB] {
                if other != simple {
                    assert!(!same_slab_material(simple, other));
                }
            }
        }
        // No-losas: None / false.
        assert_eq!(slab_double_of(STONE), None);
        assert_eq!(slab_single_of(STONE), None);
        assert_eq!(slab_double_of(WOOD_STAIRS), None);
        assert!(!same_slab_material(STONE_SLAB, STONE));
        assert!(!same_slab_material(WOOD_STAIRS, WOOD_SLAB));
    }

    #[test]
    fn fase16e_stair_dir_from_offsets() {
        // Eje dominante; empate → X (determinista).
        assert_eq!(stair_dir_from_offsets(1.0, 0.0), 0); // +X
        assert_eq!(stair_dir_from_offsets(-1.0, 0.2), 1); // −X
        assert_eq!(stair_dir_from_offsets(0.1, 1.0), 2); // +Z
        assert_eq!(stair_dir_from_offsets(-0.2, -1.0), 3); // −Z
        assert_eq!(stair_dir_from_offsets(0.5, 0.5), 0); // empate → X
        assert_eq!(stair_dir_from_offsets(-0.5, -0.5), 1); // empate → X
        assert_eq!(stair_dir_from_offsets(0.0, 0.0), 0); // origen → +X
    }

    #[test]
    fn fase16e_slab_half_from_normal() {
        // Cara superior (+Y) → mitad inferior (apoyada); cara inferior
        // (−Y) → mitad superior (cuelga); lateral (0) → inferior.
        assert_eq!(slab_half_from_normal(1), 0);
        assert_eq!(slab_half_from_normal(-1), 1);
        assert_eq!(slab_half_from_normal(0), 0);
    }

    #[test]
    fn fase16e_table_properties() {
        // Escaleras (wiki Stairs infobox): hardness 2.0, solid,
        // transparent (NO opaque). Herramienta: pico salvo Wooden
        // (Trivia: el hacha no acelera → None) y Cobblestone (sin
        // requisito, consistente con COBBLESTONE del clon).
        let wood = def(WOOD_STAIRS);
        assert_eq!(wood.name, "Wooden Stairs");
        assert!(wood.solid && !wood.opaque && wood.placeable);
        assert_eq!(wood.hardness, 2.0);
        assert_eq!(wood.tool, None);
        let cobble = def(COBBLE_STAIRS);
        assert_eq!(cobble.name, "Cobblestone Stairs");
        assert_eq!(cobble.tool, Some(ToolCategory::Pickaxe));
        let sbrick = def(STONE_BRICK_STAIRS);
        assert_eq!(sbrick.name, "Stone Brick Stairs");
        assert_eq!(sbrick.tool, Some(ToolCategory::Pickaxe));
        let nbrick = def(NETHER_BRICK_STAIRS);
        assert_eq!(nbrick.name, "Nether Brick Stairs");
        assert_eq!(nbrick.tool, Some(ToolCategory::Pickaxe));
        for id in [WOOD_STAIRS, COBBLE_STAIRS, STONE_BRICK_STAIRS, NETHER_BRICK_STAIRS] {
            let d = def(id);
            assert!(d.solid && !d.opaque, "{}", d.name);
            assert_eq!(d.hardness, 2.0, "{}", d.name);
            assert!(d.placeable, "{}", d.name);
        }
        // Losas simples (wiki Slab infobox): hardness 2.0, solid, NO
        // opaque, placeable.
        for id in [STONE_SLAB, WOOD_SLAB, COBBLE_SLAB, STONE_BRICK_SLAB] {
            let d = def(id);
            assert!(d.solid && !d.opaque && d.placeable, "{}", d.name);
            assert_eq!(d.hardness, 2.0, "{}", d.name);
        }
        assert_eq!(def(STONE_SLAB).name, "Stone Slab");
        assert_eq!(def(WOOD_SLAB).name, "Wooden Slab");
        assert_eq!(def(COBBLE_SLAB).name, "Cobblestone Slab");
        assert_eq!(def(STONE_BRICK_SLAB).name, "Stone Brick Slab");
        // Losas dobles (ROADMAP 16E §7): hardness 3.0 (relleno:
        // "longer time to break"), solid+opaque, NO placeable (no hay
        // ítem de losa doble en Java 1.0).
        for id in [STONE_DOUBLE_SLAB, WOOD_DOUBLE_SLAB, COBBLE_DOUBLE_SLAB, STONE_BRICK_DOUBLE_SLAB] {
            let d = def(id);
            assert!(d.solid && d.opaque, "{}", d.name);
            assert_eq!(d.hardness, 3.0, "{}", d.name);
            assert!(!d.placeable, "{}", d.name);
        }
        assert_eq!(def(STONE_DOUBLE_SLAB).name, "Stone Double Slab");
        assert_eq!(def(WOOD_DOUBLE_SLAB).name, "Wooden Double Slab");
        assert_eq!(def(COBBLE_DOUBLE_SLAB).name, "Cobblestone Double Slab");
        assert_eq!(def(STONE_BRICK_DOUBLE_SLAB).name, "Stone Brick Double Slab");
    }

    #[test]
    fn fase16e_flammability() {
        // Wiki Stairs History (Beta 1.6+): "Wooden Stairs and Fences
        // have become flammable". Wooden Slab NO es inflamable (la
        // wiki Slab no lo documenta así; ROADMAP 16E §8).
        assert!(flammable(WOOD_STAIRS));
        assert!(!flammable(WOOD_SLAB));
        assert!(!flammable(COBBLE_STAIRS));
        assert!(!flammable(STONE_DOUBLE_SLAB));
    }

    #[test]
    fn fase16f_snow_table() {
        // Wiki Snow_2011 (data=78): hardness=0.15, tool=spade,
        // transparent=Yes; block modifier que sólo forma el clima.
        // ROADMAP 16F §3.9.
        assert_eq!(SNOW_LAYER, 140);
        assert_eq!(def(SNOW_LAYER).name, "Snow Layer");
        assert_eq!(def(SNOW_LAYER).hardness, 0.15);
        assert_eq!(def(SNOW_LAYER).tool, Some(ToolCategory::Shovel));
        assert!(!def(SNOW_LAYER).solid, "la capa NO colisiona");
        assert!(!def(SNOW_LAYER).opaque, "transparent=Yes");
        assert!(!def(SNOW_LAYER).placeable, "sólo la forma el clima");
        assert_eq!(def(SNOW_LAYER).tiles[0], tile::SNOW_LAYER);
        // Wiki Snow_Block_2011 (data=80): tool=spade, stackable 64;
        // cubo completo sólido+opaco y placeable (ítem de bloque).
        // Hardness 0.5 = relleno documentado (ROADMAP 16F §3.10).
        assert_eq!(SNOW_BLOCK, 141);
        assert_eq!(def(SNOW_BLOCK).name, "Snow Block");
        assert_eq!(def(SNOW_BLOCK).hardness, 0.5);
        assert_eq!(def(SNOW_BLOCK).tool, Some(ToolCategory::Shovel));
        assert!(def(SNOW_BLOCK).solid);
        assert!(def(SNOW_BLOCK).opaque);
        assert!(def(SNOW_BLOCK).placeable);
        assert_eq!(def(SNOW_BLOCK).tiles[0], tile::SNOW_BLOCK);
        // Ninguno arde (la wiki no los lista entre los inflamables).
        assert!(!flammable(SNOW_LAYER));
        assert!(!flammable(SNOW_BLOCK));
        // Atlas: tile::COUNT 97 (18A: +11 tiles de agricultura — hierva
        // alta 84, farmland seca/húmeda 85/86, trigo 87..94; filas
        // 21-23 del atlas 4×24 = 96 huecos. 18B: +2 tiles del pastel
        // — topo 95 y lateral 96; ATLAS_ROWS 24→25 = 100 huecos).
        // Fase 19: +6 tiles de decoración (rosa 97, diente de León 98,
        // calabaza topo 99 / lateral 100 / cara 101, cara del
        // Jack-O-Lantern 102) — ATLAS_ROWS 25→26 = 104 huecos.
        // Fase 20: +2 tiles de barreras (valla 103, barras de hierro
        // 104) — ATLAS_ROWS 26→27 = 108 huecos. Fase 21A: +1 escalera
        // (105) — ATLAS_ROWS sigue en 27 (capacidad 108 ≥ 106).
        // Fase 21B: +2 (trampilla 106, portón 107) — capacidad 108 =
        // tile::COUNT (LLENA). Fase 22A: +3 cactus (108/109/110) —
        // ATLAS_ROWS 27→28 (capacidad 112). Fase 22B: +15 lanas de
        // colores (111..125) — ATLAS_ROWS 28→32 (capacidad 128).
        assert_eq!(tile::COUNT, 141);
        // 18A: +11 bloques de agricultura (143..153) → BLOCK_COUNT 154
        // (0..=153). OJO: los IDs 143..153 colisionan numéricamente con
        // el espacio de ítems (FIRST_NON_BLOCK 143) — los nuevos
        // bloques son placeable=false (nunca existen como ítems), así
        // que la colisión sólo afecta al `give` numérico (limitación
        // documentada ROADMAP 18A §2). 18B: +1 pastel (154) → 155;
        // SU forma de ítem es items::CAKE (287) — el ID numérico 154
        // colisiona con STONE_SHOVEL (misma clase, ítem propio).
        // Fase 19: +5 de decoración (calabaza 155, Jack-O-Lantern 156,
        // tallo de calabaza 157 — placeable=false como el de melón,
        // rosa 158, diente de León 159) → BLOCK_COUNT 160. Las formas
        // de ítem de 155/156/158/159 viven en el espacio no-bloque
        // (items 292..296, patrón CAKE); PUMPKIN_STEM no tiene forma
        // de ítem (desviación documentada ROADMAP 19 §2).
        // Fase 20: +3 de barreras (valla 160, barras de hierro 161,
        // panel de vidrio 162) → BLOCK_COUNT 163. Sus formas de ítem
        // viven en el espacio no-bloque (items 297..299, mismo patrón).
        // Fase 21A: +1 escalera (163) → BLOCK_COUNT 164 (forma de ítem
        // items::LADDER = 300, mismo patrón). Fase 21B: +2 (trampilla
        // 164, portón 165) → BLOCK_COUNT 166 (ítems 301/302). Fase
        // 22A: +1 cactus (166) → BLOCK_COUNT 167 (ítem 303). Fase
        // 22B: +15 lanas de colores (167-181) → BLOCK_COUNT 182
        // (ítems 318-332).
        assert_eq!(BLOCK_COUNT, 197);
    }

    /// Fase 17B (wiki Jukebox_2011 rev 205714): el bloque Jukebox.
    #[test]
    fn jukebox_block_def_fase17b() {
        assert_eq!(JUKEBOX, 142);
        let d = def(JUKEBOX);
        assert_eq!(d.name, "Jukebox");
        assert!(d.solid);
        assert!(d.opaque);
        assert!(d.placeable);
        assert_eq!(d.hardness, 2.5);
        assert_eq!(d.tool, Some(ToolCategory::Axe));
        assert_eq!(d.tiles[0], tile::JUKEBOX_TOP);
        assert_eq!(d.tiles[1], tile::JUKEBOX_SIDE);
        assert_eq!(d.tiles[2], tile::JUKEBOX_SIDE);
        // No arde (no está en la lista de inflamables del clon).
        assert!(!flammable(JUKEBOX));
        // No emite luz.
        assert_eq!(light_emission(JUKEBOX), 0);
    }

    /// Fase 19 (decoración; ROADMAP 19 §2/§3): IDs, definiciones y
    /// helpers de los 5 bloques nuevos. Los IDs van AL FINAL (155..159)
    /// — sin migración de guardados (las variantes ya persisten desde
    /// v18 y los IDs nuevos no colisionan con nada previo).
    #[test]
    fn fase19_decoration_blocks() {
        assert_eq!(PUMPKIN, 155);
        assert_eq!(JACK_O_LANTERN, 156);
        assert_eq!(PUMPKIN_STEM, 157);
        assert_eq!(ROSE, 158);
        assert_eq!(DANDELION, 159);
        // 160 tras 19; Fase 20 añadió 160..162 (barreras) → 163;
        // Fase 21A añadió 163 (escalera) → 164; Fase 21B añadió
        // 164/165 (trampilla/portón) → 166; Fase 22A añadió 166
        // (cactus) → 167; Fase 22B añadió 167-181 (lanas de
        // colores) → 182.
        assert_eq!(BLOCK_COUNT, 197);
        // Calabaza / Jack-O-Lantern: cubo sólido+opaco placeable,
        // hardness 1.0 (VALOR RELLENO — la wiki no lo lista) y
        // tool=None (DESVIACIÓN: wiki dice sword; el modelo del clon
        // solo tiene Pickaxe/Axe/Shovel — precedente CAKE 18B).
        for id in [PUMPKIN, JACK_O_LANTERN] {
            let d = def(id);
            assert!(d.solid && d.opaque && d.placeable);
            assert_eq!(d.hardness, 1.0);
            assert_eq!(d.tool, None);
            // Topo con tallo + lado con costillas; la CARA tallada se
            // resuelve en pumpkin_geometry (meshing) vía variante.
            assert_eq!(d.tiles[0], tile::PUMPKIN_TOP);
            assert_eq!(d.tiles[1], tile::PUMPKIN_SIDE);
            assert_eq!(d.tiles[2], tile::PUMPKIN_SIDE);
        }
        assert_eq!(def(PUMPKIN).name, "Pumpkin");
        assert_eq!(def(JACK_O_LANTERN).name, "Jack-O-Lantern");
        // Tallo de calabaza: espejo del de melón pero placeable=false
        // (SIN forma de ítem — desviación documentada ROADMAP 19 §2) y
        // tile reutilizado del tallo de melón (simplificación).
        let d = def(PUMPKIN_STEM);
        assert_eq!(d.name, "Pumpkin Stem");
        assert!(!d.solid && !d.opaque);
        assert!(!d.placeable);
        assert_eq!(d.hardness, 0.0);
        assert_eq!(d.tiles[0], tile::MELON_STEM);
        // Flores: CRUZ X no sólidas, hardness 0.0 (espejo de la
        // hierva alta), placeable sobre hierba/tierra (§3.1).
        assert_eq!(def(ROSE).name, "Rose");
        assert_eq!(def(DANDELION).name, "Dandelion");
        for id in [ROSE, DANDELION] {
            let d = def(id);
            assert!(!d.solid && !d.opaque && d.placeable);
            assert_eq!(d.hardness, 0.0);
        }
        assert_eq!(def(ROSE).tiles[0], tile::ROSE);
        assert_eq!(def(DANDELION).tiles[0], tile::DANDELION);
        // needs_variant: SOLO la familia calabaza (orientación de la
        // cara tallada); flores y tallo NO.
        assert!(needs_variant(PUMPKIN) && needs_variant(JACK_O_LANTERN));
        assert!(!needs_variant(PUMPKIN_STEM));
        assert!(!needs_variant(ROSE) && !needs_variant(DANDELION));
        // Helpers de clasificación.
        assert!(is_pumpkin_family(PUMPKIN) && is_pumpkin_family(JACK_O_LANTERN));
        assert!(!is_pumpkin_family(ROSE) && !is_pumpkin_family(PUMPKIN_STEM));
        assert!(is_flower(ROSE) && is_flower(DANDELION));
        assert!(!is_flower(PUMPKIN) && !is_flower(TALL_GRASS));
        // Luz: el Jack-O-Lantern emite 15 (relleno documentado: wiki
        // actual «light=Yes (15)»); el resto 0.
        assert_eq!(light_emission(JACK_O_LANTERN), 15);
        assert_eq!(light_emission(PUMPKIN), 0);
        assert_eq!(light_emission(PUMPKIN_STEM), 0);
        assert_eq!(light_emission(ROSE), 0);
        assert_eq!(light_emission(DANDELION), 0);
    }

    /// Fase 20 (wiki Fence_2011/Iron_Bars_2011/Glass_Pane_2011;
    /// ROADMAP 20 §2): las tres barreras.
    #[test]
    fn fase20_barreras_blocks() {
        assert_eq!(FENCE, 160);
        assert_eq!(IRON_BARS, 161);
        assert_eq!(GLASS_PANE, 162);
        // Valla: sólida (caja PARCIAL de 1.5 en el jugador — ROADMAP
        // 20 §3.1; véxel completo para mobs), no opaca, placeable,
        // hardness 2.0 (RELLENO — infobox 2011 vacío), tool=None
        // (infobox vacío; la espada acelera en break_seconds + gasta
        // el doble — §3.6). Tiles de madera en las 3 caras.
        assert_eq!(def(FENCE).name, "Fence");
        let d = def(FENCE);
        assert!(d.solid && !d.opaque && d.placeable);
        assert_eq!(d.hardness, 2.0);
        assert_eq!(d.tool, None);
        assert_eq!(d.tiles[0], tile::FENCE);
        assert_eq!(d.tiles[1], tile::FENCE);
        assert_eq!(d.tiles[2], tile::FENCE);
        // Barras de hierro: cubo sólido no opaco, tool=Pickaxe,
        // hardness 5.0 (RELLENO — la trivia «7 s con pico de diamante»
        // no cuadra con la fórmula wiki; ROADMAP 20 §1).
        assert_eq!(def(IRON_BARS).name, "Iron Bars");
        let d = def(IRON_BARS);
        assert!(d.solid && !d.opaque && d.placeable);
        assert_eq!(d.hardness, 5.0);
        assert_eq!(d.tool, Some(ToolCategory::Pickaxe));
        assert_eq!(d.tiles[0], tile::IRON_BARS);
        // Panel de vidrio: sólido (véxel completo — detiene el agua),
        // no opaco, hardness 0.3 (RELLENO = vidrio del clon),
        // tool=None (wiki sword; precedente 17B/19), tile GLASS
        // reutilizado («same texture as Glass»).
        assert_eq!(def(GLASS_PANE).name, "Glass Pane");
        let d = def(GLASS_PANE);
        assert!(d.solid && !d.opaque && d.placeable);
        assert_eq!(d.hardness, 0.3);
        assert_eq!(d.tool, None);
        assert_eq!(d.tiles[0], tile::GLASS);
        // Ninguna emite luz; ninguna necesita variante (la conexión
        // de valla/panel se calcula del entorno en el mallado).
        assert_eq!(light_emission(FENCE), 0);
        assert_eq!(light_emission(IRON_BARS), 0);
        assert_eq!(light_emission(GLASS_PANE), 0);
        assert!(!needs_variant(FENCE));
        assert!(!needs_variant(IRON_BARS));
        assert!(!needs_variant(GLASS_PANE));
        // Inflamabilidad (wiki Fence: «flammable as of Beta 1.6» +
        // wiki Stairs citada en 16E). Barras/panel NO arden.
        assert!(flammable(FENCE));
        assert!(!flammable(IRON_BARS));
        assert!(!flammable(GLASS_PANE));
        // Rompibles con cualquier herramienta (el gate de pico de las
        // barras vive en drops_for/needs_pickaxe, no en breakable).
        assert!(breakable(FENCE) && breakable(IRON_BARS) && breakable(GLASS_PANE));
    }

    /// Fase 21A (wiki Ladder_2011; ROADMAP 21A §2): la escalera.
    #[test]
    fn fase21a_ladder_block() {
        assert_eq!(LADDER, 163);
        // 163 tras 20; Fase 21A añadió la escalera → 164; Fase 21B
        // añadió trampilla (164) + portón (165) → 166; Fase 22A
        // añadió cactus (166) → 167; Fase 22B añadió 167-181
        // (lanas de colores) → 182.
        assert_eq!(BLOCK_COUNT, 197);
        assert_eq!(tile::LADDER, 105);
        assert_eq!(tile::COUNT, 141);
        // Def: NO sólida (el jugador la atraviesa — el trepado es
        // física de player::update), no opaca, placeable, hardness
        // 0.4 (RELLENO — el infobox 2011 no la lista), tool=None
        // (wiki sword; el ToolCategory del clon no tiene espada —
        // precedente 17B/19/20). Tile de escalera en las 3 caras.
        assert_eq!(def(LADDER).name, "Ladder");
        let d = def(LADDER);
        assert!(!d.solid && !d.opaque && d.placeable);
        assert_eq!(d.hardness, 0.4);
        assert_eq!(d.tool, None);
        assert_eq!(d.tiles[0], tile::LADDER);
        assert_eq!(d.tiles[1], tile::LADDER);
        assert_eq!(d.tiles[2], tile::LADDER);
        // Variante: dirección HACIA el soporte (0=+X, 1=−X, 2=+Z,
        // 3=−Z — codificación de escaleras 16E); persistida en
        // World.variants (v22 → SIN migración).
        assert!(needs_variant(LADDER));
        assert_eq!(ladder_variant_from_normal(1, 0), 1); // normal +X → soporte −X.
        assert_eq!(ladder_variant_from_normal(-1, 0), 0);
        assert_eq!(ladder_variant_from_normal(0, 1), 3);
        assert_eq!(ladder_variant_from_normal(0, -1), 2);
        // Soporte válido (wiki «sides of other blocks»): cubo sólido
        // completo SÍ; vidrio ( explícito en la wiki), glowstone
        // (History B1.6), vallas/paneles/escaleras/losas/calabazas NO.
        assert!(ladder_support_ok(STONE));
        assert!(ladder_support_ok(OAK_PLANKS));
        assert!(ladder_support_ok(IRON_BARS)); // cubo completo con huecos.
        assert!(!ladder_support_ok(AIR));
        assert!(!ladder_support_ok(GLASS));
        assert!(!ladder_support_ok(GLOWSTONE));
        assert!(!ladder_support_ok(FENCE));
        assert!(!ladder_support_ok(NETHER_BRICK_FENCE));
        assert!(!ladder_support_ok(GLASS_PANE));
        assert!(!ladder_support_ok(LADDER)); // no se apoya en otra escalera.
        assert!(!ladder_support_ok(WOOD_STAIRS));
        assert!(!ladder_support_ok(WOOD_SLAB));
        assert!(!ladder_support_ok(PUMPKIN));
        // No emite luz; NO inflamable (wiki muda — a diferencia de
        // Fence «flammable as of Beta 1.6»; relleno documentado).
        assert_eq!(light_emission(LADDER), 0);
        assert!(!flammable(LADDER));
        assert!(breakable(LADDER));
    }

    /// Fase 21B (ROADMAP 21B §2; wiki Trapdoor_2011 data=96 /
    /// Fence_Gate_2011 data=107): IDs, tiles, defs, variantes y
    /// helpers de trampilla + portón de valla.
    #[test]
    fn fase21b_trapdoor_fence_gate_blocks() {
        // IDs + conteo.
        assert_eq!(TRAPDOOR, 164);
        assert_eq!(FENCE_GATE, 165);
        // Fase 22A añadió cactus (166) → BLOCK_COUNT 167; Fase
        // 22B añadió las 15 lanas de colores (167-181) → 182.
        assert_eq!(BLOCK_COUNT, 197);
        // Tiles + conteo (Fase 22A: +3 cactus 108/109/110; Fase
        // 22B: +15 lanas 111-125; ATLAS_ROWS 27→28→32 = capacidad
        // 128).
        assert_eq!(tile::TRAPDOOR, 106);
        assert_eq!(tile::FENCE_GATE, 107);
        assert_eq!(tile::COUNT, 141);
        assert_eq!(crate::textures::ATLAS_ROWS, 36);

        // TRAPDOOR: «Solid Block» (sólida para consultas simples),
        // opaque=false (transparent=Yes), placeable, hardness 3.0
        // (RELLENO), tool=Pickaxe (infobox → gate de pico).
        assert_eq!(def(TRAPDOOR).name, "Trapdoor");
        let d = def(TRAPDOOR);
        assert!(d.solid && !d.opaque && d.placeable);
        assert_eq!(d.hardness, 3.0);
        assert_eq!(d.tool, Some(ToolCategory::Pickaxe));
        assert_eq!(d.tiles[0], tile::TRAPDOOR);
        assert_eq!(d.tiles[1], tile::TRAPDOOR);
        assert_eq!(d.tiles[2], tile::TRAPDOOR);
        // NO inflamable (wiki explícita: «not flammable»).
        assert!(!flammable(TRAPDOOR));
        assert_eq!(light_emission(TRAPDOOR), 0);
        assert!(breakable(TRAPDOOR));
        assert!(is_trapdoor(TRAPDOOR));
        assert!(!is_fence_gate(TRAPDOOR));

        // FENCE_GATE: «Solid Block» + 1.5 de alto cerrada, opaque=false
        // (Transparency=Yes), placeable, hardness 2.0 (RELLENO),
        // tool=None (infobox vacío). Inflamable=TRUE es relleno.
        assert_eq!(def(FENCE_GATE).name, "Fence Gate");
        let g = def(FENCE_GATE);
        assert!(g.solid && !g.opaque && g.placeable);
        assert_eq!(g.hardness, 2.0);
        assert_eq!(g.tool, None);
        assert_eq!(g.tiles[0], tile::FENCE_GATE);
        assert_eq!(g.tiles[1], tile::FENCE_GATE);
        assert_eq!(g.tiles[2], tile::FENCE_GATE);
        assert!(flammable(FENCE_GATE)); // relleno (familia madera).
        assert_eq!(light_emission(FENCE_GATE), 0);
        assert!(breakable(FENCE_GATE));
        assert!(is_fence_gate(FENCE_GATE));
        assert!(!is_trapdoor(FENCE_GATE));

        // Variantes (World.variants, v22 — SIN migración).
        assert!(needs_variant(TRAPDOOR));
        assert!(needs_variant(FENCE_GATE));
    }

    /// Fase 21B (ROADMAP 21B §3.1): helpers de codificación de variante
    /// (cara + bisagra de la trampilla; eje + vaivén del portón).
    #[test]
    fn fase21b_variant_helpers() {
        // Cara HACIA el soporte a partir de la normal (−normal).
        assert_eq!(trapdoor_face_from_normal(0, 1, 0), 0); // soporte DEBAJO.
        assert_eq!(trapdoor_face_from_normal(0, -1, 0), 1); // soporte ENCIMA.
        assert_eq!(trapdoor_face_from_normal(1, 0, 0), 3); // soporte −X.
        assert_eq!(trapdoor_face_from_normal(-1, 0, 0), 2); // soporte +X.
        assert_eq!(trapdoor_face_from_normal(0, 0, 1), 5); // soporte −Z.
        assert_eq!(trapdoor_face_from_normal(0, 0, -1), 4); // soporte +Z.

        // Celda del soporte a partir de la variante (inversa).
        assert_eq!(trapdoor_support_cell(10, 20, 30, 0), (10, 19, 30));
        assert_eq!(trapdoor_support_cell(10, 20, 30, 1), (10, 21, 30));
        assert_eq!(trapdoor_support_cell(10, 20, 30, 2), (11, 20, 30));
        assert_eq!(trapdoor_support_cell(10, 20, 30, 3), (9, 20, 30));
        assert_eq!(trapdoor_support_cell(10, 20, 30, 4), (10, 20, 31));
        assert_eq!(trapdoor_support_cell(10, 20, 30, 5), (10, 20, 29));

        // Bisagra desde el yaw: floor/ceiling → arista horizontal
        // (0=+X, 1=−X, 2=+Z, 3=−Z). yaw=0 mira −Z (fx=0, fz=−1) → 3.
        assert_eq!(trapdoor_hinge_from_yaw(0.0, 0), 3);
        // yaw=+X (fx=1) → arista X dominante → 0.
        assert_eq!(trapdoor_hinge_from_yaw(std::f32::consts::FRAC_PI_2, 0), 0);
        // Wall con normal en X (face 2): perpendiculares = Z; fz>0 → 0,
        // fz<0 → 1. yaw=PI mira +Z (fz=1) → 0; yaw=0 mira −Z (fz=−1) → 1.
        assert_eq!(trapdoor_hinge_from_yaw(std::f32::consts::PI, 2), 0);
        assert_eq!(trapdoor_hinge_from_yaw(0.0, 2), 1);
        // Wall con normal en Z (face 4): perpendiculares = X; fx>0 → 0,
        // fx<0 → 1. yaw=+π/2 mira +X (fx=1) → 0; yaw=−π/2 mira −X → 1.
        assert_eq!(trapdoor_hinge_from_yaw(std::f32::consts::FRAC_PI_2, 4), 0);
        assert_eq!(trapdoor_hinge_from_yaw(-std::f32::consts::FRAC_PI_2, 4), 1);

        // open bit (bit 3) de la trampilla.
        assert!(!trapdoor_is_open(0));
        assert!(trapdoor_is_open(0x08));
        assert_eq!(trapdoor_toggle_open(0x00), 0x08);
        assert_eq!(trapdoor_toggle_open(0x08), 0x00);
        assert_eq!(trapdoor_face(0x05), 5);
        assert_eq!(trapdoor_face(0x0D), 5); // cara + open.

        // Portón: eje (bits 0-1), open (bit 2), vaivén (bit 3).
        // Mirada dominante en X (yaw=+X) → panel a lo largo de Z (eje 1),
        // barre hacia +X (swing 1).
        let v = fence_gate_variant_from_yaw(std::f32::consts::FRAC_PI_2);
        assert_eq!(fence_gate_axis(v), 1);
        assert!(!fence_gate_is_open(v));
        assert_eq!((v >> 3) & 1, 1); // swing +X.
        // Mirada dominante en Z (yaw=0 → −Z) → panel a lo largo de X
        // (eje 0), barre hacia −Z (swing 0).
        let v0 = fence_gate_variant_from_yaw(0.0);
        assert_eq!(fence_gate_axis(v0), 0);
        assert_eq!((v0 >> 3) & 1, 0);
        // open bit (bit 2).
        assert!(!fence_gate_is_open(0));
        assert!(fence_gate_is_open(0x04));
        assert_eq!(fence_gate_toggle_open(0x00), 0x04);
        assert_eq!(fence_gate_toggle_open(0x04), 0x00);
    }

    #[inline]
    fn def(id: u8) -> &'static BlockDef {
        crate::blocks::def(id)
    }

    /// Fase 22B (ROADMAP 22B §2; wiki Wool_2011 data 1-15): las 15
    /// lanas de colores — IDs 167-181, tiles 111-125, defs idénticas
    /// a la lana blanca salvo name/tiles, inflamables, is_wool_any.
    #[test]
    fn fase22b_colored_wool_blocks() {
        // IDs en orden de data values (white=0 es WOOL=24 existente).
        assert_eq!(ORANGE_WOOL, 167);
        assert_eq!(BLACK_WOOL, 181);
        assert_eq!(BLOCK_COUNT, 197);
        // Tiles 111-125 + conteo (ATLAS_ROWS 32 = capacidad 128).
        assert_eq!(tile::ORANGE_WOOL, 111);
        assert_eq!(tile::BLACK_WOOL, 125);
        assert_eq!(tile::COUNT, 141);
        assert_eq!(crate::textures::ATLAS_ROWS, 36);
        // Defs: sólidas, opacas (Transparency No), placeables,
        // hardness 0.8 (VALOR RELLENO), tool None (infobox en
        // blanco), mismo tile en las 3 caras.
        for id in ORANGE_WOOL..=BLACK_WOOL {
            let d = def(id);
            assert!(d.solid, "{} es sólida", d.name);
            assert!(d.opaque, "{} es opaca", d.name);
            assert!(d.placeable, "{} es placeable", d.name);
            assert_eq!(d.hardness, 0.8, "{} hardness", d.name);
            assert!(d.tool.is_none(), "{} tool None", d.name);
            assert_eq!(d.tiles[0], d.tiles[1], "{} mismo tile", d.name);
            assert_eq!(d.tiles[1], d.tiles[2]);
            assert!(
                (tile::ORANGE_WOOL..=tile::BLACK_WOOL).contains(&d.tiles[0]),
                "{} tile fuera de rango",
                d.name
            );
        }
        // Nombres en orden de data values.
        assert_eq!(def(ORANGE_WOOL).name, "Orange Wool");
        assert_eq!(def(MAGENTA_WOOL).name, "Magenta Wool");
        assert_eq!(def(RED_WOOL).name, "Red Wool");
        assert_eq!(def(BLACK_WOOL).name, "Black Wool");
        // Inflamables («very flammable» — wiki Wool_2011): las 15 +
        // la blanca.
        assert!(flammable(WOOL));
        for id in ORANGE_WOOL..=BLACK_WOOL {
            assert!(flammable(id), "{} quema", def(id).name);
        }
        // is_wool_any: blanca + 15 colores, NADA más.
        assert!(is_wool_any(WOOL));
        for id in ORANGE_WOOL..=BLACK_WOOL {
            assert!(is_wool_any(id));
        }
        assert!(!is_wool_any(STONE));
        assert!(!is_wool_any(0), "AIR no es lana");
        assert!(!is_wool_any(182), "fuera de rango");
    }

    #[test]
    fn fase23_bloques_clasicos_de_1_0() {
        // IDs al FINAL, sin desplazar los guardados existentes.
        assert_eq!(SANDSTONE, 182);
        assert_eq!(CAULDRON, 196);
        assert_eq!(BLOCK_COUNT, 197);
        assert_eq!(tile::SANDSTONE_TOP, 126);
        assert_eq!(tile::CAULDRON_TOP, 140);
        assert_eq!(tile::COUNT, 141);
        assert_eq!(crate::textures::ATLAS_ROWS, 36);
        // Propiedades esenciales.
        assert_eq!(def(SANDSTONE).name, "Sandstone");
        assert_eq!(def(CLAY).name, "Clay Block");
        assert_eq!(def(BRICKS).name, "Bricks");
        assert_eq!(def(ICE).name, "Ice");
        assert_eq!(def(MYCELIUM).name, "Mycelium");
        assert_eq!(def(SPONGE).name, "Sponge");
        assert_eq!(def(MOSSY_STONE_BRICK).name, "Mossy Stone Brick");
        assert_eq!(def(CRACKED_STONE_BRICK).name, "Cracked Stone Brick");
        assert_eq!(def(TNT).name, "TNT");
        assert_eq!(def(CAULDRON).name, "Cauldron");
        assert!(!def(ICE).opaque && def(ICE).solid && def(ICE).placeable);
        assert_eq!(def(ICE).hardness, 0.75);
        assert!(def(MYCELIUM).tiles[0] == tile::MYCELIUM_TOP);
        assert!(def(MYCELIUM).tiles[1] == tile::MYCELIUM_SIDE);
        assert!(def(TNT).tiles[0] == tile::TNT_TOP);
        assert_eq!(def(TNT).hardness, 0.0);
        assert!(def(CAULDRON).placeable && needs_variant(CAULDRON));
        // Escaleras y losas nuevas: clasificación, fusión y familias.
        assert!(is_stair(BRICK_STAIRS));
        assert!(is_slab_single(SANDSTONE_SLAB) && is_slab_double(SANDSTONE_DOUBLE_SLAB));
        assert!(is_slab_single(BRICK_SLAB) && is_slab_double(BRICK_DOUBLE_SLAB));
        assert_eq!(slab_double_of(SANDSTONE_SLAB), Some(SANDSTONE_DOUBLE_SLAB));
        assert_eq!(slab_single_of(BRICK_DOUBLE_SLAB), Some(BRICK_SLAB));
        assert!(same_slab_material(SANDSTONE_SLAB, SANDSTONE_DOUBLE_SLAB));
        assert!(!same_slab_material(SANDSTONE_SLAB, BRICK_SLAB));
        assert!(is_stone_brick(MOSSY_STONE_BRICK) && is_stone_brick(CRACKED_STONE_BRICK));
        assert!(is_tnt(TNT) && is_ice(ICE) && is_cauldron(CAULDRON));
        // La lana de colores sigue fuera de rango para is_wool_any.
        assert!(!is_wool_any(SANDSTONE));
    }

}
