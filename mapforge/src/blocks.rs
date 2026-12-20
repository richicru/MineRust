//! Catálogo de bloques de MineRust 1.0 usados por MapForge.
//! Incluye IDs reales del juego, nombres legibles y colores sRGB aproximados
//! para cuantizar fotos/modelos y para las vistas previas PNG.

#[derive(Clone, Copy, Debug)]
pub struct BlockInfo {
    pub id: u8,
    pub name: &'static str,
    pub rgb: [u8; 3],
    /// Bloque cómodo para rellenos/estructuras (excluye fluidos, plantas...).
    pub build: bool,
}

pub const BLOCKS: &[BlockInfo] = &[
    BlockInfo { id: 0, name: "Air", rgb: [0, 0, 0], build: false },
    BlockInfo { id: 1, name: "Stone", rgb: [128, 128, 128], build: true },
    BlockInfo { id: 2, name: "Grass Block", rgb: [104, 158, 70], build: true },
    BlockInfo { id: 3, name: "Dirt", rgb: [125, 88, 58], build: true },
    BlockInfo { id: 4, name: "Cobblestone", rgb: [108, 108, 105], build: true },
    BlockInfo { id: 5, name: "Oak Planks", rgb: [176, 137, 86], build: true },
    BlockInfo { id: 6, name: "Oak Log", rgb: [112, 86, 56], build: true },
    BlockInfo { id: 7, name: "Oak Leaves", rgb: [70, 118, 48], build: true },
    BlockInfo { id: 8, name: "Sand", rgb: [228, 212, 160], build: true },
    BlockInfo { id: 9, name: "Gravel", rgb: [142, 133, 128], build: true },
    BlockInfo { id: 10, name: "Glass", rgb: [205, 232, 240], build: true },
    BlockInfo { id: 11, name: "Bedrock", rgb: [55, 55, 55], build: true },
    BlockInfo { id: 16, name: "Torch", rgb: [255, 196, 80], build: true },
    BlockInfo { id: 17, name: "Chest", rgb: [156, 111, 55], build: true },
    BlockInfo { id: 18, name: "Furnace", rgb: [120, 120, 120], build: true },
    BlockInfo { id: 20, name: "Wool", rgb: [236, 236, 232], build: true },
    BlockInfo { id: 21, name: "Water", rgb: [48, 92, 205], build: false },
    BlockInfo { id: 33, name: "Obsidian", rgb: [37, 27, 51], build: true },
    BlockInfo { id: 97, name: "Rail", rgb: [150, 146, 138], build: true },
    BlockInfo { id: 100, name: "Fire", rgb: [255, 130, 30], build: false },
    BlockInfo { id: 109, name: "Stone Brick", rgb: [132, 132, 128], build: true },
    BlockInfo { id: 110, name: "End Stone", rgb: [222, 220, 172], build: true },
    BlockInfo { id: 116, name: "Bookshelf", rgb: [164, 126, 80], build: true },
    BlockInfo { id: 117, name: "Enchantment Table", rgb: [110, 55, 60], build: true },
    BlockInfo { id: 119, name: "Lapis Block", rgb: [48, 79, 178], build: true },
    BlockInfo { id: 123, name: "Melon", rgb: [130, 168, 48], build: true },
    BlockInfo { id: 132, name: "Stone Slab", rgb: [130, 130, 130], build: true },
    BlockInfo { id: 140, name: "Snow Layer", rgb: [242, 248, 252], build: true },
    BlockInfo { id: 141, name: "Snow Block", rgb: [240, 247, 252], build: true },
    BlockInfo { id: 142, name: "Jukebox", rgb: [115, 82, 50], build: true },
    BlockInfo { id: 158, name: "Rose", rgb: [205, 45, 45], build: true },
    BlockInfo { id: 159, name: "Dandelion", rgb: [238, 208, 55], build: true },
    BlockInfo { id: 160, name: "Fence", rgb: [165, 130, 85], build: true },
    BlockInfo { id: 162, name: "Glass Pane", rgb: [210, 232, 240], build: true },
    BlockInfo { id: 163, name: "Ladder", rgb: [150, 112, 68], build: true },
    BlockInfo { id: 166, name: "Cactus", rgb: [65, 115, 55], build: true },
    BlockInfo { id: 167, name: "Orange Wool", rgb: [226, 128, 48], build: true },
    BlockInfo { id: 168, name: "Magenta Wool", rgb: [190, 80, 175], build: true },
    BlockInfo { id: 169, name: "Light Blue Wool", rgb: [112, 168, 224], build: true },
    BlockInfo { id: 170, name: "Yellow Wool", rgb: [236, 206, 62], build: true },
    BlockInfo { id: 171, name: "Lime Wool", rgb: [118, 190, 48], build: true },
    BlockInfo { id: 172, name: "Pink Wool", rgb: [236, 152, 178], build: true },
    BlockInfo { id: 173, name: "Gray Wool", rgb: [102, 102, 106], build: true },
    BlockInfo { id: 174, name: "Light Gray Wool", rgb: [164, 164, 158], build: true },
    BlockInfo { id: 175, name: "Cyan Wool", rgb: [52, 158, 170], build: true },
    BlockInfo { id: 176, name: "Purple Wool", rgb: [128, 64, 174], build: true },
    BlockInfo { id: 177, name: "Blue Wool", rgb: [58, 82, 176], build: true },
    BlockInfo { id: 178, name: "Brown Wool", rgb: [114, 78, 46], build: true },
    BlockInfo { id: 179, name: "Green Wool", rgb: [72, 112, 48], build: true },
    BlockInfo { id: 180, name: "Red Wool", rgb: [170, 48, 44], build: true },
    BlockInfo { id: 181, name: "Black Wool", rgb: [26, 26, 32], build: true },
    BlockInfo { id: 182, name: "Sandstone", rgb: [216, 202, 154], build: true },
    BlockInfo { id: 183, name: "Sandstone Slab", rgb: [212, 198, 150], build: true },
    BlockInfo { id: 185, name: "Clay", rgb: [160, 166, 180], build: true },
    BlockInfo { id: 186, name: "Bricks", rgb: [152, 88, 74], build: true },
    BlockInfo { id: 187, name: "Brick Stairs", rgb: [152, 88, 74], build: true },
    BlockInfo { id: 190, name: "Ice", rgb: [150, 195, 240], build: true },
    BlockInfo { id: 191, name: "Mycelium", rgb: [112, 104, 114], build: true },
    BlockInfo { id: 192, name: "Sponge", rgb: [198, 192, 78], build: true },
    BlockInfo { id: 193, name: "Mossy Stone Brick", rgb: [106, 126, 94], build: true },
    BlockInfo { id: 194, name: "Cracked Stone Brick", rgb: [122, 119, 112], build: true },
    BlockInfo { id: 195, name: "TNT", rgb: [190, 60, 48], build: true },
    BlockInfo { id: 196, name: "Cauldron", rgb: [78, 78, 82], build: true },
];

/// Constantes de bloque usadas por los generadores.
pub const AIR: u8 = 0;
pub const STONE: u8 = 1;
pub const GRASS: u8 = 2;
pub const DIRT: u8 = 3;
pub const PLANKS: u8 = 5;
pub const LOG: u8 = 6;
pub const LEAVES: u8 = 7;
pub const SAND: u8 = 8;
pub const GRAVEL: u8 = 9;
pub const GLASS: u8 = 10;
pub const BEDROCK: u8 = 11;
pub const STONE_BRICK: u8 = 109;
pub const SANDSTONE: u8 = 182;
pub const BRICKS: u8 = 186;
pub const MOSSY_BRICK: u8 = 193;
pub const CRACKED_BRICK: u8 = 194;
pub const WOOL: u8 = 20;
pub const BLACK_WOOL: u8 = 181;
pub const LIGHT_GRAY_WOOL: u8 = 174;
pub const ORANGE_WOOL: u8 = 167;
pub const YELLOW_WOOL: u8 = 170;
pub const RED_WOOL: u8 = 180;
pub const BLUE_WOOL: u8 = 177;

/// Normaliza un nombre para compararlo sin espacios/guiones/guiones bajos.
fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

pub fn info(id: u8) -> Option<&'static BlockInfo> {
    BLOCKS.iter().find(|b| b.id == id)
}

pub fn block_name(id: u8) -> String {
    info(id)
        .map(|b| b.name.to_string())
        .unwrap_or_else(|| format!("Block #{}", id))
}

pub fn block_rgb(id: u8) -> [u8; 3] {
    info(id).map(|b| b.rgb).unwrap_or([255, 0, 255])
}

/// Acepta un nombre (inglés del juego o alias español) o un ID numérico.
pub fn parse_block(raw: &str) -> Result<u8, String> {
    let t = raw.trim();
    if let Ok(n) = t.parse::<i64>() {
        if (0..=196).contains(&n) {
            return Ok(n as u8);
        }
        return Err(format!("ID de bloque fuera de rango 0..=196: '{}'", raw));
    }
    let key = norm(t);
    let alias = match key.as_str() {
        "piedra" => Some(1),
        "tierra" => Some(3),
        "adoquin" | "adoquines" => Some(4),
        "tablas" | "tablones" | "madera" => Some(5),
        "tronco" => Some(6),
        "hojas" => Some(7),
        "arena" => Some(8),
        "grava" => Some(9),
        "vidrio" | "cristal" => Some(10),
        "ladrillo" | "ladrillos" => Some(186),
        "ladrillopiedra" | "ladrilloDePiedra" => Some(109),
        "arenisca" => Some(182),
        "arcilla" => Some(185),
        "obsidiana" => Some(33),
        "lana" => Some(20),
        "lanablanca" => Some(20),
        "lananegra" => Some(181),
        "lanaroja" => Some(180),
        "lanaazul" => Some(177),
        "lanaamarilla" => Some(170),
        "lanaverde" => Some(179),
        "lanagris" => Some(173),
        "lanagrisclaro" => Some(174),
        "lananaranja" => Some(167),
        "lapislazuli" => Some(119),
        "piedradelend" => Some(110),
        "nieve" => Some(141),
        _ => None,
    };
    if let Some(id) = alias {
        return Ok(id);
    }
    BLOCKS
        .iter()
        .find(|b| norm(b.name) == key)
        .map(|b| b.id)
        .ok_or_else(|| format!("bloque desconocido '{}'; usa `mapforge list-blocks`", raw))
}

fn color_dist2(a: [u8; 3], b: [u8; 3]) -> u32 {
    let dr = a[0] as i32 - b[0] as i32;
    let dg = a[1] as i32 - b[1] as i32;
    let db = a[2] as i32 - b[2] as i32;
    (dr * dr * 2 + dg * dg * 4 + db * db * 3) as u32
}

/// Bloque de construcción más cercano a un color RGB (sin fluidos/plantas).
pub fn nearest_block(rgb: [u8; 3]) -> u8 {
    let mut best = STONE_BRICK;
    let mut best_d = u32::MAX;
    // Excluir bloques poco adecuados para fotorrelieve (cristales, lasas,
    // nieve en capa, antorchas, cofres, escaleras...) para que la paleta
    // sea mates y coherente.
    const EXCLUDE: &[u8] = &[0, 10, 11, 16, 17, 18, 140, 142, 143, 160, 162, 163, 183, 187, 190, 196];
    for b in BLOCKS
        .iter()
        .filter(|b| b.build && !EXCLUDE.contains(&b.id))
    {
        let d = color_dist2(rgb, b.rgb);
        if d < best_d {
            best_d = d;
            best = b.id;
        }
    }
    best
}

/// Resuelve el material de un modelo (nombre de `usemtl`/`solid` o color Kd).
pub fn resolve_material(name: &str, kd: Option<[f32; 3]>, forced: Option<u8>, default: u8) -> u8 {
    if let Some(id) = forced {
        return id;
    }
    let n = name.to_lowercase();
    let has = |keys: &[&str]| keys.iter().any(|k| n.contains(k));
    // Nombres explícitos de bloque (preferente).
    if let Ok(id) = parse_block(name) {
        return id;
    }
    if has(&["marble", "marmol", "travertine", "travertino", "limestone", "caliza", "sandstone", "arenisca", "beige", "cream", "crema"]) {
        return SANDSTONE;
    }
    if has(&["brick", "ladrillo", "roof", "teja", "terracotta", "arcilla cocida"]) {
        return BRICKS;
    }
    if has(&["moss", "moho", "musgo", "old", "ruin"]) {
        return MOSSY_BRICK;
    }
    if has(&["crack", "grieta", "damaged"]) {
        return CRACKED_BRICK;
    }
    if has(&["wood", "madera", "plank", "tabla", "timber"]) {
        return PLANKS;
    }
    if has(&["log", "tronco"]) {
        return LOG;
    }
    if has(&["leaf", "leaves", "hoja", "plant", "planta", "tree", "arbol"]) {
        return LEAVES;
    }
    if has(&["grass", "hierba", "cesped"]) {
        return GRASS;
    }
    if has(&["dirt", "tierra", "soil"]) {
        return DIRT;
    }
    if has(&["sand", "arena"]) {
        return SAND;
    }
    if has(&["gravel", "grava"]) {
        return GRAVEL;
    }
    if has(&["glass", "cristal", "vidrio", "window", "ventana"]) {
        return GLASS;
    }
    if has(&["gold", "oro", "yellow", "amarillo", "brass", "lat"]) {
        return YELLOW_WOOL;
    }
    if has(&["bronze", "bronce", "copper", "cobre", "orange", "naranja"]) {
        return ORANGE_WOOL;
    }
    if has(&["iron", "hierro", "steel", "acero", "metal", "silver", "plata"]) {
        return LIGHT_GRAY_WOOL;
    }
    if has(&["black", "negro", "dark", "oscuro", "shadow"]) {
        return BLACK_WOOL;
    }
    if has(&["white", "blanco", "snow", "nieve"]) {
        return WOOL;
    }
    if has(&["red", "rojo"]) {
        return RED_WOOL;
    }
    if has(&["blue", "azul", "water", "agua"]) {
        return BLUE_WOOL;
    }
    if has(&["green", "verde"]) {
        return GREEN_BLOCK_ID;
    }
    if has(&["purple", "morado", "violeta"]) {
        return 176;
    }
    if has(&["pink", "rosa"]) {
        return 172;
    }
    if let Some(c) = kd {
        let c = [
            (c[0].clamp(0.0, 1.0) * 255.0) as u8,
            (c[1].clamp(0.0, 1.0) * 255.0) as u8,
            (c[2].clamp(0.0, 1.0) * 255.0) as u8,
        ];
        return nearest_block(c);
    }
    if has(&["stone", "piedra", "rock", "roca", "wall", "muro", "default"]) {
        return STONE_BRICK;
    }
    default
}

const GREEN_BLOCK_ID: u8 = 179;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_palette() {
        assert_eq!(parse_block("Stone Brick").unwrap(), STONE_BRICK);
        assert_eq!(parse_block("stone_brick").unwrap(), STONE_BRICK);
        assert_eq!(parse_block("182").unwrap(), SANDSTONE);
        assert_eq!(parse_block("ladrillo").unwrap(), BRICKS);
        assert!(parse_block("no-existe").is_err());
        assert!(parse_block("999").is_err());
        let b = nearest_block([180, 140, 90]);
        assert!(BLOCKS.iter().any(|x| x.id == b && x.build));
        assert_eq!(resolve_material("travertine_wall", None, None, STONE_BRICK), SANDSTONE);
        assert_eq!(resolve_material("wood_beam", None, None, STONE_BRICK), PLANKS);
    }
}
