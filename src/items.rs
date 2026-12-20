//! Ítems (Fase 4 del roadmap; herramientas en la Fase 6): modelo de datos
//! unificado de objetos que el jugador puede llevar en el inventario, y
//! reglas de drop al romper bloques (wiki Drops / Item (entity)).
//!
//! Modelo de IDs (estable para guardado):
//! - Los bloques colocables son también ítems: su ID de ítem coincide con su
//!   ID de bloque (1..=BLOCK_COUNT-1; AIR=0 nunca es un ítem válido).
//! - Los ítems que NO son bloques ocupan IDs >= 140 (`FIRST_NON_BLOCK`;
//!   la Fase 13A lo elevó de 100 para dar al bloque FIRE el ID 100 y
//!   reservar 101..111 para los bloques del Nether de las fases 13B–13D).
//!
//! Reglas de drop fieles a Java 1.0 (wiki Drops):
//! - Grass Block suelta Dirt (la hierba no se suelta a sí misma).
//! - Stone suelta Cobblestone SÓLO con pico (wiki Stone: "requires a
//!   pickaxe"); sin pico se rompe pero no suelta nada.
//! - Coal Ore / Iron Ore / Gold Ore / Diamond Ore / Lapis Lazuli Ore /
//!   Redstone Ore / Furnace: requieren pico para soltar, con el nivel
//!   clásico de 1.0: carbón con pico de madera; hierro y lapislázuli con
//!   pico de piedra o mejor; oro, diamante y redstone con pico de hierro o
//!   mejor (obsidiana: solo diamante).
//! - Oak Leaves puede soltar Apple con probabilidad 1/200 (0.5%).
//! - Glass no suelta nada (sin Silk Touch no existe en 1.0).
//! - El resto suelta el bloque que es.
//!
//! Herramientas (Fase 6; wiki Durability/Pickaxe/Axe/Shovel/Sword):
//! - 4 materiales (madera, piedra, hierro, diamante) × 4 tipos (pico,
//!   hacha, pala, espada). Las espadas no minan más rápido (ninguna
//!   categoría de bloque las acepta).
//! - Durabilidad por material: madera 59, piedra 131, hierro 250,
//!   diamante 781 (wiki Durability).
//! - Las herramientas NO se apilan (wiki: "Stackable: No").
//! - Iron Ingot (lingote de hierro) existe como ítem pero no se consigue
//!   hasta la Fase 7 (fundir Iron Ore en el Furnace).

use crate::blocks::ToolCategory;

/// Primer ID reservado a ítems que no son bloques. Fase 13A: se elevó de
/// 100 a 112 porque el bloque FIRE ocupa el ID 100. Fase 14A: se eleva de
/// 112 a 128 porque los bloques de la Fase 14A ocupan 109..113 (Stone
/// Brick, End Stone, End Portal Frame, End Portal, End Portal Frame con
/// ojo) y queda un GAP reservado 114..127 para fases posteriores
/// (Dragon Egg, Mossy/Cracked Stone Brick, Iron Bars, Snow Block, …).
/// Los ítems no-bloque ya guardados se migran al cargar (save.rs):
/// v10 (IDs 100..152) → +12 (v11) → +16 (v13); v11/v12 (IDs 112..170)
/// → +16.
/// Fase 17B: el Jukebox ocupa el ID de bloque 142 (= FIRST_NON_BLOCK
/// anterior) → TODOS los ítems no-bloque se desplazan +1 (143..268) y
/// FIRST_NON_BLOCK 142→143. Los 11 discos de música se añaden al final
/// (269..279). Migración de guardado v20→v21: +1 (save.rs §7).
pub const FIRST_NON_BLOCK: u16 = 143;

/// IDs de ítems no-bloque.
pub const COAL: u16 = 143;
pub const DIAMOND: u16 = 144;
pub const APPLE: u16 = 145;
pub const STICK: u16 = 146;
pub const IRON_INGOT: u16 = 147;
// Herramientas (Fase 6), en orden por material y tipo:
pub const WOODEN_PICKAXE: u16 = 148;
pub const WOODEN_AXE: u16 = 149;
pub const WOODEN_SHOVEL: u16 = 150;
pub const WOODEN_SWORD: u16 = 151;
pub const STONE_PICKAXE: u16 = 152;
pub const STONE_AXE: u16 = 153;
pub const STONE_SHOVEL: u16 = 154;
pub const STONE_SWORD: u16 = 155;
pub const IRON_PICKAXE: u16 = 156;
pub const IRON_AXE: u16 = 157;
pub const IRON_SHOVEL: u16 = 158;
pub const IRON_SWORD: u16 = 159;
pub const DIAMOND_PICKAXE: u16 = 160;
pub const DIAMOND_AXE: u16 = 161;
pub const DIAMOND_SHOVEL: u16 = 162;
pub const DIAMOND_SWORD: u16 = 163;
// Comida (Fase 9; wiki Food): valores de hambre/saturación en `food.rs`.
pub const BREAD: u16 = 164;
pub const RAW_PORKCHOP: u16 = 165;
pub const COOKED_PORKCHOP: u16 = 166;
pub const RAW_BEEF: u16 = 167;
pub const STEAK: u16 = 168;
pub const RAW_CHICKEN: u16 = 169;
pub const COOKED_CHICKEN: u16 = 170;
pub const ROTTEN_FLESH: u16 = 171;
// Drops de mobs y cría (Fase 10; wiki Mob / Pig / Sheep / Cow / Chicken /
// Zombie / Skeleton / Creeper / Spider / Breeding). Los valores de drop
// (cantidades) son los de la época 1.0 verificados en la wiki de 2011.
pub const STRING: u16 = 172;
pub const GUNPOWDER: u16 = 173;
pub const BONE: u16 = 174;
pub const ARROW: u16 = 175;
pub const FEATHER: u16 = 176;
pub const EGG: u16 = 177;
pub const LEATHER: u16 = 178;
// Nota de fidelidad 1.0: la Araña SOLO suelta Hilos (0–2) en esta época;
// el Spider Eye se añadió en 1.9pre2 (posterior a 1.0), así que NO existe
// como ítem (wiki Spider 2011: "after 1.9pre2: Spider Eye (0-1)").
/// Trigo: alimento de cría de todos los pasivos en 1.0 (wiki Breeding:
/// "Cow, mooshroom, sheep, pig and chicken follow players holding wheat
/// and enter love mode when fed wheat" — Beta 1.9 Prerelease 2). Se
/// conseguirá con la agricultura (fase futura); por ahora, comandos de IA.
pub const WHEAT: u16 = 179;
/// Tijeras (wiki Shears): se fabrican con 2 lingotes de hierro y permiten
/// esquilar ovejas (2–4 de lana en la época 1.0; la rebaja a 1–3 llegó en
/// 1.1/11w49a). Durabilidad 238 (wiki Shears, Java).
pub const SHEARS: u16 = 180;
/// Cubo vacío (wiki Bucket, fase 11): se fabrica con 3 lingotes de hierro
/// en V. Solo recoge bloques FUENTE de agua/lava ("shallow, running fluids
/// cannot be collected").
pub const BUCKET: u16 = 181;
/// Cubo con agua (wiki Water Bucket): al vaciarlo coloca una fuente de
/// agua. En la wiki 2011 no se apila ("Stackable: No").
pub const WATER_BUCKET: u16 = 182;
/// Cubo con lava (wiki Lava Bucket): al vaciarlo coloca una fuente de
/// lava; también sirve como combustible del horno (100 fundiciones).
pub const LAVA_BUCKET: u16 = 183;

// Fase 12 (redstone y mecanismos): los componentes se colocan con ítems
// PROPIOS (no con el ID del bloque, porque el estado binario viaja en el ID
// del bloque — ver blocks.rs). `to_block` mapea cada ítem a su bloque
// representativo; `do_place` aplica las reglas de colocación de la Fase 12.
// Nombres de la wiki 2011: el ítem del polvo se llama "Redstone" (wiki
// Redstone Wire §Trivia: "the real redstone dust is called 'Redstone'").
pub const REDSTONE: u16 = 184;
pub const REDSTONE_TORCH: u16 = 185;
pub const LEVER: u16 = 186;
pub const STONE_BUTTON: u16 = 187;
pub const WOOD_PRESSURE_PLATE: u16 = 188;
pub const STONE_PRESSURE_PLATE: u16 = 189;
pub const WOOD_DOOR: u16 = 190;
pub const REDSTONE_REPEATER: u16 = 191;

// Fase 12B (raíles y vagonetas). Los raíles SON bloques (IDs 97..99, se
// colocan como ítems de bloque); estos ítems no-bloque son la vagoneta y
// sus variantes + el lingote de oro (ingrediente del raíl propulsado).
// Nombres de la wiki 2011: "Minecart" (data=328), "Minecart with Furnace"
// (data=343, también llamada "Powered Minecart") y "Gold Ingot".
// Fase 12C: "Minecart with Chest" (data=342, "Storage Minecart").
pub const MINECART: u16 = 192;
pub const MINECART_FURNACE: u16 = 193;
pub const GOLD_INGOT: u16 = 194;
pub const MINECART_CHEST: u16 = 195;

// Fase 13A (fuego). "Flint" (data=287 en la wiki 2011 de Gravel: se
// obtiene de la grava) y "Flint and Steel" (data=259; wiki Flint and
// Steel: enciende fuego y —en la Fase 13B— portales). Flint and Steel
// NO se apila y tiene 65 usos (wiki: "durability=65").
pub const FLINT: u16 = 196;
pub const FLINT_AND_STEEL: u16 = 197;

// Fase 13C (wiki Glowstone (Dust)): el polvo que suelta el bloque
// Glowstone (2–4 por bloque, wiki beta 1.6.6) y con el que se re-fabrica
// (4 polvo en 2x2 -> 1 bloque). Se apila como el resto de polvos
// (Redstone: 64).
pub const GLOWSTONE_DUST: u16 = 198;

// Fase 13D (wiki Ghast / Blaze / Gold Nugget): los tres ítems nuevos
// de los mobs del Nether. El Moco del Nether NO tiene ítem propio: es
// el bloque NETHER_WART (107). MAGMA_CREAM se omite: en 1.0 no tiene
// fuente (los magma cube no sueltan nada — wiki Magma Cube "drops:
// None"— y su receta exige Polvo de Blaze + Bola de slime, ninguno de
// los dos existe aún; la fase 15 de pociones podrá añadirlo).
/// Lágrima de Ghast (wiki Ghast: "Ghast Tear (0-1) on death").
pub const GHAST_TEAR: u16 = 199;
/// Vara de Blaze (wiki Blaze: "0-1 Blaze Rod" al morir; la fase 15 de
/// pociones la usará para el Brewing Stand).
pub const BLAZE_ROD: u16 = 200;
/// Pepita de oro (wiki Gold Nugget: "obtained by killing Zombie
/// Pigmen, and can be crafted into Gold ingots, making Gold a
/// renewable ore").
pub const GOLD_NUGGET: u16 = 201;

// Fase 14A (wiki Ender Pearl / Blaze Powder / Eye of Ender): los tres
// ítems del portal del End. La Perla de Ender se apila a 16 ("stackable
// Yes (16)", wiki Ender Pearl); el polvo y el ojo a 64.
/// Perla de Ender (wiki Ender Pearl, data 368): drop 0-1 del Enderman
/// (Fase 14B); se lanza para teletransportarse al impacto con 5 de daño
/// ("upon teleportation will result in 5 falling damage"; NO funciona
/// en creativo).
pub const ENDER_PEARL: u16 = 202;
/// Polvo de Blaze (wiki Blaze Powder, data 377): 1 Vara de Blaze → 2 de
/// polvo ("crafting two at a time"). Ingrediente del Ojo de Ender y
/// (Fase 15) de pociones.
pub const BLAZE_POWDER: u16 = 203;
/// Ojo de Ender (wiki Eye of Ender, data 381): Perla de Ender + Polvo de
/// Blaze SIN FORMA → 1 ("the placement of the Blaze Powder and Ender
/// Pearl doesn't matter as long as they are both in the crafting
/// grid"). Se inserta en los 12 marcos del portal del End para
/// activarlo y se lanza hacia el stronghold más cercano (~15 bloques;
/// 14B). Se apila a 64.
pub const EYE_OF_ENDER: u16 = 204;

// Fase 15A (wiki Lapis Lazuli / Paper / Book / Sugar Cane): la cadena
// caña de azúcar → papel → libro → estantería → Enchantment Table, y el
// lapis lazuli (tinte/decoración en 1.0 — wiki Lapis Lazuli: el
// encantamiento NO consume lapis, consume niveles de experiencia).
/// Lapislazuli (wiki Lapis Lazuli, tinte primario; drop 4-8 del mineral
/// con pico de piedra o mejor).
pub const LAPIS: u16 = 205;
/// Papel (wiki Paper: 3 cañas de azúcar en fila → 3 papel).
pub const PAPER: u16 = 206;
/// Libro (wiki Book 2011: 3 papeles en columna; "serve no gameplay
/// purpose except in crafting" — se usa en estanterías y la mesa).
pub const BOOK: u16 = 207;
/// Azúcar (wiki Sugar Cane: 1 caña → 1 azúcar; ingrediente de pociones
/// en 15B).
pub const SUGAR: u16 = 208;

// Fase 15B (wiki Glass Bottle / Potion / Brewing / Spider Eye):
// botellas, ojo de araña (drop nuevo de arañas SOLO por muerte de
// jugador) y el grafo de pociones 2011: bases (Awkward/Mundane/Thick)
// + Swiftness/Poison/Regeneration/Strength con sus variantes
// extendidas (Redstone) y mejoradas (Glowstone). Las pociones NO se
// apilan (wiki Potion: "stackable=No"); la Glass Bottle y el Spider
// Eye sí (wiki Glass Bottle: "stackable=Yes (64)").
/// Botella de cristal (wiki Glass Bottle: 3 cristales en V → 3).
pub const GLASS_BOTTLE: u16 = 209;
/// Botella de agua (wiki Water Bottle: llenar con Glass Bottle sobre
/// agua). NO bebible; base del brewing.
pub const WATER_BOTTLE: u16 = 210;
/// Ojo de araña (wiki Spider 2011: drop 0-1 SOLO si murió por el
/// jugador, "after 1.9pre2"; reactivo de Poison/Mundane).
pub const SPIDER_EYE: u16 = 211;
/// Awkward Potion (wiki Brewing: Nether Wart + Water Bottle; base de
/// las pociones con efecto).
pub const POTION_AWKWARD: u16 = 212;
/// Mundane Potion (wiki Brewing: Redstone/Spider Eye/Blaze Powder +
/// Water Bottle; sin efecto).
pub const POTION_MUNDANE: u16 = 213;
/// Thick Potion (wiki Brewing: Glowstone Dust + Water Bottle; sin
/// efecto).
pub const POTION_THICK: u16 = 214;
/// Potion of Swiftness (wiki: Sugar + Awkward; 3:00).
pub const POTION_SWIFTNESS: u16 = 215;
/// Potion of Swiftness (Extended) (Redstone + Swiftness; 8:00).
pub const POTION_SWIFTNESS_EXT: u16 = 216;
/// Potion of Swiftness II (Glowstone + Swiftness; 1:30, nivel 2).
pub const POTION_SWIFTNESS_II: u16 = 217;
/// Potion of Poison (wiki: Spider Eye + Awkward; 0:45).
pub const POTION_POISON: u16 = 218;
/// Potion of Poison (Extended) (Redstone + Poison; 2:00).
pub const POTION_POISON_EXT: u16 = 219;
/// Potion of Poison II (Glowstone + Poison; 0:22).
pub const POTION_POISON_II: u16 = 220;
/// Potion of Regeneration (wiki: Ghast Tear + Awkward; 0:45).
pub const POTION_REGEN: u16 = 221;
/// Potion of Regeneration (Extended) (Redstone + Regen; 2:00).
pub const POTION_REGEN_EXT: u16 = 222;
/// Potion of Regeneration II (Glowstone + Regen; 0:22, nivel 2).
pub const POTION_REGEN_II: u16 = 223;
/// Potion of Strength (wiki: Blaze Powder + Awkward; 3:00, +3 daño).
pub const POTION_STRENGTH: u16 = 224;
/// Potion of Strength (Extended) (Redstone + Strength; 8:00).
pub const POTION_STRENGTH_EXT: u16 = 225;
/// Potion of Strength II (Glowstone + Strength; 1:30, +6 daño).
pub const POTION_STRENGTH_II: u16 = 226;
// --- Fase 15C (wiki Splash Potion 2011: "firstver=Beta 1.9
// Pre-release 4" — anterior a 1.0; se lanzan, NO se beben) ---------
/// Splash Awkward Potion (Poción Rara + pólvora; sin efecto al estallar).
pub const SPLASH_AWKWARD: u16 = 227;
/// Splash Mundane Potion (Mundane + pólvora; sin efecto — wiki Brewing:
/// "Mundane 8192 can be made into a Splash Mundane Potion").
pub const SPLASH_MUNDANE: u16 = 228;
/// Splash Thick Potion (Thick + pólvora; sin efecto).
pub const SPLASH_THICK: u16 = 229;
/// Splash Potion of Swiftness (Velocidad + pólvora; 3:00).
pub const SPLASH_SWIFTNESS: u16 = 230;
/// Splash Potion of Swiftness (Extended) (8:00).
pub const SPLASH_SWIFTNESS_EXT: u16 = 231;
/// Splash Potion of Swiftness II (1:30, nivel 2).
pub const SPLASH_SWIFTNESS_II: u16 = 232;
/// Splash Potion of Poison (Veneno + pólvora; 0:45).
pub const SPLASH_POISON: u16 = 233;
/// Splash Potion of Poison (Extended) (2:00).
pub const SPLASH_POISON_EXT: u16 = 234;
/// Splash Potion of Poison II (0:22, nivel 2).
pub const SPLASH_POISON_II: u16 = 235;
/// Splash Potion of Regeneration (Regen + pólvora; 0:45).
pub const SPLASH_REGEN: u16 = 236;
/// Splash Potion of Regeneration (Extended) (2:00).
pub const SPLASH_REGEN_EXT: u16 = 237;
/// Splash Potion of Regeneration II (0:22, nivel 2).
pub const SPLASH_REGEN_II: u16 = 238;
/// Splash Potion of Strength (Fuerza + pólvora; 3:00).
pub const SPLASH_STRENGTH: u16 = 239;
/// Splash Potion of Strength (Extended) (8:00).
pub const SPLASH_STRENGTH_EXT: u16 = 240;
/// Splash Potion of Strength II (1:30, nivel 2).
pub const SPLASH_STRENGTH_II: u16 = 241;
/// Bow (Fase 16A; wiki Bow 2011, rev 207868): arma que dispara
/// flechas con carga proporcional. Durabilidad 385 ("Since
/// Minecraft RC 1=385"), NO apilable ("stackable=No") y NO
/// encantable (wiki Enchanting 2011: "Hoes, shears, fishing rods,
/// bows and flint and steel are not enchantable" — Power NO
/// existe en 1.0).
pub const BOW: u16 = 242;
/// Durabilidad del Bow (wiki Bow 2011: "Since Minecraft RC 1=385").
pub const BOW_DURABILITY: u16 = 385;

// --- Fase 16B: armaduras (wiki Armor 2011 rev 207052 + Durability
// 2011 rev 195994 + Leather 2011 rev 186640 + Iron Ingot 2011 rev
// 194017). Nombres originales: el cuero usa Cap/Tunic/Pants/Boots
// (wiki Armor trivia: "The pieces are named caps, tunics, and
// pants"); el resto usa Helmet/Chestplate/Leggings/Boots. El oro se
// llama "Golden" (naming estable desde beta; la wiki 2011 no lista
// los nombres del oro).
/// Leather Cap (5 cuero; wiki Leather_2011 rejilla exacta).
pub const LEATHER_CAP: u16 = 243;
/// Leather Tunic (8 cuero).
pub const LEATHER_TUNIC: u16 = 244;
/// Leather Pants (7 cuero).
pub const LEATHER_PANTS: u16 = 245;
/// Leather Boots (4 cuero).
pub const LEATHER_BOOTS: u16 = 246;
/// Iron Helmet (5 lingotes; wiki Iron_Ingot_2011 rejilla exacta).
pub const IRON_HELMET: u16 = 247;
/// Iron Chestplate (8 lingotes).
pub const IRON_CHESTPLATE: u16 = 248;
/// Iron Leggings (7 lingotes).
pub const IRON_LEGGINGS: u16 = 249;
/// Iron Boots (4 lingotes).
pub const IRON_BOOTS: u16 = 250;
/// Golden Helmet (5 lingotes de oro).
pub const GOLDEN_HELMET: u16 = 251;
/// Golden Chestplate (8 lingotes de oro).
pub const GOLDEN_CHESTPLATE: u16 = 252;
/// Golden Leggings (7 lingotes de oro).
pub const GOLDEN_LEGGINGS: u16 = 253;
/// Golden Boots (4 lingotes de oro).
pub const GOLDEN_BOOTS: u16 = 254;
/// Diamond Helmet (5 diamantes).
pub const DIAMOND_HELMET: u16 = 255;
/// Diamond Chestplate (8 diamantes).
pub const DIAMOND_CHESTPLATE: u16 = 256;
/// Diamond Leggings (7 diamantes).
pub const DIAMOND_LEGGINGS: u16 = 257;
/// Diamond Boots (4 diamantes).
pub const DIAMOND_BOOTS: u16 = 258;

// --- Fase 16C (wiki Melon/Mushroom/Bone_Meal/Bowl/Mushroom_Stew
// 2011 + Brewing_2011): siguiente ID libre tras las armaduras 16B.
/// Poción de Curación (wiki Brewing_2011: "Restores healthbar|6 per
/// potion. Instant" — calibrado con Bow_2011: healthbar|N = N HP).
/// Glistering Melon + Awkward Potion (wiki Melon_Slice_2011:
/// "brewed with Awkward → Instant Health"). NO se apila (wiki
/// Potion: "stackable=No").
pub const POTION_HEALING: u16 = 259;
/// Splash Potion of Healing (wiki Brewing 2011: las pociones "can be
/// combined with Gunpowder to create their throwable Splash Potion
/// counterparts").
pub const SPLASH_HEALING: u16 = 260;
/// Glistering Melon (reactivo de brewing; wiki Melon_Slice_2011:
/// rodaja + pepita de oro). Stack 64 (sin fuente 2011; wiki actual
/// dice 64 — documentado).
pub const GLISTERING_MELON: u16 = 261;
/// Bowl (wiki Bowl_2011: 3 tablillas en V → 4 bowls, stack 64).
pub const BOWL: u16 = 262;
/// Mushroom Stew (wiki Mushroom_Stew_2011: columna de hongos +
/// bowl; "stackable=No"; devuelve el bowl al comerse).
pub const MUSHROOM_STEW: u16 = 263;
/// Melon Slice (wiki Melon_Slice_2011 rev 204360: hambre 2 /
/// saturación 1.2, stack 64; el nombre 1.0 en juego colisionaba con
/// el bloque — el clon usa el nombre desambiguado de la wiki).
pub const MELON_SLICE: u16 = 264;
/// Melon Seeds (wiki Melon_Seeds_2011 rev 196960: stack 64; en el
/// clon se consiguen de los parches de worldgen — DESVIACIÓN
/// documentada en ROADMAP 16C §3).
pub const MELON_SEEDS: u16 = 265;
/// Bone Meal (wiki Bone_Meal_2011 rev 204678: 1 hueso → 3, stack
/// 64; funciona en tallos y hongos, NO en caña/cactus).
pub const BONE_MEAL: u16 = 266;

/// Slimeball (wiki Slimeball_2011 rev 207740: data=341, stack 64,
/// "0-2 slimeballs drop when a small Slime is killed"; Fase 16D —
/// SIN recetas: sus únicos usos 2011 son Sticky Piston (el clon no
/// tiene piston) y Magma Cream (no tiene polvo de blaze; diferida
/// desde la nota 13D)).
pub const SLIMEBALL: u16 = 267;
/// Snowball (wiki Snowball_2011 rev 207838: data=332, stackable=Yes
/// (16), "a throwable item"; Fase 16F). Se añade AL FINAL del
/// espacio de ítems (precedente Slimeball 16D): los ítems previos
/// 140..264 se desplazaron +2 (ROADMAP 16F §2) → 142..266; el hueco
/// siguiente libre es 268. Usos 2011: romper capas de nieve con
/// pala (×1) y el Snow Block con pala (×4), 4 → Snow Block (receta
/// 2×2), y arrojarlo (daña Blaze 3 HP / Ender Dragon 1 HP; knockback
/// + "same effect as if it was damaged"). SIN Snow Golem: el clon no
/// tiene Pumpkin (documentado ROADMAP 16F §3.11).
pub const SNOWBALL: u16 = 268;

// --- Fase 17B: discos de música (wiki Music_Disc_2011 rev 194731) ---
// 11 discos NO apilables (wiki `stackable = No`). Se añaden AL FINAL
// del espacio de ítems (precedente Slimeball/Snowball): tras el shift
// +1 de 17B (JUKEBOX ocupa el ID de bloque 142), SNOWBALL=268 y los
// discos ocupan 269..279; el siguiente hueco libre es 280. Nombres de
// la tabla «Track name» de la wiki; el clon necesita ítems
// DISTINGUIBLES (vanilla comparte un nombre + data-value) → nombre
// display «Music Disc <track>» (relleno documentado, ROADMAP 17B §3).
// Obtención: 13 y cat → creeper muerto por flecha de esqueleto
// (mobs.rs §6); los otros 9 → SOLO give/creativo (wiki: «the other
// nine music discs can not yet be obtained without Creative mode»).
/// Disco «13» (gold disc — wiki invimage «Gold Disc»); suelto por un
/// creeper muerto con flecha de esqueleto (50/50 con cat, relleno).
pub const DISC_13: u16 = 269;
/// Disco «cat» (green disc — wiki invimage «Green Disc»).
pub const DISC_CAT: u16 = 270;
/// Disco «blocks».
pub const DISC_BLOCKS: u16 = 271;
/// Disco «chirp».
pub const DISC_CHIRP: u16 = 272;
/// Disco «far».
pub const DISC_FAR: u16 = 273;
/// Disco «mall».
pub const DISC_MALL: u16 = 274;
/// Disco «mellohi».
pub const DISC_MELLOHI: u16 = 275;
/// Disco «stal» (significa «stole» en sueco — wiki Trivia).
pub const DISC_STAL: u16 = 276;
/// Disco «strad» (significa «slabs» en sueco — wiki Trivia).
pub const DISC_STRAD: u16 = 277;
/// Disco «ward».
pub const DISC_WARD: u16 = 278;
/// Disco «11» (el único «shattered to pieces» — wiki Trivia).
pub const DISC_11: u16 = 279;

// --- Fase 18A (agricultura; ROADMAP 18A §2) ---------------------------
// Azadas (wiki Hoe_2011 rev 207656): 5 materiales; durabilidades
// madera 60 / piedra 132 / hierro 251 / oro 33 / diamante 1562 usos
// (la página Hoe es específica por herramienta — difiere de la
// convención Durability_2011 que usa el clon para pico/hacha/pala
// 59/131/250/781; se documenta la fuente de cada valor).
pub const WOODEN_HOE: u16 = 280;
pub const STONE_HOE: u16 = 281;
pub const IRON_HOE: u16 = 282;
pub const GOLDEN_HOE: u16 = 283;
pub const DIAMOND_HOE: u16 = 284;
/// Semillas de trigo (wiki Wheat_Seeds_2011 rev 205085): se consiguen
/// rompiendo hierva alta o cosechando; se siembran en farmland.
pub const WHEAT_SEEDS: u16 = 285;
/// Cubo de leche (wiki Milk_Bucket_2011, data 335): se ordeña de una
/// VACA con un cubo vacío («right-clicking on their udders with an
/// empty Bucket»; ilimitado). Al beberlo cancela TODOS los efectos
/// (wiki §Usage) y devuelve el cubo. NO apila (wiki «stackable=No»)
/// y NO es comida (wiki Food_2011: excepción «milk and mushroom
/// stew»). ROADMAP 18B §3-§4.
pub const MILK_BUCKET: u16 = 286;
/// Pastel (wiki Cake_2011): forma de ítem del bloque CAKE (154 — el
/// ID numérico colisiona con STONE_SHOVEL, misma clase de colisión
/// que 18A pero con ítem propio; `to_block` lo mapea). No apila
/// (wiki «Item: No»). Se fabrica con 3 cubos de leche + 2 azúcar +
/// 1 huevo + 3 trigo y devuelve los 3 cubos (ROADMAP 18B §2/§5).
pub const CAKE: u16 = 287;
// --- Fase 18C (pesca; ROADMAP 18C §2) ---------------------------------
/// Caña de pescar (wiki Fishing_Rod_2011 rev 204507, data 346):
/// «Players can cast the line using the right mouse button.
/// Right-clicking again will reel the line in. The rod can be cast
/// and reeled in 65 times before it will break.» No apila (wiki
/// «Stackable: No»). Receta: 3 sticks + 2 string.
pub const FISHING_ROD: u16 = 288;
/// Pescado crudo (wiki Raw_Fish_2011, data 349): se pesca con la caña;
/// apila 64 (wiki «Stackable: Yes (64)»); hambre 2 / saturación 1.2
/// (tabla Food_2011); cocable en horno → Cooked Fish.
pub const RAW_FISH: u16 = 289;
/// Pescado cocido (wiki Cooked_Fish_2011, data 350): Raw Fish
/// cocinado en horno; apila 64; hambre 5 / saturación 6 (tabla
/// Food_2011 — «Bread heals for the same as Cooked Fish»).
pub const COOKED_FISH: u16 = 290;
// --- Fase 18D (silla/montar cerdo; ROADMAP 18D §2) ---------------------
/// Silla (wiki Saddle_2011, data 329, type Tools): «can be placed
/// on pigs, which allows the player to ride them by right-clicking
/// the saddle». No apila (wiki «Stackable: No»). SIN durabilidad
/// (la wiki 1.0 no lista ninguna). En 1.0 solo se encuentra en
/// cofres de mazmorras — el clon no las tiene: receta de relleno
/// documentada (4 cuero, la propia wiki especula «with leather as
/// an ingredient»). Se consume al ensillar y se PIERDE si el cerdo
/// muere («cannot be recovered ... will be lost if the pig ... is
/// killed»).
pub const SADDLE: u16 = 291;
// --- Fase 19 (decoración; ROADMAP 19 §2) --------------------------------
// Formas de ítem de los bloques 155-159 (IDs ≥ 143 colisionan con el
// espacio de ítems no-bloque — patrón CAKE 18B; `to_block` los mapea).
/// Calabaza (wiki Pumpkin_2011, data 86): forma de ítem del bloque
/// PUMPKIN (155). Apila 64 (wiki «stackable=Yes (64)»). Se fabrica
/// 1 calabaza → 4 semillas (adición de 1.0) y se usa para el
/// Jack-O-Lantern (+ antorcha).
pub const PUMPKIN: u16 = 292;
/// Jack-O-Lantern (wiki Halloween_Update_2011: «Craftable
/// Jack-O-Lanterns»): forma de ítem del bloque JACK_O_LANTERN (156).
/// Apila 64. Receta shapeless calabaza + antorcha.
pub const JACK_O_LANTERN: u16 = 293;
/// Rosa (wiki Flower_2011, data 38): forma de ítem del bloque ROSE
/// (158). Apila 64. El tinte (dye) → fase 21.
pub const ROSE: u16 = 294;
/// Diente de León (wiki Flower_2011, data 37): forma de ítem del
/// bloque DANDELION (159). Apila 64.
pub const DANDELION: u16 = 295;
/// Semillas de calabaza (wiki Pumpkin_2011): «In Minecraft 1.0 …
/// the ability to craft pumpkins into Pumpkin Seeds was added» —
/// 1 calabaza → 4 semillas. Se plantan sobre hierba/tierra → tallo
/// (granja espejo del melón 16C). Apilan 64.
pub const PUMPKIN_SEEDS: u16 = 296;
/// Valla (wiki Fence_2011 data=85): forma de ítem del bloque FENCE
/// (160 — id ≥ 143 colisiona con el espacio no-bloque; patrón CAKE
/// 18B / decoración 19). Apila 64.
pub const FENCE: u16 = 297;
/// Barras de hierro (wiki Iron_Bars_2011 data=101): forma de ítem
/// del bloque IRON_BARS (161). Apila 64.
pub const IRON_BARS: u16 = 298;
/// Panel de vidrio (wiki Glass_Pane_2011 data=102): forma de ítem
/// del bloque GLASS_PANE (162). Apila 64.
pub const GLASS_PANE: u16 = 299;
/// Escalera de mano (wiki Ladder_2011 data=65, stackable=Yes (64)):
/// forma de ítem del bloque LADDER (163 — id ≥ 143 colisiona con el
/// espacio no-bloque; patrón CAKE 18B / decoración 19 / barreras 20).
/// Apila 64 (wiki). Icono 157 (= 300 − FIRST_NON_BLOCK 143).
pub const LADDER: u16 = 300;
/// Trampilla (wiki Trapdoor_2011 data=96, stackable=Yes (64)): forma
/// de ítem del bloque TRAPDOOR (164 — id ≥ 143 colisiona con el
/// espacio no-bloque; patrón 19/20/21A). Apila 64 (wiki). Icono 158
/// (= 301 − FIRST_NON_BLOCK 143).
pub const TRAPDOOR: u16 = 301;
/// Portón de valla (wiki Fence_Gate_2011 data=107, stackable=Yes
/// (64)): forma de ítem del bloque FENCE_GATE (165). Apila 64 (wiki).
/// Icono 159 (= 302 − FIRST_NON_BLOCK 143).
pub const FENCE_GATE: u16 = 302;

// --- Fase 22A (ROADMAP 22A §2; wiki Cactus_2011 / Dye_2011 /
// Ink_Sac_2011 / Cocoa_Beans_2011 / Flower_2011 / Lapis_Lazuli_2011)
// --- Cactus + 14 tintes nuevos. Los tintes azul (LAPIS 205) y
// blanco (BONE_MEAL 266) ya existen como ítems y son tintes
// DIRECTOS («can be used immediately» — wiki Lapis_Lazuli_2011).
// IDs en el ORDEN de los data values de la wiki Dye (saltando los
// existentes): ink sac=0 … bone meal=15. Iconos 160..174 (fila 41+;
// ITEM_ICON_ROWS 40→44, capacidad 176). Stack 64 (wiki Dye).
/// Cactus (wiki Cactus_2011 data=81): forma de ítem del bloque
/// CACTUS (166). Apila 64. Icono 160.
pub const CACTUS: u16 = 303;
/// Saco de tinta (wiki Ink_Sac_2011 data=351 sub 0): tinte NEGRO
/// primario; lo suelta el calamar (0-3). Icono 161.
pub const INK_SAC: u16 = 304;
/// Tinte rojo de rosa (wiki Flower_2011: rosa → Rose Red ×2).
/// Icono 162.
pub const ROSE_RED: u16 = 305;
/// Tinte verde de cactus (wiki Cactus_2011: «Cook the cactus in a
/// furnace to make cactus green dye»). Icono 163.
pub const CACTUS_GREEN: u16 = 306;
/// Habas de cacao (wiki Cocoa_Beans_2011 «the Brown Dye»): tinte
/// MARRÓN primario. Icono 164.
pub const COCOA_BEANS: u16 = 307;
/// Tinte púrpura (rose red + lapis). Icono 165.
pub const PURPLE_DYE: u16 = 308;
/// Tinte cyan (cactus green + lapis). Icono 166.
pub const CYAN_DYE: u16 = 309;
/// Tinte gris claro (bone meal + gray dye). Icono 167.
pub const LIGHT_GRAY_DYE: u16 = 310;
/// Tinte gris (bone meal + ink sac). Icono 168.
pub const GRAY_DYE: u16 = 311;
/// Tinte rosa (bone meal + rose red). Icono 169.
pub const PINK_DYE: u16 = 312;
/// Tinte lima (cactus green + bone meal). Icono 170.
pub const LIME_DYE: u16 = 313;
/// Tinte amarillo de diente de león (wiki Flower_2011: dandelion
/// → Dandelion Yellow ×2). Icono 171.
pub const DANDELION_YELLOW: u16 = 314;
/// Tinte azul claro (bone meal + lapis). Icono 172.
pub const LIGHT_BLUE_DYE: u16 = 315;
/// Tinte magenta (purple + pink). Icono 173.
pub const MAGENTA_DYE: u16 = 316;
/// Tinte naranja (rose red + dandelion yellow). Icono 174.
pub const ORANGE_DYE: u16 = 317;

// --- Fase 22B (ROADMAP 22B §2; wiki Wool_2011 data values 1-15) -----
// Las 15 formas de ítem de las lanas de colores (bloques 167-181 →
// ítems 318-332, offset uniforme +151). Stack 64 («same colour
// only» — cada color es un ID propio, no se apila con otro color ni
// con la blanca). Iconos 175-189 (mini-swatch del color).
pub const ORANGE_WOOL: u16 = 318;
pub const MAGENTA_WOOL: u16 = 319;
pub const LIGHT_BLUE_WOOL: u16 = 320;
pub const YELLOW_WOOL: u16 = 321;
pub const LIME_WOOL: u16 = 322;
pub const PINK_WOOL: u16 = 323;
pub const GRAY_WOOL: u16 = 324;
pub const LIGHT_GRAY_WOOL: u16 = 325;
pub const CYAN_WOOL: u16 = 326;
pub const PURPLE_WOOL: u16 = 327;
pub const BLUE_WOOL: u16 = 328;
pub const BROWN_WOOL: u16 = 329;
pub const GREEN_WOOL: u16 = 330;
pub const RED_WOOL: u16 = 331;
pub const BLACK_WOOL: u16 = 332;

// --- Mejora 2 (17-dic-2026): pociones que faltan en 1.0 (wiki Brewing /
// Potion 2011 + efectos Fire Resistance, Weakness, Slowness, Harming).
// Se AÑADEN al final del espacio de IDs (333..350) para no desplazar los
// IDs existentes ni romper guardados. Iconos 190..207 (rejilla 4×52).
// --- Reactivos ---
/// Ojo de araña fermentado (wiki Brewing: Azúcar + Champiñón marrón +
/// Ojo de araña; corrompe pociones y hace Weakness con agua). Stack 64.
pub const FERMENTED_SPIDER_EYE: u16 = 333;
/// Crema de magma (wiki Brewing: Polvo de Blaze + Bola de slime;
/// reactivo de Fire Resistance). Stack 64.
pub const MAGMA_CREAM: u16 = 334;
// --- Pociones bebibles (stack 1) ---
/// Potion of Fire Resistance (Awkward + Magma Cream; 3:00).
pub const POTION_FIRE_RESISTANCE: u16 = 335;
/// Potion of Fire Resistance (Extended) (Redstone; 8:00).
pub const POTION_FIRE_RESISTANCE_EXT: u16 = 336;
/// Potion of Weakness (Water Bottle + Fermented Spider Eye; 1:30).
pub const POTION_WEAKNESS: u16 = 337;
/// Potion of Weakness (Extended) (Redstone; 4:00).
pub const POTION_WEAKNESS_EXT: u16 = 338;
/// Potion of Slowness (Swiftness + Fermented Spider Eye; 1:30).
pub const POTION_SLOWNESS: u16 = 339;
/// Potion of Slowness (Extended) (4:00).
pub const POTION_SLOWNESS_EXT: u16 = 340;
/// Potion of Harming (Healing/Poison + Fermented Spider Eye; instant
/// 6 HP de daño).
pub const POTION_HARMING: u16 = 341;
/// Potion of Harming II (Glowstone Dust; instant 12 HP de daño).
pub const POTION_HARMING_II: u16 = 342;
// --- Splash potions (se lanzan; stack 1) ---
/// Splash Potion of Fire Resistance (3:00).
pub const SPLASH_FIRE_RESISTANCE: u16 = 343;
/// Splash Potion of Fire Resistance (Extended) (8:00).
pub const SPLASH_FIRE_RESISTANCE_EXT: u16 = 344;
/// Splash Potion of Weakness (1:30).
pub const SPLASH_WEAKNESS: u16 = 345;
/// Splash Potion of Weakness (Extended) (4:00).
pub const SPLASH_WEAKNESS_EXT: u16 = 346;
/// Splash Potion of Slowness (1:30).
pub const SPLASH_SLOWNESS: u16 = 347;
/// Splash Potion of Slowness (Extended) (4:00).
pub const SPLASH_SLOWNESS_EXT: u16 = 348;
/// Splash Potion of Harming (instant 6 HP de daño en área).
pub const SPLASH_HARMING: u16 = 349;
/// Splash Potion of Harming II (instant 12 HP de daño en área).
pub const SPLASH_HARMING_II: u16 = 350;

// --- Fase 23 (huecos clásicos de 1.0): ítems 351..368 ---------------
// Se añaden al FINAL del espacio de IDs para conservar guardados.
/// Clay (bola de arcilla): la sueltan los bloques de arcilla (4) y se
/// funde en el horno para hacer Brick.
pub const CLAY_BALL: u16 = 351;
pub const BRICK: u16 = 352;
pub const COOKIE: u16 = 353;
pub const COMPASS: u16 = 354;
pub const CLOCK: u16 = 355;
// Formas de ítem de los bloques 182..196 (misma clase de colisión que
// CAKE/flores/lanas: los IDs de bloque >= FIRST_NON_BLOCK viven aquí).
pub const SANDSTONE: u16 = 356;
pub const SANDSTONE_SLAB: u16 = 357;
pub const CLAY_BLOCK: u16 = 358;
pub const BRICKS: u16 = 359;
pub const BRICK_STAIRS: u16 = 360;
pub const BRICK_SLAB: u16 = 361;
pub const ICE: u16 = 362;
pub const MYCELIUM: u16 = 363;
pub const SPONGE: u16 = 364;
pub const MOSSY_STONE_BRICK: u16 = 365;
pub const CRACKED_STONE_BRICK: u16 = 366;
pub const TNT: u16 = 367;
pub const CAULDRON: u16 = 368;

/// Las 5 azadas de la wiki Hoe_2011 (orden = IDs 280..284).
pub const HOES: [u16; 5] = [
    WOODEN_HOE,
    STONE_HOE,
    IRON_HOE,
    GOLDEN_HOE,
    DIAMOND_HOE,
];

/// ¿Es una azada? (wiki Hoe: herramienta de arado; NO es herramienta
/// de minado ni encantable — la wiki Enchanting 2011 dice explícitamente
/// «Hoes, shears, fishing rods, bows and flint and steel are not
/// enchantable», consistente con la nota ya documentada en este
/// módulo).
#[inline]
pub fn is_hoe(id: u16) -> bool {
    HOES.contains(&id)
}

/// Durabilidad de una azada (wiki Hoe_2011: «durability=Wood: 60 Uses,
/// Stone: 132 Uses, Iron: 251 Uses, Gold: 33 Uses, Diamond: 1562
/// Uses»). 0 si no es azada.
pub fn hoe_durability(id: u16) -> u16 {
    match id {
        WOODEN_HOE => 60,
        STONE_HOE => 132,
        IRON_HOE => 251,
        GOLDEN_HOE => 33,
        DIAMOND_HOE => 1562,
        _ => 0,
    }
}

/// Los 11 discos de música (wiki Music_Disc_2011). Orden = IDs
/// 269..279.
pub const MUSIC_DISCS: [u16; 11] = [
    DISC_13,
    DISC_CAT,
    DISC_BLOCKS,
    DISC_CHIRP,
    DISC_FAR,
    DISC_MALL,
    DISC_MELLOHI,
    DISC_STAL,
    DISC_STRAD,
    DISC_WARD,
    DISC_11,
];

/// ¿Es un disco de música? (Fase 17B; wiki Music_Disc_2011: NO
/// apilables). Patrón `is_potion`/`POTION_ITEMS`.
#[inline]
pub fn is_music_disc(id: u16) -> bool {
    MUSIC_DISCS.contains(&id)
}

/// Piezas de armadura (ranuras de equipo): 0=yelmo/cap, 1=pechera/
/// tunic, 2=pildoras/pants, 3=botas (arriba→abajo como el muñeco
/// vanilla en la GUI de inventario).
pub const ARMOR_PIECES: usize = 4;

/// (id, pieza, durabilidad máxima) de las 16 armaduras. La tabla de
/// durabilidades es la de wiki Durability 2011 ("Armor durability is
/// based on the armor's type (head, torso, legs, feet) and material
/// (leather, gold, iron, diamond)"); chainmail queda FUERA (en 1.0
/// solo mediante edición de inventario — wiki Armor).
pub const ARMOR_ITEMS: [(u16, u8, u16); 16] = [
    (LEATHER_CAP, 0, 34),
    (LEATHER_TUNIC, 1, 49),
    (LEATHER_PANTS, 2, 46),
    (LEATHER_BOOTS, 3, 40),
    (IRON_HELMET, 0, 136),
    (IRON_CHESTPLATE, 1, 192),
    (IRON_LEGGINGS, 2, 184),
    (IRON_BOOTS, 3, 160),
    (GOLDEN_HELMET, 0, 68),
    (GOLDEN_CHESTPLATE, 1, 96),
    (GOLDEN_LEGGINGS, 2, 92),
    (GOLDEN_BOOTS, 3, 80),
    (DIAMOND_HELMET, 0, 272),
    (DIAMOND_CHESTPLATE, 1, 384),
    (DIAMOND_LEGGINGS, 2, 368),
    (DIAMOND_BOOTS, 3, 320),
];

/// (pieza, durabilidad máxima) de una armadura (None si no lo es).
pub fn armor_info(id: u16) -> Option<(u8, u16)> {
    ARMOR_ITEMS
        .iter()
        .find(|(i, _, _)| *i == id)
        .map(|(_, p, d)| (*p, *d))
}

/// ¿Es una pieza de armadura? (Fase 16B; wiki Armor).
#[inline]
pub fn is_armor(id: u16) -> bool {
    armor_info(id).is_some()
}

/// Puntos de armadura BASE de una pieza, en MITADES de punto (entero:
/// yelmo/cap 3, pechera/tunic 8, pildoras/pants 6, botas 3 → 1.5/4/3/
/// 1.5 en puntos). Wiki Durability 2011: "the initial armor point
/// values are the same for all materials" — el material solo cambia
/// la durabilidad. Set completo = 20 mitades = 10 puntos (wiki Armor:
/// "a separate health bar that reaches 10 armor points").
#[inline]
pub fn base_armor_points_halves(piece: u8) -> u8 {
    match piece {
        1 => 8, // pechera / tunic
        2 => 6, // pildoras / pants
        _ => 3, // yelmo / cap y botas: 1.5
    }
}

/// ¿El ítem muestra durabilidad (barra en la GUI + volcado `inv`)?
/// Herramientas, tijeras, sílex y acero, Bow (Fase 16A) y armaduras
/// (Fase 16B).
#[inline]
pub fn shows_durability(id: u16) -> bool {
    max_durability(id) > 0
}

/// Las 16 splash (wiki Splash Potion: "stackable=No" — misma regla que
/// las bebidas). La Water Bottle NO tiene splash (el agua no se lanza;
/// wiki Brewing: solo las pociones primarias/secundarias/terciarias).
/// Fase 16C: + Splash de Curación (245).
pub const SPLASH_ITEMS: [u16; 24] = [
    SPLASH_AWKWARD,
    SPLASH_MUNDANE,
    SPLASH_THICK,
    SPLASH_SWIFTNESS,
    SPLASH_SWIFTNESS_EXT,
    SPLASH_SWIFTNESS_II,
    SPLASH_POISON,
    SPLASH_POISON_EXT,
    SPLASH_POISON_II,
    SPLASH_REGEN,
    SPLASH_REGEN_EXT,
    SPLASH_REGEN_II,
    SPLASH_STRENGTH,
    SPLASH_STRENGTH_EXT,
    SPLASH_STRENGTH_II,
    SPLASH_HEALING,
    // Mejora 2 (se añaden al final para conservar índices previos).
    SPLASH_FIRE_RESISTANCE,
    SPLASH_FIRE_RESISTANCE_EXT,
    SPLASH_WEAKNESS,
    SPLASH_WEAKNESS_EXT,
    SPLASH_SLOWNESS,
    SPLASH_SLOWNESS_EXT,
    SPLASH_HARMING,
    SPLASH_HARMING_II,
];

/// ¿Es una poción arrojadiza? (Fase 15C).
#[inline]
pub fn is_splash_potion(id: u16) -> bool {
    SPLASH_ITEMS.contains(&id)
}

/// Las 17 bebidas (Water Bottle + 16 pociones): NO se apilan (wiki
/// Potion: "stackable=No"). La Glass Bottle NO está aquí (sí apila).
/// Fase 16C: + Poción de Curación (244 -> 256 tras el shift +12 de
/// la 16E).
pub const POTION_ITEMS: [u16; 25] = [
    WATER_BOTTLE,
    POTION_AWKWARD,
    POTION_MUNDANE,
    POTION_THICK,
    POTION_SWIFTNESS,
    POTION_SWIFTNESS_EXT,
    POTION_SWIFTNESS_II,
    POTION_POISON,
    POTION_POISON_EXT,
    POTION_POISON_II,
    POTION_REGEN,
    POTION_REGEN_EXT,
    POTION_REGEN_II,
    POTION_STRENGTH,
    POTION_STRENGTH_EXT,
    POTION_STRENGTH_II,
    POTION_HEALING,
    // Mejora 2: nuevas pociones (Harming no está en potion_info porque
    // es instantánea, pero sí es bebible y entra en POTION_ITEMS).
    POTION_FIRE_RESISTANCE,
    POTION_FIRE_RESISTANCE_EXT,
    POTION_WEAKNESS,
    POTION_WEAKNESS_EXT,
    POTION_SLOWNESS,
    POTION_SLOWNESS_EXT,
    POTION_HARMING,
    POTION_HARMING_II,
];

/// ¿Es una bebida (botella de agua o poción)? (Fase 15B).
#[inline]
pub fn is_potion(id: u16) -> bool {
    POTION_ITEMS.contains(&id)
}

/// Nº de ítems no-bloque definidos (Fase 16D: +1 Slimeball 252; la
/// rejilla 4×32=128 celdas: iconos 0-124). Fase 16E: el espacio se
/// desplazó +12 (FIRST_NON_BLOCK 128 -> 140; Slimeball 264) pero el
/// CONTEO no cambia. Fase 16F: +1 Snowball 267 (icono 125) y
/// desplazamiento +2 de todos los ítems (FIRST_NON_BLOCK 140 ->
/// 142; Slimeball 266) — el conteo pasa 125 -> 126. Fase 17B: +11
/// discos de música (269..279, iconos 126..136) y desplazamiento +1 de
/// todos los ítems (FIRST_NON_BLOCK 142 -> 143; JUKEBOX ocupa el ID de
/// bloque 142) — el conteo pasa 126 -> 137. La rejilla de iconos crece
/// 4×32=128 → 4×35=140 celdas (ITEM_ICON_ROWS 32→35). Fase 18A: +6
/// (azadas 280..284 + semillas 285, iconos 137..142; ITEM_ICON_ROWS
/// 35→36) — el conteo pasa 137 -> 143. Fase 18B: +2 (cubo de leche
/// 286 icono 143 + pastel 287 icono 144; ITEM_ICON_ROWS 36→37) — el
/// conteo pasa 143 -> 145. Fase 18C: +3 (caña de pescar 288 icono 145
/// + pescado crudo 289 icono 146 + pescado cocido 290 icono 147) — el
/// conteo pasa 145 -> 148. La rejilla 4×37=148 queda EXACTAMENTE llena
/// (SIN nueva fila; ITEM_ICON_ROWS sigue 37). Fase 18D: +1 (silla 291
/// icono 148) — el conteo pasa 148 -> 149 y la rejilla crece a
/// 4×38=152 celdas (ITEM_ICON_ROWS 37→38). Fase 19: +5 (pumpkin 292
/// icono 149 + jack-o-lantern 293 icono 150 + rose 294 icono 151 +
/// dandelion 295 icono 152 + pumpkin seeds 296 icono 153) — el
/// conteo pasa 149 -> 154 y la rejilla crece a 4×39=156 celdas
/// (ITEM_ICON_ROWS 38→39). Fase 20: +3 (valla 297 icono 154 + barras
/// de hierro 298 icono 155 + panel de vidrio 299 icono 156) — el
/// conteo pasa 154 -> 157 y la rejilla crece a 4×40=160 celdas
/// (ITEM_ICON_ROWS 39→40). Fase 21A: +1 (escalera 300 icono 157) — el
/// conteo pasa 157 -> 158; la rejilla 4×40=160 NO cambia (158 ≤ 160).
/// Fase 21B: +2 (trampilla 301 icono 158 + portón 302 icono 159) — el
/// conteo pasa 158 -> 160; la rejilla 4×40=160 QUEDA LLENA.
/// Fase 22A: +15 (cactus 303 icono 160 + 14 tintes 304-317 iconos
/// 161-174) — el conteo pasa 160 -> 175 y la rejilla crece a 4×44=176
/// celdas (ITEM_ICON_ROWS 40→44). Fase 22B: +15 (lanas de colores
/// 318-332, iconos 175-189) — el conteo pasa 175 -> 190 y la rejilla
/// crece a 4×48=192 celdas (ITEM_ICON_ROWS 44→48).
pub const NON_BLOCK_ITEMS: usize = 226;

/// Máximo de ítems apilados por ranura (wiki Inventory: "stack up to 64").
/// Las herramientas NO se apilan (wiki: "Stackable: No").
pub const MAX_STACK: u8 = 64;

/// Material de una herramienta (wiki Durability).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Material {
    Wood,
    Stone,
    Iron,
    Diamond,
}

impl Material {
    /// Velocidad de minado relativa del material (wiki Breaking: la
    /// velocidad por material divide el tiempo base). Madera 2, piedra 4,
    /// hierro 6, diamante 8 (fiel a la progresión de la wiki).
    pub fn speed(self) -> f32 {
        match self {
            Material::Wood => 2.0,
            Material::Stone => 4.0,
            Material::Iron => 6.0,
            Material::Diamond => 8.0,
        }
    }

    /// Durabilidad máxima en usos (wiki Durability: madera 59, piedra
    /// 131, hierro 250; diamante 781 era el valor vigentes hasta 1.21.11).
    pub fn max_durability(self) -> u16 {
        match self {
            Material::Wood => 59,
            Material::Stone => 131,
            Material::Iron => 250,
            Material::Diamond => 781,
        }
    }

    /// Daño de ataque de la ESPADA de este material en Minecraft 1.0.0:
    /// madera 4, piedra 5, hierro 6 y diamante 7 HP. (El oro no existe
    /// como espada en este clon.)
    pub fn attack_damage(self) -> i32 {
        match self {
            Material::Wood => 4,
            Material::Stone => 5,
            Material::Iron => 6,
            Material::Diamond => 7,
        }
    }

    /// Nivel de cosecha del PICO de este material (wiki Pickaxe, 1.0):
    /// madera 1, piedra 2, hierro 3, diamante 4. Lo usan los minerales
    /// que exigen un nivel mínimo para soltar su ítem.
    #[inline]
    fn pickaxe_rank(self) -> u8 {
        match self {
            Material::Wood => 1,
            Material::Stone => 2,
            Material::Iron => 3,
            Material::Diamond => 4,
        }
    }
}

/// Tipo de herramienta (wiki Pickaxe/Axe/Shovel/Sword).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToolKind {
    Pickaxe,
    Axe,
    Shovel,
    Sword,
}

impl ToolKind {
    /// Categoría de minado que acelera (wiki Breaking). Las espadas no son
    /// herramienta de minado: `None`.
    pub fn category(self) -> Option<ToolCategory> {
        match self {
            ToolKind::Pickaxe => Some(ToolCategory::Pickaxe),
            ToolKind::Axe => Some(ToolCategory::Axe),
            ToolKind::Shovel => Some(ToolCategory::Shovel),
            ToolKind::Sword => None,
        }
    }
}

/// Herramienta: tipo + material (durabilidad y velocidad derivadas).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ToolInfo {
    pub kind: ToolKind,
    pub material: Material,
}

impl ToolInfo {
    /// Durabilidad máxima en usos (wiki Durability).
    pub fn max_durability(self) -> u16 {
        self.material.max_durability()
    }
}

/// Definición estática de un ítem no-bloque.
pub struct ItemDef {
    pub id: u16,
    /// Nombre original de Minecraft.
    pub name: &'static str,
    /// Índice dentro de la rejilla de iconos de `textures.rs`.
    pub icon: usize,
}

/// Tabla de ítems no-bloque (indexada por `id - FIRST_NON_BLOCK`).
/// Índices de icono: 0=Coal, 1=Diamond, 2=Apple, 3=Stick, 4=Iron Ingot,
/// 5..20 = herramientas (madera, piedra, hierro, diamante × pico, hacha,
/// pala, espada), 21..28 = comida (Fase 9; wiki Food), 29..37 = drops de
/// mobs y cría (Fase 10; wiki Mob/Breeding/Shears).
pub const NON_BLOCK_ITEMS_TABLE: [ItemDef; NON_BLOCK_ITEMS] = [
    ItemDef { id: COAL, name: "Coal", icon: 0 },
    ItemDef { id: DIAMOND, name: "Diamond", icon: 1 },
    ItemDef { id: APPLE, name: "Apple", icon: 2 },
    ItemDef { id: STICK, name: "Stick", icon: 3 },
    ItemDef { id: IRON_INGOT, name: "Iron Ingot", icon: 4 },
    ItemDef { id: WOODEN_PICKAXE, name: "Wooden Pickaxe", icon: 5 },
    ItemDef { id: WOODEN_AXE, name: "Wooden Axe", icon: 6 },
    ItemDef { id: WOODEN_SHOVEL, name: "Wooden Shovel", icon: 7 },
    ItemDef { id: WOODEN_SWORD, name: "Wooden Sword", icon: 8 },
    ItemDef { id: STONE_PICKAXE, name: "Stone Pickaxe", icon: 9 },
    ItemDef { id: STONE_AXE, name: "Stone Axe", icon: 10 },
    ItemDef { id: STONE_SHOVEL, name: "Stone Shovel", icon: 11 },
    ItemDef { id: STONE_SWORD, name: "Stone Sword", icon: 12 },
    ItemDef { id: IRON_PICKAXE, name: "Iron Pickaxe", icon: 13 },
    ItemDef { id: IRON_AXE, name: "Iron Axe", icon: 14 },
    ItemDef { id: IRON_SHOVEL, name: "Iron Shovel", icon: 15 },
    ItemDef { id: IRON_SWORD, name: "Iron Sword", icon: 16 },
    ItemDef { id: DIAMOND_PICKAXE, name: "Diamond Pickaxe", icon: 17 },
    ItemDef { id: DIAMOND_AXE, name: "Diamond Axe", icon: 18 },
    ItemDef { id: DIAMOND_SHOVEL, name: "Diamond Shovel", icon: 19 },
    ItemDef { id: DIAMOND_SWORD, name: "Diamond Sword", icon: 20 },
    // Comida (Fase 9; wiki Food): los ítems de carne cruda se conseguirán
    // con los mobs (Fase 10) y se cocinan en el Furnace (wiki Smelting).
    ItemDef { id: BREAD, name: "Bread", icon: 21 },
    ItemDef { id: RAW_PORKCHOP, name: "Raw Porkchop", icon: 22 },
    ItemDef { id: COOKED_PORKCHOP, name: "Cooked Porkchop", icon: 23 },
    ItemDef { id: RAW_BEEF, name: "Raw Beef", icon: 24 },
    ItemDef { id: STEAK, name: "Steak", icon: 25 },
    ItemDef { id: RAW_CHICKEN, name: "Raw Chicken", icon: 26 },
    ItemDef { id: COOKED_CHICKEN, name: "Cooked Chicken", icon: 27 },
    ItemDef { id: ROTTEN_FLESH, name: "Rotten Flesh", icon: 28 },
    // Drops de mobs y cría (Fase 10; wiki Mob / Breeding / Shears).
    ItemDef { id: STRING, name: "String", icon: 29 },
    ItemDef { id: GUNPOWDER, name: "Gunpowder", icon: 30 },
    ItemDef { id: BONE, name: "Bone", icon: 31 },
    ItemDef { id: ARROW, name: "Arrow", icon: 32 },
    ItemDef { id: FEATHER, name: "Feather", icon: 33 },
    ItemDef { id: EGG, name: "Egg", icon: 34 },
    ItemDef { id: LEATHER, name: "Leather", icon: 35 },
    ItemDef { id: WHEAT, name: "Wheat", icon: 36 },
    ItemDef { id: SHEARS, name: "Shears", icon: 37 },
    // Cubos (Fase 11; wiki Bucket): vacío, con agua y con lava.
    ItemDef { id: BUCKET, name: "Bucket", icon: 38 },
    ItemDef { id: WATER_BUCKET, name: "Water Bucket", icon: 39 },
    ItemDef { id: LAVA_BUCKET, name: "Lava Bucket", icon: 40 },
    // Fase 12 (redstone): componentes y sueltos (wiki Redstone y sus
    // mecanismos). El polvo se llama "Redstone" como en 1.0.
    ItemDef { id: REDSTONE, name: "Redstone", icon: 41 },
    ItemDef { id: REDSTONE_TORCH, name: "Redstone Torch", icon: 42 },
    ItemDef { id: LEVER, name: "Lever", icon: 43 },
    ItemDef { id: STONE_BUTTON, name: "Stone Button", icon: 44 },
    ItemDef { id: WOOD_PRESSURE_PLATE, name: "Pressure Plate", icon: 45 },
    ItemDef { id: STONE_PRESSURE_PLATE, name: "Stone Pressure Plate", icon: 46 },
    ItemDef { id: WOOD_DOOR, name: "Wooden Door", icon: 47 },
    ItemDef { id: REDSTONE_REPEATER, name: "Redstone Repeater", icon: 48 },
    // Fase 12B (raíles y vagonetas): vagoneta, vagoneta con horno y
    // lingote de oro (wiki Minecart/Minecart with Furnace/Gold Ingot).
    ItemDef { id: MINECART, name: "Minecart", icon: 49 },
    ItemDef { id: MINECART_FURNACE, name: "Minecart with Furnace", icon: 50 },
    ItemDef { id: GOLD_INGOT, name: "Gold Ingot", icon: 51 },
    // Fase 12C: vagoneta con cofre (wiki Minecart with Chest, data=342).
    ItemDef { id: MINECART_CHEST, name: "Minecart with Chest", icon: 52 },
    ItemDef { id: FLINT, name: "Flint", icon: 53 },
    ItemDef { id: FLINT_AND_STEEL, name: "Flint and Steel", icon: 54 },
    ItemDef { id: GLOWSTONE_DUST, name: "Glowstone Dust", icon: 55 },
    // Fase 13D (wiki Ghast / Blaze / Gold Nugget): drops de los mobs
    // del Nether.
    ItemDef { id: GHAST_TEAR, name: "Ghast Tear", icon: 56 },
    ItemDef { id: BLAZE_ROD, name: "Blaze Rod", icon: 57 },
    ItemDef { id: GOLD_NUGGET, name: "Gold Nugget", icon: 58 },
    // Fase 14A (wiki Ender Pearl / Blaze Powder / Eye of Ender).
    ItemDef { id: ENDER_PEARL, name: "Ender Pearl", icon: 59 },
    ItemDef { id: BLAZE_POWDER, name: "Blaze Powder", icon: 60 },
    ItemDef { id: EYE_OF_ENDER, name: "Eye of Ender", icon: 61 },
    // Fase 15A (wiki Lapis Lazuli / Paper / Book / Sugar Cane).
    ItemDef { id: LAPIS, name: "Lapis Lazuli", icon: 62 },
    ItemDef { id: PAPER, name: "Paper", icon: 63 },
    ItemDef { id: BOOK, name: "Book", icon: 64 },
    ItemDef { id: SUGAR, name: "Sugar", icon: 65 },
    // Fase 15B (wiki Glass Bottle / Potion / Brewing / Spider Eye).
    // Nombres y sufijos "(Extended)"/"II" fieles a las etiquetas de la
    // tabla de brewing 2011. Iconos 66..83 (rejilla 4×21).
    ItemDef { id: GLASS_BOTTLE, name: "Glass Bottle", icon: 66 },
    ItemDef { id: WATER_BOTTLE, name: "Water Bottle", icon: 67 },
    ItemDef { id: SPIDER_EYE, name: "Spider Eye", icon: 68 },
    ItemDef { id: POTION_AWKWARD, name: "Awkward Potion", icon: 69 },
    ItemDef { id: POTION_MUNDANE, name: "Mundane Potion", icon: 70 },
    ItemDef { id: POTION_THICK, name: "Thick Potion", icon: 71 },
    ItemDef { id: POTION_SWIFTNESS, name: "Potion of Swiftness", icon: 72 },
    ItemDef { id: POTION_SWIFTNESS_EXT, name: "Potion of Swiftness (Extended)", icon: 73 },
    ItemDef { id: POTION_SWIFTNESS_II, name: "Potion of Swiftness II", icon: 74 },
    ItemDef { id: POTION_POISON, name: "Potion of Poison", icon: 75 },
    ItemDef { id: POTION_POISON_EXT, name: "Potion of Poison (Extended)", icon: 76 },
    ItemDef { id: POTION_POISON_II, name: "Potion of Poison II", icon: 77 },
    ItemDef { id: POTION_REGEN, name: "Potion of Regeneration", icon: 78 },
    ItemDef { id: POTION_REGEN_EXT, name: "Potion of Regeneration (Extended)", icon: 79 },
    ItemDef { id: POTION_REGEN_II, name: "Potion of Regeneration II", icon: 80 },
    ItemDef { id: POTION_STRENGTH, name: "Potion of Strength", icon: 81 },
    ItemDef { id: POTION_STRENGTH_EXT, name: "Potion of Strength (Extended)", icon: 82 },
    ItemDef { id: POTION_STRENGTH_II, name: "Potion of Strength II", icon: 83 },
    // Fase 15C (wiki Splash Potion): las 15 arrojadizas (retort +
    // gotas, iconos 84..98; rejilla 4×25).
    ItemDef { id: SPLASH_AWKWARD, name: "Splash Awkward Potion", icon: 84 },
    ItemDef { id: SPLASH_MUNDANE, name: "Splash Mundane Potion", icon: 85 },
    ItemDef { id: SPLASH_THICK, name: "Splash Thick Potion", icon: 86 },
    ItemDef { id: SPLASH_SWIFTNESS, name: "Splash Potion of Swiftness", icon: 87 },
    ItemDef {
        id: SPLASH_SWIFTNESS_EXT,
        name: "Splash Potion of Swiftness (Extended)",
        icon: 88,
    },
    ItemDef { id: SPLASH_SWIFTNESS_II, name: "Splash Potion of Swiftness II", icon: 89 },
    ItemDef { id: SPLASH_POISON, name: "Splash Potion of Poison", icon: 90 },
    ItemDef {
        id: SPLASH_POISON_EXT,
        name: "Splash Potion of Poison (Extended)",
        icon: 91,
    },
    ItemDef { id: SPLASH_POISON_II, name: "Splash Potion of Poison II", icon: 92 },
    ItemDef { id: SPLASH_REGEN, name: "Splash Potion of Regeneration", icon: 93 },
    ItemDef {
        id: SPLASH_REGEN_EXT,
        name: "Splash Potion of Regeneration (Extended)",
        icon: 94,
    },
    ItemDef { id: SPLASH_REGEN_II, name: "Splash Potion of Regeneration II", icon: 95 },
    ItemDef { id: SPLASH_STRENGTH, name: "Splash Potion of Strength", icon: 96 },
    ItemDef {
        id: SPLASH_STRENGTH_EXT,
        name: "Splash Potion of Strength (Extended)",
        icon: 97,
    },
    ItemDef { id: SPLASH_STRENGTH_II, name: "Splash Potion of Strength II", icon: 98 },
    // Fase 16A (wiki Bow 2011): icono ORIGINAL procedural (rejilla
    // 4×25 llena: icono 99 = fila 24, columna 3).
    ItemDef { id: BOW, name: "Bow", icon: 99 },
    // Fase 16B (wiki Armor/Durability/Leather/Iron Ingot 2011): 16
    // armaduras, iconos 100-115 (rejilla ampliada a 4×29).
    ItemDef { id: LEATHER_CAP, name: "Leather Cap", icon: 100 },
    ItemDef { id: LEATHER_TUNIC, name: "Leather Tunic", icon: 101 },
    ItemDef { id: LEATHER_PANTS, name: "Leather Pants", icon: 102 },
    ItemDef { id: LEATHER_BOOTS, name: "Leather Boots", icon: 103 },
    ItemDef { id: IRON_HELMET, name: "Iron Helmet", icon: 104 },
    ItemDef { id: IRON_CHESTPLATE, name: "Iron Chestplate", icon: 105 },
    ItemDef { id: IRON_LEGGINGS, name: "Iron Leggings", icon: 106 },
    ItemDef { id: IRON_BOOTS, name: "Iron Boots", icon: 107 },
    ItemDef { id: GOLDEN_HELMET, name: "Golden Helmet", icon: 108 },
    ItemDef { id: GOLDEN_CHESTPLATE, name: "Golden Chestplate", icon: 109 },
    ItemDef { id: GOLDEN_LEGGINGS, name: "Golden Leggings", icon: 110 },
    ItemDef { id: GOLDEN_BOOTS, name: "Golden Boots", icon: 111 },
    ItemDef { id: DIAMOND_HELMET, name: "Diamond Helmet", icon: 112 },
    ItemDef { id: DIAMOND_CHESTPLATE, name: "Diamond Chestplate", icon: 113 },
    ItemDef { id: DIAMOND_LEGGINGS, name: "Diamond Leggings", icon: 114 },
    ItemDef { id: DIAMOND_BOOTS, name: "Diamond Boots", icon: 115 },
    // --- Fase 16C: melones + hongos + brewing (wiki Melon/Mushroom/
    // Bone_Meal/Bowl/Mushroom_Stew/Brewing 2011). Iconos 116-123
    // (rejilla 4x31 = 124 celdas LLENAS).
    ItemDef { id: POTION_HEALING, name: "Potion of Healing", icon: 116 },
    ItemDef { id: SPLASH_HEALING, name: "Splash Potion of Healing", icon: 117 },
    ItemDef { id: GLISTERING_MELON, name: "Glistering Melon", icon: 118 },
    ItemDef { id: BOWL, name: "Bowl", icon: 119 },
    ItemDef { id: MUSHROOM_STEW, name: "Mushroom Stew", icon: 120 },
    ItemDef { id: MELON_SLICE, name: "Melon Slice", icon: 121 },
    ItemDef { id: MELON_SEEDS, name: "Melon Seeds", icon: 122 },
    ItemDef { id: BONE_MEAL, name: "Bone Meal", icon: 123 },
    // --- Fase 16D: Slimeball (wiki Slimeball_2011 rev 207740).
    // Icono 124 (rejilla 4x32 = 128 celdas; la 16D la llena).
    ItemDef { id: SLIMEBALL, name: "Slimeball", icon: 124 },
    // --- Fase 16F: Snowball (wiki Snowball_2011 rev 207838).
    // Icono 125 (bola blanca procedural original).
    ItemDef { id: SNOWBALL, name: "Snowball", icon: 125 },
    // --- Fase 17B: discos de música (wiki Music_Disc_2011 rev 194731).
    // Iconos 126..136 (vinilo negro + etiqueta de color central; el
    // 13 = dorado y el cat = verde según los invimage «Gold/Green
    // Disc», los otros 9 = colores distintivos, relleno documentado).
    // La rejilla crece 4×32=128 → 4×35=140 celdas (ITEM_ICON_ROWS 35).
    ItemDef { id: DISC_13, name: "Music Disc 13", icon: 126 },
    ItemDef { id: DISC_CAT, name: "Music Disc cat", icon: 127 },
    ItemDef { id: DISC_BLOCKS, name: "Music Disc blocks", icon: 128 },
    ItemDef { id: DISC_CHIRP, name: "Music Disc chirp", icon: 129 },
    ItemDef { id: DISC_FAR, name: "Music Disc far", icon: 130 },
    ItemDef { id: DISC_MALL, name: "Music Disc mall", icon: 131 },
    ItemDef { id: DISC_MELLOHI, name: "Music Disc mellohi", icon: 132 },
    ItemDef { id: DISC_STAL, name: "Music Disc stal", icon: 133 },
    ItemDef { id: DISC_STRAD, name: "Music Disc strad", icon: 134 },
    ItemDef { id: DISC_WARD, name: "Music Disc ward", icon: 135 },
    ItemDef { id: DISC_11, name: "Music Disc 11", icon: 136 },
    // Fase 18A (wiki Hoe_2011/Wheat_Seeds_2011): 5 azadas + semillas
    // de trigo. Iconos 137..142 (ITEM_ICON_ROWS sube a 36 — 4×36=144).
    ItemDef { id: WOODEN_HOE, name: "Wooden Hoe", icon: 137 },
    ItemDef { id: STONE_HOE, name: "Stone Hoe", icon: 138 },
    ItemDef { id: IRON_HOE, name: "Iron Hoe", icon: 139 },
    ItemDef { id: GOLDEN_HOE, name: "Golden Hoe", icon: 140 },
    ItemDef { id: DIAMOND_HOE, name: "Diamond Hoe", icon: 141 },
    ItemDef { id: WHEAT_SEEDS, name: "Wheat Seeds", icon: 142 },
    // --- Fase 18B (ROADMAP 18B §2) ---
    ItemDef { id: MILK_BUCKET, name: "Milk Bucket", icon: 143 },
    ItemDef { id: CAKE, name: "Cake", icon: 144 },
    // --- Fase 18C (ROADMAP 18C §2; wiki Fishing_Rod/Raw_Fish/
    // Cooked_Fish 2011) --- Iconos 145..147 = rejilla 4×37 EXACTA.
    ItemDef { id: FISHING_ROD, name: "Fishing Rod", icon: 145 },
    ItemDef { id: RAW_FISH, name: "Raw Fish", icon: 146 },
    ItemDef { id: COOKED_FISH, name: "Cooked Fish", icon: 147 },
    // --- Fase 18D (ROADMAP 18D §2; wiki Saddle_2011) --- Icono 148
    // = primera plaza de la fila 38 (ITEM_ICON_ROWS 37→38).
    ItemDef { id: SADDLE, name: "Saddle", icon: 148 },
    // --- Fase 19 (ROADMAP 19 §2; wiki Flower/Pumpkin 2011) ---
    // Iconos 149..153 = primera fila 39 (ITEM_ICON_ROWS 38→39).
    ItemDef { id: PUMPKIN, name: "Pumpkin", icon: 149 },
    ItemDef { id: JACK_O_LANTERN, name: "Jack-O-Lantern", icon: 150 },
    ItemDef { id: ROSE, name: "Rose", icon: 151 },
    ItemDef { id: DANDELION, name: "Dandelion", icon: 152 },
    ItemDef { id: PUMPKIN_SEEDS, name: "Pumpkin Seeds", icon: 153 },
    // --- Fase 20 (ROADMAP 20 §2; wiki Fence/Iron Bars/Glass Pane
    // 2011) --- Iconos 154..156 = fila 40 (ITEM_ICON_ROWS 39→40).
    ItemDef { id: FENCE, name: "Fence", icon: 154 },
    ItemDef { id: IRON_BARS, name: "Iron Bars", icon: 155 },
    ItemDef { id: GLASS_PANE, name: "Glass Pane", icon: 156 },
    // --- Fase 21A (ROADMAP 21A §2; wiki Ladder_2011) --- icono 157.
    ItemDef { id: LADDER, name: "Ladder", icon: 157 },
    // --- Fase 21B (ROADMAP 21B §2; wiki Trapdoor_2011 /
    // Fence_Gate_2011) --- iconos 158/159 (fila 40 — rejilla 4×40=160
    // QUEDA LLENA).
    ItemDef { id: TRAPDOOR, name: "Trapdoor", icon: 158 },
    ItemDef { id: FENCE_GATE, name: "Fence Gate", icon: 159 },
    // --- Fase 22A (ROADMAP 22A §2; wiki Cactus_2011 / Dye_2011) ---
    // iconos 160..174 (filas 41-44 — ITEM_ICON_ROWS 40→44).
    ItemDef { id: CACTUS, name: "Cactus", icon: 160 },
    ItemDef { id: INK_SAC, name: "Ink Sac", icon: 161 },
    ItemDef { id: ROSE_RED, name: "Rose Red", icon: 162 },
    ItemDef { id: CACTUS_GREEN, name: "Cactus Green", icon: 163 },
    ItemDef { id: COCOA_BEANS, name: "Cocoa Beans", icon: 164 },
    ItemDef { id: PURPLE_DYE, name: "Purple Dye", icon: 165 },
    ItemDef { id: CYAN_DYE, name: "Cyan Dye", icon: 166 },
    ItemDef { id: LIGHT_GRAY_DYE, name: "Light Gray Dye", icon: 167 },
    ItemDef { id: GRAY_DYE, name: "Gray Dye", icon: 168 },
    ItemDef { id: PINK_DYE, name: "Pink Dye", icon: 169 },
    ItemDef { id: LIME_DYE, name: "Lime Dye", icon: 170 },
    ItemDef { id: DANDELION_YELLOW, name: "Dandelion Yellow", icon: 171 },
    ItemDef { id: LIGHT_BLUE_DYE, name: "Light Blue Dye", icon: 172 },
    ItemDef { id: MAGENTA_DYE, name: "Magenta Dye", icon: 173 },
    ItemDef { id: ORANGE_DYE, name: "Orange Dye", icon: 174 },
    // Fase 22B (ROADMAP 22B §2; wiki Wool_2011 data 1-15): las 15
    // lanas de colores — iconos 175-189 (mini-swatch del color).
    ItemDef { id: ORANGE_WOOL, name: "Orange Wool", icon: 175 },
    ItemDef { id: MAGENTA_WOOL, name: "Magenta Wool", icon: 176 },
    ItemDef { id: LIGHT_BLUE_WOOL, name: "Light Blue Wool", icon: 177 },
    ItemDef { id: YELLOW_WOOL, name: "Yellow Wool", icon: 178 },
    ItemDef { id: LIME_WOOL, name: "Lime Wool", icon: 179 },
    ItemDef { id: PINK_WOOL, name: "Pink Wool", icon: 180 },
    ItemDef { id: GRAY_WOOL, name: "Gray Wool", icon: 181 },
    ItemDef { id: LIGHT_GRAY_WOOL, name: "Light Gray Wool", icon: 182 },
    ItemDef { id: CYAN_WOOL, name: "Cyan Wool", icon: 183 },
    ItemDef { id: PURPLE_WOOL, name: "Purple Wool", icon: 184 },
    ItemDef { id: BLUE_WOOL, name: "Blue Wool", icon: 185 },
    ItemDef { id: BROWN_WOOL, name: "Brown Wool", icon: 186 },
    ItemDef { id: GREEN_WOOL, name: "Green Wool", icon: 187 },
    ItemDef { id: RED_WOOL, name: "Red Wool", icon: 188 },
    ItemDef { id: BLACK_WOOL, name: "Black Wool", icon: 189 },
    // --- Mejora 2 (pociones 1.0 que faltan; iconos 190-207, rejilla
    // 4×52 = 208 celdas EXACTAS). ---
    ItemDef { id: FERMENTED_SPIDER_EYE, name: "Fermented Spider Eye", icon: 190 },
    ItemDef { id: MAGMA_CREAM, name: "Magma Cream", icon: 191 },
    ItemDef { id: POTION_FIRE_RESISTANCE, name: "Potion of Fire Resistance", icon: 192 },
    ItemDef {
        id: POTION_FIRE_RESISTANCE_EXT,
        name: "Potion of Fire Resistance (Extended)",
        icon: 193,
    },
    ItemDef { id: POTION_WEAKNESS, name: "Potion of Weakness", icon: 194 },
    ItemDef {
        id: POTION_WEAKNESS_EXT,
        name: "Potion of Weakness (Extended)",
        icon: 195,
    },
    ItemDef { id: POTION_SLOWNESS, name: "Potion of Slowness", icon: 196 },
    ItemDef {
        id: POTION_SLOWNESS_EXT,
        name: "Potion of Slowness (Extended)",
        icon: 197,
    },
    ItemDef { id: POTION_HARMING, name: "Potion of Harming", icon: 198 },
    ItemDef { id: POTION_HARMING_II, name: "Potion of Harming II", icon: 199 },
    ItemDef {
        id: SPLASH_FIRE_RESISTANCE,
        name: "Splash Potion of Fire Resistance",
        icon: 200,
    },
    ItemDef {
        id: SPLASH_FIRE_RESISTANCE_EXT,
        name: "Splash Potion of Fire Resistance (Extended)",
        icon: 201,
    },
    ItemDef { id: SPLASH_WEAKNESS, name: "Splash Potion of Weakness", icon: 202 },
    ItemDef {
        id: SPLASH_WEAKNESS_EXT,
        name: "Splash Potion of Weakness (Extended)",
        icon: 203,
    },
    ItemDef { id: SPLASH_SLOWNESS, name: "Splash Potion of Slowness", icon: 204 },
    ItemDef {
        id: SPLASH_SLOWNESS_EXT,
        name: "Splash Potion of Slowness (Extended)",
        icon: 205,
    },
    ItemDef { id: SPLASH_HARMING, name: "Splash Potion of Harming", icon: 206 },
    ItemDef {
        id: SPLASH_HARMING_II,
        name: "Splash Potion of Harming II",
        icon: 207,
    },
    // --- Fase 23 (huecos clásicos de 1.0; iconos 208..225) -----------
    ItemDef { id: CLAY_BALL, name: "Clay", icon: 208 },
    ItemDef { id: BRICK, name: "Brick", icon: 209 },
    ItemDef { id: COOKIE, name: "Cookie", icon: 210 },
    ItemDef { id: COMPASS, name: "Compass", icon: 211 },
    ItemDef { id: CLOCK, name: "Clock", icon: 212 },
    ItemDef { id: SANDSTONE, name: "Sandstone", icon: 213 },
    ItemDef { id: SANDSTONE_SLAB, name: "Sandstone Slab", icon: 214 },
    ItemDef { id: CLAY_BLOCK, name: "Clay Block", icon: 215 },
    ItemDef { id: BRICKS, name: "Bricks", icon: 216 },
    ItemDef { id: BRICK_STAIRS, name: "Brick Stairs", icon: 217 },
    ItemDef { id: BRICK_SLAB, name: "Brick Slab", icon: 218 },
    ItemDef { id: ICE, name: "Ice", icon: 219 },
    ItemDef { id: MYCELIUM, name: "Mycelium", icon: 220 },
    ItemDef { id: SPONGE, name: "Sponge", icon: 221 },
    ItemDef { id: MOSSY_STONE_BRICK, name: "Mossy Stone Brick", icon: 222 },
    ItemDef { id: CRACKED_STONE_BRICK, name: "Cracked Stone Brick", icon: 223 },
    ItemDef { id: TNT, name: "TNT", icon: 224 },
    ItemDef { id: CAULDRON, name: "Cauldron", icon: 225 },
];

/// (id, tipo, material) de cada herramienta (Fase 6).
pub const TOOLS: [(u16, ToolKind, Material); 16] = [
    (WOODEN_PICKAXE, ToolKind::Pickaxe, Material::Wood),
    (WOODEN_AXE, ToolKind::Axe, Material::Wood),
    (WOODEN_SHOVEL, ToolKind::Shovel, Material::Wood),
    (WOODEN_SWORD, ToolKind::Sword, Material::Wood),
    (STONE_PICKAXE, ToolKind::Pickaxe, Material::Stone),
    (STONE_AXE, ToolKind::Axe, Material::Stone),
    (STONE_SHOVEL, ToolKind::Shovel, Material::Stone),
    (STONE_SWORD, ToolKind::Sword, Material::Stone),
    (IRON_PICKAXE, ToolKind::Pickaxe, Material::Iron),
    (IRON_AXE, ToolKind::Axe, Material::Iron),
    (IRON_SHOVEL, ToolKind::Shovel, Material::Iron),
    (IRON_SWORD, ToolKind::Sword, Material::Iron),
    (DIAMOND_PICKAXE, ToolKind::Pickaxe, Material::Diamond),
    (DIAMOND_AXE, ToolKind::Axe, Material::Diamond),
    (DIAMOND_SHOVEL, ToolKind::Shovel, Material::Diamond),
    (DIAMOND_SWORD, ToolKind::Sword, Material::Diamond),
];

/// Información de herramienta de un ítem (None si no es herramienta).
pub fn tool_of(id: u16) -> Option<ToolInfo> {
    TOOLS.iter().find(|(i, _, _)| *i == id).map(|(_, k, m)| ToolInfo { kind: *k, material: *m })
}

/// ¿Es una herramienta? (wiki Tool).
#[inline]
pub fn is_tool(id: u16) -> bool {
    tool_of(id).is_some()
}

/// Alias del consultor de herramienta (nombre en español del módulo).
#[inline]
pub fn tool_info(id: u16) -> Option<ToolInfo> {
    tool_of(id)
}

/// Nombre original del ítem (bloques y no-bloques).
pub fn name(id: u16) -> &'static str {
    if id < FIRST_NON_BLOCK {
        crate::blocks::name(id as u8)
    } else {
        NON_BLOCK_ITEMS_TABLE
            .get((id - FIRST_NON_BLOCK) as usize)
            .map(|d| d.name)
            .unwrap_or("?")
    }
}

/// ¿Este ID de ítem corresponde a un bloque colocable?
/// Fase 18A: BLOCK_COUNT (154) sobrepasa a FIRST_NON_BLOCK (143) — los
/// IDs de bloque 143..153 (agricultura: hierva alta, farmland, trigo)
/// colisionan numéricamente con ítems no-bloque (COAL 143, DIAMOND
/// 144, … STONE_AXE 153). Esos bloques son placeable=false (nunca
/// existen como ítems), así que en el ESPACIO DE ÍTEMS sólo son
/// bloque los IDs < FIRST_NON_BLOCK. Para IDs < 143 el resultado es
/// idéntico al de antes de 18A (los ítems de redstone ≥ 100 siguen
/// siendo is_block=true → to_block los mapea como siempre).
#[inline]
pub fn is_block(id: u16) -> bool {
    id > 0
        && id < FIRST_NON_BLOCK
        && (id as usize) < crate::blocks::BLOCK_COUNT
}

/// Convierte un ID de ítem en ID de bloque (None si no es bloque o es AIR).
/// Fase 12: los componentes de redstone tienen ítems PROPIOS (≥ 100) que se
/// mapean al bloque representativo (el estado fino —nivel de cable,
/// dirección de repetidor, puerta abierta— lo decide `do_place`).
#[inline]
pub fn to_block(id: u16) -> Option<u8> {
    if is_block(id) {
        Some(id as u8)
    } else {
        match id {
            // Fase 18B (ROADMAP 18B §2): el ítem Pastel (287) es la
            // forma de ítem del bloque CAKE (154) — el ID numérico
            // colisiona con STONE_SHOVEL (misma clase que 18A) pero
            // el pastel TIENE forma de ítem propia.
            CAKE => Some(crate::blocks::CAKE),
            // Fase 19 (ROADMAP 19 §2): formas de ítem de los bloques
            // de decoración 155-159 (misma clase de colisión que
            // CAKE — los IDs 292-296 viven en el espacio no-bloque).
            PUMPKIN => Some(crate::blocks::PUMPKIN),
            JACK_O_LANTERN => Some(crate::blocks::JACK_O_LANTERN),
            ROSE => Some(crate::blocks::ROSE),
            DANDELION => Some(crate::blocks::DANDELION),
            // Fase 20 (ROADMAP 20 §2): formas de ítem de las barreras
            // 160-162 (misma clase de colisión numérica — los IDs
            // 297-299 viven en el espacio no-bloque).
            FENCE => Some(crate::blocks::FENCE),
            IRON_BARS => Some(crate::blocks::IRON_BARS),
            GLASS_PANE => Some(crate::blocks::GLASS_PANE),
            // Fase 21A (ROADMAP 21A §2): forma de ítem de la escalera
            // (bloque 163; el ID 300 vive en el espacio no-bloque).
            LADDER => Some(crate::blocks::LADDER),
            // Fase 21B (ROADMAP 21B §2): forma de ítem de la trampilla
            // (164) y el portón de valla (165).
            TRAPDOOR => Some(crate::blocks::TRAPDOOR),
            FENCE_GATE => Some(crate::blocks::FENCE_GATE),
            // Fase 22A (ROADMAP 22A §2): forma de ítem del cactus
            // (bloque 166; el ID 303 vive en el espacio no-bloque).
            CACTUS => Some(crate::blocks::CACTUS),
            // Fase 22B (ROADMAP 22B §2): formas de ítem de las 15
            // lanas de colores (bloques 167-181; los IDs 318-332
            // viven en el espacio no-bloque — offset uniforme +151).
            ORANGE_WOOL => Some(crate::blocks::ORANGE_WOOL),
            MAGENTA_WOOL => Some(crate::blocks::MAGENTA_WOOL),
            LIGHT_BLUE_WOOL => Some(crate::blocks::LIGHT_BLUE_WOOL),
            YELLOW_WOOL => Some(crate::blocks::YELLOW_WOOL),
            LIME_WOOL => Some(crate::blocks::LIME_WOOL),
            PINK_WOOL => Some(crate::blocks::PINK_WOOL),
            GRAY_WOOL => Some(crate::blocks::GRAY_WOOL),
            LIGHT_GRAY_WOOL => Some(crate::blocks::LIGHT_GRAY_WOOL),
            CYAN_WOOL => Some(crate::blocks::CYAN_WOOL),
            PURPLE_WOOL => Some(crate::blocks::PURPLE_WOOL),
            BLUE_WOOL => Some(crate::blocks::BLUE_WOOL),
            BROWN_WOOL => Some(crate::blocks::BROWN_WOOL),
            GREEN_WOOL => Some(crate::blocks::GREEN_WOOL),
            RED_WOOL => Some(crate::blocks::RED_WOOL),
            BLACK_WOOL => Some(crate::blocks::BLACK_WOOL),
            REDSTONE => Some(crate::blocks::wire_id(0)),
            REDSTONE_TORCH => Some(crate::blocks::REDSTONE_TORCH_ON),
            LEVER => Some(crate::blocks::LEVER_OFF),
            STONE_BUTTON => Some(crate::blocks::STONE_BUTTON_UP),
            WOOD_PRESSURE_PLATE => Some(crate::blocks::WOOD_PLATE),
            STONE_PRESSURE_PLATE => Some(crate::blocks::STONE_PLATE),
            WOOD_DOOR => Some(crate::blocks::WOOD_DOOR_CLOSED_BOTTOM),
            REDSTONE_REPEATER => Some(crate::blocks::repeater_id(0, 1, false)),
            // Fase 23: formas de ítem de los bloques 182..196.
            SANDSTONE => Some(crate::blocks::SANDSTONE),
            SANDSTONE_SLAB => Some(crate::blocks::SANDSTONE_SLAB),
            CLAY_BLOCK => Some(crate::blocks::CLAY),
            BRICKS => Some(crate::blocks::BRICKS),
            BRICK_STAIRS => Some(crate::blocks::BRICK_STAIRS),
            BRICK_SLAB => Some(crate::blocks::BRICK_SLAB),
            ICE => Some(crate::blocks::ICE),
            MYCELIUM => Some(crate::blocks::MYCELIUM),
            SPONGE => Some(crate::blocks::SPONGE),
            MOSSY_STONE_BRICK => Some(crate::blocks::MOSSY_STONE_BRICK),
            CRACKED_STONE_BRICK => Some(crate::blocks::CRACKED_STONE_BRICK),
            TNT => Some(crate::blocks::TNT),
            CAULDRON => Some(crate::blocks::CAULDRON),
            _ => None,
        }
    }
}

/// Forma de ítem canónica de un bloque (mejora 1 — clic central en
/// creativo / catálogo). Los bloques con ID de estado (puerta abierta,
/// antorcha de redstone apagada, repetidor, placas, botón, palanca, cable)
/// devuelven su ítem 184..=191; los bloques con forma de ítem especial
/// (pastel, flores, lana de color, valla, escalera de mano…) devuelven ese
/// ítem; el resto de bloques colocables devuelve su propio ID de bloque.
/// `None` para AIRE, bloques técnicos no obtenibles (agua, portal, trigo…)
/// o bloques con estado sin ítem.
pub fn item_for_block(block: u8) -> Option<u16> {
    if block == 0 {
        return None;
    }
    if crate::blocks::is_wire(block) {
        return Some(REDSTONE);
    }
    if crate::blocks::is_rs_torch(block) {
        return Some(REDSTONE_TORCH);
    }
    if crate::blocks::is_lever(block) {
        return Some(LEVER);
    }
    if crate::blocks::is_button(block) {
        return Some(STONE_BUTTON);
    }
    if crate::blocks::is_plate(block) {
        return Some(if block == crate::blocks::WOOD_PLATE {
            WOOD_PRESSURE_PLATE
        } else {
            STONE_PRESSURE_PLATE
        });
    }
    if crate::blocks::is_door(block) {
        return Some(WOOD_DOOR);
    }
    if crate::blocks::is_repeater(block) {
        return Some(REDSTONE_REPEATER);
    }
    // Formas de ítem especiales (IDs no-bloque mapeados con `to_block`).
    for def in NON_BLOCK_ITEMS_TABLE.iter() {
        if to_block(def.id) == Some(block) {
            return Some(def.id);
        }
    }
    // Bloques normales con forma de ítem directa (ID < FIRST_NON_BLOCK).
    if (block as u16) < FIRST_NON_BLOCK
        && is_block(block as u16)
        && crate::blocks::def(block).placeable
    {
        return Some(block as u16);
    }
    None
}

/// ¿El ítem existe (es un bloque válido o un ítem definido)?
pub fn valid(id: u16) -> bool {
    is_block(id) || (FIRST_NON_BLOCK..FIRST_NON_BLOCK + NON_BLOCK_ITEMS as u16).contains(&id)
}

/// Índice del icono en la rejilla de `textures.rs` para ítems NO-bloque.
/// Los bloques se dibujan con su tile del atlas (devuelven None).
pub fn icon_index(id: u16) -> Option<usize> {
    NON_BLOCK_ITEMS_TABLE
        .get((id.checked_sub(FIRST_NON_BLOCK)? ) as usize)
        .map(|d| d.icon)
}

/// Máximo apilable de un ítem: 64, salvo herramientas (1; wiki: no
/// se apilan). Los cubos tampoco se apilan (wiki Bucket 2011:
/// "Stackable: No").
#[inline]
pub fn max_stack(id: u16) -> u8 {
    // Herramientas, tijeras, cubos y vagonetas no se apilan (wiki
    // Shears/Bucket/Minecart: "Stackable: No").
    if is_tool(id)
        || id == SHEARS
        || id == BUCKET
        || id == WATER_BUCKET
        || id == LAVA_BUCKET
        // Fase 18B (wiki Milk_Bucket_2011 «stackable=No» / Cake_2011
        // «Item: No»).
        || id == MILK_BUCKET
        || id == CAKE
        // Fase 18C (wiki Fishing_Rod_2011 «Stackable: No»).
        || id == FISHING_ROD
        // Fase 18D (wiki Saddle_2011 «stackable=No»).
        || id == SADDLE
        || id == MINECART
        || id == MINECART_FURNACE
        || id == MINECART_CHEST
        || id == FLINT_AND_STEEL
        // Fase 18A (wiki Hoe_2011: "stackable=No").
        || is_hoe(id)
        // Fase 16A (wiki Bow 2011: "stackable=No").
        || id == BOW
        // Fase 16B (wiki Armor 2011): las armaduras no se apilan
        // (piezas únicas con durabilidad propia).
        || is_armor(id)
        // Fase 16C (wiki Mushroom_Stew_2011: "stackable=No").
        || id == MUSHROOM_STEW
        // Fase 15B (wiki Potion: "stackable=No"): las bebidas no se
        // apilan. La Glass Bottle NO entra (wiki Glass Bottle:
        // "stackable=Yes (64)"). Fase 15C: las splash tampoco
        // (wiki Splash Potion: "stackable=No").
        || is_potion(id)
        || is_splash_potion(id)
        // Fase 17B (wiki Music_Disc_2011: "stackable = No"): los 11
        // discos de música no se apilan.
        || is_music_disc(id)
    {
        1
    } else if id == ENDER_PEARL {
        // Fase 14A (wiki Ender Pearl): "stackable=Yes (16)" — la única
        // exception al 64 de la época. Fase 16F: la Snowball también
        // (wiki Snowball_2011: "stackable=Yes (16)").
        16
    } else if id == SNOWBALL {
        // Fase 16F (wiki Snowball_2011: "stackable=Yes (16)").
        16
    } else {
        MAX_STACK
    }
}

/// Durabilidad máxima de un ítem (0 si no es herramienta). Las tijeras
/// (Fase 10) también tienen durabilidad: 238 (wiki Shears, Java). El
/// Flint and Steel (Fase 13A) también: 65 usos (wiki Flint and Steel:
/// "durability=65"). El Bow (Fase 16A) también: 385 (wiki Bow 2011:
/// "Since Minecraft RC 1=385").
#[inline]
pub fn max_durability(id: u16) -> u16 {
    if id == SHEARS {
        return 238;
    }
    if id == FLINT_AND_STEEL {
        return 65;
    }
    if id == BOW {
        return BOW_DURABILITY;
    }
    // Fase 18C (wiki Fishing_Rod_2011: «The rod can be cast and
    // reeled in 65 times before it will break»).
    if id == FISHING_ROD {
        return 65;
    }
    // Fase 18A (wiki Hoe_2011): las azadas traen SUS propias
    // durabilidades por material (60/132/251/33/1562) — la página Hoe
    // es específica por herramienta y difiere de la convención
    // Durability_2011 (59/131/250/781) que usa el clon para
    // pico/hacha/pala. Se respeta la fuente específica de cada una.
    let hoe = hoe_durability(id);
    if hoe > 0 {
        return hoe;
    }
    // Fase 16B (wiki Durability 2011): la durabilidad de la armadura
    // depende de la pieza y el material (tabla ARMOR_ITEMS).
    if let Some((_, dur)) = armor_info(id) {
        return dur;
    }
    tool_of(id).map(|t| t.max_durability()).unwrap_or(0)
}

/// Daño cuerpo a cuerpo del ítem en la mano (Fase 10; wiki Sword/Damage,
/// Minecraft 1.0.0). Una ESPADA hace el daño de su material (madera 4,
/// piedra 5, hierro 6, diamante 7); cualquier otra cosa (a mano limpia,
/// pico, hacha, pala, u otros ítems) hace 1 (daño base a mano limpia). Los
/// golpes críticos se omiten en esta fase (decisión documentada: la wiki
/// es inconsistente y los críticos requieren física de caída adicional).
#[inline]
pub fn melee_damage(id: u16) -> i32 {
    match tool_of(id) {
        Some(t) if t.kind == ToolKind::Sword => t.material.attack_damage(),
        _ => 1,
    }
}

/// Resolución de un token de ítem: nombre ("Coal", "coal", "grass_block",
/// "Grass Block", "Wooden Pickaxe"), ID numérico de bloque
/// (0..BLOCK_COUNT) o ID de ítem (>= FIRST_NON_BLOCK). AIR no es un ítem
/// válido.
pub fn parse(tok: &str) -> Option<u16> {
    if let Ok(n) = tok.parse::<u32>() {
        let id = n as u16;
        return if valid(id) && id != crate::blocks::AIR as u16 {
            Some(id)
        } else {
            None
        };
    }
    let norm = crate::ai::normalize_name(tok);
    // Ítems no-bloque por nombre.
    for d in NON_BLOCK_ITEMS_TABLE.iter() {
        if crate::ai::normalize_name(d.name) == norm {
            return Some(d.id);
        }
    }
    // Bloques por nombre. Fase 18A: los bloques con ID ≥ FIRST_NON_BLOCK
    // (agricultura 143..153: hierva alta, farmland, trigo) NO tienen
    // forma de ítem (placeable=false) y su ID colisiona numéricamente
    // con ítems no-bloque (COAL 143, DIAMOND 144, …) → None.
    crate::blocks::BLOCKS
        .iter()
        .position(|d| crate::ai::normalize_name(d.name) == norm)
        .filter(|i| (*i as u16) < FIRST_NON_BLOCK)
        .map(|i| i as u16)
        .filter(|&i| i != crate::blocks::AIR as u16)
}

/// Reglas de drop de un bloque (wiki Drops). `apple_roll` es un float en
/// [0,1) que el llamador genera con su PRNG; la hoja suelta Apple si
/// `apple_roll < 0.005` (1/200, probabilidad de 1.0). `tool` es el tipo de
/// herramienta con la que se rompe (None = a mano): los bloques de piedra
/// y los minerales requieren PICO para soltar su ítem (wiki Stone:
/// "requires a pickaxe"); sin él se rompen pero no sueltan nada. Devuelve
/// `(ítem, cantidad)`; lista vacía = no suelta nada.
pub fn drops_for(block_id: u8, apple_roll: f32, tool: Option<ToolInfo>) -> Vec<(u16, u8)> {
    // Bloques que requieren pico para cosechar (Fase 6; wiki Stone/Ore).
    // Fase 12: la placa de PIEDRA también ("Stone plates can be recovered
    // with a pickaxe", wiki Pressure Plates); la de MADERA no desde
    // Beta 1.6 ("wooden plates do not require a pickaxe").
    let needs_pickaxe = matches!(
        block_id,
        crate::blocks::STONE
            | crate::blocks::COAL_ORE
            | crate::blocks::IRON_ORE
            | crate::blocks::DIAMOND_ORE
            | crate::blocks::GOLD_ORE
            | crate::blocks::FURNACE
            | crate::blocks::STONE_PLATE
            // Fase 13C (wiki Netherrack/Glowstone): tool=wooden pickaxe —
            // "using your hand or a tool other than a pick will drop no
            // material" (netherrack) y glowstone es stone-type desde
            // beta 1.6.6.
            | crate::blocks::NETHERRACK
            | crate::blocks::GLOWSTONE
            // Fase 13D (wiki Nether Fortress): el ladrillo y su valla
            // son bloques de fábrica tipo stone — cosecha con pico.
            | crate::blocks::NETHER_BRICK
            | crate::blocks::NETHER_BRICK_FENCE
            // Fase 14A (wiki Stone Bricks / End Stone): tool=Pickaxe —
            // "End Stone is only successfully mined with a Pickaxe".
            | crate::blocks::STONE_BRICK
            | crate::blocks::END_STONE
            // Fase 14C (wiki Dragon Egg infobox): "tool = Diamond
            // Pickaxe" — la cosecha exige pico (aproximación: cualquier
            // pico, no solo diamante; documentado en ROADMAP 14C).
            | crate::blocks::DRAGON_EGG
            // Fase 15A (wiki Lapis Lazuli Ore): "tool=stone pickaxe" —
            // el clon exige cualquier pico (misma aproximación que el
            // resto de minerales, documentada).
            | crate::blocks::LAPIS_ORE
            // Fase 15B (wiki Brewing Stand): "tool=Wooden Pickaxe" —
            // el clon exige cualquier pico (misma aproximación,
            // documentada). Suelta sí misma (caso genérico).
            | crate::blocks::BREWING_STAND
            // Fase 16E (wiki Slab_2011 infobox: tool=wooden pickaxe +
            // bug documentado "wooden slabs can currently only be
            // collected with a pickaxe" — comparten data con las de
            // piedra, así que el gate aplica a TODAS las losas; y wiki
            // Stairs: stone-type con pico). ROADMAP 16E §7. Cobblestone
            // Stairs NO entra (consistente con COBBLESTONE del clon) y
            // Wooden Stairs tampoco (Trivia: el hacha no acelera —
            // tool None).
            | crate::blocks::STONE_BRICK_STAIRS
            | crate::blocks::NETHER_BRICK_STAIRS
            | crate::blocks::STONE_SLAB
            | crate::blocks::WOOD_SLAB
            | crate::blocks::COBBLE_SLAB
            | crate::blocks::STONE_BRICK_SLAB
            | crate::blocks::STONE_DOUBLE_SLAB
            | crate::blocks::WOOD_DOUBLE_SLAB
            | crate::blocks::COBBLE_DOUBLE_SLAB
            | crate::blocks::STONE_BRICK_DOUBLE_SLAB
            // Fase 20 (wiki Iron_Bars_2011): tool=pickaxe — la
            // cosecha exige pico (convención del clon para bloques de
            // pico: STONE/ORES/NETHER_BRICK...; ROADMAP 20 §3.5).
            | crate::blocks::IRON_BARS
            // Fase 21B (wiki Trapdoor_2011): infobox tool=Pickaxe — la
            // cosecha exige pico (convención del clon; ROADMAP 21B §2).
            | crate::blocks::TRAPDOOR
            // Fase 23: arenisca, ladrillos, sus losas/escaleras, los
            // ladrillos de piedra con musgo/agrietados y el caldero son
            // bloques de pico en 1.0.
            | crate::blocks::SANDSTONE
            | crate::blocks::SANDSTONE_SLAB
            | crate::blocks::SANDSTONE_DOUBLE_SLAB
            | crate::blocks::BRICKS
            | crate::blocks::BRICK_STAIRS
            | crate::blocks::BRICK_SLAB
            | crate::blocks::BRICK_DOUBLE_SLAB
            | crate::blocks::MOSSY_STONE_BRICK
            | crate::blocks::CRACKED_STONE_BRICK
            | crate::blocks::CAULDRON
    );
    if needs_pickaxe {
        let Some(t) = tool else { return Vec::new() };
        if t.kind != ToolKind::Pickaxe {
            return Vec::new();
        }
        // Niveles de pico de Minecraft 1.0: hierro y lapislázuli exigen
        // pico de piedra o mejor; oro y diamante, pico de hierro o mejor.
        // El carbón y el resto de bloques de pico aceptan madera.
        let min_rank = match block_id {
            crate::blocks::IRON_ORE | crate::blocks::LAPIS_ORE => 2,
            crate::blocks::GOLD_ORE | crate::blocks::DIAMOND_ORE => 3,
            _ => 1,
        };
        if t.material.pickaxe_rank() < min_rank {
            return Vec::new();
        }
    }
    // Fase 16F (wiki Snow_2011 rev 202175: "Destroying snow with a
    // shovel yields one snowball ... If it is destroyed with anything
    // other than a shovel, nothing is dropped"; wiki Snow_Block_2011
    // rev 188777: "placed and destroyed with a shovel, yielding 4
    // snowballs" — lectura literal: exige pala). ROADMAP 16F
    // §3.9/§3.10. Primer gate de PALA del clon (el resto son picos).
    let needs_shovel =
        matches!(block_id, crate::blocks::SNOW_LAYER | crate::blocks::SNOW_BLOCK);
    if needs_shovel && tool.map(|t| t.kind) != Some(ToolKind::Shovel) {
        return Vec::new();
    }
    // Fase 11 (wiki Obsidian): SOLO el pico de DIAMANTE cosecha obsidiana
    // ("It can be broken with a non-diamond pickaxe, but this takes 50
    // seconds ... and will not yield a collectible block").
    if block_id == crate::blocks::OBSIDIAN {
        return match tool {
            Some(t) if t.kind == ToolKind::Pickaxe && t.material == Material::Diamond => {
                vec![(crate::blocks::OBSIDIAN as u16, 1)]
            }
            _ => Vec::new(),
        };
    }
    // Fase 12 (wiki Redstone Ore): "drops 4 - 5 piles of Redstone Dust
    // when mined with an Iron Pickaxe or better" — con pico de piedra o a
    // mano se rompe pero NO suelta polvo. `apple_roll` se reutiliza como
    // segundo dado determinista (4 o 5 montones).
    if block_id == crate::blocks::REDSTONE_ORE
        || block_id == crate::blocks::GLOWING_REDSTONE_ORE
    {
        let iron_or_better = matches!(
            tool.map(|t| (t.kind, t.material)),
            Some((ToolKind::Pickaxe, Material::Iron)) | Some((ToolKind::Pickaxe, Material::Diamond))
        );
        if !iron_or_better {
            return Vec::new();
        }
        let count = 4 + u8::from(apple_roll > 0.5);
        return vec![(REDSTONE, count)];
    }
    match block_id {
        crate::blocks::GRASS_BLOCK => vec![(crate::blocks::DIRT as u16, 1)],
        crate::blocks::STONE => vec![(crate::blocks::COBBLESTONE as u16, 1)],
        crate::blocks::COAL_ORE => vec![(COAL, 1)],
        crate::blocks::DIAMOND_ORE => vec![(DIAMOND, 1)],
        crate::blocks::IRON_ORE => vec![(crate::blocks::IRON_ORE as u16, 1)],
        // Fase 15A (wiki Lapis Lazuli Ore): "It drops 4-8 Lapis Lazuli
        // shards" — `apple_roll` se reutiliza como dado determinista
        // (precedente: glowstone 2-4 y redstone 4-5). El pico ya se
        // exige en `needs_pickaxe`.
        crate::blocks::LAPIS_ORE => vec![(LAPIS, 4 + (apple_roll * 5.0) as u8)],
        // Fase 15A (wiki Bookshelf, fix de B1.9pre4): "bookshelves
        // drop 3 books when destroyed". El hacha solo acelera el
        // minado (no se exige para cosechar).
        crate::blocks::BOOKSHELF => vec![(BOOK, 3)],
        // Fase 13A (wiki Gravel): "Gravel has a 10% chance of dropping
        // flint once destroyed. … However, if a gravel block drops
        // flint, it does not additionally drop a gravel block … Flint
        // can be obtained from gravel with any tool". `apple_roll` se
        // reutiliza como dado determinista del sílex (precedente: el
        // mineral de redstone más arriba).
        crate::blocks::GRAVEL => {
            if apple_roll < 0.10 {
                vec![(FLINT, 1)]
            } else {
                vec![(crate::blocks::GRAVEL as u16, 1)]
            }
        }
        crate::blocks::OAK_LEAVES => {
            if apple_roll < 0.005 {
                vec![(APPLE, 1)]
            } else {
                Vec::new()
            }
        }
        crate::blocks::GLASS => Vec::new(), // wiki: el cristal no suelta nada.
        // Fase 13A (wiki Fire): el fuego NO se cosecha ("invimage
        // None"): se apaga al golpearlo y no suelta nada.
        crate::blocks::FIRE => Vec::new(),
        // Fase 13B (wiki Nether Portal): el portal NO se cosecha
        // ("Like Bedrock, portal blocks cannot be broken"); golpearlo
        // lo desactiva y no suelta nada.
        crate::blocks::NETHER_PORTAL => Vec::new(),
        // Fase 13C (wiki Netherrack): suelta el bloque (el pico ya se
        // exige en `needs_pickaxe`).
        crate::blocks::NETHERRACK => vec![(crate::blocks::NETHERRACK as u16, 1)],
        // Fase 13C (wiki Soul Sand): tipo dirt — se cosecha a mano.
        crate::blocks::SOUL_SAND => vec![(crate::blocks::SOUL_SAND as u16, 1)],
        // Fase 13C (wiki Glowstone, beta 1.6.6): "the amount of
        // Glowstone Dust dropped after destroying a Glowstone Block
        // changed from 1 to a range of 2 to 4". `apple_roll` se reutiliza
        // como dado determinista (precedente: grava→sílex y redstone).
        crate::blocks::GLOWSTONE => {
            let count = if apple_roll < 0.34 {
                2
            } else if apple_roll < 0.67 {
                3
            } else {
                4
            };
            vec![(GLOWSTONE_DUST, count)]
        }
        // Fase 13D (wiki Nether Fortress): ladrillo y valla sueltan su
        // bloque (el pico ya se exige en `needs_pickaxe`).
        crate::blocks::NETHER_BRICK => vec![(crate::blocks::NETHER_BRICK as u16, 1)],
        crate::blocks::NETHER_BRICK_FENCE => vec![(crate::blocks::NETHER_BRICK_FENCE as u16, 1)],
        // Fase 13D (wiki Nether Wart): la cosecha depende de la etapa
        // de crecimiento (1 en etapas tempranas, 2–4 en la final) — se
        // resuelve en `do_break` (main.rs) ANTES de llamar a esta
        // función; aquí no se suelta nada para evitar dobles drops.
        crate::blocks::NETHER_WART => Vec::new(),
        // Fase 13D (wiki Monster Spawner): "Spawners do not drop
        // resources when destroyed" — no suelta nada (el silk touch no
        // existe en esta época).
        crate::blocks::MONSTER_SPAWNER => Vec::new(),
        // Fase 14A (wiki Technical blocks § End Portal): el portal del
        // End NO se cosecha (irrompible como el resto de portales); el
        // marco tampoco (irrompible fuera de creativo y NO colocable —
        // "they cannot be placed"; en creativo no suelta nada, igual
        // que bedrock). Stone Brick y End Stone caen por el caso
        // genérico (suelten su bloque) exigiendo pico arriba.
        crate::blocks::END_PORTAL
        | crate::blocks::END_PORTAL_FRAME
        | crate::blocks::END_PORTAL_FRAME_EYE => Vec::new(),
        // --- Fase 16C (wiki Melon_2011 / Huge_Mushroom_2011 /
        // Melon_Seeds_2011 / Mushroom_2011) ---
        // Bloque de melón: "Destroying a melon yields 3-7 melon
        // slices". `apple_roll` se reutiliza como dado determinista
        // (precedente: glowstone 2-4 y lapis 4-8).
        crate::blocks::MELON => vec![(MELON_SLICE, 3 + (apple_roll * 5.0) as u8)],
        // Copas de hongo grande: "may be destroyed by hand to yield
        // 0-2 normal mushrooms" POR BLOQUE, del mismo color del que
        // creció. Distribución documentada (la wiki 2011 no da
        // números): E≈0.3/bloque → ~13.5 por hongo entero, dentro
        // del rango wiki "2-20 por hongo grande". Con 0 champiñones
        // el drop es VACÍO (no `[(item, 0)]`).
        crate::blocks::MUSHROOM_BROWN_CAP => {
            let count = if apple_roll < 0.70 {
                0
            } else if apple_roll < 0.90 {
                1
            } else {
                2
            };
            if count == 0 {
                Vec::new()
            } else {
                vec![(crate::blocks::MUSHROOM_BROWN as u16, count)]
            }
        }
        crate::blocks::MUSHROOM_RED_CAP => {
            let count = if apple_roll < 0.70 {
                0
            } else if apple_roll < 0.90 {
                1
            } else {
                2
            };
            if count == 0 {
                Vec::new()
            } else {
                vec![(crate::blocks::MUSHROOM_RED as u16, count)]
            }
        }
        // Stalk: el ID es COMPARTIDO por ambos colores (el clon no
        // tiene metadata) → al romperse no sabe su color y NO suelta
        // champiñón (desviación documentada, ROADMAP 16C §1/§6). Con
        // Silk Touch sí suelta el bloque (lo resuelve `do_break`).
        crate::blocks::MUSHROOM_STALK => Vec::new(),
        // Tallo de melón: suelta 1 semilla (simplificación documentada;
        // la wiki 2011 no da cantidad).
        crate::blocks::MELON_STEM => vec![(MELON_SEEDS, 1)],
        // --- Fase 19 (decoración; ROADMAP 19 §3.8) --------------------
        // Tallo de calabaza: espejo del de melón — 1 semilla
        // (simplificación documentada; la wiki dice 0-3 al cosechar
        // el tallo maduro).
        crate::blocks::PUMPKIN_STEM => vec![(PUMPKIN_SEEDS, 1)],
        // Flores (wiki Flower_2011: «collected in one hit») y
        // calabaza/Jack-O-Lantern: sueltan SÍ mismos ×1 (las formas
        // de ítem viven en el espacio no-bloque, patrón CAKE 18B).
        crate::blocks::ROSE => vec![(ROSE, 1)],
        crate::blocks::DANDELION => vec![(DANDELION, 1)],
        crate::blocks::PUMPKIN => vec![(PUMPKIN, 1)],
        crate::blocks::JACK_O_LANTERN => vec![(JACK_O_LANTERN, 1)],
        // --- Fase 20 (barreras; ROADMAP 20 §3.5) ----------------------
        // Valla: suelta sí misma ×1 con cualquier herramienta (madera;
        // el pico NO se exige). Barras de hierro: sí misma ×1 pero el
        // gate de pico ya se aplicó arriba (needs_pickaxe). Panel de
        // vidrio: NO suelta nada (wiki Glass_Pane_2011: «Before Beta
        // 1.9 Prerelease 2, glass panes dropped as a resource when
        // destroyed» → desde 1.9pre2/1.0 igual que el vidrio).
        crate::blocks::FENCE => vec![(FENCE, 1)],
        crate::blocks::IRON_BARS => vec![(IRON_BARS, 1)],
        crate::blocks::GLASS_PANE => Vec::new(),
        // --- Fase 21A (escalera; ROADMAP 21A §3.8) ---------------------
        // La escalera suelta sí misma ×1 con CUALQUIER herramienta (a
        // mano también — madera fina, sin gate de pico; el infobox
        // 2011 la lista con tool=Sword pero el clon no tiene espada —
        // desviación §2).
        crate::blocks::LADDER => vec![(LADDER, 1)],
        // --- Fase 21B (interactivos II; ROADMAP 21B §2) -------------
        // La trampilla suelta sí misma ×1 CON PICO (infobox
        // tool=Pickaxe — gate aplicado vía needs_pickaxe más arriba).
        // El portón suelta ×1 con CUALQUIER herramienta (infobox Tool
        // vacío — como la valla 20).
        crate::blocks::TRAPDOOR => vec![(TRAPDOOR, 1)],
        crate::blocks::FENCE_GATE => vec![(FENCE_GATE, 1)],
        // --- Fase 23: drops clásicos ---
        // Arcilla: suelta 4 bolas de arcilla (sin herramienta).
        crate::blocks::CLAY => vec![(CLAY_BALL, 4)],
        // Hielo: no se puede recoger sin Silk Touch (no existe en 1.0);
        // al romperse, `do_break` decide si se convierte en agua.
        crate::blocks::ICE => Vec::new(),
        // Micelio: suelta tierra (como la hierba).
        crate::blocks::MYCELIUM => vec![(crate::blocks::DIRT as u16, 1)],
        // --- Fase 22A (cactus; ROADMAP 22A §2) -----------------------
        // El cactus suelta sí mismo ×1 con CUALQUIER herramienta (a
        // mano también — infobox tool=sword pero el clon no tiene
        // esa categoría, precedente desviación #2 de 21A; el peligro
        // del cactus es el daño por contacto, no la dureza).
        crate::blocks::CACTUS => vec![(CACTUS, 1)],
        // --- Fase 22B (lanas de colores; ROADMAP 22B §2) -------------
        // Cada lana suelta SÍ MISMA ×1 con CUALQUIER herramienta (la
        // blanca ya no tiene gate; las de color tampoco — infobox
        // tool en blanco). CASOS EXPLÍCITOS: el fallback genérico
        // (`_ => vec![(block_id as u16, 1)]`) soltaría el ID de bloque
        // crudo (167-181), que en el espacio de ítems colisiona con
        // ítems definidos (p.ej. 179 = Wheat) o es un hueco inválido.
        crate::blocks::ORANGE_WOOL => vec![(ORANGE_WOOL, 1)],
        crate::blocks::MAGENTA_WOOL => vec![(MAGENTA_WOOL, 1)],
        crate::blocks::LIGHT_BLUE_WOOL => vec![(LIGHT_BLUE_WOOL, 1)],
        crate::blocks::YELLOW_WOOL => vec![(YELLOW_WOOL, 1)],
        crate::blocks::LIME_WOOL => vec![(LIME_WOOL, 1)],
        crate::blocks::PINK_WOOL => vec![(PINK_WOOL, 1)],
        crate::blocks::GRAY_WOOL => vec![(GRAY_WOOL, 1)],
        crate::blocks::LIGHT_GRAY_WOOL => vec![(LIGHT_GRAY_WOOL, 1)],
        crate::blocks::CYAN_WOOL => vec![(CYAN_WOOL, 1)],
        crate::blocks::PURPLE_WOOL => vec![(PURPLE_WOOL, 1)],
        crate::blocks::BLUE_WOOL => vec![(BLUE_WOOL, 1)],
        crate::blocks::BROWN_WOOL => vec![(BROWN_WOOL, 1)],
        crate::blocks::GREEN_WOOL => vec![(GREEN_WOOL, 1)],
        crate::blocks::RED_WOOL => vec![(RED_WOOL, 1)],
        crate::blocks::BLACK_WOOL => vec![(BLACK_WOOL, 1)],
        // --- Fase 18A (agricultura; ROADMAP 18A §3.7) ----------------
        // Hierva alta (wiki Grass_Block_2011: «the tall grass that
        // drops seeds when destroyed»; Wheat_2011: «Seeds ... can be
        // obtained by destroying Tall Grass»). Tasa p=1/10 — VALOR
        // RELLENO documentado (la wiki 2011 no da la tasa).
        crate::blocks::TALL_GRASS => {
            if apple_roll < 0.1 {
                vec![(WHEAT_SEEDS, 1)]
            } else {
                Vec::new()
            }
        }
        // Farmland (wiki Farmland_2011: «If you destroy a farmland
        // block, which can be destroyed without a tool, it will drop
        // dirt»). Sin forma de ítem propia → siempre dirt.
        crate::blocks::FARMLAND_DRY | crate::blocks::FARMLAND_WET => {
            vec![(crate::blocks::DIRT as u16, 1)]
        }
        // Cultivo de trigo MADURO (etapa 7): wiki Wheat_2011: «Harvesting
        // wheat generates 0 to 3 seeds that can be replanted» (media
        // 1.5 → distribución uniforme 0/1/2/3 sobre el roll) + 1 trigo.
        crate::blocks::WHEAT_CROP_7 => {
            let seeds = ((apple_roll * 4.0) as u8).min(3);
            let mut out = vec![(WHEAT, 1u8)];
            if seeds > 0 {
                out.push((WHEAT_SEEDS, seeds));
            }
            out
        }
        // Cultivo INMADURO (etapas 0..6): wiki Wheat_2011: «immature
        // crops will only drop 0-1 seed» — p=1/2 VALOR RELLENO
        // documentado; NO suelta trigo.
        crate::blocks::WHEAT_CROP_0
        | crate::blocks::WHEAT_CROP_1
        | crate::blocks::WHEAT_CROP_2
        | crate::blocks::WHEAT_CROP_3
        | crate::blocks::WHEAT_CROP_4
        | crate::blocks::WHEAT_CROP_5
        | crate::blocks::WHEAT_CROP_6 => {
            if apple_roll < 0.5 {
                vec![(WHEAT_SEEDS, 1)]
            } else {
                Vec::new()
            }
        }
        // Pastel (ROADMAP 18B §5; wiki Cake_2011: «Breaking the cake
        // block or the block underneath it will destroy the cake and
        // not return anything»): NO suelta nada en NINGÚN estado de
        // porciones — ni siquiera con Silk Touch (el check de silk de
        // do_break exige base no vacía, así que también queda cubierto).
        crate::blocks::CAKE => Vec::new(),
        crate::blocks::AIR | crate::blocks::BEDROCK => Vec::new(),
        // Fase 12 (redstone): los componentes sueltan su ÍTEM (no el bloque
        // con estado): el cable suelta Polvo de Redstone reutilizable
        // (wiki Redstone Wire: "it will drop out reusable redstone dust").
        id if crate::blocks::is_wire(id) => vec![(REDSTONE, 1)],
        id if crate::blocks::is_rs_torch(id) => vec![(REDSTONE_TORCH, 1)],
        id if crate::blocks::is_lever(id) => vec![(LEVER, 1)],
        id if crate::blocks::is_button(id) => vec![(STONE_BUTTON, 1)],
        id if id == crate::blocks::WOOD_PLATE => vec![(WOOD_PRESSURE_PLATE, 1)],
        id if id == crate::blocks::STONE_PLATE => vec![(STONE_PRESSURE_PLATE, 1)],
        id if crate::blocks::is_door(id) => vec![(WOOD_DOOR, 1)],
        id if crate::blocks::is_repeater(id) => vec![(REDSTONE_REPEATER, 1)],
        // Fase 16E (wiki Slab_2011): "all double slabs yield 2 of
        // their respective single slabs when broken" — la losa doble
        // suelta 2 losas simples del MISMO material (offset −4:
        // 136↔132…). El pico ya se exige en `needs_pickaxe`. (La
        // excepción TNT no aplica: el clon no tiene TNT.) Las
        // escaleras y losas simples caen por el caso genérico
        // (suelten su bloque — wiki Stairs History: "In Beta 1.9pre6,
        // Stair blocks drop themselves instead of their type block").
        id if crate::blocks::is_slab_double(id) => {
            let single = crate::blocks::slab_single_of(id).unwrap_or(id);
            // Fase 23: las losas nuevas (183/188) tienen forma de ítem
            // en el espacio no-bloque; las antiguas conservan su ID.
            let item = item_for_block(single).unwrap_or(single as u16);
            vec![(item, 2)]
        }
        // Fase 16F (wiki Snow_2011 / Snow_Block_2011): la capa suelta
        // 1 Snowball y el bloque de nieve 4 Snowballs ("destroyed
        // with a shovel, yielding 4 snowballs"). La pala ya se exige
        // en `needs_shovel` (arriba).
        crate::blocks::SNOW_LAYER => vec![(SNOWBALL, 1)],
        crate::blocks::SNOW_BLOCK => vec![(SNOWBALL, 4)],
        // Fase 23: los bloques con ID >= FIRST_NON_BLOCK (arenisca,
        // ladrillos, esponja, TNT, caldero…) sueltan su forma de ítem.
        _ => {
            let item = item_for_block(block_id).unwrap_or(block_id as u16);
            vec![(item, 1)]
        } // el resto suelta el bloque que es.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_items_match_block_ids() {
        assert!(is_block(crate::blocks::STONE as u16));
        assert!(is_block(crate::blocks::DIAMOND_ORE as u16));
        assert!(!is_block(0), "AIR nunca es ítem");
        assert!(!is_block(COAL));
        assert_eq!(to_block(crate::blocks::DIRT as u16), Some(crate::blocks::DIRT));
        assert_eq!(to_block(COAL), None);
        assert_eq!(to_block(0), None);
    }

    #[test]
    fn names_are_original_minecraft_names() {
        assert_eq!(name(crate::blocks::GRASS_BLOCK as u16), "Grass Block");
        assert_eq!(name(COAL), "Coal");
        assert_eq!(name(DIAMOND), "Diamond");
        assert_eq!(name(APPLE), "Apple");
        assert_eq!(name(STICK), "Stick");
        assert_eq!(name(IRON_INGOT), "Iron Ingot");
        // Fase 6: nombres de herramientas.
        assert_eq!(name(WOODEN_PICKAXE), "Wooden Pickaxe");
        assert_eq!(name(DIAMOND_SWORD), "Diamond Sword");
        assert_eq!(name(STONE_SHOVEL), "Stone Shovel");
        assert_eq!(name(9999), "?");
    }

    #[test]
    fn tool_table_and_durability() {
        // 16 herramientas: 4 materiales × 4 tipos.
        assert_eq!(TOOLS.len(), 16);
        assert_eq!(tool_of(WOODEN_PICKAXE), Some(ToolInfo { kind: ToolKind::Pickaxe, material: Material::Wood }));
        assert_eq!(tool_of(DIAMOND_SWORD), Some(ToolInfo { kind: ToolKind::Sword, material: Material::Diamond }));
        assert_eq!(tool_of(STICK), None, "los palos no son herramienta");
        assert_eq!(tool_of(IRON_INGOT), None);
        assert!(is_tool(IRON_AXE));
        // Durabilidad por material (wiki Durability).
        assert_eq!(Material::Wood.max_durability(), 59);
        assert_eq!(Material::Stone.max_durability(), 131);
        assert_eq!(Material::Iron.max_durability(), 250);
        assert_eq!(Material::Diamond.max_durability(), 781);
        assert_eq!(max_durability(WOODEN_PICKAXE), 59);
        assert_eq!(max_durability(STONE_PICKAXE), 131);
        assert_eq!(max_durability(IRON_SHOVEL), 250);
        assert_eq!(max_durability(DIAMOND_AXE), 781);
        assert_eq!(max_durability(COAL), 0, "los ítems normales no tienen durabilidad");
        // Velocidades por material (crecientes).
        assert!(Material::Wood.speed() < Material::Stone.speed());
        assert!(Material::Stone.speed() < Material::Iron.speed());
        assert!(Material::Iron.speed() < Material::Diamond.speed());
        // Las espadas no minan (categoría None).
        assert_eq!(ToolKind::Sword.category(), None);
        assert_eq!(ToolKind::Pickaxe.category(), Some(ToolCategory::Pickaxe));
        // Los nombres completos salen de la tabla de ítems.
        assert_eq!(name(IRON_AXE), "Iron Axe");
    }

    #[test]
    fn tools_do_not_stack() {
        assert_eq!(max_stack(WOODEN_PICKAXE), 1);
        assert_eq!(max_stack(DIAMOND_SWORD), 1);
        assert_eq!(max_stack(COAL), 64);
        assert_eq!(max_stack(crate::blocks::STONE as u16), 64);
    }

    fn pick() -> ToolInfo {
        ToolInfo { kind: ToolKind::Pickaxe, material: Material::Wood }
    }
    fn pick_mat(m: Material) -> ToolInfo {
        ToolInfo { kind: ToolKind::Pickaxe, material: m }
    }
    fn axe() -> ToolInfo {
        ToolInfo { kind: ToolKind::Axe, material: Material::Wood }
    }

    #[test]
    fn drop_rules_match_wiki_1_0() {
        // Grass Block -> Dirt (a mano vale).
        assert_eq!(drops_for(crate::blocks::GRASS_BLOCK, 0.9, None), vec![(crate::blocks::DIRT as u16, 1)]);
        // Stone -> Cobblestone SÓLO con pico (wiki Stone).
        assert!(drops_for(crate::blocks::STONE, 0.9, None).is_empty());
        assert!(drops_for(crate::blocks::STONE, 0.9, Some(axe())).is_empty());
        assert_eq!(drops_for(crate::blocks::STONE, 0.9, Some(pick())), vec![(crate::blocks::COBBLESTONE as u16, 1)]);
        // Minerales: carbón y diamante como ítems; hierro como bloque;
        // todos requieren pico y los minerales exigen el nivel de 1.0.
        assert!(drops_for(crate::blocks::COAL_ORE, 0.9, None).is_empty());
        assert_eq!(drops_for(crate::blocks::COAL_ORE, 0.9, Some(pick())), vec![(COAL, 1)]);
        assert!(drops_for(crate::blocks::IRON_ORE, 0.9, Some(pick())).is_empty());
        assert_eq!(drops_for(crate::blocks::IRON_ORE, 0.9, Some(pick_mat(Material::Stone))), vec![(crate::blocks::IRON_ORE as u16, 1)]);
        assert!(drops_for(crate::blocks::GOLD_ORE, 0.9, Some(pick_mat(Material::Stone))).is_empty());
        assert_eq!(drops_for(crate::blocks::GOLD_ORE, 0.9, Some(pick_mat(Material::Iron))), vec![(crate::blocks::GOLD_ORE as u16, 1)]);
        assert!(drops_for(crate::blocks::DIAMOND_ORE, 0.9, Some(pick())).is_empty());
        assert!(drops_for(crate::blocks::DIAMOND_ORE, 0.9, Some(pick_mat(Material::Stone))).is_empty());
        assert_eq!(drops_for(crate::blocks::DIAMOND_ORE, 0.9, Some(pick_mat(Material::Iron))), vec![(DIAMOND, 1)]);
        assert!(drops_for(crate::blocks::LAPIS_ORE, 0.0, Some(pick())).is_empty());
        assert_eq!(drops_for(crate::blocks::LAPIS_ORE, 0.0, Some(pick_mat(Material::Stone))), vec![(LAPIS, 4)]);
        // Horno: también requiere pico (bloque de piedra).
        assert!(drops_for(crate::blocks::FURNACE, 0.9, None).is_empty());
        assert_eq!(drops_for(crate::blocks::FURNACE, 0.9, Some(pick())), vec![(crate::blocks::FURNACE as u16, 1)]);
        // Fase 11 (wiki Obsidian): SOLO el pico de diamante cosecha.
        assert!(drops_for(crate::blocks::OBSIDIAN, 0.9, None).is_empty());
        assert!(drops_for(crate::blocks::OBSIDIAN, 0.9, Some(pick())).is_empty());
        assert!(drops_for(crate::blocks::OBSIDIAN, 0.9, Some(pick_mat(Material::Iron))).is_empty());
        assert_eq!(drops_for(crate::blocks::OBSIDIAN, 0.9, Some(pick_mat(Material::Diamond))), vec![(crate::blocks::OBSIDIAN as u16, 1)]);
        // Cristal: nada (sin Silk Touch).
        assert!(drops_for(crate::blocks::GLASS, 0.0, None).is_empty());
        // Hojas: apple solo con probabilidad 1/200.
        assert!(drops_for(crate::blocks::OAK_LEAVES, 0.004, None).contains(&(APPLE, 1)));
        assert!(drops_for(crate::blocks::OAK_LEAVES, 0.005, None).is_empty());
        assert!(drops_for(crate::blocks::OAK_LEAVES, 0.5, None).is_empty());
        // El resto suelta el bloque que es (sin requisito de herramienta).
        assert_eq!(drops_for(crate::blocks::OAK_PLANKS, 0.9, None), vec![(crate::blocks::OAK_PLANKS as u16, 1)]);
        assert_eq!(drops_for(crate::blocks::COBBLESTONE, 0.9, None), vec![(crate::blocks::COBBLESTONE as u16, 1)]);
        assert!(drops_for(crate::blocks::AIR, 0.9, None).is_empty());
        assert!(drops_for(crate::blocks::BEDROCK, 0.9, None).is_empty());
    }

    #[test]
    fn fase13_gravel_drops_flint_and_fire_drops_nothing() {
        // Wiki Gravel: la grava suelta SÍLEX con un 10% de probabilidad;
        // si suelta sílex NO suelta grava ("it does not additionally drop
        // a gravel block"); vale cualquier herramienta. `apple_roll` es
        // el dado determinista (< 0.10 -> sílex).
        assert_eq!(
            drops_for(crate::blocks::GRAVEL, 0.05, None),
            vec![(FLINT, 1)],
            "dado < 0.10 -> sílex"
        );
        assert_eq!(
            drops_for(crate::blocks::GRAVEL, 0.099, None),
            vec![(FLINT, 1)]
        );
        assert_eq!(
            drops_for(crate::blocks::GRAVEL, 0.10, None),
            vec![(crate::blocks::GRAVEL as u16, 1)],
            "dado >= 0.10 -> grava"
        );
        assert_eq!(
            drops_for(crate::blocks::GRAVEL, 0.9, Some(axe())),
            vec![(crate::blocks::GRAVEL as u16, 1)],
            "cualquier herramienta vale"
        );
        assert_eq!(
            drops_for(crate::blocks::GRAVEL, 0.01, Some(pick())),
            vec![(FLINT, 1)],
            "el pico también puede dar sílex"
        );
        // Wiki Fire: el fuego no se cosecha (se apaga al golpearlo).
        assert!(drops_for(crate::blocks::FIRE, 0.0, None).is_empty());
        assert!(drops_for(crate::blocks::FIRE, 0.0, Some(pick())).is_empty());
    }

    #[test]
    fn fase13_flint_and_steel_stats() {
        // Wiki Flint and Steel: "Stackable: No", durabilidad 65 usos.
        assert_eq!(max_stack(FLINT), MAX_STACK, "el sílex se apila");
        assert_eq!(max_stack(FLINT_AND_STEEL), 1, "el FAS no se apila");
        assert_eq!(max_durability(FLINT_AND_STEEL), 65);
        assert_eq!(max_durability(FLINT), 0, "el sílex no tiene durabilidad");
        // El FAS NO es una herramienta de rotura (wiki: "as it is not a
        // block-breaking tool, it can be used without damage to break
        // blocks using left-click"); su durabilidad solo la gasta la
        // colocación de fuego (main::use_flint_and_steel -> damage_tool).
        assert!(!is_tool(FLINT_AND_STEEL));
        assert!(tool_of(FLINT_AND_STEEL).is_none());
    }

    #[test]
    fn parse_items_by_name_and_id() {
        assert_eq!(parse("Coal"), Some(COAL));
        assert_eq!(parse("coal"), Some(COAL));
        assert_eq!(parse("diamond"), Some(DIAMOND));
        assert_eq!(parse("Stick"), Some(STICK));
        assert_eq!(parse("Grass Block"), Some(crate::blocks::GRASS_BLOCK as u16));
        assert_eq!(parse("grass_block"), Some(crate::blocks::GRASS_BLOCK as u16));
        assert_eq!(parse("3"), Some(crate::blocks::DIRT as u16));
        assert_eq!(parse(&COAL.to_string()), Some(COAL));
        // Fase 6: herramientas por nombre.
        assert_eq!(parse("Wooden Pickaxe"), Some(WOODEN_PICKAXE));
        assert_eq!(parse("wooden_pickaxe"), Some(WOODEN_PICKAXE));
        assert_eq!(parse("diamond sword"), Some(DIAMOND_SWORD));
        assert_eq!(parse("Iron Ingot"), Some(IRON_INGOT));
        // Fase 13A: los IDs numéricos de ítems no-bloque se desplazaron
        // +16 (FIRST_NON_BLOCK = 128, Fase 14A). Fase 16E: +12 más
        // (FIRST_NON_BLOCK = 140). Fase 17B: +1 más (el Jukebox ocupa
        // el ID de bloque 142; FIRST_NON_BLOCK = 143): Wood Pickaxe es
        // la 148.
        assert_eq!(parse("148"), Some(WOODEN_PICKAXE));
        // Fase 9: comida por nombre.
        assert_eq!(parse("Bread"), Some(BREAD));
        assert_eq!(parse("raw_porkchop"), Some(RAW_PORKCHOP));
        assert_eq!(parse("Cooked Chicken"), Some(COOKED_CHICKEN));
        assert_eq!(parse("Rotten Flesh"), Some(ROTTEN_FLESH));
        assert_eq!(parse("171"), Some(ROTTEN_FLESH));
        // Fase 10: drops de mobs y cría por nombre.
        assert_eq!(parse("String"), Some(STRING));
        assert_eq!(parse("gunpowder"), Some(GUNPOWDER));
        assert_eq!(parse("Wheat"), Some(WHEAT));
        assert_eq!(parse("Shears"), Some(SHEARS));
        assert_eq!(parse("180"), Some(SHEARS));
        // Fase 15B: el Spider Eye SÍ existe en 1.0 (wiki Spider:
        // "after 1.9pre2: Spider Eye (0-1) on death" — 1.9pre2 es
        // ANTERIOR a 1.0); se suelta solo si murió por el jugador.
        assert_eq!(parse("Spider Eye"), Some(SPIDER_EYE));
        assert_eq!(parse("spider_eye"), Some(SPIDER_EYE));
        assert_eq!(parse("211"), Some(SPIDER_EYE));
        // Inválidos.
        assert_eq!(parse("0"), None); // AIR no es ítem.
        assert_eq!(parse("mystery"), None);
        assert_eq!(parse(""), None);
        // Fase 11: los cubos son ítems (BUCKET=150, WATER_BUCKET=151,
        // LAVA_BUCKET=168). Fase 12: el polvo de redstone es 169.
        assert_eq!(parse("Bucket"), Some(BUCKET));
        assert_eq!(parse("181"), Some(BUCKET));
        assert_eq!(parse("Water Bucket"), Some(WATER_BUCKET));
        assert_eq!(parse("183"), Some(LAVA_BUCKET));
        assert_eq!(parse("Redstone"), Some(REDSTONE));
        assert_eq!(parse("redstone_torch"), Some(REDSTONE_TORCH));
        assert_eq!(parse("191"), Some(REDSTONE_REPEATER));
        // Fase 12B: los raíles SON bloques (97..=99, ítems de bloque);
        // Fase 13A: los ítems no-bloque llegan hasta 166 (vagoneta,
        // vagoneta con horno, lingote de oro, vagoneta con cofre — Fase
        // 12C — y sílex / sílex y acero — Fase 13A).
        assert_eq!(parse("97"), Some(crate::blocks::RAIL as u16));
        assert_eq!(parse("Rail"), Some(crate::blocks::RAIL as u16));
        assert_eq!(parse("Minecart"), Some(MINECART));
        assert_eq!(parse("minecart"), Some(MINECART));
        assert_eq!(parse("192"), Some(MINECART));
        assert_eq!(parse("Minecart with Furnace"), Some(MINECART_FURNACE));
        assert_eq!(parse("193"), Some(MINECART_FURNACE));
        assert_eq!(parse("Gold Ingot"), Some(GOLD_INGOT));
        assert_eq!(parse("gold_ingot"), Some(GOLD_INGOT));
        assert_eq!(parse("194"), Some(GOLD_INGOT));
        // Fase 12C: vagoneta con cofre (wiki Minecart with Chest).
        assert_eq!(parse("Minecart with Chest"), Some(MINECART_CHEST));
        assert_eq!(parse("minecart_with_chest"), Some(MINECART_CHEST));
        assert_eq!(parse("195"), Some(MINECART_CHEST));
        // Fase 13A: sílex y sílex y acero (wiki Gravel / Flint and Steel).
        assert_eq!(parse("Flint"), Some(FLINT));
        assert_eq!(parse("flint"), Some(FLINT));
        assert_eq!(parse("196"), Some(FLINT));
        assert_eq!(parse("Flint and Steel"), Some(FLINT_AND_STEEL));
        assert_eq!(parse("flint_and_steel"), Some(FLINT_AND_STEEL));
        assert_eq!(parse("197"), Some(FLINT_AND_STEEL));
        // Fase 13C: el polvo de glowstone ocupa el 167.
        assert_eq!(parse("198"), Some(GLOWSTONE_DUST));
        // Fase 13D: lágrima de Ghast 168, vara de Blaze 169 y pepita
        // de oro 186 (wiki Ghast/Blaze/Gold Nugget).
        assert_eq!(parse("Ghast Tear"), Some(GHAST_TEAR));
        assert_eq!(parse("199"), Some(GHAST_TEAR));
        assert_eq!(parse("Blaze Rod"), Some(BLAZE_ROD));
        assert_eq!(parse("200"), Some(BLAZE_ROD));
        assert_eq!(parse("Gold Nugget"), Some(GOLD_NUGGET));
        assert_eq!(parse("201"), Some(GOLD_NUGGET));
        // Fase 15A: lapis lazuli 190, papel 191, libro 192, azúcar 193.
        assert_eq!(parse("Lapis Lazuli"), Some(LAPIS));
        assert_eq!(parse("205"), Some(LAPIS));
        assert_eq!(parse("Paper"), Some(PAPER));
        assert_eq!(parse("206"), Some(PAPER));
        assert_eq!(parse("Book"), Some(BOOK));
        assert_eq!(parse("207"), Some(BOOK));
        assert_eq!(parse("Sugar"), Some(SUGAR));
        assert_eq!(parse("208"), Some(SUGAR));
        // Fase 15B: botella de cristal 194, botella de agua 195, ojo
        // de araña 196 y las 15 bebidas (197-199 bases + 200-211 con
        // efecto). El hueco siguiente es el 212.
        assert_eq!(parse("Glass Bottle"), Some(GLASS_BOTTLE));
        assert_eq!(parse("glass_bottle"), Some(GLASS_BOTTLE));
        assert_eq!(parse("209"), Some(GLASS_BOTTLE));
        assert_eq!(parse("Water Bottle"), Some(WATER_BOTTLE));
        assert_eq!(parse("210"), Some(WATER_BOTTLE));
        assert_eq!(parse("Awkward Potion"), Some(POTION_AWKWARD));
        assert_eq!(parse("212"), Some(POTION_AWKWARD));
        assert_eq!(parse("Potion of Swiftness"), Some(POTION_SWIFTNESS));
        assert_eq!(parse("potion_of_swiftness"), Some(POTION_SWIFTNESS));
        assert_eq!(parse("215"), Some(POTION_SWIFTNESS));
        assert_eq!(parse("Potion of Strength II"), Some(POTION_STRENGTH_II));
        assert_eq!(parse("226"), Some(POTION_STRENGTH_II));
        // Fase 15C: las 15 splash (212-226). Fase 16A: el Bow es 227;
        // el hueco siguiente es 228.
        assert_eq!(parse("Splash Awkward Potion"), Some(SPLASH_AWKWARD));
        assert_eq!(parse("splash_awkward_potion"), Some(SPLASH_AWKWARD));
        assert_eq!(parse("227"), Some(SPLASH_AWKWARD));
        assert_eq!(parse("Splash Potion of Swiftness (Extended)"), Some(SPLASH_SWIFTNESS_EXT));
        assert_eq!(parse("241"), Some(SPLASH_STRENGTH_II));
        assert_eq!(parse("Bow"), Some(BOW));
        assert_eq!(parse("bow"), Some(BOW));
        assert_eq!(parse("242"), Some(BOW));
        // Fase 16B: las 16 armaduras ocupan 228-243.
        assert_eq!(parse("Leather Cap"), Some(LEATHER_CAP));
        assert_eq!(parse("leather_cap"), Some(LEATHER_CAP));
        assert_eq!(parse("243"), Some(LEATHER_CAP));
        assert_eq!(parse("Diamond Boots"), Some(DIAMOND_BOOTS));
        assert_eq!(parse("258"), Some(DIAMOND_BOOTS));
        // Fase 16C: la Poción de Curación es la 244. Fase 16D: la
        // Slimeball es la 252; el hueco siguiente es 253. Fase 16E:
        // todo +12 (FIRST_NON_BLOCK 128 -> 140): Curación 256,
        // Slimeball 264 y el hueco siguiente es 265. Fase 16F: todo
        // +2 (FIRST_NON_BLOCK 142): Curación 258, Slimeball 266,
        // Snowball 268; los 11 discos de música (17B) son 269..279 y
        // el hueco siguiente es 280.
        assert_eq!(parse("Potion of Healing"), Some(POTION_HEALING));
        assert_eq!(parse("259"), Some(POTION_HEALING));
        assert_eq!(parse("267"), Some(SLIMEBALL));
        assert_eq!(parse("Snowball"), Some(SNOWBALL));
        assert_eq!(parse("268"), Some(SNOWBALL));
        // Fase 17B: discos de música por nombre y por ID.
        assert_eq!(parse("Music Disc 13"), Some(DISC_13));
        assert_eq!(parse("music_disc_cat"), Some(DISC_CAT));
        assert_eq!(parse("269"), Some(DISC_13));
        assert_eq!(parse("279"), Some(DISC_11));
        // Fase 18A: azadas y semillas (280..285) parsean; el hueco
        // siguiente es 286. Los bloques de agricultura (143..153, sin
        // forma de ítem) NO parsean por nombre — su ID colisionaría
        // con ítems no-bloque (guard en parse()).
        assert_eq!(parse("280"), Some(WOODEN_HOE));
        assert_eq!(parse("Wooden Hoe"), Some(WOODEN_HOE));
        assert_eq!(parse("wooden_hoe"), Some(WOODEN_HOE));
        assert_eq!(parse("Diamond Hoe"), Some(DIAMOND_HOE));
        assert_eq!(parse("284"), Some(DIAMOND_HOE));
        assert_eq!(parse("Wheat Seeds"), Some(WHEAT_SEEDS));
        assert_eq!(parse("wheat_seeds"), Some(WHEAT_SEEDS));
        assert_eq!(parse("285"), Some(WHEAT_SEEDS));
        // Fase 18B: cubo de leche (286) y pastel (287) en uso;
        // Fase 18C: caña (288), pescado crudo (289) y cocido (290)
        // en uso; Fase 18D: silla (291) en uso; 292 libre.
        assert_eq!(parse("Milk Bucket"), Some(MILK_BUCKET));
        assert_eq!(parse("Cake"), Some(CAKE));
        assert_eq!(parse("286"), Some(MILK_BUCKET));
        assert_eq!(parse("287"), Some(CAKE));
        assert_eq!(parse("Fishing Rod"), Some(FISHING_ROD));
        assert_eq!(parse("Raw Fish"), Some(RAW_FISH));
        assert_eq!(parse("Cooked Fish"), Some(COOKED_FISH));
        assert_eq!(parse("288"), Some(FISHING_ROD));
        assert_eq!(parse("289"), Some(RAW_FISH));
        assert_eq!(parse("290"), Some(COOKED_FISH));
        assert_eq!(parse("Saddle"), Some(SADDLE));
        assert_eq!(parse("291"), Some(SADDLE));
        // Fase 19: decoración 292..296 (los nombres con guiones se
        // normalizan: «Jack-O-Lantern» = jackolantern).
        assert_eq!(parse("Pumpkin"), Some(PUMPKIN));
        assert_eq!(parse("292"), Some(PUMPKIN));
        assert_eq!(parse("Jack-O-Lantern"), Some(JACK_O_LANTERN));
        assert_eq!(parse("293"), Some(JACK_O_LANTERN));
        assert_eq!(parse("Rose"), Some(ROSE));
        assert_eq!(parse("294"), Some(ROSE));
        assert_eq!(parse("Dandelion"), Some(DANDELION));
        assert_eq!(parse("295"), Some(DANDELION));
        assert_eq!(parse("Pumpkin Seeds"), Some(PUMPKIN_SEEDS));
        assert_eq!(parse("296"), Some(PUMPKIN_SEEDS));
        // Fase 20: barreras 297..299.
        assert_eq!(parse("Fence"), Some(FENCE));
        assert_eq!(parse("297"), Some(FENCE));
        assert_eq!(parse("Iron Bars"), Some(IRON_BARS));
        assert_eq!(parse("298"), Some(IRON_BARS));
        assert_eq!(parse("Glass Pane"), Some(GLASS_PANE));
        assert_eq!(parse("299"), Some(GLASS_PANE));
        // Fase 21A: escalera 300. Fase 21B: trampilla 301 + portón 302.
        assert_eq!(parse("Ladder"), Some(LADDER));
        assert_eq!(parse("300"), Some(LADDER));
        assert_eq!(parse("Trapdoor"), Some(TRAPDOOR));
        assert_eq!(parse("301"), Some(TRAPDOOR));
        assert_eq!(parse("Fence Gate"), Some(FENCE_GATE));
        assert_eq!(parse("302"), Some(FENCE_GATE));
        // Fase 22A: cactus 303 + 14 tintes 304..317.
        assert_eq!(parse("Cactus"), Some(CACTUS));
        assert_eq!(parse("303"), Some(CACTUS));
        assert_eq!(parse("Ink Sac"), Some(INK_SAC));
        assert_eq!(parse("304"), Some(INK_SAC));
        assert_eq!(parse("Orange Dye"), Some(ORANGE_DYE));
        assert_eq!(parse("317"), Some(ORANGE_DYE));
        // Fase 22B: las 15 lanas de colores 318..332.
        assert_eq!(parse("Orange Wool"), Some(ORANGE_WOOL));
        assert_eq!(parse("318"), Some(ORANGE_WOOL));
        assert_eq!(parse("Black Wool"), Some(BLACK_WOOL));
        assert_eq!(parse("332"), Some(BLACK_WOOL));
        assert_eq!(parse("333"), Some(FERMENTED_SPIDER_EYE));
        assert_eq!(parse("350"), Some(SPLASH_HARMING_II));
        // Fase 23: 351..368 (Clay, Cookie, Compass, Clock, bloques nuevos).
        assert_eq!(parse("Clay"), Some(CLAY_BALL));
        assert_eq!(parse("351"), Some(CLAY_BALL));
        assert_eq!(parse("Cookie"), Some(COOKIE));
        assert_eq!(parse("368"), Some(CAULDRON));
        assert_eq!(parse("369"), None);
        assert_eq!(parse("Tall Grass"), None);
        assert_eq!(parse("Farmland"), None);
    }

    #[test]
    fn fase15c_splash_item_properties() {
        // Wiki Splash Potion: "stackable=No" (igual que las bebidas);
        // IDs 212-226 -> 224-238 tras el shift +12 de la 16E ->
        // 226-240 tras el +2 de la 16F -> 227-241 tras el +1 de 17B;
        // iconos 84-98 (rejilla 4x25). Fase 16C añadió la 16ª splash
        // (Curación, 245 -> 257 -> 259 -> 260 en 17B) AL FINAL.
        assert_eq!(SPLASH_ITEMS.len(), 24);
        for (i, &id) in SPLASH_ITEMS.iter().take(15).enumerate() {
            assert_eq!(id, 227 + i as u16, "posición {} = {}", i, id);
            assert!(valid(id), "splash {} no es válida", id);
            assert_eq!(max_stack(id), 1, "{}", name(id));
            assert!(is_splash_potion(id), "{}", name(id));
            // Iconos consecutivos 84..98.
            assert_eq!(icon_index(id), Some(84 + i));
        }
        // La splash de Curación (16C): ID 245, icono 117, stack 1.
        assert_eq!(SPLASH_ITEMS[15], SPLASH_HEALING);
        assert!(valid(SPLASH_HEALING));
        assert_eq!(max_stack(SPLASH_HEALING), 1);
        assert!(is_splash_potion(SPLASH_HEALING));
        assert_eq!(icon_index(SPLASH_HEALING), Some(117));
        assert_eq!(name(SPLASH_HEALING), "Splash Potion of Healing");
        // Mejora 2: 8 splash nuevas (343..350, iconos 200..207) al final.
        for (i, &id) in SPLASH_ITEMS.iter().skip(16).enumerate() {
            assert_eq!(id, 343 + i as u16);
            assert!(valid(id) && is_splash_potion(id));
            assert_eq!(max_stack(id), 1);
            assert_eq!(icon_index(id), Some(200 + i));
        }
        // Nombres con el prefijo "Splash".
        assert_eq!(name(SPLASH_AWKWARD), "Splash Awkward Potion");
        assert_eq!(name(SPLASH_POISON), "Splash Potion of Poison");
        assert_eq!(
            name(SPLASH_STRENGTH_EXT),
            "Splash Potion of Strength (Extended)"
        );
        // Las bebibles NO son splash y viceversa.
        assert!(!is_splash_potion(POTION_POISON));
        assert!(!is_splash_potion(WATER_BOTTLE));
        assert!(!is_potion(SPLASH_POISON));
        // NON_BLOCK_ITEMS = 99 (84 + 15) + Bow (16A) + 16 armaduras
        // (16B) + 8 de 16C + 1 Slimeball (16D) + 1 Snowball (16F) =
        // 126; 17B: + 11 discos de música = 137; 18A: + 5 azadas +
        // semillas de trigo = 143; 18B: + cubo de leche + pastel =
        // 145; 18C: + caña de pescar + pescado crudo + cocido = 148
        // (rejilla 4×37 EXACTAMENTE llena); 18D: + silla = 149
        // (rejilla 4×38 = 152); Fase 19: +5 de decoración (pumpkin,
        // jack-o-lantern, rose, dandelion, pumpkin seeds) = 154
        // (rejilla 4×39 = 156, ITEM_ICON_ROWS 38→39). Fase 20: +3 de
        // barreras (fence, iron bars, glass pane) = 157 (rejilla
        // 4×40 = 160, ITEM_ICON_ROWS 39→40). Fase 21A: +1 escalera = 158.
        // Fase 21B: +2 (trampilla + portón) = 160 (rejilla LLENA).
        // Fase 22A: +15 (cactus + 14 tintes) = 175 (rejilla 4×44).
        // Fase 22B: +15 (lanas de colores) = 190 (rejilla 4×48).
        assert_eq!(NON_BLOCK_ITEMS, 226);
    }

    #[test]
    fn fase16a_bow_item_properties() {
        // Wiki Bow 2011 (rev 207868): data=261, "stackable=No",
        // durabilidad 385 ("Since Minecraft RC 1=385"). ID 227 -> 239
        // tras el shift +12 de la 16E.
        assert_eq!(BOW, 242);
        assert!(valid(BOW));
        assert_eq!(name(BOW), "Bow");
        assert_eq!(max_stack(BOW), 1);
        // Icono 99: última celda de la rejilla 4x25 (llena).
        assert_eq!(icon_index(BOW), Some(99));
        assert_eq!(BOW_DURABILITY, 385);
        assert_eq!(max_durability(BOW), 385);
        // El Bow NO es bloque ni poción/splash.
        assert_eq!(to_block(BOW), None);
        assert!(!is_potion(BOW));
        assert!(!is_splash_potion(BOW));
        assert!(!is_tool(BOW));
    }

    #[test]
    fn fase16b_armor_item_properties() {
        // Wiki Armor_2011 (rev 207052) + Durability_2011 (rev 195994) +
        // Leather_2011 (rev 186640) + Iron_Ingot_2011 (rev 194017).
        // IDs consecutivos 228-243 -> 240-255 tras el shift +12 de la
        // 16E -> 242-257 tras el +2 de la 16F -> 243-258 tras el +1 de
        // 17B, en orden material-pieza.
        assert_eq!(LEATHER_CAP, 243);
        assert_eq!(DIAMOND_BOOTS, 258);
        // 16B: 116 ítems no-bloque; +8 de 16C + 1 Slimeball (16D) +
        // 1 Snowball (16F) = 126; 17B: + 11 discos = 137; 18A: + 5
        // azadas + semillas = 143; 18B: + cubo de leche + pastel =
        // 145; 18C: + caña + 2 pescados = 148; 18D: + silla = 149;
        // Fase 19: +5 de decoración = 154; Fase 20: +3 de barreras
        // = 157; Fase 21A: +1 escalera = 158. Fase 21B: +2 (trampilla
        // + portón) = 160 (rejilla 4×40 LLENA). Fase 22A: +15 (cactus
        // + 14 tintes) = 175 (rejilla 4×44). Fase 22B: +15 (lanas de
        // colores) = 190 (rejilla 4×48).
        assert_eq!(NON_BLOCK_ITEMS, 226);
        assert_eq!(ARMOR_ITEMS.len(), 16);
        for (i, &(id, piece, dur)) in ARMOR_ITEMS.iter().enumerate() {
            assert_eq!(id, 243 + i as u16, "posición {}", i);
            assert!(valid(id), "{} no es válido", name(id));
            // Piezas únicas (wiki Armor: "stackable=No" implícito en la
            // tabla de durabilidad; cada pieza ocupa 1 ranura).
            assert_eq!(max_stack(id), 1, "{}", name(id));
            // Iconos consecutivos 100-115 (rejilla 4x29).
            assert_eq!(icon_index(id), Some(100 + i), "{}", name(id));
            // Durabilidad EXACTA de la wiki Durability 2011 (orden de
            // ARMOR_ITEMS: cuero, hierro, oro, diamante):
            // yelmo 34/136/68/272, pechera 49/192/96/384, pildoras
            // 46/184/92/368, botas 40/160/80/320.
            let expected = match (piece, i / 4) {
                (0, 0) => 34,
                (0, 1) => 136,
                (0, 2) => 68,
                (0, _) => 272,
                (1, 0) => 49,
                (1, 1) => 192,
                (1, 2) => 96,
                (1, _) => 384,
                (2, 0) => 46,
                (2, 1) => 184,
                (2, 2) => 92,
                (2, _) => 368,
                _ => match i / 4 {
                    0 => 40,
                    1 => 160,
                    2 => 80,
                    _ => 320,
                },
            };
            assert_eq!(dur, expected, "{}", name(id));
            assert_eq!(max_durability(id), expected, "{}", name(id));
            assert!(is_armor(id), "{}", name(id));
            assert!(shows_durability(id), "{}", name(id));
            // Nombres exactos de las wikis 2011.
            let mat = ["Leather", "Iron", "Golden", "Diamond"][i / 4];
            let piece_name = match (piece, i / 4) {
                // El cuero usa Cap/Tunic/Pants (wiki Leather 2011);
                // el resto Helmet/Chestplate/Leggings/Boots.
                (0, 0) => "Cap",
                (1, 0) => "Tunic",
                (2, 0) => "Pants",
                (3, 0) => "Boots",
                (0, _) => "Helmet",
                (1, _) => "Chestplate",
                (2, _) => "Leggings",
                _ => "Boots",
            };
            assert_eq!(name(id), format!("{} {}", mat, piece_name));
            // armor_info coincide con la tabla.
            assert_eq!(armor_info(id), Some((piece, dur)));
        }
        // Puntos base en mitades (wiki Durability: "the same for all
        // materials"): yelmo/cap 1.5, pechera 4, pildoras 3, botas 1.5.
        // Set completo = 20 mitades = 10 puntos (wiki Armor).
        assert_eq!(base_armor_points_halves(0), 3);
        assert_eq!(base_armor_points_halves(1), 8);
        assert_eq!(base_armor_points_halves(2), 6);
        assert_eq!(base_armor_points_halves(3), 3);
        let full_set: u8 = [0, 1, 2, 3]
            .iter()
            .map(|&p| base_armor_points_halves(p))
            .sum();
        assert_eq!(full_set, 20);
        // Los ítems NO-armadura no son armadura.
        assert!(!is_armor(IRON_INGOT));
        assert!(!is_armor(BOW));
        assert!(!is_armor(DIAMOND));
        assert_eq!(armor_info(IRON_INGOT), None);
    }

    #[test]
    fn fase15a_item_properties() {
        // Fase 15A (wiki Lapis Lazuli/Paper/Book/Sugar Cane: los cuatro
        // son "stackable Yes (64)").
        for id in [LAPIS, PAPER, BOOK, SUGAR] {
            assert_eq!(max_stack(id), 64, "{}", name(id));
            assert_eq!(max_durability(id), 0, "{}", name(id));
        }
        assert_eq!(name(LAPIS), "Lapis Lazuli");
        assert_eq!(name(PAPER), "Paper");
        assert_eq!(name(BOOK), "Book");
        assert_eq!(name(SUGAR), "Sugar");
        // Ninguno es herramienta ni encantable.
        assert!(!crate::enchant::enchantable(LAPIS));
        assert!(!crate::enchant::enchantable(BOOK));
    }

    #[test]
    fn validity_ranges() {
        assert!(!valid(crate::blocks::AIR as u16), "AIR no es un ítem");
        assert!(valid(crate::blocks::STONE as u16));
        assert!(valid(COAL));
        assert!(valid(DIAMOND_SWORD));
        assert!(valid(FIRST_NON_BLOCK + NON_BLOCK_ITEMS as u16 - 1));
        assert!(!valid(FIRST_NON_BLOCK + NON_BLOCK_ITEMS as u16));
        // Fase 12B: los bloques llegan hasta 99 (mineral de oro y
        // raíles) y TAMBIÉN son ítems de bloque válidos.
        assert!(valid(96), "Gold Ore es ítem de bloque");
        assert!(valid(99), "Detector Rail es ítem de bloque");
    }

    #[test]
    fn fase10_item_properties() {
        // Tijeras (wiki Shears): no se apilan, durabilidad 238 (Java).
        assert_eq!(max_stack(SHEARS), 1);
        assert_eq!(max_durability(SHEARS), 238);
        assert_eq!(name(SHEARS), "Shears");
        // El resto de drops de mobs se apilan a 64 y sin durabilidad.
        for id in [STRING, GUNPOWDER, BONE, ARROW, FEATHER, EGG, LEATHER, WHEAT] {
            assert_eq!(max_stack(id), 64, "{}", name(id));
            assert_eq!(max_durability(id), 0, "{}", name(id));
        }
        assert_eq!(name(STRING), "String");
        assert_eq!(name(GUNPOWDER), "Gunpowder");
        assert_eq!(name(BONE), "Bone");
        assert_eq!(name(ARROW), "Arrow");
        assert_eq!(name(FEATHER), "Feather");
        assert_eq!(name(EGG), "Egg");
        assert_eq!(name(LEATHER), "Leather");
        // Fidelidad 1.0: sin Spider Eye (el id 136 es ahora Wheat).
        assert_eq!(name(WHEAT), "Wheat");
        assert!(!name(136).contains("Spider"));
        // Wool es un bloque (id de bloque), no un ítem no-bloque.
        assert!(is_block(crate::blocks::WOOL as u16));
        assert_eq!(name(crate::blocks::WOOL as u16), "Wool");
    }

    #[test]
    fn fase10_melee_damage_swords() {
        // Daño cuerpo a cuerpo de Minecraft 1.0.0 (wiki Sword): madera 4,
        // piedra 5, hierro 6, diamante 7.
        assert_eq!(melee_damage(0), 1, "a mano limpia");
        assert_eq!(melee_damage(WOODEN_SWORD), 4);
        assert_eq!(melee_damage(STONE_SWORD), 5);
        assert_eq!(melee_damage(IRON_SWORD), 6);
        assert_eq!(melee_damage(DIAMOND_SWORD), 7);
        // Herramientas que no son espada: daño base a mano limpia (1).
        assert_eq!(melee_damage(WOODEN_PICKAXE), 1);
        assert_eq!(melee_damage(STONE_AXE), 1);
        assert_eq!(melee_damage(DIAMOND_SHOVEL), 1);
        // Ítems no-herramienta: 1.
        assert_eq!(melee_damage(COAL), 1);
        assert_eq!(melee_damage(SHEARS), 1);
        assert_eq!(melee_damage(WHEAT), 1);
    }

    #[test]
    fn fase16f_snowball_properties() {
        // Wiki Snowball_2011 rev 207838: data=332, stackable=Yes (16).
        // ID al FINAL del espacio (precedente Slimeball 16D): los
        // ítems previos 140..264 se desplazaron +2 → 142..266 y el
        // Snowball era la 267 (ROADMAP 16F §2). 17B: el Jukebox ocupa
        // el ID de bloque 142 → todo se desplaza +1 y el Snowball es
        // la 268 (ROADMAP 17B §1).
        assert_eq!(SNOWBALL, 268);
        assert_eq!(max_stack(SNOWBALL), 16);
        assert_eq!(items_name_check(SNOWBALL), "Snowball");
        assert_eq!(icon_index(SNOWBALL), Some(125));
        // Spot-check de los desplazamientos heredados (+2 de 16F, +1 de
        // 17B): FIRST_NON_BLOCK 143, COAL 143, SLIMEBALL 267.
        assert_eq!(FIRST_NON_BLOCK, 143);
        assert_eq!(COAL, 143);
        assert_eq!(BOW, 242);
        assert_eq!(SLIMEBALL, 267);
        // 18A: +5 azadas (280..284) + semillas de trigo (285) = 143.
        // 18B: + cubo de leche (286) + pastel (287) = 145. 18C: +
        // caña (288) + pescado crudo (289) + cocido (290) = 148.
        // 18D: + silla (291) = 149. Fase 19: +5 decoración (292..296)
        // = 154. Fase 20: +3 barreras (297..299) = 157. Fase 21A:
        // +1 escalera (300) = 158. Fase 21B: +2 (301/302) = 160.
        // Fase 22A: +15 (303 cactus + 304..317 tintes) = 175.
        // Fase 22B: +15 (318..332 lanas de colores) = 190.
        assert_eq!(NON_BLOCK_ITEMS_TABLE.len(), 226);
        // La Snowball NO es un bloque (ítem arrojable puro).
        assert_eq!(to_block(SNOWBALL), None);
        // El Snow Block SÍ es ítem de bloque (id 141).
        assert_eq!(to_block(crate::blocks::SNOW_BLOCK as u16), Some(crate::blocks::SNOW_BLOCK));
        // Rangos de validez (18B): ítems no-bloque 143..287 (azadas,
        // semillas, cubo de leche y pastel al final), 288 fuera. Los
        // bloques de agricultura 143..153 NO tienen forma de ítem
        // (colisión de espacios de IDs documentada en ROADMAP 18A §2).
        assert!(valid(crate::blocks::SNOW_LAYER as u16));
        assert!(valid(crate::blocks::SNOW_BLOCK as u16));
        assert!(valid(SNOWBALL));
        assert!(valid(WOODEN_HOE));
        assert!(valid(WHEAT_SEEDS));
        assert!(valid(MILK_BUCKET));
        assert!(valid(CAKE));
        // 18C: caña (288), pescado crudo (289) y cocido (290) en uso;
        // 18D: silla (291) en uso; Fase 19: 292..296 en uso
        // (decoración); Fase 20: 297..299 en uso (barreras); Fase 21A:
        // 300 en uso (escalera); 301/302 en uso (21B); Fase 22A:
        // 303..317 en uso (cactus + tintes); Fase 22B: 318..332 en
        // uso (lanas de colores); 333 libre.
        assert!(valid(FISHING_ROD));
        assert!(valid(RAW_FISH));
        assert!(valid(COOKED_FISH));
        assert!(valid(SADDLE));
        assert!(valid(297) && valid(298) && valid(299) && valid(300) && valid(301) && valid(302) && valid(303) && valid(317) && valid(332) && valid(CAULDRON) && !valid(369));
    }

    /// Fase 17B (wiki Music_Disc_2011 rev 194731): las propiedades de
    /// los 11 discos de música — NO apilables, iconos 126..136, IDs
    /// 269..279.
    #[test]
    fn fase17b_music_disc_properties() {
        // IDs al final del espacio (precedente Snowball): 269..279.
        assert_eq!(DISC_13, 269);
        assert_eq!(DISC_CAT, 270);
        assert_eq!(DISC_11, 279);
        assert_eq!(MUSIC_DISCS.len(), 11);
        // Wiki: "stackable = No" → max_stack 1.
        for &d in MUSIC_DISCS.iter() {
            assert_eq!(max_stack(d), 1, "disco {} debe ser no-apilable", d);
            assert!(is_music_disc(d));
        }
        assert!(!is_music_disc(SNOWBALL));
        assert!(!is_music_disc(crate::blocks::JUKEBOX as u16));
        // Iconos 126..136 (rejilla 4×35 en 17B; 4×36 tras 18A).
        assert_eq!(icon_index(DISC_13), Some(126));
        assert_eq!(icon_index(DISC_11), Some(136));
        // Nombres display «Music Disc <track>».
        assert_eq!(items_name_check(DISC_13), "Music Disc 13");
        assert_eq!(items_name_check(DISC_CAT), "Music Disc cat");
        assert_eq!(items_name_check(DISC_11), "Music Disc 11");
        // No son bloques.
        assert_eq!(to_block(DISC_13), None);
        // Validez.
        assert!(valid(DISC_13));
        assert!(valid(DISC_11));
        // 18A: 280..285 en uso (5 azadas + semillas). 18B: 286..287
        // en uso (cubo de leche + pastel). 18C: 288..290 en uso (caña
        // + pescado crudo + cocido). 18D: 291 en uso (silla). Fase 19:
        // 292..296 en uso (decoración). Fase 20: 297..299 en uso
        // (barreras). Fase 21A: 300 en uso (escalera). Fase 21B:
        // 301/302 (trampilla/portón). Fase 22A: 303..317 (cactus +
        // 14 tintes); Fase 22B: 318..332 (lanas de colores); 333
        // libre.
        assert!(valid(297) && valid(298) && valid(299) && valid(300) && valid(301) && valid(302) && valid(303) && valid(317) && valid(332) && valid(CAULDRON) && !valid(369));
    }

    fn items_name_check(id: u16) -> &'static str {
        NON_BLOCK_ITEMS_TABLE
            .iter()
            .find(|d| d.id == id)
            .map(|d| d.name)
            .unwrap_or("?")
    }

    #[test]
    fn fase16f_snow_drops_need_shovel() {
        // Wiki Snow_2011: "Destroying snow with a shovel yields one
        // snowball ... anything other than a shovel, nothing is
        // dropped". Wiki Snow_Block_2011: "destroyed with a shovel,
        // yielding 4 snowballs" (lectura literal: exige pala).
        // ROADMAP 16F §3.9/§3.10.
        fn shovel() -> ToolInfo {
            ToolInfo { kind: ToolKind::Shovel, material: Material::Wood }
        }
        // Capa de nieve: pala → 1 Snowball; mano/pico/hacha → nada.
        assert_eq!(
            drops_for(crate::blocks::SNOW_LAYER, 0.9, Some(shovel())),
            vec![(SNOWBALL, 1)]
        );
        assert!(drops_for(crate::blocks::SNOW_LAYER, 0.9, None).is_empty());
        assert!(drops_for(crate::blocks::SNOW_LAYER, 0.9, Some(pick())).is_empty());
        assert!(drops_for(crate::blocks::SNOW_LAYER, 0.9, Some(axe())).is_empty());
        // Bloque de nieve: pala → 4 Snowballs; resto → nada.
        assert_eq!(
            drops_for(crate::blocks::SNOW_BLOCK, 0.9, Some(shovel())),
            vec![(SNOWBALL, 4)]
        );
        assert!(drops_for(crate::blocks::SNOW_BLOCK, 0.9, None).is_empty());
        assert!(drops_for(crate::blocks::SNOW_BLOCK, 0.9, Some(pick())).is_empty());
    }

    // --- Fase 18B (ROADMAP 18B §2; wiki Milk_Bucket_2011 data 335 /
    // Cake_2011) -------------------------------------------------------

    #[test]
    fn fase18b_milk_bucket_and_cake_items() {
        // Parse por nombre (la tabla de no-bloques se consulta ANTES
        // que la de bloques) y por número.
        assert_eq!(parse("Milk Bucket"), Some(MILK_BUCKET));
        assert_eq!(parse("milk_bucket"), Some(MILK_BUCKET));
        assert_eq!(parse("286"), Some(MILK_BUCKET));
        assert_eq!(parse("Cake"), Some(CAKE));
        assert_eq!(parse("cake"), Some(CAKE));
        assert_eq!(parse("287"), Some(CAKE));
        assert_eq!(name(MILK_BUCKET), "Milk Bucket");
        assert_eq!(name(CAKE), "Cake");
        assert!(valid(MILK_BUCKET) && valid(CAKE));
        // El ítem Pastel mapea al bloque CAKE (154): el ID numérico
        // colisiona con STONE_SHOVEL (misma clase que 18A) pero el
        // pastel tiene forma de ítem propia (287).
        assert_eq!(to_block(CAKE), Some(crate::blocks::CAKE));
        assert_eq!(to_block(MILK_BUCKET), None);
        // Ninguno apila (wiki: leche «stackable=No» / pastel «Item: No»).
        assert_eq!(max_stack(MILK_BUCKET), 1);
        assert_eq!(max_stack(CAKE), 1);
        // El pastel COLOCADO no suelta nada (wiki Cake_2011: «Breaking
        // the cake block ... will destroy the cake and not return
        // anything») — ni con Silk Touch (la rama de silk exige base
        // no vacía en do_break).
        assert!(drops_for(crate::blocks::CAKE, 0.5, None).is_empty());
        assert!(drops_for(crate::blocks::CAKE, 0.1, None).is_empty());
        // Ni la leche ni el pastel son comida NORMAL (la leche no
        // llena el hambre — wiki Milk_Bucket_2011; el pastel se come
        // COLOCADO — wiki Cake_2011).
        assert!(!crate::food::is_food(MILK_BUCKET));
        assert!(!crate::food::is_food(CAKE));
    }

    // --- Fase 18C (ROADMAP 18C §2; wiki Fishing_Rod_2011 data 346 /
    // Raw_Fish_2011 data 349 / Cooked_Fish_2011 data 350) -----------

    #[test]
    fn fase18c_fishing_items() {
        // Parse por nombre y por número.
        assert_eq!(parse("Fishing Rod"), Some(FISHING_ROD));
        assert_eq!(parse("fishing_rod"), Some(FISHING_ROD));
        assert_eq!(parse("288"), Some(FISHING_ROD));
        assert_eq!(parse("Raw Fish"), Some(RAW_FISH));
        assert_eq!(parse("289"), Some(RAW_FISH));
        assert_eq!(parse("Cooked Fish"), Some(COOKED_FISH));
        assert_eq!(parse("290"), Some(COOKED_FISH));
        assert_eq!(name(FISHING_ROD), "Fishing Rod");
        assert_eq!(name(RAW_FISH), "Raw Fish");
        assert_eq!(name(COOKED_FISH), "Cooked Fish");
        assert!(valid(FISHING_ROD) && valid(RAW_FISH) && valid(COOKED_FISH));
        // La caña NO apila (wiki Fishing_Rod_2011 «Stackable: No»);
        // los pescados sí (64 — Raw/Cooked_Fish_2011).
        assert_eq!(max_stack(FISHING_ROD), 1);
        assert_eq!(max_stack(RAW_FISH), MAX_STACK);
        assert_eq!(max_stack(COOKED_FISH), MAX_STACK);
        // Durabilidad: 65 usos (wiki: «cast and reeled in 65 times
        // before it will break»). Los pescados no llevan.
        assert_eq!(max_durability(FISHING_ROD), 65);
        assert_eq!(max_durability(RAW_FISH), 0);
        assert_eq!(max_durability(COOKED_FISH), 0);
        // Ninguno tiene forma de bloque (18C NO añade bloques).
        assert_eq!(to_block(FISHING_ROD), None);
        assert_eq!(to_block(RAW_FISH), None);
        assert_eq!(to_block(COOKED_FISH), None);
        // Iconos 145/146/147 — la rejilla 4×37 = 148 queda EXACTA.
        assert_eq!(icon_index(FISHING_ROD), Some(145));
        assert_eq!(icon_index(RAW_FISH), Some(146));
        assert_eq!(icon_index(COOKED_FISH), Some(147));
    }

    /// Fase 18D (wiki Saddle_2011 rev 2011, data 329): propiedades de
    /// la silla — id 291, NO apilable («Stackable: No»), SIN
    /// durabilidad (la wiki 1.0 no lista ninguna), icono 148 (fila
    /// 38 de la rejilla) y sin forma de bloque.
    #[test]
    fn fase18d_saddle_properties() {
        assert_eq!(SADDLE, 291);
        assert_eq!(name(SADDLE), "Saddle");
        assert!(valid(SADDLE));
        // Fase 19: 292..296 en uso (decoración). Fase 20: 297..299 en
        // uso (barreras). Fase 21A: 300 (escalera). Fase 21B:
        // 301/302. Fase 22A: 303..317 (cactus + tintes); Fase 22B:
        // 318..332 (lanas de colores); 333 libre.
        assert!(valid(297) && valid(298) && valid(299) && valid(300) && valid(301) && valid(302) && valid(303) && valid(317) && valid(332) && valid(CAULDRON) && !valid(369));
        // No apila (wiki Saddle_2011 «stackable=No»).
        assert_eq!(max_stack(SADDLE), 1);
        // Sin durabilidad (la wiki 1.0 no lista ninguna; el valor de
        // relleno documentado en ROADMAP 18D §2 es sólo la receta).
        assert_eq!(max_durability(SADDLE), 0);
        // No es comida, no es bebida y no tiene forma de bloque
        // (18D NO añade bloques).
        assert_eq!(to_block(SADDLE), None);
        // Icono 148 = primera plaza de la fila 38 (ITEM_ICON_ROWS
        // 37→38, capacidad 152).
        assert_eq!(icon_index(SADDLE), Some(148));
    }

    /// Fase 19 (decoración; ROADMAP 19 §2): las 5 formas de ítem de
    /// los bloques 155-159. Los IDs ≥ 143 colisionan numéricamente
    /// con el espacio de bloques — misma clase de colisión que CAKE
    /// (18B), resuelta con casos especiales en `to_block`.
    #[test]
    fn fase19_decoration_item_properties() {
        assert_eq!(PUMPKIN, 292);
        assert_eq!(JACK_O_LANTERN, 293);
        assert_eq!(ROSE, 294);
        assert_eq!(DANDELION, 295);
        assert_eq!(PUMPKIN_SEEDS, 296);
        // Nombres con la ortografía de la wiki 2011 (guiones en
        // «Jack-O-Lantern»; la normalización los ignora al parsear).
        assert_eq!(name(PUMPKIN), "Pumpkin");
        assert_eq!(name(JACK_O_LANTERN), "Jack-O-Lantern");
        assert_eq!(name(ROSE), "Rose");
        assert_eq!(name(DANDELION), "Dandelion");
        assert_eq!(name(PUMPKIN_SEEDS), "Pumpkin Seeds");
        for id in [PUMPKIN, JACK_O_LANTERN, ROSE, DANDELION, PUMPKIN_SEEDS] {
            assert!(valid(id), "ítem {} válido", id);
            // Todos apilan 64 (wiki Flower/Pumpkin: «stackable=Yes
            // (64)» para las flores y las semillas; calabaza y
            // linterna sin lista → 64 por coherencia).
            assert_eq!(max_stack(id), 64);
            // Sin durabilidad (no son herramientas).
            assert_eq!(max_durability(id), 0);
        }
        // Iconos 149..153 = primera fila de la rejilla 39
        // (ITEM_ICON_ROWS 38→39, capacidad 156).
        assert_eq!(icon_index(PUMPKIN), Some(149));
        assert_eq!(icon_index(JACK_O_LANTERN), Some(150));
        assert_eq!(icon_index(ROSE), Some(151));
        assert_eq!(icon_index(DANDELION), Some(152));
        assert_eq!(icon_index(PUMPKIN_SEEDS), Some(153));
        // Formas de bloque (patrón CAKE): calabaza, linterna, rosa y
        // diente de León SÍ; las semillas NO (se plantan, no se
        // colocan como bloque).
        assert_eq!(to_block(PUMPKIN), Some(crate::blocks::PUMPKIN));
        assert_eq!(to_block(JACK_O_LANTERN), Some(crate::blocks::JACK_O_LANTERN));
        assert_eq!(to_block(ROSE), Some(crate::blocks::ROSE));
        assert_eq!(to_block(DANDELION), Some(crate::blocks::DANDELION));
        assert_eq!(to_block(PUMPKIN_SEEDS), None);
        // Drops (§3.8): tallo → 1 semilla (espejo del melón); flores
        // y calabazas → SÍ mismos ×1.
        assert_eq!(
            drops_for(crate::blocks::PUMPKIN_STEM, 0.5, None),
            vec![(PUMPKIN_SEEDS, 1)]
        );
        assert_eq!(drops_for(crate::blocks::ROSE, 0.5, None), vec![(ROSE, 1)]);
        assert_eq!(
            drops_for(crate::blocks::DANDELION, 0.5, None),
            vec![(DANDELION, 1)]
        );
        assert_eq!(drops_for(crate::blocks::PUMPKIN, 0.5, None), vec![(PUMPKIN, 1)]);
        assert_eq!(
            drops_for(crate::blocks::JACK_O_LANTERN, 0.5, None),
            vec![(JACK_O_LANTERN, 1)]
        );
    }

    /// Fase 20 (wiki Fence/Iron Bars/Glass Pane 2011; ROADMAP 20
    /// §2/§3.5): formas de ítem, to_block y drops de las barreras.
    #[test]
    fn fase20_barreras_item_properties() {
        // IDs + nombres + to_block.
        assert_eq!(FENCE, 297);
        assert_eq!(IRON_BARS, 298);
        assert_eq!(GLASS_PANE, 299);
        assert_eq!(name(FENCE), "Fence");
        assert_eq!(name(IRON_BARS), "Iron Bars");
        assert_eq!(name(GLASS_PANE), "Glass Pane");
        assert!(valid(FENCE) && valid(IRON_BARS) && valid(GLASS_PANE));
        // Fase 21A/21B ocuparon 300..302; Fase 22A ocupó 303..317
        // (cactus + 14 tintes); Fase 22B ocupó 318..332 (las 15
        // lanas de colores) — el próximo ítem libre es 333.
        assert!(!valid(369), "369 es el próximo ítem libre");
        assert_eq!(to_block(FENCE), Some(crate::blocks::FENCE));
        assert_eq!(to_block(IRON_BARS), Some(crate::blocks::IRON_BARS));
        assert_eq!(to_block(GLASS_PANE), Some(crate::blocks::GLASS_PANE));
        // Stack 64 (wiki: stackable Yes (64) en las tres).
        assert_eq!(max_stack(FENCE), 64);
        assert_eq!(max_stack(IRON_BARS), 64);
        assert_eq!(max_stack(GLASS_PANE), 64);
        // Iconos 154..156 (fila 40 — ITEM_ICON_ROWS 40).
        assert_eq!(icon_index(FENCE), Some(154));
        assert_eq!(icon_index(IRON_BARS), Some(155));
        assert_eq!(icon_index(GLASS_PANE), Some(156));
        // Drops — valla: sí misma ×1 con CUALQUIER herramienta (madera;
        // el pico no se exige).
        assert_eq!(drops_for(crate::blocks::FENCE, 0.5, None), vec![(FENCE, 1)]);
        assert_eq!(
            drops_for(crate::blocks::FENCE, 0.5, Some(axe())),
            vec![(FENCE, 1)]
        );
        // Drops — barras de hierro: sí misma ×1 pero REQUIERE pico
        // (wiki tool=pickaxe; convención del clon).
        assert!(drops_for(crate::blocks::IRON_BARS, 0.5, None).is_empty());
        assert!(drops_for(crate::blocks::IRON_BARS, 0.5, Some(axe())).is_empty());
        assert_eq!(
            drops_for(crate::blocks::IRON_BARS, 0.5, Some(pick())),
            vec![(IRON_BARS, 1)]
        );
        // Drops — panel de vidrio: NADA (wiki: sin drops desde Beta
        // 1.9pre2; igual que el vidrio).
        assert!(drops_for(crate::blocks::GLASS_PANE, 0.5, None).is_empty());
        assert!(drops_for(crate::blocks::GLASS_PANE, 0.5, Some(pick())).is_empty());
    }

    /// Fase 21A (wiki Ladder_2011; ROADMAP 21A §2/§3.8): la forma de
    /// ítem de la escalera, to_block, stack, icono y drops.
    #[test]
    fn fase21a_ladder_item_properties() {
        // ID + nombre + to_block.
        assert_eq!(LADDER, 300);
        assert_eq!(name(LADDER), "Ladder");
        assert!(valid(LADDER));
        assert_eq!(parse("Ladder"), Some(LADDER));
        assert_eq!(parse("300"), Some(LADDER));
        assert_eq!(to_block(LADDER), Some(crate::blocks::LADDER));
        // Stack 64 (wiki: stackable=Yes (64)).
        assert_eq!(max_stack(LADDER), 64);
        // Icono 157 (= 300 − FIRST_NON_BLOCK 143; rejilla 4×40 = 160).
        assert_eq!(icon_index(LADDER), Some(157));
        // Drops — la escalera suelta sí misma ×1 con CUALQUIER
        // herramienta (a mano, pico, hacha — sin gate).
        assert_eq!(drops_for(crate::blocks::LADDER, 0.5, None), vec![(LADDER, 1)]);
        assert_eq!(drops_for(crate::blocks::LADDER, 0.5, Some(pick())), vec![(LADDER, 1)]);
        assert_eq!(drops_for(crate::blocks::LADDER, 0.5, Some(axe())), vec![(LADDER, 1)]);
    }

    /// Fase 21B (ROADMAP 21B §2; wiki Trapdoor_2011 data=96 /
    /// Fence_Gate_2011 data=107): propiedades de los ítems TRAPDOOR
    /// (301) y FENCE_GATE (302).
    #[test]
    fn fase21b_trapdoor_item_properties() {
        assert_eq!(TRAPDOOR, 301);
        assert_eq!(name(TRAPDOOR), "Trapdoor");
        assert!(valid(TRAPDOOR));
        assert_eq!(parse("Trapdoor"), Some(TRAPDOOR));
        assert_eq!(parse("301"), Some(TRAPDOOR));
        assert_eq!(to_block(TRAPDOOR), Some(crate::blocks::TRAPDOOR));
        assert_eq!(max_stack(TRAPDOOR), 64);
        // Icono 158 (= 301 − 143; rejilla 4×40 = 160 QUEDA LLENA).
        assert_eq!(icon_index(TRAPDOOR), Some(158));
        // Drops — CON PICO (infobox tool=Pickaxe: gate de pico).
        assert_eq!(drops_for(crate::blocks::TRAPDOOR, 0.5, None), vec![]);
        assert_eq!(drops_for(crate::blocks::TRAPDOOR, 0.5, Some(axe())), vec![]);
        assert_eq!(drops_for(crate::blocks::TRAPDOOR, 0.5, Some(pick())), vec![(TRAPDOOR, 1)]);
    }

    #[test]
    fn fase21b_fence_gate_item_properties() {
        assert_eq!(FENCE_GATE, 302);
        assert_eq!(name(FENCE_GATE), "Fence Gate");
        assert!(valid(FENCE_GATE));
        assert_eq!(parse("Fence Gate"), Some(FENCE_GATE));
        assert_eq!(parse("302"), Some(FENCE_GATE));
        assert_eq!(to_block(FENCE_GATE), Some(crate::blocks::FENCE_GATE));
        assert_eq!(max_stack(FENCE_GATE), 64);
        // Icono 159 (= 302 − 143; rejilla 4×40 LLENA).
        assert_eq!(icon_index(FENCE_GATE), Some(159));
        // Drops — CUALQUIER herramienta (infobox Tool vacío — como la
        // valla 20).
        assert_eq!(drops_for(crate::blocks::FENCE_GATE, 0.5, None), vec![(FENCE_GATE, 1)]);
        assert_eq!(drops_for(crate::blocks::FENCE_GATE, 0.5, Some(pick())), vec![(FENCE_GATE, 1)]);
    }

    /// Mejora 1 (modo creativo): forma de ítem canónica de cada bloque
    /// (clic central / catálogo). Estados y bloques especiales mapean a su
    /// ítem real; bloques técnicos no obtenibles devuelven None.
    #[test]
    fn item_for_block_maps_states_and_special_items() {
        assert_eq!(item_for_block(crate::blocks::STONE), Some(crate::blocks::STONE as u16));
        assert_eq!(item_for_block(crate::blocks::GRASS_BLOCK), Some(crate::blocks::GRASS_BLOCK as u16));
        assert_eq!(item_for_block(crate::blocks::REDSTONE_TORCH_ON), Some(REDSTONE_TORCH));
        assert_eq!(item_for_block(crate::blocks::REDSTONE_TORCH_OFF), Some(REDSTONE_TORCH));
        assert_eq!(item_for_block(crate::blocks::wire_id(7)), Some(REDSTONE));
        assert_eq!(item_for_block(crate::blocks::LEVER_ON), Some(LEVER));
        assert_eq!(item_for_block(crate::blocks::STONE_BUTTON_DOWN), Some(STONE_BUTTON));
        assert_eq!(item_for_block(crate::blocks::WOOD_PLATE), Some(WOOD_PRESSURE_PLATE));
        assert_eq!(item_for_block(crate::blocks::STONE_PLATE), Some(STONE_PRESSURE_PLATE));
        assert_eq!(item_for_block(crate::blocks::WOOD_DOOR_OPEN_TOP), Some(WOOD_DOOR));
        assert_eq!(item_for_block(crate::blocks::repeater_id(2, 3, true)), Some(REDSTONE_REPEATER));
        assert_eq!(item_for_block(crate::blocks::PUMPKIN), Some(PUMPKIN));
        assert_eq!(item_for_block(crate::blocks::ROSE), Some(ROSE));
        assert_eq!(item_for_block(crate::blocks::CACTUS), Some(CACTUS));
        assert_eq!(item_for_block(crate::blocks::ORANGE_WOOL), Some(ORANGE_WOOL));
        assert_eq!(item_for_block(crate::blocks::BLACK_WOOL), Some(BLACK_WOOL));
        assert_eq!(item_for_block(crate::blocks::CAKE), Some(CAKE));
        assert_eq!(item_for_block(crate::blocks::TRAPDOOR), Some(TRAPDOOR));
        // Técnicos / no obtenibles.
        assert_eq!(item_for_block(0), None);
        assert_eq!(item_for_block(crate::blocks::WATER_BASE), None);
        assert_eq!(item_for_block(crate::blocks::END_PORTAL), None);
        assert_eq!(item_for_block(crate::blocks::FARMLAND_DRY), None);
        assert_eq!(item_for_block(crate::blocks::WHEAT_CROP_7), None);
        // Toda entrada del catálogo creativo tiene ida y vuelta coherente.
        for &id in crate::creative::catalog() {
            if let Some(b) = to_block(id) {
                assert_eq!(item_for_block(b), Some(id), "roundtrip {}", name(id));
            }
        }
    }

    /// Fase 22B (ROADMAP 22B §2; wiki Wool_2011 data 1-15): las 15
    /// formas de ítem de las lanas de colores (318-332, iconos
    /// 175-189, offset uniforme +151 desde los bloques 167-181).
    #[test]
    fn fase22b_colored_wool_items() {
        // IDs + conteo + rejilla de iconos.
        assert_eq!(ORANGE_WOOL, 318);
        assert_eq!(BLACK_WOOL, 332);
        assert_eq!(NON_BLOCK_ITEMS, 226);
        assert_eq!(crate::textures::ITEM_ICON_ROWS, 57);
        // Round-trip ítem → bloque + iconos 175-189 en orden.
        for i in 0..15u16 {
            let item = ORANGE_WOOL + i;
            let blk = crate::blocks::ORANGE_WOOL + i as u8;
            assert_eq!(to_block(item), Some(blk), "{}", name(item));
            assert_eq!(icon_index(item), Some(175 + i as usize), "{}", name(item));
            assert!(valid(item), "{} no es válido", name(item));
        }
        // Nombres originales.
        assert_eq!(name(ORANGE_WOOL), "Orange Wool");
        assert_eq!(name(LIGHT_GRAY_WOOL), "Light Gray Wool");
        assert_eq!(name(BLACK_WOOL), "Black Wool");
        // Drops: cada lana suelta SÍ MISMA ×1 con CUALQUIER
        // herramienta (infobox Tool vacío — caso EXPLÍCITO en
        // drops_for; el fallback genérico soltaría el ID de bloque
        // crudo que colisiona con ítems).
        for i in 0..15u8 {
            let blk = crate::blocks::ORANGE_WOOL + i;
            let item = ORANGE_WOOL + i as u16;
            assert_eq!(drops_for(blk, 0.5, None), vec![(item, 1)]);
            assert_eq!(drops_for(blk, 0.5, Some(pick())), vec![(item, 1)]);
        }
        // Apilables ×64 («same colour only» — cada color su ID).
        assert_eq!(max_stack(ORANGE_WOOL), 64);
        assert_eq!(max_stack(BLACK_WOOL), 64);
        // Frontera: 317 = último tinte; 318-332 lanas; 333 inválido.
        assert!(valid(ORANGE_DYE));
        assert!(valid(TNT) && valid(CAULDRON), "nuevos ítems existen");
        assert!(!valid(CAULDRON + 1), "369 no existe");
    }

    #[test]
    fn fase23_items_clasicos_de_1_0() {
        assert_eq!(CLAY_BALL, 351);
        assert_eq!(CAULDRON, 368);
        assert_eq!(NON_BLOCK_ITEMS, 226);
        assert_eq!(crate::textures::ITEM_ICON_ROWS, 57);
        assert!(valid(CLAY_BALL) && valid(CAULDRON) && !valid(CAULDRON + 1));
        // Nombres originales y round-trip a bloque.
        let pares: [(u16, &str, u8); 13] = [
            (SANDSTONE, "Sandstone", crate::blocks::SANDSTONE),
            (SANDSTONE_SLAB, "Sandstone Slab", crate::blocks::SANDSTONE_SLAB),
            (CLAY_BLOCK, "Clay Block", crate::blocks::CLAY),
            (BRICKS, "Bricks", crate::blocks::BRICKS),
            (BRICK_STAIRS, "Brick Stairs", crate::blocks::BRICK_STAIRS),
            (BRICK_SLAB, "Brick Slab", crate::blocks::BRICK_SLAB),
            (ICE, "Ice", crate::blocks::ICE),
            (MYCELIUM, "Mycelium", crate::blocks::MYCELIUM),
            (SPONGE, "Sponge", crate::blocks::SPONGE),
            (MOSSY_STONE_BRICK, "Mossy Stone Brick", crate::blocks::MOSSY_STONE_BRICK),
            (CRACKED_STONE_BRICK, "Cracked Stone Brick", crate::blocks::CRACKED_STONE_BRICK),
            (TNT, "TNT", crate::blocks::TNT),
            (CAULDRON, "Cauldron", crate::blocks::CAULDRON),
        ];
        for (item, nombre, blk) in pares {
            assert_eq!(name(item), nombre);
            assert_eq!(to_block(item), Some(blk), "{}", nombre);
            assert_eq!(item_for_block(blk), Some(item), "{}", nombre);
            assert!(icon_index(item).is_some());
        }
        assert_eq!(name(CLAY_BALL), "Clay");
        assert_eq!(name(COOKIE), "Cookie");
        assert_eq!(name(COMPASS), "Compass");
        assert_eq!(name(CLOCK), "Clock");
        assert_eq!(parse("Clay"), Some(CLAY_BALL));
        assert_eq!(parse("Clay Block"), Some(CLAY_BLOCK));
        assert_eq!(parse("Cookie"), Some(COOKIE));
        assert_eq!(parse("Compass"), Some(COMPASS));
        assert_eq!(parse("Clock"), Some(CLOCK));
        assert_eq!(parse("Brick"), Some(BRICK));
        assert_eq!(parse("Bricks"), Some(BRICKS));
        assert_eq!(parse("TNT"), Some(TNT));
        assert_eq!(parse("Cauldron"), Some(CAULDRON));
        // Drops clásicos.
        assert_eq!(drops_for(crate::blocks::CLAY, 0.5, None), vec![(CLAY_BALL, 4)]);
        assert!(drops_for(crate::blocks::ICE, 0.5, None).is_empty());
        assert_eq!(
            drops_for(crate::blocks::MYCELIUM, 0.5, None),
            vec![(crate::blocks::DIRT as u16, 1)]
        );
        // Bloques de pico: sin pico no sueltan; con pico sueltan su ítem.
        for blk in [
            crate::blocks::SANDSTONE,
            crate::blocks::BRICKS,
            crate::blocks::BRICK_STAIRS,
            crate::blocks::SANDSTONE_SLAB,
            crate::blocks::BRICK_SLAB,
            crate::blocks::MOSSY_STONE_BRICK,
            crate::blocks::CRACKED_STONE_BRICK,
            crate::blocks::CAULDRON,
        ] {
            assert!(drops_for(blk, 0.5, None).is_empty(), "{} sin pico", blk);
            let item = item_for_block(blk).unwrap();
            assert_eq!(drops_for(blk, 0.5, Some(pick())), vec![(item, 1)]);
        }
        // TNT y esponja se recogen sin pico.
        assert_eq!(drops_for(crate::blocks::TNT, 0.5, None), vec![(TNT, 1)]);
        assert_eq!(drops_for(crate::blocks::SPONGE, 0.5, None), vec![(SPONGE, 1)]);
        // Losas dobles nuevas: 2 losas simples de su forma de ítem.
        assert_eq!(
            drops_for(crate::blocks::SANDSTONE_DOUBLE_SLAB, 0.5, Some(pick())),
            vec![(SANDSTONE_SLAB, 2)]
        );
        assert_eq!(
            drops_for(crate::blocks::BRICK_DOUBLE_SLAB, 0.5, Some(pick())),
            vec![(BRICK_SLAB, 2)]
        );
        // Stack 64.
        assert_eq!(max_stack(COOKIE), 64);
        assert_eq!(max_stack(COMPASS), 64);
        assert_eq!(max_stack(CLOCK), 64);
        assert_eq!(max_stack(TNT), 64);
        assert_eq!(max_stack(CAULDRON), 64);
    }

}
