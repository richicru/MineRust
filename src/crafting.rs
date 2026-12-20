//! Fabricación (Fase 5 del roadmap; wiki [Crafting](https://minecraft.wiki/w/Crafting)
//! y [Crafting Table](https://minecraft.wiki/w/Crafting_Table)).
//!
//! Motor de recetas como lógica pura (testeable sin OpenGL):
//!
//! - **Shaped** (con forma): los ingredientes deben ocupar posiciones
//!   relativas correctas en la rejilla. La wiki: "los ingredientes de las
//!   recetas con forma se pueden mover arriba, abajo, izquierda o derecha"
//!   — es decir, la rejilla se recorta a la caja envolvente de las celdas
//!   no vacías y se compara con el patrón (que también se recorta). En
//!   Java 1.0 no había espejado horizontal; se implementa sin espejado
//!   (decisión documentada; ninguna receta de esta fase es asimétrica).
//! - **Shapeless** (sin forma): los ingredientes pueden estar en cualquier
//!   celda y cualquier orden (multiconjunto equality).
//!
//! La rejilla son 9 celdas en orden fila-mayor (3x3). La rejilla 2x2 del
//! inventario usa las celdas 0..3 (fila-mayor de 2x2); el motor siempre
//! recorta, así que una receta 2x2 encaja en cualquier posición.
//!
//! Recetas de Java 1.0 disponibles con los ítems del juego (wiki Crafting
//! + Crafting Table):
//! 1. Tronco de roble -> 4 tablones (sin forma).
//! 2. 2 tablones verticales -> 4 palos.
//! 3. 4 tablones (2x2) -> 1 mesa de trabajo (logro "Benchmaking").
//! 4. Carbón sobre palo -> 4 antorchas.
//! 5. 8 tablones (anillo 3x3) -> 1 cofre.
//! 6. 8 adoquines (anillo 3x3) -> 1 horno.
//! Fase 6 (wiki Pickaxe/Axe/Shovel/Sword): 16 herramientas —
//! 7..10. pico/hacha/pala/espada de MADERA (tablones + palos).
//! 11..14. de PIEDRA (adoquines + palos).
//! 15..18. de HIERRO (lingotes + palos; el lingote se funde en Fase 7).
//! 19..22. de DIAMANTE (diamantes + palos).
//! Formas (la receta del hacha no cambió desde Indev 2010-01-29 según la
//! historia de la wiki):
//! - pico:    `MMM / _S_ / _S_`   (3 materiales + 2 palos)
//! - hacha:   `MM_ / MS_ / _S_`   (3 materiales + 2 palos)
//! - pala:    `M__ / _S_`         (1 material + 1 palo; cabe en 2x2)
//! - espada:  `_M_ / _M_ / _S_`   (2 materiales + 1 palo)

use crate::blocks;
use crate::inventory::{Inventory, Slot};
use crate::items;

/// Fase 24: ingrediente comodín «cualquier lana» (blanca o cualquiera de
/// las 15 teñidas) para la receta de la cama 1.0.
pub const ANY_WOOL: u16 = u16::MAX;

fn is_wool_item(id: u16) -> bool {
    id == blocks::WOOL as u16 || (items::ORANGE_WOOL..=items::BLACK_WOOL).contains(&id)
}

fn matches_ingredient(expected: u16, actual: u16) -> bool {
    if expected == ANY_WOOL {
        is_wool_item(actual)
    } else {
        expected == actual
    }
}

/// Tipo de receta.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecipeKind {
    /// Patrón con forma: filas de arriba abajo; cada fila, ítems por
    /// columna (0 = celda vacía). Debe ser rectangular y minimal
    /// (sin filas/columnas vacías en los bordes).
    Shaped { pattern: Vec<Vec<u16>> },
    /// Ingredientes sin forma (cualquier celda, cualquier orden).
    Shapeless { ingredients: Vec<u16> },
}

/// Una receta de fabricación.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recipe {
    /// Nombre original de Minecraft del resultado (para el comando `recipes`).
    pub name: &'static str,
    pub kind: RecipeKind,
    /// Resultado: (ítem, cantidad).
    pub result: (u16, u8),
}

/// Recetas de fabricación disponibles (Java 1.0, ítems del juego).
pub fn recipes() -> Vec<Recipe> {
    let mut out = base_recipes();
    out.extend(tool_recipes());
    out.extend(mob_recipes());
    out.extend(fluid_recipes());
    out.extend(redstone_recipes());
    out.extend(rail_recipes());
    out.extend(fire_recipes());
    out.extend(nether_recipes());
    out.extend(end_recipes());
    // Fase 15A: papel/libro/librería/mesa/lapis/azúcar.
    out.extend(enchanting_recipes());
    // Fase 15B: mesa de brewing + botellas de cristal.
    out.extend(brewing_recipes());
    // Fase 16A: arco + flechas (wiki Bow#Crafting 2011).
    out.extend(bow_recipes());
    // Fase 16B: 16 armaduras (wiki Leather/Iron Ingot 2011).
    out.extend(armor_recipes());
    // Fase 16C: bowl + estofado + Glistering + melón + Bone Meal.
    out.extend(melons_mushrooms_recipes());
    // Fase 16E: escaleras (6→4) + losas (columna 3→3).
    out.extend(stairs_slabs_recipes());
    // Fase 16F: Snow Block (4 snowballs 2×2 → 1; sin receta inversa).
    out.extend(snow_recipes());
    // Fase 17B: Jukebox (8 tablillas + 1 diamante en anillo 3×3).
    out.extend(jukebox_recipes());
    // Fase 18A: 5 azadas + pan (wiki Hoe_2011/Bread_2011).
    out.extend(farm_recipes());
    // Mejora 2: reactivos de pociones (Fermented Spider Eye y Magma
    // Cream; wiki Brewing 2011).
    out.extend(mejora2_potion_recipes());
    // Fase 23: recetas clásicas de 1.0 que faltaban.
    out.extend(fase23_recipes());
    // Fase 24: cama (cualquier lana), semillas de melón y valla de
    // ladrillo del Nether (receta 1.0 previa a 1.5).
    out.extend(fase24_recipes());
    out
}

/// Fase 24: tres recetas 1.0 para ítems/bloques YA presentes en el clon:
/// - **Bed** (wiki Bed_2011): 3 lanas (cualquier color, incluso mezcladas)
///   sobre 3 tablones de roble. `ANY_WOOL` acepta las 16 lanas.
/// - **Melon Seeds** (wiki Melon_Seeds_2011): 1 rodaja de melón → 1 semilla.
/// - **Nether Brick Fence** (wiki 1.0 previa a 1.5): 6 bloques de ladrillo
///   del Nether (2×3) → 6 vallas.
fn fase24_recipes() -> Vec<Recipe> {
    let p = blocks::OAK_PLANKS as u16;
    let nb = blocks::NETHER_BRICK as u16;
    vec![
        Recipe {
            name: "Bed",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![ANY_WOOL, ANY_WOOL, ANY_WOOL],
                    vec![p, p, p],
                ],
            },
            result: (blocks::BED as u16, 1),
        },
        Recipe {
            name: "Melon Seeds",
            kind: RecipeKind::Shapeless {
                ingredients: vec![items::MELON_SLICE],
            },
            result: (items::MELON_SEEDS, 1),
        },
        Recipe {
            name: "Nether Brick Fence",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![nb, nb, nb], vec![nb, nb, nb]],
            },
            result: (blocks::NETHER_BRICK_FENCE as u16, 6),
        },
    ]
}

/// Fase 23 (huecos clásicos de 1.0; wiki Cookie/Sandstone/Clay/Bricks/
/// Stairs/Slab/Compass/Clock/TNT/Cauldron 2011): 11 recetas más.
fn fase23_recipes() -> Vec<Recipe> {
    let sand = blocks::SAND as u16;
    let sandstone = items::SANDSTONE;
    let clay = items::CLAY_BALL;
    let brick = items::BRICK;
    let bricks = items::BRICKS;
    let iron = items::IRON_INGOT;
    let gold = items::GOLD_INGOT;
    let redstone = items::REDSTONE;
    let gunpowder = items::GUNPOWDER;
    let wheat = items::WHEAT;
    let cocoa = items::COCOA_BEANS;
    let stair = |mat: u16, out: u16, name: &'static str| Recipe {
        name,
        kind: RecipeKind::Shaped {
            pattern: vec![
                vec![mat, mat, mat],
                vec![0, mat, mat],
                vec![0, 0, mat],
            ],
        },
        result: (out, 4),
    };
    let slab = |mat: u16, out: u16, name: &'static str| Recipe {
        name,
        kind: RecipeKind::Shaped {
            pattern: vec![vec![0, 0, mat], vec![0, 0, mat], vec![0, 0, mat]],
        },
        result: (out, 3),
    };
    vec![
        // Cookie: trigo + cacao + trigo en fila → 8 galletas.
        Recipe {
            name: "Cookie",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![wheat, cocoa, wheat]],
            },
            result: (items::COOKIE, 8),
        },
        // Sandstone: 4 arena en 2×2 → 1 arenisca.
        Recipe {
            name: "Sandstone",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![sand, sand], vec![sand, sand]],
            },
            result: (sandstone, 1),
        },
        // Clay Block: 4 bolas de arcilla en 2×2 → 1 bloque de arcilla.
        Recipe {
            name: "Clay Block",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![clay, clay], vec![clay, clay]],
            },
            result: (items::CLAY_BLOCK, 1),
        },
        // Bricks: 4 ladrillos en 2×2 → 1 bloque de ladrillos.
        Recipe {
            name: "Bricks",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![brick, brick], vec![brick, brick]],
            },
            result: (bricks, 1),
        },
        stair(brick, items::BRICK_STAIRS, "Brick Stairs"),
        slab(brick, items::BRICK_SLAB, "Brick Slab"),
        slab(sandstone, items::SANDSTONE_SLAB, "Sandstone Slab"),
        // Compass: cruz de 4 lingotes de hierro + polvo de redstone.
        Recipe {
            name: "Compass",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![0, iron, 0],
                    vec![iron, redstone, iron],
                    vec![0, iron, 0],
                ],
            },
            result: (items::COMPASS, 1),
        },
        // Clock: cruz de 4 lingotes de oro + polvo de redstone.
        Recipe {
            name: "Clock",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![0, gold, 0],
                    vec![gold, redstone, gold],
                    vec![0, gold, 0],
                ],
            },
            result: (items::CLOCK, 1),
        },
        // TNT: pólvora y arena alternas en damero 3×3 → 1 TNT.
        Recipe {
            name: "TNT",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![gunpowder, sand, gunpowder],
                    vec![sand, gunpowder, sand],
                    vec![gunpowder, sand, gunpowder],
                ],
            },
            result: (items::TNT, 1),
        },
        // Cauldron: 7 lingotes de hierro en U (3+3 columnas + base).
        Recipe {
            name: "Cauldron",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![iron, 0, iron],
                    vec![iron, 0, iron],
                    vec![iron, iron, iron],
                ],
            },
            result: (items::CAULDRON, 1),
        },
    ]
}

/// Mejora 2 (wiki Brewing 2011): recetas de los dos reactivos nuevos.
/// Fermented Spider Eye = Sugar + Brown Mushroom + Spider Eye; Magma
/// Cream = Blaze Powder + Slimeball (ambas shapeless).
fn mejora2_potion_recipes() -> Vec<Recipe> {
    vec![
        Recipe {
            name: "Fermented Spider Eye",
            kind: RecipeKind::Shapeless {
                ingredients: vec![
                    items::SUGAR,
                    blocks::MUSHROOM_BROWN as u16,
                    items::SPIDER_EYE,
                ],
            },
            result: (items::FERMENTED_SPIDER_EYE, 1),
        },
        Recipe {
            name: "Magma Cream",
            kind: RecipeKind::Shapeless {
                ingredients: vec![items::BLAZE_POWDER, items::SLIMEBALL],
            },
            result: (items::MAGMA_CREAM, 1),
        },
    ]
}

/// Fase 18A (ROADMAP 18A §2): las 5 azadas de la wiki Hoe_2011
/// (rev 207656: «Hoes are crafted using 2 sticks and 2 units of a tool
/// material», rejilla A1=M, B1=M, B2=Palo, B3=Palo) + el pan (wiki
/// Bread_2011 rev 204872: 3 trigos en fila A3,B3,C3 → 1 pan).
/// Patrón minimal 3 filas × 2 columnas (sin columnas vacías en los
/// bordes): [[M,M],[0,Palo],[0,Palo]] — en la rejilla 3×3 ocupa las
/// celdas A1,B1,B2,B3 exactas de la wiki. El pan (1×3) sólo cabe en la
/// mesa de trabajo (correcto: la wiki lo muestra en la rejilla 3×3).
fn farm_recipes() -> Vec<Recipe> {
    let s = items::STICK;
    let planks = blocks::OAK_PLANKS as u16;
    let cobble = blocks::COBBLESTONE as u16;
    let hoe = |name: &'static str, m: u16, result: u16| Recipe {
        name,
        kind: RecipeKind::Shaped {
            pattern: vec![vec![m, m], vec![0, s], vec![0, s]],
        },
        result: (result, 1),
    };
    vec![
        hoe("Wooden Hoe", planks, items::WOODEN_HOE),
        hoe("Stone Hoe", cobble, items::STONE_HOE),
        hoe("Iron Hoe", items::IRON_INGOT, items::IRON_HOE),
        hoe("Golden Hoe", items::GOLD_INGOT, items::GOLDEN_HOE),
        hoe("Diamond Hoe", items::DIAMOND, items::DIAMOND_HOE),
        Recipe {
            name: "Bread",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![items::WHEAT, items::WHEAT, items::WHEAT]],
            },
            result: (items::BREAD, 1),
        },
        // Fase 18B (ROADMAP 18B §2; wiki Cake_2011/Milk_Bucket_2011):
        // 3 Cubos de Leche + 2 Azúcar + 1 Huevo + 3 Trigo → 1 Pastel.
        // La wiki muestra la rejilla 3×3 completa (A1-C1 leche, A2/C2
        // azúcar, B2 huevo, A3-C3 trigo). Los 3 cubos se DEVUELVEN
        // vacíos tras fabricar («the three milk buckets are replaced
        // with empty buckets») — lo hace el llamador del crafteo con
        // `cake_return_buckets` (main.rs), crafting.rs es puro.
        Recipe {
            name: "Cake",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![items::MILK_BUCKET, items::MILK_BUCKET, items::MILK_BUCKET],
                    vec![items::SUGAR, items::EGG, items::SUGAR],
                    vec![items::WHEAT, items::WHEAT, items::WHEAT],
                ],
            },
            result: (items::CAKE, 1),
        },
        // Fase 18C (ROADMAP 18C §2; wiki Fishing_Rod_2011): 3 sticks +
        // 2 string. Rejilla wiki literal: C1=Stick (fila 1, col 3),
        // B2=Stick (fila 2, col 2), C2=String (fila 2, col 3), A3=Stick
        // (fila 3, col 1), C3=String (fila 3, col 3). La caja envolvente
        // es 3×3 completa (los bordes tienen contenido) → el patrón usa
        // la rejilla 3×3 ENTERA con ceros internos; el matcher
        // (`recipe_matches`) recorta rejilla y patrón a sus cajas
        // envolventes y exige coincidencia exacta.
        Recipe {
            name: "Fishing Rod",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![0, 0, items::STICK],
                    vec![0, items::STICK, items::STRING],
                    vec![items::STICK, 0, items::STRING],
                ],
            },
            result: (items::FISHING_ROD, 1),
        },
        // Fase 18D (ROADMAP 18D §2; wiki Saddle_2011): en 1.0 la silla
        // SOLO se encuentra en cofres de mazmorras («Saddles are only
        // found in the chests that inside dungeons») y el clon NO
        // tiene mazmorras — sin receta el logro 10 «When Pigs Fly»
        // sería inalcanzable en supervivencia. La propia wiki
        // especula: «it is likely that a recipe for saddles will be
        // added, with leather as an ingredient». Valor de RELLENO
        // documentado: Shapeless 4 Leather → 1 Saddle.
        Recipe {
            name: "Saddle",
            kind: RecipeKind::Shapeless {
                ingredients: vec![
                    items::LEATHER,
                    items::LEATHER,
                    items::LEATHER,
                    items::LEATHER,
                ],
            },
            result: (items::SADDLE, 1),
        },
        // --- Fase 19 (decoración; ROADMAP 19 §2) ----------------------
        // Pumpkin Seeds (wiki Pumpkin_2011): «In Minecraft 1.0 (and
        // prior Beta 1.9 Prereleases), the ability to craft pumpkins
        // into Pumpkin Seeds was added» — 1 calabaza → 4 semillas
        // (shapeless de UN ingrediente, mismo patrón que Oak Planks).
        Recipe {
            name: "Pumpkin Seeds",
            kind: RecipeKind::Shapeless {
                ingredients: vec![items::PUMPKIN],
            },
            result: (items::PUMPKIN_SEEDS, 4),
        },
        // Jack-O-Lantern (wiki Pumpkin_2011 + Halloween_Update_2011:
        // «Craftable Jack-O-Lanterns»): calabaza + antorcha. VALOR
        // RELLENO documentado: la rejilla wiki muestra disposición
        // vertical (A2 calabaza / A3 antorcha) pero no distingue
        // shaped/shapeless — se implementa SHAPELESS (cualquier
        // disposición funciona).
        Recipe {
            name: "Jack-O-Lantern",
            kind: RecipeKind::Shapeless {
                ingredients: vec![items::PUMPKIN, blocks::TORCH as u16],
            },
            result: (items::JACK_O_LANTERN, 1),
        },
        // --- Fase 20 (barreras; ROADMAP 20 §2) -------------------------
        // Fence (wiki Fence_2011 — snapshot archive.org 2011-11-12):
        // rejilla 2×3 de 6 STICKS → **2** vallas. La salida se
        // decodificó del sprite GridNumbersCSS del snapshot (dígito
        // «2» en la col 1; calibrado con Iron Bars/Glass Pane «16») y
        // se validó con la prosa del combustible («the one and a half
        // wooden planks used to create each fence»: 3 palos/valla ×
        // 0.5 tablones/palo = 1.5 ✓). El matcher shaped recorta a caja
        // envolvente → el bloque 2×3 encaja en cualquier posición de
        // la rejilla 3×3.
        Recipe {
            name: "Fence",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![items::STICK, items::STICK, items::STICK],
                    vec![items::STICK, items::STICK, items::STICK],
                ],
            },
            result: (items::FENCE, 2),
        },
        // Iron Bars (wiki Iron_Bars_2011): 6 lingotes (2 filas × 3) →
        // 16 barras (OA=16 del wikitexto).
        Recipe {
            name: "Iron Bars",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![items::IRON_INGOT, items::IRON_INGOT, items::IRON_INGOT],
                    vec![items::IRON_INGOT, items::IRON_INGOT, items::IRON_INGOT],
                ],
            },
            result: (items::IRON_BARS, 16),
        },
        // Glass Pane (wiki Glass_Pane_2011): 6 vidrios (2 filas × 3) →
        // 16 paneles (OA=16 del wikitexto; «only 6 glass blocks are
        // required to make 16 glass panes»).
        Recipe {
            name: "Glass Pane",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![blocks::GLASS as u16, blocks::GLASS as u16, blocks::GLASS as u16],
                    vec![blocks::GLASS as u16, blocks::GLASS as u16, blocks::GLASS as u16],
                ],
            },
            result: (items::GLASS_PANE, 16),
        },
        // --- Fase 21A (escalera; ROADMAP 21A §2) ------------------------
        // Ladder (wiki Ladder_2011 — rejilla de la tabla de
        // fabricación): A1/C1 + A2/B2/C2 + A3/C3 = **7 STICKS → 2
        // escaleras** (OA=2 del wikitexto). El matcher shaped recorta
        // a caja envolvente → el patrón 3×3 con celdas vacías (0) en
        // B1/C3... encaja en cualquier posición de la rejilla.
        Recipe {
            name: "Ladder",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![items::STICK, 0, items::STICK],
                    vec![items::STICK, items::STICK, items::STICK],
                    vec![items::STICK, 0, items::STICK],
                ],
            },
            result: (items::LADDER, 2),
        },
        // --- Fase 21B (interactivos II; ROADMAP 21B §2) ------------------
        // Trapdoor (wiki Trapdoor_2011 — rejilla wikitext): A2/B2/C2 +
        // A3/B3/C3 = **6 tablones → 2 trampillas** (OA=2 del wikitexto).
        // El matcher shaped recorta SÓLO ceros de borde → los dos ceros
        // de la fila A se recortan y el patrón encaja en la rejilla.
        Recipe {
            name: "Trapdoor",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![0, 0, 0],
                    vec![planks, planks, planks],
                    vec![planks, planks, planks],
                ],
            },
            result: (items::TRAPDOOR, 2),
        },
        // Fence Gate (wiki Fence_Gate_2011 — rejilla reconstruida del
        // HTML archivado 2011-11-13: tr#0 vacía, tr#1/tr#2 =
        // Stick-Plank-Stick): `[. . . / S P S / S P S]` = **4 palos +
        // 2 tablones → 1 portón** (OA=1). Los ceros INTERNOS de la
        // fila A se preservan (precedente 21A escalera).
        Recipe {
            name: "Fence Gate",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![0, 0, 0],
                    vec![s, planks, s],
                    vec![s, planks, s],
                ],
            },
            result: (items::FENCE_GATE, 1),
        },
        // --- Fase 22A (tintes; ROADMAP 22A §2) --------------------------
        // Tintes DIRECTOS de flores (wiki Flower_2011 / Dye_2011): rosa
        // → Rose Red ×2, diente de león → Dandelion Yellow ×2 (OA=2 del
        // wikitexto). Sin receta: azul = LAPIS y blanco = BONE_MEAL son
        // tintes DIRECTOS («can be used immediately» — wiki
        // Lapis_Lazuli_2011).
        Recipe {
            name: "Rose Red",
            kind: RecipeKind::Shapeless {
                ingredients: vec![items::ROSE],
            },
            result: (items::ROSE_RED, 2),
        },
        Recipe {
            name: "Dandelion Yellow",
            kind: RecipeKind::Shapeless {
                ingredients: vec![items::DANDELION],
            },
            result: (items::DANDELION_YELLOW, 2),
        },
        // Tintes SECUNDARIOS ×1 (wiki Dye_2011 «Dyes» — combinaciones
        // de dos tintes primarios; «placement doesn't matter» →
        // Shapeless).
        Recipe {
            name: "Orange Dye",
            kind: RecipeKind::Shapeless {
                ingredients: vec![items::ROSE_RED, items::DANDELION_YELLOW],
            },
            result: (items::ORANGE_DYE, 1),
        },
        Recipe {
            name: "Cyan Dye",
            kind: RecipeKind::Shapeless {
                ingredients: vec![items::CACTUS_GREEN, items::LAPIS],
            },
            result: (items::CYAN_DYE, 1),
        },
        Recipe {
            name: "Purple Dye",
            kind: RecipeKind::Shapeless {
                ingredients: vec![items::ROSE_RED, items::LAPIS],
            },
            result: (items::PURPLE_DYE, 1),
        },
        Recipe {
            name: "Gray Dye",
            kind: RecipeKind::Shapeless {
                ingredients: vec![items::BONE_MEAL, items::INK_SAC],
            },
            result: (items::GRAY_DYE, 1),
        },
        Recipe {
            name: "Light Blue Dye",
            kind: RecipeKind::Shapeless {
                ingredients: vec![items::BONE_MEAL, items::LAPIS],
            },
            result: (items::LIGHT_BLUE_DYE, 1),
        },
        Recipe {
            name: "Pink Dye",
            kind: RecipeKind::Shapeless {
                ingredients: vec![items::BONE_MEAL, items::ROSE_RED],
            },
            result: (items::PINK_DYE, 1),
        },
        Recipe {
            name: "Lime Dye",
            kind: RecipeKind::Shapeless {
                ingredients: vec![items::CACTUS_GREEN, items::BONE_MEAL],
            },
            result: (items::LIME_DYE, 1),
        },
        // Tintes TERCIARIOS ×1 (mezclas de dos tintes secundarios).
        Recipe {
            name: "Magenta Dye",
            kind: RecipeKind::Shapeless {
                ingredients: vec![items::PURPLE_DYE, items::PINK_DYE],
            },
            result: (items::MAGENTA_DYE, 1),
        },
        Recipe {
            name: "Light Gray Dye",
            kind: RecipeKind::Shapeless {
                ingredients: vec![items::BONE_MEAL, items::GRAY_DYE],
            },
            result: (items::LIGHT_GRAY_DYE, 1),
        },
        // ALTERNATIVAS ×1 (la wiki Dye lista varias mezclas que llegan
        // al mismo tinte — las dos primeras se quedan con la receta
        // corta; estas son las largas): magenta por rose red ×2 +
        // bone meal + lapis; gris claro por bone meal ×2 + ink sac.
        Recipe {
            name: "Magenta Dye (Alternate)",
            kind: RecipeKind::Shapeless {
                ingredients: vec![
                    items::ROSE_RED,
                    items::ROSE_RED,
                    items::BONE_MEAL,
                    items::LAPIS,
                ],
            },
            result: (items::MAGENTA_DYE, 1),
        },
        Recipe {
            name: "Light Gray Dye (Alternate)",
            kind: RecipeKind::Shapeless {
                ingredients: vec![items::BONE_MEAL, items::BONE_MEAL, items::INK_SAC],
            },
            result: (items::LIGHT_GRAY_DYE, 1),
        },
        // COCOA BEANS (wiki Cocoa_Beans_2011): «found in dungeon
        // chests» (80% de los cofres) y el clon NO tiene mazmorras →
        // receta de RELLENO documentada (precedente Saddle 18D):
        // Shapeless caña de azúcar + trigo → 1 cacao.
        Recipe {
            name: "Cocoa Beans",
            kind: RecipeKind::Shapeless {
                ingredients: vec![blocks::SUGAR_CANE as u16, items::WHEAT],
            },
            result: (items::COCOA_BEANS, 1),
        },
        // --- Fase 22B (ROADMAP 22B §2; wiki Wool_2011/Dye_2011) -------
        // Teñido de lana: «The placement of the wool block and dye
        // doesn't matter» = SHAPELESS [lana blanca, tinte] → 1 lana
        // de color. Cada tinte tiñe SU color (ink sac→negra, rosa→
        // roja, cactus→verde, cacao→marrón, lapis→azul, hueso meal→
        // blanca = NO-OP sobre lana blanca: SIN receta, documentado).
        Recipe {
            name: "Orange Wool",
            kind: RecipeKind::Shapeless {
                ingredients: vec![blocks::WOOL as u16, items::ORANGE_DYE],
            },
            result: (items::ORANGE_WOOL, 1),
        },
        Recipe {
            name: "Magenta Wool",
            kind: RecipeKind::Shapeless {
                ingredients: vec![blocks::WOOL as u16, items::MAGENTA_DYE],
            },
            result: (items::MAGENTA_WOOL, 1),
        },
        Recipe {
            name: "Light Blue Wool",
            kind: RecipeKind::Shapeless {
                ingredients: vec![blocks::WOOL as u16, items::LIGHT_BLUE_DYE],
            },
            result: (items::LIGHT_BLUE_WOOL, 1),
        },
        Recipe {
            name: "Yellow Wool",
            kind: RecipeKind::Shapeless {
                ingredients: vec![blocks::WOOL as u16, items::DANDELION_YELLOW],
            },
            result: (items::YELLOW_WOOL, 1),
        },
        Recipe {
            name: "Lime Wool",
            kind: RecipeKind::Shapeless {
                ingredients: vec![blocks::WOOL as u16, items::LIME_DYE],
            },
            result: (items::LIME_WOOL, 1),
        },
        Recipe {
            name: "Pink Wool",
            kind: RecipeKind::Shapeless {
                ingredients: vec![blocks::WOOL as u16, items::PINK_DYE],
            },
            result: (items::PINK_WOOL, 1),
        },
        Recipe {
            name: "Gray Wool",
            kind: RecipeKind::Shapeless {
                ingredients: vec![blocks::WOOL as u16, items::GRAY_DYE],
            },
            result: (items::GRAY_WOOL, 1),
        },
        Recipe {
            name: "Light Gray Wool",
            kind: RecipeKind::Shapeless {
                ingredients: vec![blocks::WOOL as u16, items::LIGHT_GRAY_DYE],
            },
            result: (items::LIGHT_GRAY_WOOL, 1),
        },
        Recipe {
            name: "Cyan Wool",
            kind: RecipeKind::Shapeless {
                ingredients: vec![blocks::WOOL as u16, items::CYAN_DYE],
            },
            result: (items::CYAN_WOOL, 1),
        },
        Recipe {
            name: "Purple Wool",
            kind: RecipeKind::Shapeless {
                ingredients: vec![blocks::WOOL as u16, items::PURPLE_DYE],
            },
            result: (items::PURPLE_WOOL, 1),
        },
        Recipe {
            name: "Blue Wool",
            kind: RecipeKind::Shapeless {
                ingredients: vec![blocks::WOOL as u16, items::LAPIS],
            },
            result: (items::BLUE_WOOL, 1),
        },
        Recipe {
            name: "Brown Wool",
            kind: RecipeKind::Shapeless {
                ingredients: vec![blocks::WOOL as u16, items::COCOA_BEANS],
            },
            result: (items::BROWN_WOOL, 1),
        },
        Recipe {
            name: "Green Wool",
            kind: RecipeKind::Shapeless {
                ingredients: vec![blocks::WOOL as u16, items::CACTUS_GREEN],
            },
            result: (items::GREEN_WOOL, 1),
        },
        Recipe {
            name: "Red Wool",
            kind: RecipeKind::Shapeless {
                ingredients: vec![blocks::WOOL as u16, items::ROSE_RED],
            },
            result: (items::RED_WOOL, 1),
        },
        Recipe {
            name: "Black Wool",
            kind: RecipeKind::Shapeless {
                ingredients: vec![blocks::WOOL as u16, items::INK_SAC],
            },
            result: (items::BLACK_WOOL, 1),
        },
    ]
}

/// Las 6 recetas de bloques/ítems básicos (Fase 5).
fn base_recipes() -> Vec<Recipe> {
    let p = blocks::OAK_PLANKS as u16;
    let c = blocks::COBBLESTONE as u16;
    vec![
        Recipe {
            name: "Oak Planks",
            kind: RecipeKind::Shapeless {
                ingredients: vec![blocks::OAK_LOG as u16],
            },
            result: (p, 4),
        },
        Recipe {
            name: "Stick",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![p], vec![p]],
            },
            result: (items::STICK, 4),
        },
        Recipe {
            name: "Crafting Table",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![p, p], vec![p, p]],
            },
            result: (blocks::CRAFTING_TABLE as u16, 1),
        },
        Recipe {
            name: "Torch",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![items::COAL], vec![items::STICK]],
            },
            result: (blocks::TORCH as u16, 4),
        },
        Recipe {
            name: "Chest",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![p, p, p], vec![p, 0, p], vec![p, p, p]],
            },
            result: (blocks::CHEST as u16, 1),
        },
        Recipe {
            name: "Furnace",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![c, c, c], vec![c, 0, c], vec![c, c, c]],
            },
            result: (blocks::FURNACE as u16, 1),
        },
    ]
}

/// Las 16 recetas de herramientas (Fase 6; wiki Pickaxe/Axe/Shovel/Sword).
/// Materiales: madera = tablones, piedra = adoquines, hierro = lingotes
/// (se funden en el horno, Fase 7), diamante = diamantes.
fn tool_recipes() -> Vec<Recipe> {
    let s = items::STICK;
    items::TOOLS
        .iter()
        .map(|&(id, kind, material)| {
            let m = match material {
                items::Material::Wood => blocks::OAK_PLANKS as u16,
                items::Material::Stone => blocks::COBBLESTONE as u16,
                items::Material::Iron => items::IRON_INGOT,
                items::Material::Diamond => items::DIAMOND,
            };
            let pattern = match kind {
                items::ToolKind::Pickaxe => vec![vec![m, m, m], vec![0, s, 0], vec![0, s, 0]],
                items::ToolKind::Axe => vec![vec![m, m, 0], vec![m, s, 0], vec![0, s, 0]],
                items::ToolKind::Shovel => vec![vec![m, 0, 0], vec![0, s, 0]],
                items::ToolKind::Sword => vec![vec![0, m, 0], vec![0, m, 0], vec![0, s, 0]],
            };
            Recipe {
                name: items::name(id),
                kind: RecipeKind::Shaped { pattern },
                result: (id, 1),
            }
        })
        .collect()
}

/// Recetas de la Fase 11 (flujos): el Cubo con 3 lingotes de hierro en V
/// (wiki Bucket 2011: A2 + C2 + B3 — fila del medio a los lados y fila
/// inferior al centro; el recorte a la caja envolvente lo deja 2x3). Los
/// cubos con agua/lava NO se fabrican: se obtienen usando el cubo sobre
/// una fuente de fluido (wiki: "Water and lava buckets can only be
/// obtained by using the bucket on a source block").
fn fluid_recipes() -> Vec<Recipe> {
    let m = items::IRON_INGOT;
    vec![Recipe {
        name: "Bucket",
        kind: RecipeKind::Shaped {
            pattern: vec![vec![m, 0, m], vec![0, m, 0]],
        },
        result: (items::BUCKET, 1),
    }]
}

/// Recetas de la Fase 12 (redstone y mecanismos), con los patrones exactos
/// de la wiki 2011:
/// - Palanca (wiki Lever): stick + adoquín en vertical (A2=stick, A3=cobble).
/// - Botón de piedra (wiki Button): 2 piedras en vertical (A2+A3).
/// - Placas de presión (wiki Pressure Plates): "two wooden planks/stone
///   placed side by side" (desde Beta 1.3; antes requerían tres).
/// - Antorcha de redstone (wiki Redstone Torch): polvo + stick en vertical.
/// - Repetidor (wiki Redstone Dust §crafting): antorchas-polvo-antorchas
///   sobre piedra×3.
/// - Puerta de madera (wiki Wooden Door): 6 tablones (2 columnas × 3 filas).
fn redstone_recipes() -> Vec<Recipe> {
    let p = blocks::OAK_PLANKS as u16;
    let s = blocks::STONE as u16;
    let c = blocks::COBBLESTONE as u16;
    let st = items::STICK;
    let d = items::REDSTONE;
    let t = items::REDSTONE_TORCH;
    vec![
        Recipe {
            name: "Lever",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![st], vec![c]],
            },
            result: (items::LEVER, 1),
        },
        Recipe {
            name: "Stone Button",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![s], vec![s]],
            },
            result: (items::STONE_BUTTON, 1),
        },
        Recipe {
            name: "Pressure Plate",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![p, p]],
            },
            result: (items::WOOD_PRESSURE_PLATE, 1),
        },
        Recipe {
            name: "Stone Pressure Plate",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![s, s]],
            },
            result: (items::STONE_PRESSURE_PLATE, 1),
        },
        Recipe {
            name: "Redstone Torch",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![d], vec![st]],
            },
            result: (items::REDSTONE_TORCH, 1),
        },
        Recipe {
            name: "Redstone Repeater",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![t, d, t], vec![s, s, s]],
            },
            result: (items::REDSTONE_REPEATER, 1),
        },
        Recipe {
            name: "Wooden Door",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![p, p], vec![p, p], vec![p, p]],
            },
            result: (items::WOOD_DOOR, 1),
        },
    ]
}

/// Recetas de la Fase 12B (raíles y vagonetas), con los patrones exactos
/// de la wiki 2011:
/// - Raíl (wiki Rail): "16 track pieces ... from 6 Iron Ingots and 1
///   Stick": hierros en las esquinas + laterales, stick en el centro.
/// - Raíl propulsado (wiki Powered Rail): 6 lingotes de ORO + stick +
///   polvo de redstone (el polvo va abajo-centro).
/// - Raíl de detector (wiki Detector Rail): como el normal pero con una
///   placa de presión de piedra en el centro y polvo abajo.
/// - Vagoneta (wiki Minecart): 5 lingotes (hierro arriba-laterales +
///   fila inferior completa).
/// - Vagoneta con horno (wiki Minecart with Furnace): horno sobre
///   vagoneta (vertical 1x2, sin mesa de trabajo).
/// - Vagoneta con cofre (wiki Minecart with Chest, Fase 12C): cofre
///   sobre vagoneta (vertical 1x2, sin mesa de trabajo).
fn rail_recipes() -> Vec<Recipe> {
    let m = items::IRON_INGOT;
    let g = items::GOLD_INGOT;
    let st = items::STICK;
    let d = items::REDSTONE;
    vec![
        Recipe {
            name: "Rail",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![m, 0, m], vec![m, st, m], vec![m, 0, m]],
            },
            result: (blocks::RAIL as u16, 16),
        },
        Recipe {
            name: "Powered Rail",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![g, 0, g], vec![g, st, g], vec![g, d, g]],
            },
            result: (blocks::POWERED_RAIL as u16, 6),
        },
        Recipe {
            name: "Detector Rail",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![m, 0, m],
                    vec![m, items::STONE_PRESSURE_PLATE, m],
                    vec![m, d, m],
                ],
            },
            result: (blocks::DETECTOR_RAIL as u16, 6),
        },
        Recipe {
            name: "Minecart",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![0, 0, 0], vec![m, 0, m], vec![m, m, m]],
            },
            result: (items::MINECART, 1),
        },
        Recipe {
            name: "Minecart with Furnace",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![blocks::FURNACE as u16], vec![items::MINECART]],
            },
            result: (items::MINECART_FURNACE, 1),
        },
        // Fase 12C (wiki Minecart with Chest): cofre sobre vagoneta.
        Recipe {
            name: "Minecart with Chest",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![blocks::CHEST as u16], vec![items::MINECART]],
            },
            result: (items::MINECART_CHEST, 1),
        },
    ]
}

/// Recetas de la Fase 13A (fuego): el Flint and Steel (wiki Flint and
/// Steel, data=259) se fabrica con 1 lingote de hierro + 1 sílex. La
/// wiki 2011 lo dibuja como A2 (lingote) + B3 (sílex) con la notación
/// del proyecto (letra = columna, número = fila; cf. Bucket/Lever):
/// lingote en (fila 1, col 0) = celda 3 y sílex en (fila 2, col 1) =
/// celda 7 en orden fila-mayor. Tras `trim_pattern` la caja envolvente
/// es la diagonal 2×2 (hierro arriba-izquierda, sílex abajo-derecha),
/// así que la receta TAMBIÉN cabe en la rejilla 2×2 del inventario.
/// SIN espejado: la invertida (sílex arriba-izquierda) NO fabrica
/// (decisión documentada de la Fase 5: Java 1.0 no espejaba).
fn fire_recipes() -> Vec<Recipe> {
    vec![Recipe {
        name: "Flint and Steel",
        kind: RecipeKind::Shaped {
            pattern: vec![
                vec![0, 0, 0],
                vec![items::IRON_INGOT, 0, 0],
                vec![0, items::FLINT, 0],
            ],
        },
        result: (items::FLINT_AND_STEEL, 1),
    }]
}

/// Recetas de la Fase 13C (Nether). Wiki Glowstone (Crafting): 4 Polvo
/// de Glowstone en 2x2 (A2+B2+A3+B3) re-fabrican el bloque ("the amount
/// of Glowstone Dust needed to craft a Glowstone Block changed from nine
/// to four" en beta 1.6.6 — este clon nace ya con la receta de 4).
/// Fase 13D: las dos recetas de Pepita de Oro (wiki Gold Nugget,
/// Crafting): 9 pepitas en 3x3 -> 1 Lingote de Oro ("making Gold a
/// renewable ore") y 1 Lingote -> 9 pepitas.
fn nether_recipes() -> Vec<Recipe> {
    let d = items::GLOWSTONE_DUST;
    let n = items::GOLD_NUGGET;
    let g = items::GOLD_INGOT;
    vec![
        Recipe {
            name: "Glowstone",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![d, d], vec![d, d]],
            },
            result: (blocks::GLOWSTONE as u16, 1),
        },
        Recipe {
            name: "Gold Ingot",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![n, n, n], vec![n, n, n], vec![n, n, n]],
            },
            result: (g, 1),
        },
        Recipe {
            name: "Gold Nugget",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![g]],
            },
            result: (n, 9),
        },
    ]
}

/// Recetas de la Fase 14A (El End). Wiki Stone Bricks (Crafting): 4
/// Piedra en 2x2 (A2+B2+A3+B3) → 4 Stone Brick, "without a Crafting
/// Table". Wiki Blaze Powder: 1 Vara de Blaze → 2 de polvo ("crafting
/// two at a time"). Wiki Eye of Ender + Ender Pearl: Perla + Polvo SIN
/// FORMA → 1 ojo ("the placement of the Blaze Powder and Ender Pearl
/// doesn't matter as long as they are both in the crafting grid").
fn end_recipes() -> Vec<Recipe> {
    let s = blocks::STONE as u16;
    vec![
        Recipe {
            name: "Stone Brick",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![s, s], vec![s, s]],
            },
            result: (blocks::STONE_BRICK as u16, 4),
        },
        Recipe {
            name: "Blaze Powder",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![items::BLAZE_ROD]],
            },
            result: (items::BLAZE_POWDER, 2),
        },
        Recipe {
            name: "Eye of Ender",
            kind: RecipeKind::Shapeless {
                ingredients: vec![items::ENDER_PEARL, items::BLAZE_POWDER],
            },
            result: (items::EYE_OF_ENDER, 1),
        },
    ]
}

/// Recetas de la Fase 15A (papel/libro/encantamientos). Wiki 2011:
/// - **Paper**: 3 cañas de azúcar en fila → 3 papel (wiki Paper).
/// - **Book**: 3 papeles en columna → 1 libro (wiki Book: "Books are
///   crafted from paper"; SIN cuero en 1.0).
/// - **Bookshelf**: 6 tablones (filas 1 y 3) + 3 libros (fila 2) → 1.
/// - **Enchantment Table**: libro arriba-centro + diamante/obsidiana/
///   diamante + 3 obsidiana abajo → 1 (receta estable documentada en
///   ROADMAP 15A §4).
/// - **Lapis Block**: 3×3 lapislázuli → 1 (wiki Lapis Lazuli: "A lapis
///   lazuli block can be formed by filling a crafting grid with 9 dye
///   pieces").
/// - **Sugar**: 1 caña → 1 azúcar (wiki Sugar Cane).
fn enchanting_recipes() -> Vec<Recipe> {
    let cane = blocks::SUGAR_CANE as u16;
    let planks = blocks::OAK_PLANKS as u16;
    let obsidian = blocks::OBSIDIAN as u16;
    vec![
        Recipe {
            name: "Paper",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![cane, cane, cane]],
            },
            result: (items::PAPER, 3),
        },
        Recipe {
            name: "Sugar",
            kind: RecipeKind::Shapeless {
                ingredients: vec![cane],
            },
            result: (items::SUGAR, 1),
        },
        Recipe {
            name: "Book",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![items::PAPER], vec![items::PAPER], vec![items::PAPER]],
            },
            result: (items::BOOK, 1),
        },
        Recipe {
            name: "Bookshelf",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![planks, planks, planks],
                    vec![items::BOOK, items::BOOK, items::BOOK],
                    vec![planks, planks, planks],
                ],
            },
            result: (blocks::BOOKSHELF as u16, 1),
        },
        Recipe {
            name: "Lapis Lazuli Block",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![items::LAPIS, items::LAPIS, items::LAPIS],
                    vec![items::LAPIS, items::LAPIS, items::LAPIS],
                    vec![items::LAPIS, items::LAPIS, items::LAPIS],
                ],
            },
            result: (blocks::LAPIS_BLOCK as u16, 1),
        },
        Recipe {
            name: "Enchantment Table",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![0, items::BOOK, 0],
                    vec![items::DIAMOND, obsidian, items::DIAMOND],
                    vec![obsidian, obsidian, obsidian],
                ],
            },
            result: (blocks::ENCHANTMENT_TABLE as u16, 1),
        },
    ]
}

/// Recetas de la Fase 15B (wiki Brewing Stand / Glass Bottle):
/// - **Brewing Stand**:vara de Blaze arriba-centro + 3 adoquines abajo
///   (patrón vanilla: `_B_ / CCC`).
/// - **Glass Bottle**:3 vidrios en V (`G_G / _G_`) → **3** botellas
///   (wiki Glass Bottle: la receta da 3; requiere mesa de trabajo por
///   el ancho 3).
fn brewing_recipes() -> Vec<Recipe> {
    let cobble = blocks::COBBLESTONE as u16;
    let glass = blocks::GLASS as u16;
    vec![
        Recipe {
            name: "Brewing Stand",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![0, items::BLAZE_ROD, 0],
                    vec![cobble, cobble, cobble],
                ],
            },
            result: (blocks::BREWING_STAND as u16, 1),
        },
        Recipe {
            name: "Glass Bottle",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![glass, 0, glass], vec![0, glass, 0]],
            },
            result: (items::GLASS_BOTTLE, 3),
        },
    ]
}

/// Recetas de la Fase 16A (wiki Bow 2011, sección Crafting — grids
/// EXACTOS de la revisión 207868 de 2011-11-19).
fn bow_recipes() -> Vec<Recipe> {
    vec![
        // Bow: sticks + string.
        //   A1=· B1=Stick C1=String / A2=Stick B2=· C2=String /
        //   A3=· B3=Stick C3=String → Bow.
        Recipe {
            name: "Bow",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![0, items::STICK, items::STRING],
                    vec![items::STICK, 0, items::STRING],
                    vec![0, items::STICK, items::STRING],
                ],
            },
            result: (items::BOW, 1),
        },
        // Arrow: flint + stick + feather (columna central).
        //   A1=· B1=Flint C1=· / A2=· B2=Stick C2=· / A3=· B3=Feather
        //   C3=· → Arrow ×4 (wiki: "Output = Arrow |OA= 4").
        Recipe {
            name: "Arrow",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![0, items::FLINT, 0],
                    vec![0, items::STICK, 0],
                    vec![0, items::FEATHER, 0],
                ],
            },
            result: (items::ARROW, 4),
        },
    ]
}

/// Las 16 recetas de armadura (Fase 16B; wiki Leather_2011 rev 186640 +
/// Iron_Ingot_2011 rev 194017 — rejillas EXACTAS, idénticas para los 4
/// materiales). Set completo = 24 unidades (wiki Armor 2011: "It takes
/// 24 units of material to make a full set"): 5+8+7+4.
/// - cap/yelmo (5):    fila central ×3 + inferior ×2 (laterales)
/// - tunic/pechera (8): superior ×2 (laterales) + central ×3 + inferior ×3
/// - pants/pildoras (7): central ×3 + inferior ×2 (laterales) ×2 filas
/// - botas (4):         inferior ×2 (laterales) ×2 filas
fn armor_recipes() -> Vec<Recipe> {
    // Formas (fila-mayor; 0 = vacío, 1 = material).
    const CAP: [[u8; 3]; 3] = [[0, 0, 0], [1, 1, 1], [1, 0, 1]];
    const TUNIC: [[u8; 3]; 3] = [[1, 0, 1], [1, 1, 1], [1, 1, 1]];
    const PANTS: [[u8; 3]; 3] = [[1, 1, 1], [1, 0, 1], [1, 0, 1]];
    const BOOTS: [[u8; 3]; 3] = [[0, 0, 0], [1, 0, 1], [1, 0, 1]];
    // (nombre, id, material, forma) — orden material-mayor, el mismo de
    // ARMOR_ITEMS en items.rs.
    const DEFS: [(&str, u16, u16, usize); 16] = [
        ("Leather Cap", items::LEATHER_CAP, items::LEATHER, 0),
        ("Leather Tunic", items::LEATHER_TUNIC, items::LEATHER, 1),
        ("Leather Pants", items::LEATHER_PANTS, items::LEATHER, 2),
        ("Leather Boots", items::LEATHER_BOOTS, items::LEATHER, 3),
        ("Iron Helmet", items::IRON_HELMET, items::IRON_INGOT, 0),
        ("Iron Chestplate", items::IRON_CHESTPLATE, items::IRON_INGOT, 1),
        ("Iron Leggings", items::IRON_LEGGINGS, items::IRON_INGOT, 2),
        ("Iron Boots", items::IRON_BOOTS, items::IRON_INGOT, 3),
        ("Golden Helmet", items::GOLDEN_HELMET, items::GOLD_INGOT, 0),
        ("Golden Chestplate", items::GOLDEN_CHESTPLATE, items::GOLD_INGOT, 1),
        ("Golden Leggings", items::GOLDEN_LEGGINGS, items::GOLD_INGOT, 2),
        ("Golden Boots", items::GOLDEN_BOOTS, items::GOLD_INGOT, 3),
        ("Diamond Helmet", items::DIAMOND_HELMET, items::DIAMOND, 0),
        ("Diamond Chestplate", items::DIAMOND_CHESTPLATE, items::DIAMOND, 1),
        ("Diamond Leggings", items::DIAMOND_LEGGINGS, items::DIAMOND, 2),
        ("Diamond Boots", items::DIAMOND_BOOTS, items::DIAMOND, 3),
    ];
    let shapes = [CAP, TUNIC, PANTS, BOOTS];
    DEFS
        .iter()
        .map(|&(name, id, mat, sh)| Recipe {
            name,
            kind: RecipeKind::Shaped {
                pattern: shapes[sh]
                    .iter()
                    .map(|row| {
                        row.iter()
                            .map(|&c| if c == 1 { mat } else { 0 })
                            .collect()
                    })
                    .collect(),
            },
            result: (id, 1),
        })
        .collect()
}

/// Recetas de la Fase 16C (wiki Bowl_2011 rev 201223,
/// Mushroom_Stew_2011 rev 204916, Melon_Slice_2011 rev 204360,
/// Melon_2011, Bone_Meal_2011 rev 204678). 5 recetas: 71 → 76.
fn melons_mushrooms_recipes() -> Vec<Recipe> {
    let p = blocks::OAK_PLANKS as u16;
    let slice = items::MELON_SLICE;
    vec![
        // Bowl: 3 tablillas en V (wiki Bowl_2011: A2/C2/B3 → rejilla
        // "X.X" / ".X.", mesa de fabricación) → 4 bowls.
        Recipe {
            name: "Bowl",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![p, 0, p], vec![0, p, 0]],
            },
            result: (items::BOWL, 4),
        },
        // Mushroom Stew: hongos marrón + rojo + bowl. La wiki 2011
        // muestra una COLUMNA con los hongos listados de forma
        // interchangeable ("Red Mushroom,Brown Mushroom" en B1/B2) —
        // implementada como SHAPELESS (orden/posición irrelevantes,
        // funciona también en la rejilla 2×2; matiz documentado en
        // ROADMAP 16C §8). Devuelve el bowl al comerse (lo hace
        // `try_eat`, no la receta).
        Recipe {
            name: "Mushroom Stew",
            kind: RecipeKind::Shapeless {
                ingredients: vec![
                    blocks::MUSHROOM_BROWN as u16,
                    blocks::MUSHROOM_RED as u16,
                    items::BOWL,
                ],
            },
            result: (items::MUSHROOM_STEW, 1),
        },
        // Glistering Melon: rodaja + pepita de oro (wiki
        // Melon_Slice_2011: rejilla A2=rodaja, B2=pepita — orden
        // exacto; las 8 pepitas son de 1.6.1, fuera de alcance).
        Recipe {
            name: "Glistering Melon",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![slice, items::GOLD_NUGGET]],
            },
            result: (items::GLISTERING_MELON, 1),
        },
        // Melon (bloque): 9 rodajas en 3×3 (wiki Melon_2011/Slice).
        Recipe {
            name: "Melon",
            kind: RecipeKind::Shaped {
                pattern: vec![
                    vec![slice, slice, slice],
                    vec![slice, slice, slice],
                    vec![slice, slice, slice],
                ],
            },
            result: (blocks::MELON as u16, 1),
        },
        // Bone Meal: 1 hueso → 3 (wiki Bone_Meal_2011: OA=3).
        Recipe {
            name: "Bone Meal",
            kind: RecipeKind::Shapeless {
                ingredients: vec![items::BONE],
            },
            result: (items::BONE_MEAL, 3),
        },
    ]
}

/// Recetas de la Fase 10 (mobs): la Lana se fabrica con 4 hilos (receta
/// Beta 1.6; wiki Wool) y las Tijeras con 2 lingotes en diagonal (wiki
/// Shears: A3 + B2).
fn mob_recipes() -> Vec<Recipe> {
    let s = items::STRING;
    let m = items::IRON_INGOT;
    vec![
        Recipe {
            name: "Wool",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![s, s], vec![s, s]],
            },
            result: (blocks::WOOL as u16, 1),
        },
        Recipe {
            name: "Shears",
            kind: RecipeKind::Shaped {
                pattern: vec![vec![0, m], vec![m, 0]],
            },
            result: (items::SHEARS, 1),
        },
    ]
}

/// Fase 16E (wiki Stairs_2011 rev 202173 §Crafting + Slab_2011 rev
/// 207870 §Crafting): 8 recetas — 4 de ESCALERAS (6 materiales → 4:
/// fila superior completa + fila media las 2 derechas + fila inferior
/// la derecha) y 4 de LOSAS (3 materiales en columna → 3). SIN
/// receta de losa DOBLE (sólo se obtiene apilando dos losas iguales —
/// wiki Slab: "Two slabs of the same type ... can be placed one on
/// top of the other"). 76 → 84.
fn stairs_slabs_recipes() -> Vec<Recipe> {
    let plank = blocks::OAK_PLANKS as u16;
    let cobble = blocks::COBBLESTONE as u16;
    let sbrick = blocks::STONE_BRICK as u16;
    let nbrick = blocks::NETHER_BRICK as u16;
    let stone = blocks::STONE as u16;
    // Escalera: patrón wiki (A1..A3 + B2,B3 + C3) → 4.
    let stair = |mat: u16, out: u16, name: &'static str| Recipe {
        name,
        kind: RecipeKind::Shaped {
            pattern: vec![
                vec![mat, mat, mat],
                vec![0, mat, mat],
                vec![0, 0, mat],
            ],
        },
        result: (out, 4),
    };
    // Losa: columna de 3 (wiki Slab: A3/B3/C3) → 3. El matcher
    // recorta la caja envolvente → columna 1×3.
    let slab = |mat: u16, out: u16, name: &'static str| Recipe {
        name,
        kind: RecipeKind::Shaped {
            pattern: vec![vec![0, 0, mat], vec![0, 0, mat], vec![0, 0, mat]],
        },
        result: (out, 3),
    };
    vec![
        stair(plank, blocks::WOOD_STAIRS as u16, "Wooden Stairs"),
        stair(cobble, blocks::COBBLE_STAIRS as u16, "Cobblestone Stairs"),
        stair(sbrick, blocks::STONE_BRICK_STAIRS as u16, "Stone Brick Stairs"),
        stair(nbrick, blocks::NETHER_BRICK_STAIRS as u16, "Nether Brick Stairs"),
        slab(stone, blocks::STONE_SLAB as u16, "Stone Slab"),
        slab(plank, blocks::WOOD_SLAB as u16, "Wooden Slab"),
        slab(cobble, blocks::COBBLE_SLAB as u16, "Cobblestone Slab"),
        slab(sbrick, blocks::STONE_BRICK_SLAB as u16, "Stone Brick Slab"),
    ]
}

/// Fase 16F (wiki Snow_Block_2011 rev 188777): la Snow Block se
/// fabrica con 4 Snowballs en rejilla 2×2 ("They are crafted from 4
/// snowballs") → 1 bloque. "You cannot reverse the crafting process"
/// — NO existe la receta inversa (romper el bloque con pala suelta
/// las 4 snowballs, pero eso es un DROP, no una receta). ROADMAP
/// 16F §3.11.
fn snow_recipes() -> Vec<Recipe> {
    let ball = items::SNOWBALL;
    vec![Recipe {
        name: "Snow Block",
        kind: RecipeKind::Shaped {
            pattern: vec![vec![ball, ball], vec![ball, ball]],
        },
        result: (blocks::SNOW_BLOCK as u16, 1),
    }]
}

/// Fase 17B (wiki Jukebox_2011 rev 205714): «crafted with 8 Wooden
/// Planks and 1 Diamond» — anillo 3×3 de 8 tablillas + 1 diamante en
/// el centro → 1 Jukebox. Patrón 3×3 (requiere mesa de fabricación,
/// fiel a vanilla). ROADMAP 17B §5.
fn jukebox_recipes() -> Vec<Recipe> {
    let p = blocks::OAK_PLANKS as u16;
    vec![Recipe {
        name: "Jukebox",
        kind: RecipeKind::Shaped {
            pattern: vec![vec![p, p, p], vec![p, items::DIAMOND, p], vec![p, p, p]],
        },
        result: (blocks::JUKEBOX as u16, 1),
    }]
}

/// IDs de ítem de cada celda de la rejilla (0 = vacía).
pub fn grid_ids(grid: &[Slot]) -> Vec<u16> {
    grid.iter()
        .map(|s| if s.is_empty() { 0 } else { s.item })
        .collect()
}

/// ¿La rejilla (fila-mayor, `size` celdas por fila) coincide con la receta?
pub fn recipe_matches(recipe: &Recipe, grid: &[Slot], size: usize) -> bool {
    let ids = grid_ids(grid);
    match &recipe.kind {
        RecipeKind::Shapeless { ingredients } => {
            if ingredients.is_empty() {
                return false;
            }
            let g: Vec<u16> = ids.iter().copied().filter(|&i| i != 0).collect();
            if g.len() != ingredients.len() {
                return false;
            }
            fn match_shapeless(ing: &[u16], items: &[u16]) -> bool {
                let Some((&first, rest)) = ing.split_first() else {
                    return items.is_empty();
                };
                for (i, &it) in items.iter().enumerate() {
                    if matches_ingredient(first, it) {
                        let mut remaining = items.to_vec();
                        remaining.remove(i);
                        if match_shapeless(rest, &remaining) {
                            return true;
                        }
                    }
                }
                false
            }
            match_shapeless(ingredients, &g)
        }
        RecipeKind::Shaped { pattern } => {
            // Recortar la rejilla a la caja envolvente de celdas no vacías.
            let mut min_r = size;
            let mut max_r = 0usize;
            let mut min_c = size;
            let mut max_c = 0usize;
            let mut any = false;
            for r in 0..size {
                for c in 0..size {
                    if ids[r * size + c] != 0 {
                        any = true;
                        min_r = min_r.min(r);
                        max_r = max_r.max(r);
                        min_c = min_c.min(c);
                        max_c = max_c.max(c);
                    }
                }
            }
            if !any {
                return false;
            }
            let gh = max_r - min_r + 1;
            let gw = max_c - min_c + 1;
            // Recortar el patrón a su caja envolvente (debe ser minimal).
            let pat = trim_pattern(pattern);
            if pat.is_empty() {
                return false;
            }
            if pat.len() != gh || pat[0].len() != gw {
                return false;
            }
            for (r, row) in pat.iter().enumerate() {
                for (c, &item) in row.iter().enumerate() {
                    let actual = ids[(min_r + r) * size + (min_c + c)];
                    if !matches_ingredient(item, actual) {
                        return false;
                    }
                }
            }
            true
        }
    }
}

/// Recorta filas/columnas vacías de los bordes del patrón.
fn trim_pattern(pattern: &[Vec<u16>]) -> Vec<Vec<u16>> {
    if pattern.is_empty() {
        return Vec::new();
    }
    let w = pattern.iter().map(|r| r.len()).max().unwrap_or(0);
    // Filas no vacías.
    let rows: Vec<&Vec<u16>> = pattern.iter().filter(|r| r.iter().any(|&i| i != 0)).collect();
    if rows.is_empty() {
        return Vec::new();
    }
    // Columnas no vacías.
    let mut min_c = w;
    let mut max_c = 0usize;
    for row in &rows {
        for (c, &i) in row.iter().enumerate() {
            if i != 0 {
                min_c = min_c.min(c);
                max_c = max_c.max(c);
            }
        }
    }
    if min_c > max_c {
        return Vec::new();
    }
    rows.iter()
        .map(|row| {
            let mut out = Vec::new();
            for c in min_c..=max_c {
                out.push(row.get(c).copied().unwrap_or(0));
            }
            out
        })
        .collect()
}

/// Primera receta que coincide con la rejilla (índice en `recipes()`).
pub fn match_recipe(grid: &[Slot], size: usize, recipes: &[Recipe]) -> Option<usize> {
    recipes
        .iter()
        .position(|r| recipe_matches(r, grid, size))
}

/// Fabrica una vez desde la rejilla: si hay receta, consume 1 unidad de
/// cada celda no vacía y devuelve el resultado. El llamador decide dónde
/// poner el resultado (cursor/inventario).
pub fn craft_from_grid(grid: &mut [Slot], size: usize, recipes: &[Recipe]) -> Option<(u16, u8)> {
    let idx = match_recipe(grid, size, recipes)?;
    let (item, count) = recipes[idx].result;
    for s in grid.iter_mut() {
        if !s.is_empty() {
            s.count -= 1;
            if s.count == 0 {
                *s = Slot::EMPTY;
            }
        }
    }
    Some((item, count))
}

/// Receta cuyo resultado es `item` (para el comando IA `craft <ítem>`).
pub fn recipe_for_result(recipes: &[Recipe], item: u16) -> Option<&Recipe> {
    recipes.iter().find(|r| r.result.0 == item)
}

/// Total de ítems necesarios por tipo (fusionado) para una receta.
pub fn ingredient_totals(recipe: &Recipe) -> Vec<(u16, u8)> {
    let ing: Vec<u16> = match &recipe.kind {
        RecipeKind::Shaped { pattern } => pattern.iter().flatten().copied().filter(|&i| i != 0).collect(),
        RecipeKind::Shapeless { ingredients } => ingredients.clone(),
    };
    let mut out: Vec<(u16, u8)> = Vec::new();
    for i in ing {
        if let Some(entry) = out.iter_mut().find(|e| e.0 == i) {
            entry.1 += 1;
        } else {
            out.push((i, 1));
        }
    }
    out
}

fn inv_count_wool(inv: &Inventory) -> u32 {
    inv.slots
        .iter()
        .filter(|s| !s.is_empty() && is_wool_item(s.item))
        .map(|s| s.count as u32)
        .sum()
}

fn inv_remove_wool(inv: &mut Inventory, mut n: u32) {
    for s in inv.slots.iter_mut() {
        if n == 0 {
            break;
        }
        if !s.is_empty() && is_wool_item(s.item) {
            let take = n.min(s.count as u32) as u8;
            s.count -= take;
            n -= take as u32;
            if s.count == 0 {
                *s = Slot::EMPTY;
            }
        }
    }
}

/// ¿El inventario tiene todos los ingredientes de la receta?
pub fn has_ingredients(inv: &Inventory, recipe: &Recipe) -> bool {
    ingredient_totals(recipe).iter().all(|&(item, n)| {
        if item == ANY_WOOL {
            inv_count_wool(inv) >= n as u32
        } else {
            inv.count_of(item) >= n as u32
        }
    })
}

/// Fabrica directamente desde el inventario (comodidad de IA / libro de
/// recetas): consume los ingredientes y añade el resultado. Devuelve
/// `(fabricados, sobrantes)`: `sobrantes` son unidades del resultado que
/// no cupieron en el inventario (el llamador las tira al suelo).
pub fn craft_from_inventory(inv: &mut Inventory, recipe: &Recipe, times: u32) -> (u32, u8) {
    if times == 0 || !has_ingredients(inv, recipe) {
        return (0, 0);
    }
    let (item, count) = recipe.result;
    let totals = ingredient_totals(recipe);
    let mut done = 0u32;
    let mut leftover = 0u8;
    for _ in 0..times {
        if !has_ingredients(inv, recipe) {
            break;
        }
        for &(i, n) in &totals {
            if i == ANY_WOOL {
                inv_remove_wool(inv, n as u32);
            } else {
                inv.remove_item(i, n);
            }
        }
        let left = inv.add(item, count);
        leftover = leftover.saturating_add(left);
        done += 1;
    }
    (done, leftover)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(items: &[(usize, u16, u8)]) -> [Slot; 9] {
        let mut grid = [Slot::EMPTY; 9];
        for &(cell, item, count) in items {
            grid[cell] = Slot {
                item,
                count,
                dur: 0,
            ench: 0,
            };
        }
        grid
    }

    const P: u16 = blocks::OAK_PLANKS as u16;
    const LOG: u16 = blocks::OAK_LOG as u16;

    #[test]
    fn planks_from_log_shapeless() {
        let recipes = recipes();
        // 1 tronco en cualquier celda -> 4 tablones.
        let grid = g(&[(0, LOG, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(0));
        let grid = g(&[(8, LOG, 1)]); // otra celda: sin forma.
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(0));
        // 2 troncos no coinciden (la receta pide exactamente 1).
        let grid = g(&[(0, LOG, 1), (1, LOG, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), None);
        // craft_from_grid consume y devuelve el resultado.
        let mut grid = g(&[(4, LOG, 2)]);
        assert_eq!(craft_from_grid(&mut grid, 3, &recipes), Some((P, 4)));
        assert_eq!(grid[4], Slot { item: LOG, count: 1, dur: 0, ench: 0 });
    }

    #[test]
    fn sticks_from_two_planks_vertical() {
        let recipes = recipes();
        // Verticales en una columna: 4 palos. Rejilla 3x3 fila-mayor:
        // la celda debajo de la 0 es la 3 (la 2 sería la misma fila).
        let grid = g(&[(0, P, 1), (3, P, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(1));
        // Horizontales (0 y 1): NO hay receta de palos horizontales.
        let grid = g(&[(0, P, 1), (1, P, 1)]);
        assert_ne!(match_recipe(&grid, 3, &recipes), Some(1));
        // Desplazados a otra columna (wiki: se pueden mover en la rejilla).
        // Rejilla 3x3 fila-mayor: celda 1 = fila 0 col 1; celda 4 = fila 1
        // col 1 (la celda DEBAJO de la 1).
        let grid = g(&[(1, P, 1), (4, P, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(1));
    }

    #[test]
    fn crafting_table_from_four_planks() {
        let recipes = recipes();
        // 2x2 completo en la esquina superior izquierda. Rejilla 3x3
        // fila-mayor: (0,1) = fila 0 cols 0-1; (3,4) = fila 1 cols 0-1.
        let grid = g(&[(0, P, 1), (1, P, 1), (3, P, 1), (4, P, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(2));
        // Desplazado a la esquina inferior derecha: también encaja
        // (la rejilla se recorta a la caja envolvente).
        let grid = g(&[(4, P, 1), (5, P, 1), (7, P, 1), (8, P, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(2));
        // Solo 3 tablones (esquina faltante): no.
        let grid = g(&[(0, P, 1), (1, P, 1), (3, P, 1)]);
        assert_ne!(match_recipe(&grid, 3, &recipes), Some(2));
    }

    #[test]
    fn torches_from_coal_on_stick() {
        let recipes = recipes();
        // Carbón ARRIBA del palo (patrón [[coal],[stick]]). Rejilla 3x3
        // fila-mayor: la celda debajo de la 0 es la 3.
        let grid = g(&[(0, items::COAL, 1), (3, items::STICK, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(3));
        // Palo arriba del carbón: no (las recetas con forma tienen orden).
        let grid = g(&[(0, items::STICK, 1), (3, items::COAL, 1)]);
        assert_ne!(match_recipe(&grid, 3, &recipes), Some(3));
        // Lado a lado: no.
        let grid = g(&[(0, items::COAL, 1), (1, items::STICK, 1)]);
        assert_ne!(match_recipe(&grid, 3, &recipes), Some(3));
    }

    #[test]
    fn chest_and_furnace_rings() {
        let recipes = recipes();
        // Anillo de 8 tablones (centro vacío) -> cofre.
        let ring_p: Vec<(usize, u16, u8)> = vec![
            (0, P, 1),
            (1, P, 1),
            (2, P, 1),
            (3, P, 1),
            (5, P, 1),
            (6, P, 1),
            (7, P, 1),
            (8, P, 1),
        ];
        let grid = g(&ring_p);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(4));
        // Centro ocupado: no es el anillo.
        let mut with_center = ring_p;
        with_center.push((4, P, 1));
        assert_ne!(match_recipe(&g(&with_center), 3, &recipes), Some(4));
        // Anillo de adoquines -> horno.
        let c = blocks::COBBLESTONE as u16;
        let ring_c: Vec<(usize, u16, u8)> = vec![
            (0, c, 1),
            (1, c, 1),
            (2, c, 1),
            (3, c, 1),
            (5, c, 1),
            (6, c, 1),
            (7, c, 1),
            (8, c, 1),
        ];
        assert_eq!(match_recipe(&g(&ring_c), 3, &recipes), Some(5));
    }

    #[test]
    fn empty_grid_matches_nothing() {
        let recipes = recipes();
        let grid = [Slot::EMPTY; 9];
        assert_eq!(match_recipe(&grid, 3, &recipes), None);
        assert_eq!(match_recipe(&grid, 2, &recipes), None);
        // Rejilla 2x2 del inventario: solo recetas que caben en 2x2.
        let grid2 = g(&[(0, P, 1), (1, P, 1), (2, P, 1), (3, P, 1)]);
        assert_eq!(match_recipe(&grid2, 2, &recipes), Some(2)); // mesa
        let grid2b = g(&[(0, P, 1), (2, P, 1)]);
        assert_eq!(match_recipe(&grid2b, 2, &recipes), Some(1)); // palos
    }

    #[test]
    fn craft_from_inventory_consumes_and_produces() {
        let recipes = recipes();
        let mut inv = Inventory::new();
        inv.add(LOG, 2);
        // 2 fabricación de tablones: 2 troncos -> 8 tablones.
        let recipe = recipe_for_result(&recipes, P).unwrap();
        let (done, leftover) = craft_from_inventory(&mut inv, recipe, 2);
        assert_eq!(done, 2);
        assert_eq!(leftover, 0);
        assert_eq!(inv.count_of(LOG), 0);
        assert_eq!(inv.count_of(P), 8);
        // Sin ingredientes: no fabrica nada.
        let (done, _) = craft_from_inventory(&mut inv, recipe, 5);
        assert_eq!(done, 0);
        // Antorchas: 1 carbón + 1 palo -> 4 antorchas.
        let mut inv = Inventory::new();
        inv.add(items::COAL, 1);
        inv.add(items::STICK, 1);
        let torch_recipe = recipe_for_result(&recipes, blocks::TORCH as u16).unwrap();
        let (done, leftover) = craft_from_inventory(&mut inv, torch_recipe, 1);
        assert_eq!(done, 1);
        assert_eq!(leftover, 0);
        assert_eq!(inv.count_of(blocks::TORCH as u16), 4);
        // Receta inexistente: None.
        assert!(recipe_for_result(&recipes, items::APPLE).is_none());
    }

    #[test]
    fn has_ingredients_checks_the_inventory() {
        let recipes = recipes();
        let torch = recipe_for_result(&recipes, blocks::TORCH as u16).unwrap();
        let mut inv = Inventory::new();
        assert!(!has_ingredients(&inv, torch));
        inv.add(items::COAL, 1);
        assert!(!has_ingredients(&inv, torch)); // falta el palo
        inv.add(items::STICK, 1);
        assert!(has_ingredients(&inv, torch));
        inv.remove_item(items::COAL, 1);
        assert!(!has_ingredients(&inv, torch));
    }

    #[test]
    fn ingredient_totals_merge() {
        let recipes = recipes();
        // El anillo del cofre: 8 tablones.
        let chest = recipe_for_result(&recipes, blocks::CHEST as u16).unwrap();
        assert_eq!(ingredient_totals(chest), vec![(P, 8)]);
        // Antorcha: 1 carbón + 1 palo.
        let torch = recipe_for_result(&recipes, blocks::TORCH as u16).unwrap();
        let mut totals = ingredient_totals(torch);
        totals.sort();
        assert_eq!(totals, vec![(items::COAL, 1), (items::STICK, 1)]);
    }

    // --- Fase 6: recetas de herramientas ---

    #[test]
    fn there_are_40_recipes_with_16_tools() {
        let recipes = recipes();
        assert_eq!(recipes.len(), 148, "+2 reactivos de pociones (mejora 2) + 7 básicas (Chest/Furnace/Jukebox…) + 16 herramientas + 2 de mobs + 1 de fluidos + 7 de redstone + 6 de raíles/vagonetas + 1 de fuego + 1 de nether (Glowstone) + 2 de 13D (pepita↔lingote) + 3 de 14A (Stone Brick, Blaze Powder, Eye of Ender) + 6 de 15A (Paper, Sugar, Book, Bookshelf, Lapis Block, Enchantment Table) + 2 de 15B (Brewing Stand, Glass Bottle) + 2 de 16A (Bow, Arrow) + 16 de 16B (armaduras) + 5 de 16C (Bowl, Mushroom Stew, Glistering Melon, Melon, Bone Meal) + 8 de 16E (4 escaleras + 4 losas) + 1 de 16F (Snow Block) + 1 de 17B (Jukebox) + 6 de 18A (5 azadas + pan) + 1 de 18B (pastel) + 1 de 18C (caña de pescar) + 1 de 18D (silla) + 2 de 19 (Pumpkin Seeds, Jack-O-Lantern) + 3 de 20 (Fence, Iron Bars, Glass Pane) + 1 de 21A (Ladder) + 2 de 21B (Trapdoor, Fence Gate) + 14 de 22A (2 flores directas + 7 secundarios + 2 terciarios + 2 alternativas + cocoa beans relleno) + 15 de 22B (lanas de colores teñidas)");
        // Cada herramienta tiene su receta.
        for &(id, _, _) in items::TOOLS.iter() {
            assert!(
                recipe_for_result(&recipes, id).is_some(),
                "falta la receta de {}",
                items::name(id)
            );
        }
        // Fase 11: el cubo se fabrica (3 lingotes en V).
        assert!(recipe_for_result(&recipes, items::BUCKET).is_some());
        // Fase 13A: el sílex y acero se fabrica (wiki Flint and Steel).
        assert!(recipe_for_result(&recipes, items::FLINT_AND_STEEL).is_some());
    }

    #[test]
    fn fase13_flint_and_steel_recipe_is_the_wiki_one() {
        // Wiki Flint and Steel (data=259): A2 = lingote de hierro +
        // B3 = sílex (notación del proyecto: letra = columna, número =
        // fila). Tras recortar, la receta es la diagonal 2x2.
        let recipes = recipes();
        let idx = recipes
            .iter()
            .position(|r| r.name == "Flint and Steel")
            .unwrap();
        let i = items::IRON_INGOT;
        let f = items::FLINT;
        // Colocación literal de la wiki en la mesa 3x3: hierro en
        // (fila 1, col 0) = celda 3; sílex en (fila 2, col 1) = celda 7.
        let grid = g(&[(3, i, 1), (7, f, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx));
        // La caja envolvente es la diagonal 2x2: también cabe en la
        // rejilla 2x2 del inventario.
        let grid = g(&[(0, i, 1), (3, f, 1)]);
        assert_eq!(match_recipe(&grid, 2, &recipes), Some(idx));
        // Invertida (sílex arriba-izquierda) NO fabrica (sin espejado).
        let grid = g(&[(0, f, 1), (3, i, 1)]);
        assert_eq!(match_recipe(&grid, 2, &recipes), None);
        // La diagonal 3x3 de esquinas (lectura errónea previa) tampoco.
        let grid = g(&[(0, i, 1), (8, f, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), None);
        // Fabricar desde el inventario: consume 1 hierro + 1 sílex.
        let mut inv = Inventory::new();
        inv.add(i, 1);
        inv.add(f, 1);
        let recipe = &recipes[idx];
        let (done, _) = craft_from_inventory(&mut inv, recipe, 1);
        assert_eq!(done, 1);
        assert_eq!(inv.count_of(items::FLINT_AND_STEEL), 1);
        assert_eq!(inv.count_of(i), 0);
        assert_eq!(inv.count_of(f), 0);
    }

    #[test]
    fn fase15b_brewing_recipes_are_the_wiki_ones() {
        // Wiki Brewing Stand: vara de Blaze arriba-centro + 3 adoquines
        // (patrón tras recorte: `_B_ / CCC`). Rejilla 3x3 row-major:
        // Blaze en índice 1, adoquines en 3/4/5.
        let recipes = recipes();
        let idx = |name: &str| recipes.iter().position(|r| r.name == name).unwrap();
        let cobble = blocks::COBBLESTONE as u16;
        let grid = g(&[(1, items::BLAZE_ROD, 1), (3, cobble, 1), (4, cobble, 1), (5, cobble, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx("Brewing Stand")));
        // Sin la vara (solo adoquines) NO fabrica.
        let grid = g(&[(3, cobble, 1), (4, cobble, 1), (5, cobble, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), None);
        // Wiki Glass Bottle: 3 vidrios en V (`G_G / _G_`) → 3 botellas.
        // Tras recorte: vidrios en índices 0, 2 y 4.
        let glass = blocks::GLASS as u16;
        let grid = g(&[(0, glass, 1), (2, glass, 1), (4, glass, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx("Glass Bottle")));
        // La V invertida (`_G_ / G_G`) tampoco (sin espejado ni rotación).
        let grid = g(&[(1, glass, 1), (3, glass, 1), (5, glass, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), None);
        // Fabricar botellas desde el inventario: 3 vidrios -> 3 botellas.
        let mut inv = Inventory::new();
        inv.add(glass, 3);
        let recipe = &recipes[idx("Glass Bottle")];
        let (done, _) = craft_from_inventory(&mut inv, recipe, 1);
        assert_eq!(done, 1);
        assert_eq!(inv.count_of(items::GLASS_BOTTLE), 3);
        assert_eq!(inv.count_of(glass), 0);
    }

    #[test]
    fn fase16a_bow_and_arrow_recipes_are_the_wiki_ones() {
        // Wiki Bow 2011 (rev 207868), sección Crafting:
        // Bow: `· Stick String / Stick · String / · Stick String`
        // (row-major: stick en 1/3/7, string en 2/5/8).
        let recipes = recipes();
        let idx = |name: &str| recipes.iter().position(|r| r.name == name).unwrap();
        let st = items::STICK;
        let str_ = items::STRING;
        let grid = g(&[
            (1, st, 1),
            (2, str_, 1),
            (3, st, 1),
            (5, str_, 1),
            (7, st, 1),
            (8, str_, 1),
        ]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx("Bow")));
        // Sin el string (solo palos) NO fabrica.
        let grid = g(&[(1, st, 1), (3, st, 1), (7, st, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), None);
        // Fabricar: 3 palos + 3 hilos -> 1 Bow.
        let mut inv = Inventory::new();
        inv.add(st, 3);
        inv.add(str_, 3);
        let recipe = &recipes[idx("Bow")];
        let (done, _) = craft_from_inventory(&mut inv, recipe, 1);
        assert_eq!(done, 1);
        assert_eq!(inv.count_of(items::BOW), 1);
        assert_eq!(inv.count_of(st), 0);
        assert_eq!(inv.count_of(str_), 0);
        // Arrow: columna central `· Flint · / · Stick · / · Feather ·`
        // (índices 1/4/7) -> 4 flechas (wiki: "Output = Arrow |OA= 4").
        let grid = g(&[(1, items::FLINT, 1), (4, st, 1), (7, items::FEATHER, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx("Arrow")));
        // La columna invertida (pluma arriba) NO fabrica (sin espejado).
        let grid = g(&[(1, items::FEATHER, 1), (4, st, 1), (7, items::FLINT, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), None);
        // Fabricar: 1 sílex + 1 palo + 1 pluma -> 4 flechas.
        let mut inv = Inventory::new();
        inv.add(items::FLINT, 1);
        inv.add(st, 1);
        inv.add(items::FEATHER, 1);
        let recipe = &recipes[idx("Arrow")];
        let (done, _) = craft_from_inventory(&mut inv, recipe, 1);
        assert_eq!(done, 1);
        assert_eq!(inv.count_of(items::ARROW), 4);
    }

    #[test]
    fn fase16b_armor_recipes_are_the_wiki_ones() {
        // Wiki Leather_2011 (rev 186640) + Iron_Ingot_2011 (rev 194017):
        // las MISMAS 4 rejillas para los 4 materiales (cuero, hierro,
        // oro, diamante). Rejilla 3x3 row-major -> índice = fila*3+col:
        // - Cap/Yelmo (5):     `· · · / X X X / X · X`  -> 3,4,5,6,8
        // - Tunic/Pechera (8): `X · X / X X X / X X X`  -> 0,2,3,4,5,6,7,8
        // - Pants/Pildoras (7):`X X X / X · X / X · X`  -> 0,1,2,3,5,6,8
        // - Boots/Botas (4):   `· · · / X · X / X · X`  -> 3,5,6,8
        let recipes = recipes();
        let idx = |name: &str| recipes.iter().position(|r| r.name == name).unwrap();
        let cap_grid = [3usize, 4, 5, 6, 8];
        let tunic_grid = [0usize, 2, 3, 4, 5, 6, 7, 8];
        let pants_grid = [0usize, 1, 2, 3, 5, 6, 8];
        let boots_grid = [3usize, 5, 6, 8];
        // (material, [nombres], [ids]) en orden yelmo/pechera/pildoras/botas.
        let sets: [(u16, [&str; 4], [u16; 4]); 4] = [
            (
                items::LEATHER,
                ["Leather Cap", "Leather Tunic", "Leather Pants", "Leather Boots"],
                [
                    items::LEATHER_CAP,
                    items::LEATHER_TUNIC,
                    items::LEATHER_PANTS,
                    items::LEATHER_BOOTS,
                ],
            ),
            (
                items::IRON_INGOT,
                [
                    "Iron Helmet",
                    "Iron Chestplate",
                    "Iron Leggings",
                    "Iron Boots",
                ],
                [
                    items::IRON_HELMET,
                    items::IRON_CHESTPLATE,
                    items::IRON_LEGGINGS,
                    items::IRON_BOOTS,
                ],
            ),
            (
                items::GOLD_INGOT,
                [
                    "Golden Helmet",
                    "Golden Chestplate",
                    "Golden Leggings",
                    "Golden Boots",
                ],
                [
                    items::GOLDEN_HELMET,
                    items::GOLDEN_CHESTPLATE,
                    items::GOLDEN_LEGGINGS,
                    items::GOLDEN_BOOTS,
                ],
            ),
            (
                items::DIAMOND,
                [
                    "Diamond Helmet",
                    "Diamond Chestplate",
                    "Diamond Leggings",
                    "Diamond Boots",
                ],
                [
                    items::DIAMOND_HELMET,
                    items::DIAMOND_CHESTPLATE,
                    items::DIAMOND_LEGGINGS,
                    items::DIAMOND_BOOTS,
                ],
            ),
        ];
        for (mat, names, ids) in sets {
            for (shape, name, id) in [
                (&cap_grid[..], names[0], ids[0]),
                (&tunic_grid[..], names[1], ids[1]),
                (&pants_grid[..], names[2], ids[2]),
                (&boots_grid[..], names[3], ids[3]),
            ] {
                let grid = g(&shape.iter().map(|&i| (i, mat, 1)).collect::<Vec<_>>());
                assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx(name)), "{}", name);
                assert_eq!(recipes[idx(name)].result, (id, 1));
            }
        }
        // Cap incompleta (sin una solapa) NO fabrica.
        let grid = g(&[(3, items::LEATHER, 1), (4, items::LEATHER, 1), (5, items::LEATHER, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), None);
        // Set completo de cuero: wiki Armor 2011 — "It takes 24 units of
        // material to make a full set" (5+8+7+4). Las 4 piezas salen y
        // el cuero se agota.
        let mut inv = Inventory::new();
        inv.add(items::LEATHER, 24);
        for name in [
            "Leather Cap",
            "Leather Tunic",
            "Leather Pants",
            "Leather Boots",
        ] {
            let recipe = &recipes[idx(name)];
            let (done, _) = craft_from_inventory(&mut inv, recipe, 1);
            assert_eq!(done, 1, "{}", name);
        }
        assert_eq!(inv.count_of(items::LEATHER_CAP), 1);
        assert_eq!(inv.count_of(items::LEATHER_TUNIC), 1);
        assert_eq!(inv.count_of(items::LEATHER_PANTS), 1);
        assert_eq!(inv.count_of(items::LEATHER_BOOTS), 1);
        assert_eq!(inv.count_of(items::LEATHER), 0);
        // Las 16 armaduras tienen receta.
        for &(id, _, _) in items::ARMOR_ITEMS.iter() {
            assert!(
                recipe_for_result(&recipes, id).is_some(),
                "falta la receta de {}",
                items::name(id)
            );
        }
    }

    #[test]
    fn fase12_redstone_recipes_are_the_wiki_ones() {
        // Patrones exactos de la wiki 2011 (notación wiki: letra = fila,
        // número = columna; rejilla 3x3 row-major -> índice = fila*3+col).
        let recipes = recipes();
        let idx = |name: &str| recipes.iter().position(|r| r.name == name).unwrap();
        let p = blocks::OAK_PLANKS as u16;
        let s = blocks::STONE as u16;
        let c = blocks::COBBLESTONE as u16;
        // Palanca (wiki Lever): B2 = stick, B3 = adoquín.
        let grid = g(&[(4, items::STICK, 1), (7, c, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx("Lever")));
        // Investida (adoquín arriba) NO es la receta.
        let grid = g(&[(4, c, 1), (7, items::STICK, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), None);
        // Botón de piedra (wiki Button): B2 + B3 = piedra.
        let grid = g(&[(4, s, 1), (7, s, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx("Stone Button")));
        // Placa de madera (wiki Pressure Plates): 2 tablones lado a lado.
        let grid = g(&[(0, p, 1), (1, p, 1)]);
        assert_eq!(match_recipe(&grid, 2, &recipes), Some(idx("Pressure Plate")));
        // Placa de piedra: 2 PIEDRAS (no adoquín — wiki: "stone (not
        // cobblestone)").
        let grid = g(&[(0, s, 1), (1, s, 1)]);
        assert_eq!(match_recipe(&grid, 2, &recipes), Some(idx("Stone Pressure Plate")));
        let grid = g(&[(0, c, 1), (1, c, 1)]);
        assert_eq!(match_recipe(&grid, 2, &recipes), None);
        // Antorcha de redstone (wiki Redstone Torch): B2 = polvo, B3 = stick.
        let grid = g(&[(4, items::REDSTONE, 1), (7, items::STICK, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx("Redstone Torch")));
        // Repetidor (wiki Redstone Dust): antorcha-polvo-antorcha sobre
        // piedra×3 (filas 2 y 3 del 3x3 -> índices 3..8).
        let grid = g(&[
            (3, items::REDSTONE_TORCH, 1),
            (4, items::REDSTONE, 1),
            (5, items::REDSTONE_TORCH, 1),
            (6, s, 1),
            (7, s, 1),
            (8, s, 1),
        ]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx("Redstone Repeater")));
        // Puerta de madera (wiki Wooden Door): 6 tablones (2 columnas ×
        // 3 filas -> A1,B1,A2,B2,A3,B3 = índices 0,1,3,4,6,7).
        let grid = g(&[
            (0, p, 1),
            (1, p, 1),
            (3, p, 1),
            (4, p, 1),
            (6, p, 1),
            (7, p, 1),
        ]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx("Wooden Door")));
        // 4 tablones (2x2) NO bastan para una puerta: ese patrón es el
        // de la Crafting Table (2×2 de tablones, wiki Crafting Table),
        // que es lo que devuelve match_recipe (primera receta).
        let grid = g(&[(0, p, 1), (1, p, 1), (2, p, 1), (3, p, 1)]);
        assert_eq!(match_recipe(&grid, 2, &recipes), Some(idx("Crafting Table")));
    }

    #[test]
    fn fase12_recipe_count_is_32() {
        // 32 recetas tras la Fase 12 (la 12B añade 5 más: test aparte).
        assert!(recipes().len() >= 32);
    }

    #[test]
    fn fase15a_recipes_wiki() {
        // Patrones exactos del ROADMAP 15A §4 (wiki 2011). Rejilla
        // 3x3 row-major -> índice = (fila-1)*3+(col-1).
        let recipes = recipes();
        let idx = |name: &str| recipes.iter().position(|r| r.name == name).unwrap();
        let cane = blocks::SUGAR_CANE as u16;
        let planks = blocks::OAK_PLANKS as u16;
        let obsidian = blocks::OBSIDIAN as u16;
        // Paper: 3 cañas en fila -> 3 papel.
        let grid = g(&[(0, cane, 1), (1, cane, 1), (2, cane, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx("Paper")));
        assert_eq!(
            craft_from_grid(&mut grid.clone(), 3, &recipes),
            Some((items::PAPER, 3))
        );
        // Sugar: 1 caña -> 1 azúcar (shapeless).
        let grid = g(&[(4, cane, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx("Sugar")));
        // Book: 3 papeles en columna -> 1 libro.
        let grid = g(&[
            (0, items::PAPER, 1),
            (3, items::PAPER, 1),
            (6, items::PAPER, 1),
        ]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx("Book")));
        // Bookshelf: 6 tablones (filas 1 y 3) + 3 libros (fila 2).
        let grid = g(&[
            (0, planks, 1),
            (1, planks, 1),
            (2, planks, 1),
            (3, items::BOOK, 1),
            (4, items::BOOK, 1),
            (5, items::BOOK, 1),
            (6, planks, 1),
            (7, planks, 1),
            (8, planks, 1),
        ]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx("Bookshelf")));
        // Lapis Block: 3×3 lapislázuli -> 1.
        let grid = g(&[
            (0, items::LAPIS, 1),
            (1, items::LAPIS, 1),
            (2, items::LAPIS, 1),
            (3, items::LAPIS, 1),
            (4, items::LAPIS, 1),
            (5, items::LAPIS, 1),
            (6, items::LAPIS, 1),
            (7, items::LAPIS, 1),
            (8, items::LAPIS, 1),
        ]);
        assert_eq!(
            match_recipe(&grid, 3, &recipes),
            Some(idx("Lapis Lazuli Block"))
        );
        // Enchantment Table: libro arriba-centro + diamante/obsidiana/
        // diamante + 3 obsidiana abajo.
        let grid = g(&[
            (1, items::BOOK, 1),
            (3, items::DIAMOND, 1),
            (4, obsidian, 1),
            (5, items::DIAMOND, 1),
            (6, obsidian, 1),
            (7, obsidian, 1),
            (8, obsidian, 1),
        ]);
        assert_eq!(
            match_recipe(&grid, 3, &recipes),
            Some(idx("Enchantment Table"))
        );
        assert_eq!(
            craft_from_grid(&mut grid.clone(), 3, &recipes),
            Some((blocks::ENCHANTMENT_TABLE as u16, 1))
        );
    }

    #[test]
    fn fase12b_rail_recipes_are_the_wiki_ones() {
        // Patrones exactos de la wiki 2011 (letra = fila, número =
        // columna; rejilla 3x3 row-major -> índice = (fila-1)*3+(col-1)).
        let recipes = recipes();
        let idx = |name: &str| recipes.iter().position(|r| r.name == name).unwrap();
        let m = items::IRON_INGOT;
        let gold = items::GOLD_INGOT;
        let st = items::STICK;
        let d = items::REDSTONE;
        // Raíl (wiki Rail): 6 hierros (esquinas + laterales) + stick al
        // centro (B2) -> 16 raíles.
        let grid = g(&[
            (0, m, 1),
            (2, m, 1),
            (3, m, 1),
            (4, st, 1),
            (5, m, 1),
            (6, m, 1),
            (8, m, 1),
        ]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx("Rail")));
        // Raíl propulsado (wiki Powered Rail): 6 ORO + stick (B2) +
        // polvo (B3) -> 6 raíles.
        let grid = g(&[
            (0, gold, 1),
            (2, gold, 1),
            (3, gold, 1),
            (4, st, 1),
            (5, gold, 1),
            (6, gold, 1),
            (7, d, 1),
            (8, gold, 1),
        ]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx("Powered Rail")));
        // Raíl de detector (wiki Detector Rail): 6 hierros + placa de
        // piedra (B2) + polvo (B3) -> 6 raíles.
        let grid = g(&[
            (0, m, 1),
            (2, m, 1),
            (3, m, 1),
            (4, items::STONE_PRESSURE_PLATE, 1),
            (5, m, 1),
            (6, m, 1),
            (7, d, 1),
            (8, m, 1),
        ]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx("Detector Rail")));
        // Vagoneta (wiki Minecart): A2+C2 + fila inferior completa
        // (5 hierros) -> 1 vagoneta.
        let grid = g(&[(3, m, 1), (5, m, 1), (6, m, 1), (7, m, 1), (8, m, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx("Minecart")));
        // 4 hierros en las esquinas de las dos filas inferiores SÍ son
        // la receta de botas (wiki Iron Ingot 2011) — Fase 16B añadió
        // las armaduras; antes de 16B este grid no fabricaba nada.
        let grid = g(&[(3, m, 1), (5, m, 1), (6, m, 1), (8, m, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(idx("Iron Boots")));
        // Vagoneta con horno (wiki Minecart with Furnace): horno sobre
        // vagoneta en vertical (A2+A3 -> índices 3 y 6), sin mesa.
        let grid = g(&[(3, blocks::FURNACE as u16, 1), (6, items::MINECART, 1)]);
        assert_eq!(
            match_recipe(&grid, 3, &recipes),
            Some(idx("Minecart with Furnace"))
        );
        // La vagoneta encima del horno NO es la receta (investida).
        let grid = g(&[(3, items::MINECART, 1), (6, blocks::FURNACE as u16, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), None);
        // Fase 12C — Vagoneta con cofre (wiki Minecart with Chest):
        // cofre sobre vagoneta en vertical (A2+A3 -> índices 3 y 6),
        // sin mesa de trabajo.
        let grid = g(&[(3, blocks::CHEST as u16, 1), (6, items::MINECART, 1)]);
        assert_eq!(
            match_recipe(&grid, 3, &recipes),
            Some(idx("Minecart with Chest"))
        );
        // La vagoneta encima del cofre NO es la receta (investida).
        let grid = g(&[(3, items::MINECART, 1), (6, blocks::CHEST as u16, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), None);
    }

    #[test]
    fn fase11_bucket_recipe_is_the_wiki_v() {
        // Wiki Bucket 2011: A2 + C2 + B3 (fila del medio a los lados,
        // fila inferior al centro) -> 1 cubo. Rejilla 3x3 row-major.
        let recipes = recipes();
        let bucket_idx = recipes.iter().position(|r| r.name == "Bucket").unwrap();
        let m = items::IRON_INGOT;
        let grid = g(&[(3, m, 1), (5, m, 1), (7, m, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(bucket_idx));
        // El diamante de 4 lingotes NO es la receta (error clásico).
        let grid = g(&[(1, m, 1), (3, m, 1), (5, m, 1), (7, m, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), None);
        // 2 lingotes no bastan.
        let grid = g(&[(3, m, 1), (5, m, 1)]);
        assert_eq!(match_recipe(&grid, 3, &recipes), None);
    }

    #[test]
    fn fase10_wool_and_shears_recipes() {
        let recipes = recipes();
        let wool_idx = recipes.iter().position(|r| r.name == "Wool").unwrap();
        let shears_idx = recipes.iter().position(|r| r.name == "Shears").unwrap();
        // Lana (wiki Wool, receta Beta 1.6): 4 hilos en 2x2 -> 1 lana.
        // Rejilla 2x2 (índices row-major 0..3).
        let grid = g(&[
            (0, items::STRING, 1),
            (1, items::STRING, 1),
            (2, items::STRING, 1),
            (3, items::STRING, 1),
        ]);
        assert_eq!(match_recipe(&grid, 2, &recipes), Some(wool_idx));
        // Tijeras (wiki Shears): 2 lingotes en diagonal (arriba-derecha +
        // abajo-izquierda de un 2x2).
        let m = items::IRON_INGOT;
        let grid = g(&[(1, m, 1), (2, m, 1)]);
        assert_eq!(match_recipe(&grid, 2, &recipes), Some(shears_idx));
        // 3 hilos no fabrican lana (falta uno).
        let grid = g(&[(0, items::STRING, 1), (1, items::STRING, 1), (2, items::STRING, 1)]);
        assert_eq!(match_recipe(&grid, 2, &recipes), None);
        // Un solo lingote no fabrica tijeras.
        let grid = g(&[(1, m, 1)]);
        assert_eq!(match_recipe(&grid, 2, &recipes), None);
    }

    #[test]
    fn pickaxe_recipe_mmm_over_ss() {
        let recipes = recipes();
        // Pico de madera: tablones arriba (celdas 0,1,2), palos debajo
        // (celdas 4 y 7 en fila-mayor 3x3).
        let grid = g(&[
            (0, P, 1),
            (1, P, 1),
            (2, P, 1),
            (4, items::STICK, 1),
            (7, items::STICK, 1),
        ]);
        assert_eq!(match_recipe(&grid, 3, &recipes), Some(6));
        // Desplazado (wiki: se puede mover en la rejilla): cols 1-2 +
        // centro... el pico ocupa 3 columnas; en 3x3 solo cabe una
        // posición, pero las palos pueden ir en cualquier fila inferior
        // relativa: probamos con el pico en la fila 0 (única forma).
        // Palos ARRIBA de los tablones: no.
        let grid = g(&[
            (0, items::STICK, 1),
            (1, items::STICK, 1),
            (2, items::STICK, 1),
            (4, P, 1),
            (7, P, 1),
        ]);
        assert_ne!(match_recipe(&grid, 3, &recipes), Some(6));
        // Pico de piedra: adoquines + palos.
        let c = blocks::COBBLESTONE as u16;
        let grid = g(&[
            (0, c, 1),
            (1, c, 1),
            (2, c, 1),
            (4, items::STICK, 1),
            (7, items::STICK, 1),
        ]);
        let idx = match_recipe(&grid, 3, &recipes).expect("pico de piedra");
        assert_eq!(recipes[idx].result.0, items::STONE_PICKAXE);
        // Pico de madera con adoquines: no (material incorrecto).
        let grid = g(&[
            (0, c, 1),
            (1, P, 1),
            (2, c, 1),
            (4, items::STICK, 1),
            (7, items::STICK, 1),
        ]);
        assert_ne!(match_recipe(&grid, 3, &recipes), Some(6));
    }

    #[test]
    fn axe_shovel_sword_recipes() {
        let recipes = recipes();
        // Hacha: MM / MS / _S (celdas 0,1 = M; 3 = M; 4 = S; 7 = S).
        let grid = g(&[
            (0, P, 1),
            (1, P, 1),
            (3, P, 1),
            (4, items::STICK, 1),
            (7, items::STICK, 1),
        ]);
        let idx = match_recipe(&grid, 3, &recipes).expect("hacha de madera");
        assert_eq!(recipes[idx].result.0, items::WOODEN_AXE);
        // Pala: M / _S (celdas 0 y 3) — cabe en la rejilla 2x2 del
        // inventario (1 material + 1 palo).
        let grid = g(&[(0, P, 1), (3, items::STICK, 1)]);
        let idx = match_recipe(&grid, 2, &recipes).expect("pala en 2x2");
        assert_eq!(recipes[idx].result.0, items::WOODEN_SHOVEL);
        // Espada: M / M / S vertical (celdas 1, 4, 7).
        let grid = g(&[
            (1, P, 1),
            (4, P, 1),
            (7, items::STICK, 1),
        ]);
        let idx = match_recipe(&grid, 3, &recipes).expect("espada de madera");
        assert_eq!(recipes[idx].result.0, items::WOODEN_SWORD);
        // Espada horizontal: no.
        let grid = g(&[
            (0, P, 1),
            (1, P, 1),
            (2, items::STICK, 1),
        ]);
        assert_ne!(match_recipe(&grid, 3, &recipes), Some(9));
        // Pico de diamante: diamantes + palos.
        let grid = g(&[
            (0, items::DIAMOND, 1),
            (1, items::DIAMOND, 1),
            (2, items::DIAMOND, 1),
            (4, items::STICK, 1),
            (7, items::STICK, 1),
        ]);
        let idx = match_recipe(&grid, 3, &recipes).expect("pico de diamante");
        assert_eq!(recipes[idx].result.0, items::DIAMOND_PICKAXE);
    }

    #[test]
    fn iron_tools_need_ingots() {
        let recipes = recipes();
        // La receta del pico de hierro pide lingotes (Fase 7: se funden).
        let iron_pick = recipe_for_result(&recipes, items::IRON_PICKAXE).unwrap();
        assert_eq!(ingredient_totals(iron_pick), vec![(items::IRON_INGOT, 3), (items::STICK, 2)]);
        // Con tablones NO se puede fabricar (material incorrecto).
        let mut inv = Inventory::new();
        inv.add(P, 8);
        inv.add(items::STICK, 4);
        let (done, _) = craft_from_inventory(&mut inv, iron_pick, 1);
        assert_eq!(done, 0, "sin lingotes no hay pico de hierro");
        // Con lingotes sí.
        inv.add(items::IRON_INGOT, 3);
        let (done, _) = craft_from_inventory(&mut inv, iron_pick, 1);
        assert_eq!(done, 1);
        assert_eq!(inv.count_of(items::IRON_PICKAXE), 1);
        // El resultado es una herramienta con durabilidad máxima.
        let pos = inv.slots.iter().position(|s| s.item == items::IRON_PICKAXE).unwrap();
        assert_eq!(inv.get(pos).dur, 250);
        assert_eq!(inv.get(pos).count, 1);
    }

    #[test]
    fn craft_tool_from_grid_consumes_and_yields_durability() {
        let recipes = recipes();
        // Rejilla 3x3 con el pico de madera.
        let mut grid = g(&[
            (0, P, 1),
            (1, P, 1),
            (2, P, 1),
            (4, items::STICK, 1),
            (7, items::STICK, 1),
        ]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::WOODEN_PICKAXE);
        assert_eq!(count, 1);
        // Ingredientes consumidos.
        assert!(grid.iter().all(|s| s.is_empty()));
        // Al inventario: durabilidad máxima (wiki Durability).
        let mut inv = Inventory::new();
        inv.add(item, count);
        assert_eq!(inv.get(0).dur, 59);
    }

    // --- Fase 16C (wiki Bowl/Mushroom_Stew/Melon_Slice/Melon/Bone_Meal
    // 2011) -----------------------------------------------------------

    #[test]
    fn fase16c_bowl_en_v() {
        let recipes = recipes();
        // 3 tablillas en V (wiki Bowl_2011: A2/C2/B3 → rejilla
        // "X.X" / ".X." tras recortar la fila vacía) → 4 bowls.
        // Celdas 3 (A2), 5 (C2) y 7 (B3) de la rejilla 3×3.
        let mut grid = g(&[(3, P, 1), (5, P, 1), (7, P, 1)]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::BOWL);
        assert_eq!(count, 4, "wiki Bowl: 3 tablillas → 4 bowls");
        // La Λ invertida NO vale (la forma es la V exacta).
        let grid = g(&[(1, P, 1), (3, P, 1), (5, P, 1)]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
        // En horizontal NO vale.
        let grid = g(&[(0, P, 1), (1, P, 1), (2, P, 1)]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
        // En la rejilla 2×2 no cabe (la V mide 3 de ancho).
        let grid2 = [Slot::EMPTY; 4];
        assert!(match_recipe(&grid2, 2, &recipes).is_none());
    }

    #[test]
    fn fase16c_mushroom_stew_shapeless() {
        let recipes = recipes();
        let brown = blocks::MUSHROOM_BROWN as u16;
        let red = blocks::MUSHROOM_RED as u16;
        // Los 3 ingredientes en cualquier posición/orden (wiki 2011:
        // hongos interchangeables + bowl) → 1 estofado.
        let mut grid = g(&[(0, brown, 1), (4, red, 1), (8, items::BOWL, 1)]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::MUSHROOM_STEW);
        assert_eq!(count, 1);
        // Orden invertido: también vale (shapeless).
        let grid = g(&[(2, items::BOWL, 1), (5, red, 1), (6, brown, 1)]);
        assert!(match_recipe(&grid, 3, &recipes).is_some());
        // Falta el bowl: no hay receta.
        let grid = g(&[(0, brown, 1), (1, red, 1)]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
        // En la rejilla 2×2 SÍ cabe (shapeless; matiz documentado).
        let grid2 = [
            Slot { item: brown, count: 1, dur: 0, ench: 0 },
            Slot { item: red, count: 1, dur: 0, ench: 0 },
            Slot::EMPTY,
            Slot { item: items::BOWL, count: 1, dur: 0, ench: 0 },
        ];
        assert!(match_recipe(&grid2, 2, &recipes).is_some());
    }

    #[test]
    fn fase16c_glistering_melon_y_melon_block() {
        let recipes = recipes();
        let slice = items::MELON_SLICE;
        // Glistering: rodaja + pepita (A2/B2 de la wiki, orden exacto).
        let mut grid = g(&[(1, slice, 1), (2, items::GOLD_NUGGET, 1)]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::GLISTERING_MELON);
        assert_eq!(count, 1);
        // Orden invertido: NO vale (shaped con forma exacta).
        let grid = g(&[(1, items::GOLD_NUGGET, 1), (2, slice, 1)]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
        // Melon block: 9 rodajas 3×3 → 1 bloque de melón.
        let mut grid = g(&[
            (0, slice, 1), (1, slice, 1), (2, slice, 1),
            (3, slice, 1), (4, slice, 1), (5, slice, 1),
            (6, slice, 1), (7, slice, 1), (8, slice, 1),
        ]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, blocks::MELON as u16);
        assert_eq!(count, 1);
    }

    #[test]
    fn fase16c_bone_meal_de_un_hueso() {
        let recipes = recipes();
        // 1 hueso → 3 Bone Meal (wiki Bone_Meal_2011: OA=3).
        let mut grid = g(&[(4, items::BONE, 1)]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::BONE_MEAL);
        assert_eq!(count, 3);
        // 2 huesos no coinciden (la receta pide exactamente 1).
        let grid = g(&[(0, items::BONE, 1), (1, items::BONE, 1)]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
    }

    #[test]
    fn fase16c_drops_melon_y_copas() {
        // Wiki Melon_2011: "Destroying a melon yields 3-7 melon
        // slices" — dado determinista reutilizando apple_roll.
        for roll in [0.0f32, 0.25, 0.5, 0.75, 0.999] {
            let d = crate::items::drops_for(blocks::MELON, roll, None);
            assert_eq!(d.len(), 1);
            assert_eq!(d[0].0, items::MELON_SLICE);
            assert!(
                (3..=7).contains(&d[0].1),
                "roll {roll} → {} rodajas (esperado 3-7)",
                d[0].1
            );
        }
        // Wiki Huge_Mushroom_2011: 0-2 champiñones POR BLOQUE de copa,
        // del color correspondiente (distribución documentada).
        let brown = crate::items::drops_for(blocks::MUSHROOM_BROWN_CAP, 0.1, None);
        assert!(brown.is_empty(), "roll 0.1 → 0 champiñones");
        let brown1 = crate::items::drops_for(blocks::MUSHROOM_BROWN_CAP, 0.8, None);
        assert_eq!(brown1, vec![(blocks::MUSHROOM_BROWN as u16, 1)]);
        let red2 = crate::items::drops_for(blocks::MUSHROOM_RED_CAP, 0.95, None);
        assert_eq!(red2, vec![(blocks::MUSHROOM_RED as u16, 2)]);
        // Stalk: ID compartido → no suelta champiñón (documentado).
        assert!(crate::items::drops_for(blocks::MUSHROOM_STALK, 0.95, None).is_empty());
        // Tallo de melón: 1 semilla.
        assert_eq!(
            crate::items::drops_for(blocks::MELON_STEM, 0.5, None),
            vec![(items::MELON_SEEDS, 1)]
        );
        // Setas pequeñas: sueltan su bloque (caso genérico; wiki
        // Mushroom: "can be collected without any specialized tools").
        assert_eq!(
            crate::items::drops_for(blocks::MUSHROOM_BROWN, 0.5, None),
            vec![(blocks::MUSHROOM_BROWN as u16, 1)]
        );
    }

    // ---- Fase 16E: recetas y drops de escaleras/losas ----

    #[test]
    fn fase16e_stairs_slabs_recipes() {
        let recipes = recipes();
        // 16E añadió 8 (4 escaleras + 4 losas); la Fase 23 suma Brick
        // Stairs, Brick Slab y Sandstone Slab → 5 escaleras y 6 losas.
        assert_eq!(
            recipes.iter().filter(|r| r.name.ends_with("Stairs")).count(),
            5
        );
        assert_eq!(
            recipes.iter().filter(|r| r.name.ends_with("Slab")).count(),
            6
        );
        // SIN receta de losa doble (wiki Slab: solo se obtiene
        // apilando dos losas iguales).
        assert!(!recipes.iter().any(|r| r.name.contains("Double")));
        // Escalera de madera: rejilla wiki Stairs (fila superior
        // completa + fila media las 2 derechas + fila inferior la
        // derecha) → 4.
        let mut grid = g(&[
            (0, P, 1),
            (1, P, 1),
            (2, P, 1),
            (4, P, 1),
            (5, P, 1),
            (8, P, 1),
        ]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, blocks::WOOD_STAIRS as u16);
        assert_eq!(count, 4);
        // Escalera de adoquín (misma rejilla).
        let c = blocks::COBBLESTONE as u16;
        let mut grid = g(&[
            (0, c, 1),
            (1, c, 1),
            (2, c, 1),
            (4, c, 1),
            (5, c, 1),
            (8, c, 1),
        ]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, blocks::COBBLE_STAIRS as u16);
        assert_eq!(count, 4);
        // Losa de piedra: COLUMNA de 3 (wiki Slab A3/B3/C3) → 3. El
        // matcher recorta la caja envolvente → columna 1×3.
        let s = blocks::STONE as u16;
        let mut grid = g(&[(2, s, 1), (5, s, 1), (8, s, 1)]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, blocks::STONE_SLAB as u16);
        assert_eq!(count, 3);
        // Losa de losas dobles: NO hay receta — dos losas simples en
        // la rejilla NO fabrican nada.
        let mut grid = g(&[(0, s, 1), (1, s, 1), (2, s, 1)]);
        assert!(craft_from_grid(&mut grid, 3, &recipes).is_none());
    }

    #[test]
    fn fase16e_drops_stairs_slabs() {
        use crate::items::{drops_for, ToolInfo, ToolKind};
        let pick = ToolInfo {
            kind: ToolKind::Pickaxe,
            material: crate::items::Material::Iron,
        };
        // Escaleras: sueltan SÍ mismas ×1 (wiki Stairs History:
        // "In Beta 1.9pre6, Stair blocks drop themselves"). Wooden
        // Stairs y Cobblestone Stairs NO exigen pico (Trivia: el
        // hacha no acelera; adoquín sin requisito como COBBLESTONE).
        assert_eq!(
            drops_for(blocks::WOOD_STAIRS, 0.5, None),
            vec![(blocks::WOOD_STAIRS as u16, 1)]
        );
        assert_eq!(
            drops_for(blocks::COBBLE_STAIRS, 0.5, None),
            vec![(blocks::COBBLE_STAIRS as u16, 1)]
        );
        // Stone/Nether Brick Stairs: pico (infobox tool).
        assert!(drops_for(blocks::STONE_BRICK_STAIRS, 0.5, None).is_empty());
        assert_eq!(
            drops_for(blocks::STONE_BRICK_STAIRS, 0.5, Some(pick)),
            vec![(blocks::STONE_BRICK_STAIRS as u16, 1)]
        );
        assert!(drops_for(blocks::NETHER_BRICK_STAIRS, 0.5, None).is_empty());
        assert_eq!(
            drops_for(blocks::NETHER_BRICK_STAIRS, 0.5, Some(pick)),
            vec![(blocks::NETHER_BRICK_STAIRS as u16, 1)]
        );
        // Losas SIMPLES: pico para TODAS (wiki Slab infobox + bug de
        // la wooden pickaxe documentado: comparten data con las de
        // piedra) y sueltan sí mismas ×1.
        for single in [
            blocks::STONE_SLAB,
            blocks::WOOD_SLAB,
            blocks::COBBLE_SLAB,
            blocks::STONE_BRICK_SLAB,
        ] {
            assert!(drops_for(single, 0.5, None).is_empty(), "{}", single);
            assert_eq!(
                drops_for(single, 0.5, Some(pick)),
                vec![(single as u16, 1)],
                "{}",
                single
            );
        }
        // Losas DOBLES: 2 losas simples del MISMO material (wiki
        // Slab: "all double slabs yield 2 of their respective single
        // slabs when broken"); pico exigido.
        for double in [
            blocks::STONE_DOUBLE_SLAB,
            blocks::WOOD_DOUBLE_SLAB,
            blocks::COBBLE_DOUBLE_SLAB,
            blocks::STONE_BRICK_DOUBLE_SLAB,
        ] {
            assert!(drops_for(double, 0.5, None).is_empty());
            let single = blocks::slab_single_of(double).unwrap();
            assert_eq!(
                drops_for(double, 0.5, Some(pick)),
                vec![(single as u16, 2)],
                "{}",
                double
            );
        }
    }

    /// Fase 17B (wiki Jukebox_2011 rev 205714): «crafted with 8
    /// Wooden Planks and 1 Diamond» — anillo 3×3 de tablillas +
    /// diamante al centro → 1 Jukebox (ROADMAP 17B §5).
    #[test]
    fn fase17b_jukebox_recipe() {
        let recipes = recipes();
        let r = recipe_for_result(&recipes, blocks::JUKEBOX as u16)
            .expect("existe la receta del Jukebox");
        assert_eq!(r.name, "Jukebox");
        assert_eq!(r.result, (blocks::JUKEBOX as u16, 1));
        let p = blocks::OAK_PLANKS as u16;
        match &r.kind {
            RecipeKind::Shaped { pattern } => {
                assert_eq!(pattern.len(), 3);
                assert_eq!(pattern[0], vec![p, p, p]);
                assert_eq!(pattern[1], vec![p, items::DIAMOND, p]);
                assert_eq!(pattern[2], vec![p, p, p]);
            }
            _ => panic!("la receta del Jukebox debe ser Shaped 3×3"),
        }
    }

    // --- Fase 18B (ROADMAP 18B §2; wiki Cake_2011/Milk_Bucket_2011) ---

    #[test]
    fn fase18b_cake_recipe() {
        let recipes = recipes();
        // Wiki Cake_2011: 3 Cubos de Leche + 2 Azúcar + 1 Huevo + 3
        // Trigo (rejilla 3×3 completa: A1-C1 leche, A2/C2 azúcar,
        // B2 huevo, A3-C3 trigo).
        let r = recipe_for_result(&recipes, items::CAKE).expect("existe la receta del pastel");
        assert_eq!(r.name, "Cake");
        assert_eq!(r.result, (items::CAKE, 1));
        match &r.kind {
            RecipeKind::Shaped { pattern } => {
                assert_eq!(pattern.len(), 3);
                assert_eq!(pattern[0], vec![items::MILK_BUCKET, items::MILK_BUCKET, items::MILK_BUCKET]);
                assert_eq!(pattern[1], vec![items::SUGAR, items::EGG, items::SUGAR]);
                assert_eq!(pattern[2], vec![items::WHEAT, items::WHEAT, items::WHEAT]);
            }
            _ => panic!("la receta del pastel debe ser Shaped 3×3"),
        }
        // Crafteo en rejilla → 1 pastel; ingredientes consumidos.
        let mut grid = g(&[
            (0, items::MILK_BUCKET, 1),
            (1, items::MILK_BUCKET, 1),
            (2, items::MILK_BUCKET, 1),
            (3, items::SUGAR, 1),
            (4, items::EGG, 1),
            (5, items::SUGAR, 1),
            (6, items::WHEAT, 1),
            (7, items::WHEAT, 1),
            (8, items::WHEAT, 1),
        ]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::CAKE);
        assert_eq!(count, 1);
        assert!(grid.iter().all(|s| s.is_empty()));
        // Sustituto de leche (cubo de agua) NO vale (shaped exacto).
        let grid = g(&[
            (0, items::WATER_BUCKET, 1),
            (1, items::MILK_BUCKET, 1),
            (2, items::MILK_BUCKET, 1),
            (3, items::SUGAR, 1),
            (4, items::EGG, 1),
            (5, items::SUGAR, 1),
            (6, items::WHEAT, 1),
            (7, items::WHEAT, 1),
            (8, items::WHEAT, 1),
        ]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
        // Pan en vez de trigo: tampoco.
        let grid = g(&[
            (0, items::MILK_BUCKET, 1),
            (1, items::MILK_BUCKET, 1),
            (2, items::MILK_BUCKET, 1),
            (3, items::SUGAR, 1),
            (4, items::EGG, 1),
            (5, items::SUGAR, 1),
            (6, items::BREAD, 1),
            (7, items::BREAD, 1),
            (8, items::BREAD, 1),
        ]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
        // En la rejilla 2×2 no cabe (mide 3 de ancho).
        let grid2 = [Slot::EMPTY; 4];
        assert!(match_recipe(&grid2, 2, &recipes).is_none());
    }

    // --- Fase 18C (ROADMAP 18C §2; wiki Fishing_Rod_2011) ---

    #[test]
    fn fase18c_fishing_rod_recipe() {
        let recipes = recipes();
        // Wiki Fishing_Rod_2011: 3 Sticks + 2 String — rejilla
        // C1=Stick, B2=Stick, C2=String, A3=Stick, C3=String
        // (fila-mayor: índices 2/4/5/6/8).
        let r = recipe_for_result(&recipes, items::FISHING_ROD)
            .expect("existe la receta de la caña de pescar");
        assert_eq!(r.name, "Fishing Rod");
        assert_eq!(r.result, (items::FISHING_ROD, 1));
        match &r.kind {
            RecipeKind::Shaped { pattern } => {
                assert_eq!(pattern.len(), 3);
                assert_eq!(pattern[0], vec![0, 0, items::STICK]);
                assert_eq!(pattern[1], vec![0, items::STICK, items::STRING]);
                assert_eq!(pattern[2], vec![items::STICK, 0, items::STRING]);
            }
            _ => panic!("la receta de la caña debe ser Shaped 3×3"),
        }
        // Crafteo en rejilla → 1 caña; ingredientes consumidos.
        let mut grid = g(&[
            (2, items::STICK, 1),
            (4, items::STICK, 1),
            (5, items::STRING, 1),
            (6, items::STICK, 1),
            (8, items::STRING, 1),
        ]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::FISHING_ROD);
        assert_eq!(count, 1);
        assert!(grid.iter().all(|s| s.is_empty()));
        // Sustituto (string → stick en C2): NO vale (shaped exacto).
        let grid = g(&[
            (2, items::STICK, 1),
            (4, items::STICK, 1),
            (5, items::STICK, 1),
            (6, items::STICK, 1),
            (8, items::STRING, 1),
        ]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
        // Espejo (la diagonal A1-A3 en vez de C1-C2): tampoco.
        let grid = g(&[
            (0, items::STICK, 1),
            (3, items::STRING, 1),
            (4, items::STICK, 1),
            (6, items::STICK, 1),
            (8, items::STRING, 1),
        ]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
        // En la rejilla 2×2 no cabe (mide 3 de ancho).
        let grid2 = [Slot::EMPTY; 4];
        assert!(match_recipe(&grid2, 2, &recipes).is_none());
    }

    // --- Fase 18D (ROADMAP 18D §2; wiki Saddle_2011) ---

    #[test]
    fn fase18d_saddle_recipe() {
        let recipes = recipes();
        // Valor de RELLENO documentado (el clon no tiene mazmorras
        // donde encontrar la silla): Shapeless 4 Leather → 1 Saddle
        // (la propia wiki especula «with leather as an ingredient»).
        let r = recipe_for_result(&recipes, items::SADDLE)
            .expect("existe la receta de la silla");
        assert_eq!(r.name, "Saddle");
        assert_eq!(r.result, (items::SADDLE, 1));
        match &r.kind {
            RecipeKind::Shapeless { ingredients } => {
                assert_eq!(ingredients.len(), 4);
                assert!(ingredients.iter().all(|&i| i == items::LEATHER));
            }
            _ => panic!("la receta de la silla debe ser Shapeless"),
        }
        // 4 cuero en cualquier celda/orden → 1 silla; consumidos.
        let mut grid = g(&[
            (0, items::LEATHER, 1),
            (4, items::LEATHER, 1),
            (6, items::LEATHER, 1),
            (8, items::LEATHER, 1),
        ]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::SADDLE);
        assert_eq!(count, 1);
        assert!(grid.iter().all(|s| s.is_empty()));
        // 3 cuero: NO vale (faltan ingredientes).
        let grid = g(&[
            (1, items::LEATHER, 1),
            (3, items::LEATHER, 1),
            (5, items::LEATHER, 1),
        ]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
        // 4 cuero + 1 stick: NO vale (shaped/shapeless exactos).
        let grid = g(&[
            (1, items::LEATHER, 1),
            (3, items::LEATHER, 1),
            (5, items::LEATHER, 1),
            (7, items::LEATHER, 1),
            (8, items::STICK, 1),
        ]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
        // 4 stick: NO vale (sustituto).
        let grid = g(&[
            (1, items::STICK, 1),
            (3, items::STICK, 1),
            (5, items::STICK, 1),
            (7, items::STICK, 1),
        ]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
    }

    /// Fase 19 (decoración; ROADMAP 19 §2): Pumpkin Seeds — «In
    /// Minecraft 1.0 ... the ability to craft pumpkins into Pumpkin
    /// Seeds was added» (wiki Pumpkin_2011): 1 calabaza → 4 semillas
    /// (shapeless de UN ingrediente). Jack-O-Lantern (wiki
    /// Halloween_Update_2011: «Craftable Jack-O-Lanterns»): calabaza
    /// + antorcha; SHAPELESS como valor de relleno documentado (la
    /// rejilla wiki no distingue shaped/shapeless).
    #[test]
    fn fase19_decoracion_recetas() {
        let recipes = recipes();
        // 1 calabaza → 4 semillas.
        let r = recipe_for_result(&recipes, items::PUMPKIN_SEEDS)
            .expect("existe la receta de las semillas de calabaza");
        assert_eq!(r.name, "Pumpkin Seeds");
        assert_eq!(r.result, (items::PUMPKIN_SEEDS, 4));
        let mut grid = g(&[(4, items::PUMPKIN, 1)]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::PUMPKIN_SEEDS);
        assert_eq!(count, 4);
        assert!(grid.iter().all(|s| s.is_empty()));
        // 2 calabazas: NO vale (shapeless de ingredientes exactos).
        let grid = g(&[(0, items::PUMPKIN, 1), (8, items::PUMPKIN, 1)]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
        // Jack-O-Lantern: calabaza + antorcha en cualquier disposición.
        let r = recipe_for_result(&recipes, items::JACK_O_LANTERN)
            .expect("existe la receta del Jack-O-Lantern");
        assert_eq!(r.name, "Jack-O-Lantern");
        assert_eq!(r.result, (items::JACK_O_LANTERN, 1));
        let mut grid = g(&[(0, items::PUMPKIN, 1), (8, blocks::TORCH as u16, 1)]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::JACK_O_LANTERN);
        assert_eq!(count, 1);
        assert!(grid.iter().all(|s| s.is_empty()));
        // Antorcha sola: NO vale.
        let grid = g(&[(4, blocks::TORCH as u16, 1)]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
        // Calabaza sola en la rejilla del Jack-O-Lantern NO vale
        // (falta la antorcha): cubierto por el caso de 1 ingrediente
        // de las semillas — aquí sólo se comprueba que la linterna
        // exige los DOS ingredientes.
        let grid = g(&[(4, blocks::TORCH as u16, 1), (6, blocks::TORCH as u16, 1)]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
    }

    #[test]
    fn fase20_barreras_recetas() {
        let recipes = recipes();
        // --- Fence: 6 sticks (2 filas × 3) → 2 vallas ---------------
        let r = recipe_for_result(&recipes, items::FENCE)
            .expect("existe la receta de la valla");
        assert_eq!(r.name, "Fence");
        assert_eq!(r.result, (items::FENCE, 2));
        // Filas 0-1 (celdas 0..5).
        let mut grid = g(&[
            (0, items::STICK, 1),
            (1, items::STICK, 1),
            (2, items::STICK, 1),
            (3, items::STICK, 1),
            (4, items::STICK, 1),
            (5, items::STICK, 1),
        ]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::FENCE);
        assert_eq!(count, 2);
        assert!(grid.iter().all(|s| s.is_empty()));
        // Filas 1-2 (celdas 3..8): la caja envolvente también encaja.
        let mut grid = g(&[
            (3, items::STICK, 1),
            (4, items::STICK, 1),
            (5, items::STICK, 1),
            (6, items::STICK, 1),
            (7, items::STICK, 1),
            (8, items::STICK, 1),
        ]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::FENCE);
        assert_eq!(count, 2);
        // 5 sticks: NO vale.
        let grid = g(&[
            (0, items::STICK, 1),
            (1, items::STICK, 1),
            (2, items::STICK, 1),
            (3, items::STICK, 1),
            (4, items::STICK, 1),
        ]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
        // --- Iron Bars: 6 lingotes (2 filas × 3) → 16 ---------------
        let r = recipe_for_result(&recipes, items::IRON_BARS)
            .expect("existe la receta de las barras de hierro");
        assert_eq!(r.name, "Iron Bars");
        assert_eq!(r.result, (items::IRON_BARS, 16));
        let mut grid = g(&[
            (0, items::IRON_INGOT, 1),
            (1, items::IRON_INGOT, 1),
            (2, items::IRON_INGOT, 1),
            (3, items::IRON_INGOT, 1),
            (4, items::IRON_INGOT, 1),
            (5, items::IRON_INGOT, 1),
        ]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::IRON_BARS);
        assert_eq!(count, 16);
        assert!(grid.iter().all(|s| s.is_empty()));
        // 1 lingote: NO vale.
        let grid = g(&[(4, items::IRON_INGOT, 1)]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
        // --- Glass Pane: 6 vidrios (2 filas × 3) → 16 ---------------
        let r = recipe_for_result(&recipes, items::GLASS_PANE)
            .expect("existe la receta del panel de vidrio");
        assert_eq!(r.name, "Glass Pane");
        assert_eq!(r.result, (items::GLASS_PANE, 16));
        let mut grid = g(&[
            (0, blocks::GLASS as u16, 1),
            (1, blocks::GLASS as u16, 1),
            (2, blocks::GLASS as u16, 1),
            (3, blocks::GLASS as u16, 1),
            (4, blocks::GLASS as u16, 1),
            (5, blocks::GLASS as u16, 1),
        ]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::GLASS_PANE);
        assert_eq!(count, 16);
        assert!(grid.iter().all(|s| s.is_empty()));
        // 1 vidrio: NO vale.
        let grid = g(&[(0, blocks::GLASS as u16, 1)]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
    }

    /// Fase 21A (wiki Ladder_2011; ROADMAP 21A §2): la receta de la
    /// escalera — 7 STICKS (rejilla 3×3 con B1/B3 vacías) → 2.
    #[test]
    fn fase21a_ladder_receta() {
        let recipes = recipes();
        let r = recipe_for_result(&recipes, items::LADDER)
            .expect("existe la receta de la escalera");
        assert_eq!(r.name, "Ladder");
        assert_eq!(r.result, (items::LADDER, 2));
        // Rejilla wiki: A1/C1 + A2/B2/C2 + A3/C3 (B1/B3 vacías).
        // Celdas (fila*3+col): 0,2 / 3,4,5 / 6,8.
        let mut grid = g(&[
            (0, items::STICK, 1),
            (2, items::STICK, 1),
            (3, items::STICK, 1),
            (4, items::STICK, 1),
            (5, items::STICK, 1),
            (6, items::STICK, 1),
            (8, items::STICK, 1),
        ]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::LADDER);
        assert_eq!(count, 2);
        assert!(grid.iter().all(|s| s.is_empty()));
        // 6 sticks (fila 0 incompleta): NO vale.
        let grid = g(&[
            (0, items::STICK, 1),
            (2, items::STICK, 1),
            (3, items::STICK, 1),
            (4, items::STICK, 1),
            (5, items::STICK, 1),
            (6, items::STICK, 1),
        ]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
        // 9 sticks (rejilla llena): NO vale (B1/B3 deben estar vacías).
        let full: Vec<(usize, u16, u8)> =
            (0..9usize).map(|i| (i, items::STICK, 1)).collect();
        let grid = g(&full);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
    }

    /// Fase 21B (ROADMAP 21B §2; wiki Trapdoor_2011): 6 tablones en
    /// dos filas → 2 trampillas. La fila vacía del patrón se recorta
    /// (borde) → rejilla 2×3.
    #[test]
    fn fase21b_trapdoor_receta() {
        let recipes = recipes();
        let r = recipe_for_result(&recipes, items::TRAPDOOR)
            .expect("existe la receta de la trampilla");
        assert_eq!(r.name, "Trapdoor");
        assert_eq!(r.result, (items::TRAPDOOR, 2));
        let p = blocks::OAK_PLANKS as u16;
        // Rejilla wiki: A2/B2/C2 + A3/B3/C3 (fila A vacía → recortada):
        // celdas 3..=8 = tablones.
        let mut grid = g(&[
            (3, p, 1),
            (4, p, 1),
            (5, p, 1),
            (6, p, 1),
            (7, p, 1),
            (8, p, 1),
        ]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::TRAPDOOR);
        assert_eq!(count, 2);
        assert!(grid.iter().all(|s| s.is_empty()));
        // 5 tablones (fila B incompleta): NO vale.
        let grid = g(&[
            (3, p, 1),
            (4, p, 1),
            (5, p, 1),
            (6, p, 1),
            (7, p, 1),
        ]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
    }

    /// Fase 21B (ROADMAP 21B §2; wiki Fence_Gate_2011 — rejilla
    /// reconstruida del HTML archivado): `[. . . / S P S / S P S]` =
    /// 4 palos + 2 tablones → 1 portón.
    #[test]
    fn fase21b_fence_gate_receta() {
        let recipes = recipes();
        let r = recipe_for_result(&recipes, items::FENCE_GATE)
            .expect("existe la receta del portón");
        assert_eq!(r.name, "Fence Gate");
        assert_eq!(r.result, (items::FENCE_GATE, 1));
        let p = blocks::OAK_PLANKS as u16;
        let s = items::STICK;
        // Rejilla: filas 2 y 3 = Stick-Plank-Stick (celdas 3,5,6,8 =
        // palos; 4,7 = tablones).
        let mut grid = g(&[
            (3, s, 1),
            (4, p, 1),
            (5, s, 1),
            (6, s, 1),
            (7, p, 1),
            (8, s, 1),
        ]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::FENCE_GATE);
        assert_eq!(count, 1);
        assert!(grid.iter().all(|s| s.is_empty()));
        // Portón INCOMPLETO (faltan los sticks inferiores): S/P/S en la
        // fila 2 pero la fila 3 solo tiene el tablón central → NO vale.
        // (Ojo: 2 tablones verticales SÍ valen — son la receta de
        //  palos `[[p],[p]]` — por eso el caso negativo usa la forma
        //  completa del portón con un hueco.)
        let grid = g(&[
            (3, s, 1),
            (4, p, 1),
            (5, s, 1),
            (7, p, 1),
        ]);
        assert!(match_recipe(&grid, 3, &recipes).is_none());
    }

    /// Fase 22A (ROADMAP 22A §2; wiki Flower_2011): rosa → Rose Red
    /// ×2 y diente de león → Dandelion Yellow ×2 (Shapeless).
    #[test]
    fn fase22a_flores_directas() {
        let recipes = recipes();
        let mut grid = g(&[(0, items::ROSE, 1)]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::ROSE_RED);
        assert_eq!(count, 2);

        let mut grid = g(&[(4, items::DANDELION, 1)]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::DANDELION_YELLOW);
        assert_eq!(count, 2);
    }

    /// Fase 22A (ROADMAP 22A §2): tintes secundarios ×1 — la posición
    /// NO importa («placement doesn't matter» → Shapeless). Probar las
    /// 7 combinaciones de dos ingredientes.
    #[test]
    fn fase22a_tintes_secundarios() {
        let recipes = recipes();
        // (ingredientes, resultado esperado).
        let casos: [(u16, u16, u16, u16); 7] = [
            (items::ROSE_RED, items::DANDELION_YELLOW, 0, items::ORANGE_DYE),
            (items::CACTUS_GREEN, items::LAPIS, 0, items::CYAN_DYE),
            (items::ROSE_RED, items::LAPIS, 0, items::PURPLE_DYE),
            (items::BONE_MEAL, items::INK_SAC, 0, items::GRAY_DYE),
            (items::BONE_MEAL, items::LAPIS, 0, items::LIGHT_BLUE_DYE),
            (items::BONE_MEAL, items::ROSE_RED, 0, items::PINK_DYE),
            (items::CACTUS_GREEN, items::BONE_MEAL, 0, items::LIME_DYE),
        ];
        for &(a, b, _, esperado) in casos.iter() {
            // Orden A/B y B/A (la posición no debe importar).
            for (ia, ib) in [(a, b), (b, a)] {
                let mut grid = g(&[(2, ia, 1), (6, ib, 1)]);
                let (item, count) = craft_from_grid(&mut grid, 3, &recipes)
                    .unwrap_or_else(|| panic!("mezcla {:?}+{:?}", ia, ib));
                assert_eq!(item, esperado, "mezcla {}+{}", ia, ib);
                assert_eq!(count, 1);
            }
        }
    }

    /// Fase 22A (ROADMAP 22A §2): tintes terciarios ×1 (purple+pink →
    /// magenta; bone meal + gray → light gray).
    #[test]
    fn fase22a_tintes_terciarios() {
        let recipes = recipes();
        let mut grid = g(&[(0, items::PURPLE_DYE, 1), (8, items::PINK_DYE, 1)]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::MAGENTA_DYE);
        assert_eq!(count, 1);

        let mut grid = g(&[(0, items::BONE_MEAL, 1), (8, items::GRAY_DYE, 1)]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::LIGHT_GRAY_DYE);
        assert_eq!(count, 1);
    }

    /// Fase 22A (ROADMAP 22A §2): alternativas ×1 — magenta por rose
    /// red ×2 + bone meal + lapis; light gray por bone meal ×2 + ink
    /// sac. El matcher shapeless cuenta multiplicidades: una rejilla de
    /// 4 ingredientes NO puede matchear la receta corta de 2.
    #[test]
    fn fase22a_tintes_alternativos() {
        let recipes = recipes();
        let mut grid = g(&[
            (0, items::ROSE_RED, 1),
            (1, items::ROSE_RED, 1),
            (2, items::BONE_MEAL, 1),
            (3, items::LAPIS, 1),
        ]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::MAGENTA_DYE);
        assert_eq!(count, 1);

        let mut grid = g(&[
            (0, items::BONE_MEAL, 1),
            (1, items::BONE_MEAL, 1),
            (2, items::INK_SAC, 1),
        ]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::LIGHT_GRAY_DYE);
        assert_eq!(count, 1);
    }

    /// Fase 22A (ROADMAP 22A §2; wiki Cocoa_Beans_2011): receta de
    /// RELLENO documentada (precedente Saddle 18D) — caña de azúcar +
    /// trigo → 1 cacao (las mazmorras con cofres al 80% no existen en
    /// el clon).
    #[test]
    fn fase22a_cocoa_relleno() {
        let recipes = recipes();
        let mut grid = g(&[(4, blocks::SUGAR_CANE as u16, 1), (5, items::WHEAT, 1)]);
        let (item, count) = craft_from_grid(&mut grid, 3, &recipes).unwrap();
        assert_eq!(item, items::COCOA_BEANS);
        assert_eq!(count, 1);
    }

    /// Fase 22A (ROADMAP 22A §2): los tintes DIRECTOS (azul = LAPIS,
    /// blanco = BONE_MEAL — «can be used immediately») NO llevan
    /// receta; y el conteo total de recetas es 148 (145 previas + 3 de la Fase 24).
    #[test]
    fn fase22a_sin_receta_directos_y_conteos() {
        let recipes = recipes();
        assert_eq!(recipes.len(), 148);
        // Ninguna receta produce LAPIS o BONE_MEAL como tintes nuevos
        // (los tintes directos son los ítems existentes).
        assert!(recipe_for_result(&recipes, items::LAPIS).is_none());
        // BONE_MEAL SÍ tiene receta (hueso → 3, fase 16C) — lo que NO
        // puede haber es una receta que USE dos tintes para «blanco»:
        // comprobar que ningún resultado es un tinte nuevo inventado
        // fuera de los 14 declarados.
        let nuevos = [
            items::ROSE_RED,
            items::CACTUS_GREEN,
            items::COCOA_BEANS,
            items::PURPLE_DYE,
            items::CYAN_DYE,
            items::LIGHT_GRAY_DYE,
            items::GRAY_DYE,
            items::PINK_DYE,
            items::LIME_DYE,
            items::DANDELION_YELLOW,
            items::LIGHT_BLUE_DYE,
            items::MAGENTA_DYE,
            items::ORANGE_DYE,
            items::INK_SAC,
        ];
        let mut total = 0;
        for id in nuevos {
            // INK_SAC lo SUelta el calamar y CACTUS_GREEN sale del
            // HORNO (fundición del cactus) — ninguno se craftea.
            if id != items::INK_SAC && id != items::CACTUS_GREEN {
                assert!(
                    recipe_for_result(&recipes, id).is_some(),
                    "falta receta para {}",
                    id
                );
                total += 1;
            }
        }
        assert_eq!(total, 12);
    }

    /// Fase 22B (ROADMAP 22B §2; wiki Wool_2011/Dye_2011): teñido de
    /// lana — SHAPELESS [lana blanca, tinte] → 1 lana de color. Los
    /// 15 tintes tiñen SU color; el hueso meal sobre lana blanca es
    /// un NO-OP (sin receta — la blanca ya lo es).
    #[test]
    fn fase22b_tinte_lanas() {
        let recipes = recipes();
        // (tinte, lana resultante) — orden de data values.
        let casos: [(u16, u16); 15] = [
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
        for &(dye, wool) in casos.iter() {
            // Existe receta y su resultado es ESA lana.
            let r = recipe_for_result(&recipes, wool)
                .unwrap_or_else(|| panic!("falta receta para la lana {}", wool));
            assert_eq!(r.result, (wool, 1), "receta {} devuelve {:?}", r.name, r.result);
            // SHAPELESS [lana, tinte] en CUALQUIER posición → 1 lana.
            for (slot_w, slot_d) in [(0, 2), (4, 8), (8, 0)] {
                let mut grid = g(&[(slot_w, blocks::WOOL as u16, 1), (slot_d, dye, 1)]);
                let (item, count) = craft_from_grid(&mut grid, 3, &recipes)
                    .unwrap_or_else(|| panic!("mezcla lana+{}", dye));
                assert_eq!(item, wool, "lana+{}", dye);
                assert_eq!(count, 1);
            }
        }
        // Hueso meal sobre lana blanca = NO-OP (sin receta).
        let mut grid = g(&[(0, blocks::WOOL as u16, 1), (4, items::BONE_MEAL, 1)]);
        assert!(
            craft_from_grid(&mut grid, 3, &recipes).is_none(),
            "bone meal sobre lana blanca no craftea nada"
        );
    }

    #[test]
    fn fase22b_craft_inventario_lanas() {
        // Fase 22B: el camino de FACILITACIÓN de la IA (verbo `craft`
        // → recipe_for_result + craft_from_inventory) también tiñe las
        // 15 lanas: [lana blanca, tinte] → 1 lana de color. El probe
        // §49 verifica este camino vía `give`+`craft` — la lana
        // blanca es el BLOQUE 20 (blocks::WOOL); tile::WOOL = 24 es
        // el ÍNDICE DE ATLAS, NO el id de juego (lección §49 run 1).
        let mut inv = crate::inventory::Inventory::new();
        assert_eq!(crate::items::parse("20"), Some(blocks::WOOL as u16),
                   "give 20 resuelve a la lana blanca");
        inv.add(blocks::WOOL as u16, 15);
        let dyes = [items::ORANGE_DYE, items::MAGENTA_DYE,
                    items::LIGHT_BLUE_DYE, items::DANDELION_YELLOW,
                    items::LIME_DYE, items::PINK_DYE, items::GRAY_DYE,
                    items::LIGHT_GRAY_DYE, items::CYAN_DYE,
                    items::PURPLE_DYE, items::LAPIS, items::COCOA_BEANS,
                    items::CACTUS_GREEN, items::ROSE_RED, items::INK_SAC];
        for &d in dyes.iter() {
            inv.add(d, 1);
        }
        assert_eq!(inv.count_of(blocks::WOOL as u16), 15);
        let recipes = recipes();
        let results = [items::ORANGE_WOOL, items::MAGENTA_WOOL,
                       items::LIGHT_BLUE_WOOL, items::YELLOW_WOOL,
                       items::LIME_WOOL, items::PINK_WOOL, items::GRAY_WOOL,
                       items::LIGHT_GRAY_WOOL, items::CYAN_WOOL,
                       items::PURPLE_WOOL, items::BLUE_WOOL,
                       items::BROWN_WOOL, items::GREEN_WOOL,
                       items::RED_WOOL, items::BLACK_WOOL];
        for &w in results.iter() {
            let r = recipe_for_result(&recipes, w)
                .unwrap_or_else(|| panic!("falta receta para {}", w));
            let (done, _) = craft_from_inventory(&mut inv, r, 1);
            assert_eq!(done, 1, "craft_from_inventory {}", w);
        }
        assert_eq!(inv.count_of(blocks::WOOL as u16), 0,
                   "la lana blanca queda consumida");
    }

    #[test]
    fn fase23_recetas_clasicas_de_1_0() {
        let recipes = recipes();
        assert_eq!(recipes.len(), 148);
        // Cookie: trigo + cacao + trigo (fila) → 8.
        let mut grid = g(&[
            (3, items::WHEAT, 1),
            (4, items::COCOA_BEANS, 1),
            (5, items::WHEAT, 1),
        ]);
        assert_eq!(
            craft_from_grid(&mut grid, 3, &recipes),
            Some((items::COOKIE, 8))
        );
        // Bloques 2×2.
        let blocks2x2: [(u16, u16, &str); 3] = [
            (blocks::SAND as u16, items::SANDSTONE, "Sandstone"),
            (items::CLAY_BALL, items::CLAY_BLOCK, "Clay Block"),
            (items::BRICK, items::BRICKS, "Bricks"),
        ];
        for (ing, out, nombre) in blocks2x2 {
            let mut grid = g(&[
                (0, ing, 1),
                (1, ing, 1),
                (3, ing, 1),
                (4, ing, 1),
            ]);
            assert_eq!(craft_from_grid(&mut grid, 3, &recipes), Some((out, 1)), "{}", nombre);
        }
        // Escalera de ladrillos (6 → 4) y losas (3 → 3).
        let brick = items::BRICK;
        let mut grid = g(&[
            (0, brick, 1),
            (1, brick, 1),
            (2, brick, 1),
            (4, brick, 1),
            (5, brick, 1),
            (8, brick, 1),
        ]);
        assert_eq!(
            craft_from_grid(&mut grid, 3, &recipes),
            Some((items::BRICK_STAIRS, 4))
        );
        let mut grid = g(&[(2, brick, 1), (5, brick, 1), (8, brick, 1)]);
        assert_eq!(
            craft_from_grid(&mut grid, 3, &recipes),
            Some((items::BRICK_SLAB, 3))
        );
        let sandstone = items::SANDSTONE;
        let mut grid = g(&[(2, sandstone, 1), (5, sandstone, 1), (8, sandstone, 1)]);
        assert_eq!(
            craft_from_grid(&mut grid, 3, &recipes),
            Some((items::SANDSTONE_SLAB, 3))
        );
        // Brújula y reloj: cruz de 4 metales + redstone central.
        let iron = items::IRON_INGOT;
        let mut grid = g(&[
            (1, iron, 1),
            (3, iron, 1),
            (4, items::REDSTONE, 1),
            (5, iron, 1),
            (7, iron, 1),
        ]);
        assert_eq!(
            craft_from_grid(&mut grid, 3, &recipes),
            Some((items::COMPASS, 1))
        );
        let gold = items::GOLD_INGOT;
        let mut grid = g(&[
            (1, gold, 1),
            (3, gold, 1),
            (4, items::REDSTONE, 1),
            (5, gold, 1),
            (7, gold, 1),
        ]);
        assert_eq!(
            craft_from_grid(&mut grid, 3, &recipes),
            Some((items::CLOCK, 1))
        );
        // TNT: damero de pólvora y arena.
        let mut grid = g(&[
            (0, items::GUNPOWDER, 1),
            (1, blocks::SAND as u16, 1),
            (2, items::GUNPOWDER, 1),
            (3, blocks::SAND as u16, 1),
            (4, items::GUNPOWDER, 1),
            (5, blocks::SAND as u16, 1),
            (6, items::GUNPOWDER, 1),
            (7, blocks::SAND as u16, 1),
            (8, items::GUNPOWDER, 1),
        ]);
        assert_eq!(
            craft_from_grid(&mut grid, 3, &recipes),
            Some((items::TNT, 1))
        );
        // Caldero: 7 lingotes de hierro en U.
        let mut grid = g(&[
            (0, items::IRON_INGOT, 1),
            (2, items::IRON_INGOT, 1),
            (3, items::IRON_INGOT, 1),
            (5, items::IRON_INGOT, 1),
            (6, items::IRON_INGOT, 1),
            (7, items::IRON_INGOT, 1),
            (8, items::IRON_INGOT, 1),
        ]);
        assert_eq!(
            craft_from_grid(&mut grid, 3, &recipes),
            Some((items::CAULDRON, 1))
        );
        // Todas las recetas nuevas son encontrables por resultado.
        for out in [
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
        ] {
            assert!(recipe_for_result(&recipes, out).is_some(), "{}", items::name(out));
        }
    }

    #[test]
    fn fase24_cama_semillas_de_melon_y_valla_del_nether() {
        let recipes = recipes();
        // --- Cama: 3 lanas (cualquier color, incluso mezcladas) + 3 tablones.
        let bed = recipe_for_result(&recipes, blocks::BED as u16).expect("receta de cama");
        assert_eq!(bed.result, (blocks::BED as u16, 1));
        let planks = blocks::OAK_PLANKS as u16;
        let mut grid = [Slot::EMPTY; 9];
        for c in 0..3 {
            grid[c] = Slot::of(blocks::WOOL as u16, 1);
            grid[3 + c] = Slot::of(planks, 1);
        }
        assert_eq!(
            craft_from_grid(&mut grid, 3, &recipes),
            Some((blocks::BED as u16, 1))
        );
        // Lanas de colores mezcladas: también vale.
        for (c, item) in [
            (0usize, items::ORANGE_WOOL),
            (1, items::RED_WOOL),
            (2, items::BLACK_WOOL),
        ] {
            grid[c] = Slot::of(item, 1);
            grid[3 + c] = Slot::of(planks, 1);
        }
        assert_eq!(
            craft_from_grid(&mut grid, 3, &recipes),
            Some((blocks::BED as u16, 1))
        );
        // No cabe en la rejilla 2x2 del inventario (patrón 2x3) y exige 3 lanas.
        let mut grid2 = [Slot::EMPTY; 4];
        grid2[0] = Slot::of(blocks::WOOL as u16, 1);
        grid2[1] = Slot::of(blocks::WOOL as u16, 1);
        grid2[2] = Slot::of(planks, 1);
        grid2[3] = Slot::of(planks, 1);
        assert!(match_recipe(&grid2, 2, &recipes)
            .map(|i| recipes[i].result != (blocks::BED as u16, 1))
            .unwrap_or(true));
        let mut inv = Inventory::new();
        inv.add(blocks::WOOL as u16, 2);
        inv.add(items::RED_WOOL, 1);
        inv.add(planks, 3);
        assert!(has_ingredients(&inv, bed));
        let (done, left) = craft_from_inventory(&mut inv, bed, 1);
        assert_eq!((done, left), (1, 0));
        assert_eq!(inv.count_of(blocks::WOOL as u16), 0);
        assert_eq!(inv.count_of(items::RED_WOOL), 0);
        assert_eq!(inv.count_of(planks), 0);
        assert_eq!(inv.count_of(blocks::BED as u16), 1);

        // --- Semillas de melón: 1 rodaja → 1 semilla.
        let ms = recipe_for_result(&recipes, items::MELON_SEEDS).expect("semillas de melón");
        let mut g = [Slot::EMPTY; 9];
        g[4] = Slot::of(items::MELON_SLICE, 1);
        assert_eq!(
            craft_from_grid(&mut g, 3, &recipes),
            Some((items::MELON_SEEDS, 1))
        );
        let mut inv = Inventory::new();
        inv.add(items::MELON_SLICE, 2);
        assert!(has_ingredients(&inv, ms));
        assert_eq!(craft_from_inventory(&mut inv, ms, 2), (2, 0));
        assert_eq!(inv.count_of(items::MELON_SEEDS), 2);

        // --- Valla de ladrillo del Nether: 6 bloques (2×3) → 6 vallas.
        let nbf = recipe_for_result(&recipes, blocks::NETHER_BRICK_FENCE as u16)
            .expect("valla de ladrillo del Nether");
        assert_eq!(nbf.result, (blocks::NETHER_BRICK_FENCE as u16, 6));
        let mut g = [Slot::EMPTY; 9];
        for c in 0..3 {
            g[c] = Slot::of(blocks::NETHER_BRICK as u16, 1);
            g[3 + c] = Slot::of(blocks::NETHER_BRICK as u16, 1);
        }
        assert_eq!(
            craft_from_grid(&mut g, 3, &recipes),
            Some((blocks::NETHER_BRICK_FENCE as u16, 6))
        );
    }

}
